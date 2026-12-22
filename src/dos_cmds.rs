//! DOS commands whose output was recovered by emulating the original handlers.
use super::{Action, Interrupt, Machine, Mode, Pending};
use crate::ghost::{AUTO_DELAY_SECS, IDLE_START_SECS};
use crate::settings::Effect;
use crate::vfs;

/// Length of floppy_calibrate_short.wav; cmdDriveA waits for the recording.
const DRIVE_SEEK_MS: u64 = 1480;

impl Machine {
    /// cmdBoot 0x1000bea30.
    pub(super) fn cmd_boot(&mut self, args: &[String]) {
        let os = args.first().map(|a| a.to_uppercase()).unwrap_or_default();
        match os.as_str() {
            "" | "DOS" => self.boot(Mode::Dos),
            "LINUX" | "UNIX" => self.boot(Mode::Linux),
            "C64" => self.boot(Mode::C64),
            "ATARI" | "ST" | "TOS" => self.boot(Mode::Atari),
            "QL" => self.boot(Mode::Ql),
            _ => {
                self.line(format!("Invalid parameter - {os}"));
                self.line("Use BOOT DOS, LINUX, C64, ATARI or QL");
                self.line("");
            }
        }
    }

    /// cmdRealver 0x1000c7340 prints "Microsoft(R) macOS " and the host's
    /// version string; this port names its host instead.
    pub(super) fn cmd_realver(&mut self) {
        let host = if cfg!(windows) {
            "Windows".to_owned()
        } else {
            let release = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
            format!("Linux {}", release.trim()).trim_end().to_owned()
        };
        self.line("");
        self.line(format!("Microsoft(R) {host}"));
        self.line("");
    }

    /// cmdMode 0x1000be510: only CO40 and CO80 do anything.
    pub(super) fn cmd_mode(&mut self, args: &[String]) {
        let columns = match args.first().map(|a| a.to_uppercase()).as_deref() {
            Some("CO40") => 40,
            Some("CO80") => 80,
            _ => return,
        };
        self.screen.resize(columns, 25);
        self.queue.push_back(Action::Clear);
    }

    /// cmdFdos 0x1000c7460. The settings are the live ones.
    pub(super) fn cmd_fdos(&mut self) {
        let on = |v: bool| if v { "ON" } else { "OFF" };
        let toggle = |name: &str| on(self.toggles.get(name).copied().unwrap_or(false));
        let settings = [
            format!("    Warp Factor : {}", self.warp),
            format!("    Autorun     : {}", on(self.ghost)),
            format!("    Sound       : {}", on(self.sound)),
            format!("    Break       : {}", toggle("BREAK")),
            format!("    Screensaver : {}", toggle("SAVER")),
            format!("    Auto-Timeout: {IDLE_START_SECS} seconds"),
        ];
        let mut rows: Vec<Option<String>> = [
            "",
            "  FakeDOS for macOS  -  Version 2.06",
            "  (C) 1991-2026 by Klaus & Roger",
            "",
        ]
        .map(|s| Some(s.to_owned()))
        .to_vec();
        rows.push(None);
        rows.extend([Some(String::new()), Some("  Current settings:".into())]);
        rows.extend(settings.map(Some));
        rows.push(Some(String::new()));
        rows.push(None);
        rows.extend(
            [
                "",
                "  Available commands:",
                "    BOOT CLS COPY CD CHKDSK CRASH DATE DEL DIR ECHO EXIT",
                "    FDOS FORMAT HELP LANDMARK MEM MODE MOVE PATH PENTAGON",
                "    PRINT REN RUNSAVER SET TIME TREE TYPE VER VOL WARP",
                "",
                "  May the FAKE be with you!",
            ]
            .map(|s| Some(s.to_owned())),
        );
        let bar = "─".repeat(76);
        self.queue.push_back(Action::Clear);
        self.queue.push_back(Action::Color(7, 0));
        self.line(format!("┌{bar}┐"));
        for row in rows {
            match row {
                Some(text) => self.line(format!("│{text:<76}│")),
                None => self.line(format!("├{bar}┤")),
            }
        }
        self.line(format!("└{bar}┘"));
        self.write(" Press any key...");
        self.queue.push_back(Action::KeyWait(None));
        self.queue.push_back(Action::Clear);
    }

