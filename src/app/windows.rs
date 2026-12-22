//! The welcome panel (`showWelcome` 0x100004b30, `welcomeCaption` 0x10000dae0) and
//! the preferences window, with the About window as its About pane.
use super::{
    config,
    monitor::{self, Label, Monitor},
    paint::{self, Rect},
    prefs::{self, Effect, Pane, Preferences},
    Paths,
};
use crate::graphics::{Font, Frame};
use sdl3::{event::Event, keyboard::Keycode, pixels::PixelFormat, render::BlendMode};
use std::time::{Duration, Instant};

const WELCOME_WIDTH: usize = 520;
const WELCOME_HEIGHT: usize = 520;
/// The panel leaves after 8 s, fading for 0.9 s.
const WELCOME_SECONDS: f32 = 8.0;
const FADE_SECONDS: f32 = 0.9;

fn seed() -> u64 {
    let mut bytes = [0; 8];
    let _ = getrandom::getrandom(&mut bytes);
    u64::from_le_bytes(bytes)
}

/// The monitor above its caption, on a transparent background.
pub fn draw_welcome(f: &mut Frame, font: &Font, screen: &Monitor, now: Instant) {
    f.pixels.fill(0);
    let width = f.width as f32;
    screen.render(f, font, (width - monitor::WIDTH) / 2.0, 24.0, now);
    let title = "Welcome to FakeDOS!";
    // The original says "in the menu bar above".
    let hint = "Start it from C:\\> in the system tray.";
    let w = paint::text_width(title, 1.0).max(paint::text_width(hint, 1.0)) + 44.0;
    let caption = Rect::new((width - w) / 2.0, 24.0 + monitor::HEIGHT + 16.0, w, 59.0);
    paint::fill_round(f, caption, 12.0, 12.0, [0; 3], 0.72);
    for (s, y, alpha) in [(title, 12.0, 1.0), (hint, 31.0, 0.85)] {
        let x = (width - paint::text_width(s, 1.0)) / 2.0;
        paint::text(f, font, s, x, caption.y + y, 1.0, [255; 3], alpha);
    }
}

/// Compositors expect premultiplied colour in a transparent window.
fn premultiply(f: &mut Frame, opacity: f32) {
    for p in f.pixels.chunks_exact_mut(4) {
        p[3] = (f32::from(p[3]) * opacity) as u8;
        for i in 0..3 {
            p[i] = (u16::from(p[i]) * u16::from(p[3]) / 255) as u8;
        }
    }
}

struct Session {
    _sdl: sdl3::Sdl,
    video: sdl3::VideoSubsystem,
    events: sdl3::EventPump,
}

fn session() -> Result<Session, String> {
    let sdl = sdl3::init().map_err(|e| e.to_string())?;
    let video = sdl.video().map_err(|e| e.to_string())?;
    // SDL holds off the system's screen saver unless told otherwise.
    let _ = video.enable_screen_saver();
    let events = sdl.event_pump().map_err(|e| e.to_string())?;
    Ok(Session {
        _sdl: sdl,
        video,
        events,
    })
}

pub fn welcome(paths: &Paths) -> Result<(), String> {
    let font = Font::load(&paths.data)?;
    let mut s = session()?;
    let mut builder = s.video.window(
        "Welcome to FakeDOS",
        WELCOME_WIDTH as u32,
        WELCOME_HEIGHT as u32,
    );
    builder.set_flags(
        sdl3::video::WindowFlags::BORDERLESS
            | sdl3::video::WindowFlags::TRANSPARENT
            | sdl3::video::WindowFlags::ALWAYS_ON_TOP
            | sdl3::video::WindowFlags::UTILITY,
    );
    let mut window = builder.build().map_err(|e| e.to_string())?;
    // The original hangs below its menu bar item. SDL cannot say where the tray is,
    // so: the corner where each system usually has it. Wayland ignores this.
    if let Ok(area) = s
        .video
        .get_primary_display()
        .and_then(|d| d.get_usable_bounds())
    {
        let x = area.x() + area.width() as i32 - WELCOME_WIDTH as i32 - 8;
        let y = if cfg!(windows) {
            area.y() + area.height() as i32 - WELCOME_HEIGHT as i32 - 8
        } else {
            area.y() + 8
        };
        window.set_position(x.into(), y.into());
    }
    let mut canvas = window.into_canvas();
    let textures = canvas.texture_creator();
    let mut texture = textures
        .create_texture_streaming(
            PixelFormat::RGBA32,
            WELCOME_WIDTH as u32,
            WELCOME_HEIGHT as u32,
        )
        .map_err(|e| e.to_string())?;
    texture.set_blend_mode(BlendMode::None);
    let mut frame = Frame::new(WELCOME_WIDTH, WELCOME_HEIGHT);
    let start = Instant::now();
    let mut screen = Monitor::new(Label::load(&paths.assets), false, start, seed());
    screen.set_power(true, start);
    let mut leaving: Option<Instant> = None;
    loop {
        let now = Instant::now();
        while let Some(event) = s.events.poll_event() {
            match event {
                Event::Quit { .. } => return Ok(()),
                Event::MouseButtonDown { .. } | Event::KeyDown { .. } => {
                    leaving.get_or_insert(now);
                }
                _ => {}
            }
        }
        if now.duration_since(start).as_secs_f32() >= WELCOME_SECONDS {
            leaving.get_or_insert(now);
        }
        let mut opacity = 1.0;
        if let Some(at) = leaving {
            screen.set_power(false, now);
            let t = now.duration_since(at).as_secs_f32() / FADE_SECONDS;
            if t >= 1.0 {
                return Ok(());
            }
            opacity = 1.0 - t;
        }
        screen.tick(now);
        draw_welcome(&mut frame, &font, &screen, now);
        premultiply(&mut frame, opacity);
        texture
            .update(None, &frame.pixels, WELCOME_WIDTH * 4)
            .map_err(|e| e.to_string())?;
        canvas.set_draw_color(sdl3::pixels::Color::RGBA(0, 0, 0, 0));
        canvas.clear();
        canvas
            .copy(&texture, None, None)
            .map_err(|e| e.to_string())?;
        canvas.present();
        std::thread::sleep(Duration::from_millis(33));
    }
}

