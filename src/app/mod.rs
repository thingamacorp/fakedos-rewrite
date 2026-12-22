//! What surrounds the simulator in the original: the status menu, the welcome panel,
//! the preferences and About windows and the start after idle time.
pub mod config;
pub mod demo;
pub mod idle;
pub mod monitor;
pub mod paint;
pub mod prefs;
pub mod tray;
pub mod windows;

use crate::{
    graphics::{Font, Frame},
    reference, screensaver, settings,
};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// Where the recovered data, the original's assets and the settings are.
#[derive(Debug, Clone)]
pub struct Paths {
    pub data: PathBuf,
    pub assets: PathBuf,
    pub config: Option<PathBuf>,
}

pub const HELP: &str = "Application windows (also take --data, --assets, --config):\n\
--tray [--no-welcome]  tray icon; starts FakeDOS after idle time\n\
--preferences          settings window\n\
--about                About window\n\
--welcome              welcome panel\n\
--render FILE.png      draw --preferences, --about or --welcome to a file";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Tray,
    Preferences,
    About,
    Welcome,
}

struct Request {
    mode: Mode,
    paths: Paths,
    render: Option<PathBuf>,
    greet: bool,
}

/// `None` if the arguments ask for none of the application windows.
fn parse(args: &[String]) -> Result<Option<Request>, String> {
    let mode = args.iter().find_map(|a| match a.as_str() {
        "--tray" => Some(Mode::Tray),
        "--preferences" => Some(Mode::Preferences),
        "--about" => Some(Mode::About),
        "--welcome" => Some(Mode::Welcome),
        _ => None,
    });
    let Some(mode) = mode else { return Ok(None) };
    let mut request = Request {
        mode,
        paths: Paths {
            data: reference::default_data(),
            assets: PathBuf::from("research/local/fakedos-original/FakeDOS/FakeDOS.app/Contents/Resources/FakeDOS_FakeDOS.bundle/Contents/Resources"),
            config: None,
        },
        render: None,
        greet: true,
    };
    let mut args = args.iter();
    while let Some(a) = args.next() {
        let mut value = || {
            args.next()
                .map(PathBuf::from)
                .ok_or_else(|| format!("Missing path after {a}"))
        };
        match a.as_str() {
            "--data" => request.paths.data = value()?,
            "--assets" => request.paths.assets = value()?,
            "--config" => request.paths.config = Some(value()?),
            "--render" => request.render = Some(value()?),
            "--no-welcome" => request.greet = false,
            "--tray" | "--preferences" | "--about" | "--welcome" => {}
            _ => return Err(format!("Unknown argument: {a}")),
        }
    }
    Ok(Some(request))
}

/// Paths that still work from another working directory.
fn resolve(paths: &mut Paths) {
    let absolute = |p: &Path| std::path::absolute(p).unwrap_or_else(|_| p.to_owned());
    paths.data = absolute(&screensaver::beside_exe(
        std::mem::take(&mut paths.data),
        "recovered",
    ));
    paths.assets = absolute(&screensaver::beside_exe(
        std::mem::take(&mut paths.assets),
        "assets",
    ));
    paths.config = paths
        .config
        .take()
        .or_else(settings::default_path)
        .map(|p| absolute(&p));
}

/// Run an application window if the command line asks for one.
pub fn try_main(args: &[String]) -> Option<Result<(), String>> {
    let mut request = match parse(args) {
        Ok(request) => request?,
        Err(e) => return Some(Err(e)),
    };
    resolve(&mut request.paths);
    let paths = &request.paths;
    Some(match (request.mode, &request.render) {
        (Mode::Tray, None) => tray::run(paths, request.greet),
        (Mode::Tray, Some(_)) => Err("--render does not apply to --tray".into()),
        (Mode::Welcome, None) => windows::welcome(paths),
        (Mode::About, None) => windows::preferences(paths, Some(prefs::Pane::About)),
        (Mode::Preferences, None) => windows::preferences(paths, None),
        (mode, Some(file)) => render(paths, mode, file),
    })
}

/// `/c` of the Windows screen saver.
pub fn configure(data: PathBuf, assets: PathBuf, config: Option<PathBuf>) -> Result<(), String> {
    let mut paths = Paths {
        data,
        assets,
        config,
    };
    resolve(&mut paths);
    windows::preferences(&paths, None)
}

/// One picture of a window, without opening it.
fn render(paths: &Paths, mode: Mode, file: &Path) -> Result<(), String> {
    let font = Font::load(&paths.data)?;
    let start = Instant::now();
    // Far enough into the demo for the self test to be on screen.
    let later = start + Duration::from_secs(2);
    let run = |screen: &mut monitor::Monitor| {
        for step in 0..100 {
            screen.tick(start + Duration::from_millis(step * 20));
        }
    };
    let frame = if mode == Mode::Welcome {
        let label = monitor::Label::load(&paths.assets);
        let mut screen = monitor::Monitor::new(label, true, start, 1);
        run(&mut screen);
        let mut frame = Frame::new(520, 520);
        windows::draw_welcome(&mut frame, &font, &screen, later);
        frame
    } else {
        let pane = (mode == Mode::About).then_some(prefs::Pane::About);
        let mut model = windows::open_preferences(paths, pane, start)?;
        run(&mut model.monitor);
        let mut frame = Frame::new(prefs::WIDTH, prefs::HEIGHT);
        model.render(&mut frame, &font, later);
        frame
    };
    frame.save(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_line() {
        let args = |s: &str| s.split(' ').map(str::to_owned).collect::<Vec<_>>();
        assert!(parse(&args("--fullscreen --data x")).unwrap().is_none());
        let r = parse(&args("--config c.cfg --tray --no-welcome"))
            .unwrap()
            .unwrap();
        assert_eq!((r.mode, r.greet), (Mode::Tray, false));
        assert_eq!(r.paths.config, Some(PathBuf::from("c.cfg")));
        assert!(parse(&args("--tray --fullscreen")).is_err());
        assert!(parse(&args("--about --data")).is_err());
    }
}
