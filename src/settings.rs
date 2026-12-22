//! The original's `fdos.cfg` (`DOSConfig`, load 0x10002c9e0, save 0x10002dc30) and the
//! password prompt it enables (`DOSLogic.exitPasswordAccepted`, 0x1000c6b50).
//!
//! The Mac file is `~/Library/Application Support/FakeDOS/fdos.cfg` (0x10002c760). The
//! per-host locations used here are this rewrite's choice. A missing file leaves the
//! defaults in place and nothing is created, as in the original; only its preferences
//! window writes the file.
use crate::{machine::Mode, screen::Screen};
use std::path::{Path, PathBuf};

/// Keys written for the five autorun guests, in `ghost::Guest::ALL` order.
const GUEST_KEYS: [&str; 5] = ["AutoLinux", "AutoWin95", "AutoC64", "AutoAtari", "AutoQL"];
/// `SoundEffect.rawValue` (0x1001337e0) in `allCases` order. `DOSConfig.save` writes
/// each as `Sfx` plus the name with its first letter capitalised.
const EFFECTS: [&str; 16] = [
    "dosMemoryTest",
    "dosPostBeep",
    "dosFloppyBoot",
    "dosDriveA",
    "dosModem",
    "dosLandmark",
    "dosTurboPascal",
    "dosFaketris",
    "dosFakeInvaders",
    "win95Disk",
    "win95Floppy",
    "atariFloppy",
    "atariKeyClick",
    "atariBell",
    "qlMicrodrive",
    "qlBeep",
];
/// One of the single sound switches. The guests' floppy, Atari and QL effects are
/// kept in the file but those sounds are not played by this rewrite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    MemoryTest,
    PostBeep,
    FloppyBoot,
    DriveA,
    Modem,
    Landmark,
    TurboPascal,
    Faketris,
    FakeInvaders,
    Win95Disk,
}
/// `AutoGuest.levelNames` (0x100183a50..0x100183a80), matched ignoring case (0x100012b20).
const LEVEL_NAMES: [&str; 4] = ["Off", "Rare", "Normal", "Often"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub auto_run: bool,
    /// Idle seconds at the DOS prompt before the ghost writer starts.
    pub auto_type_start: u64,
    /// Seconds the ghost writer pauses between commands.
    pub auto_delay: u64,
    pub sound: bool,
    pub volume: u8,
    /// Ctrl+C allowed.
    pub break_enabled: bool,
    pub hdd: bool,
    /// DOS snake screen saver; only used while `auto_run` is off (editLine 0x1000b3ff0).
    pub saver: bool,
    pub saver_start: u64,
    pub warp: u8,
    pub password: String,
    /// Append DOS commands to fdos.log.
    pub log: bool,
    /// Bit n set: effect n of `EFFECTS` is off.
    pub muted: u16,
    /// Parsed and kept; this rewrite never locks the machine.
    pub lock_on_exit: bool,
    pub sound_dos: bool,
    pub sound_atari: bool,
    pub sound_ql: bool,
    pub sound_windows: bool,
    pub auto_mix: usize,
    pub guest_levels: [usize; 5],
}

impl Default for Settings {
    /// `DOSLogic.init` (0x1000b279a..0x1000b2969), repeated by the preferences window's
    /// `resetToDefaults`.
    fn default() -> Self {
        Self {
            auto_run: true,
            auto_type_start: 15,
            auto_delay: 5,
            sound: true,
            volume: 100,
            break_enabled: true,
            hdd: false,
            saver: false,
            saver_start: 30,
            warp: 1,
            password: String::new(),
            log: false,
            muted: 0,
            lock_on_exit: true,
            // Guess: SoundSystem.defaults (0x100012400) is taken to enable every system.
            sound_dos: true,
            sound_atari: true,
            sound_ql: true,
            sound_windows: true,
            auto_mix: 2,
            guest_levels: [2; 5],
        }
    }
}

