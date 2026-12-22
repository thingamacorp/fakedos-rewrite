//! The show on the decorative monitor (`CRTMonitorView.runDemo` 0x10001b150 and the
//! routines it calls: `post` 0x10001c0e0, `command` 0x100020840, `format` 0x10001e410,
//! `linux` 0x100021fe0, `type` 0x100024b90, `history` 0x100018550). It only draws on
//! its own text screen; nothing is executed.
//!
//! Recovered: the strings, colours, delays, the 7 % typo rate and the loop order.
//! The arrangement of blank lines was read from the disassembly but not checked
//! against the running original.
use crate::screen::Screen;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, PartialEq)]
enum Op {
    Clear,
    /// Coloured segments, without a line break.
    Write(Vec<(String, u8)>),
    Newline,
    ClearLine,
    Backspace,
    Sleep(u64),
    /// Expanded into keystrokes when reached.
    Type(String),
    /// "-- More --": wait for a key, at most 45 s (0x100019a39), then erase it.
    More,
}

fn write(text: impl Into<String>, color: u8) -> Op {
    Op::Write(vec![(text.into(), color)])
}

fn line(ops: &mut Vec<Op>, text: &str, color: u8) {
    ops.push(write(text, color));
    ops.push(Op::Newline);
}

fn blank(ops: &mut Vec<Op>) {
    ops.push(Op::Newline);
}

const PROMPT: &str = "C:\\>";

/// Power-on self test (`post`).
fn post(ops: &mut Vec<Op>) {
    ops.push(Op::Clear);
    line(ops, "  AWARD Modular BIOS v4.50PG, An Energy Star Ally", 7);
    line(ops, "  Copyright (C) 1984-95, Award Software, Inc.", 7);
    blank(ops);
    line(ops, "  PENTIUM-S CPU at 166MHz", 15);
    blank(ops);
    // 0...32768 by 2048 (0x10001c307).
    for k in (0..=32768).step_by(2048) {
        ops.push(Op::ClearLine);
        ops.push(write(format!("  Memory Test :  {k:>5}K"), 7));
        ops.push(Op::Sleep(45));
    }
    line(ops, " OK", 15);
    blank(ops);
    ops.push(Op::Sleep(500));
    line(ops, "  Award Plug and Play BIOS Extension v1.0A", 7);
    line(ops, "  Initializing Plug and Play Cards...", 7);
    ops.push(Op::Sleep(500));
    line(ops, "  PnP Init Completed", 15);
    blank(ops);
    ops.push(Op::Sleep(700));
    line(ops, "Starting MS-DOS...", 7);
    ops.push(Op::Sleep(900));
    ops.push(Op::Clear);
    line(ops, "FakeDOS v2.06 loaded. Welcome, traveller.", 14);
    blank(ops);
}

/// A typed command and its output (`command`).
fn command(ops: &mut Vec<Op>, typed: &str, output: &[(&str, u8)]) {
    ops.push(write(PROMPT, 7));
    ops.push(Op::Sleep(600));
    ops.push(Op::Type(typed.into()));
    ops.push(Op::Sleep(300));
    blank(ops);
    for (text, color) in output {
        line(ops, text, *color);
        ops.push(Op::Sleep(45));
    }
    blank(ops);
    ops.push(Op::Sleep(1500));
}

/// The fake `FORMAT C:` (`format`): percentages 0...100 by 5 (0x10001f8d4).
fn format(ops: &mut Vec<Op>) {
    ops.push(write(PROMPT, 7));
    ops.push(Op::Sleep(600));
    ops.push(Op::Type("FORMAT C:".into()));
    ops.push(Op::Sleep(300));
    blank(ops);
    blank(ops);
    line(ops, "WARNING, ALL DATA ON NON-REMOVABLE DISK", 12);
    line(ops, "DRIVE C: WILL BE LOST!", 12);
    ops.push(write("Proceed with Format (Y/N)?", 7));
    ops.push(Op::Sleep(900));
    ops.push(Op::Type("Y".into()));
    ops.push(Op::Sleep(300));
    blank(ops);
    blank(ops);
    for percent in (0..=100).step_by(5) {
        ops.push(Op::ClearLine);
        ops.push(write(format!("{percent:>3} percent completed."), 7));
        ops.push(Op::Sleep(110));
    }
    blank(ops);
    blank(ops);
    line(ops, "Format complete.", 7);
    line(ops, "Just kidding. Your Mac is fine.", 14);
    blank(ops);
    ops.push(Op::Sleep(1600));
}

