//! The status item of the original (`setupMenuBar` 0x1000062e0) as a tray icon, and
//! its idle monitor (`startIdleMonitoring` 0x100007170). The show, the settings and
//! the welcome panel each run as their own process of this program.
//!
//! The `sdl3` crate does not wrap SDL's tray, hence the calls into `sdl3::sys`.
use super::{config, idle::IdleSource, Paths};
use crate::graphics::{Font, Frame};
use sdl3::sys::tray::*;
use std::{
    ffi::{c_void, CString},
    process::{Child, Command},
    sync::Mutex,
    time::{Duration, Instant},
};

/// The idle monitor's timer interval.
const CHECK: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Start,
    /// Index into [`config::IDLE_CHOICES`].
    Idle(usize),
    Settings,
    Quit,
}

static CLICKED: Mutex<Vec<Action>> = Mutex::new(Vec::new());

fn code(action: Action) -> usize {
    match action {
        Action::Start => 1,
        Action::Settings => 2,
        Action::Quit => 3,
        Action::Idle(i) => 10 + i,
    }
}

fn action(code: usize) -> Option<Action> {
    match code {
        1 => Some(Action::Start),
        2 => Some(Action::Settings),
        3 => Some(Action::Quit),
        n => (n >= 10).then(|| Action::Idle(n - 10)),
    }
}

unsafe extern "C" fn clicked(data: *mut c_void, _: *mut SDL_TrayEntry) {
    if let (Some(action), Ok(mut queue)) = (action(data as usize), CLICKED.lock()) {
        queue.push(action);
    }
}

/// Whether the show is due: it starts once neither the user nor this program has
/// done anything for `timeout` seconds (0: never).
pub fn due(timeout: u64, idle: Duration, since_show: Duration) -> bool {
    timeout > 0 && idle.min(since_show).as_secs() >= timeout
}

/// "C:\>", the title of the original's menu bar item.
pub fn icon(font: &Font) -> Frame {
    let mut f = Frame::new(32, 32);
    f.rect(0, 6, 32, 20, [0, 0, 0]);
    for (i, ch) in "C:\\>".chars().enumerate() {
        f.glyph(font, ch, i as i32 * 8, 8, 1, [0, 255, 65], None);
    }
    f
}

struct Tray {
    tray: *mut SDL_Tray,
    timeout: *mut SDL_TrayEntry,
    choices: Vec<*mut SDL_TrayEntry>,
}

impl Drop for Tray {
    fn drop(&mut self) {
        // SAFETY: created by `SDL_CreateTray` and destroyed once, on its thread.
        unsafe { SDL_DestroyTray(self.tray) };
    }
}

/// Append an entry; a null label is a separator.
///
/// # Safety
/// `menu` must be a live tray menu and this the thread that made it.
unsafe fn entry(
    menu: *mut SDL_TrayMenu,
    label: Option<&str>,
    flags: SDL_TrayEntryFlags,
    on_click: Option<Action>,
) -> Result<*mut SDL_TrayEntry, String> {
    let label = label.map(|l| CString::new(l).unwrap_or_default());
    let text = label.as_ref().map_or(std::ptr::null(), |l| l.as_ptr());
    let entry = SDL_InsertTrayEntryAt(menu, -1, text, flags);
    if entry.is_null() {
        return Err(sdl3::get_error().to_string());
    }
    if let Some(a) = on_click {
        SDL_SetTrayEntryCallback(entry, Some(clicked), code(a) as *mut c_void);
    }
    Ok(entry)
}

impl Tray {
    fn new(font: &Font, idle_works: bool) -> Result<Self, String> {
        let mut image = icon(font);
        let surface = sdl3::surface::Surface::from_data(
            &mut image.pixels,
            32,
            32,
            32 * 4,
            sdl3::pixels::PixelFormat::RGBA32,
        )
        .map_err(|e| e.to_string())?;
        // SAFETY: called on the main thread with video initialised; the surface and
        // strings outlive the calls that read them.
        unsafe {
            let tray = SDL_CreateTray(surface.raw(), c"FakeDOS".as_ptr());
            if tray.is_null() {
                return Err(sdl3::get_error().to_string());
            }
            let mut this = Self {
                tray,
                timeout: std::ptr::null_mut(),
                choices: Vec::new(),
            };
            let menu = SDL_CreateTrayMenu(tray);
            let button = SDL_TRAYENTRY_BUTTON;
            entry(menu, Some("Start FakeDOS"), button, Some(Action::Start))?;
            entry(menu, None, button, None)?;
            this.timeout = entry(menu, Some("Auto-start"), SDL_TRAYENTRY_SUBMENU, None)?;
            let submenu = SDL_CreateTraySubmenu(this.timeout);
            for (i, &seconds) in config::IDLE_CHOICES.iter().enumerate() {
                this.choices.push(entry(
                    submenu,
                    Some(&config::choice_label(seconds)),
                    SDL_TRAYENTRY_CHECKBOX,
                    Some(Action::Idle(i)),
                )?);
            }
            if !idle_works {
                entry(submenu, None, button, None)?;
                let note = "Idle time is not available here";
                entry(submenu, Some(note), button | SDL_TRAYENTRY_DISABLED, None)?;
            }
            entry(menu, None, button, None)?;
            entry(
                menu,
                Some("Settings\u{2026}"),
                button,
                Some(Action::Settings),
            )?;
            entry(menu, None, button, None)?;
            entry(menu, Some("Quit"), button, Some(Action::Quit))?;
            Ok(this)
        }
    }