/// `DOSConfig.boolValue`: ON, TRUE, 1 or YES in any case; everything else is off.
fn flag(value: &str) -> bool {
    matches!(value.to_uppercase().as_str(), "ON" | "TRUE" | "1" | "YES")
}
fn number(value: &str, min: i64, max: i64) -> Option<i64> {
    value.parse().ok().filter(|n| (min..=max).contains(n))
}

impl Settings {
    /// `KEY=VALUE` lines, split at the first `=`, both sides trimmed, keys matched in
    /// upper case. Out-of-range numbers and unknown keys are ignored.
    pub fn parse(text: &str) -> Self {
        let mut s = Self::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let (key, value) = (key.trim().to_uppercase(), value.trim());
            match key.as_str() {
                "AUTORUN" => s.auto_run = flag(value),
                "AUTOTYPESTART" => {
                    if let Some(n) = number(value, 1, i64::MAX) {
                        s.auto_type_start = n as u64;
                    }
                }
                "AUTODELAY" => {
                    if let Some(n) = number(value, 1, i64::MAX) {
                        s.auto_delay = n as u64;
                    }
                }
                "SOUND" => s.sound = flag(value),
                "VOLUME" => {
                    if let Some(n) = number(value, 0, 100) {
                        s.volume = n as u8;
                    }
                }
                "BREAK" => s.break_enabled = flag(value),
                "HDD" | "HARDDISK" => s.hdd = flag(value),
                "SAVER" => s.saver = flag(value),
                "SAVERSTART" | "DOSSAVERSTART" => {
                    if let Some(n) = number(value, 1, i64::MAX) {
                        s.saver_start = n as u64;
                    }
                }
                "WARPFACTOR" | "WARP" => {
                    if let Some(n) = number(value, 1, 9) {
                        s.warp = n as u8;
                    }
                }
                "PASSWORD" => s.password = value.to_owned(),
                "LOG" | "LOGGING" => s.log = flag(value),
                "LOCKONEXIT" => s.lock_on_exit = flag(value),
                "SOUNDDOS" => s.sound_dos = flag(value),
                "SOUNDATA" => s.sound_atari = flag(value),
                "SOUNDQL" => s.sound_ql = flag(value),
                "SOUNDWIN" => s.sound_windows = flag(value),
                "AUTOMIX" => {
                    if let Some(n) = number(value, 0, 4) {
                        s.auto_mix = n as usize;
                    }
                }
                _ if key.starts_with("SFX") => {
                    if let Some(bit) = EFFECTS.iter().position(|e| e.to_uppercase() == key[3..]) {
                        s.muted = s.muted & !(1 << bit) | u16::from(!flag(value)) << bit;
                    }
                }
                _ => {
                    let Some(guest) = GUEST_KEYS.iter().position(|k| k.to_uppercase() == key)
                    else {
                        continue;
                    };
                    let level = LEVEL_NAMES
                        .iter()
                        .position(|n| n.eq_ignore_ascii_case(value))
                        .or_else(|| number(value, 0, 3).map(|n| n as usize));
                    if let Some(level) = level {
                        s.guest_levels[guest] = level;
                    }
                }
            }
        }
        s
    }

    /// The layout of `DOSConfig.save`.
    pub fn to_text(&self) -> String {
        let on = |b: bool| if b { "ON" } else { "OFF" };
        let mut text = format!(
            "# FakeDOS Configuration\n# Edit this file or use the SETUP command\n\
             AutoRun={}\nAutoTypeStart={}\nAutoDelay={}\nSound={}\nVolume={}\nBreak={}\n\
             HDD={}\nSaver={}\nSaverStart={}\nWarpFactor={}\nPassword={}\nLog={}\n\
             LockOnExit={}\nSoundDOS={}\nSoundAta={}\nSoundQL={}\nSoundWin={}\n",
            on(self.auto_run),
            self.auto_type_start,
            self.auto_delay,
            on(self.sound),
            self.volume,
            on(self.break_enabled),
            on(self.hdd),
            on(self.saver),
            self.saver_start,
            self.warp,
            self.password,
            on(self.log),
            on(self.lock_on_exit),
            on(self.sound_dos),
            on(self.sound_atari),
            on(self.sound_ql),
            on(self.sound_windows),
        );
        for (bit, name) in EFFECTS.iter().enumerate() {
            let (first, rest) = name.split_at(1);
            let value = on(self.muted & 1 << bit == 0);
            text += &format!("Sfx{}{rest}={value}\n", first.to_uppercase());
        }
        text += &format!("AutoMix={}\n", self.auto_mix);
        for (key, level) in GUEST_KEYS.iter().zip(self.guest_levels) {
            text += &format!("{key}={}\n", LEVEL_NAMES[level.min(3)]);
        }
        text
    }

    /// A missing file means the defaults.
    pub fn load(path: &Path) -> Result<Self, String> {
        match std::fs::read(path) {
            Ok(bytes) => Ok(Self::parse(&String::from_utf8_lossy(&bytes))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// Write the defaults if there is no file yet, so there is something to edit.
    pub fn create_if_missing(path: &Path) -> Result<(), String> {
        use std::io::Write;
        let fail = |e: std::io::Error| format!("{}: {e}", path.display());
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(fail)?;
        }
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
        {
            Ok(mut file) => file
                .write_all(Self::default().to_text().as_bytes())
                .map_err(fail),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
            Err(e) => Err(fail(e)),
        }
    }

    /// Whether the guest shown in `mode` may make noise. Linux and the C64 are silent.
    pub fn system_sound(&self, mode: Mode) -> bool {
        match mode {
            Mode::Dos => self.sound_dos,
            Mode::Atari => self.sound_atari,
            Mode::Ql => self.sound_ql,
            Mode::Windows => self.sound_windows,
            Mode::Linux | Mode::C64 => true,
        }
    }
}

/// `writeToLog` 0x1000c9790: fdos.log beside the settings file, one
/// "yyyy-MM-dd HH:mm:ss<tab>COMMAND<tab>parameters" line per DOS command.
pub fn log_command(config: &Path, time: &str, line: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut words = line.split_whitespace();
    let Some(command) = words.next() else {
        return Ok(());
    };
    let params = words.collect::<Vec<_>>().join(" ");
    let path = config.with_file_name("fdos.log");
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)?;
    writeln!(file, "{time}\t{}\t{params}", command.to_uppercase())
}

