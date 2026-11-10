use crate::{
    reference::Reference,
    screen::Screen,
    vfs::{self, Filesystem},
};
use std::{
    collections::{BTreeMap, VecDeque},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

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
    Pentagon,
    Snake,
    Invaders,
    Tetris,
    Turbo,
    Setup,
}
#[derive(Clone, Debug)]
pub enum Action {
    BootMenu(u64),
    Line(String),
    Write(String),
    Clear,
    Delay(u64),
    Color(u8, u8),
    At(usize, usize, String, u8, u8),
    Sound(String),
    Tone(f32, u64),
    SetActivity(Activity),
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
}

impl Machine {
    pub fn new(reference: Reference, fs: Filesystem) -> Self {
        let unix_files = BTreeMap::from([
            ("/etc/hostname".into(),"srv-01\n".into()),
            ("/etc/os-release".into(),"PRETTY_NAME=\"Debian GNU/Linux 12 (bookworm)\"\nNAME=\"Debian GNU/Linux\"\nVERSION_ID=\"12\"\nVERSION=\"12 (bookworm)\"\nID=debian\nHOME_URL=\"https://www.debian.org/\"".into()),
            ("/etc/passwd".into(),"root:x:0:0:root:/root:/bin/bash\ndaemon:x:1:1:daemon:/usr/sbin:/usr/sbin/nologin\nwww-data:x:33:33:www-data:/var/www:/usr/sbin/nologin".into()),
            ("/etc/hosts".into(),"127.0.0.1 localhost\n127.0.1.1 srv-01\n::1 localhost ip6-localhost ip6-loopback".into()),
            ("/root/.bashrc".into(),"# ~/.bashrc: executed by bash(1) for non-login shells.\nexport LS_OPTIONS='--color=auto'\nalias ll='ls -l'\nalias la='ls -A'".into()),
            ("/proc/cpuinfo".into(),"processor : 0\nvendor_id : GenuineIntel\nmodel name : QEMU Virtual CPU version 2.5+\ncpu MHz : 2400.000\ncache size : 16384 KB".into()),
        ]);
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
        }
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
                Pending::Format(_) | Pending::Delete(_) => String::new(),
                Pending::Label(d) => format!("Enter volume label for drive {d} [max. 11 char.]: "),
                Pending::Date => "Enter new date (dd-mm-yy): ".into(),
                Pending::Time => "Enter new time: ".into(),
                Pending::Password => "Enter password: ".into(),
                Pending::DriveA => "Abort, Retry, Ignore? ".into(),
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
    pub fn boot(&mut self, mode: Mode) {
        self.mode = mode;
        self.activity = Activity::Shell;
        self.pending = None;
        self.queue.clear();
        self.input_ready = false;
        self.screen.fg = 7;
        self.screen.bg = 0;
        self.screen.resize(80, 25);
        self.queue.push_back(Action::Clear);
        match mode {
            Mode::Dos => {
                self.cwd = "C:\\".into();
                self.line("  AWARD Modular BIOS v4.50PG");
                self.line("  Copyright (C) 1994-95, Award Software, Inc.");
                self.line("");
                self.line("  Pentium(R) CPU");
                self.line("");
                for n in (0..=32768).step_by(1024) {
                    self.queue.push_back(Action::At(
                        0,
                        5,
                        format!("Memory Test : {n:5}K OK"),
                        7,
                        0,
                    ));
                    self.delay(20);
                }
                self.queue.push_back(Action::Tone(1000.0, 120));
                self.queue
                    .push_back(Action::At(0, 23, "Press DEL to enter SETUP".into(), 7, 0));
                self.queue.push_back(Action::At(
                    0,
                    24,
                    "11/20/95-TRITON-PI-5XTP4-00".into(),
                    7,
                    0,
                ));
                self.delay(700);
                self.queue
                    .push_back(Action::Sound("floppy_calibrate_long".into()));
                self.queue.push_back(Action::At(
                    0,
                    7,
                    "  Award Plug and Play BIOS Ext. v1.0A".into(),
                    7,
                    0,
                ));
                self.queue.push_back(Action::At(
                    0,
                    8,
                    "  Copyright (C) 1995, Award Software, Inc.".into(),
                    7,
                    0,
                ));
                self.queue.push_back(Action::At(
                    0,
                    10,
                    "  Initializing Plug and Play Cards....".into(),
                    7,
                    0,
                ));
                self.delay(600);
                self.queue
                    .push_back(Action::At(0, 11, "  PnP Init Completed".into(), 7, 0));
                self.delay(400);
                self.queue.push_back(Action::Clear);
                for s in [
                    " CPU-Type      : Pentium                   Base Memory   :      640 K ",
                    " Co-Processor  : Installed                 Ext. Memory   :    31744 K ",
                    " CPU Clock     : 166 Mhz                   Cache Memory  :      256 K ",
                    " Diskette Drive A : 1.44 MB, 3,5in.        Display Type      :  EGA/VGA",
                    " Diskette Drive B : None                    Serial Port(s)    :  3F8 2F8",
                    " Pri. Master Disk : User Type,  730 MB      Parallel Port(s)  :  3BC    ",
                    " Sec. Master Disk : User Type, 2111 MB                                  ",
                    " Pri. Slave Disk  : User Type, 1277 MB                                  ",
                    " Sec. Slave Disk  : None                                                ",
                    "Pipelined Burst Cache SRAM",
                ] {
                    self.line(s);
                }
                self.delay(800);
                self.line("Starting Windows 95...");
                self.delay(800);
                self.queue.push_back(Action::Clear);
                self.line("Microsoft Windows 95 Startup Menu");
                self.line("");
                self.line("  1. Windows 95");
                self.line("  2. DOS");
                self.line("");
                self.line("  Choice: 2");
                self.queue.push_back(Action::BootMenu(5000));
                self.queue.push_back(Action::Clear);
                self.line("Keyboard driver loaded.");
                self.line("DOSKEY installed.");
                self.line("");
                self.version();
            }
            Mode::Linux => {
                self.line("GNU GRUB  version 2.06");
                self.line("");
                for s in [
                    "| Debian GNU/Linux                                       |",
                    "| Advanced options for Debian GNU/Linux                  |",
                    "| Memory test (memtest86+)                               |",
                ] {
                    self.line(s);
                }
                self.delay(1000);
                self.queue.push_back(Action::Clear);
                self.line("Loading Linux 6.1.0-13-amd64 ...");
                self.line("Loading initial ramdisk ...");
                self.delay(500);
                // Long boot messages are recovered from the Debian compilation unit.
                let candidates = self.reference.strings("debianBootSequence");
                for s in candidates.into_iter().filter(|s| s.starts_with("[    ")) {
                    self.line(s);
                    self.delay(15);
                }
                self.line("Welcome to Debian GNU/Linux 12 (bookworm)!");
                for s in [
                    "Started Journal Service.",
                    "Mounted /home.",
                    "Started Network Time Synchronization.",
                    "Started OpenBSD Secure Shell server.",
                    "Started nginx - high performance web server.",
                    "Reached target Multi-User System.",
                    "Reached target Graphical Interface.",
                ] {
                    self.queue.push_back(Action::Color(10, 0));
                    self.line(format!("[  OK  ] {s}"));
                    self.delay(80);
                }
                self.queue.push_back(Action::Color(7, 0));
                self.line("");
                self.line("Debian GNU/Linux 12 srv-01 tty1");
                self.line("");
                self.line("srv-01 login: root");
                self.delay(300);
                self.line("Linux srv-01 6.1.0-13-amd64 #1 SMP Debian 6.1.55-1 x86_64");
                self.line("");
                self.line(
                    "The programs included with the Debian GNU/Linux system are free software;",
                );
                self.line("the exact distribution terms for each program are described in the");
                self.line("individual files in /usr/share/doc/*/copyright.");
                self.line("");
                self.line("Debian GNU/Linux comes with ABSOLUTELY NO WARRANTY, to the extent");
                self.line("permitted by applicable law.");
                self.line("");
                self.unix_cwd = "/root".into();
            }
            Mode::C64 => {
                self.screen.fg = 14;
                self.screen.bg = 1;
                self.screen.resize(40, 25);
                self.queue.push_back(Action::Clear);
                if !self.replay_trace("c64") {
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
        if let Some(pending) = self.pending.take() {
            self.confirm(pending, line);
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
        if cmd == "EXIT" {
            if self.mode == Mode::Dos {
                self.exited = true;
            } else {
                self.boot(Mode::Dos);
            }
            return;
        }
        if cmd == "BOOT" {
            match arg.to_uppercase().as_str() {
                "" | "DOS" => self.boot(Mode::Dos),
                "LINUX" | "UNIX" => self.boot(Mode::Linux),
                "C64" => self.boot(Mode::C64),
                "ATARI" | "ST" | "TOS" => self.boot(Mode::Atari),
                "QL" => self.boot(Mode::Ql),
                _ => self.line("Use BOOT DOS, LINUX, C64, ATARI or QL"),
            }
            return;
        }
        match self.mode {
            Mode::Linux => {
                self.unix_command(&cmd, args);
                return;
            }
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
        let cmd = cmd
            .strip_suffix(".EXE")
            .or_else(|| cmd.strip_suffix(".COM"))
            .unwrap_or(&cmd)
            .to_owned();
        match cmd.as_str() {
            "CLS" => self.queue.push_back(Action::Clear),
            "VER" => self.version(),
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
            "DIR" => self.dir(&arg),
            "CD" | "CHDIR" => {
                if arg.is_empty() {
                    self.line(self.cwd.clone());
                } else {
                    let p = vfs::normalize(&self.cwd, &arg);
                    if self.fs.directories.contains_key(&p) {
                        self.cwd = p;
                    } else {
                        self.line("Invalid directory");
                    }
                }
            }
            "TYPE" => self.type_file(&arg),
            "TREE" => {
                self.line(format!("Directory PATH listing for Volume {}", self.volume));
                self.line(format!("Volume Serial Number is {}", self.serial));
                let dirs = self.fs.directories.keys().cloned().collect::<Vec<_>>();
                for d in dirs {
                    self.line(d);
                }
            }
            "COPY" | "MOVE" | "REN" | "RENAME" => {
                if args.len() < 2 {
                    self.line("Required parameter missing");
                } else {
                    let src = vfs::normalize(&self.cwd, &args[0]);
                    let dst = vfs::normalize(&self.cwd, &args[1]);
                    let (_, items) = self.fs.list(&self.cwd, &args[0]);
                    let mut count = 0;
                    for f in items.into_iter().filter(|f| !f.directory) {
                        let source = if src.contains('*') || src.contains('?') {
                            let (d, _) = vfs::split(&src);
                            vfs::normalize(&d, &f.full_name())
                        } else {
                            src.clone()
                        };
                        if self.fs.copy(&source, &dst, cmd != "COPY") {
                            count += 1;
                        }
                    }
                    if count == 0 {
                        self.line(format!("File not found - {}", args[0]));
                    }
                    self.line(format!(
                        "        {count} file(s) {}",
                        if cmd == "COPY" { "copied" } else { "moved" }
                    ));
                }
            }
            "DEL" | "ERASE" => {
                if arg.is_empty() {
                    self.line("Required parameter missing");
                } else {
                    let p = vfs::normalize(&self.cwd, &arg);
                    if arg.contains('*') {
                        self.line("All files in directory will be deleted! Are you sure (Y/N)? ");
                        self.pending = Some(Pending::Delete(p));
                    } else if !self.fs.delete(&p) {
                        self.line(format!("File not found - {arg}"));
                    }
                }
            }
            "MKDIR" | "MD" => {
                let p = vfs::normalize(&self.cwd, &arg);
                if arg.is_empty() {
                    self.line("Required parameter missing");
                } else if !self.fs.mkdir(&p) {
                    self.line(format!("Access denied - {arg}"));
                }
            }
            "FORMAT" => {
                if arg.is_empty() {
                    self.line("Required parameter missing");
                } else {
                    let drive = arg.chars().take(2).collect::<String>().to_uppercase();
                    self.line(format!(
                        "WARNING: All data on drive {drive} will be deleted!"
                    ));
                    self.line("Continue format (Y/N)? ");
                    self.pending = Some(Pending::Format(drive));
                }
            }
            "ECHO" => self.line(arg),
            "PATH" => self.line("PATH=C:\\WINDOWS;C:\\WINDOWS\\COMMAND;C:\\DOS"),
            "SET" => {
                for s in [
                    "COMSPEC=C:\\COMMAND.COM",
                    "TEMP=C:\\WINDOWS\\TEMP",
                    "TMP=C:\\WINDOWS\\TEMP",
                    "BLASTER=A220 I7 D1 T4",
                ] {
                    self.line(s);
                }
            }
            "DATE" | "TIME" => {
                self.line(format!(
                    "Current {} is {}",
                    cmd.to_lowercase(),
                    if cmd == "DATE" {
                        date_string()
                    } else {
                        time_string()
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
            "AUTO" | "AUTORUN" => {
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
            "RUNSAVER" => self.queue.push_back(Action::SetActivity(Activity::Snake)),
            "A:" => {
                self.line("Not ready reading drive A");
                self.pending = Some(Pending::DriveA);
            }
            "C:" => {}
            "LM" | "LANDMARK" => self
                .queue
                .push_back(Action::SetActivity(Activity::Landmark)),
            "FDOS" => {
                self.line("  FakeDOS cross-platform reconstruction");
                self.line("  Original: (C) 1991-2026 by Klaus & Roger");
                self.line(format!("    Warp Factor : {}", self.warp));
                self.line(format!("    Sound       : {}", self.sound));
                self.line("  May the FAKE be with you!");
            }
            "DEFRAG" => self.queue.push_back(Action::SetActivity(Activity::Defrag)),
            "CRASH" => self.queue.push_back(Action::SetActivity(Activity::Crash)),
            "PENTAGON" => {
                self.line("Initializing modem.....");
                self.queue.push_back(Action::Sound("modem_dial".into()));
                self.delay(2000);
                self.line("ATDT 0,0015552318374");
                self.queue.push_back(Action::Sound("modem_connect".into()));
                self.delay(3000);
                self.line("Wait while initializing logon procedure.......");
                self.delay(1000);
                self.line("Connect to US headquarters");
                self.pending = Some(Pending::Password);
            }
            "WIN" | "WIN95" => self.boot(Mode::Windows),
            "ATA" => self.boot(Mode::Atari),
            "QL" => self.boot(Mode::Ql),
            "SNAKE" => self.queue.push_back(Action::SetActivity(Activity::Snake)),
            "FI" | "INVADERS" | "FAKEINV" => self
                .queue
                .push_back(Action::SetActivity(Activity::Invaders)),
            "FT" | "FAKETRIS" => self.queue.push_back(Action::SetActivity(Activity::Tetris)),
            "TURBO" | "TP" | "TPC" => self.queue.push_back(Action::SetActivity(Activity::Turbo)),
            "SETUP" => self.queue.push_back(Action::SetActivity(Activity::Setup)),
            "PRINT" => {
                self.line("Resident part of PRINT is loaded");
                self.line("Printer queue is empty");
            }
            "MODE" => self.line("Status for device CON:"),
            "HDD" => self.line("HDD is ON! But hey, the function is disabled permanently!"),
            _ => self.line("Command or filename not found"),
        }
    }
    pub fn ghost_command(&mut self, line: &str) {
        // Original AutoMode has its own scripted responses; do not destructively
        // change the virtual user's files while demonstrating COPY/MOVE/DEL.
        let original_fs = self.fs.clone();
        self.command(line);
        self.fs = original_fs;
        if let Some(pending) = self.pending.take() {
            match pending {
                Pending::Format(_) => {
                    self.confirm(Pending::Format("A:".into()), "y");
                    self.pending = None;
                }
                Pending::Password => {
                    self.confirm(Pending::Password, "");
                }
                _ => {}
            }
        }
    }
    fn dir(&mut self, arg: &str) {
        let (path, files) = self
            .fs
            .list(&self.cwd, if arg.is_empty() { "*.*" } else { arg });
        self.line(format!(" Volume in drive C is {}", self.volume));
        self.line(format!(" Volume Serial Number is {}", self.serial));
        self.line(format!(" Directory of {path}"));
        self.line("");
        let count = files.iter().filter(|f| !f.directory).count();
        let bytes: u64 = files.iter().filter(|f| !f.directory).map(|f| f.size).sum();
        for f in files {
            self.line(f.listing());
        }
        self.line(format!("      {count:3} file(s) {bytes:12} bytes"));
        self.line("              1,273,356,288 bytes free");
    }
    fn type_file(&mut self, arg: &str) {
        if arg.is_empty() {
            self.line("Required parameter missing");
            return;
        }
        let path = vfs::normalize(&self.cwd, arg);
        if let Some(f) = self.fs.get(&path) {
            if f.directory {
                self.line(format!("Access denied - {arg}"));
                return;
            }
            let name = f.full_name();
            if let Some(text) = self.reference.file_contents.get(&name).cloned() {
                self.lines(text.lines().map(str::to_owned));
            } else {
                self.line("File has no readable content.");
            }
        } else {
            self.line(format!("File not found - {arg}"));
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
                        self.delay(50 + (n * 71 % 151));
                    }
                    self.line("");
                    self.line("Format complete.");
                    self.line("");
                    self.pending = Some(Pending::Label(d));
                }
            }
            Pending::Label(_) => {
                self.volume = line.chars().take(11).collect::<String>().to_uppercase();
            }
            Pending::Delete(p) => {
                if line.trim().eq_ignore_ascii_case("y") {
                    self.fs.delete(&p);
                }
            }
            Pending::Password => {
                self.line("ACCESS DENIED");
                self.queue
                    .push_back(Action::SetActivity(Activity::Pentagon));
            }
            Pending::DriveA => {
                if line.trim().eq_ignore_ascii_case("r") {
                    self.line("Not ready reading drive A");
                    self.pending = Some(Pending::DriveA);
                }
            }
            Pending::Date | Pending::Time => {}
        }
    }
    fn unix_path(&self, arg: &str) -> String {
        let full = if arg.starts_with('/') {
            arg.to_owned()
        } else if arg == "~" || arg.is_empty() {
            "/root".into()
        } else {
            format!("{}/{}", self.unix_cwd, arg)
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
    fn unix_command(&mut self, cmd: &str, args: &[String]) {
        let arg = args.join(" ");
        let lower = cmd.to_lowercase();
        if !self.reference.unix_dispatch.commands.is_empty()
            && !self.reference.unix_dispatch.commands.contains(&lower)
        {
            self.line(format!("bash: {lower}: command not found"));
            return;
        }
        if !matches!(cmd, "PWD" | "HISTORY") {
            let trace = self
                .reference
                .unix_dispatch
                .responses
                .iter()
                .find(|r| r.command == lower && r.args == arg && r.unresolved.is_none())
                .cloned();
            if let Some(trace) = trace {
                for event in trace.events {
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
            "CLEAR"=>self.queue.push_back(Action::Clear),"PWD"=>self.line(self.unix_cwd.clone()),"WHOAMI"=>self.line("root"),"HOSTNAME"=>self.line("srv-01"),
            "UNAME"=>self.line(if arg.is_empty(){"Linux"}else{"Linux srv-01 6.1.0-13-amd64 #1 SMP PREEMPT_DYNAMIC Debian 6.1.55-1 (2023-09-29) x86_64 GNU/Linux"}),
            "ID"=>self.line("uid=0(root) gid=0(root) groups=0(root)"),
            "LS"=>{let path=args.iter().find(|a|!a.starts_with('-')).map(|s|self.unix_path(s)).unwrap_or_else(||self.unix_cwd.clone());let mut entries=std::collections::BTreeSet::new();for p in self.unix_files.keys(){if let Some(tail)=p.strip_prefix(&(path.trim_end_matches('/').to_owned()+"/")){entries.insert(tail.split('/').next().unwrap().to_owned());}}
                if let Some(files)=self.unix_fs.directories.get(&path).cloned(){
                    let hidden=arg.contains('a');let long=arg.contains('l');
                    let files=files.iter().filter(|f|hidden||!f.name.starts_with('.')).collect::<Vec<_>>();
                    if long{self.line(format!("total {}",files.len()*4));for f in files{self.line(format!("{} 1 root root {:>8} Apr  7 09:15 {}",f.permissions,f.size,f.name));}}
                    else{self.line(files.iter().map(|f|f.name.clone()).collect::<Vec<_>>().join("  "));}return;
                }
                if path=="/"{for p in ["bin","boot","dev","etc","home","lib","lib64","media","mnt","opt","proc","root","run","sbin","srv","sys","tmp","usr","var"]{entries.insert(p.into());}}
                if arg.contains('l'){self.line(format!("total {}",entries.len()*4));for e in entries{self.line(format!("-rw-r--r-- 1 root root   4096 Apr  7 09:15 {e}"));}}else{self.line(entries.into_iter().collect::<Vec<_>>().join("  "));}}
            "CD"=>{let p=self.unix_path(&arg);if p=="/"||self.unix_fs.directories.contains_key(&p)||self.unix_files.keys().any(|f|f.starts_with(&(p.clone()+"/"))){self.unix_cwd=p;}else{self.line(format!("bash: cd: {arg}: No such file or directory"));}}
            "CAT"|"LESS"|"MORE"|"HEAD"|"TAIL"=>{for a in args{let p=self.unix_path(a);if let Some(t)=self.unix_files.get(&p).cloned(){let lines=t.lines().collect::<Vec<_>>();let lines=if cmd=="HEAD"{&lines[..lines.len().min(10)]}else if cmd=="TAIL"{&lines[lines.len().saturating_sub(10)..]}else{&lines};self.lines(lines.iter().map(|s|s.to_string()));}else{self.line(format!("{}: {a}: No such file or directory",cmd.to_lowercase()));}}}
            "GREP"=>{if args.len()>=2{let pattern=&args[0];let p=self.unix_path(&args[1]);if let Some(t)=self.unix_files.get(&p).cloned(){self.lines(t.lines().filter(|l|l.contains(pattern)).map(str::to_owned));}else{self.line(format!("grep: {}: No such file or directory",args[1]));}}}
            "ECHO"=>self.line(arg),"DATE"=>self.line(format!("{} {} UTC",date_string(),time_string())),
            "HISTORY"=>{for(i,l)in self.history.clone().into_iter().enumerate(){self.line(format!("{:5}  {l}",i+1));}}
            "UPTIME"|"W"=>{self.line(format!(" {} up 3 days, 14:23,  1 user,  load average: 0.08, 0.12, 0.15",time_string()));if cmd=="W"{self.line("USER     TTY      FROM             LOGIN@   IDLE   JCPU   PCPU WHAT");self.line("root     pts/0    192.168.1.42     09:15    0.00s  0.12s  0.01s -bash");}}
            "WHO"=>self.line("root     pts/0        2026-04-07 09:15 (192.168.1.42)"),
            "FREE"=>{self.line("               total        used        free      shared  buff/cache   available");self.line("Mem:           1.9Gi       412Mi       512Mi        24Mi       1.0Gi       1.4Gi");self.line("Swap:          512Mi          0B       512Mi");}
            "DF"=>{for s in ["Filesystem      Size  Used Avail Use% Mounted on","udev           976M     0  976M   0% /dev","tmpfs          200M  592K  199M   1% /run","/dev/vda1       80G   12G   65G  16% /","tmpfs          996M     0  996M   0% /dev/shm"]{self.line(s);}}
            "IFCONFIG"=>{self.line("Command 'ifconfig' not found, but can be installed with:");self.line("apt install net-tools");}
            "PRINTENV"|"ENV"=>{self.line("SHELL=/bin/bash");self.line("USER=root");self.line("HOME=/root");self.line("PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin");}
            "REBOOT"|"HALT"|"SHUTDOWN"=>{self.line("Sending SIGTERM to remaining processes...");self.delay(300);self.line("Unmounting file systems.");self.delay(300);self.boot(Mode::Dos);}
            "SUDO"=>self.line("Already running as root"),
            "RM"|"MV"|"CP"|"MKDIR"|"TOUCH"|"CHMOD"|"CHOWN"=>self.line(format!("{}: {arg}: Operation not permitted",cmd.to_lowercase())),
            _=>self.line(format!("bash: {}: command not found",cmd.to_lowercase())),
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
pub fn time_string() -> String {
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        % 86400;
    format!("{:02}:{:02}:{:02}", n / 3600, n / 60 % 60, n % 60)
}
pub fn date_string() -> String {
    // Gregorian civil date from days since Unix epoch, independent of OS APIs.
    let days = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        / 86400;
    let z = days as i64 + 719468;
    let era = z / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let y = y + if m <= 2 { 1 } else { 0 };
    format!("{d:02}-{m:02}-{y}")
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
}