    fn show_timeout(&self, seconds: u64) {
        let label = CString::new(config::idle_label(seconds)).unwrap_or_default();
        // SAFETY: the entries live as long as the tray.
        unsafe {
            SDL_SetTrayEntryLabel(self.timeout, label.as_ptr());
            for (&choice, &value) in self.choices.iter().zip(&config::IDLE_CHOICES) {
                SDL_SetTrayEntryChecked(choice, value == seconds);
            }
        }
    }
}

/// A child process of this program, at most one of its kind at a time.
#[derive(Default)]
struct Slot(Option<Child>);

impl Slot {
    fn running(&mut self) -> bool {
        if let Some(child) = &mut self.0 {
            if matches!(child.try_wait(), Ok(None)) {
                return true;
            }
            self.0 = None;
        }
        false
    }

    fn start(&mut self, paths: &Paths, args: &[&str]) {
        if self.running() {
            return;
        }
        let spawned = std::env::current_exe().and_then(|exe| {
            let mut command = Command::new(exe);
            command.args(args).arg("--data").arg(&paths.data);
            command.arg("--assets").arg(&paths.assets);
            if let Some(config) = &paths.config {
                command.arg("--config").arg(config);
            }
            command.spawn()
        });
        match spawned {
            Ok(child) => self.0 = Some(child),
            Err(e) => eprintln!("FakeDOS: cannot start {args:?}: {e}"),
        }
    }

    fn stop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Hold a lock file for as long as the tray runs; `None` if another one does.
fn only_instance(config: &std::path::Path) -> Option<std::fs::File> {
    let path = config.with_file_name("tray.lock");
    std::fs::create_dir_all(path.parent()?).ok()?;
    let file = std::fs::File::create(path).ok()?;
    file.try_lock().ok()?;
    Some(file)
}

pub fn run(paths: &Paths, welcome: bool) -> Result<(), String> {
    let config_path = paths.config.clone().ok_or("No settings directory found")?;
    let Some(_lock) = only_instance(&config_path) else {
        eprintln!("FakeDOS: the tray icon is already running");
        return Ok(());
    };
    let font = Font::load(&paths.data)?;
    let sdl = sdl3::init().map_err(|e| e.to_string())?;
    let video = sdl.video().map_err(|e| e.to_string())?;
    // A program that runs all day must not keep the computer awake.
    let _ = video.enable_screen_saver();
    let mut events = sdl.event_pump().map_err(|e| e.to_string())?;
    let mut source = IdleSource::new();
    let tray = Tray::new(&font, source.is_some()).map_err(|e| {
        format!("No tray icon: {e}\nOn Linux this needs libayatana-appindicator3 and a panel with a tray.")
    })?;
    let mut timeout = config::load_idle(&config_path);
    tray.show_timeout(timeout);
    let (mut show, mut settings, mut greeting) =
        (Slot::default(), Slot::default(), Slot::default());
    if welcome {
        greeting.start(paths, &["--welcome"]);
    }
    let mut free_since = Instant::now();
    let mut next_check = Instant::now() + CHECK;
    loop {
        if let Some(sdl3::event::Event::Quit { .. }) =
            events.wait_event_timeout(Duration::from_millis(100))
        {
            break;
        }
        let actions = CLICKED
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default();
        let mut quit = false;
        for action in actions {
            match action {
                Action::Start => show.start(paths, &["--fullscreen"]),
                Action::Settings => settings.start(paths, &["--preferences"]),
                Action::Idle(i) => {
                    if let Some(&seconds) = config::IDLE_CHOICES.get(i) {
                        if let Err(e) = config::save_idle(&config_path, seconds) {
                            eprintln!("FakeDOS: {e}");
                        }
                        timeout = seconds;
                        tray.show_timeout(timeout);
                    }
                }
                Action::Quit => quit = true,
            }
        }
        if quit {
            break;
        }
        let now = Instant::now();
        if show.running() {
            free_since = now;
        }
        settings.running();
        greeting.running();
        if now < next_check {
            continue;
        }
        next_check = now + CHECK;
        // The preferences window may have changed it.
        let stored = config::load_idle(&config_path);
        if stored != timeout {
            timeout = stored;
            tray.show_timeout(timeout);
        }
        if timeout == 0 || show.running() {
            continue;
        }
        let Some(source) = &mut source else { continue };
        let Some(idle) = source.idle() else { continue };
        if source.busy() {
            free_since = now;
        } else if due(timeout, idle, now - free_since) {
            greeting.stop();
            show.start(paths, &["--fullscreen"]);
            free_since = now;
        }
    }
    show.stop();
    settings.stop();
    greeting.stop();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_only_after_the_whole_idle_time() {
        let s = Duration::from_secs;
        assert!(due(300, s(300), s(400)));
        assert!(!due(300, s(299), s(400)));
        assert!(!due(300, s(9000), s(10)));
        assert!(!due(0, s(9000), s(9000)));
    }

    #[test]
    fn menu_codes_round_trip() {
        for a in [
            Action::Start,
            Action::Settings,
            Action::Quit,
            Action::Idle(5),
        ] {
            assert_eq!(action(code(a)), Some(a));
        }
    }
}