/// `%APPDATA%\FakeDOS\fdos.cfg` on Windows, else `$XDG_CONFIG_HOME/FakeDOS/fdos.cfg`
/// (`~/.config`).
pub fn default_path() -> Option<PathBuf> {
    let var = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let base = if cfg!(windows) {
        var("APPDATA")?
    } else {
        var("XDG_CONFIG_HOME").or_else(|| Some(var("HOME")?.join(".config")))?
    };
    Some(base.join("FakeDOS").join("fdos.cfg"))
}

/// Whether `line` would end the program from this prompt.
pub fn ends_session(mode: Mode, line: &str) -> bool {
    let first = line
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_uppercase();
    match mode {
        Mode::Dos => first == "EXIT",
        Mode::Linux => first == "EXIT" || first == "LOGOUT",
        _ => false,
    }
}

/// `exitPasswordAccepted` (0x1000c6b50): "Password: ", one `*` per character, Enter
/// compares exactly, Esc gives up silently.
pub struct ExitPrompt {
    typed: String,
    /// The command to run once the password is accepted.
    pub command: String,
}
impl ExitPrompt {
    pub fn start(screen: &mut Screen, command: String) -> Self {
        screen.write("Password: ");
        Self {
            typed: String::new(),
            command,
        }
    }
    pub fn type_text(&mut self, screen: &mut Screen, text: &str) {
        for c in text.chars().filter(|c| !c.is_control()) {
            self.typed.push(c);
            screen.put('*');
        }
    }
    pub fn backspace(&mut self, screen: &mut Screen) {
        if self.typed.pop().is_some() {
            screen.put('\u{8}');
        }
    }
    pub fn cancel(self, screen: &mut Screen) {
        screen.writeln("");
    }
    pub fn submit(self, screen: &mut Screen, password: &str) -> bool {
        screen.writeln("");
        let accepted = self.typed == password;
        if !accepted {
            screen.writeln("Wrong password.");
            screen.writeln("");
        }
        accepted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_text_round_trips() {
        let mut s = Settings::default();
        assert_eq!(Settings::parse(&s.to_text()), s);
        s.password = "a=b c".into();
        s.auto_run = false;
        s.saver = true;
        s.guest_levels = [0, 1, 2, 3, 0];
        s.warp = 9;
        assert_eq!(Settings::parse(&s.to_text()), s);
    }

    #[test]
    fn accepts_aliases_and_rejects_out_of_range_values() {
        let s = Settings::parse(
            " warp = 7 \r\ndossaverstart=9\nHardDisk=yes\nlogging=1\nsound=nope\n\
             VOLUME=101\nAutoDelay=0\nAutoMix=5\nautoql=often\nAutoC64=0\n# Password\n",
        );
        assert_eq!(
            (s.warp, s.saver_start, s.hdd, s.log, s.sound),
            (7, 9, true, true, false)
        );
        assert_eq!((s.volume, s.auto_delay, s.auto_mix), (100, 5, 2));
        assert_eq!(s.guest_levels, [2, 2, 0, 2, 3]);
        assert!(s.password.is_empty());
    }

    #[test]
    fn exit_prompt_masks_and_compares() {
        let mut screen = Screen::new(80, 25);
        let mut p = ExitPrompt::start(&mut screen, "exit".into());
        p.type_text(&mut screen, "abx");
        p.backspace(&mut screen);
        p.type_text(&mut screen, "c");
        assert_eq!(screen.text().lines().next(), Some("Password: ***"));
        assert!(p.submit(&mut screen, "abc"));
        let mut p = ExitPrompt::start(&mut screen, "exit".into());
        p.type_text(&mut screen, "ABC");
        assert!(!p.submit(&mut screen, "abc"));
        assert!(screen.text().contains("Wrong password."));
        assert!(ends_session(Mode::Dos, " exit "));
        assert!(!ends_session(Mode::Dos, "logout"));
        assert!(!ends_session(Mode::Ql, "exit"));
    }
    #[test]
    fn effect_switches_round_trip() {
        let s = Settings::parse("SfxDosModem=OFF\nsfxqlbeep=no\nSfxUnknown=OFF\n");
        assert_eq!(s.muted, 1 << 4 | 1 << 15);
        let text = s.to_text();
        assert!(text.contains("SoundWin=ON\nSfxDosMemoryTest=ON\n"));
        assert!(text.contains("SfxDosModem=OFF\n"));
        assert!(text.contains("SfxQlBeep=OFF\nAutoMix=2\n"));
        assert_eq!(Settings::parse(&text), s);
    }
    #[test]
    fn command_log_appends_tab_separated_lines() {
        let dir = std::env::temp_dir().join(format!("fakedos-log-{}", std::process::id()));
        let config = dir.join("fdos.cfg");
        log_command(&config, "2026-03-07 09:05:04", "  dir   /w Games ").unwrap();
        log_command(&config, "2026-03-07 09:05:05", "").unwrap();
        log_command(&config, "2026-03-07 09:05:06", "cls").unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("fdos.log")).unwrap(),
            "2026-03-07 09:05:04\tDIR\t/w Games\n2026-03-07 09:05:06\tCLS\t\n"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
