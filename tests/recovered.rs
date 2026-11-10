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
    let expected = m.reference.file_contents["AUTOEXEC.BAT"]
        .lines()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    assert_eq!(output(&mut m, "type autoexec.bat"), expected);
}
#[test]
#[ignore = "requires privately recovered original data"]
fn linux_has_real_recovered_virtual_files() {
    let mut m = machine();
    assert_eq!(m.unix_fs.directories.len(), 24);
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
fn unsupported_advertised_commands_stay_unsupported() {
    let mut m = machine();
    for cmd in ["mkdir TEST", "win", "snake", "ver.exe", "xcopy", "auto"] {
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