/// A short visit to Linux and back (`linux`).
fn linux(ops: &mut Vec<Op>) {
    ops.push(write(PROMPT, 7));
    ops.push(Op::Sleep(600));
    ops.push(Op::Type("BOOT LINUX".into()));
    ops.push(Op::Sleep(500));
    ops.push(Op::Clear);
    for unit in [
        "Started Journal Service.",
        "Started Network Manager.",
        "Mounted /home (fake).",
        "Reached target Simulated Productivity.",
    ] {
        ops.push(Op::Write(vec![
            ("[  ".into(), 7),
            ("OK".into(), 10),
            ("  ] ".into(), 7),
            (unit.into(), 7),
        ]));
        blank(ops);
        ops.push(Op::Sleep(260));
    }
    blank(ops);
    line(ops, "Debian GNU/Linux 12 fakedos tty1", 15);
    blank(ops);
    ops.push(write("fakedos login: ", 7));
    ops.push(Op::Sleep(500));
    ops.push(Op::Type("root".into()));
    blank(ops);
    ops.push(write("root@fakedos:~# ", 10));
    ops.push(Op::Sleep(500));
    ops.push(Op::Type("uname -a".into()));
    blank(ops);
    line(ops, "Linux fakedos 6.1.0-fake #1 SMP x86_64 GNU/Linux", 7);
    ops.push(write("root@fakedos:~# ", 10));
    ops.push(Op::Sleep(700));
    ops.push(Op::Type("boot dos".into()));
    blank(ops);
    ops.push(Op::Sleep(900));
}

/// One round of the demo.
fn round() -> Vec<Op> {
    let mut ops = Vec::new();
    post(&mut ops);
    command(&mut ops, "VER", &[("", 7), ("MS-DOS Version 4.00", 7)]);
    let dir = [
        " Volume in drive C is FAKEDOS",
        " Volume Serial Number is 1991-2026",
        " Directory of C:\\",
        "",
        "COMMAND  COM    37637 06-17-88  12:00p",
        "AUTOEXEC BAT      128 10-21-26   9:41a",
        "CONFIG   SYS       96 10-21-26   9:41a",
        "FAKEDOS  EXE   166166 10-21-26   9:41a",
        "PENTAGON DAT        0 01-01-80  12:00a",
        "DOS          <DIR>    10-21-26   9:41a",
        "        6 File(s)   1457664 bytes free",
    ];
    command(&mut ops, "DIR", &dir.map(|s| (s, 7)));
    let mem = [
        "",
        "    655360 bytes total conventional memory",
        "    654336 bytes available to MS-DOS",
        "    598288 largest executable program size",
        "",
        "  32505856 bytes total contiguous extended memory",
    ];
    command(&mut ops, "MEM", &mem.map(|s| (s, 7)));
    format(&mut ops);
    command(
        &mut ops,
        "PENTAGON",
        &[
            ("Dialing PENTAGON.MIL ...", 7),
            ("CONNECT 14400", 15),
            ("ACCESS DENIED.", 12),
            ("NO CARRIER", 12),
        ],
    );
    linux(&mut ops);
    ops
}

/// `TYPE HISTORY.TXT | MORE` of the original's `fdhistory.txt`.
fn history(text: &str) -> Vec<Op> {
    let mut ops = vec![Op::Clear, write(PROMPT, 7), Op::Sleep(500)];
    ops.push(Op::Type("TYPE HISTORY.TXT | MORE".into()));
    ops.push(Op::Sleep(400));
    blank(&mut ops);
    let mut shown = 0;
    for source in text.lines() {
        // GUESS: what `isHeading` (0x10002a570) accepts is not recovered.
        let heading =
            source.chars().any(char::is_alphabetic) && !source.chars().any(char::is_lowercase);
        let color = if heading { 14 } else { 7 };
        let chars: Vec<char> = source.trim_end().chars().collect();
        for part in chars
            .chunks(79)
            .map(String::from_iter)
            .chain(chars.is_empty().then(String::new))
        {
            line(&mut ops, &part, color);
            ops.push(Op::Sleep(50));
            shown += 1;
            // GUESS: page length.
            if shown % 23 == 0 {
                ops.push(write("-- More --", 7));
                ops.push(Op::More);
            }
        }
    }
    blank(&mut ops);
    ops.push(write(PROMPT, 7));
    ops.push(Op::Sleep(5000));
    ops
}

pub struct Demo {
    pub screen: Screen,
    queue: VecDeque<Op>,
    wake: Instant,
    waiting_more: bool,
    seed: u64,
}

impl Demo {
    pub fn new(now: Instant, seed: u64) -> Self {
        Self {
            screen: Screen::new(80, 25),
            queue: VecDeque::new(),
            wake: now,
            waiting_more: false,
            seed: seed | 1,
        }
    }

