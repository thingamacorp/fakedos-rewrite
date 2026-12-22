//! AutoMode's guest sessions and the idle demos of the guest shells: what each one
//! runs, when it ends and how control returns to DOS.
//!
//! `AutoMode.runGuest` (0x1000108b0) types a command and then calls the guest
//! synchronously (cmdBootUnix 0x100085e30, cmdBootQL 0x100073740, cmdBootC64
//! 0x1000522f0, cmdBootAtari 0x100031120, or bootDOSOnce with +0xa0 set for
//! Windows 95). There is no deadline: a guest ends when its script does, after which
//! DOS is booted again with bootDOSOnce and AutoMode carries on. A key press instead
//! ends AutoMode: the C64 returns to DOS, the other guests become interactive.

use crate::ghost::{Ghost, Guest, Keystroke, RandomSource, SystemRandom};
use crate::machine::{scaled_delay, Action, Machine, Mode};
use std::collections::VecDeque;
use std::time::Instant;

/// Static array at 0x10018c3f8, shuffled and popped from the end by unixAutoShell
/// (0x100086490..0x10008653b).
pub const UNIX_COMMANDS: [&str; 55] = [
    "ls -la",
    "uname -a",
    "cat /etc/os-release",
    "cat /etc/debian_version",
    "df -h",
    "free -h",
    "uptime",
    "whoami",
    "id",
    "cat /etc/passwd",
    "cat /etc/hosts",
    "cat /etc/network/interfaces",
    "ip addr",
    "ip route",
    "ss -tulpn",
    "ps aux",
    "htop",
    "last -10",
    "who",
    "w",
    "systemctl list-units",
    "systemctl status nginx",
    "systemctl status sshd",
    "systemctl status cron",
    "journalctl -xe -n 20",
    "journalctl -u nginx -n 10",
    "apt list --installed",
    "apt list --upgradable",
    "apt update",
    "apt search nginx",
    "apt install nginx",
    "apt install htop",
    "apt install vim",
    "apt install tmux",
    "apt install git",
    "apt install docker.io",
    "ls /etc",
    "ls /bin",
    "ls /usr/bin",
    "ls /usr/sbin",
    "ls /var/log",
    "cat /etc/apt/sources.list",
    "cat /etc/fstab",
    "cd /etc",
    "cd /var/log",
    "cd /etc/nginx",
    "cd /etc/systemd",
    "cd /tmp",
    "cd /",
    "pwd",
    "echo $HOME",
    "echo $PATH",
    "hostname",
    "date",
    "cmatrix",
];
/// `cmpq $0x4, %r14` (0x100086a13).
pub const UNIX_COMMANDS_PER_SESSION: usize = 4;

/// A `QLGhostAction` (24 bytes; tag at +0x10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QlAct {
    /// Tag 0: typed with 60...160 ms per character (0x100076f68).
    Type(&'static str),
    /// Tag 1: one DOSKey after 200...400 ms (0x10007707f).
    Key(u16),
    /// Tag 2: a warp-scaled pause in ms (0x100076be3).
    Wait(u64),
}
const ENTER: u16 = 0x201;
const F3: u16 = 0x10c;

/// ghostDemo (0x10007aa80) up to the Psion application.
pub const QL_BASIC: &[QlAct] = {
    use QlAct::*;
    &[
        Wait(800),
        Type("DIR mdv1_"),
        Key(ENTER),
        Wait(2500),
        Type("LRUN mdv1_demo_bas"),
        Key(ENTER),
        Wait(3500),
        Type("NEW"),
        Key(ENTER),
        Wait(700),
        Type("10 FOR i = 1 TO 5"),
        Key(ENTER),
        Type("20 PRINT \"Hello from FakeDOS! \"; i"),
        Key(ENTER),
        Type("30 END FOR i"),
        Key(ENTER),
        Wait(600),
        Type("RUN"),
        Key(ENTER),
        Wait(2500),
    ]
};
/// Static array at 0x10018ba08.
pub const QL_EASEL: &[QlAct] = {
    use QlAct::*;
    &[
        Type("EXEC_W mdv1_easel"),
        Key(ENTER),
        Wait(1200),
        Key(F3),
        Wait(700),
        Type("L"),
        Wait(900),
        Key(ENTER),
        Wait(3500),
        Type("45"),
        Key(ENTER),
        Wait(1800),
        Key(F3),
        Wait(600),
        Type("C"),
        Wait(700),
        Type("F"),
        Wait(700),
        Type("7"),
        Key(ENTER),
        Wait(3500),
        Key(F3),
        Wait(600),
        Type("Q"),
        Wait(900),
        Key(ENTER),
        Wait(1200),
    ]
};
/// abacusGhost (0x100131830). 0x103 and 0x101 are cursor keys.
pub const QL_ABACUS: &[QlAct] = {
    use QlAct::*;
    &[
        Type("EXEC_W mdv1_abacus"),
        Key(ENTER),
        Wait(1200),
        Key(F3),
        Wait(700),
        Type("L"),
        Wait(900),
        Key(ENTER),
        Wait(3000),
        Key(0x103),
        Wait(150),
        Key(0x103),
        Wait(150),
        Key(0x103),
        Wait(150),
        Key(0x103),
        Wait(150),
        Key(0x103),
        Wait(150),
        Key(0x103),
        Wait(150),
        Key(0x101),
        Wait(150),
        Key(0x101),
        Wait(150),
        Wait(600),
        Type("6400"),
        Key(ENTER),
        Wait(2800),
        Key(F3),
        Wait(600),
        Type("Q"),
        Wait(900),
        Key(ENTER),
        Wait(1200),
    ]
};
/// Static arrays at 0x10018bcb8 and 0x10018bcf8. CALL 0 leaves the QL with exit
/// code 0, which reboots DOS (0x100073937..0x100073943).
pub const QL_END: &[QlAct] = {
    use QlAct::*;
    &[Wait(1500), Type("CALL 0"), Key(ENTER)]
};

