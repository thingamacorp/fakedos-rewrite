//! Checks against privately recovered original data. Run with --include-ignored.
use fakedos::{
    machine::{Action, Machine, Mode},
    reference::{self, Reference},
    unixfs::UnixFs,
    vfs::Filesystem,
};
fn machine() -> Machine {
    let p = reference::default_data();
    let mut m = Machine::new(
        Reference::load(&p.join("reference.json")).unwrap(),
        Filesystem::load(&p.join("filesystem.json")).unwrap(),
    );
    m.set_unix_fs(UnixFs::load(&p.join("unix-filesystem.json")).unwrap());
    m
}
fn output(m: &mut Machine, cmd: &str) -> Vec<String> {
    m.queue.clear();
    m.command(cmd);
    m.queue
        .iter()
        .filter_map(|a| {
            if let Action::Line(s) = a {
                Some(s.clone())
            } else {
                None
            }
        })
        .collect()
}

#[test]
#[ignore = "requires privately recovered original data"]
fn filesystem_matches_initializer() {
    let m = machine();
    assert_eq!(m.fs.directories.len(), 13);
    assert_eq!(m.fs.directories.values().map(Vec::len).sum::<usize>(), 176);
    assert_eq!(m.fs.get("C:\\AUTOEXEC.BAT").unwrap().size, 312);
}
#[test]
#[ignore = "requires privately recovered original data"]
fn help_matches_original_table() {
    let mut m = machine();
    let result = output(&mut m, "help");
    assert_eq!(result.len(), 22);
    for (i, (cmd, description)) in m.reference.help.iter().enumerate() {
        assert_eq!(result[i + 1], format!("  {cmd:<10}{description}"));
    }
}
#[test]
#[ignore = "requires privately recovered original data"]
fn mem_matches_executed_original_routine() {
    let mut m = machine();
    let expected = m.reference.traces["mem"]
        .iter()
        .filter(|e| e.kind == "line")
        .map(|e| e.text.clone())
        .collect::<Vec<_>>();
    assert_eq!(output(&mut m, "mem"), expected);
}
#[test]
#[ignore = "requires privately recovered original data"]
fn chkdsk_matches_executed_original_routine() {
    let mut m = machine();
    let expected = m.reference.traces["chkdsk"]
        .iter()
        .filter(|e| e.kind == "line")
        .map(|e| e.text.clone())
        .collect::<Vec<_>>();
    assert_eq!(output(&mut m, "chkdsk"), expected);
}
#[test]
#[ignore = "requires privately recovered original data"]
fn bundled_autoexec_is_used() {
    let mut m = machine();
    let mut expected = m.reference.file_contents["AUTOEXEC.BAT"]
        .lines()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    // cmdType ends every path with a blank line (0x1000bae89).
    expected.push(String::new());
    assert_eq!(output(&mut m, "type autoexec.bat"), expected);
}
#[test]
#[ignore = "requires privately recovered original data"]
fn linux_has_real_recovered_virtual_files() {
    let mut m = machine();
    // buildUnixFilesystem plus debianFilesystemAdditions (0x10005c450).
    assert_eq!(m.unix_fs.directories.len(), 30);
    m.mode = Mode::Linux;
    let result = output(&mut m, "cat /etc/passwd");
    assert!(result.iter().any(|s| s.starts_with("root:")));
}
#[test]
#[ignore = "requires privately recovered original data"]
fn ghost_uses_original_dispatch() {
    let m = machine();
    assert_eq!(m.reference.ghost_commands.len(), 30);
    assert_eq!(
        m.reference
            .ghost_commands
            .iter()
            .find(|c| c.case == 9)
            .unwrap()
            .text,
        "exid"
    );
}
#[test]
#[ignore = "requires privately recovered original data"]
fn ghost_does_not_mutate_user_files() {
    let mut m = machine();
    let before = m.fs.directories["C:\\"].len();
    m.ghost_command("del c:\\*.bat");
    assert_eq!(m.fs.directories["C:\\"].len(), before);
}
#[test]
#[ignore = "requires privately recovered original data"]
fn c64_replays_actual_demo() {
    let mut m = machine();
    m.boot(Mode::C64);
    let lines = m
        .queue
        .iter()
        .filter_map(|a| {
            if let Action::Line(s) = a {
                Some(s.as_str())
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(lines.iter().filter(|s| **s == "HELLO WORLD").count(), 10);
    assert!(lines.contains(&"30 NEXT N"));
}

#[test]
#[ignore = "requires privately recovered original data"]
fn vol_and_tree_headers_match_recovered_strings() {
    let mut m = machine();
    assert_eq!(
        output(&mut m, "vol"),
        vec![
            " Volume in drive C is MS-DOS",
            " Volume Serial Number is 1830-AZF7",
            "",
        ]
    );
    let tree = output(&mut m, "tree");
    // The literals are Latin-1 spellings of the CP437 line characters.
    assert_eq!(
        tree,
        vec![
            "Directory PATH listing for Volume MS-DOS",
            "Volume Serial Number is 1830-AZF7",
            "C:\\",
            "├───DOS",
            "├───WINDOWS",
            "│   ├───SYSTEM",
            "│   ├───COMMAND",
            "│   ├───TEMP",
            "│   ├───FONTS",
            "│   ├───HELP",
            "│   └───MEDIA",
            "├───PROGRAMME",
            "│   ├───TOOLS",
            "│   └───GAMES",
            "└───TEMP",
            "",
        ]
    );
}

#[test]
#[ignore = "requires privately recovered original data"]
fn path_matches_recovered_inline_response() {
    let mut m = machine();
    m.reference.dispatch.clear();
    assert_eq!(
        output(&mut m, "path"),
        vec!["PATH=C:\\WINDOWS;C:\\WINDOWS\\COMMAND;C:\\DOS", ""]
    );
}

#[test]
#[ignore = "requires privately recovered original data"]
fn echo_matches_parameter_and_blank_line_behavior() {
    let mut m = machine();
    assert_eq!(output(&mut m, "echo"), vec!["ECHO is on", ""]);
    assert_eq!(output(&mut m, "echo hello world"), vec!["hello world", ""]);
}

#[test]
#[ignore = "requires privately recovered original data"]
fn set_without_parameters_matches_recovered_report() {
    let mut m = machine();
    assert_eq!(
        output(&mut m, "set"),
        vec![
            "COMSPEC=C:\\COMMAND.COM",
            "PATH=C:\\WINDOWS;C:\\WINDOWS\\COMMAND;C:\\DOS",
            "PROMPT=$p$g",
            "TEMP=C:\\WINDOWS\\TEMP",
            "TMP=C:\\WINDOWS\\TEMP",
            "BLASTER=A220 I7 D1 T4",
            "",
        ]
    );
    assert_eq!(output(&mut m, "set temp=d:\\temp"), vec![""]);
}

#[test]
#[ignore = "requires privately recovered original data"]
fn version_and_inlines_keep_recovered_blank_lines() {
    let mut m = machine();
    m.reference.dispatch.clear();
    assert_eq!(
        output(&mut m, "ver"),
        vec![
            "",
            "Microsoft(R) MS-DOS(R) Version 4.0",
            "             (C)Copyright Microsoft Corp 1981-1994.",
            ""
        ]
    );
}

#[test]
#[ignore = "requires privately recovered original data"]
fn unsupported_advertised_commands_stay_unsupported() {
    let mut m = machine();
    for cmd in [
        "mkdir TEST",
        "md TEST",
        "win",
        "win95",
        "c:",
        "snake",
        "ver.exe",
        "path.exe",
        "xcopy",
        "auto",
        "invaders",
        "turbo.ex",
    ] {
        assert_eq!(
            output(&mut m, cmd),
            vec!["Command or filename not found", ""]
        );
    }
    assert!(!m.fs.directories.contains_key("C:\\TEST"));
}

#[test]
#[ignore = "requires privately recovered original data"]
fn inlined_dispatch_responses_match() {
    let mut m = machine();
    for record in m.reference.dispatch.clone() {
        if record.handler.is_none() && !matches!(record.command.as_str(), "REN" | "RENAME" | "CLS")
        {
            let expected = record
                .events
                .iter()
                .filter(|e| e.kind == "line")
                .map(|e| e.text.clone())
                .collect::<Vec<_>>();
            assert_eq!(
                output(&mut m, &record.command),
                expected,
                "{}",
                record.command
            );
        }
    }
}

#[test]
#[ignore = "requires privately recovered original data"]
fn complete_linux_leaf_traces_match() {
    let mut m = machine();
    m.mode = Mode::Linux;
    let mut checked = 0;
    for record in m.reference.unix_dispatch.responses.clone() {
        if record.unresolved.is_none()
            && !matches!(record.command.as_str(), "pwd" | "history" | "uptime" | "w")
        {
            let expected = record
                .events
                .iter()
                .filter(|e| e.kind == "line")
                .map(|e| e.text.clone())
                .collect::<Vec<_>>();
            assert_eq!(
                output(&mut m, &format!("{} {}", record.command, record.args)),
                expected,
                "{} {}",
                record.command,
                record.args
            );
            checked += 1;
        }
    }
    assert!(checked >= 25);
}

#[test]
#[ignore = "requires privately recovered original data"]
fn linux_ip_and_ss_argument_variants_use_traced_rows() {
    let mut m = machine();
    m.mode = Mode::Linux;
    let addr = output(&mut m, "ip addr");
    assert_eq!(output(&mut m, "ip address show"), addr);
    assert_eq!(
        output(&mut m, "ip link show"),
        [
            addr[0].clone(),
            addr[1].clone(),
            addr[6].clone(),
            addr[7].clone()
        ]
    );
    let route = output(&mut m, "ip route");
    assert_eq!(output(&mut m, "ip r show"), route);
    let ss = output(&mut m, "ss");
    assert_eq!(output(&mut m, "ss --help"), ss);
    let upgrade = output(&mut m, "apt upgrade");
    assert_eq!(output(&mut m, "apt-get upgrade -y"), upgrade);
}

fn px(f: &fakedos::graphics::Frame, x: usize, y: usize) -> [u8; 3] {
    let n = (y * f.width + x) * 4;
    [f.pixels[n], f.pixels[n + 1], f.pixels[n + 2]]
}
#[test]
#[ignore = "requires privately recovered original data"]
fn windows95_desktop_matches_recovered_geometry() {
    use fakedos::{
        graphics::{Font, Frame},
        win95::Win95,
    };
    let font = Font::load(&reference::default_data()).unwrap();
    let vfs = fakedos::vfs::Filesystem::default();
    let mut f = Frame::new(640, 480);
    // No pictures from an empty directory: the session starts on the desktop.
    let now = std::time::Instant::now();
    let mut win = Win95::new(std::path::Path::new("/nonexistent"), now, 10);
    win.render(&mut f, &font, (600, 300));
    assert_eq!(px(&f, 500, 200), [0, 128, 128]); // palette index 6
    assert_eq!(px(&f, 300, 465), [192, 192, 192]); // taskbar fill(0,452,640,28,7)
    assert_eq!(px(&f, 300, 452), [255, 255, 255]); // top highlight
    assert_eq!(px(&f, 4, 470), [192, 192, 192]); // Start button face (clear of flag16 and text)
    assert_eq!(px(&f, 2, 456), [255, 255, 255]); // raised bevel (2,456,54,22)
    assert_eq!(px(&f, 573, 456), [128, 128, 128]); // thinSunken clock well

    // The long icon caption wraps onto two lines at a 12px pitch, fully on screen.
    let ui = font.face("windows");
    let mut label = Frame::new(640, 480);
    label.clear([0, 128, 128]);
    for (text, y) in [("Network", 116), ("Neighborhood", 128)] {
        let box_width = ui.text_width(text) - 1 + 4;
        assert!(box_width <= 78, "{text} would extend past the left edge");
        label.text(&ui, text, 39 - box_width / 2 + 2, y, [255, 255, 255]);
    }
    for y in 116..140 {
        for x in 0..80 {
            assert_eq!(px(&f, x, y), px(&label, x, y), "caption pixel at {x},{y}");
        }
    }
    win.mouse_down(20, 465, 1, &font, &vfs);
    win.render(&mut f, &font, (600, 300));
    assert_eq!(px(&f, 100, 440), [192, 192, 192]); // Start menu panel above the taskbar
}
#[test]
#[ignore = "requires privately recovered original data"]
fn gem_and_ql_render_without_panicking() {
    use fakedos::{
        gem::Gem,
        graphics::{Font, Frame},
        screen::Screen,
    };
    let font = Font::load(&reference::default_data()).unwrap();
    let mut f = Frame::new(640, 400);
    let mut gem = Gem::new(&reference::default_data());
    gem.mouse_down(30, 40, 2); // open drive A:
    gem.render(&mut f, &font, (5, 30));
    assert_eq!(px(&f, 600, 10), [255, 255, 255]); // menu bar fill(0,0,640,19,15)
    assert_eq!(px(&f, 600, 21), [255, 255, 255]); // dither: white where x+y is odd
    assert_eq!(px(&f, 601, 21), [0, 0, 0]);
    assert_eq!(px(&f, 104, 36), [0, 0, 0]); // first window at (104,36)
    let mut q = Frame::new(512, 256);
    let mut s = Screen::new(85, 25);
    s.write("> ");
    q.ql_screen(&font, &s, true);
    assert_eq!(px(&q, 100, 100), [255, 255, 255]); // window #2 paper 7
    assert_eq!(px(&q, 400, 100), [255, 0, 0]); // window #1 paper 2
    assert_eq!(px(&q, 257, 100), [255, 255, 255]); // border is two pixels wide
    assert_eq!(px(&q, 258, 100), [255, 0, 0]); // first interior pixel
    assert_eq!(px(&q, 400, 201), [255, 255, 255]); // one-pixel bottom border
    assert_eq!(px(&q, 400, 240), [0, 0, 0]); // console paper 0
}
