use fakedos::{
    activities::{Activities, Key},
    audio::Audio,
    clock,
    gem::Gem,
    graphics::{Font, Frame},
    guest,
    machine::{self, Action, Activity, Interrupt, Machine, Mode},
    ql::{self, Ql, QlExit, QlKey, QlOptions, QlSound},
    reference::{self, Reference},
    screensaver::{self, InputWatch, Launch},
    settings::{self, Effect, ExitPrompt, Settings},
    vfs::Filesystem,
    win95::{Outcome, Win95},
};
use sdl3::{
    event::Event,
    keyboard::{Keycode, Mod},
    pixels::PixelFormat,
    rect::Rect,
};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

struct Options {
    data: PathBuf,
    assets: PathBuf,
    fullscreen: bool,
    ghost: bool,
    sound: bool,
    warp: Option<u8>,
    launch: Launch,
    config: Option<PathBuf>,
    smoke: bool,
    script: Option<PathBuf>,
    capture: PathBuf,
}
fn options() -> Result<Options, String> {
    let mut o=Options{data:reference::default_data(),assets:PathBuf::from("research/local/fakedos-original/FakeDOS/FakeDOS.app/Contents/Resources/FakeDOS_FakeDOS.bundle/Contents/Resources"),fullscreen:false,ghost:true,sound:true,warp:None,launch:Launch::Normal,config:None,smoke:false,script:None,capture:PathBuf::from("research/local/rust-screenshots")};
    let mut args = std::env::args().skip(1).peekable();
    if args.peek().is_none() && std::env::current_exe().is_ok_and(|e| screensaver::is_scr(&e)) {
        o.launch = Launch::Configure;
    }
    while let Some(a) = args.next() {
        match a.as_str() {
            "--data" => o.data = PathBuf::from(args.next().ok_or("Missing --data path")?),
            "--assets" => o.assets = PathBuf::from(args.next().ok_or("Missing --assets path")?),
            "--fullscreen" => o.fullscreen = true,
            "--config" => {
                o.config = Some(PathBuf::from(args.next().ok_or("Missing --config path")?))
            }
            "--no-ghost" => o.ghost = false,
            "--mute" => o.sound = false,
            "--smoke-test" => o.smoke = true,
            "--warp" => {
                let warp = args
                    .next()
                    .ok_or("Missing warp")?
                    .parse()
                    .map_err(|_| "Invalid warp")?;
                if !(1..=9).contains(&warp) {
                    return Err("Warp must be 1..9".into());
                }
                o.warp = Some(warp);
            }
            "--script" => o.script = Some(PathBuf::from(args.next().ok_or("Missing script")?)),
            "--capture-dir" => {
                o.capture = PathBuf::from(args.next().ok_or("Missing capture directory")?)
            }
            "--help" | "-h" => {
                println!("FakeDOS native Rust/SDL3 reconstruction\n--data DIR --assets DIR --fullscreen --no-ghost --mute --warp 1..9 --config FILE\nWindows screen saver: /s run, /c settings, /p preview\n--script FILE --capture-dir DIR --smoke-test\nF11 fullscreen, F12 capture, Esc exit/return, Ctrl+C interrupt");
                println!("{}", fakedos::app::HELP);
                std::process::exit(0);
            }
            _ => {
                let (launch, handle_follows) = screensaver::parse_argument(&a)
                    .ok_or_else(|| format!("Unknown argument: {a}"))?;
                o.launch = launch;
                if handle_follows {
                    args.next_if(|h| h.parse::<u64>().is_ok());
                }
            }
        }
    }
    o.data = screensaver::beside_exe(o.data, "recovered");
    o.assets = screensaver::beside_exe(o.assets, "assets");
    // Automated runs must not depend on the user's own settings.
    if o.config.is_none() && o.script.is_none() && !o.smoke {
        o.config = settings::default_path();
    }
    Ok(o)
}

