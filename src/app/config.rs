//! What the preferences window edits: `fdos.cfg` (through [`Settings`]) and the
//! idle time before the show starts, which the original keeps in the macOS user
//! defaults as `FakeDOS_IdleTimeout` and this rewrite in `app.cfg` next to it.
use crate::settings::Settings;
use std::path::{Path, PathBuf};

/// The menu's choices in its order, 0 meaning off (array at 0x100180230).
pub const IDLE_CHOICES: [u64; 6] = [60, 120, 300, 600, 1800, 0];
/// `AppDelegate.init` (0x100009f97).
pub const DEFAULT_IDLE: u64 = 300;

/// Keys `DOSConfig` also reads, mapped to the names it writes.
const ALIASES: [(&str, &str); 4] = [
    ("HARDDISK", "HDD"),
    ("DOSSAVERSTART", "SAVERSTART"),
    ("WARP", "WARPFACTOR"),
    ("LOGGING", "LOG"),
];

fn canonical(key: &str) -> String {
    let key = key.trim().to_uppercase();
    ALIASES
        .iter()
        .find(|(alias, _)| *alias == key)
        .map_or(key, |(_, name)| (*name).to_owned())
}

/// `existing` with the values of `settings`: comments, order and keys this rewrite
/// does not know (the original's `Sfx...` lines) are kept.
pub fn merge(existing: &str, settings: &Settings) -> String {
    let fresh = settings.to_text();
    if existing.trim().is_empty() {
        return fresh;
    }
    let mut wanted: Vec<(String, &str, bool)> = fresh
        .lines()
        .filter_map(|l| l.split_once('=').map(|(k, _)| (canonical(k), l, false)))
        .collect();
    let mut out = String::new();
    for line in existing.lines() {
        let known = (!line.trim_start().starts_with('#'))
            .then(|| line.split_once('='))
            .flatten()
            .and_then(|(k, _)| {
                let key = canonical(k);
                wanted.iter_mut().find(|w| w.0 == key)
            });
        match known {
            Some(entry) => {
                out += entry.1;
                entry.2 = true;
            }
            None => out += line,
        }
        out.push('\n');
    }
    for (_, line, _) in wanted.iter().filter(|w| !w.2) {
        out += line;
        out.push('\n');
    }
    out
}

pub fn app_path(config: &Path) -> PathBuf {
    config.with_file_name("app.cfg")
}

/// A `key=value` line of `app.cfg`.
pub fn app_value(config: &Path, key: &str) -> Option<String> {
    let text = std::fs::read_to_string(app_path(config)).ok()?;
    text.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == key).then(|| v.trim().to_owned())
    })
}

pub fn set_app_value(config: &Path, key: &str, value: &str) -> Result<(), String> {
    let text = std::fs::read_to_string(app_path(config)).unwrap_or_default();
    let mut out: String = text
        .lines()
        .filter(|l| l.split_once('=').is_none_or(|(k, _)| k.trim() != key))
        .map(|l| format!("{l}\n"))
        .collect();
    out += &format!("{key}={value}\n");
    replace(&app_path(config), &out)
}

/// Seconds, 0 for off.
pub fn load_idle(config: &Path) -> u64 {
    app_value(config, "IdleTimeout")
        .and_then(|v| v.parse().ok())
        .unwrap_or(DEFAULT_IDLE)
}

/// Replace a file without leaving it half written.
fn replace(path: &Path, text: &str) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{}: {e}", path.display());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(fail)?;
    }
    let temporary = path.with_extension("new");
    std::fs::write(&temporary, text).map_err(fail)?;
    std::fs::rename(&temporary, path).map_err(fail)
}

pub fn save_idle(config: &Path, seconds: u64) -> Result<(), String> {
    set_app_value(config, "IdleTimeout", &seconds.to_string())
}

pub fn save_settings(config: &Path, settings: &Settings) -> Result<(), String> {
    let existing = match std::fs::read(config) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        // Never overwrite a file that exists but cannot be read.
        Err(e) => return Err(format!("{}: {e}", config.display())),
    };
    replace(config, &merge(&existing, settings))
}

pub fn idle_label(seconds: u64) -> String {
    if seconds == 0 {
        "Auto-start: Off".into()
    } else {
        format!("Auto-start after: {} min", seconds / 60)
    }
}

/// The submenu entries (`setupMenuBar` 0x100006590..).
pub fn choice_label(seconds: u64) -> String {
    match seconds {
        0 => "Off (manual only)".into(),
        60..=119 => "After 1 minute idle".into(),
        _ => format!("After {} minutes idle", seconds / 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merging_keeps_comments_and_unknown_keys() {
        let settings = Settings {
            warp: 4,
            password: "x".into(),
            ..Settings::default()
        };
        let old = "# mine\n warp = 2\nSfxBeep=OFF\nDosSaverStart=12\n# Password=\n";
        let new = merge(old, &settings);
        assert!(new.starts_with("# mine\nWarpFactor=4\nSfxBeep=OFF\nSaverStart=30\n# Password=\n"));
        assert!(new.contains("\nPassword=x\n"));
        assert_eq!(new.matches("WarpFactor").count(), 1);
        assert_eq!(Settings::parse(&new), settings);
        assert_eq!(merge(&new, &settings), new);
        assert_eq!(merge("", &settings), settings.to_text());
    }

    #[test]
    fn idle_time_is_stored_beside_the_settings() {
        let dir = std::env::temp_dir().join(format!("fakedos-config-test-{}", std::process::id()));
        let config = dir.join("fdos.cfg");
        assert_eq!(load_idle(&config), DEFAULT_IDLE);
        save_idle(&config, 0).unwrap();
        assert_eq!(load_idle(&config), 0);
        save_settings(&config, &Settings::default()).unwrap();
        assert_eq!(Settings::load(&config).unwrap(), Settings::default());
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(idle_label(300), "Auto-start after: 5 min");
        assert_eq!(choice_label(60), "After 1 minute idle");
    }
}
