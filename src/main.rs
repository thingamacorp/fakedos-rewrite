use fakedos::{
    activities::{self, Activities, Key},
    audio::Audio,
    graphics::{Font, Frame},
    machine::{self, Action, Activity, Machine, Mode},
    reference::{self, Reference},
    vfs::Filesystem,
};
use sdl3::{
    event::Event,
    keyboard::{Keycode, Mod},
    pixels::PixelFormat,
    rect::Rect,
};
use std::{
    collections::VecDeque,
    path::PathBuf,
    time::{Duration, Instant},
};

struct Options {
    data: PathBuf,
    assets: PathBuf,
    fullscreen: bool,
    ghost: bool,
    sound: bool,
    warp: u8,
    smoke: bool,
    script: Option<PathBuf>,
    capture: PathBuf,
}
fn options() -> Result<Options, String> {
    let mut o=Options{data:reference::default_data(),assets:PathBuf::from("research/local/fakedos-original/FakeDOS/FakeDOS.app/Contents/Resources/FakeDOS_FakeDOS.bundle/Contents/Resources"),fullscreen:false,ghost:true,sound:true,warp:5,smoke:false,script:None,capture:PathBuf::from("research/local/rust-screenshots")};
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--data" => o.data = PathBuf::from(args.next().ok_or("Missing --data path")?),
            "--assets" => o.assets = PathBuf::from(args.next().ok_or("Missing --assets path")?),
            "--fullscreen" | "/s" => o.fullscreen = true,
            "--no-ghost" => o.ghost = false,
            "--mute" => o.sound = false,
            "--smoke-test" => o.smoke = true,
            "--warp" => {
                o.warp = args
                    .next()
                    .ok_or("Missing warp")?
                    .parse()
                    .map_err(|_| "Invalid warp")?;
                if !(1..=9).contains(&o.warp) {
                    return Err("Warp must be 1..9".into());
                }
            }
            "--script" => o.script = Some(PathBuf::from(args.next().ok_or("Missing script")?)),
            "--capture-dir" => {
                o.capture = PathBuf::from(args.next().ok_or("Missing capture directory")?)
            }
            "--help" | "-h" => {
                println!("FakeDOS native Rust/SDL3 reconstruction\n--data DIR --assets DIR --fullscreen --no-ghost --mute --warp 1..9\n--script FILE --capture-dir DIR --smoke-test\nF11 fullscreen, F12 capture, Esc exit/return, Ctrl+C interrupt");
                std::process::exit(0);
            }
            _ => return Err(format!("Unknown argument: {a}")),
        }
    }
    Ok(o)
}