// Windows 95 and GEM are still placeholder desktops here, so their pointer scripts
// are not replayed. Only the scripted pauses are kept, which makes these sessions
// shorter than the original's (pointer glides, clicks and animations are missing).
/// W95Session: sum of waits in the static script at 0x10018de40.
pub const W95_SCRIPT_MS: u64 = 12_600;
/// ghostScript variants TFTv1_ (0x10018e158, ends in "Shut Down...") and TFTv0_
/// (0x10018e0d0); they alternate from a random start (0x100096160..0x10009616c).
pub const W95_ENDINGS_MS: [u64; 2] = [4_850, 2_000];
/// GemSession.boot (0x100038720): 300, 1600 and 700 (rattle), 150, 400.
pub const GEM_BOOT_MS: u64 = 3_150;
/// Static script at 0x1001872c0.
pub const GEM_SCRIPT_MS: u64 = 12_100;
/// Optional View menu section at 0x100187778, taken on a random bit (0x1000505da).
pub const GEM_VIEW_MS: u64 = 4_400;
/// The stack array built by fullScript (0x10005060d) plus bombSequence's 2500 and
/// 200 ms waits (0x100038c10).
pub const GEM_END_MS: u64 = 3_050 + 2_700;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Op {
    Boot(Mode),
    /// Warp scaled, like `mydelay`.
    Wait(u64),
    /// `typeslow` with typing errors.
    Type(String),
    /// QL ghost typing: no errors.
    QlType(&'static str),
    /// Echo the typed line and leave it at that.
    Enter,
    /// Echo the typed line and execute it.
    Run,
    Line(String),
}

/// State AutoMode keeps between sessions.
pub struct Director<R = SystemRandom> {
    random: R,
    unix_deck: Vec<&'static str>,
    abacus_next: Option<bool>,
    shutdown_next: Option<bool>,
}
impl Default for Director<SystemRandom> {
    fn default() -> Self {
        Self::with_random(SystemRandom)
    }
}
impl<R: RandomSource> Director<R> {
    pub fn with_random(random: R) -> Self {
        Self {
            random,
            unix_deck: Vec::new(),
            abacus_next: None,
            shutdown_next: None,
        }
    }
    fn below(&mut self, n: u64) -> u64 {
        self.random.random_u64() % n
    }
    /// Swift's `Bool` toggle statics: `sete` on bit 17 of the first draw.
    fn alternate(random: &mut R, state: &mut Option<bool>) -> bool {
        let value = state.unwrap_or_else(|| random.random_u64() & 0x20000 == 0);
        *state = Some(!value);
        value
    }
    fn unix_command(&mut self) -> &'static str {
        if self.unix_deck.is_empty() {
            self.unix_deck = UNIX_COMMANDS.to_vec();
            for i in (1..self.unix_deck.len()).rev() {
                let j = self.below(i as u64 + 1) as usize;
                self.unix_deck.swap(i, j);
            }
        }
        self.unix_deck.pop().unwrap()
    }
    /// unixAutoShell (0x100086050): four commands with AutoDelay before all but the
    /// first, then "boot dos".
    fn unix_shell(&mut self, ops: &mut VecDeque<Op>) {
        let delay = 1000 * crate::ghost::AUTO_DELAY_SECS;
        for i in 0..UNIX_COMMANDS_PER_SESSION {
            if i > 0 {
                ops.push_back(Op::Wait(delay));
            }
            ops.push_back(Op::Type(self.unix_command().into()));
            ops.push_back(Op::Run);
        }
        ops.push_back(Op::Wait(delay));
        ops.push_back(Op::Type("boot dos".into()));
    }
    fn ql_actions(&mut self, ops: &mut VecDeque<Op>) {
        let abacus = Self::alternate(&mut self.random, &mut self.abacus_next);
        let app = if abacus { QL_ABACUS } else { QL_EASEL };
        let mut line = "";
        for act in QL_BASIC {
            match *act {
                QlAct::Wait(ms) => ops.push_back(Op::Wait(ms)),
                QlAct::Type(text) => {
                    line = text;
                    ops.push_back(Op::QlType(text));
                }
                QlAct::Key(_) => {
                    ops.push_back(Op::Wait(200 + self.below(201)));
                    // Only DIR reaches this program's QL command handler. NEW and
                    // numbered lines print nothing.
                    ops.push_back(if line.starts_with("DIR") {
                        Op::Run
                    } else {
                        Op::Enter
                    });
                    if line.starts_with("LRUN") {
                        // Partial: demo_bas (0x10018be50) also draws random circles
                        // and lines, which this QL screen cannot show.
                        ops.push_back(Op::Line("QL rules!".into()));
                    } else if line == "RUN" {
                        for i in 1..=5 {
                            ops.push_back(Op::Line(format!("Hello from FakeDOS! {i}")));
                        }
                    }
                }
            }
        }
        // Easel and Abacus are not implemented: the launch line is shown, then
        // their keys only take up time.
        if let QlAct::Type(text) = app[0] {
            ops.push_back(Op::QlType(text));
            ops.push_back(Op::Wait(200 + self.below(201)));
            ops.push_back(Op::Enter);
        }
        for act in &app[2..] {
            let ms = match *act {
                QlAct::Wait(ms) => ms,
                QlAct::Type(text) => text.len() as u64 * (60 + self.below(101)),
                QlAct::Key(_) => 200 + self.below(201),
            };
            ops.push_back(Op::Wait(ms));
        }
        for act in QL_END {
            match *act {
                QlAct::Wait(ms) => ops.push_back(Op::Wait(ms)),
                QlAct::Type(text) => ops.push_back(Op::QlType(text)),
                QlAct::Key(_) => ops.push_back(Op::Wait(200 + self.below(201))),
            }
        }
        ops.push_back(Op::Enter);
        ops.push_back(Op::Boot(Mode::Dos));
    }
    /// What happens after runGuest has typed the guest's command.
    pub fn launch(&mut self, guest: Guest) -> Session {
        let mut ops = VecDeque::new();
        match guest {
            Guest::Linux => {
                ops.push_back(Op::Boot(Mode::Linux));
                self.unix_shell(&mut ops);
                // cmdBootUnix does not execute the typed "boot dos": it halts
                // Linux itself (0x100085f52..0x100085fc3).
                ops.push_back(Op::Enter);
                ops.push_back(Op::Line("System halted.".into()));
                ops.push_back(Op::Wait(2000));
                ops.push_back(Op::Boot(Mode::Dos));
            }
            Guest::C64 => {
                // boot(C64) replays C64Session.show (0x1000527c0), ending in EXIT.
                ops.push_back(Op::Boot(Mode::C64));
                ops.push_back(Op::Boot(Mode::Dos));
            }
            Guest::Ql => {
                ops.push_back(Op::Boot(Mode::Ql));
                // waitForF1F2: [1500, F1, 1200] (0x10018b5a0); whirr(1500).
                ops.push_back(Op::Wait(1500));
                ops.push_back(Op::Wait(200 + self.below(201)));
                ops.push_back(Op::Wait(1500));
                ops.push_back(Op::Wait(1200));
                self.ql_actions(&mut ops);
            }
            Guest::Atari => {
                ops.push_back(Op::Boot(Mode::Atari));
                ops.push_back(Op::Wait(GEM_BOOT_MS));
                ops.push_back(Op::Wait(GEM_SCRIPT_MS));
                if self.random.random_u64() & 0x20000 == 0 {
                    ops.push_back(Op::Wait(GEM_VIEW_MS));
                }
                ops.push_back(Op::Wait(GEM_END_MS));
                ops.push_back(Op::Boot(Mode::Dos));
            }
            Guest::Win95 => {
                // A full DOS boot with Windows preselected in the boot menu.
                ops.push_back(Op::Boot(Mode::Dos));
                ops.push_back(Op::Wait(W95_SCRIPT_MS));
                let shutdown = Self::alternate(&mut self.random, &mut self.shutdown_next);
                ops.push_back(Op::Wait(W95_ENDINGS_MS[usize::from(!shutdown)]));
                ops.push_back(Op::Boot(Mode::Dos));
            }
        }
        Session::new(Some(guest), ops)
    }
    /// The demo a guest shell starts by itself after AutoTypeStart seconds without
    /// a key: unixReadLineWithIdleAutorun (0x100087b10) and QLSession.readKey
    /// (0x100076000). `typed` is the length of the unfinished input line.
    pub fn idle(&mut self, mode: Mode, typed: usize) -> Option<Session> {
        let mut ops = VecDeque::new();
        match mode {
            Mode::Linux => {
                self.unix_shell(&mut ops);
                // Here the shell does execute "boot dos" (0x100088cad).
                ops.push_back(Op::Run);
            }
            Mode::Ql => {
                // editLine's idle closure (0x100076560) erases the line first.
                for _ in 0..typed {
                    ops.push_back(Op::Wait(200 + self.below(201)));
                }
                self.ql_actions(&mut ops);
            }
            _ => return None,
        }
        Some(Session::new(None, ops))
    }
}

