//! Seconds since the user last used the computer, asked from the operating system.
//! Only queries: no keyboard or mouse hooks, no input grabbing, nothing locks.
//!
//! The original asks `CGEventSourceSecondsSinceLastEventType` for mouse moves and
//! key presses every 5 s (0x10000736b, 0x10000737f). The equivalents here are
//! `GetLastInputInfo` on Windows, and on Linux the X screen saver extension or,
//! under Wayland, the desktop's D-Bus idle counter.
use std::time::Duration;

pub struct IdleSource(platform::Source);

impl IdleSource {
    /// `None` when this session offers no way to ask.
    pub fn new() -> Option<Self> {
        let mut source = Self(platform::Source::new()?);
        source.idle()?;
        Some(source)
    }

    pub fn idle(&mut self) -> Option<Duration> {
        self.0.idle()
    }

    /// Something else owns the display (a full-screen program, a presentation, a
    /// locked session). The original likewise holds back while another program
    /// keeps the display on. Only Windows can be asked.
    pub fn busy(&self) -> bool {
        platform::busy()
    }
}

/// The first unsigned number of a `gdbus` reply such as `(uint64 1234,)`.
#[cfg_attr(windows, allow(dead_code))]
fn parse_reply(reply: &str) -> Option<u64> {
    reply
        .trim()
        .trim_start_matches('(')
        .split([',', ')'])
        .next()?
        .split_whitespace()
        .last()?
        .parse()
        .ok()
}

#[cfg(windows)]
mod platform {
    use std::time::Duration;

    #[repr(C)]
    struct LastInputInfo {
        size: u32,
        time: u32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetLastInputInfo(info: *mut LastInputInfo) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetTickCount() -> u32;
    }
    #[link(name = "shell32")]
    extern "system" {
        fn SHQueryUserNotificationState(state: *mut i32) -> i32;
    }

    pub struct Source;
    impl Source {
        pub fn new() -> Option<Self> {
            Some(Self)
        }
        pub fn idle(&mut self) -> Option<Duration> {
            let mut info = LastInputInfo {
                size: std::mem::size_of::<LastInputInfo>() as u32,
                time: 0,
            };
            // SAFETY: `info` is a correctly sized LASTINPUTINFO.
            let (ok, now) = unsafe { (GetLastInputInfo(&mut info), GetTickCount()) };
            (ok != 0).then(|| Duration::from_millis(u64::from(now.wrapping_sub(info.time))))
        }
    }