    /// Start over from the self test, as powering the monitor on does.
    pub fn restart(&mut self, now: Instant) {
        self.screen = Screen::new(80, 25);
        self.queue.clear();
        self.wake = now;
        self.waiting_more = false;
    }

    pub fn show_history(&mut self, now: Instant, text: &str) {
        self.restart(now);
        self.queue = history(text).into();
    }

    /// A key or click answers "-- More --".
    pub fn answer(&mut self, now: Instant) {
        if self.waiting_more {
            self.waiting_more = false;
            self.wake = now;
        }
    }

    fn random(&mut self, below: u64) -> u64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        self.seed % below
    }

    /// Keystrokes for `text`: 70..160 ms apart, and 7 % of capital letters are first
    /// mistyped as a neighbouring key (0x100024de9..0x100024e8b).
    fn keystrokes(&mut self, text: &str) -> Vec<Op> {
        let mut ops = Vec::new();
        for ch in text.chars() {
            if ch.is_ascii_uppercase() && self.random(100) < 7 {
                ops.push(write(neighbour(ch, self.random(2) == 0).to_string(), 7));
                ops.extend([Op::Sleep(160), Op::Backspace, Op::Sleep(130)]);
            }
            ops.push(write(ch.to_string(), 7));
            ops.push(Op::Sleep(70 + self.random(90)));
        }
        ops
    }

    /// Run everything that is due.
    pub fn tick(&mut self, now: Instant) {
        if self.waiting_more {
            if now < self.wake {
                return;
            }
            self.waiting_more = false;
        }
        for _ in 0..512 {
            if now < self.wake {
                break;
            }
            let Some(op) = self.queue.pop_front() else {
                self.queue = round().into();
                continue;
            };
            match op {
                Op::Clear => self.screen.clear(),
                Op::Write(segments) => {
                    for (text, color) in segments {
                        self.screen.fg = color;
                        self.screen.write(&text);
                    }
                    self.screen.fg = 7;
                }
                Op::Newline => self.screen.newline(),
                Op::ClearLine => {
                    let row = self.screen.y;
                    self.screen.at(0, row, &" ".repeat(self.screen.cols), 7, 0);
                    self.screen.x = 0;
                }
                Op::Backspace => self.screen.put('\u{8}'),
                Op::Sleep(ms) => self.wake = now + Duration::from_millis(ms),
                Op::Type(text) => {
                    for op in self.keystrokes(&text).into_iter().rev() {
                        self.queue.push_front(op);
                    }
                }
                Op::More => {
                    self.waiting_more = true;
                    self.wake = now + Duration::from_secs(45);
                    self.queue.push_front(Op::ClearLine);
                    break;
                }
            }
        }
    }
}

/// The key left or right of `ch` in its row (`keyRows` 0x100024960).
fn neighbour(ch: char, left: bool) -> char {
    for row in ["QWERTYUIOP", "ASDFGHJKL", "ZXCVBNM"] {
        let keys: Vec<char> = row.chars().collect();
        if let Some(i) = keys.iter().position(|&k| k == ch) {
            let j = if (left && i > 0) || i + 1 == keys.len() {
                i - 1
            } else {
                i + 1
            };
            return keys[j];
        }
    }
    ch
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_until(demo: &mut Demo, start: Instant, text: &str) -> bool {
        (0..20_000).any(|step| {
            demo.tick(start + Duration::from_millis(step * 20));
            demo.screen.text().contains(text)
        })
    }

    #[test]
    fn plays_the_self_test_format_and_linux() {
        let start = Instant::now();
        let mut demo = Demo::new(start, 7);
        assert!(run_until(&mut demo, start, "Memory Test :  32768K OK"));
        assert!(run_until(&mut demo, start, "100 percent completed."));
        assert!(run_until(
            &mut demo,
            start,
            "Just kidding. Your Mac is fine."
        ));
        assert!(run_until(
            &mut demo,
            start,
            "[  OK  ] Mounted /home (fake)."
        ));
    }

    #[test]
    fn history_pauses_at_more_until_answered() {
        let start = Instant::now();
        let mut demo = Demo::new(start, 7);
        demo.show_history(start, &"THE STORY\nline\n".repeat(20));
        assert!(run_until(&mut demo, start, "-- More --"));
        let at = start + Duration::from_secs(30);
        demo.tick(at);
        assert!(demo.screen.text().contains("-- More --"));
        demo.answer(at);
        demo.tick(at);
        assert!(!demo.screen.text().contains("-- More --"));
    }

    #[test]
    fn neighbours_stay_in_the_row() {
        assert_eq!((neighbour('Q', true), neighbour('M', false)), ('W', 'N'));
        assert_eq!((neighbour('S', true), neighbour('S', false)), ('A', 'D'));
    }
}
