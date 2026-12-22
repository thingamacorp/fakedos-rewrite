use crate::{
    reference::Reference,
    screen::Screen,
    settings::Effect,
    vfs::{self, Filesystem},
};
use std::{
    collections::{BTreeMap, VecDeque},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[path = "apt_rows.rs"]
mod apt_rows;
#[path = "boot.rs"]
mod boot;
#[path = "dos_cmds.rs"]
mod dos_cmds;
use dos_cmds::PAGE_PROMPT;
#[path = "linux_cmds.rs"]
mod linux_cmds;
pub use linux_cmds::Cmatrix;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Dos,
    Linux,
    C64,
    Atari,
    Ql,
    Windows,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    Shell,
    Landmark,
    Defrag,
    Crash,
    Saver,
    Invaders,
    Tetris,
    Turbo,
}
#[derive(Clone, Debug)]
pub enum Action {
    BootMenu(u64),
    Line(String),
    Write(String),
    Clear,
    Delay(u64),
    /// The two keyboard-interruptible waits at bootDOSOnce 0x1000c1129..0x1000c1247.
    BootKeyDelay(u64),
    Color(u8, u8),
    At(usize, usize, String, u8, u8),
    Sound(String),
    Tone(f32, u64),
    SetActivity(Activity),
    Cursor(bool),
    /// Wait for a key, for at most this many real (not warp-scaled) ms.
    KeyWait(Option<u64>),
    /// Start or end a window in which keys act on the running output.
    Listen(Option<Interrupt>),
    /// A point where the original tests for a queued key.
    CheckKey,
    /// cmdType's page prompt: a key goes on; with autorun on it times out.
    PageWait,
    /// One frame per step; main.rs re-queues it until done or a key arrives.
    Cmatrix(Box<Cmatrix>),
    /// Move the output position, zero-based column and row.
    Goto(usize, usize),
    /// DOSSound.click 0x1000cd9a0.
    Click,
    /// DOSSound.queue: play after what is playing.
    QueueSound(String),
    /// Boot another system once everything queued before this has been shown.
    Boot(Mode),
    Quit,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pending {
    Format(String),
    Label(String),
    Delete(String),
    Date,
    Time,
    Password,
    DriveA,
}

/// What a key press does while a command's queued output is running. The
/// original polls its keyboard queue at these points; elsewhere keys wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interrupt {
    /// runBiosPost 0x1000bedf0 and its copy in bootDOSOnce: any key skips to the
    /// DOS banner (0x1000bfbdf).
    Post,
    /// debianBootSequence returns at once when runBiosPost does (0x1000556ab).
    LinuxPost,
    /// debianJournalctl stops after the current line (0x100057203).
    Output,
    /// debianAptInstall tests the queue in its three package loops (0x100059b9a,
    /// 0x10005a1c3, 0x10005a745).
    Apt,
    /// C64Session.checkKeys throws on Escape only (0x100054ce2).
    C64,
    /// cmdType's page prompt: q, Escape, Ctrl+C or the timeout quit (0x1000bac38).
    Pager,
}

pub fn scaled_delay(ms: u64, warp: u8) -> Duration {
    if warp >= 9 {
        Duration::ZERO
    } else {
        Duration::from_millis(((ms as f64 * (10 - warp) as f64 / 9.0) as u64).max(1))
    }
}

pub struct Machine {
    pub toggles: BTreeMap<String, bool>,
    pub screen: Screen,
    pub mode: Mode,
    pub activity: Activity,
    pub fs: Filesystem,
    pub reference: Reference,
    pub cwd: String,
    pub unix_cwd: String,
    pub unix_files: BTreeMap<String, String>,
    pub queue: VecDeque<Action>,
    /// Set while the running command polls the keyboard.
    pub listening: Option<Interrupt>,
    /// `Settings::muted`.
    pub muted: u16,
    key_pending: bool,
    /// The last command was typed by AutoMode (or asked for a demo), so full
    /// screen programs take their unattended paths.
    pub auto_mode: bool,
    pub warp: u8,
    pub pending: Option<Pending>,
    pub exited: bool,
    pub sound: bool,
    pub ghost: bool,
    pub history: Vec<String>,
    pub volume: String,
    pub serial: String,
    pub basic: BTreeMap<u32, String>,
    pub input_ready: bool,
    pub unix_fs: crate::unixfs::UnixFs,
    /// Random draws: `rng(&mut seed, n)` is in 0..n.
    pub rng: fn(&mut u64, u64) -> u64,
    pub seed: u64,
}