    pub fn busy() -> bool {
        let mut state = 0;
        // SAFETY: plain out parameter.
        let result = unsafe { SHQueryUserNotificationState(&mut state) };
        // 1 locked or no screen saver wanted, 2 full screen, 3 full-screen Direct3D,
        // 4 presentation mode.
        result >= 0 && matches!(state, 1..=4)
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::{
        ffi::{c_char, c_int, c_ulong, c_void},
        process::Command,
        time::Duration,
    };

    #[link(name = "dl")]
    extern "C" {
        fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    }

    /// `XScreenSaverInfo`.
    #[repr(C)]
    struct Info {
        window: c_ulong,
        state: c_int,
        kind: c_int,
        since: c_ulong,
        idle: c_ulong,
        event_mask: c_ulong,
    }

    struct X11 {
        display: *mut c_void,
        root: c_ulong,
        query: unsafe extern "C" fn(*mut c_void, c_ulong, *mut Info) -> c_int,
    }

    impl X11 {
        fn open() -> Option<Self> {
            const RTLD_NOW: c_int = 2;
            // SAFETY: the symbols are looked up by name in libX11 and libXss and
            // cast to their C prototypes; null results are rejected first.
            unsafe {
                let x11 = dlopen(c"libX11.so.6".as_ptr(), RTLD_NOW);
                let xss = dlopen(c"libXss.so.1".as_ptr(), RTLD_NOW);
                if x11.is_null() || xss.is_null() {
                    return None;
                }
                let symbol = |lib, name: &std::ffi::CStr| {
                    let p = dlsym(lib, name.as_ptr());
                    (!p.is_null()).then_some(p)
                };
                let open: unsafe extern "C" fn(*const c_char) -> *mut c_void =
                    std::mem::transmute(symbol(x11, c"XOpenDisplay")?);
                let root: unsafe extern "C" fn(*mut c_void) -> c_ulong =
                    std::mem::transmute(symbol(x11, c"XDefaultRootWindow")?);
                let extension: unsafe extern "C" fn(*mut c_void, *mut c_int, *mut c_int) -> c_int =
                    std::mem::transmute(symbol(xss, c"XScreenSaverQueryExtension")?);
                let query = std::mem::transmute::<
                    *mut c_void,
                    unsafe extern "C" fn(*mut c_void, c_ulong, *mut Info) -> c_int,
                >(symbol(xss, c"XScreenSaverQueryInfo")?);
                let display = open(std::ptr::null());
                let (mut event, mut error) = (0, 0);
                if display.is_null() || extension(display, &mut event, &mut error) == 0 {
                    return None;
                }
                Some(Self {
                    display,
                    root: root(display),
                    query,
                })
            }
        }

        fn idle(&self) -> Option<Duration> {
            let mut info = Info {
                window: 0,
                state: 0,
                kind: 0,
                since: 0,
                idle: 0,
                event_mask: 0,
            };
            // SAFETY: the display stays open for the life of the process.
            let ok = unsafe { (self.query)(self.display, self.root, &mut info) };
            (ok != 0).then(|| Duration::from_millis(info.idle as u64))
        }
    }

    /// Destination, object path, method.
    const MUTTER: [&str; 3] = [
        "org.gnome.Mutter.IdleMonitor",
        "/org/gnome/Mutter/IdleMonitor/Core",
        "org.gnome.Mutter.IdleMonitor.GetIdletime",
    ];
    /// GUESS: KDE answers in milliseconds, although the interface was meant to use
    /// seconds; a wrong unit only makes the show start later, never sooner.
    const SCREEN_SAVER: [&str; 3] = [
        "org.freedesktop.ScreenSaver",
        "/ScreenSaver",
        "org.freedesktop.ScreenSaver.GetSessionIdleTime",
    ];

    fn ask([dest, path, method]: [&str; 3]) -> Option<Duration> {
        let out = Command::new("gdbus")
            .args(["call", "--session", "--timeout", "2", "--dest", dest])
            .args(["--object-path", path, "--method", method])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        super::parse_reply(&String::from_utf8_lossy(&out.stdout)).map(Duration::from_millis)
    }

    pub enum Source {
        X11(X11Source),
        Bus([&'static str; 3]),
    }
    pub struct X11Source(X11);

    impl Source {
        pub fn new() -> Option<Self> {
            // XWayland only sees input sent to X programs, so it would report an
            // idle user who is busy in a Wayland program.
            if std::env::var_os("WAYLAND_DISPLAY").is_some() {
                [MUTTER, SCREEN_SAVER]
                    .into_iter()
                    .find(|&target| ask(target).is_some())
                    .map(Self::Bus)
            } else {
                X11::open()
                    .map(|x| Self::X11(X11Source(x)))
                    .or_else(|| ask(SCREEN_SAVER).map(|_| Self::Bus(SCREEN_SAVER)))
            }
        }
        pub fn idle(&mut self) -> Option<Duration> {
            match self {
                Self::X11(x) => x.0.idle(),
                Self::Bus(target) => ask(*target),
            }
        }
    }

    pub fn busy() -> bool {
        false
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    pub struct Source;
    impl Source {
        pub fn new() -> Option<Self> {
            None
        }
        pub fn idle(&mut self) -> Option<std::time::Duration> {
            None
        }
    }
    pub fn busy() -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dbus_replies() {
        assert_eq!(parse_reply("(uint64 1234,)\n"), Some(1234));
        assert_eq!(parse_reply("(uint32 0,)"), Some(0));
        assert_eq!(parse_reply("Error: nope"), None);
    }
}