    /// cmdDriveA 0x1000b63f0, one pass of its retry loop.
    pub(super) fn cmd_drive_a(&mut self) {
        let seek = Action::Sound("floppy_calibrate_short".into());
        self.effect(Effect::DriveA, seek);
        self.delay(DRIVE_SEEK_MS);
        self.line("");
        self.line("Not ready reading drive A");
        self.pending = Some(Pending::DriveA);
    }

    /// AutoMode.typeslow without mistakes: 100 ms a character, then a newline.
    fn type_slowly(&mut self, text: &str) {
        for c in text.chars() {
            self.write(&c.to_string());
            self.delay(100);
        }
        self.line("");
    }

    /// cmdPentagon 0x1000c1970 up to the password prompt.
    pub(super) fn cmd_pentagon(&mut self) {
        self.line("");
        self.type_slowly("Initializing modem.....");
        self.delay(500);
        self.type_slowly("ATZ");
        self.delay(200);
        self.type_slowly("OK");
        self.delay(500);
        self.type_slowly("ATDT 0,0015552318374");
        self.effect(Effect::Modem, Action::Sound("modem_dial".into()));
        let connect = Action::QueueSound("modem_connect".into());
        self.effect(Effect::Modem, connect);
        self.delay(1000 * AUTO_DELAY_SECS);
        self.line("");
        self.type_slowly("Wait while initializing logon procedure.......");
        self.line("");
        self.delay(3000);
        self.type_slowly("Connect to US headquarters");
        self.delay(1000);
        self.pending = Some(Pending::Password);
    }

    /// The autorun's password: 2 s, then five to ten asterisks.
    pub(super) fn pentagon_auto_password(&mut self) {
        self.write("Enter password: ");
        self.delay(2000);
        let stars = 5 + self.random(6) as usize;
        self.type_slowly(&"*".repeat(stars));
    }

    /// Every password is refused.
    pub(super) fn pentagon_refuse(&mut self) {
        self.delay(1000);
        self.line("Access denied");
        self.delay(1000);
        self.line("NO CARRIER");
        self.line("");
    }
}

/// cmdType writes a prompt after every 23 lines.
const TYPE_PAGE: usize = 23;
pub(super) const PAGE_PROMPT: &str = "Press any key to continue . . .";

impl Machine {
    /// cmdCopy 0x1000bd440 and cmdMove 0x1000bdc80: a line and 100 ms for each
    /// file, the count and a blank line.
    pub(super) fn cmd_transfer(&mut self, args: &[String], moving: bool) {
        if args.len() < 2 {
            self.line("Required parameter missing");
            self.line("");
            return;
        }
        let (dir, pattern) = vfs::split(&vfs::normalize(&self.cwd, &args[0]));
        // The original joins a relative destination to the current directory
        // and takes one with a backslash as typed; here both are resolved.
        let destination = vfs::normalize(&self.cwd, &args[1]);
        let names: Vec<String> = self
            .fs
            .directories
            .get(&dir)
            .map_or_else(Vec::new, |files| {
                files
                    .iter()
                    .filter(|f| !f.directory && vfs::matches(&pattern, &f.full_name()))
                    .map(|f| f.full_name())
                    .collect()
            });
        let done = if moving { "moved" } else { "copied" };
        if names.is_empty() {
            self.line(format!("File not found - {}", args[0]));
        }
        let join = |dir: &str, name: &str| format!("{}\\{name}", dir.trim_end_matches('\\'));
        let mut count = 0;
        for name in names {
            let source = join(&dir, &name);
            if self.fs.copy(&source, &destination, moving) {
                self.line(format!("{source} => {} [OK]", join(&destination, &name)));
                self.delay(100);
                count += 1;
            }
        }
        self.line(format!("        {count} file(s) {done}"));
        self.line("");
    }

