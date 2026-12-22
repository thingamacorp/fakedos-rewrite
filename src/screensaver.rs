//! Windows screen saver conventions (`/s`, `/c`, `/p`, leaving on input). The original
//! is a Mac app with no equivalent, so this whole module is the rewrite's own.
//! It only reads events sent to its own window: no hooks, no locking, no autostart.
use sdl3::event::Event;
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Launch {
    Normal,
    /// `/s`: fullscreen, leave on any input.
    Saver,
    /// `/c[:hwnd]`, or a `.scr` started without arguments.
    Configure,
    /// `/p hwnd`: draw into the dialog's little monitor. Not supported.
    Preview,
}

/// The mode an argument selects, and whether a window handle follows separately.
pub fn parse_argument(arg: &str) -> Option<(Launch, bool)> {
    let rest = arg.strip_prefix('/').or_else(|| arg.strip_prefix('-'))?;
    let (name, attached) = match rest.split_once(':') {
        Some((name, _)) => (name, true),
        None => (rest, false),
    };
    let launch = match name.to_ascii_lowercase().as_str() {
        "s" => Launch::Saver,
        "c" => Launch::Configure,
        "p" => Launch::Preview,
        _ => return None,
    };
    Some((launch, launch != Launch::Saver && !attached))
}

pub fn is_scr(exe: &Path) -> bool {
    exe.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("scr"))
}

/// Windows starts a screen saver with System32 as the working directory, so also look
/// for data next to the program.
pub fn beside_exe(default: PathBuf, name: &str) -> PathBuf {
    if default.exists() {
        return default;
    }
    std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join(name)))
        .filter(|p| p.exists())
        .unwrap_or(default)
}

// Guesses: Windows publishes no thresholds. Entering fullscreen can itself produce
// pointer events, and a resting mouse jitters.
const SETTLE: Duration = Duration::from_millis(500);
const MOUSE_SLACK: f32 = 8.0;

pub struct InputWatch {
    started: Instant,
    pointer: Option<(f32, f32)>,
}
impl InputWatch {
    pub fn new(now: Instant) -> Self {
        Self {
            started: now,
            pointer: None,
        }
    }
    /// Whether this event should end the screen saver.
    pub fn ends(&mut self, event: &Event, now: Instant) -> bool {
        match *event {
            Event::KeyDown { repeat: false, .. }
            | Event::MouseButtonDown { .. }
            | Event::MouseWheel { .. }
            | Event::FingerDown { .. } => true,
            Event::MouseMotion { x, y, .. } => self.moved(x, y, now),
            _ => false,
        }
    }
    fn moved(&mut self, x: f32, y: f32, now: Instant) -> bool {
        if now.duration_since(self.started) < SETTLE {
            self.pointer = Some((x, y));
            return false;
        }
        let (ox, oy) = *self.pointer.get_or_insert((x, y));
        (x - ox).abs() > MOUSE_SLACK || (y - oy).abs() > MOUSE_SLACK
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_arguments() {
        assert_eq!(parse_argument("/S"), Some((Launch::Saver, false)));
        assert_eq!(parse_argument("/c:1234"), Some((Launch::Configure, false)));
        assert_eq!(parse_argument("/c"), Some((Launch::Configure, true)));
        assert_eq!(parse_argument("-p"), Some((Launch::Preview, true)));
        assert_eq!(parse_argument("--mute"), None);
        assert_eq!(parse_argument("/x"), None);
        assert!(is_scr(Path::new("FakeDOS.SCR")));
        assert!(!is_scr(Path::new("fakedos.exe")));
    }

    #[test]
    fn small_or_early_mouse_movement_is_ignored() {
        let start = Instant::now();
        let mut watch = InputWatch::new(start);
        assert!(!watch.moved(0.0, 0.0, start));
        assert!(!watch.moved(500.0, 500.0, start + Duration::from_millis(100)));
        let later = start + Duration::from_secs(1);
        assert!(!watch.moved(503.0, 500.0, later));
        assert!(watch.moved(520.0, 500.0, later));
    }
}