pub struct Session {
    /// `None` for a guest shell's own idle demo, which is not part of AutoMode.
    pub guest: Option<Guest>,
    ops: VecDeque<Op>,
    keys: VecDeque<Keystroke>,
    until: Option<Instant>,
}
impl Session {
    fn new(guest: Option<Guest>, ops: VecDeque<Op>) -> Self {
        Self {
            guest,
            ops,
            keys: VecDeque::new(),
            until: None,
        }
    }
    /// Windows 95 is chosen for the session in the DOS boot menu.
    pub fn boot_choice(&self) -> Option<u8> {
        (self.guest == Some(Guest::Win95)).then_some(1)
    }
    /// Advance the script. Call only while the machine has no queued output.
    /// Returns true when the session is over.
    pub fn tick<G: RandomSource>(
        &mut self,
        now: Instant,
        machine: &mut Machine,
        input: &mut String,
        typer: &mut Ghost<G>,
    ) -> bool {
        // An idle demo ends as soon as it has left its shell.
        if self.guest.is_none() && !matches!(machine.mode, Mode::Linux | Mode::Ql) {
            return true;
        }
        loop {
            if self.until.is_some_and(|t| now < t) {
                return false;
            }
            self.until = None;
            if let Some(key) = self.keys.pop_front() {
                match key {
                    Keystroke::Char(c) => input.push(c),
                    Keystroke::Backspace => {
                        input.pop();
                    }
                    Keystroke::Wait(ms) => self.until = Some(now + scaled_delay(ms, machine.warp)),
                }
                continue;
            }
            let Some(op) = self.ops.pop_front() else {
                return true;
            };
            match op {
                Op::Boot(mode) => {
                    input.clear();
                    machine.boot(mode);
                }
                Op::Wait(ms) => self.until = Some(now + scaled_delay(ms, machine.warp)),
                Op::Type(text) => self.keys = typer.typed(&text),
                Op::QlType(text) => {
                    for c in text.chars() {
                        self.keys.push_back(Keystroke::Char(c));
                        self.keys
                            .push_back(Keystroke::Wait(60 + SystemRandom.random_u64() % 101));
                    }
                }
                Op::Enter | Op::Run => {
                    let prompt = machine.prompt();
                    machine.screen.write(&prompt);
                    machine.screen.writeln(input);
                    let line = std::mem::take(input);
                    if op == Op::Run {
                        machine.ghost_command(&line);
                    }
                }
                Op::Line(text) => machine.screen.writeln(&text),
            }
            if !machine.queue.is_empty() {
                return false;
            }
        }
    }
    /// A key press while the session runs. AutoMode is over either way; this
    /// leaves the machine as the original does. Returns true if the key has been
    /// used up (the keyboard is flushed on takeover).
    pub fn interrupt(self, machine: &mut Machine, input: &mut String, escape: bool) -> bool {
        input.clear();
        match (self.guest, machine.mode) {
            // Still in the DOS boot that precedes Windows 95: the boot menu
            // handles the key.
            (_, Mode::Dos) => false,
            // checkKeys throws exit code 2 (0x100054b9c): DOS banner, no reboot.
            (_, Mode::C64) => {
                return_to_dos(machine);
                true
            }
            // takeover (0x1000767c0): Escape leaves the QL, other keys do not.
            (_, Mode::Ql) => {
                if escape {
                    return_to_dos(machine);
                }
                true
            }
            // unixAutoShell returns true and the shell or desktop is the user's.
            _ => true,
        }
    }
}