impl Machine {
    pub fn new(reference: Reference, fs: Filesystem) -> Self {
        // Do not invent Linux file contents here. set_unix_fs installs the
        // recovered [String:[UnixFile]] data before Linux commands are used.
        let unix_files = BTreeMap::new();
        Self {
            toggles: BTreeMap::from([
                ("BREAK".into(), true),
                ("LOG".into(), false),
                ("SAVER".into(), true),
            ]),
            screen: Screen::new(80, 25),
            mode: Mode::Dos,
            activity: Activity::Shell,
            fs,
            reference,
            cwd: "C:\\".into(),
            unix_cwd: "/root".into(),
            unix_files,
            queue: VecDeque::new(),
            listening: None,
            muted: 0,
            key_pending: false,
            auto_mode: false,
            warp: 5,
            pending: None,
            exited: false,
            sound: true,
            ghost: true,
            history: Vec::new(),
            volume: "MS-DOS".into(),
            serial: "1830-AZF7".into(),
            basic: BTreeMap::new(),
            input_ready: false,
            unix_fs: crate::unixfs::UnixFs::default(),
            rng: linux_cmds::xorshift,
            seed: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos() as u64,
        }
    }
    fn unix_entry(&self, path: &str) -> Option<&crate::unixfs::UnixEntry> {
        let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
        let parent = if parent.is_empty() { "/" } else { parent };
        self.unix_fs
            .directories
            .get(parent)?
            .iter()
            .find(|e| e.name == name)
    }
    pub fn set_unix_fs(&mut self, fs: crate::unixfs::UnixFs) {
        self.unix_files.clear();
        for (dir, entries) in &fs.directories {
            for e in entries {
                if let Some(content) = &e.content {
                    self.unix_files.insert(
                        format!("{}/{}", dir.trim_end_matches('/'), e.name),
                        content.clone(),
                    );
                }
            }
        }
        self.unix_fs = fs;
    }
    pub fn line(&mut self, text: impl Into<String>) {
        self.queue.push_back(Action::Line(text.into()));
    }
    pub fn delay(&mut self, ms: u64) {
        self.queue.push_back(Action::Delay(ms));
    }
    pub fn lines(&mut self, lines: impl IntoIterator<Item = String>) {
        for l in lines {
            self.line(l);
        }
    }
    pub fn prompt(&self) -> String {
        if let Some(pending) = &self.pending {
            return match pending {
                Pending::Format(_) => "Continue format (Y/N)? ".into(),
                Pending::Delete(_) => {
                    "All files in directory will be deleted! Are you sure (Y/N)? ".into()
                }
                Pending::Label(d) => format!("Enter volume label for drive {d} [max. 11 char.]: "),
                Pending::Date => "Enter new date (dd-mm-yy): ".into(),
                Pending::Time => "Enter new time: ".into(),
                Pending::Password => "Enter password: ".into(),
                Pending::DriveA => "Abort, Retry, Ignore?".into(),
            };
        }
        match self.mode {
            Mode::Dos => format!("{}>", self.cwd),
            Mode::Linux => format!(
                "root@srv-01:{}# ",
                if self.unix_cwd == "/root" {
                    "~"
                } else {
                    &self.unix_cwd
                }
            ),
            Mode::C64 => String::new(),
            Mode::Ql => "> ".into(),
            _ => String::new(),
        }
    }
    /// DOSLogic.playable(_:) 0x1000b26a0.
    pub fn playable(&self, effect: Effect) -> bool {
        self.muted & 1 << effect as u16 == 0
    }
    /// Queue a sound unless its switch is off.
    pub fn effect(&mut self, effect: Effect, sound: Action) {
        if self.playable(effect) {
            self.queue.push_back(sound);
        }
    }
    /// A key while `listening`; `quit` is q, Escape or Ctrl+C. Returns true if
    /// the key was used up.
    pub fn interrupt_key(&mut self, escape: bool, quit: bool) -> bool {
        let Some(kind) = self.listening else {
            return false;
        };
        match kind {
            Interrupt::Apt => {
                self.key_pending = true;
                return true;
            }
            Interrupt::C64 if !escape => return false,
            Interrupt::Pager if !quit => return false,
            Interrupt::C64 | Interrupt::Post => crate::guest::return_to_dos(self),
            Interrupt::LinuxPost => {
                self.queue.clear();
                self.unix_cwd = "/root".into();
                (self.screen.fg, self.screen.bg) = (7, 0);
                self.screen.cursor = true;
            }
            Interrupt::Output => self.queue.clear(),
            Interrupt::Pager => {
                // cmdType clears the prompt and ends with an empty line.
                self.queue.clear();
                self.write(&format!("\r{:w$}\r", "", w = PAGE_PROMPT.len()));
                self.line("");
            }
        }
        self.listening = None;
        true
    }
    /// An `Action::Listen` or `Action::CheckKey` reached by the frontend.
    pub fn listen(&mut self, kind: Option<Interrupt>) {
        self.listening = kind;
        self.key_pending = false;
    }
    pub fn check_key(&mut self) {
        if self.key_pending {
            self.queue.clear();
            self.listen(None);
        }
    }
    pub fn boot(&mut self, mode: Mode) {
        self.listen(None);
        self.mode = mode;
        self.activity = Activity::Shell;
        self.pending = None;
        self.queue.clear();
        self.input_ready = false;
        self.screen.fg = 7;
        self.screen.bg = 0;
        self.screen.cursor = true;
        self.screen.resize(80, 25);
        self.queue.push_back(Action::Clear);
        match mode {
            Mode::Dos => {
                self.cwd = "C:\\".into();
                self.dos_boot();
            }
            Mode::Linux => self.linux_boot(),
            Mode::C64 => {
                self.screen.fg = 14;
                self.screen.bg = 1;
                self.screen.resize(40, 25);
                self.queue.push_back(Action::Clear);
                self.queue.push_back(Action::Listen(Some(Interrupt::C64)));
                if self.replay_trace("c64") {
                    self.c64_return_to_dos();
                } else {
                    self.line("");
                    self.line("    **** COMMODORE 64 BASIC V2 ****");
                    self.line("");
                    self.line(" 64K RAM SYSTEM  38911 BASIC BYTES FREE");
                    self.line("");
                    self.line("READY.");
                }
            }
            Mode::Ql => {
                self.screen.resize(85, 25);
                self.screen.fg = 15;
                self.screen.bg = 0;
                self.line("Sinclair QL");
                self.line("Copyright 1983 Sinclair Research Ltd");
                self.line("");
                self.line("F1 ... monitor");
                self.line("F2 ... television");
                self.delay(1000);
                self.line("");
                self.line("SuperBASIC");
            }
            Mode::Atari | Mode::Windows => {
                self.delay(200);
            }
        }
    }
    fn version(&mut self) {
        self.line("Microsoft(R) MS-DOS(R) Version 4.0");
        self.line("             (C)Copyright Microsoft Corp 1981-1994.");
        self.line("");
    }
    pub fn replay_trace(&mut self, name: &str) -> bool {
        let Some(events) = self.reference.traces.get(name).cloned() else {
            return false;
        };
        for event in events {
            match event.kind.as_str() {
                "line" => self.line(event.text),
                "delay" => self.delay(event.ms),
                "type" => {
                    for ch in event.text.chars() {
                        if ch != '@' {
                            self.queue.push_back(Action::Write(ch.to_string()));
                        }
                        self.delay(100);
                    }
                    self.line("");
                }
                _ => {}
            }
        }
        true
    }
    pub fn command(&mut self, line: &str) {
        self.input_ready = false;
        self.auto_mode = false;
        self.listen(None);
        if let Some(pending) = self.pending.take() {
            self.confirm(pending, line);
            return;
        }
        if self.mode == Mode::Linux {
            // unixShell records the trimmed input before splitting it into the
            // command and args passed at 0x100086ff2.
            let trimmed = line.trim();
            if !trimmed.is_empty() && self.history.last().map(String::as_str) != Some(trimmed) {
                // unixShell 0x100086dd0 compares against the last history entry
                // and does not append a duplicate consecutive command.
                self.history.push(trimmed.to_owned());
            }
            let split = trimmed.find(char::is_whitespace);
            let (command, args) = match split {
                Some(i) => (&trimmed[..i], trimmed[i..].trim_start()),
                None => (trimmed, ""),
            };
            self.unix_execute(command, args);
            return;
        }
        let words = tokenize(line);
        if words.is_empty() {
            return;
        }
        self.history.push(line.into());
        let cmd = words[0].to_uppercase();
        let args = &words[1..];
        let arg = args.join(" ");
        if self.mode == Mode::Dos && !self.reference.dispatch.is_empty() {
            let record = self
                .reference
                .dispatch
                .iter()
                .find(|d| d.command == cmd)
                .cloned();
            match record {
                Some(record) if record.handler.is_none() => {
                    let parameter_dependent = matches!(cmd.as_str(), "REN" | "RENAME");
                    if !parameter_dependent || args.is_empty() {
                        for event in record.events {
                            match event.kind.as_str() {
                                "line" => self.line(event.text),
                                "clear" => self.queue.push_back(Action::Clear),
                                _ => {}
                            }
                        }
                        return;
                    }
                }
                None => {
                    self.line("Command or filename not found");
                    self.line("");
                    return;
                }
                _ => {}
            }
        }
        if cmd == "EXIT" && self.mode != Mode::Linux {
            if self.mode == Mode::Dos {
                self.exited = true;
            } else {
                self.boot(Mode::Dos);
            }
            return;
        }
        if cmd == "BOOT" && self.mode != Mode::Linux {
            self.cmd_boot(args);
            return;
        }
        match self.mode {
            Mode::C64 => {
                self.basic_command(line);
                return;
            }
            Mode::Ql => {
                self.ql_command(line);
                return;
            }
            _ => {}
        }
        match cmd.as_str() {
            "CLS" => self.queue.push_back(Action::Clear),
            "VER" => {
                // Inlined VER branch at 0x1000b5242 starts with a blank line.
                self.line("");
                self.version();
            }
            "HELP" => {
                self.line("For more information on a specific command, type HELP command-name");
                for (c, d) in self.reference.help.clone() {
                    self.line(format!("  {c:<10}{d}"));
                }
                self.line("");
            }
            "MEM" => {
                if !self.replay_trace("mem") {
                    self.lines(self.reference.mem.clone());
                }
            }
            "CHKDSK" => {
                if !self.replay_trace("chkdsk") {
                    self.lines(self.reference.chkdsk.clone());
                }
            }
            "VOL" => {
                self.line(format!(" Volume in drive C is {}", self.volume));
                self.line(format!(" Volume Serial Number is {}", self.serial));
                self.line("");
            }
            "DIR" => self.cmd_dir(args),
            "CD" | "CHDIR" => {
                if arg.is_empty() {
                    self.line(self.cwd.clone());
                    self.line("");
                } else {
                    let p = vfs::normalize(&self.cwd, &arg);
                    if self.fs.directories.contains_key(&p) {
                        self.cwd = p;
                    } else {
                        self.line("Invalid directory");
                    }
                }
            }
            "TYPE" => self.cmd_type(&arg),
            "TREE" => {
                self.line(format!("Directory PATH listing for Volume {}", self.volume));
                self.line(format!("Volume Serial Number is {}", self.serial));
                self.line("C:\\");
                let children = self.fs.children.get("C:\\").cloned().unwrap_or_default();
                self.draw_tree("C:\\", &children, "");
                self.line("");
            }
            "COPY" => self.cmd_transfer(args, false),
            "MOVE" | "REN" | "RENAME" => self.cmd_transfer(args, true),
            "DEL" | "ERASE" => self.cmd_del(args),
            "FORMAT" => {
                if arg.is_empty() {
                    self.line("Required parameter missing");
                } else {
                    let drive = arg.chars().take(2).collect::<String>().to_uppercase();
                    self.line(format!(
                        "WARNING: All data on drive {drive} will be deleted!"
                    ));
                    self.pending = Some(Pending::Format(drive));
                }
            }
            "ECHO" => {
                // cmdEcho (0x1000b7470) joins parameters with spaces and always
                // finishes with a blank line; with none it reports echo state.
                if args.is_empty() {
                    self.line("ECHO is on");
                } else {
                    self.line(args.join(" "));
                }
                self.line("");
            }
            "PATH" => {
                self.line("PATH=C:\\WINDOWS;C:\\WINDOWS\\COMMAND;C:\\DOS");
                self.line("");
            }
            "SET" => {
                if args.is_empty() {
                    // cmdSet (0x1000b7540) uses the Swift strings at
                    // literal-target + 32, in this exact order.
                    for s in [
                        "COMSPEC=C:\\COMMAND.COM",
                        "PATH=C:\\WINDOWS;C:\\WINDOWS\\COMMAND;C:\\DOS",
                        "PROMPT=$p$g",
                        "TEMP=C:\\WINDOWS\\TEMP",
                        "TMP=C:\\WINDOWS\\TEMP",
                        "BLASTER=A220 I7 D1 T4",
                    ] {
                        self.line(s);
                    }
                }
                // cmdSet returns immediately after the final blank line when
                // parameters are present; it does not echo them.
                self.line("");
            }
            "DATE" | "TIME" => {
                self.line(format!(
                    "Current {} is {}",
                    cmd.to_lowercase(),
                    if cmd == "DATE" {
                        crate::clock::now().dos_date()
                    } else {
                        crate::clock::now().dos_time()
                    }
                ));
                self.pending = Some(if cmd == "DATE" {
                    Pending::Date
                } else {
                    Pending::Time
                });
            }
            "WARP" => {
                if arg.is_empty() {
                    self.line(format!("Current warp factor: {}", self.warp));
                } else if let Ok(n) = arg.parse::<u8>() {
                    if (1..=9).contains(&n) {
                        self.warp = n;
                        self.line(format!("Warp factor set to {n}"));
                    } else {
                        self.line(format!("Invalid parameter - {arg}"));
                    }
                } else {
                    self.line(format!("Invalid parameter - {arg}"));
                }
            }
            "SOUND" => {
                self.sound = !self.sound;
                self.line(format!(
                    "Sound is {}",
                    if self.sound { "ON" } else { "OFF" }
                ));
                self.line("");
            }
            "AUTORUN" => {
                self.ghost = !self.ghost;
                self.line(format!(
                    "Autorun is {}",
                    if self.ghost { "ON" } else { "OFF" }
                ));
                self.line("");
            }
            "BREAK" | "LOG" | "SAVER" => {
                let value = self.toggles.entry(cmd.clone()).or_insert(false);
                *value = !*value;
                let text = if *value { "ON" } else { "OFF" };
                self.line(format!("{cmd} is {text}"));
                self.line("");
            }
            "RUNSAVER" => self.queue.push_back(Action::SetActivity(Activity::Saver)),
            "A:" => self.cmd_drive_a(),
            // cmdLandmark takes only `autoMode` (0x1000b5a82): the switches its
            // title screen lists (/b /nv /q /xx) do nothing in the original.
            "LM" | "LANDMARK" => self
                .queue
                .push_back(Action::SetActivity(Activity::Landmark)),
            "FDOS" => self.cmd_fdos(),
            "REALVER" => self.cmd_realver(),
            "DEFRAG" | "DEFRAG.EXE" => self.queue.push_back(Action::SetActivity(Activity::Defrag)),
            "CRASH" => self.queue.push_back(Action::SetActivity(Activity::Crash)),
            "PENTAGON" => self.cmd_pentagon(),
            "ATA" | "ATA.EXE" => self.boot(Mode::Atari),
            "QL" | "QL.EXE" => self.boot(Mode::Ql),
            "FI" | "FI.EXE" | "FAKEINV" => self
                .queue
                .push_back(Action::SetActivity(Activity::Invaders)),
            "FT" | "FT.EXE" | "FAKETRIS" => {
                // cmdFaketris 0x10006d1a2: "AUTO" or "AUTORUN" starts the bot.
                self.auto_mode = args
                    .first()
                    .is_some_and(|a| ["AUTO", "AUTORUN"].contains(&a.to_uppercase().as_str()));
                self.queue.push_back(Action::SetActivity(Activity::Tetris))
            }
            "TURBO" | "TURBO.EXE" | "TP" | "TPC" => {
                self.queue.push_back(Action::SetActivity(Activity::Turbo))
            }
            "PRINT" => {
                self.line("Resident part of PRINT is loaded");
                self.line("Printer queue is empty");
            }
            "MODE" => self.cmd_mode(args),
            "HDD" => self.line("HDD is ON! But hey, the function is disabled permanently!"),
            _ => self.line("Command or filename not found"),
        }
    }
    pub fn ghost_command(&mut self, line: &str) {
        // Original AutoMode has its own scripted responses; do not destructively
        // change the virtual user's files while demonstrating COPY/MOVE/DEL.
        let original_fs = self.fs.clone();
        self.command(line);
        self.auto_mode = true;
        self.fs = original_fs;
        if let Some(pending) = self.pending.take() {
            match pending {
                // cmdDate_auto 0x1000b6f00 prints the prompt without reading.
                Pending::Date => {
                    self.line("Enter new date (dd-mm-yy): ");
                    self.line("");
                }
                Pending::Time => {
                    self.line("Enter new time: ");
                    self.line("");
                }
                Pending::Format(_) => {
                    self.confirm(Pending::Format("A:".into()), "y");
                    self.pending = None;
                }
                Pending::Password => {
                    self.pentagon_auto_password();
                    self.confirm(Pending::Password, "");
                }
                _ => {}
            }
        }
    }
    /// drawTree (0x1000bbcb0): recursively walk the recovered child arrays.
    /// The original literals are À/Ã/Ä/³, which its screen takes as the CP437
    /// codes for └ ├ ─ │. It waits 50 ms after each emitted entry.
    fn draw_tree(&mut self, path: &str, children: &[String], prefix: &str) {
        for (index, name) in children.iter().enumerate() {
            let last = index + 1 == children.len();
            let connector = if last { "└" } else { "├" };
            self.line(format!("{prefix}{connector}───{name}"));
            self.delay(50);
            let child_path = if path == "C:\\" {
                format!("{path}{name}")
            } else {
                format!("{path}\\{name}")
            };
            let grandchildren = self
                .fs
                .children
                .get(&child_path)
                .cloned()
                .unwrap_or_default();
            let next_prefix = format!("{prefix}{}", if last { "    " } else { "│   " });
            self.draw_tree(&child_path, &grandchildren, &next_prefix);
        }
    }
    fn confirm(&mut self, pending: Pending, line: &str) {
        match pending {
            Pending::Format(d) => {
                if line.trim().eq_ignore_ascii_case("y") {
                    self.queue
                        .push_back(Action::Sound("floppy_calibrate_short".into()));
                    for n in 0..=100 {
                        self.queue
                            .push_back(Action::Write(format!("\r{n}% formatted")));
                        let ms = 50 + self.random(151);
                        self.delay(ms);
                    }
                    self.line("");
                    self.line("Format complete.");
                    self.line("");
                    self.pending = Some(Pending::Label(d));
                } else {
                    self.line("");
                }
            }
            // cmdFormat 0x1000bc3c0, after the label prompt.
            Pending::Label(_) => {
                if !line.is_empty() {
                    let label = line.chars().take(11).collect::<String>().to_uppercase();
                    self.volume = label.trim().to_owned();
                    self.line(format!("Volume label: {}", self.volume));
                }
                self.line("");
            }
            Pending::Delete(p) => {
                if line.trim().eq_ignore_ascii_case("y") {
                    self.delete_files(&p);
                }
            }
            Pending::Password => self.pentagon_refuse(),
            // cmdDriveA 0x1000b67ff..0x1000b68d0: R tries again.
            Pending::DriveA => {
                if line.trim().eq_ignore_ascii_case("r") {
                    self.cmd_drive_a();
                } else {
                    self.line("");
                }
            }
            Pending::Date | Pending::Time => {}
        }
    }
    fn unix_path(&self, arg: &str) -> String {
        // resolveUnixPath 0x100093810: an absolute path is returned unchanged;
        // ".." deletes the last component; "." and "./" append to the base;
        // other relative paths append and are normalized by normalizePath.
        let arg = arg.trim();
        let full = if arg.starts_with('/') {
            arg.to_owned()
        } else if arg == "~" || arg.is_empty() {
            "/root".into()
        } else if arg == ".." {
            let mut parts: Vec<&str> = self.unix_cwd.split('/').filter(|p| !p.is_empty()).collect();
            parts.pop();
            format!("/{}", parts.join("/"))
        } else if arg == "." || arg == "./" {
            self.unix_cwd.clone()
        } else {
            format!("{}/{}", self.unix_cwd.trim_end_matches('/'), arg)
        };
        let mut parts = Vec::new();
        for p in full.split('/') {
            match p {
                "" | "." => {}
                ".." => {
                    parts.pop();
                }
                _ => parts.push(p),
            }
        }
        format!("/{}", parts.join("/"))
    }
    fn boot_after_queue(&mut self, mode: Mode) {
        let pending = std::mem::take(&mut self.queue);
        self.boot(mode);
        let booted = std::mem::replace(&mut self.queue, pending);
        self.queue.extend(booted);
    }
    // unixRebootSequence 0x1000870b0
    fn unix_reboot_sequence(&mut self, halt: bool) {
        self.line("");
        self.line(format!(
            "Broadcast message from root@srv-01 (pts/0) ({}):",
            unix_date_string(false)
        ));
        self.line("");
        self.line(if halt {
            "The system is going down for halt NOW!"
        } else {
            "The system is going down for reboot NOW!"
        });
        self.delay(0x4b0);
        self.line("");
        let last = if halt { "Halt." } else { "Reboot." };
        let jobs: [(&str, &str); 15] = [
            ("Stopped", "Cron daemon."),
            ("Stopped", "OpenBSD Secure Shell server."),
            ("Stopped", "User Login Management."),
            ("Stopped", "nginx - high performance web server."),
            ("Stopped", "Postfix Mail Transport Agent."),
            ("Stopped", "Network Time Synchronization."),
            ("Stopped", "D-Bus System Message Bus."),
            ("Stopped", "Daily Cleanup of Temporary Directories."),
            ("Stopped", "Daily apt download activities."),
            ("Stopped target", "Multi-User System."),
            ("Stopped target", "Basic System."),
            ("Stopped", "Journal Service."),
            ("Reached target", "Shutdown."),
            ("Reached target", "Final Step."),
            ("Reached target", last),
        ];
        for (a, b) in jobs {
            self.queue.push_back(Action::Write("[  ".into()));
            self.queue.push_back(Action::Color(10, 0));
            self.queue.push_back(Action::Write("OK".into()));
            self.queue.push_back(Action::Color(7, 0));
            self.queue.push_back(Action::Write(format!("  ] {a} {b}")));
            self.line("");
            // 0x1000877df: 0x3c + SystemRandomNumberGenerator.next(upperBound: 0x65)
            let n = self.random(0x65);
            self.delay(0x3c + n);
        }
        self.delay(0x12c);
        self.line("Sending SIGTERM to remaining processes...");
        self.delay(0x1c2);
        self.line("Unmounting file systems.");
        self.delay(0x190);
        self.line("[  OK  ] Unmounted /var.");
        self.delay(0x78);
        self.line("[  OK  ] Unmounted /tmp.");
        self.delay(0x78);
        self.line("[  OK  ] Unmounted /home.");
        self.delay(0x12c);
        if halt {
            self.line("Power down.");
            self.delay(0xdac);
        } else {
            self.line("Restarting system.");
            self.delay(0x5dc);
        }
    }
    fn unix_execute(&mut self, command: &str, args: &str) {
        // Evidence: unixShell 0x100086ff2 and unixExecuteCommand 0x100088db0.
        // The dispatcher lowercases and whitespace-trims the command, then uses
        // the remaining argument string. History is updated by the shell before
        // this call; keep the current command() history behavior for now.
        let command = command.trim().to_lowercase();
        if command.is_empty() {
            return;
        }
        if !self.reference.unix_dispatch.commands.is_empty()
            && !self.reference.unix_dispatch.commands.contains(&command)
        {
            self.line(format!("bash: {command}: command not found"));
            return;
        }
        self.unix_command(&command.to_uppercase(), args);
    }
    fn unix_command(&mut self, cmd: &str, arg: &str) {
        let lower = cmd.to_lowercase();
        if !self.reference.unix_dispatch.commands.is_empty()
            && !self.reference.unix_dispatch.commands.contains(&lower)
        {
            self.line(format!("bash: {lower}: command not found"));
            return;
        }
        if self.linux_command(cmd, arg) {
            return;
        }
        if !matches!(cmd, "PWD" | "HISTORY") {
            // The original's ss handler ignores arguments. ip selects a fixed
            // address/link or route response by its first whitespace token.
            // Bounded UnixTrace probes covered aliases and additional tokens.
            let trace_args = match lower.as_str() {
                "ss" => Some(""),
                "ip" => match arg.split_whitespace().next().unwrap_or("") {
                    "" | "a" | "addr" | "address" | "l" | "link" => Some(""),
                    "r" | "route" => Some("route"),
                    _ => None,
                },
                _ => None,
            };
            let trace =
                self.reference
                    .unix_dispatch
                    .responses
                    .iter()
                    .find(|r| r.command == lower && r.args == arg && r.unresolved.is_none())
                    .or_else(|| {
                        trace_args.and_then(|a| {
                            self.reference.unix_dispatch.responses.iter().find(|r| {
                                r.command == lower && r.args == a && r.unresolved.is_none()
                            })
                        })
                    })
                    .cloned();
            if let Some(trace) = trace {
                let link_only =
                    lower == "ip" && matches!(arg.split_whitespace().next(), Some("l" | "link"));
                for (index, event) in trace.events.into_iter().enumerate() {
                    // unixIp's link branch emits only the interface and link
                    // rows (indices 0, 1, 6, 7 in the recovered addr trace).
                    if link_only && !matches!(index, 0 | 1 | 6 | 7) {
                        continue;
                    }
                    match event.kind.as_str() {
                        "line" => self.line(event.text.replace("12:34:56", &time_string())),
                        "clear" => self.queue.push_back(Action::Clear),
                        "delay" => self.delay(event.ms),
                        _ => {}
                    }
                }
                return;
            }
        }
        match cmd {
            "CLEAR" => self.queue.push_back(Action::Clear),
            "PWD" => self.line(self.unix_cwd.clone()),
            "WHOAMI" => self.line("root"),
            "HOSTNAME" => self.line("srv-01"),
            "UNAME" => {
                // unixExecuteCommand 0x100089564: -a is checked first, then
                // -r, -n, -m and -s. Other arguments fall back to "Linux".
                let text = if arg.contains("-a") {
                    "Linux srv-01 6.1.0-13-amd64 #1 SMP PREEMPT_DYNAMIC Debian 6.1.55-1 (2023-09-29) x86_64 GNU/Linux"
                } else if arg.contains("-r") {
                    "6.1.0-13-amd64"
                } else if arg.contains("-n") {
                    "srv-01"
                } else if arg.contains("-m") {
                    "x86_64"
                } else {
                    "Linux"
                };
                self.line(text);
            }
            "ID" => self.line("uid=0(root) gid=0(root) groups=0(root)"),
            "LS" => {
                // unixLs parses each whitespace token after an optional '-'
                // prefix. Flags are only recognized in those option tokens;
                // pathnames are not searched for the letters 'a' or 'l'.
                let mut options = Vec::new();
                let mut path = None;
                for token in arg.split_whitespace() {
                    if let Some(flag) = token.strip_prefix('-') {
                        options.extend(flag.chars());
                    } else if path.is_none() {
                        path = Some(self.unix_path(token));
                    }
                }
                let path = path.unwrap_or_else(|| self.unix_cwd.clone());
                let hidden = options.contains(&'a');
                let long = options.contains(&'l');
                if let Some(files) = self.unix_fs.directories.get(&path).cloned() {
                    let files = files
                        .iter()
                        .filter(|f| hidden || !f.name.starts_with('.'))
                        .collect::<Vec<_>>();
                    if long {
                        self.line(format!("total {}", files.len() * 4));
                        for f in files {
                            self.line(format!(
                                "{} 1 root root {:>8} Mar 15 10:22 {}",
                                f.permissions, f.size, f.name
                            ));
                        }
                    } else {
                        self.line(
                            files
                                .iter()
                                .map(|f| f.name.clone())
                                .collect::<Vec<_>>()
                                .join("  "),
                        );
                    }
                    return;
                }
                // unixLs 0x10008b3e2 builds "ls: " + path + the Swift string
                // at 0x1001496c0 (": No such file or directory").
                self.line(format!("ls: {}: No such file or directory", path));
            }
            "CD" => {
                let p = self.unix_path(&arg);
                // unixCd checks the parent's UnixFile array and requires the
                // directory flag; a regular file is not a valid destination.
                let (parent, name) = p.rsplit_once('/').unwrap_or(("/", p.as_str()));
                let parent = if parent.is_empty() { "/" } else { parent };
                let is_dir =
                    self.unix_fs.directories.get(parent).is_some_and(|entries| {
                        entries.iter().any(|e| e.directory && e.name == name)
                    }) || self.unix_fs.directories.contains_key(&p);
                if is_dir {
                    self.unix_cwd = p;
                } else {
                    self.line(format!("bash: cd: {arg}: No such file or directory"));
                }
            }
            "CAT" => {
                // unixCat 0x10008c320 handles one argument string; it does not
                // implement head/tail/less/more aliases.
                if arg.trim().is_empty() {
                    self.line("cat: missing operand");
                } else {
                    let p = self.unix_path(arg.trim());
                    let content = self.unix_entry(&p).and_then(|e| e.content.clone());
                    match content {
                        Some(t) if !t.is_empty() => self.lines(t.lines().map(str::to_owned)),
                        Some(_) => self.line(format!("cat: {}: No content available", arg.trim())),
                        None => {
                            self.line(format!("cat: {}: No such file or directory", arg.trim()))
                        }
                    }
                }
            }
            "GREP" => {
                // unixGrep 0x10008e520 requires exactly two whitespace-separated
                // fields: pattern and file. Its usage error is at 0x10008e7fe.
                let fields: Vec<&str> = arg.split_whitespace().collect();
                if fields.len() != 2 {
                    // The generated literal-pool labels are unreliable; the
                    // length/tagged-address pair selects this Swift string.
                    self.line("Usage: grep PATTERN FILE");
                } else {
                    let pattern = fields[0].to_lowercase();
                    let p = self.unix_path(fields[1]);
                    match self.unix_entry(&p).and_then(|e| e.content.clone()) {
                        Some(t) if !t.is_empty() => self.lines(
                            t.lines()
                                .filter(|l| l.to_lowercase().contains(&pattern))
                                .map(str::to_owned),
                        ),
                        Some(_) => self.line(format!("grep: {}: No content available", fields[1])),
                        None => {
                            self.line(format!("grep: {}: No such file or directory", fields[1]))
                        }
                    }
                }
            }
            "ECHO" => {
                // Evidence: dispatcher 0x10008a336-0x10008a55f replaces $HOME,
                // $PATH, $USER and $HOSTNAME in the argument string in that order.
                let text = arg
                    .replace("$HOME", "/root")
                    .replace(
                        "$PATH",
                        "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin",
                    )
                    .replace("$USER", "root")
                    .replace("$HOSTNAME", "srv-01");
                self.line(text);
            }
            // unixExecuteCommand 0x100089a58 uses NSDateFormatter with
            // "EEE MMM dd HH:mm:ss zzz yyyy"; zone formatting remains a port
            // limitation because the original uses the host locale/timezone.
            "DATE" => self.line(unix_date_string(true)),
            "HISTORY" => {
                // The dispatcher's history branch is at 0x10008a60b. It prints
                // each entry from the shell's history array, prefixed by its
                // one-based index and two spaces. Do not print the `history`
                // command itself unless the shell history contains it.
                for (i, l) in self.history.clone().into_iter().enumerate() {
                    self.line(format!("{}  {l}", i + 1));
                }
            }
            "UPTIME" | "W" => {
                self.line(format!(
                    " {} up 3 days, 14:23,  1 user,  load average: 0.08, 0.12, 0.15",
                    time_string()
                ));
                if cmd == "W" {
                    self.line(
                        "USER     TTY      FROM             LOGIN@   IDLE   JCPU   PCPU WHAT",
                    );
                    self.line(
                        "root     pts/0    192.168.1.42     09:15    0.00s  0.12s  0.01s -bash",
                    );
                }
            }
            "WHO" => self.line("root     pts/0        2026-04-07 09:15 (192.168.1.42)"),
            "FREE" => {
                self.line("               total        used        free      shared  buff/cache   available");
                if arg.contains("-h") {
                    self.line("Mem:           1.9Gi       412Mi       512Mi        24Mi       1.0Gi       1.4Gi");
                    self.line("Swap:          512Mi          0B       512Mi");
                } else {
                    self.line("Mem:         2039528      421888      524800       24576     1092840     1455208");
                    self.line("Swap:         524284           0      524284");
                }
            }
            "DF" => {
                let human = arg.contains("-h");
                let rows: &[&str] = if human {
                    &[
                        "Filesystem     Size  Used Avail Use% Mounted on",
                        "udev           976M     0  976M   0% /dev",
                        "tmpfs          200M  592K  199M   1% /run",
                        "/dev/vda1       80G   12G   65G  16% /",
                        "tmpfs          996M     0  996M   0% /dev/shm",
                        "tmpfs          5.0M     0  5.0M   0% /run/lock",
                        "tmpfs          200M     0  200M   0% /run/user/0",
                    ]
                } else {
                    &[
                        "Filesystem     1K-blocks  Used Avail Use% Mounted on",
                        "udev            999500       0    999500   0% /dev",
                        "tmpfs           204536     592    203944   1% /run",
                        "/dev/vda1     82042128 12384516  68238308  16% /",
                        "tmpfs          1019764       0   1019764   0% /dev/shm",
                    ]
                };
                self.lines(rows.iter().map(|s| s.to_string()));
            }
            "IFCONFIG" => {
                self.line("");
                self.line("Command 'ifconfig' not found, but can be installed with:");
                self.line("apt install net-tools");
                self.line("");
            }
            "IP" => {
                let object = arg.split_whitespace().next().unwrap_or("");
                self.line(format!("Object \"{object}\" is unknown, try \"ip help\"."));
            }
            // unixExecuteCommand 0x100089102 calls exitPasswordAccepted 0x1000c6b50,
            // which accepts at once when DOSLogic+0x130 is empty (default, init
            // 0x1000b2954; only a config PASSWORD= line sets it, not modelled).
            // Then: writeln("logout"), mydelay(0x12c), doExit (0x100089112-0x10008913d).
            "EXIT" | "LOGOUT" => {
                self.line("logout");
                self.delay(300);
                self.queue.push_back(Action::Quit);
            }
            // 0x10008aaec/0x10008ab5b: flush keyboard, unixRebootSequence(halt:). reboot
            // then sets flag 0x5b so cmdBootUnix (0x100085f2b) boots Linux again; shutdown
            // sets 0x5a and cmdBootUnix falls through to bootDOSOnce.
            "REBOOT" => {
                self.unix_reboot_sequence(false);
                self.boot_after_queue(Mode::Linux);
            }
            "SHUTDOWN" => {
                self.unix_reboot_sequence(true);
                self.boot_after_queue(Mode::Dos);
            }
            "RM" | "RMDIR" | "MKDIR" | "TOUCH" | "CHMOD" | "CHOWN" => {
                self.line(format!("{}: Operation not permitted", cmd.to_lowercase()))
            }
            // The original dispatcher recognizes vi/vim/nano but not these
            // aliases; leave them to the command-not-found fallback.
            "VI" | "VIM" | "NANO" => self.line(format!(
                "{}: not available in this session",
                cmd.to_lowercase()
            )),
            "SU" => self.line("Already running as root"),
            _ => self.line(format!("bash: {}: command not found", cmd.to_lowercase())),
        }
    }
    fn basic_command(&mut self, line: &str) {
        let words = tokenize(line);
        if words.is_empty() {
            return;
        }
        let cmd = words[0].to_uppercase();
        let rest = words[1..].join(" ");
        if let Ok(n) = cmd.parse::<u32>() {
            if rest.is_empty() {
                self.basic.remove(&n);
            } else {
                self.basic.insert(n, rest);
            }
            return;
        }
        match cmd.as_str() {
            "LIST" => {
                for (n, l) in self.basic.clone() {
                    self.line(format!("{n} {l}"));
                }
            }
            "NEW" => self.basic.clear(),
            "PRINT" | "?" => {
                self.line(rest.trim_matches('"'));
            }
            "RUN" => {
                let program = self.basic.clone();
                let repeat = program
                    .values()
                    .find_map(|l| {
                        l.to_uppercase()
                            .split(" TO ")
                            .nth(1)
                            .and_then(|s| s.trim().parse::<usize>().ok())
                    })
                    .unwrap_or(1)
                    .min(100);
                for _ in 0..repeat {
                    for l in program.values() {
                        if let Some(t) = l
                            .strip_prefix("PRINT ")
                            .or_else(|| l.strip_prefix("print "))
                        {
                            self.line(t.trim_matches('"'));
                            self.delay(70);
                        }
                    }
                }
            }
            "LOAD" => {
                self.line("SEARCHING FOR *");
                self.delay(800);
                self.line("?FILE NOT FOUND ERROR");
            }
            "SYS" => {
                self.boot(Mode::Dos);
                return;
            }
            _ => self.line("?SYNTAX ERROR"),
        }
        self.line("READY.");
    }
    fn ql_command(&mut self, line: &str) {
        let upper = line.to_uppercase();
        if upper == "CALL 0" {
            self.boot(Mode::Dos);
            return;
        }
        if upper.starts_with("PRINT ") {
            self.line(line[6..].trim_matches('"'));
        } else if upper == "CLS" {
            self.queue.push_back(Action::Clear);
        } else if upper.starts_with("DIR") {
            for s in ["MDV1_", "boot", "easel", "abacus", "quill", "archive"] {
                self.line(s);
            }
        } else {
            self.line("bad name");
        }
    }
}

