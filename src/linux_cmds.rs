//! Linux command handlers, recovered by bounded emulation of the original leaf
//! routines. Every random draw
//! is made in the original's order with the original's upper bound.
use super::{apt_rows, unix_date_string, Action, Machine, Mode};
use crate::screen::Screen;
use std::time::{SystemTime, UNIX_EPOCH};

/// xorshift64. `Machine::rng` is a field so tests can inject fixed draws.
pub fn xorshift(state: &mut u64, n: u64) -> u64 {
    let mut x = (*state).max(1);
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x % n
}

enum Step {
    L(&'static str),
    W(&'static str),
    Fg(u8),
    FgBg(u8, u8),
}
use Step::{Fg, FgBg, L, W};

const HTOP: &[Step] = &[
    Fg(10),
    W("  1"),
    Fg(7),
    W("["),
    Fg(10),
    W("||||||                                                "),
    Fg(7),
    L("12.3%]"),
    Fg(10),
    W("  2"),
    Fg(7),
    W("["),
    Fg(10),
    W("||||                                                  "),
    Fg(7),
    L(" 8.1%]"),
    Fg(10),
    W("Mem"),
    Fg(7),
    W("["),
    Fg(10),
    W("|||||||||||                                  "),
    Fg(7),
    L("412M/2.00G]"),
    Fg(10),
    W("Swp"),
    Fg(7),
    W("["),
    W("                                                "),
    L("0K/512M]"),
    L(""),
    L("  Tasks: 42, 124 thr; 1 running"),
    L("  Load average: 0.08 0.12 0.15"),
    L("  Uptime: 3 days, 14:23:51"),
    L(""),
    FgBg(0, 7),
    W("  PID USER      PRI  NI VIRT  RES  SHR S CPU% MEM%   TIME+ Command              "),
    FgBg(7, 0),
    L(""),
    L(" 1236 root       20   0 142M 12M 8M S  0.0  0.6 0:01.42 nginx: master"),
    L(" 1237 www-data   20   0 148M 14M 9M S  1.2  0.7 0:23.18 nginx: worker"),
    L(" 1238 www-data   20   0 148M 14M 9M S  0.8  0.7 0:21.94 nginx: worker"),
    L("  823 root       20   0  18M  5M 4M S  0.0  0.2 0:00.12 sshd -D"),
    L("  945 postfix    20   0  42M  8M 6M S  0.0  0.4 0:00.84 qmgr"),
    L(" 2341 root       20   0  22M  6M 5M S  0.0  0.3 0:00.04 sshd: root@pts/0"),
    L("    1 root       20   0  98M 11M 8M S  0.0  0.5 0:02.18 /sbin/init"),
    L(""),
    W("F1Help F2Setup F3Search F4Filter F5Tree F6Sort F7Nice- F8Nice+ F9Kill F10Quit   "),
];
const TOP: &[Step] = &[
    FgBg(0, 7),
    FgBg(7, 0),
    L("Tasks:  42 total,   1 running,  41 sleeping,   0 stopped,   0 zombie"),
    L("Cpu(s):  0.3% us,  0.7% sy,  0.0% ni, 99.0% id,  0.0% wa,  0.0% hi"),
    L("Mem:    128000k total,   85600k used,   42400k free,    8000k buffers"),
    L("Swap:   265032k total,       0k used,  265032k free,   51200k cached"),
    L(""),
    FgBg(0, 7),
    W("  PID USER      PR  NI  VIRT  RES  SHR S %CPU %MEM    TIME+  COMMAND            "),
    FgBg(7, 0),
    L("    1 root      20   0  1272  436  396 S  0.0  0.3   0:04.12 init"),
    L("  437 root      20   0  1356  508  452 S  0.0  0.4   0:00.23 syslogd"),
    L("  536 root      20   0  2280  916  804 S  0.0  0.7   0:01.45 sshd"),
    L("  614 root      20   0  4532 1432 1204 S  0.0  1.1   0:02.87 sendmail"),
    L("  642 root      20   0  6848 1876 1520 S  0.0  1.5   0:05.33 httpd"),
    L("  718 root      20   0  1308  456  396 S  0.0  0.4   0:00.67 bash"),
    L("  892 root      20   0  1024  316  268 R  0.3  0.2   0:00.00 top"),
];
const UNITS: &[&str] = &[
    "dbus.service                   loaded active running D-Bus System Message Bus",
    "cron.service                   loaded active running Regular background progra",
    "nginx.service                  loaded active running A high performance web se",
    "postfix.service                loaded active running Postfix Mail Transport Ag",
    "ssh.service                    loaded active running OpenBSD Secure Shell serv",
    "systemd-journald.service       loaded active running Journal Service",
    "systemd-logind.service         loaded active running User Login Management",
    "systemd-networkd.service       loaded active running Network Configuration",
    "systemd-resolved.service       loaded active running Network Name Resolution",
    "systemd-timesyncd.service      loaded active running Network Time Synchronizat",
    "user@0.service                 loaded active running User Manager for UID 0",
];
const UNITS_LEGEND: &[&str] = &[
    "",
    "LOAD   = Reflects whether the unit definition was properly loaded.",
    "ACTIVE = The high-level unit activation state.",
    "SUB    = The low-level unit activation state.",
    "",
    "11 loaded units listed.",
];
const PS: &[&str] = &[
    "USER       PID %CPU %MEM    VSZ   RSS TTY   STAT START  TIME COMMAND",
    "root        1 0.0  0.5  99012 11248 ?     Ss   Apr03 0:02 /sbin/init",
    "root        2 0.0  0.0      0     0 ?     S    Apr03 0:00 [kthreadd]",
    "root        3 0.0  0.0      0     0 ?     I<   Apr03 0:00 [rcu_gp]",
    "root      745 0.0  0.3  90828  6112 ?     Ssl  Apr03 0:01 systemd-resolved",
    "root      823 0.0  0.3  18032  5248 ?     Ss   Apr03 0:00 /usr/sbin/sshd -D",
    "message+  824 0.0  0.3   8852  5256 ?     Ss   Apr03 0:00 dbus-daemon --system",
    "root      826 0.0  0.4  17912  8404 ?     Ss   Apr03 0:00 systemd-logind",
    "root      827 0.0  0.4  11532  9008 ?     Ss   Apr03 0:00 systemd-journald",
    "root      945 0.0  0.4  42688  8124 ?     Ss   Apr03 0:01 postfix master -w",
    "postfix   947 0.0  0.4  43232  8404 ?     S    Apr03 0:00 qmgr -l -t unix -u",
    "root     1236 0.0  0.6 145600 12652 ?     Ss   Apr03 0:01 nginx: master",
    "www-data 1237 1.2  0.7 151744 14336 ?     S    Apr03 0:23 nginx: worker",
    "www-data 1238 0.8  0.7 151744 14080 ?     S    Apr03 0:21 nginx: worker",
    "www-data 1239 1.0  0.7 151744 14224 ?     S    Apr03 0:22 nginx: worker",
    "www-data 1240 0.9  0.7 151744 14096 ?     S    Apr03 0:20 nginx: worker",
    "root     2341 0.0  0.3  22720  6784 ?     Ss   12:34 0:00 sshd: root@pts/0",
    "root     2343 0.0  0.2   9376  5120 pts/0 Ss   12:34 0:00 -bash",
    "root     3421 0.0  0.0      0     0 ?     I    12:35 0:00 [kworker/0:1]",
    "root     3500 0.0  0.2   8408  3856 ?     Ss   Apr03 0:00 /usr/sbin/cron -f",
];
const UNITS_HEADER: &str = "UNIT                            LOAD   ACTIVE SUB     DESCRIPTION";
const APT_HELP: &[&str] = &[
    "apt 2.6.1 (amd64)",
    "Usage: apt [options] command",
    "",
    "apt is a commandline package manager and provides commands for",
    "searching and managing as well as querying information about packages.",
    "",
    "Most used commands:",
    "  list - list packages based on package names",
    "  search - search in package descriptions",
    "  show - show package details",
    "  install - install packages",
    "  remove - remove packages",
    "  update - update list of available packages",
    "  upgrade - upgrade the system by installing/upgrading packages",
];
// Static array of debianAptInstall (0x100058f30), used when no package is given.
const APT_DEFAULTS: [&str; 10] = [
    "nginx",
    "htop",
    "vim",
    "tmux",
    "git",
    "mariadb-server",
    "python3-pip",
    "docker.io",
    "screen",
    "curl",
];

// Static array of debianJournalctl (0x100056e30).
const JOURNAL: [(&str, &str); 17] = [
    ("nginx[1236]:", "127.0.0.1 \"GET / HTTP/1.1\" 200 612"),
    (
        "sshd[2341]:",
        "Accepted publickey for root from 192.168.1.42",
    ),
    ("sshd[2341]:", "session opened for user root(uid=0)"),
    ("systemd-logind[823]:", "New session 12 of user root."),
    ("systemd[1]:", "Started Session 12 of User root."),
    ("CRON[3421]:", "(root) CMD (/usr/local/bin/backup.sh)"),
    ("kernel:", "TCP: SYN flooding on port 80. Sending cookies."),
    (
        "postfix/smtpd[4521]:",
        "connect from mail.example.com[203.0.113.5]",
    ),
    (
        "postfix/smtpd[4521]:",
        "disconnect ehlo=1 quit=1 commands=2",
    ),
    ("nginx[1236]:", "203.0.113.42 \"GET /api/v1/status\" 200 47"),
    (
        "systemd[1]:",
        "logrotate.service: Deactivated successfully.",
    ),
    ("systemd[1]:", "Finished logrotate.service."),
    ("kernel:", "eth0: link up, 1000 Mbps, full duplex"),
    (
        "dbus-daemon[745]:",
        "Activated service 'org.freedesktop.timedate1'",
    ),
    (
        "systemd-resolved[823]:",
        "Clock change detected. Flushing caches.",
    ),
    ("apt-daily.timer[1]:", "Triggering apt-daily.service"),
    (
        "kernel:",
        "audit: apparmor=\"STATUS\" operation=\"profile_load\"",
    ),
];

const LAST: &[&str] = &[
    "root     pts/0        192.168.1.42     Mon Apr  7 12:34   still logged in",
    "root     pts/0        192.168.1.42     Mon Apr  7 09:15 - 11:42  (02:27)",
    "root     pts/0        192.168.1.42     Sun Apr  6 18:23 - 22:08  (03:45)",
    "root     pts/0        192.168.1.42     Sun Apr  6 14:02 - 17:11  (03:09)",
    "root     pts/0        192.168.1.42     Sat Apr  5 19:34 - 21:55  (02:21)",
    "root     pts/0        192.168.1.42     Fri Apr  4 11:08 - 14:23  (03:15)",
    "reboot   system boot  6.1.0-13-amd64   Thu Apr  3 03:42   still running",
    "root     pts/0        192.168.1.42     Wed Apr  2 22:14 - 23:02  (00:48)",
    "root     pts/0        192.168.1.42     Tue Apr  1 16:48 - 18:33  (01:45)",
    "reboot   system boot  6.1.0-12-amd64   Mon Mar 31 09:00   still running",
    "",
    "wtmp begins Mon Mar 31 09:00:01 2026",
];

// Static array of unixCmatrix (0x10008cf20), 78 glyphs.
const GLYPHS: &[u8] =
    b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ@#$%&*+-=<>?/|:;";

#[derive(Clone, Copy, Debug, Default)]
struct Column {
    speed: u64,
    tick: u64,
    trail: usize,
    wait: u64,
}

/// unixCmatrix 0x10008cf20: 40 falling columns on the even screen columns,
/// 500 frames 50 ms apart, ended early by any key.
#[derive(Clone, Debug)]
pub struct Cmatrix {
    columns: [Column; 40],
    cells: [[(u8, bool); 40]; 25],
    frames: u32,
    state: u64,
    rng: fn(&mut u64, u64) -> u64,
}

impl Cmatrix {
    fn new(state: u64, rng: fn(&mut u64, u64) -> u64) -> Self {
        let mut m = Self {
            columns: [Column::default(); 40],
            cells: [[(b' ', false); 40]; 25],
            frames: 0,
            state,
            rng,
        };
        for i in 0..40 {
            m.columns[i] = Column {
                speed: m.random(3) + 1,
                tick: 0,
                trail: m.random(18) as usize + 8,
                wait: m.random(21),
            };
        }
        m
    }
    fn random(&mut self, n: u64) -> u64 {
        (self.rng)(&mut self.state, n)
    }
    fn glyph(&mut self) -> u8 {
        GLYPHS[self.random(GLYPHS.len() as u64) as usize]
    }
    fn advance(&mut self, x: usize) {
        let mut row = 0;
        while row < 25 {
            if self.cells[row][x].0 == b' ' {
                row += 1;
                continue;
            }
            let start = row;
            // Each lit cell loses its highlight and has a 1 in 8 chance of
            // changing; the run then grows a new highlighted head.
            while row < 25 && self.cells[row][x].0 != b' ' {
                self.cells[row][x].1 = false;
                if self.random(8) == 0 {
                    self.cells[row][x].0 = self.glyph();
                }
                row += 1;
            }
            if row < 25 {
                self.cells[row][x] = (self.glyph(), true);
                row += 1;
            }
            if row - start > self.columns[x].trail {
                self.cells[start][x] = (b' ', false);
            }
        }
        if self.cells[0][x].0 == b' ' {
            if self.columns[x].wait > 0 {
                self.columns[x].wait -= 1;
            } else {
                self.cells[0][x] = (self.glyph(), true);
                self.columns[x].trail = self.random(18) as usize + 8;
                self.columns[x].wait = self.random(18) + 3;
            }
        }
    }
    /// Draw one frame; false once the last frame has been drawn.
    pub fn step(&mut self, screen: &mut Screen) -> bool {
        for x in 0..40 {
            self.columns[x].tick += 1;
            if self.columns[x].tick < self.columns[x].speed {
                continue;
            }
            self.columns[x].tick = 0;
            self.advance(x);
            for row in 0..25 {
                let (ch, head) = self.cells[row][x];
                if ch != b' ' {
                    screen.fg = if head { 15 } else { 10 };
                }
                screen.goto(x * 2, row);
                screen.put(char::from(ch));
            }
        }
        self.frames += 1;
        self.frames < 500
    }
}

impl Machine {
    pub fn random(&mut self, n: u64) -> u64 {
        (self.rng)(&mut self.seed, n)
    }
    fn say(&mut self, lines: &[&str]) {
        for s in lines {
            self.line(*s);
        }
    }
    pub(super) fn write(&mut self, text: &str) {
        self.queue.push_back(Action::Write(text.into()));
    }
    pub(super) fn color(&mut self, fg: u8, bg: u8) {
        self.queue.push_back(Action::Color(fg, bg));
    }
    fn steps(&mut self, steps: &[Step]) {
        let mut bg = 0;
        for step in steps {
            match *step {
                L(s) => self.line(s),
                W(s) => self.write(s),
                Fg(fg) => self.color(fg, bg),
                FgBg(fg, b) => {
                    bg = b;
                    self.color(fg, b);
                }
            }
        }
    }

    /// Commands handled here never consult the replay traces. False: not ours.
    pub(super) fn linux_command(&mut self, cmd: &str, arg: &str) -> bool {
        match cmd {
            "APT" | "APT-GET" => self.apt(arg),
            "BOOT" => self.unix_boot(arg),
            "SYSTEMCTL" => self.systemctl(arg),
            "JOURNALCTL" => self.journalctl(arg),
            "PS" => self.say(PS),
            "LAST" => self.say(LAST),
            "MAN" => self.man(arg),
            "HTOP" => self.htop(),
            "TOP" => self.top(),
            "CMATRIX" => self.cmatrix(),
            _ => return false,
        }
        true
    }

    /// debianApt 0x100058200: split once on a space, lowercase the operation,
    /// trim (but keep the case of) the rest.
    fn apt(&mut self, arg: &str) {
        let arg = arg.trim_start_matches(' ');
        let (op, rest) = arg.split_once(' ').unwrap_or((arg, ""));
        let rest = rest.trim();
        match op.to_lowercase().as_str() {
            "" => self.say(APT_HELP),
            "update" => {
                for row in apt_rows::UPDATE {
                    self.line(*row);
                    let ms = 80 + self.random(171);
                    self.delay(ms);
                }
            }
            "list" => {
                // 0x100058b70 tests substring containment, upgradable first.
                self.line("Listing... Done");
                if arg.contains("--upgradable") {
                    self.say(apt_rows::UPGRADABLE);
                } else if arg.contains("--installed") {
                    for row in apt_rows::INSTALLED {
                        self.line(*row);
                        self.delay(15);
                    }
                } else {
                    self.line("(showing 50000+ packages — use --installed or --upgradable)");
                }
            }
            "install" => self.apt_install(rest),
            "upgrade" | "full-upgrade" | "dist-upgrade" => self.apt_upgrade(),
            "search" => self.apt_search(rest),
            "show" => self.apt_show(rest),
            "remove" | "purge" => {
                self.apt_reading();
                self.line(format!("E: Unable to locate package {rest}"));
            }
            other => self.line(format!("E: Invalid operation {other}")),
        }
    }
    fn apt_reading(&mut self) {
        self.line("Reading package lists... Done");
        self.line("Building dependency tree... Done");
        self.line("Reading state information... Done");
    }
    // debianAptUpgrade 0x10005b330: asks, waits and aborts without reading input.
    fn apt_upgrade(&mut self) {
        for (s, ms) in [
            ("Reading package lists... Done", 150),
            ("Building dependency tree... Done", 150),
            ("Reading state information... Done", 150),
            ("Calculating upgrade... Done", 200),
        ] {
            self.line(s);
            self.delay(ms);
        }
        self.say(&[
            "The following packages will be upgraded:",
            "  base-files libc-bin libc6 libssl3 openssh-client openssh-server openssl",
            "  python3-cryptography",
            "8 upgraded, 0 newly installed, 0 to remove and 0 not upgraded.",
            "Need to get 12.4 MB of archives.",
            "After this operation, 32.8 kB of additional disk space will be used.",
            "Do you want to continue? [Y/n] ",
        ]);
        self.delay(800);
        self.line("Abort.");
    }
    fn deb_version(&mut self) -> String {
        let minor = self.random(10);
        let patch = self.random(10);
        let revision = self.random(3) + 1;
        format!("1.{minor}.{patch}-{revision}")
    }
    // debianAptInstall 0x100058f30. Not reproduced: the original also stops at
    // any keypress.
    fn apt_install(&mut self, package: &str) {
        let package = if package.is_empty() {
            APT_DEFAULTS[self.random(10) as usize].to_owned()
        } else {
            package.to_owned()
        };
        let p = package.as_str();
        let mut names = vec![
            format!("lib{p}1"),
            format!("{p}-common"),
            format!("{p}-data"),
            format!("lib{p}-core"),
            format!("python3-{p}"),
            format!("{p}-utils"),
            format!("{p}-doc"),
        ];
        names.truncate(self.random(4) as usize + 2);
        let need = self.random(11201) + 800;
        let disk = self.random(76) + 5;
        let extra = names.join(" ");
        for (s, ms) in [
            ("Reading package lists... Done", 150),
            ("Building dependency tree... Done", 150),
            ("Reading state information... Done", 200),
        ] {
            self.line(s);
            self.delay(ms);
        }
        self.line("The following additional packages will be installed:");
        self.line(format!("  {extra}"));
        self.delay(100);
        self.line("Suggested packages:");
        self.line(format!("  {p}-doc"));
        self.delay(100);
        self.line("The following NEW packages will be installed:");
        self.line(format!("  {p} {extra}"));
        self.delay(100);
        names.push(package.clone());
        let count = names.len();
        self.line(format!(
            "0 upgraded, {count} newly installed, 0 to remove and 12 not upgraded."
        ));
        self.line(format!("Need to get {need} kB of archives."));
        self.line(format!(
            "After this operation, {disk} MB of additional disk space will be used."
        ));
        self.delay(300);
        let mut fetched = 0;
        for (i, name) in names.iter().enumerate() {
            let size = self.random(2901) + 100;
            fetched += size;
            let version = self.deb_version();
            self.line(format!(
                "Get:{} http://deb.debian.org/debian bookworm/main amd64 {name} amd64 {version} [{size} kB]",
                i + 1
            ));
            let ms = self.random(201) + 100;
            self.delay(ms);
        }
        let seconds = self.random(3) + 1;
        // The rate is the announced size / 1024, whatever the duration.
        self.line(format!(
            "Fetched {fetched} kB in {seconds}s ({:.1} MB/s)",
            need as f64 / 1024.0
        ));
        self.delay(200);
        let files = self.random(4001) + 38000;
        self.line(format!(
            "(Reading database ... {files} files and directories currently installed.)"
        ));
        self.delay(200);
        for (i, name) in names.iter().enumerate() {
            self.line(format!("Selecting previously unselected package {name}."));
            let v = self.deb_version();
            self.line(format!("Preparing to unpack .../{name}_{v}_amd64.deb ..."));
            let v = self.deb_version();
            self.line(format!("Unpacking {name} ({v}) ..."));
            if i + 1 < count {
                let ms = self.random(201) + 100;
                self.delay(ms);
            }
        }
        self.delay(300);
        for (i, name) in names.iter().enumerate() {
            let v = self.deb_version();
            self.line(format!("Setting up {name} ({v}) ..."));
            if i + 1 < count {
                let ms = self.random(151) + 100;
                self.delay(ms);
            }
        }
        if p == "nginx" || p == "mariadb-server" {
            self.delay(300);
            self.line(format!(
                "Created symlink /etc/systemd/system/multi-user.target.wants/{p}.service → /lib/systemd/system/{p}.service."
            ));
        }
        self.delay(200);
        self.line("Processing triggers for man-db (2.11.2-2) ...");
        self.delay(200);
        self.line("Processing triggers for libc-bin (2.36-9+deb12u3) ...");
        self.delay(300);
    }
    // debianAptSearch 0x10005aaf0.
    fn apt_search(&mut self, query: &str) {
        let q = if query.is_empty() { "nginx" } else { query };
        self.say(&["Sorting... Done", "Full Text Search... Done"]);
        self.lines([
            format!("{q}/stable 1.22.1-9 amd64"),
            format!("  {q} - small, powerful, scalable web/proxy server"),
            String::new(),
            format!("{q}-common/stable 1.22.1-9 all"),
            "  small, powerful, scalable web/proxy server - common files".into(),
            String::new(),
            format!("{q}-doc/stable 1.22.1-9 all"),
            "  small, powerful, scalable web/proxy server - documentation".into(),
            String::new(),
            format!("{q}-extras/stable 1.22.1-9 amd64"),
            "  nginx web/proxy server (extended version)".into(),
            String::new(),
            format!("lib{q}-mod-http-cache-purge/stable 2.5.2-2 amd64"),
            "  HTTP cache purge module for nginx".into(),
        ]);
    }
    // debianAptShow 0x10005b010.
    fn apt_show(&mut self, package: &str) {
        let p = if package.is_empty() { "nginx" } else { package };
        self.lines([
            format!("Package: {p}"),
            "Version: 1.22.1-9".into(),
            "Priority: optional".into(),
            "Section: httpd".into(),
            "Maintainer: Debian Nginx Maintainers <pkg-nginx-maintainers@alioth-lists.debian.net>".into(),
            "Installed-Size: 87.0 kB".into(),
            "Provides: httpd, httpd-cgi".into(),
            format!("Depends: {p}-common (= 1.22.1-9), iproute2, libc6 (>= 2.34), libcrypt1 (>= 1:4.1.0)"),
            format!("Recommends: {p}-extras"),
            "Suggests: fcgiwrap, ssl-cert".into(),
            "Homepage: https://nginx.org".into(),
            "Tag: implemented-in::c, interface::daemon, network::server, network::service".into(),
            "Download-Size: 84.5 kB".into(),
            "APT-Manual-Installed: yes".into(),
            "APT-Sources: http://deb.debian.org/debian bookworm/main amd64 Packages".into(),
            "Description: small, powerful, scalable web/proxy server".into(),
            " Nginx (\"engine X\") is a high-performance web and reverse proxy server".into(),
            " created by Igor Sysoev. It can be used both as a standalone web server".into(),
            " and as a proxy to reduce the load on back-end HTTP or mail servers.".into(),
        ]);
    }

    // unixExecuteCommand 0x100089184..0x1000894bf.
    fn unix_boot(&mut self, arg: &str) {
        let os = arg.trim().to_lowercase();
        match os.as_str() {
            "" | "dos" => {
                self.unix_reboot_sequence(false);
                self.boot_after_queue(Mode::Dos);
            }
            "linux" | "unix" => self.line("Already running Linux."),
            "c64" | "ql" | "atari" | "st" | "tos" => {
                self.line(format!("bash: boot {os}: only available from DOS"))
            }
            _ => self.line(format!("bash: boot: unknown OS '{os}'")),
        }
    }

    // debianSystemctl 0x100056800, debianSystemctlStatus 0x10005b4b0 and
    // debianSystemctlListUnits 0x10005c060.
    fn systemctl(&mut self, arg: &str) {
        let arg = arg.trim_start_matches(' ');
        let (op, rest) = arg.split_once(' ').unwrap_or((arg, ""));
        match op.to_lowercase().as_str() {
            "" | "list-units" => {
                self.line(UNITS_HEADER);
                for unit in UNITS {
                    self.color(10, 0);
                    self.write("∙ ");
                    self.color(7, 0);
                    self.line(*unit);
                }
                self.say(UNITS_LEGEND);
            }
            "status" => {
                let rest = rest.trim();
                let s = if rest.is_empty() { "nginx" } else { rest }.replace(".service", "");
                self.color(10, 0);
                self.write("∙ ");
                self.color(7, 0);
                self.line(format!("{s}.service - A high performance web server"));
                self.line(format!(
                    "     Loaded: loaded (/lib/systemd/system/{s}.service; enabled)"
                ));
                self.write("     Active: ");
                self.color(10, 0);
                self.write("active (running)");
                self.color(7, 0);
                self.lines([
                    " since Mon 2026-04-07 09:15:32 UTC; 3h 25min ago".into(),
                    format!("       Docs: man:{s}(8)"),
                    format!(
                        "    Process: 1234 ExecStartPre=/usr/sbin/{s} -t -q (status=0/SUCCESS)"
                    ),
                    format!("    Process: 1235 ExecStart=/usr/sbin/{s} (status=0/SUCCESS)"),
                    format!("   Main PID: 1236 ({s})"),
                    "      Tasks: 5 (limit: 4633)".into(),
                    "     Memory: 12.4M".into(),
                    "        CPU: 142ms".into(),
                    format!("     CGroup: /system.slice/{s}.service"),
                    format!("             ├─1236 \"{s}: master process\""),
                    format!("             ├─1237 \"{s}: worker process\""),
                    format!("             ├─1238 \"{s}: worker process\""),
                    format!("             ├─1239 \"{s}: worker process\""),
                    format!("             └─1240 \"{s}: worker process\""),
                    String::new(),
                    format!("Apr 07 09:15:32 srv-01 systemd[1]: Starting {s}.service..."),
                    format!("Apr 07 09:15:32 srv-01 systemd[1]: Started {s}.service."),
                ]);
            }
            _ => self.line(""),
        }
    }

    // debianJournalctl 0x100056e30: 30 entries, or 15..25 when the arguments
    // contain "-n" (its value is ignored). Each is stamped 1..60 minutes ago,
    // unsorted. The original also stops at any keypress (not reproduced).
    fn journalctl(&mut self, arg: &str) {
        let count = if arg.contains("-n") {
            15 + self.random(11)
        } else {
            30
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        for _ in 0..count {
            const UNIT: u64 = 1 << 53;
            let ago = self.random(UNIT + 1) as f64 / UNIT as f64 * 3540.0 + 60.0;
            let (process, message) = JOURNAL[self.random(17) as usize];
            self.line(format!(
                "{} srv-01 {process} {message}",
                journal_stamp(now.saturating_sub(ago as u64))
            ));
            self.delay(20);
        }
    }

    // unixMan 0x10008dd90: a pager that waits for one key, then clears.
    fn man(&mut self, arg: &str) {
        let name = arg.trim();
        if name.is_empty() {
            self.line("What manual page do you want?");
            return;
        }
        let upper = name.to_uppercase();
        self.queue.push_back(Action::Cursor(false));
        self.queue.push_back(Action::Clear);
        self.lines([
            format!("{upper}(1)                     User Commands                    {upper}(1)"),
            String::new(),
            "NAME".into(),
            format!("       {name} - {name} command"),
            String::new(),
            "SYNOPSIS".into(),
            format!("       {name} [OPTION]... [FILE]..."),
            String::new(),
            "DESCRIPTION".into(),
            format!("       Perform the {name} operation on files or directories."),
            "       See the GNU coreutils documentation for full details.".into(),
            String::new(),
            "       -h, --help".into(),
            "              display this help and exit".into(),
            String::new(),
            "       -v, --version".into(),
            "              output version information and exit".into(),
            String::new(),
            "AUTHOR".into(),
            "       Written by GNU Project contributors.".into(),
            String::new(),
            "SEE ALSO".into(),
            format!("       info {name}, http://www.gnu.org/software/coreutils/"),
            String::new(),
            format!("GNU coreutils 5.0          March 2003                     {upper}(1)"),
        ]);
        self.color(0, 7);
        self.write(&format!("{:<80}", " (END)"));
        self.color(7, 0);
        self.queue.push_back(Action::KeyWait(None));
        self.queue.push_back(Action::Cursor(true));
        self.queue.push_back(Action::Clear);
    }

    // debianHtop 0x100057840: one static picture, up to 3 s.
    fn htop(&mut self) {
        self.queue.push_back(Action::Clear);
        self.steps(HTOP);
        self.queue.push_back(Action::KeyWait(Some(3000)));
        self.queue.push_back(Action::Clear);
    }

    // unixTop 0x10008c880: one static picture, up to 2 s; it stays on screen.
    fn top(&mut self) {
        self.queue.push_back(Action::Cursor(false));
        self.queue.push_back(Action::Clear);
        self.color(0, 7);
        let time = unix_date_string(false);
        let time = time.split(' ').nth(3).unwrap_or_default();
        self.write(&format!(
            "{:<80}",
            format!("top - {time} up  5:07,  1 user,  load average: 0.00, 0.01, 0.05")
        ));
        self.color(7, 0);
        self.steps(TOP);
        self.queue.push_back(Action::KeyWait(Some(2000)));
        self.queue.push_back(Action::Cursor(true));
    }

    fn cmatrix(&mut self) {
        let seed = self.random(u64::MAX - 1) + 1;
        self.queue.push_back(Action::Cursor(false));
        self.queue.push_back(Action::Clear);
        self.queue
            .push_back(Action::Cmatrix(Box::new(Cmatrix::new(seed, self.rng))));
        self.color(7, 0);
        self.queue.push_back(Action::Clear);
        self.queue.push_back(Action::Cursor(true));
    }
}

// "MMM dd HH:mm:ss", en_US_POSIX; UTC like unix_date_string.
fn journal_stamp(secs: u64) -> String {
    let z = (secs / 86400) as i64 + 719468;
    let doe = z - z / 146097 * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 2 } else { mp - 10 };
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ][month as usize];
    let t = secs % 86400;
    format!(
        "{month} {day:02} {:02}:{:02}:{:02}",
        t / 3600,
        t / 60 % 60,
        t % 60
    )
}