/// Exit codes 1 and 2 of the guest commands (e.g. 0x100052647..0x1000526a6): clear
/// the screen and print the DOS banner without rebooting.
pub fn return_to_dos(machine: &mut Machine) {
    machine.mode = Mode::Dos;
    machine.pending = None;
    machine.queue.clear();
    machine.screen.fg = 7;
    machine.screen.bg = 0;
    machine.screen.resize(80, 25);
    machine.screen.clear();
    machine.screen.cursor = true;
    machine.listen(None);
    machine.queue.extend(
        [
            "",
            "Microsoft(R) MS-DOS(R) Version 4.0",
            "             (C)Copyright Microsoft Corp 1981-1994.",
            "",
        ]
        .map(|s| Action::Line(s.into())),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reference::Reference;
    use crate::vfs::Filesystem;
    use std::time::Duration;

    fn machine() -> Machine {
        let mut m = Machine::new(Reference::default(), Filesystem::default());
        m.warp = 9;
        m
    }
    /// Run a session with instant delays, discarding queued output. Returns the
    /// modes booted and the text of the lines written directly to the screen.
    fn run(mut s: Session, m: &mut Machine) -> (Vec<Mode>, Vec<String>) {
        let mut typer = Ghost::new(0);
        let mut input = String::new();
        let mut modes = vec![m.mode];
        let mut lines = Vec::new();
        let mut now = Instant::now();
        for _ in 0..100_000 {
            let done = s.tick(now, m, &mut input, &mut typer);
            if modes.last() != Some(&m.mode) {
                modes.push(m.mode);
            }
            m.queue.clear();
            lines.extend(
                (0..m.screen.rows)
                    .map(|y| {
                        m.screen.cells[y * m.screen.cols..(y + 1) * m.screen.cols]
                            .iter()
                            .map(|c| c.ch)
                            .collect::<String>()
                            .trim_end()
                            .to_owned()
                    })
                    .filter(|l| !l.is_empty()),
            );
            if done {
                return (modes, lines);
            }
            now += Duration::from_secs(1);
        }
        panic!("session never ended");
    }

    #[test]
    fn every_guest_session_ends_back_in_dos() {
        for guest in Guest::ALL {
            let mut director = Director::default();
            let mut m = machine();
            let session = director.launch(guest);
            assert_eq!(session.boot_choice(), (guest == Guest::Win95).then_some(1));
            let (modes, _) = run(session, &mut m);
            assert_eq!(modes.last(), Some(&Mode::Dos), "{guest:?}");
        }
    }

    #[test]
    fn linux_runs_four_commands_then_halts() {
        let mut director = Director::default();
        let session = director.launch(Guest::Linux);
        let count = |op: &Op| session.ops.iter().filter(|o| *o == op).count();
        assert_eq!(count(&Op::Run), UNIX_COMMANDS_PER_SESSION);
        assert_eq!(count(&Op::Line("System halted.".into())), 1);
        assert_eq!(director.unix_deck.len(), 55 - 4);
        let idle = director.idle(Mode::Linux, 0).unwrap();
        assert_eq!(idle.ops.iter().filter(|o| **o == Op::Run).count(), 5);
        assert!(director.idle(Mode::C64, 0).is_none());
    }

    #[test]
    fn ql_psion_demo_alternates() {
        let mut director = Director::default();
        let app = |s: Session| s.ops.iter().any(|o| *o == Op::QlType("EXEC_W mdv1_abacus"));
        let first = app(director.launch(Guest::Ql));
        assert_ne!(app(director.launch(Guest::Ql)), first);
        assert_eq!(app(director.launch(Guest::Ql)), first);
    }

    #[test]
    fn keys_end_c64_but_hand_over_the_shells() {
        let mut director = Director::default();
        for (guest, mode, escape, expected) in [
            (Guest::C64, Mode::C64, false, Mode::Dos),
            (Guest::Linux, Mode::Linux, false, Mode::Linux),
            (Guest::Ql, Mode::Ql, false, Mode::Ql),
            (Guest::Ql, Mode::Ql, true, Mode::Dos),
        ] {
            let mut m = machine();
            m.mode = mode;
            let mut input = "ls".to_owned();
            assert!(director.launch(guest).interrupt(&mut m, &mut input, escape));
            assert_eq!(m.mode, expected);
            assert!(input.is_empty());
        }
    }
}
