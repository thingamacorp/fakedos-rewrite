//! DOS commands whose output was recovered by emulating the original handlers.
use super::{Action, Machine, Mode, Pending};
use crate::ghost::{AUTO_DELAY_SECS, IDLE_START_SECS};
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
        self.queue
            .push_back(Action::Sound("floppy_calibrate_short".into()));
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
        self.queue.push_back(Action::Sound("modem_dial".into()));
        self.queue
            .push_back(Action::QueueSound("modem_connect".into()));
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

impl Machine {
    /// cmdCopy 0x1000bd440 and cmdMove 0x1000bdc80: a line and 100 ms for each
    /// file, the count and a blank line.
    pub(super) fn cmd_transfer(&mut self, args: &[String], moving: bool) {
        if args.len() < 2 {
            self.line("Required parameter missing");
            self.line("");
            return;
        }
        let src = vfs::normalize(&self.cwd, &args[0]);
        let dst = vfs::normalize(&self.cwd, &args[1]);
        let (dir, items) = self.fs.list(&self.cwd, &args[0]);
        let join = |dir: &str, name: &str| format!("{}\\{name}", dir.trim_end_matches('\\'));
        let mut count = 0;
        for f in items.into_iter().filter(|f| !f.directory) {
            let source = if src.contains('*') || src.contains('?') {
                join(&dir, &f.full_name())
            } else {
                src.clone()
            };
            // The original treats the destination as a directory; the port also
            // takes a file name.
            let target = if self.fs.directories.contains_key(&dst) {
                join(&dst, &f.full_name())
            } else {
                dst.clone()
            };
            if self.fs.copy(&source, &dst, moving) {
                self.line(format!("{source} => {target} [OK]"));
                self.delay(100);
                count += 1;
            }
        }
        let done = if moving { "moved" } else { "copied" };
        if count == 0 {
            self.line(format!("File not found - {}", args[0]));
        }
        self.line(format!("        {count} file(s) {done}"));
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
                    for (i, row) in text.lines().enumerate() {
                        self.line(row);
                        if (i + 1) % TYPE_PAGE == 0 {
                            let prompt = "Press any key to continue . . .";
                            self.write(prompt);
                            self.queue.push_back(Action::KeyWait(None));
                            self.write(&format!("\r{:w$}\r", "", w = prompt.len()));
                        }
                    }
                }
                None => self.line("File has no readable content."),
            },
            None => self.line(format!("File not found - {arg}")),
        }
        self.line("");
    }
}