pub fn tokenize(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    for c in line.chars() {
        if c == '"' {
            quoted = !quoted;
            word.push(c);
        } else if c.is_whitespace() && !quoted {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
        } else {
            word.push(c);
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}
/// Local "HH:mm:ss".
pub fn time_string() -> String {
    crate::clock::now().time()
}
/// The current time as "EEE MMM dd HH:mm:ss [zzz] yyyy".
pub fn unix_date_string(zone: bool) -> String {
    crate::clock::now().unix(zone)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn machine() -> Machine {
        Machine::new(Reference::default(), Filesystem::default())
    }
    #[test]
    fn original_warp_formula() {
        assert_eq!(scaled_delay(900, 1), Duration::from_millis(900));
        assert_eq!(scaled_delay(900, 5), Duration::from_millis(500));
        assert_eq!(scaled_delay(900, 9), Duration::ZERO);
    }
    #[test]
    fn dos_boot_driver_messages_follow_recovered_delays() {
        let mut m = machine();
        m.boot(Mode::Dos);
        let actions: Vec<_> = m.queue.iter().collect();
        let menu = actions
            .iter()
            .position(|a| matches!(a, Action::BootMenu(_)))
            .unwrap();
        // Row 24 is cleared, then two interruptible waits around the clear.
        assert!(matches!(actions[menu + 1], Action::At(0, 23, s, ..) if s.trim().is_empty()));
        assert!(matches!(actions[menu + 2], Action::BootKeyDelay(2000)));
        assert!(matches!(actions[menu + 3], Action::Clear));
        assert!(matches!(actions[menu + 4], Action::Goto(0, 2)));
        assert!(matches!(actions[menu + 5], Action::BootKeyDelay(2000)));
        assert!(matches!(actions[menu + 6], Action::Line(s) if s == "Keyboard driver loaded."));
        assert!(matches!(actions[menu + 16], Action::Delay(100)));
        assert!(matches!(actions[menu + 17], Action::Line(s) if s == "DOSKEY installed."));
    }

    #[test]
    fn format_requires_argument() {
        let mut m = machine();
        m.command("format");
        assert_eq!(m.pending, None);
    }
    #[test]
    fn format_is_only_simulation() {
        let mut m = machine();
        m.command("format c:");
        assert!(matches!(m.pending, Some(Pending::Format(_))));
        m.command("n");
        assert_eq!(m.pending, None);
    }
    #[test]
    fn warp_rejects_invalid() {
        let mut m = machine();
        for c in ["warp 0", "warp 10", "warp x"] {
            m.command(c);
            assert_eq!(m.warp, 5);
        }
    }
    #[test]
    fn commands_cannot_spawn_host_process() {
        let mut m = machine();
        m.command("/bin/sh -c 'rm anything'");
        assert!(
            matches!(m.queue.back(),Some(Action::Line(s)) if s=="Command or filename not found")
        );
    }
    #[test]
    fn basic_program_stored() {
        let mut m = machine();
        m.boot(Mode::C64);
        m.command("10 PRINT \"HELLO\"");
        assert_eq!(m.basic.get(&10).unwrap(), "PRINT \"HELLO\"");
    }
    fn lines_of(m: &Machine) -> Vec<String> {
        m.queue
            .iter()
            .filter_map(|a| {
                if let Action::Line(s) = a {
                    Some(s.clone())
                } else {
                    None
                }
            })
            .collect()
    }
    #[test]
    fn linux_exit_logs_out_without_password_prompt() {
        // exitPasswordAccepted returns true at once for the default empty password (0x1000c6f99).
        let mut m = machine();
        m.mode = Mode::Linux;
        m.command("exit");
        assert!(m.pending.is_none());
        assert_eq!(lines_of(&m), ["logout"]);
        assert!(matches!(m.queue.back(), Some(Action::Quit)));
    }
    #[test]
    fn linux_shutdown_runs_original_sequence() {
        let mut m = machine();
        m.mode = Mode::Linux;
        m.command("shutdown");
        let l = lines_of(&m);
        assert!(l
            .iter()
            .any(|s| s == "The system is going down for halt NOW!"));
        assert!(l.iter().any(|s| s == "[  OK  ] Unmounted /home."));
        assert!(l.iter().any(|s| s == "Power down."));
        assert!(!l.iter().any(|s| s == "Restarting system."));
    }
    #[test]
    fn linux_reboot_restarts_linux() {
        let mut m = machine();
        m.mode = Mode::Linux;
        m.command("reboot");
        assert!(lines_of(&m).iter().any(|s| s == "Restarting system."));
        assert!(m
            .queue
            .iter()
            .any(|a| matches!(a, Action::At(0, 1, s, ..) if s.starts_with("GNU GRUB"))));
    }
    fn linux_output(m: &mut Machine, line: &str) -> Vec<String> {
        m.mode = Mode::Linux;
        m.queue.clear();
        m.command(line);
        lines_of(m)
    }
    #[test]
    fn linux_dispatcher_is_case_insensitive_and_splits_args() {
        let mut m = machine();
        assert_eq!(linux_output(&mut m, "  PWD  ignored "), ["/root"]);
        assert_eq!(linux_output(&mut m, "UNAME -r"), ["6.1.0-13-amd64"]);
        assert_eq!(linux_output(&mut m, "uname -n"), ["srv-01"]);
        assert_eq!(linux_output(&mut m, "uname -m"), ["x86_64"]);
        assert_eq!(linux_output(&mut m, "uname -s"), ["Linux"]);
        assert_eq!(linux_output(&mut m, "uname -x"), ["Linux"]);
        assert_eq!(
            linux_output(&mut m, "sudo ls"),
            ["bash: sudo: command not found"]
        );
        assert_eq!(
            linux_output(&mut m, "mv a b"),
            ["bash: mv: command not found"]
        );
        assert_eq!(
            linux_output(&mut m, "halt"),
            ["bash: halt: command not found"]
        );
    }
    #[test]
    fn linux_options_follow_traced_substring_checks() {
        let mut m = machine();
        assert!(linux_output(&mut m, "uname -r -a")[0].starts_with("Linux srv-01"));
        assert!(linux_output(&mut m, "uname -ar")[0].starts_with("Linux srv-01"));
        assert!(linux_output(&mut m, "df --help")[0].contains("Size"));
        assert!(linux_output(&mut m, "free --help")[1].contains("1.9Gi"));
        assert_eq!(
            linux_output(&mut m, "ip bogus extra"),
            ["Object \"bogus\" is unknown, try \"ip help\"."]
        );
        assert_eq!(
            linux_output(&mut m, "apt bogus extra"),
            ["E: Invalid operation bogus"]
        );
    }
    #[test]
    fn linux_apt_update_and_list_match_traces() {
        let mut m = machine();
        assert_eq!(linux_output(&mut m, "apt update"), apt_rows::UPDATE);
        assert_eq!(linux_output(&mut m, "apt-get update -y"), apt_rows::UPDATE);
        assert_eq!(
            linux_output(&mut m, "apt list"),
            [
                "Listing... Done",
                "(showing 50000+ packages — use --installed or --upgradable)",
            ]
        );
        let mut installed = vec!["Listing... Done"];
        installed.extend_from_slice(apt_rows::INSTALLED);
        assert_eq!(linux_output(&mut m, "apt list --installed"), installed);
        let mut upgradable = vec!["Listing... Done"];
        upgradable.extend_from_slice(apt_rows::UPGRADABLE);
        assert_eq!(
            linux_output(&mut m, "apt list --installed --upgradable"),
            upgradable
        );
    }
    #[test]
    fn linux_apt_remove_replays_recovered_response() {
        let mut m = machine();
        for (command, package) in [
            ("apt remove", ""),
            ("apt remove bash", "bash"),
            ("apt-get remove  curl   vim", "curl   vim"),
            ("apt remove -y curl", "-y curl"),
        ] {
            assert_eq!(
                linux_output(&mut m, command),
                [
                    "Reading package lists... Done".to_string(),
                    "Building dependency tree... Done".to_string(),
                    "Reading state information... Done".to_string(),
                    format!("E: Unable to locate package {package}"),
                ]
            );
        }
    }
    #[test]
    fn linux_fixed_responses_match_recovered_traces() {
        let mut m = machine();
        assert_eq!(
            linux_output(&mut m, "rm anything"),
            ["rm: Operation not permitted"]
        );
        assert_eq!(
            linux_output(&mut m, "mkdir x y"),
            ["mkdir: Operation not permitted"]
        );
        assert_eq!(
            linux_output(&mut m, "touch a"),
            ["touch: Operation not permitted"]
        );
        assert_eq!(
            linux_output(&mut m, "chmod 755 a"),
            ["chmod: Operation not permitted"]
        );
        assert_eq!(
            linux_output(&mut m, "chown root a"),
            ["chown: Operation not permitted"]
        );
        assert_eq!(
            linux_output(&mut m, "rmdir d"),
            ["rmdir: Operation not permitted"]
        );
        assert_eq!(
            linux_output(&mut m, "vi f"),
            ["vi: not available in this session"]
        );
        assert_eq!(
            linux_output(&mut m, "vim f"),
            ["vim: not available in this session"]
        );
        assert_eq!(
            linux_output(&mut m, "nano f"),
            ["nano: not available in this session"]
        );
        assert_eq!(linux_output(&mut m, "su root"), ["Already running as root"]);
        assert_eq!(
            linux_output(&mut m, "ifconfig eth0"),
            [
                "",
                "Command 'ifconfig' not found, but can be installed with:",
                "apt install net-tools",
                ""
            ]
        );
        assert_eq!(
            linux_output(&mut m, "free -h"),
            [
                "               total        used        free      shared  buff/cache   available",
                "Mem:           1.9Gi       412Mi       512Mi        24Mi       1.0Gi       1.4Gi",
                "Swap:          512Mi          0B       512Mi",
            ]
        );
        assert_eq!(
            linux_output(&mut m, "df"),
            [
                "Filesystem     1K-blocks  Used Avail Use% Mounted on",
                "udev            999500       0    999500   0% /dev",
                "tmpfs           204536     592    203944   1% /run",
                "/dev/vda1     82042128 12384516  68238308  16% /",
                "tmpfs          1019764       0   1019764   0% /dev/shm",
            ]
        );
        assert_eq!(
            linux_output(&mut m, "df -h"),
            [
                "Filesystem     Size  Used Avail Use% Mounted on",
                "udev           976M     0  976M   0% /dev",
                "tmpfs          200M  592K  199M   1% /run",
                "/dev/vda1       80G   12G   65G  16% /",
                "tmpfs          996M     0  996M   0% /dev/shm",
                "tmpfs          5.0M     0  5.0M   0% /run/lock",
                "tmpfs          200M     0  200M   0% /run/user/0",
            ]
        );
    }
    #[test]
    fn linux_echo_expands_only_original_variables() {
        let mut m = machine();
        assert_eq!(linux_output(&mut m, "echo hello"), ["hello"]);
        assert_eq!(linux_output(&mut m, "echo $HOME"), ["/root"]);
        assert_eq!(linux_output(&mut m, "echo $USER"), ["root"]);
        assert_eq!(linux_output(&mut m, "echo $HOSTNAME"), ["srv-01"]);
        assert_eq!(
            linux_output(&mut m, "echo $PATH"),
            ["/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin"]
        );
    }
    #[test]
    fn linux_cat_and_grep_usage_errors() {
        let mut m = machine();
        assert_eq!(linux_output(&mut m, "cat"), ["cat: missing operand"]);
        assert_eq!(
            linux_output(&mut m, "grep root"),
            ["Usage: grep PATTERN FILE"]
        );
        assert_eq!(
            linux_output(&mut m, "grep root /etc/passwd extra"),
            ["Usage: grep PATTERN FILE"]
        );
    }
    #[test]
    fn linux_path_resolution_matches_special_relative_forms() {
        let mut m = machine();
        m.mode = Mode::Linux;
        assert_eq!(m.unix_path("/etc/../root"), "/root");
        assert_eq!(m.unix_path(".."), "/");
        assert_eq!(m.unix_path("."), "/root");
        assert_eq!(m.unix_path("./"), "/root");
        assert_eq!(m.unix_path("etc"), "/root/etc");
        m.unix_cwd = "/root/sub".into();
        assert_eq!(m.unix_path(".."), "/root");
    }
    #[test]
    fn linux_cat_and_cd_use_unix_file_content_and_directory_flags() {
        use crate::unixfs::{UnixEntry, UnixFs};
        let mut m = machine();
        m.mode = Mode::Linux;
        m.set_unix_fs(UnixFs {
            directories: BTreeMap::from([
                (
                    "/root".into(),
                    vec![
                        UnixEntry {
                            name: "sub".into(),
                            directory: true,
                            executable: false,
                            size: 0,
                            permissions: "drwxr-xr-x".into(),
                            content: None,
                        },
                        UnixEntry {
                            name: "file".into(),
                            directory: false,
                            executable: false,
                            size: 0,
                            permissions: "-rw-r--r--".into(),
                            content: None,
                        },
                        UnixEntry {
                            name: "empty".into(),
                            directory: false,
                            executable: false,
                            size: 0,
                            permissions: "-rw-r--r--".into(),
                            content: Some(String::new()),
                        },
                    ],
                ),
                (
                    "/root/sub".into(),
                    vec![UnixEntry {
                        name: "file".into(),
                        directory: false,
                        executable: false,
                        size: 12,
                        permissions: "-rw-r--r--".into(),
                        content: Some("alpha\nbeta\n".into()),
                    }],
                ),
            ]),
        });
        m.unix_files
            .insert("/root/sub/file".into(), "alpha\nbeta\n".into());
        m.unix_files.insert("/root/empty".into(), String::new());
        assert_eq!(linux_output(&mut m, "cat sub/file"), ["alpha", "beta"]);
        assert_eq!(
            linux_output(&mut m, "cat empty"),
            ["cat: empty: No content available"]
        );
        assert_eq!(
            linux_output(&mut m, "cat missing"),
            ["cat: missing: No such file or directory"]
        );
        assert_eq!(
            linux_output(&mut m, "ls missing"),
            ["ls: /root/missing: No such file or directory"]
        );
        assert_eq!(linux_output(&mut m, "ls sub"), ["file"]);
        linux_output(&mut m, "cd sub");
        assert_eq!(m.unix_cwd, "/root/sub");
        linux_output(&mut m, "cd /root/file");
        assert_eq!(m.unix_cwd, "/root/sub");
    }
    #[test]
    fn linux_history_skips_consecutive_duplicates() {
        let mut m = machine();
        m.mode = Mode::Linux;
        m.queue.clear();
        m.command("echo one");
        m.command("echo one");
        m.command("echo two");
        assert_eq!(m.history, ["echo one", "echo two"]);
        m.queue.clear();
        m.command("history");
        let lines = lines_of(&m);
        assert!(lines.contains(&"1  echo one".to_string()));
        assert!(lines.contains(&"2  echo two".to_string()));
    }
    #[test]
    fn linux_boot_shows_grub_units_and_login() {
        let mut m = machine();
        m.boot(Mode::Linux);
        let screen = render(&m);
        assert!(screen.iter().any(|l| l == "[  OK  ] Started Cron daemon."));
        assert!(screen.iter().any(|l| l == "srv-01 login: root"));
        assert!(screen
            .iter()
            .any(|l| l == &format!("Password: {}", "*".repeat(22))));
        assert!(screen.last().unwrap().starts_with("Last login: "));
    }
    /// The lines written by Line and Write actions, typing mistakes applied.
    fn render(m: &Machine) -> Vec<String> {
        let mut lines = vec![String::new()];
        for action in &m.queue {
            let (text, newline) = match action {
                Action::Line(s) => (s, true),
                Action::Write(s) => (s, false),
                _ => continue,
            };
            for c in text.chars() {
                if c == '\u{8}' {
                    lines.last_mut().unwrap().pop();
                } else {
                    lines.last_mut().unwrap().push(c);
                }
            }
            if newline {
                lines.push(String::new());
            }
        }
        lines.pop_if(|l| l.is_empty());
        lines
    }
    #[test]
    fn copy_and_move_take_the_destination_as_a_directory() {
        let mut m = machine();
        let file = vfs::Entry {
            name: "A".into(),
            ext: "TXT".into(),
            size: 1,
            date: String::new(),
            time: String::new(),
            directory: false,
        };
        m.fs.directories.insert("C:\\".into(), vec![file]);
        m.command("copy a.txt b.txt");
        assert_eq!(lines_of(&m)[0], "C:\\A.TXT => C:\\B.TXT\\A.TXT [OK]");
        assert!(m.fs.get("C:\\B.TXT\\A.TXT").is_some());
        m.command("copy a.txt .");
        assert!(m.fs.get("C:\\A.TXT").is_some());
        m.command("move a.txt new");
        assert!(m.fs.get("C:\\A.TXT").is_none());
        assert!(m.fs.get("C:\\NEW\\A.TXT").is_some());
        m.queue.clear();
        m.command("move *.zip new");
        assert_eq!(
            lines_of(&m),
            ["File not found - *.zip", "        0 file(s) moved", ""]
        );
    }
    #[test]
    fn keys_abort_the_outputs_that_poll_the_keyboard() {
        // Run queued output until the frontend would have to wait at `stop`.
        fn run_to(m: &mut Machine, stop: impl Fn(&Action) -> bool) {
            while let Some(action) = m.queue.pop_front() {
                if stop(&action) {
                    return;
                }
                match action {
                    Action::Listen(kind) => m.listen(kind),
                    Action::CheckKey => m.check_key(),
                    Action::Line(text) => m.screen.writeln(&text),
                    _ => {}
                }
            }
        }
        let text = |m: &Machine| m.screen.cells.iter().map(|c| c.ch).collect::<String>();
        let mut m = machine();
        m.boot(Mode::Dos);
        run_to(&mut m, |a| matches!(a, Action::Delay(_)));
        assert!(m.interrupt_key(false, false));
        run_to(&mut m, |_| false);
        assert!(text(&m).contains("MS-DOS(R) Version 4.0"));
        assert!(!text(&m).contains("Starting Windows 95"));

        m.boot(Mode::Linux);
        run_to(&mut m, |_| false);
        m.command("apt install vim");
        run_to(&mut m, |a| matches!(a, Action::Delay(_)));
        assert!(m.interrupt_key(false, false));
        run_to(&mut m, |_| false);
        assert!(!text(&m).contains("Processing triggers"));
        assert!(m.listening.is_none());

        m.command("journalctl");
        run_to(&mut m, |a| matches!(a, Action::Delay(_)));
        assert!(m.interrupt_key(false, false));
        assert!(m.queue.is_empty());
    }
}