fn main() {
    if let Err(e) = run() {
        eprintln!("FakeDOS: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let options = options()?;
    let font = Font::load(&options.data)?;
    let reference = Reference::load(&options.data.join("reference.json"))?;
    let fs = Filesystem::load(&options.data.join("filesystem.json"))?;
    let mut machine = Machine::new(reference, fs);
    machine.warp = options.warp;
    machine.ghost = options.ghost;
    machine.sound = options.sound;
    machine.boot(Mode::Dos);
    machine.set_unix_fs(fakedos::unixfs::UnixFs::load(
        &options.data.join("unix-filesystem.json"),
    )?);
    let sdl = sdl3::init().map_err(|e| e.to_string())?;
    let video = sdl.video().map_err(|e| e.to_string())?;
    let mut builder = video.window("FakeDOS — Rust / SDL3", 960, 600);
    builder.position_centered().resizable();
    let mut window = builder.build().map_err(|e| e.to_string())?;
    let mut fullscreen = options.fullscreen;
    if fullscreen {
        window.set_fullscreen(true).map_err(|e| e.to_string())?;
    }
    let mut canvas = window.into_canvas();
    let textures = canvas.texture_creator();
    let mut texture = textures
        .create_texture_streaming(PixelFormat::RGBA32, 640, 480)
        .map_err(|e| e.to_string())?;
    texture.set_scale_mode(sdl3::render::ScaleMode::Nearest);
    video.text_input().start(canvas.window());
    let audio = if options.sound {
        match Audio::new(&sdl) {
            Ok(a) => Some(a),
            Err(e) => {
                eprintln!("Audio unavailable (continuing muted): {e}");
                None
            }
        }
    } else {
        None
    };
    let mut events = sdl.event_pump().map_err(|e| e.to_string())?;
    let mut input = String::new();
    let mut history_pos = 0usize;
    let mut next_action = Instant::now();
    let mut last_input = Instant::now();
    let start = Instant::now();
    let mut activity = Activities::new();
    let mut old_activity = Activity::Shell;
    let mut typer = fakedos::ghost::Ghost::new(start.elapsed().as_nanos() as u64 + 19912026);
    // Host stand-in for the original's macOS input-source check: on a QWERTZ
    // layout the key in the US "Y" position produces "z".
    if sdl3::keyboard::Keycode::from_scancode(
        sdl3::keyboard::Scancode::Y,
        sdl3::sys::keycode::SDL_KMOD_NONE,
        false,
    ) == Some(Keycode::Z)
    {
        typer.keyboard_layout = fakedos::ghost::KeyboardLayout::Qwertz;
    }
    let mut ghost_active = false;
    let mut ghost_running = false;
    let mut ghost_post = false;
    let mut ghost_pause_until: Option<Instant> = None;
    let mut planner = fakedos::ghost::Planner::new();
    let mut next_ghost = Instant::now();
    let mut ghost_deadline: Option<Instant> = None;
    let mut script: VecDeque<String> = if let Some(path) = &options.script {
        std::fs::read_to_string(path)
            .map_err(|e| e.to_string())?
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with('#'))
            .map(str::to_owned)
            .collect()
    } else {
        VecDeque::new()
    };
    let scripted = options.script.is_some();
    let mut script_wait = Instant::now();
    let mut snapshot: Option<PathBuf> = None;
    let mut last_script = Instant::now();
    let mut desktop_menu = false;
    let mut desktop_window: Option<String> = None;
    let mut mouse = (0, 0);
    let mut frame = Frame::new(640, 400);
    let mut frames = 0;
    let mut boot_menu: Option<(Instant, Duration, u8)> = None;
    let mut boot_key_wait = false;
    let mut boot_key_seen = false;
    'app: loop {
        let frame_start = Instant::now();
        let now = Instant::now();
        for event in events.poll_iter() {
            match event {
                Event::Quit { .. } => break 'app,
                Event::KeyDown {
                    keycode: Some(key),
                    keymod,
                    ..
                } => {
                    last_input = now;
                    if ghost_running {
                        // Any key sets shouldStop (0x10a) in AutoMode: abort and clear the line.
                        ghost_running = false;
                        ghost_active = false;
                        ghost_post = false;
                        ghost_pause_until = None;
                        ghost_deadline = None;
                        planner.reset();
                        input.clear();
                        typer.events.clear();
                        if let Some(a) = &audio {
                            a.stop();
                        }
                    }
                    if key == Keycode::F11 {
                        fullscreen = !fullscreen;
                        canvas
                            .window_mut()
                            .set_fullscreen(fullscreen)
                            .map_err(|e| e.to_string())?;
                        video.text_input().start(canvas.window());
                        continue;
                    }
                    if key == Keycode::F12 {
                        snapshot = Some(
                            options
                                .capture
                                .join(format!("capture-{}.png", start.elapsed().as_millis())),
                        );
                        continue;
                    }
                    if let Some((deadline, _, choice)) = boot_menu.as_mut() {
                        match key {
                            Keycode::_1 | Keycode::Up => *choice = 1,
                            Keycode::_2 | Keycode::Down => *choice = 2,
                            _ => {
                                boot_key_seen = true;
                                *deadline = now;
                            }
                        }
                        continue;
                    }
                    if boot_key_wait {
                        boot_key_seen = true;
                        boot_key_wait = false;
                        next_action = now;
                        continue;
                    }
                    if key == Keycode::C && keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD) {
                        machine.queue.clear();
                        machine.pending = None;
                        machine.screen.writeln("^C");
                        input.clear();
                        machine.activity = Activity::Shell;
                        continue;
                    }
                    if machine.activity != Activity::Shell {
                        let k = key_to_activity(key);
                        if activity.key(machine.activity, k) {
                            let saver = machine.activity == Activity::Saver;
                            machine.activity = Activity::Shell;
                            if !saver {
                                machine.screen.clear();
                            }
                        }
                        continue;
                    }
                    if matches!(machine.mode, Mode::Windows | Mode::Atari) {
                        if key == Keycode::Escape {
                            machine.boot(Mode::Dos);
                            desktop_menu = false;
                            desktop_window = None;
                        }
                        continue;
                    }
                    if key == Keycode::Delete
                        && !machine.queue.is_empty()
                        && machine.mode == Mode::Dos
                    {
                        machine.queue.clear();
                        machine.activity = Activity::Setup;
                        continue;
                    }
                    if key == Keycode::Escape {
                        break 'app;
                    }
                    if machine.queue.is_empty() {
                        match key {
                            Keycode::Return | Keycode::KpEnter => {
                                submit(&mut machine, &mut input);
                                history_pos = machine.history.len();
                            }
                            Keycode::Backspace => {
                                input.pop();
                            }
                            Keycode::Up => {
                                history_pos = history_pos.saturating_sub(1);
                                input = machine
                                    .history
                                    .get(history_pos)
                                    .cloned()
                                    .unwrap_or_default();
                            }
                            Keycode::Down => {
                                history_pos = (history_pos + 1).min(machine.history.len());
                                input = machine
                                    .history
                                    .get(history_pos)
                                    .cloned()
                                    .unwrap_or_default();
                            }
                            _ => {}
                        }
                    }
                }
                Event::KeyUp {
                    keycode: Some(key), ..
                } => {
                    activity.key_up(key_to_activity(key));
                }
                Event::Window {
                    win_event: sdl3::event::WindowEvent::FocusLost,
                    ..
                } => {
                    activity.clear_held_keys();
                }
                Event::TextInput { text, .. } => {
                    if machine.queue.is_empty()
                        && machine.activity == Activity::Shell
                        && !matches!(machine.mode, Mode::Windows | Mode::Atari)
                        && input.chars().count() < 240
                    {
                        input.extend(text.chars().filter(|c| !c.is_control()));
                        last_input = now;
                    }
                }
                Event::MouseMotion { x, y, .. } => {
                    mouse = map_mouse(&canvas, x, y, frame.width as u32, frame.height as u32);
                }
                Event::MouseButtonDown { x, y, clicks, .. }
                    if matches!(machine.mode, Mode::Windows | Mode::Atari) =>
                {
                    let (x, y) = map_mouse(&canvas, x, y, frame.width as u32, frame.height as u32);
                    if machine.mode == Mode::Windows
                        && y >= frame.height as i32 - 28
                        && (2..56).contains(&x)
                    {
                        desktop_menu = !desktop_menu;
                    } else if desktop_menu {
                        if x >= 170 || y >= frame.height as i32 - 28 {
                            desktop_menu = false;
                        } else if y >= activities::W95_SHUTDOWN_MIN_Y {
                            machine.boot(Mode::Dos);
                            desktop_menu = false;
                        } else {
                            desktop_window = Some("Programs".into());
                            desktop_menu = false;
                        }
                    } else if desktop_window.is_some() && {
                        let (bx, by, bw, bh) = if machine.mode == Mode::Windows {
                            activities::W95_CLOSE_BOX
                        } else {
                            activities::GEM_CLOSE_BOX
                        };
                        x >= bx && x < bx + bw && y >= by && y < by + bh
                    } {
                        desktop_window = None;
                    } else if machine.mode == Mode::Windows && x < 80 && y < 231 {
                        // Three icons, 75px pitch from y=6 (renderScene); titles from the icon table.
                        desktop_window = Some(
                            ["My Computer", "Network Neighborhood", "Recycle Bin"]
                                [(y as usize / 75).min(2)]
                            .into(),
                        );
                    } else if machine.mode == Mode::Atari {
                        if let Some(index) =
                            activities::gem_desk_icon_at(x, y).filter(|_| clicks >= 2)
                        {
                            // GUESS: SDL's double-click timing substitutes for GEM's
                            // configurable threshold; the resulting window is still a placeholder.
                            desktop_window = Some(activities::GEM_DESK_ICONS[index].0.into());
                        }
                    }
                }
                _ => {}
            }
        }
        if machine.exited {
            break;
        }
        if let Some((deadline, _, choice)) = boot_menu {
            if now >= deadline {
                boot_menu = None;
                // The original clears the status line, but leaves the selected
                // menu on screen during the first DOS wait (0x1000c105b).
                for (row, text, selected) in [
                    (4, "  1. Windows 95             ", choice == 1),
                    (5, "  2. DOS                    ", choice == 2),
                ] {
                    machine.screen.at(
                        0,
                        row,
                        text,
                        if selected { 0 } else { 7 },
                        if selected { 7 } else { 0 },
                    );
                }
                if choice == 1 {
                    machine.boot(Mode::Windows);
                }
            }
        }
        if now >= next_action && machine.activity == Activity::Shell && boot_menu.is_none() {
            boot_key_wait = false;
            // Execute runs of immediate drawing actions atomically; only explicit
            // delays yield.
            for _ in 0..4096 {
                let Some(action) = machine.queue.pop_front() else {
                    break;
                };
                match action {
                    Action::BootMenu(ms) => {
                        boot_key_seen = false;
                        let duration = machine::scaled_delay(ms, machine.warp);
                        if !duration.is_zero() {
                            boot_menu = Some((now + duration, duration, 2));
                            break;
                        }
                    }
                    Action::Line(s) => machine.screen.writeln(&s),
                    Action::Write(s) => machine.screen.write(&s),
                    Action::Clear => machine.screen.clear(),
                    Action::Quit => machine.exited = true,
                    Action::Color(f, b) => {
                        machine.screen.fg = f;
                        machine.screen.bg = b;
                    }
                    Action::At(x, y, s, f, b) => machine.screen.at(x, y, &s, f, b),
                    Action::Delay(ms) => {
                        let d = machine::scaled_delay(ms, machine.warp);
                        if !d.is_zero() {
                            next_action = now + d;
                            break;
                        }
                    }
                    Action::BootKeyDelay(ms) => {
                        let d = machine::scaled_delay(ms, machine.warp);
                        if !boot_key_seen && !d.is_zero() {
                            boot_key_wait = true;
                            next_action = now + d;
                            break;
                        }
                    }
                    Action::Sound(name) => {
                        if machine.sound {
                            if let Some(a) = &audio {
                                if let Err(e) = a.wav(&options.assets.join(format!("{name}.wav"))) {
                                    eprintln!("Sound {name}: {e}");
                                }
                            }
                        }
                    }
                    Action::Tone(hz, ms) => {
                        if machine.sound {
                            if let Some(a) = &audio {
                                a.tone(hz, ms);
                            }
                        }
                    }
                    Action::SetActivity(a) => {
                        machine.activity = a;
                        break;
                    }
                }
            }
        }
        if old_activity != machine.activity {
            activity = Activities::new();
            if machine.activity == Activity::Saver {
                activity.start_saver(&machine.screen);
            }
            old_activity = machine.activity;
        }
        if machine.activity != Activity::Shell {
            activity.tick(machine.activity);
        }
        let ready = machine.queue.is_empty() && machine.activity == Activity::Shell;
        // editLine's timed wait begins at the prompt, not while boot output or
        // another activity is still running (0x1000b4005..0x1000b40de).
        if !ready && !ghost_running {
            last_input = now;
        }
        let script_directive = script.front().is_some_and(|s| s.starts_with('@'));
        if scripted && (ready || script_directive) && now >= script_wait {
            if let Some(command) = script.pop_front() {
                last_script = now;
                if let Some(ms) = command.strip_prefix("@wait ") {
                    script_wait =
                        now + Duration::from_millis(ms.parse().map_err(|_| "Invalid @wait")?);
                } else if let Some(name) = command.strip_prefix("@capture ") {
                    snapshot = Some(options.capture.join(name));
                } else if command == "@fullscreen" {
                    fullscreen = !fullscreen;
                    canvas
                        .window_mut()
                        .set_fullscreen(fullscreen)
                        .map_err(|e| e.to_string())?;
                } else if let Some(name) = command.strip_prefix("@mode ") {
                    machine.boot(match name {
                        "windows" => Mode::Windows,
                        "atari" => Mode::Atari,
                        "ql" => Mode::Ql,
                        "c64" => Mode::C64,
                        "linux" => Mode::Linux,
                        _ => Mode::Dos,
                    });
                } else if let Some(name) = command.strip_prefix("@activity ") {
                    machine.activity = match name {
                        "saver" => Activity::Saver,
                        "setup" => Activity::Setup,
                        _ => Activity::Shell,
                    };
                } else if let Some(name) = command.strip_prefix("@key ") {
                    let key = match name {
                        "left" => Key::Left,
                        "right" => Key::Right,
                        "up" => Key::Up,
                        "down" => Key::Down,
                        "enter" => Key::Enter,
                        "space" => Key::Space,
                        _ => Key::Escape,
                    };
                    if machine.activity != Activity::Shell {
                        if activity.key(machine.activity, key) {
                            let saver = machine.activity == Activity::Saver;
                            machine.activity = Activity::Shell;
                            if !saver {
                                machine.screen.clear();
                            }
                        }
                    } else if matches!(key, Key::Escape)
                        && matches!(machine.mode, Mode::Windows | Mode::Atari)
                    {
                        machine.boot(Mode::Dos);
                    }
                } else if command == "@quit" {
                    break 'app;
                } else {
                    input = command;
                    submit(&mut machine, &mut input);
                    script_wait = now + Duration::from_millis(100);
                }
            } else if now.duration_since(last_script) > Duration::from_millis(250) {
                break 'app;
            }
        }
        if ghost_running && ghost_deadline.is_some_and(|deadline| now >= deadline) {
            // Guess: how long a guest/activity demo runs before AutoMode resumes is not
            // recovered; 12 s is a guess, not original behaviour.
            ghost_deadline = None;
            machine.activity = Activity::Shell;
            if matches!(
                machine.mode,
                Mode::Windows | Mode::Atari | Mode::Ql | Mode::C64 | Mode::Linux
            ) {
                machine.boot(Mode::Dos);
            } else {
                machine.screen.clear();
            }
            ghost_post = true;
        }
        if !scripted
            && machine.ghost
            && ready
            && ghost_deadline.is_none()
            && !matches!(machine.mode, Mode::Windows | Mode::Atari)
            && machine.pending.is_none()
            && (ghost_running
                || last_input.elapsed() >= Duration::from_secs(fakedos::ghost::IDLE_START_SECS))
        {
            // editLine waits AutoTypeStart seconds (default 15, 0x1000b27... store at
            // +0x50) for a key, then calls AutoMode.run (0x1000b4d62).
            ghost_running = true;
            if ghost_post {
                // After each command AutoMode.run calls mydelay(1000) AutoDelay (default 5)
                // times (0x10000ff5f); mydelay is warp scaled.
                ghost_post = false;
                ghost_pause_until = Some(
                    now + machine::scaled_delay(
                        1000 * fakedos::ghost::AUTO_DELAY_SECS,
                        machine.warp,
                    ),
                );
            }
            if ghost_pause_until.is_some_and(|t| now < t) {
                // still in the inter-command pause
            } else {
                ghost_pause_until = None;
                if !ghost_active {
                    if machine.mode != Mode::Dos {
                        // Guess: only the DOS prompt runs AutoMode in the original
                        // (editLine); other prompts have their own idle routines whose
                        // scripts are not recovered here. Return to DOS after the demo.
                        ghost_deadline = Some(now + Duration::from_secs(12));
                    } else {
                        match planner.next() {
                            fakedos::ghost::Step::Command => {
                                typer.start(&machine.reference.ghost_commands)
                            }
                            fakedos::ghost::Step::Guest(g) => typer.guest(g),
                        }
                        ghost_active = true;
                        next_ghost = now;
                    }
                }
                if ghost_active && now >= next_ghost {
                    match typer.events.pop_front() {
                        Some(fakedos::ghost::Keystroke::Char(c)) => input.push(c),
                        Some(fakedos::ghost::Keystroke::Backspace) => {
                            input.pop();
                        }
                        Some(fakedos::ghost::Keystroke::Wait(ms)) => {
                            next_ghost = now + machine::scaled_delay(ms, machine.warp)
                        }
                        None => {
                            machine.screen.write(&machine.prompt());
                            machine.screen.writeln(&input);
                            machine.ghost_command(&typer.command);
                            input.clear();
                            ghost_active = false;
                            ghost_post = true;
                            if matches!(
                                machine.mode,
                                Mode::Windows | Mode::Atari | Mode::Ql | Mode::C64 | Mode::Linux
                            ) || machine
                                .queue
                                .iter()
                                .any(|a| matches!(a, Action::SetActivity(_)))
                            {
                                // Guess: see the deadline note above.
                                ghost_deadline = Some(now + Duration::from_secs(12));
                            }
                        }
                    }
                }
            }
        }
        let (width, height) = if machine.activity != Activity::Shell {
            (640, 400)
        } else {
            match machine.mode {
                Mode::Windows => (640, 480),
                Mode::C64 => (360, 248),
                Mode::Ql => (512, 256),
                _ => (640, 400),
            }
        };
        if frame.height != height || frame.width != width {
            frame = Frame::new(width, height);
        }
        if machine.activity != Activity::Shell {
            activity.render(machine.activity, &mut frame, &font);
        } else if matches!(machine.mode, Mode::Windows | Mode::Atari) {
            activities::desktop(
                machine.mode,
                &mut frame,
                &font,
                desktop_menu,
                desktop_window.as_deref(),
                mouse,
            );
        } else {
            let mut shown = machine.screen.clone();
            if let Some((deadline, duration, choice)) = boot_menu {
                // bootDOSOnce 0x1000c0888..0x1000c0b18 and showChoice
                // 0x1000c13e0: 1-based rows 5, 6 and 24; padded 28-cell choices.
                shown.at(0, 23, "  Choice:         Remaining:", 7, 0);
                shown.at(10, 23, &choice.to_string(), 7, 0);
                let remaining = deadline.saturating_duration_since(now).as_nanos();
                let seconds = (remaining * 6).saturating_sub(1) / duration.as_nanos();
                shown.at(28, 23, &format!("{seconds:02}"), 7, 0);
                shown.at(
                    0,
                    4,
                    "  1. Windows 95             ",
                    if choice == 1 { 0 } else { 7 },
                    if choice == 1 { 7 } else { 0 },
                );
                shown.at(
                    0,
                    5,
                    "  2. DOS                    ",
                    if choice == 2 { 0 } else { 7 },
                    if choice == 2 { 7 } else { 0 },
                );
                shown.cursor = false;
            } else if ready {
                shown.write(&machine.prompt());
                shown.write(&input);
            } else {
                shown.cursor = false;
            }
            if machine.mode == Mode::Ql {
                frame.ql_screen(&font, &shown, (start.elapsed().as_millis() / 500) % 2 == 0);
            } else {
                frame.screen(
                    &font,
                    &shown,
                    (start.elapsed().as_millis() / 500) % 2 == 0,
                    machine.mode == Mode::C64,
                );
            }
        }
        if let Some(path) = snapshot.take() {
            frame.save(&path)?;
            println!("Screenshot: {}", path.display());
        }
        texture
            .update(
                Rect::new(0, 0, width as u32, height as u32),
                &frame.pixels,
                width * 4,
            )
            .map_err(|e| e.to_string())?;
        let (w, h) = canvas.output_size().map_err(|e| e.to_string())?;
        let scale = (w as f32 / width as f32).min(h as f32 / height as f32);
        let (dw, dh) = (
            (width as f32 * scale) as u32,
            (height as f32 * scale) as u32,
        );
        canvas.set_draw_color(sdl3::pixels::Color::RGB(0, 0, 0));
        canvas.clear();
        canvas
            .copy(
                &texture,
                Rect::new(0, 0, width as u32, height as u32),
                Rect::new(((w - dw) / 2) as i32, ((h - dh) / 2) as i32, dw, dh),
            )
            .map_err(|e| e.to_string())?;
        canvas.present();
        frames += 1;
        if options.smoke && frames >= 2 {
            break;
        }
        let elapsed = frame_start.elapsed();
        if elapsed < Duration::from_millis(16) {
            let mut wait = Duration::from_millis(16) - elapsed;
            if !machine.queue.is_empty() && next_action > Instant::now() {
                wait = wait.min(next_action.saturating_duration_since(Instant::now()));
            }
            std::thread::sleep(wait);
        }
    }
    if let Some(a) = audio {
        a.stop();
    }
    Ok(())
}

fn submit(machine: &mut Machine, input: &mut String) {
    let prompt = machine.prompt();
    machine.screen.write(&prompt);
    machine.screen.writeln(input);
    let command = std::mem::take(input);
    machine.command(&command);
}
fn key_to_activity(key: Keycode) -> Key {
    match key {
        Keycode::Left => Key::Left,
        Keycode::Right => Key::Right,
        Keycode::Up => Key::Up,
        Keycode::Down => Key::Down,
        Keycode::Return => Key::Enter,
        Keycode::Space => Key::Space,
        Keycode::Escape => Key::Escape,
        _ => Key::Other,
    }
}
fn map_mouse(
    canvas: &sdl3::render::WindowCanvas,
    x: f32,
    y: f32,
    width: u32,
    height: u32,
) -> (i32, i32) {
    let (w, h) = canvas.window().size();
    let scale = (w as f32 / width as f32).min(h as f32 / height as f32);
    (
        ((x - (w as f32 - width as f32 * scale) / 2.0) / scale) as i32,
        ((y - (h as f32 - height as f32 * scale) / 2.0) / scale) as i32,
    )
}