    /// cmdDir 0x1000b7760: /P pages, /W prints five names to a line and other
    /// switches are ignored; the last other argument is the path.
    pub(super) fn cmd_dir(&mut self, args: &[String]) {
        let (mut paging, mut wide, mut target) = (false, false, "*.*");
        for arg in args {
            match arg.to_uppercase().as_str() {
                "/P" => paging = true,
                "/W" => wide = true,
                _ if arg.starts_with('/') => {}
                _ => target = arg,
            }
        }
        let (path, files) = self.fs.list(&self.cwd, target);
        self.line("");
        self.line(format!(" Volume in drive C is {}", self.volume));
        self.line(format!(" Volume Serial Number is {}", self.serial));
        self.line(format!(" Directory of {path}"));
        self.line("");
        if files.is_empty() {
            self.line("File not found");
            self.line("");
            return;
        }
        let (mut count, mut directories, mut bytes) = (0, 0, 0);
        // The page counter starts at 3 for the heading.
        let (mut rows, mut column) = (3, 0);
        for f in files {
            let name = f.full_name();
            if wide && (name == "." || name == "..") {
                continue;
            }
            if f.directory {
                directories += 1;
            } else {
                count += 1;
                bytes += f.size;
            }
            if wide {
                let name = if f.directory {
                    format!("[{name}]")
                } else {
                    name
                };
                self.write(&format!("{name:<16.16}"));
                column += 1;
                if column < 5 {
                    continue;
                }
                column = 0;
                self.line("");
                rows += 1;
            } else {
                self.line(f.listing());
                rows += 1;
                self.delay(50);
            }
            if paging && rows >= 22 {
                self.write(PAGE_PROMPT);
                self.queue.push_back(Action::PageWait);
                self.write(&format!("\r{:w$}\r", "", w = PAGE_PROMPT.len()));
                rows = 0;
            }
        }
        if column > 0 {
            self.line("");
        }
        self.line(format!(
            "        {count} file(s)    {:>14} bytes",
            grouped(bytes)
        ));
        self.line(format!(
            "        {directories} dir(s)     {:>14} bytes free",
            grouped(1_273_356_288)
        ));
        self.line("");
    }

    /// cmdDel 0x1000bcaf0: only "*" and "*.*" ask first.
    pub(super) fn cmd_del(&mut self, args: &[String]) {
        let Some(arg) = args.first() else {
            self.line("Required parameter missing");
            self.line("");
            return;
        };
        let path = vfs::normalize(&self.cwd, arg);
        if arg == "*" || arg == "*.*" {
            self.pending = Some(Pending::Delete(path));
        } else {
            self.delete_files(&path);
        }
    }

    pub(super) fn delete_files(&mut self, path: &str) {
        if !self.fs.delete(path) {
            self.line("File not found");
        }
        self.line("");
    }

    /// cmdType 0x1000ba940.
    pub(super) fn cmd_type(&mut self, arg: &str) {
        let found = self.fs.get(&vfs::normalize(&self.cwd, arg));
        let found = found.map(|f| (f.directory, f.full_name()));
        match found {
            _ if arg.is_empty() => self.line("Required parameter missing"),
            Some((true, _)) => self.line(format!("Access denied - {arg}")),
            Some((false, name)) => match self.reference.file_contents.get(&name).cloned() {
                Some(text) => {
                    self.queue.push_back(Action::Listen(Some(Interrupt::Pager)));
                    for (i, row) in text.lines().enumerate() {
                        self.line(row);
                        if (i + 1) % TYPE_PAGE == 0 {
                            self.write(PAGE_PROMPT);
                            self.queue.push_back(Action::PageWait);
                            self.write(&format!("\r{:w$}\r", "", w = PAGE_PROMPT.len()));
                        }
                    }
                    self.queue.push_back(Action::Listen(None));
                }
                None => self.line("File has no readable content."),
            },
            None => self.line(format!("File not found - {arg}")),
        }
        self.line("");
    }
}

/// formatNumber: digits in groups of three.
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}