/// The preferences model for these files. `pane` `None` reopens the last one.
pub fn open_preferences(
    paths: &Paths,
    pane: Option<Pane>,
    now: Instant,
) -> Result<Preferences, String> {
    let config = paths.config.clone().ok_or("No settings directory found")?;
    let pane = pane
        .or_else(|| Preferences::pane_named(&config::app_value(&config, "SettingsPane")?))
        .unwrap_or(Pane::General);
    let screen = Monitor::new(Label::load(&paths.assets), true, now, seed());
    let history = std::fs::read_to_string(paths.assets.join("fdhistory.txt")).ok();
    Preferences::new(config, pane, screen, history)
}

pub fn preferences(paths: &Paths, pane: Option<Pane>) -> Result<(), String> {
    let font = Font::load(&paths.data)?;
    let mut s = session()?;
    let now = Instant::now();
    let mut model = open_preferences(paths, pane, now)?;
    let (width, height) = (prefs::WIDTH as u32, prefs::HEIGHT as u32);
    let mut builder = s.video.window("Settings", width, height);
    builder.position_centered().resizable();
    let window = builder.build().map_err(|e| e.to_string())?;
    s.video.text_input().start(&window);
    let mut canvas = window.into_canvas();
    let textures = canvas.texture_creator();
    let mut texture = textures
        .create_texture_streaming(PixelFormat::RGBA32, width, height)
        .map_err(|e| e.to_string())?;
    let mut frame = Frame::new(prefs::WIDTH, prefs::HEIGHT);
    let mut dirty = true;
    loop {
        // Only the About pane moves by itself.
        let wait = if model.pane == Pane::About { 33 } else { 250 };
        let first = s.events.wait_event_timeout(Duration::from_millis(wait));
        let now = Instant::now();
        let events: Vec<_> = first.into_iter().chain(s.events.poll_iter()).collect();
        // The window is letterboxed when resized.
        let (w, h) = canvas.window().size();
        let scale = (w as f32 / width as f32).min(h as f32 / height as f32);
        let origin = (
            (w as f32 - width as f32 * scale) / 2.0,
            (h as f32 - height as f32 * scale) / 2.0,
        );
        let at = |x: f32, y: f32| ((x - origin.0) / scale, (y - origin.1) / scale);
        for event in events {
            dirty = true;
            match event {
                Event::Quit { .. } => {
                    model.remember_pane();
                    return Ok(());
                }
                Event::MouseButtonDown { x, y, .. } => {
                    let (x, y) = at(x, y);
                    if let Effect::Open(url) = model.press(x, y, now) {
                        if let Err(e) = sdl3::url::open_url(url) {
                            model.error = Some(format!("{url}: {e}"));
                        }
                    }
                }
                Event::MouseMotion { x, y, .. } => {
                    let (x, y) = at(x, y);
                    model.hover(x, y);
                    model.drag(x);
                }
                Event::MouseButtonUp { .. } => model.release(),
                Event::MouseWheel { y, .. } => model.scroll_by(-y * 40.0),
                Event::TextInput { text, .. } => model.typed(&text),
                Event::KeyDown {
                    keycode: Some(key), ..
                } => match key {
                    Keycode::Escape if !model.escape() => {
                        model.remember_pane();
                        return Ok(());
                    }
                    Keycode::Backspace => model.backspace(),
                    Keycode::Return => model.monitor.demo.answer(now),
                    Keycode::Up => model.scroll_by(-40.0),
                    Keycode::Down => model.scroll_by(40.0),
                    Keycode::PageUp => model.scroll_by(-500.0),
                    Keycode::PageDown => model.scroll_by(500.0),
                    _ => {}
                },
                _ => {}
            }
        }
        if model.pane == Pane::About {
            model.monitor.tick(now);
            dirty = true;
        }
        if dirty {
            model.render(&mut frame, &font, now);
            texture
                .update(None, &frame.pixels, prefs::WIDTH * 4)
                .map_err(|e| e.to_string())?;
            dirty = false;
        }
        canvas.set_draw_color(sdl3::pixels::Color::RGB(30, 30, 32));
        canvas.clear();
        let target = sdl3::render::FRect::new(
            origin.0,
            origin.1,
            width as f32 * scale,
            height as f32 * scale,
        );
        canvas
            .copy(&texture, None, Some(target))
            .map_err(|e| e.to_string())?;
        canvas.present();
    }
}