fn main() {
    if let Err(e) = run() {
        eprintln!("FakeDOS: {e}");
        // The .scr and fakedosw.exe have no console to print to.
        if std::env::current_exe().is_ok_and(|exe| {
            screensaver::is_scr(&exe) || exe.file_stem().is_some_and(|n| n == "fakedosw")
        }) {
            message_box(&e);
        }
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(result) = fakedos::app::try_main(&args) {
        return result;
    }
    let options = options()?;
    match options.launch {
        // A blank preview is all Windows gets; see screensaver::Launch::Preview.
        Launch::Preview => return Ok(()),
        Launch::Configure => {
            return fakedos::app::configure(options.data, options.assets, options.config)
        }
        Launch::Normal | Launch::Saver => {}
    }
    let saver_mode = options.launch == Launch::Saver;
    let settings = match &options.config {
        Some(path) => Settings::load(path).unwrap_or_else(|e| {
            eprintln!("Settings ignored: {e}");
            Settings::default()
        }),
        None => Settings::default(),
    };
    let font = Font::load(&options.data)?;
    let reference = Reference::load(&options.data.join("reference.json"))?;
    let fs = Filesystem::load(&options.data.join("filesystem.json"))?;
    let mut machine = Machine::new(reference, fs);
    machine.warp = options.warp.unwrap_or(settings.warp);
    machine.ghost = options.ghost && settings.auto_run;
    machine.sound = options.sound && settings.sound;
    machine.muted = settings.muted;
    for (name, value) in [
        ("BREAK", settings.break_enabled),
        ("LOG", settings.log),
        ("SAVER", settings.saver),
    ] {
        machine.toggles.insert(name.into(), value);
    }
    machine.boot(Mode::Dos);
    machine.set_unix_fs(fakedos::unixfs::UnixFs::load(
        &options.data.join("unix-filesystem.json"),
    )?);
    let sdl = sdl3::init().map_err(|e| e.to_string())?;
    let video = sdl.video().map_err(|e| e.to_string())?;
    let mut builder = video.window("FakeDOS", 960, 600);
    builder.position_centered().resizable();
    let mut window = builder.build().map_err(|e| e.to_string())?;
    let mut fullscreen = options.fullscreen || saver_mode;
    if fullscreen {
        window.set_fullscreen(true).map_err(|e| e.to_string())?;
    }
    let mut pointer_hidden = false;
    let mut canvas = window.into_canvas();
    let textures = canvas.texture_creator();
    let mut texture = textures
        .create_texture_streaming(PixelFormat::RGBA32, 640, 480)
        .map_err(|e| e.to_string())?;
    texture.set_scale_mode(sdl3::render::ScaleMode::Nearest);
    video.text_input().start(canvas.window());
    let audio = if options.sound {
        match Audio::new(&sdl) {
            Ok(a) => {
                a.set_volume(f32::from(settings.volume) / 100.0);
                Some(a)
            }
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
    planner.mix = settings.auto_mix;
    planner.levels = settings.guest_levels;
    let mut exit_prompt: Option<ExitPrompt> = None;
    let mut input_watch = InputWatch::new(Instant::now());
    let mut next_ghost = Instant::now();
    let mut director = fakedos::guest::Director::default();
    let mut guest_run: Option<fakedos::guest::Session> = None;
    let mut launching: Option<fakedos::ghost::Guest> = None;
    // Set when a key or click is used up by taking over from a guest session, or
    // by quitting a program (the original flushes the keyboard when one ends).
    let mut swallow_text = false;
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
    let mut desktop = Desktop::None;
    let mut ql: Option<Ql> = None;
    let mut mouse = (0, 0);
    let mut frame = Frame::new(640, 400);
    let mut frames = 0;
    let mut boot_menu: Option<(Instant, Duration, u8)> = None;
    let mut boot_key_wait = false;
    let mut boot_key_seen = false;
    let mut page_wait = false;
    'app: loop {
        // The original hides the system pointer while it has the screen
        // (NSCursor hide, 0x10000919a). In a window, only the desktops, which
        // draw their own pointer, hide it.
        let hide = saver_mode || fullscreen || matches!(machine.mode, Mode::Windows | Mode::Atari);
        if hide != pointer_hidden {
            sdl.mouse().show_cursor(!hide);
            pointer_hidden = hide;
        }
        let frame_start = Instant::now();
        let now = Instant::now();
        for event in events.poll_iter() {
            if saver_mode && !scripted && input_watch.ends(&event, now) {
                break 'app;
            }
            match event {
                Event::Quit { .. } => break 'app,
                Event::KeyDown {
                    keycode: Some(key),
                    keymod,
                    ..
                } => {
                    last_input = now;
                    swallow_text = false;
                    // In AutoMode every key sets the stop flag C64 aborts on.
                    let typed_by_ghost = ghost_running;
                    // A key takes a desktop over from its ghost and does nothing else.
                    if !matches!(key, Keycode::F11 | Keycode::F12) && desktop.takeover() {
                        swallow_text = true;
                        guest_run = None;
                        ghost_running = false;
                        planner.reset();
                        continue;
                    }
                    // The QL reads its own keys and runs its own ghost.
                    if machine.mode == Mode::Ql && !matches!(key, Keycode::F11 | Keycode::F12) {
                        if let (Some(q), Some(k)) = (ql.as_mut(), ql_key(key, keymod)) {
                            q.key(k);
                        }
                        continue;
                    }
                    if let Some(session) = guest_run.take() {
                        ghost_running = false;
                        ghost_post = false;
                        ghost_pause_until = None;
                        planner.reset();
                        if let Some(a) = &audio {
                            a.stop();
                        }
                        if session.interrupt(&mut machine, &mut input) {
                            swallow_text = true;
                            continue;
                        }
                    }
                    if ghost_running {
                        // Any key sets shouldStop (0x10a) in AutoMode: abort and clear the line.
                        ghost_running = false;
                        ghost_active = false;
                        ghost_post = false;
                        ghost_pause_until = None;
                        launching = None;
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
                    // Output that polls the keyboard (POST, TYPE, apt, ...).
                    if machine.listening.is_some() && !is_modifier(key) {
                        let escape = key == Keycode::Escape;
                        let ctrl_c = key == Keycode::C
                            && keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD)
                            && machine.toggles.get("BREAK") != Some(&false);
                        let listening = machine.listening;
                        let escape =
                            escape || (typed_by_ghost && listening == Some(Interrupt::C64));
                        if machine.interrupt_key(escape, escape || ctrl_c || key == Keycode::Q) {
                            swallow_text = true;
                            // apt only notes the key and finishes its delay.
                            if listening != Some(Interrupt::Apt) {
                                boot_key_wait = false;
                                page_wait = false;
                                next_action = now;
                            }
                            continue;
                        }
                    }
                    // cmatrix: any key ends the animation.
                    let waiting = machine.queue.len();
                    machine.queue.retain(|a| !matches!(a, Action::Cmatrix(_)));
                    if machine.queue.len() != waiting {
                        next_action = now;
                        continue;
                    }
                    if boot_key_wait {
                        boot_key_seen = true;
                        boot_key_wait = false;
                        next_action = now;
                        continue;
                    }
                    if let Some(mut prompt) = exit_prompt.take() {
                        match key {
                            Keycode::Return | Keycode::KpEnter => {
                                let command = std::mem::take(&mut prompt.command);
                                if prompt.submit(&mut machine.screen, &settings.password) {
                                    log(&machine, options.config.as_deref(), &command);
                                    machine.command(&command);
                                    history_pos = machine.history.len();
                                }
                            }
                            Keycode::Escape => prompt.cancel(&mut machine.screen),
                            Keycode::Backspace => {
                                prompt.backspace(&mut machine.screen);
                                exit_prompt = Some(prompt);
                            }
                            _ => exit_prompt = Some(prompt),
                        }
                        continue;
                    }
                    if key == Keycode::C
                        && keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD)
                        && machine.toggles.get("BREAK") != Some(&false)
                    {
                        machine.queue.clear();
                        machine.listen(None);
                        machine.pending = None;
                        machine.screen.writeln("^C");
                        input.clear();
                        machine.activity = Activity::Shell;
                        continue;
                    }
                    if machine.activity != Activity::Shell {
                        let k = key_to_activity(key);
                        if !is_modifier(key) && activity.key(machine.activity, k) {
                            end_activity(&mut machine);
                            swallow_text = true;
                        }
                        continue;
                    }
                    if matches!(machine.mode, Mode::Windows | Mode::Atari) {
                        if desktop.key(key) {
                            machine.boot(Mode::Dos);
                        }
                        continue;
                    }
                    if key == Keycode::Escape {
                        // With a password set, Esc only clears the line (as the original
                        // always does) so it cannot be used to skip the prompt.
                        if !settings.password.is_empty() {
                            input.clear();
                            continue;
                        }
                        break 'app;
                    }
                    if machine.queue.is_empty() {
                        match key {
                            Keycode::Return | Keycode::KpEnter => {
                                if !settings.password.is_empty()
                                    && machine.pending.is_none()
                                    && settings::ends_session(machine.mode, &input)
                                {
                                    let prompt = machine.prompt();
                                    machine.screen.write(&prompt);
                                    machine.screen.writeln(&input);
                                    let command = std::mem::take(&mut input);
                                    exit_prompt =
                                        Some(ExitPrompt::start(&mut machine.screen, command));
                                } else {
                                    submit(&mut machine, &mut input, options.config.as_deref());
                                }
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
                    if let Some(q) = ql.as_mut() {
                        for c in text.chars().filter(|c| !c.is_control()) {
                            q.key(QlKey::Char(c));
                        }
                        last_input = now;
                    } else if let Some(prompt) = exit_prompt.as_mut() {
                        prompt.type_text(&mut machine.screen, &text);
                        last_input = now;
                    } else if let Desktop::Windows(w) = &mut desktop {
                        w.text_input(&text);
                        last_input = now;
                    } else if !swallow_text
                        && machine.queue.is_empty()
                        && machine.activity == Activity::Shell
                        && !matches!(machine.mode, Mode::Windows | Mode::Atari)
                        && input.chars().count() < 240
                    {
                        last_input = now;
                        if machine.pending == Some(machine::Pending::DriveA) {
                            // cmdDriveA takes one key: A, R or I.
                            let key = text.chars().next().unwrap_or(' ').to_ascii_uppercase();
                            if "ARI".contains(key) {
                                input = key.to_string();
                                submit(&mut machine, &mut input, options.config.as_deref());
                            }
                        } else {
                            input.extend(text.chars().filter(|c| !c.is_control()));
                        }
                    }
                }
                Event::MouseMotion { x, y, .. } => {
                    mouse = map_mouse(&canvas, x, y, frame.width as u32, frame.height as u32);
                    if desktop.pointer_moved(mouse, &font) {
                        guest_run = None;
                        ghost_running = false;
                        planner.reset();
                    }
                }
                Event::MouseButtonDown { x, y, clicks, .. }
                    if matches!(machine.mode, Mode::Windows | Mode::Atari) =>
                {
                    let at = map_mouse(&canvas, x, y, frame.width as u32, frame.height as u32);
                    // A button takes a desktop over from its ghost like a key.
                    let taken = desktop.takeover();
                    if guest_run.take().is_some() || taken {
                        ghost_running = false;
                        ghost_post = false;
                        planner.reset();
                    }
                    last_input = now;
                    if !taken && desktop.mouse_down(at, clicks, &font, &machine.fs) {
                        machine.boot(Mode::Dos);
                    }
                }
                Event::MouseButtonUp { x, y, .. }
                    if matches!(machine.mode, Mode::Windows | Mode::Atari) =>
                {
                    let at = map_mouse(&canvas, x, y, frame.width as u32, frame.height as u32);
                    if desktop.mouse_up(at, &font) {
                        machine.boot(Mode::Dos);
                    }
                }
                _ => {}
            }
        }
        if machine.exited {
            break;
        }
        // Each entry into a desktop mode starts a fresh session.
        match (&desktop, machine.mode) {
            (Desktop::Windows(_), Mode::Windows) | (Desktop::Atari(_), Mode::Atari) => {}
            (_, Mode::Windows) => {
                let mut w = Box::new(Win95::new(&options.data, now, machine.warp));
                if guest_run.is_some() {
                    w.start_demo();
                }
                desktop = Desktop::Windows(w);
            }
            (_, Mode::Atari) => {
                let mut g = Box::new(Gem::new(&options.data));
                g.boot(now, machine.warp);
                if guest_run.is_some() {
                    g.start_demo();
                }
                desktop = Desktop::Atari(g);
            }
            _ => desktop = Desktop::None,
        }
        let autorun = (!scripted && machine.ghost).then_some(settings.auto_type_start);
        let outcome = match &mut desktop {
            Desktop::Windows(w) => {
                w.set_autorun(autorun);
                w.update(now, &machine.fs, &font)
            }
            Desktop::Atari(g) => g.tick(now, autorun.is_some()),
            Desktop::None => None,
        };
        match outcome {
            Some(Outcome::Click) => {
                // Windows checks its own switch first (playable 0x100097888).
                let on = machine.sound
                    && (!matches!(desktop, Desktop::Windows(_))
                        || machine.playable(Effect::Win95Disk));
                if let (true, Some(a)) = (on, &audio) {
                    a.click();
                }
            }
            Some(Outcome::Exit) => machine.boot(Mode::Dos),
            None => {}
        }
        // Each entry into QL mode starts a fresh session.
        if machine.mode != Mode::Ql {
            if ql.take().is_some() {
                if let Some(a) = &audio {
                    a.stop();
                }
            }
        } else if ql.is_none() {
            ql = Some(Ql::new(
                font.ql_rom(),
                QlOptions {
                    warp: machine.warp,
                    ghost: guest_run
                        .as_ref()
                        .is_some_and(|s| s.guest == Some(fakedos::ghost::Guest::Ql)),
                    idle_secs: (!scripted && machine.ghost).then_some(settings.auto_type_start),
                    password: settings.password.clone(),
                },
                now,
            ));
        }
        if let Some(q) = ql.as_mut() {
            let exit = q.update(now);
            let sounds = q.take_sounds();
            if let Some(a) = audio
                .as_ref()
                .filter(|_| machine.sound && settings.system_sound(Mode::Ql))
            {
                for sound in sounds {
                    let file = |name| options.assets.join(format!("{name}.wav"));
                    let result = match sound {
                        QlSound::Play(name) => a.wav(&file(name)),
                        QlSound::Loop(name) => a.loop_wav(&file(name)),
                        QlSound::Tone(hz, ms) => {
                            a.tone(hz, ms);
                            Ok(())
                        }
                        QlSound::Stop => {
                            a.stop();
                            Ok(())
                        }
                    };
                    if let Err(e) = result {
                        eprintln!("QL sound: {e}");
                    }
                }
            }
            // A key took the QL over from AutoMode.
            if q.take_takeover() {
                guest_run = None;
                ghost_running = false;
                ghost_active = false;
                ghost_post = false;
                ghost_pause_until = None;
                planner.reset();
            }
            if let Some(exit) = exit {
                ql = None;
                if let Some(a) = &audio {
                    a.stop();
                }
                last_input = now;
                match exit {
                    QlExit::Reboot => machine.boot(Mode::Dos),
                    QlExit::Dos => guest::return_to_dos(&mut machine),
                    QlExit::Quit => machine.exited = true,
                }
            }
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
            // readkey(timeout:) ran out on TYPE's page prompt, which quits.
            if page_wait && boot_key_wait {
                machine.interrupt_key(true, true);
            }
            page_wait = false;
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
                        let choice = guest_run.as_ref().and_then(|s| s.boot_choice());
                        if !duration.is_zero() {
                            boot_menu = Some((now + duration, duration, choice.unwrap_or(2)));
                            break;
                        }
                        if choice == Some(1) {
                            machine.boot(Mode::Windows);
                        }
                    }
                    Action::Line(s) => machine.screen.writeln(&s),
                    Action::Write(s) => machine.screen.write(&s),
                    Action::Clear => machine.screen.clear(),
                    Action::Quit => machine.exited = true,
                    Action::Cursor(visible) => machine.screen.cursor = visible,
                    Action::KeyWait(ms) => {
                        boot_key_wait = true;
                        // None: until a key, which resets next_action.
                        next_action = now + Duration::from_millis(ms.unwrap_or(1 << 40));
                        break;
                    }
                    Action::Listen(kind) => machine.listen(kind),
                    Action::CheckKey => machine.check_key(),
                    Action::PageWait => {
                        boot_key_wait = true;
                        page_wait = true;
                        // cmdType 0x1000bab5b: with autorun on the prompt waits
                        // max(5, AutoTypeStart) seconds, else for ever.
                        let secs = if machine.ghost {
                            settings.auto_type_start.clamp(5, 1 << 30)
                        } else {
                            1 << 30
                        };
                        next_action = now + Duration::from_secs(secs);
                        break;
                    }
                    Action::Cmatrix(mut matrix) => {
                        if matrix.step(&mut machine.screen) {
                            machine.queue.push_front(Action::Cmatrix(matrix));
                            let d = machine::scaled_delay(50, machine.warp);
                            next_action = now + d;
                            break;
                        }
                    }
                    Action::Goto(x, y) => machine.screen.goto(x, y),
                    Action::Click => {
                        if machine.sound {
                            if let Some(a) = &audio {
                                a.click();
                            }
                        }
                    }
                    Action::QueueSound(name) => {
                        if machine.sound {
                            if let Some(a) = &audio {
                                let path = options.assets.join(format!("{name}.wav"));
                                if let Err(e) = a.queue_wav(&path) {
                                    eprintln!("Sound {name}: {e}");
                                }
                            }
                        }
                    }
                    Action::Boot(mode) => {
                        let rest = std::mem::take(&mut machine.queue);
                        machine.boot(mode);
                        machine.queue.extend(rest);
                        break;
                    }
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
                        if machine.sound && settings.system_sound(machine.mode) {
                            if let Some(a) = &audio {
                                if let Err(e) = a.wav(&options.assets.join(format!("{name}.wav"))) {
                                    eprintln!("Sound {name}: {e}");
                                }
                            }
                        }
                    }
                    Action::Tone(hz, ms) => {
                        if machine.sound && settings.system_sound(machine.mode) {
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
            activity.reseed(start.elapsed().as_nanos() as u64);
            activity.warp = machine.warp;
            // With autorun on, a program the user started leaves after
            // max(5, AutoTypeStart) seconds at its key waits.
            activity.set_unattended(
                machine.auto_mode,
                machine
                    .ghost
                    .then(|| settings.auto_type_start.clamp(5, 1 << 30)),
            );
            if matches!(machine.activity, Activity::Saver | Activity::Crash) {
                activity.start_on(machine.activity, &machine.screen);
            }
            old_activity = machine.activity;
        }
        if machine.activity != Activity::Shell {
            activity.tick(machine.activity);
            let effect = match machine.activity {
                Activity::Landmark => Some(Effect::Landmark),
                Activity::Turbo => Some(Effect::TurboPascal),
                Activity::Tetris => Some(Effect::Faketris),
                Activity::Invaders => Some(Effect::FakeInvaders),
                _ => None,
            };
            let audible = machine.sound
                && settings.system_sound(Mode::Dos)
                && effect.map_or(true, |e| machine.playable(e));
            for (hz, ms) in activity.take_sounds() {
                if let Some(a) = audio.as_ref().filter(|_| audible) {
                    a.tone(hz, ms);
                }
            }
            if activity.done {
                end_activity(&mut machine);
            }
        }
        let ready = machine.queue.is_empty()
            && machine.activity == Activity::Shell
            && exit_prompt.is_none();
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
                } else if let Some(name) = command.strip_prefix("@guest ") {
                    use fakedos::ghost::Guest;
                    guest_run = Some(director.launch(match name {
                        "windows" => Guest::Win95,
                        "atari" => Guest::Atari,
                        "ql" => Guest::Ql,
                        "c64" => Guest::C64,
                        _ => Guest::Linux,
                    }));
                } else if let Some(name) = command.strip_prefix("@activity ") {
                    machine.activity = match name {
                        "saver" => Activity::Saver,
                        _ => Activity::Shell,
                    };
                } else if let Some(name) = command
                    .strip_prefix("@key ")
                    .filter(|_| machine.mode == Mode::Ql)
                {
                    let code = match name {
                        "f1" => ql::F1,
                        "f2" => ql::F2,
                        "f3" => ql::F3,
                        "f4" => ql::F4,
                        "f5" => ql::F5,
                        "up" => ql::UP,
                        "down" => ql::DOWN,
                        "left" => ql::LEFT,
                        "right" => ql::RIGHT,
                        "enter" => ql::ENTER,
                        "backspace" => ql::BACKSPACE,
                        "tab" => ql::TAB,
                        _ => ql::ESCAPE,
                    };
                    // One character is typed without Enter.
                    let mut chars = name.chars();
                    let key = match (chars.next(), chars.next()) {
                        (Some(c), None) => QlKey::Char(c),
                        _ => QlKey::Code(code),
                    };
                    if let Some(q) = ql.as_mut() {
                        q.key(key);
                    }
                    script_wait = now + Duration::from_millis(100);
                } else if let Some(name) = command.strip_prefix("@key ") {
                    let key = match name {
                        "left" => Key::Left,
                        "right" => Key::Right,
                        "up" => Key::Up,
                        "down" => Key::Down,
                        "enter" => Key::Enter,
                        "space" => Key::Space,
                        name @ ("p" | "q" | "y" | "n") => Key::Char(name.as_bytes()[0] as char),
                        _ => Key::Escape,
                    };
                    if machine.activity != Activity::Shell {
                        if activity.key(machine.activity, key) {
                            end_activity(&mut machine);
                        }
                    } else if matches!(machine.mode, Mode::Windows | Mode::Atari) {
                        let code = match key {
                            Key::Enter => Keycode::Return,
                            Key::Escape => Keycode::Escape,
                            _ => Keycode::Space,
                        };
                        if desktop.key(code) {
                            machine.boot(Mode::Dos);
                        }
                    }
                } else if let Some(args) = command.strip_prefix("@click ") {
                    // "@click X Y [CLICKS]": press and release on the desktop, in canvas pixels.
                    let mut n = args.split_whitespace().map(str::parse::<i32>);
                    let (Some(Ok(x)), Some(Ok(y))) = (n.next(), n.next()) else {
                        return Err("Invalid @click".into());
                    };
                    let clicks = n.next().and_then(Result::ok).unwrap_or(1) as u8;
                    mouse = (x, y);
                    desktop.pointer_moved(mouse, &font);
                    if desktop.mouse_down(mouse, clicks, &font, &machine.fs)
                        || desktop.mouse_up(mouse, &font)
                    {
                        machine.boot(Mode::Dos);
                    }
                    script_wait = now + Duration::from_millis(100);
                } else if command == "@quit" {
                    break 'app;
                } else if let Some(q) = ql.as_mut() {
                    command.chars().for_each(|c| q.key(QlKey::Char(c)));
                    q.key(QlKey::Code(ql::ENTER));
                    script_wait = now + Duration::from_millis(100);
                } else {
                    input = command;
                    submit(&mut machine, &mut input, options.config.as_deref());
                    script_wait = now + Duration::from_millis(100);
                }
            } else if now.duration_since(last_script) > Duration::from_millis(250) {
                break 'app;
            }
        }
        let ready = machine.queue.is_empty() && machine.activity == Activity::Shell;
        if let Some(session) = guest_run.as_mut() {
            // Guest sessions end when their scripts do (runGuest 0x1000108b0).
            if ready
                && boot_menu.is_none()
                && session.tick(now, &mut machine, &mut input, &mut typer)
            {
                if session.guest.is_some() && ghost_running {
                    // AutoMode goes on with its next command count (0x10000ffc6).
                    ghost_post = true;
                } else {
                    ghost_running = false;
                    last_input = now;
                }
                guest_run = None;
            }
        } else if !scripted
            && machine.ghost
            && ready
            && !matches!(machine.mode, Mode::Windows | Mode::Atari | Mode::Ql)
            && machine.pending.is_none()
            && (ghost_running
                || last_input.elapsed() >= Duration::from_secs(settings.auto_type_start))
        {
            // editLine waits AutoTypeStart seconds (default 15, 0x1000b27... store at
            // +0x50) for a key, then calls AutoMode.run (0x1000b4d62). Guest shells
            // have their own idle demos.
            if !ghost_running && machine.mode != Mode::Dos {
                guest_run = director.idle(machine.mode);
            } else if machine.mode == Mode::Dos {
                // AutoMode.run draws the prompt and waits AutoDelay (default 5) seconds
                // before each command and before a guest (0x10000f9e1, 0x10000ff5f).
                if !ghost_running {
                    ghost_running = true;
                    ghost_post = true;
                }
                if ghost_post {
                    ghost_post = false;
                    ghost_pause_until = Some(
                        now + machine::scaled_delay(
                            settings.auto_delay.saturating_mul(1000),
                            machine.warp,
                        ),
                    );
                }
                if ghost_pause_until.is_some_and(|t| now < t) {
                    // still in the pause
                } else {
                    ghost_pause_until = None;
                    if !ghost_active {
                        match planner.next() {
                            fakedos::ghost::Step::Command => {
                                typer.start(&machine.reference.ghost_commands)
                            }
                            fakedos::ghost::Step::Guest(g) => {
                                typer.guest(g);
                                launching = Some(g);
                            }
                        }
                        ghost_active = true;
                        next_ghost = now;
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
                                ghost_active = false;
                                if let Some(g) = launching.take() {
                                    guest_run = Some(director.launch(g));
                                } else {
                                    machine.ghost_command(&typer.command);
                                    // A full screen program ends by itself;
                                    // AutoDelay follows once the shell is back.
                                    ghost_post = true;
                                }
                                input.clear();
                            }
                        }
                    }
                }
            }
        }
        // With autorun off, editLine waits SaverStart seconds for a key and then runs
        // the DOS snake (0x1000b3ff0..0x1000b4342).
        if !scripted
            && ready
            && !machine.ghost
            && machine.toggles.get("SAVER") == Some(&true)
            && machine.mode == Mode::Dos
            && machine.pending.is_none()
            && last_input.elapsed() >= Duration::from_secs(settings.saver_start)
        {
            machine.activity = Activity::Saver;
        }
        let (width, height) = if machine.activity != Activity::Shell {
            (640, 400)
        } else {
            match machine.mode {
                Mode::Windows => match &desktop {
                    Desktop::Windows(w) => w.frame_size(),
                    _ => (640, 480),
                },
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
            desktop.render(&mut frame, &font, mouse);
        } else if machine.mode == Mode::Ql {
            match &ql {
                Some(q) => q.render(&mut frame),
                None => frame.clear([0, 0, 0]),
            }
        } else {
            let mut shown = machine.screen.clone();
            if let Some((deadline, duration, choice)) = boot_menu {
                // bootDOSOnce 0x1000c0888..0x1000c0b18 and showChoice
                // 0x1000c13e0: 1-based rows 5, 6 and 8; padded 28-cell choices.
                shown.at(0, 7, "  Choice:         Remaining:", 7, 0);
                shown.at(10, 7, &choice.to_string(), 7, 0);
                let remaining = deadline.saturating_duration_since(now).as_nanos();
                let seconds = (remaining * 6).saturating_sub(1) / duration.as_nanos();
                shown.at(28, 7, &format!("{seconds:02}"), 7, 0);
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
                shown.write(&echo(&machine, &input));
            } else if exit_prompt.is_none() {
                shown.cursor = false;
            }
            frame.screen(
                &font,
                &shown,
                (start.elapsed().as_millis() / 500) % 2 == 0,
                machine.mode == Mode::C64,
            );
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

fn message_box(text: &str) {
    use sdl3::messagebox::{show_simple_message_box, MessageBoxFlag};
    let _ = show_simple_message_box(MessageBoxFlag::INFORMATION, "FakeDOS", text, None);
}

/// The `DOSKey` for a key that types no character.
fn ql_key(key: Keycode, keymod: Mod) -> Option<QlKey> {
    let code = match key {
        Keycode::C if keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD) => ql::CTRL_C,
        Keycode::Up => ql::UP,
        Keycode::Down => ql::DOWN,
        Keycode::Left => ql::LEFT,
        Keycode::Right => ql::RIGHT,
        Keycode::F1 => ql::F1,
        Keycode::F2 => ql::F2,
        Keycode::F3 => ql::F3,
        Keycode::F4 => ql::F4,
        Keycode::F5 => ql::F5,
        Keycode::Escape => ql::ESCAPE,
        Keycode::Return | Keycode::KpEnter => ql::ENTER,
        Keycode::Backspace => ql::BACKSPACE,
        Keycode::Tab => ql::TAB,
        _ => return None,
    };
    Some(QlKey::Code(code))
}

/// The graphical session of the current mode, if any.
enum Desktop {
    None,
    Windows(Box<Win95>),
    Atari(Box<Gem>),
}
impl Desktop {
    /// The methods returning `bool` ask for a return to DOS with `true`.
    fn key(&mut self, key: Keycode) -> bool {
        match self {
            // Escape first closes menus and dialogs, then leaves the desktop.
            Desktop::Windows(w) => match key {
                Keycode::Escape => !w.escape(),
                Keycode::Return => w.enter().is_some(),
                Keycode::Backspace => {
                    w.backspace();
                    w.safe_screen_input()
                }
                _ => w.safe_screen_input(),
            },
            Desktop::Atari(g) => match key {
                Keycode::Escape => !g.escape(),
                Keycode::Return => {
                    g.enter();
                    false
                }
                _ => false,
            },
            Desktop::None => key == Keycode::Escape,
        }
    }
    /// True if a ghost was running; the input that asked is then used up.
    fn takeover(&mut self) -> bool {
        match self {
            Desktop::Windows(w) => w.takeover(),
            Desktop::Atari(g) => g.takeover(),
            Desktop::None => false,
        }
    }
    /// True if the movement just took the desktop from its ghost.
    fn pointer_moved(&mut self, (x, y): (i32, i32), font: &Font) -> bool {
        match self {
            Desktop::Windows(w) => w.user_moved(x, y, font),
            Desktop::Atari(g) => g.user_moved(x, y),
            Desktop::None => false,
        }
    }
    fn mouse_down(&mut self, (x, y): (i32, i32), clicks: u8, font: &Font, fs: &Filesystem) -> bool {
        match self {
            Desktop::Windows(w) => w.mouse_down(x, y, clicks, font, fs) == Some(Outcome::Exit),
            Desktop::Atari(g) => {
                g.mouse_down(x, y, clicks);
                false
            }
            Desktop::None => false,
        }
    }
    fn mouse_up(&mut self, (x, y): (i32, i32), font: &Font) -> bool {
        match self {
            Desktop::Windows(w) => w.mouse_up(x, y, font) == Some(Outcome::Exit),
            Desktop::Atari(g) => {
                g.mouse_up(x, y);
                false
            }
            Desktop::None => false,
        }
    }
    fn render(&self, frame: &mut Frame, font: &Font, mouse: (i32, i32)) {
        match self {
            Desktop::Windows(w) => w.render(frame, font, mouse),
            Desktop::Atari(g) => g.render(frame, font, mouse),
            Desktop::None => {}
        }
    }
}

/// Return from a full screen program.
fn end_activity(machine: &mut Machine) {
    let ended = std::mem::replace(&mut machine.activity, Activity::Shell);
    match ended {
        // The saver draws over a copy of the screen.
        Activity::Saver => {}
        // cmdCrash 0x1000c194a: the machine boots again.
        Activity::Crash => machine.boot(Mode::Dos),
        _ => machine.screen.clear(),
    }
}
/// Keys which never reach the original's keyboard queue by themselves.
fn is_modifier(key: Keycode) -> bool {
    matches!(
        key,
        Keycode::LShift
            | Keycode::RShift
            | Keycode::LCtrl
            | Keycode::RCtrl
            | Keycode::LAlt
            | Keycode::RAlt
            | Keycode::LGui
            | Keycode::RGui
    )
}
/// mainLoop 0x1000b35b3: with LOG on, each command typed at the DOS prompt is
/// recorded. Automated runs have no settings file and record nothing.
fn log(machine: &Machine, config: Option<&Path>, command: &str) {
    let on = machine.toggles.get("LOG") == Some(&true);
    if let (true, Mode::Dos, None, Some(config)) = (on, machine.mode, &machine.pending, config) {
        let time = clock::now().log_stamp();
        if let Err(e) = settings::log_command(config, &time, command) {
            eprintln!("Command log: {e}");
        }
    }
}
fn submit(machine: &mut Machine, input: &mut String, config: Option<&Path>) {
    let prompt = machine.prompt();
    machine.screen.write(&prompt);
    machine.screen.writeln(&echo(machine, input));
    let command = std::mem::take(input);
    log(machine, config, &command);
    machine.command(&command);
}
/// cmdPentagon reads its password masked.
fn echo(machine: &Machine, input: &str) -> String {
    if machine.pending == Some(machine::Pending::Password) {
        "*".repeat(input.chars().count())
    } else {
        input.to_owned()
    }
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
        Keycode::P => Key::Char('p'),
        Keycode::Q => Key::Char('q'),
        Keycode::Y => Key::Char('y'),
        Keycode::N => Key::Char('n'),
        Keycode::Plus | Keycode::Equals | Keycode::KpPlus => Key::Char('+'),
        Keycode::Minus | Keycode::KpMinus => Key::Char('-'),
        Keycode::_1 | Keycode::Kp1 => Key::Char('1'),
        Keycode::_2 | Keycode::Kp2 => Key::Char('2'),
        Keycode::_3 | Keycode::Kp3 => Key::Char('3'),
        Keycode::_4 | Keycode::Kp4 => Key::Char('4'),
        Keycode::F3 => Key::Function(3),
        Keycode::F4 => Key::Function(4),
        Keycode::F5 => Key::Function(5),
        Keycode::F6 => Key::Function(6),
        Keycode::F9 => Key::Function(9),
        Keycode::Home => Key::Home,
        Keycode::End => Key::End,
        Keycode::PageUp => Key::PageUp,
        Keycode::PageDown => Key::PageDown,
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
