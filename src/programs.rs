//! The full-screen DOS programs: Turbo Pascal demo, Defrag and Landmark.
//!
//! Text, geometry, colours and control flow were recovered from the original routines, run under
//! an emulator. Delays are the original unscaled milliseconds, scaled by the warp factor. The
//! random number generator is ours, so random layouts and values differ from any given Mac run.
use crate::{
    machine::scaled_delay,
    screen::{Cell, Screen},
};
use std::{
    collections::VecDeque,
    time::{SystemTime, UNIX_EPOCH},
};

/// A frontend tick in milliseconds.
const TICK_MS: f64 = 1000.0 / 60.0;
/// Upper bound of program steps per tick; only reached when the warp factor removes all delays.
const STEPS_PER_TICK: usize = 8;
const WAIT_KEY: u64 = u64::MAX;

/// Frontend ticks in `secs` seconds.
fn ticks(secs: u64) -> u64 {
    secs.saturating_mul(60)
}
/// cmdLandmark(autoMode: true) returns this long after it starts (0x1000c27fc).
const LANDMARK_AUTO_SECS: u64 = 5;

pub type Tones = Vec<(f32, u64)>;

/// Small xorshift generator standing in for Swift's `SystemRandomNumberGenerator`.
struct Rng(u64);
impl Rng {
    fn new() -> Self {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64);
        Self(n | 1)
    }
    fn below(&mut self, bound: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % bound
    }
}

fn blank(fg: u8, bg: u8) -> Screen {
    let mut s = Screen::new(80, 25);
    s.fg = fg;
    s.bg = bg;
    s.clear();
    s.cursor = false;
    s
}
/// Draw at 1-based coordinates, as the original numbers them.
fn put(s: &mut Screen, col: usize, row: usize, text: &str, fg: u8, bg: u8) {
    s.at(col - 1, row - 1, text, fg, bg);
}
fn recolor(s: &mut Screen, col: usize, row: usize, len: usize, fg: u8, bg: u8) {
    let start = (row - 1) * s.cols + col - 1;
    for cell in &mut s.cells[start..start + len] {
        (cell.fg, cell.bg) = (fg, bg);
    }
}

struct Step {
    screen: Screen,
    ms: u64,
    tones: Tones,
}

/// Plays back a program that does not branch on input, one delay at a time.
pub struct Player {
    steps: VecDeque<Step>,
    pub screen: Screen,
    wait: f64,
    warp: u8,
}
impl Player {
    fn new(steps: Vec<Step>, warp: u8) -> Self {
        Self {
            steps: steps.into(),
            screen: blank(7, 0),
            wait: 0.0,
            warp,
        }
    }
    /// Returns true once the program has returned to the shell.
    fn tick(&mut self, tones: &mut Tones) -> bool {
        self.wait -= TICK_MS;
        for _ in 0..STEPS_PER_TICK {
            if self.wait > 0.0 {
                return false;
            }
            let Some(step) = self.steps.pop_front() else {
                return true;
            };
            self.screen = step.screen;
            tones.extend(step.tones);
            self.wait += if step.ms == WAIT_KEY {
                f64::INFINITY
            } else {
                scaled_delay(step.ms, self.warp).as_secs_f64() * 1000.0
            };
        }
        self.wait = self.wait.max(0.0);
        false
    }
    fn waiting_for_key(&self) -> bool {
        self.wait == f64::INFINITY
    }
}

/// Records the screen at every delay of a sequential program.
struct Recorder {
    s: Screen,
    steps: Vec<Step>,
    tones: Tones,
}
impl Recorder {
    fn new() -> Self {
        Self {
            s: blank(7, 0),
            steps: Vec::new(),
            tones: Vec::new(),
        }
    }
    fn delay(&mut self, ms: u64) {
        self.steps.push(Step {
            screen: self.s.clone(),
            ms,
            tones: std::mem::take(&mut self.tones),
        });
    }
}

// ---------------------------------------------------------------------------------------------
// Defrag, cmdDefrag 0x10005fb50

const CLUSTERS: usize = 17 * 76;
const UNUSED: u8 = 0;
const USED: u8 = 1;
const BAD: u8 = 2;
const READING: u8 = 3;
const WRITING: u8 = 4;

/// Glyph, foreground and background of each cluster state.
fn cluster_cell(state: u8) -> (char, u8, u8) {
    match state {
        UNUSED => ('\u{25a0}', 7, 9),
        USED => ('\u{25a0}', 1, 14),
        BAD => ('X', 15, 1),
        READING => ('r', 15, 14),
        _ => ('W', 15, 14),
    }
}

/// The first 684 clusters are used with 50 holes, the rest free with 50 stragglers. Cluster 0 and
/// five random clusters are bad.
fn defrag_disk(rng: &mut Rng) -> Vec<u8> {
    let mut disk = vec![UNUSED; CLUSTERS];
    disk[..684].fill(USED);
    for (range, state) in [(1..684, UNUSED), (684..CLUSTERS, USED)] {
        let mut indices: Vec<usize> = range.collect();
        for i in 0..50 {
            let j = i + rng.below((indices.len() - i) as u64) as usize;
            indices.swap(i, j);
            disk[indices[i]] = state;
        }
    }
    disk[0] = BAD;
    for _ in 0..5 {
        disk[rng.below(CLUSTERS as u64 - 1) as usize + 1] = BAD;
    }
    disk
}

fn defrag_chrome(s: &mut Screen) {
    *s = blank(7, 1);
    put(
        s,
        1,
        1,
        &format!(" Optimize{}Esc=Stop Defrag ", " ".repeat(55)),
        15,
        0,
    );
    let rows = [
        "┌────────────── Status ───────────────┐ ┌────────────── Legend ──────────────┐",
        "│                                     │ │ ■ - Used        ■ - Unused         │",
        "│                                     │ │ r - Reading     W - Writing        │",
        "│                                     │ │ B - Bad         X - Unmovable      │",
        "│          Full Optimization          │ │ Drive C:    1 block = 1 cluster    │",
        "└─────────────────────────────────────┘ └────────────────────────────────────┘",
    ];
    for (i, text) in rows.iter().enumerate() {
        put(s, 2, 19 + i, text, 15, 1);
    }
    recolor(s, 17, 19, 8, 14, 1);
    recolor(s, 57, 19, 8, 14, 1);
    recolor(s, 44, 20, 1, 1, 14);
    recolor(s, 60, 20, 1, 7, 9);
    recolor(s, 44, 21, 1, 15, 14);
    recolor(s, 60, 21, 1, 15, 14);
    recolor(s, 44, 22, 1, 15, 12);
}

fn defrag_cluster(s: &mut Screen, index: usize, state: u8) {
    let (glyph, fg, bg) = cluster_cell(state);
    put(
        s,
        3 + index % 76,
        2 + index / 76,
        &glyph.to_string(),
        fg,
        bg,
    );
}

fn defrag_status(s: &mut Screen, cluster: usize, percent: usize, seconds: u64) {
    // The original really does show two percent signs.
    let left = format!(" Cluster {cluster}");
    put(s, 3, 20, &format!("{left:<31}{percent:>3}%% "), 15, 1);
    let filled = percent * 34 / 100;
    put(s, 4, 21, &"█".repeat(filled), 15, 1);
    put(s, 4 + filled, 21, &"░".repeat(34 - filled), 8, 1);
    let time = format!(
        "Elapsed Time: {}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    );
    put(s, 3, 22, &format!("        {time:<29}"), 15, 1);
}

fn defrag_bar(s: &mut Screen, message: &str) {
    put(s, 1, 25, &format!(" {message:<62}Microsoft Defrag "), 12, 0);
}

/// `end` is what follows completion: cmdDefrag(autoMode: true) shows the result
/// for 2.5 s and returns (0x1000602d0); otherwise it waits for a key.
fn defrag_steps(mut disk: Vec<u8>, warp: u8, auto: bool) -> Vec<Step> {
    let mut r = Recorder::new();
    let mut elapsed = std::time::Duration::ZERO;
    let mut wait = |r: &mut Recorder, ms| {
        r.delay(ms);
        elapsed += scaled_delay(ms, warp);
        elapsed.as_secs()
    };
    defrag_chrome(&mut r.s);
    for (i, &state) in disk.iter().enumerate() {
        defrag_cluster(&mut r.s, i, state);
    }
    defrag_status(&mut r.s, 0, 0, 0);
    defrag_bar(&mut r.s, "Reading...");
    let mut seconds = wait(&mut r, 700);
    let (mut moves, mut percent) = (0, 0);
    // Move the highest used cluster into the lowest free one until none is left above it.
    while let Some(target) = disk.iter().position(|&c| c == UNUSED) {
        let Some(source) = (target + 1..CLUSTERS).rev().find(|&i| disk[i] == USED) else {
            break;
        };
        defrag_cluster(&mut r.s, source, READING);
        defrag_bar(&mut r.s, "Reading...");
        defrag_status(&mut r.s, source, percent, seconds);
        seconds = wait(&mut r, 200);
        disk.swap(source, target);
        defrag_cluster(&mut r.s, source, UNUSED);
        defrag_cluster(&mut r.s, target, WRITING);
        defrag_bar(&mut r.s, "Writing...");
        defrag_status(&mut r.s, target, percent, seconds);
        seconds = wait(&mut r, 200);
        defrag_cluster(&mut r.s, target, USED);
        moves += 1;
        percent = (moves * 100 / 50).min(100);
    }
    defrag_status(&mut r.s, 0, 100, seconds);
    if auto {
        defrag_bar(&mut r.s, "Complete.");
        r.delay(2500);
        return r.steps;
    }
    put(
        &mut r.s,
        1,
        25,
        &format!("{:^80}", "Press any key to return to DOS"),
        0,
        7,
    );
    r.delay(WAIT_KEY);
    r.steps
}

pub struct Defrag {
    pub player: Player,
    cancelled: bool,
    /// Ticks left at "Press any key", with autorun on.
    patience: Option<u64>,
}
impl Defrag {
    fn new(warp: u8, auto: bool, idle: Option<u64>) -> Self {
        Self {
            player: Player::new(defrag_steps(defrag_disk(&mut Rng::new()), warp, auto), warp),
            cancelled: false,
            patience: idle.map(ticks),
        }
    }
    fn tick(&mut self, tones: &mut Tones) -> bool {
        if self.player.waiting_for_key() {
            if let Some(left) = &mut self.patience {
                *left = left.saturating_sub(1);
                return *left == 0;
            }
        }
        self.player.tick(tones)
    }
    /// Any key stops the run; after completion any key leaves.
    fn key(&mut self) -> bool {
        if self.player.waiting_for_key() {
            return true;
        }
        if !self.cancelled {
            self.cancelled = true;
            let mut screen = self.player.screen.clone();
            put(
                &mut screen,
                1,
                25,
                &format!("{:^80}", "Defragmentation cancelled."),
                15,
                4,
            );
            self.player.steps = VecDeque::from([Step {
                screen,
                ms: 1500,
                tones: Vec::new(),
            }]);
            self.player.wait = 0.0;
        }
        false
    }
}

// ---------------------------------------------------------------------------------------------
// Turbo Pascal, runTurboPascalDemo 0x10007c060: a scripted demo that takes no input.

/// The listing the demo types (global `tpFdosSource`).
const TP_SOURCE: [&str; 25] = [
    "{  FDOS - FakeDOS 1993-1997 by DON ROSS }",
    "",
    "Program FDOS;",
    "uses  fdosUNIT, DOS, CRT, Util, dateutil;",
    "",
    "Procedure machselbst;",
    "var b, last_b : byte;",
    "    do_cls, done : boolean;",
    "begin",
    "  write_to_log('Entering automode');",
    "  selbst := TRUE; last_b := 1; done := FALSE;",
    "  gotoxy(1, wherey); clreol;",
    "  write(x_actdir + '>');",
    "  while not keypressed do begin",
    "    repeat b := random(27) + 1; until b <> last_b;",
    "    case b of",
    "      1: typeslow('cd https://www.fakedos.com', TRUE);",
    "      2: typeslow('chkdsk', TRUE);",
    "      3: begin typeslow('cls', FALSE); clrscr; end;",
    "      7: begin typeslow('dir', TRUE); x_Dir; end;",
    "     10: begin do_cls := TRUE; typeslow('format c:'); end;",
    "    end; { case }",
    "    last_b := b;",
    "  end;",
    "end;",
];

/// tpColor 0x100085b20: comments cyan, lines starting with a keyword white, the rest yellow.
fn tp_color(line: &str) -> u8 {
    let line = line.trim_start();
    if line.starts_with('{') || line.starts_with("//") {
        11
    } else if [
        "Program",
        "Procedure",
        "Function",
        "Uses",
        "uses",
        "var",
        "Var",
        "begin",
        "Begin",
        "end",
        "End",
        "Const",
        "const",
    ]
    .iter()
    .any(|k| line.starts_with(k))
    {
        15
    } else {
        14
    }
}

fn tp_menu_bar(s: &mut Screen) {
    let bar = " ≡  File  Edit  Search  Run  Compile  Debug  Options  Window  Help";
    put(s, 1, 1, &format!("{bar:<80}"), 0, 7);
    for col in [5, 11, 17, 25, 30, 39, 46, 55, 63] {
        recolor(s, col, 1, 1, 4, 7);
    }
}

fn tp_message(s: &mut Screen, message: &str) {
    put(s, 1, 25, &" ".repeat(80), 7, 7);
    put(s, 1, 25, " F1 ", 4, 7);
    put(s, 5, 25, "Help", 0, 7);
    put(s, 10, 25, " ", 0, 7);
    put(s, 11, 25, "│", 8, 7);
    put(s, 12, 25, &format!(" {message}"), 0, 7);
}

fn tp_bottom_border(s: &mut Screen, line: usize, col: usize) {
    put(s, 1, 23, &"═".repeat(80), 7, 1);
    put(s, 1, 23, "╚", 7, 1);
    put(s, 3, 23, &format!(" {line}:{col} "), 7, 1);
    put(s, 26, 23, "◄", 10, 3);
    put(s, 27, 23, &"░".repeat(51), 1, 3);
    put(s, 29, 23, "█", 11, 3);
    put(s, 78, 23, "►", 10, 3);
    put(s, 80, 23, "╝", 7, 1);
}

fn tp_scrollbar(s: &mut Screen, thumb_row: usize) {
    for row in 4..22 {
        put(s, 80, row, "░", 1, 3);
    }
    put(s, 80, 3, "↑", 10, 3);
    put(s, 80, 22, "↓", 10, 3);
    put(s, 80, thumb_row, "█", 11, 3);
}

/// tpDrawIDE 0x10007c430.
fn tp_ide(s: &mut Screen, title: &str, line: usize, col: usize, thumb_row: usize) {
    tp_menu_bar(s);
    let dashes = 63 - title.chars().count();
    put(
        s,
        1,
        2,
        &format!(
            "╔═[■]{} {title} {} 1 ═[↑↓]═╗",
            "═".repeat(dashes / 2),
            "═".repeat(dashes - dashes / 2)
        ),
        7,
        1,
    );
    recolor(s, 4, 2, 1, 10, 1);
    recolor(s, 76, 2, 2, 10, 1);
    for row in 3..23 {
        put(s, 1, row, "║", 7, 1);
        put(s, 2, row, &" ".repeat(78), 14, 1);
    }
    put(s, 1, 24, &" ".repeat(80), 14, 1);
    tp_scrollbar(s, thumb_row);
    tp_bottom_border(s, line, col);
}

/// A black drop shadow one cell right of and below a box.
fn tp_shadow(s: &mut Screen, col: usize, row: usize, w: usize, h: usize) {
    for r in row + 1..row + h {
        put(s, col + w, r, " ", 0, 0);
    }
    put(s, col + 1, row + h, &" ".repeat(w), 0, 0);
}

/// A drop-down menu. Each entry is its text and the screen column of its red hot letter; `None`
/// text is a separator. The first entry is selected.
fn tp_menu(s: &mut Screen, col: usize, w: usize, entries: &[(Option<&str>, usize)]) {
    let line = "─".repeat(w - 2);
    put(s, col, 2, &format!("┌{line}┐"), 0, 7);
    for (i, &(text, hot)) in entries.iter().enumerate() {
        let row = 3 + i;
        match text {
            Some(text) => {
                put(s, col, row, &format!("│{text:<0$}│", w - 2), 0, 7);
                if i == 0 {
                    recolor(s, col + 1, row, w - 2, 15, 2);
                } else if hot > 0 {
                    recolor(s, hot, row, 1, 4, 7);
                }
            }
            None => put(s, col, row, &format!("├{line}┤"), 0, 7),
        }
    }
    put(s, col, 3 + entries.len(), &format!("└{line}┘"), 0, 7);
    tp_shadow(s, col, 2, w, entries.len() + 2);
}

fn tp_compile_dialog(s: &mut Screen, file: &str, line: usize, total: usize) {
    let inner = 48;
    put(
        s,
        16,
        8,
        &format!("╔{0} Compiling {1}╗", "═".repeat(18), "═".repeat(19)),
        0,
        7,
    );
    let rows = [
        String::new(),
        " Main file: FDOS.PAS".into(),
        file.into(),
        String::new(),
        format!(" Destination: Memory      Line number:    {line:>5}"),
        format!(" Free memory:  362K       Total lines:    {total:>5}"),
        String::new(),
        String::new(),
    ];
    for (i, text) in rows.iter().enumerate() {
        put(s, 16, 9 + i, &format!("║{text:<inner$}║"), 0, 7);
    }
    put(s, 16, 17, &format!("╚{}╝", "═".repeat(inner)), 0, 7);
    tp_shadow(s, 16, 8, 50, 10);
}

fn tp_steps(rng: &mut Rng) -> Vec<Step> {
    let mut r = Recorder::new();
    tp_ide(&mut r.s, "NONAME00.PAS", 1, 1, 6);
    tp_message(
        &mut r.s,
        "Welcome to Turbo Pascal.  Press F10 to activate the menus.",
    );
    r.delay(700);

    // File | New
    let welcome = r.s.clone();
    tp_menu(
        &mut r.s,
        4,
        20,
        &[
            (Some(" Open...       F3"), 0),
            (Some(" New"), 0),
            (Some(" Save          F2"), 6),
            (Some(" Save as..."), 11),
            (Some(" Save all"), 13),
            (None, 0),
            (Some(" Change dir..."), 6),
            (Some(" Print"), 6),
            (Some(" Get info..."), 6),
            (Some(" DOS shell"), 6),
            (Some(" Exit       Alt-X"), 6),
        ],
    );
    // "New" is the selected entry here, not the first one.
    put(&mut r.s, 5, 3, " Open...       F3 ", 0, 7);
    recolor(&mut r.s, 6, 3, 1, 4, 7);
    recolor(&mut r.s, 5, 4, 18, 15, 2);
    recolor(&mut r.s, 5, 1, 4, 15, 2);
    tp_message(&mut r.s, "Create a new file in a new Edit window");
    r.delay(1200);
    r.s = welcome;
    tp_ide(&mut r.s, "FDOS.PAS", 1, 1, 6);

    // Type the listing.
    let mut row = 3;
    for (number, line) in TP_SOURCE.iter().enumerate() {
        let number = number + 1;
        let color = tp_color(line);
        let mut length = 0;
        for (i, ch) in line.chars().take(77).enumerate() {
            put(&mut r.s, 2 + i, row, &ch.to_string(), color, 1);
            length = i + 1;
            if (length + 1) % 4 == 0 {
                tp_bottom_border(&mut r.s, number, length + 1);
            }
            r.delay(15 + rng.below(26));
        }
        tp_bottom_border(&mut r.s, number, length + 1);
        r.delay(80 + rng.below(101));
        tp_scrollbar(&mut r.s, 4 + number * 17 / TP_SOURCE.len());
        if row < 22 {
            row += 1;
        } else {
            let cols = r.s.cols;
            for y in 2..21 {
                let from = (y + 1) * cols + 1;
                r.s.cells.copy_within(from..from + 78, y * cols + 1);
            }
            put(&mut r.s, 2, 22, &" ".repeat(78), 14, 1);
        }
    }
    for _ in 0..15 {
        r.delay(80);
    }
    // Both menus and the compiler finish with tpRepaintEditAreaFromSource, which shows the last
    // twenty lines with no blank line below them.
    let mut editor = r.s.clone();
    for (i, line) in TP_SOURCE[TP_SOURCE.len() - 20..].iter().enumerate() {
        put(&mut editor, 2, 3 + i, &" ".repeat(78), 14, 1);
        put(&mut editor, 2, 3 + i, line, tp_color(line), 1);
    }

    // Compile | Compile
    tp_menu(
        &mut r.s,
        29,
        22,
        &[
            (Some(" Compile     Alt-F9"), 0),
            (Some(" Make            F9"), 31),
            (Some(" Build"), 31),
            (Some(" Destination Memory"), 31),
            (Some(" Primary file..."), 31),
        ],
    );
    recolor(&mut r.s, 30, 1, 7, 15, 2);
    tp_message(&mut r.s, "Compile source file");
    r.delay(900);
    r.s = editor.clone();
    tp_message(&mut r.s, "Compile source file");
    let mut total = 0;
    for (file, lines) in [
        ("FDOSUNIT.PAS", 412),
        ("UTIL.PAS", 287),
        ("DATEUTIL.PAS", 156),
        ("FDOS.PAS", 987),
    ] {
        r.tones.push((80.0, 12));
        let file = format!(" Compiling: {file}");
        for i in 1..=9 {
            let line = if i == 9 { lines } else { lines / 8 * i };
            tp_compile_dialog(&mut r.s, &file, line, total + line);
            r.delay(40);
        }
        total += lines;
        r.delay(150);
    }
    tp_compile_dialog(&mut r.s, " Done.", 0, total);
    put(
        &mut r.s,
        17,
        16,
        &format!("{:<48}", "       Compile successful: Press any key"),
        15,
        1,
    );
    r.tones.extend([(900.0, 60), (1100.0, 80)]);
    r.delay(2000);

    // Run | Run
    r.s = editor.clone();
    tp_menu(
        &mut r.s,
        24,
        25,
        &[
            (Some(" Run           Ctrl-F9"), 0),
            (Some(" Program reset Ctrl-F2"), 0),
            (Some(" Go to cursor       F4"), 26),
            (Some(" Trace into         F7"), 26),
            (Some(" Step over          F8"), 26),
            (Some(" Parameters"), 26),
        ],
    );
    recolor(&mut r.s, 25, 4, 23, 8, 7); // Program reset is disabled.
    recolor(&mut r.s, 25, 1, 3, 15, 2);
    tp_message(&mut r.s, "Run program");
    r.delay(1200);
    r.s = editor;
    tp_message(&mut r.s, "Running...");
    r.tones.extend([(600.0, 30), (700.0, 30), (800.0, 40)]);
    r.delay(400);
    r.s.cells.fill(Cell::default());
    r.delay(900);
    r.steps
}

// ---------------------------------------------------------------------------------------------
// Landmark, cmdLandmark 0x1000c1d90, drawMainScreen 0x1000c33a0, writeResults 0x1000c5010

const CPU_TYPES: [&str; 20] = [
    "8088/8086",
    "INTEL 80286",
    "INTEL 80386",
    "INTEL 80486",
    "INTEL Pentium I",
    "INTEL Pentium II",
    "INTEL Pentium III",
    "INTEL Pentium IV",
    "INTEL AMD Duranium",
    "NEC V20",
    "NEC V30",
    "INTEL 80188/80186",
    "Z80A",
    "Z80B",
    "Z80H",
    "68000",
    "68020",
    "68030",
    "6502",
    "68030",
];
const CLOCKS: [&str; 10] = [
    "  4.770", " 12.426", " 16.031", " 20.173", " 25.318", " 33.316", " 40.923", " 50.341",
    " 66.021", "100.591",
];
const FPU_TYPES: [&str; 5] = [
    "No coprozessor",
    "Abacus",
    "INTEL 287",
    "INTEL 387",
    "Build-In",
];
const GPU_TYPES: [&str; 7] = [
    "CGA",
    "EGA",
    "VGA",
    "Ahead A SVGA",
    "S3",
    "Weitek 9000",
    "Monochrome",
];
const BELOW: &str = "< below scale >";

/// Logo rows are the literal cstrings (CP437 0x04 = diamond), magenta; captions continue rows
/// 8 and 10.
pub fn landmark_title() -> Screen {
    let logo = [
        "                    D",
        "                  DD DD",
        "                DDDD   DD",
        "              DDDDDD     DD",
        "            DDDDDDDD      DDD",
        "          DDD  DDDDD    DDD  DD",
        "        DDDDD    DDD  DDDDD    DD",
        "      DDDDDDD      DDDDDDDD      DD ",
        "       DDDDDD     DD DDDDDD     DD",
        "         DDDD   DD     DDDD   DD    ",
        "           DD DD         DD DD",
        "             D             D",
    ];
    let mut s = blank(7, 0);
    for (i, l) in logo.iter().enumerate() {
        put(&mut s, 1, i + 1, &l.replace('D', "\u{2666}"), 13, 0);
    }
    let c8 = logo[7].chars().count();
    let caption = "   S y s t e m  S p e e d  T e s t  ";
    put(&mut s, 1 + c8, 8, caption, 7, 0);
    let c10 = logo[9].chars().count();
    put(&mut s, 1 + c10, 10, "          V e r s i o n  6.00", 7, 0);
    for (row, text) in [
        (
            15,
            "         Copyright (C) 1993 Landmark Research International Corporation ",
        ),
        (
            16,
            "                                Licensed to Herr Schibulski             ",
        ),
        (
            18,
            "          Valid command-line switches for this program are as follows:  ",
        ),
        (
            20,
            "                     /b  - bypass this initial screen                   ",
        ),
        (
            21,
            "                     /nv - don't perform initial video test             ",
        ),
        (
            22,
            "                     /q  - run in quiet mode (no sound)                 ",
        ),
        (
            23,
            "                     /xx - run for 'xx' seconds, then exit              ",
        ),
    ] {
        put(&mut s, 1, row, text, 7, 0);
    }
    let prompt = "                  Press a key or a mouse button to continue...                 ";
    put(&mut s, 1, 25, prompt, 0, 7);
    s
}

/// Keys the Landmark main loop reacts to.
#[derive(Clone, Copy)]
pub enum BenchKey {
    Faster,
    Slower,
    VideoUp,
    VideoDown,
    /// F3, F4, F5, F6, F9.
    Function(u8),
    Return,
    /// The keys `1` to `4` cycle the CPU, clock, FPU and GPU names.
    Cycle(u8),
    Escape,
    Other,
}

pub struct Landmark {
    pub screen: Screen,
    title: bool,
    cpu: f64,
    video: f64,
    scale: f64,
    video_high: bool,
    names: [usize; 4],
    wait: f64,
    warp: u8,
    rng: Rng,
    /// Ticks without a key after which the program goes on by itself.
    idle: Option<u64>,
    idled: u64,
    /// Ticks left of an AutoMode run, whatever is pressed.
    remaining: Option<u64>,
}
impl Landmark {
    fn new(warp: u8, auto: bool, idle: Option<u64>) -> Self {
        let mut landmark = Self {
            screen: landmark_title(),
            title: true,
            cpu: 850.0,
            video: 5000.0,
            scale: 6.0,
            video_high: false,
            names: [4, 8, 4, 2],
            wait: 0.0,
            warp,
            rng: Rng::new(),
            idle: idle.map(ticks),
            idled: 0,
            remaining: auto.then(|| ticks(LANDMARK_AUTO_SECS)),
        };
        // AutoMode skips the title screen (0x1000c1ec4).
        if auto {
            landmark.start();
        }
        landmark
    }
    fn start(&mut self) {
        self.title = false;
        self.draw_main();
        self.wait = 0.0;
    }
    fn scale_color(&self) -> u8 {
        if self.scale == 6.0 {
            14
        } else if self.scale > 6.0 {
            13
        } else {
            11
        }
    }
    /// Write with the cursor, wrapping and clearing to the end of the line like the original.
    fn write_line(&mut self, col: usize, row: usize, text: &str, fg: u8) {
        let s = &mut self.screen;
        (s.fg, s.bg) = (fg, 4);
        s.goto(col - 1, row - 1);
        s.write(text);
        let start = s.y * s.cols + s.x;
        let end = (s.y + 1) * s.cols;
        s.cells[start..end].fill(Cell { ch: ' ', fg, bg: 4 });
    }
    fn write_name(&mut self, which: usize) {
        let i = self.names[which];
        let text = match which {
            0 => format!("{:<18}", CPU_TYPES[i]),
            1 => format!("{} MHz    ", CLOCKS[i]),
            2 => format!("{:<18}", FPU_TYPES[i]),
            _ => format!("{:<18}", GPU_TYPES[i]),
        };
        put(&mut self.screen, 13, 5 + which, &text, 15, 4);
    }
    fn draw_main(&mut self) {
        self.screen = blank(15, 4);
        let color = self.scale_color();
        let s = &mut self.screen;
        let top = format!("{:<80}", " System Speed Test for FakeDOS '95 Computer");
        put(s, 1, 1, &top, 7, 0);
        let second = format!("{:<80}", " (c) 1993 by Dr. K. Blume, Germany");
        put(s, 1, 2, &second, 7, 0);
        let edge = "═".repeat(45);
        put(s, 31, 4, &format!("╔{edge}╗"), color, 0);
        let performs = format!(
            "   {:4.0} MHz AT with a {:5.0} MHz 80287.",
            self.cpu,
            self.cpu * 2.5
        );
        for (i, text) in [
            "    This computer performs like a",
            &performs,
            "",
            "        FLOWER SYSTEMS UNLIMITED",
            "  Contact us right away for more details!",
        ]
        .iter()
        .enumerate()
        {
            put(s, 31, 5 + i, &format!("║{text:<45}║"), color, 0);
        }
        put(s, 31, 10, &format!("╚{edge}╝"), color, 0);
        for (row, label) in [
            (5, " CPU Type :"),
            (6, " CPU Clock:"),
            (7, " FPU Type :"),
            (8, " GPU Type :"),
            (10, " Scale    :"),
        ] {
            put(s, 1, row, label, 15, 4);
        }
        let rule = format!("        ├{}┤", "─".repeat(61));
        for (top, step, row) in [(12, 30.0, "   CPU :"), (16, 45.0, "   FPU :")] {
            let axis: String = (0..11)
                .map(|i| {
                    let value = 50.0 * self.scale + f64::from(i) * step * self.scale;
                    format!("{:4}  ", value as u64)
                })
                .collect();
            put(s, 8, top, &axis, 15, 4);
            put(s, 1, top + 1, &rule, 15, 4);
            put(s, 1, top + 2, row, 15, 4);
        }
        let axis = if self.video_high {
            "    10000   11000 12000 13000 14000 15000 16000 17000 18000 19000  20000"
        } else {
            "        0    1000  2000  3000  4000  5000  6000  7000  8000  9000  10000"
        };
        put(s, 1, 20, axis, 15, 4);
        put(s, 1, 21, &rule, 15, 4);
        put(s, 1, 22, " Video :", 15, 4);
        let help =
            "          F3/F4=CPU/FPU Scale │ F5/F6=Vid Scale │ F9=Retest │ F10=Sound│ESC=End";
        put(s, 1, 25, &format!("{help:<79}"), 7, 0);
        for which in 0..4 {
            self.write_name(which);
        }
    }
    /// One pass of the main loop: redraw the clock and the three results.
    fn results(&mut self) {
        let clock = crate::clock::now().time();
        put(&mut self.screen, 69, 1, &clock, 7, 0);
        let color = self.scale_color();
        // Bar length in cells, `None` below the start of the scale; 61 means off the scale.
        let bar = |value: f64, low: f64, span: f64| {
            (value >= low).then(|| (((value - low) / (span / 61.0)) as usize).min(61))
        };

        let cpu = bar(self.cpu, 50.0 * self.scale, 300.0 * self.scale);
        let number = format!("{:4.0}.{:02} MHz", self.cpu, self.rng.below(100));
        let line = match cpu {
            None => format!("{BELOW} {number}"),
            Some(61) => format!("{} \u{25ba}{number}", "█".repeat(57)),
            Some(n) => format!("{} {number}", "█".repeat(n)),
        };
        self.write_line(9, 14, &line, color);

        let fpu = self.cpu * 2.5;
        let number = format!("{:4.0}.{:02} MHz", fpu, self.rng.below(100));
        let line = if self.names[2] == 0 {
            FPU_TYPES[0].to_string()
        } else {
            match bar(fpu, 50.0 * self.scale, 500.0 * self.scale) {
                None => format!("{BELOW}  {number}"),
                Some(61) => format!("{} \u{25ba} {number}", "█".repeat(56)),
                // At 60 cells this is one column too wide and wraps, as in the original.
                Some(n) => format!("{}  {number}", "█".repeat(n)),
            }
        };
        self.write_line(9, 18, &line, color);

        let low = if self.video_high { 10000.0 } else { 0.0 };
        let video = bar(self.video, low, 10000.0);
        let number = format!("{:5.2}", self.video);
        let line = match video {
            None => format!("{BELOW} {number}"),
            Some(61) => format!("{} \u{25ba}{number}", "█".repeat(57)),
            Some(n) => format!("{} {number}", "█".repeat(n)),
        };
        self.write_line(9, 22, &line, color);
        let indent = video.unwrap_or(0).saturating_sub(6);
        self.write_line(9, 23, &format!("{}chr/ms", " ".repeat(indent)), color);
    }
    /// Returns true when the program ends.
    fn key(&mut self, key: BenchKey) -> bool {
        self.idled = 0;
        if self.title {
            self.start();
            return false;
        }
        let redraw = match key {
            BenchKey::Escape => return true,
            BenchKey::Faster => {
                self.cpu = (self.cpu + self.cpu / 20.0).min(2999.0);
                false
            }
            BenchKey::Slower => {
                self.cpu = (self.cpu - self.cpu / 20.0).max(1.0);
                false
            }
            BenchKey::VideoUp => {
                self.video = (self.video + self.video / 20.0).min(20000.0);
                false
            }
            BenchKey::VideoDown => {
                self.video = (self.video - self.video / 20.0).max(1.0);
                false
            }
            BenchKey::Return => {
                (self.cpu, self.video) = (225.0, 5000.0);
                false
            }
            BenchKey::Function(3) if self.scale < 128.0 => {
                self.scale *= 2.0;
                true
            }
            BenchKey::Function(4) if self.scale > 0.0625 => {
                self.scale *= 0.5;
                true
            }
            BenchKey::Function(5) if !self.video_high => {
                self.video_high = true;
                true
            }
            BenchKey::Function(6) if self.video_high => {
                self.video_high = false;
                true
            }
            BenchKey::Function(9) => {
                self.video = 5000.0;
                true
            }
            BenchKey::Cycle(which @ 0..=3) => {
                let which = usize::from(which);
                let count = [
                    CPU_TYPES.len(),
                    CLOCKS.len(),
                    FPU_TYPES.len(),
                    GPU_TYPES.len(),
                ][which];
                self.names[which] = (self.names[which] + 1) % count;
                self.write_name(which);
                false
            }
            _ => false,
        };
        if redraw {
            self.draw_main();
            self.results();
        }
        false
    }
    /// Returns true when the program ends by itself.
    fn tick(&mut self, tones: &mut Tones) -> bool {
        if let Some(left) = &mut self.remaining {
            *left = left.saturating_sub(1);
            if *left == 0 {
                return true;
            }
        }
        self.idled += 1;
        let timed_out = self.idle.is_some_and(|limit| self.idled >= limit);
        if self.title {
            if timed_out {
                self.start();
                self.idled = 0;
            }
            return false;
        }
        if timed_out {
            return true;
        }
        self.wait -= TICK_MS;
        if self.wait > 0.0 {
            return false;
        }
        self.results();
        tones.push((2000.0, 1));
        // The loop sleeps (10 - warp) / 9 * 100 ms, and not at all above warp 8.
        let sleep = if self.warp > 8 {
            0.0
        } else {
            f64::from(10 - self.warp) / 9.0 * 100.0
        };
        self.wait = (self.wait + sleep).max(0.0);
        false
    }
}

// ---------------------------------------------------------------------------------------------
// Crash, cmdCrash 0x1000c15e0

/// The screen stores CP437 bytes (0x1000c17cb).
fn cp437(byte: u8) -> char {
    const HIGH: &str = "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒáíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{a0}";
    match byte {
        0x7f => '⌂',
        0x80.. => HIGH.chars().nth(usize::from(byte - 0x80)).unwrap_or(' '),
        _ => char::from(byte),
    }
}

/// Random cells, one every mydelay(1), then a wait for a key of 500 x mydelay(10),
/// after which the caller boots again. Any key ends it.
pub struct Crash {
    pub screen: Screen,
    rng: Rng,
    drawn: u32,
    waited: u32,
    budget: f64,
    warp: u8,
}
impl Crash {
    const STEPS: u32 = 500;
    fn tick(&mut self) -> bool {
        self.budget += TICK_MS;
        loop {
            let drawing = self.drawn < Self::STEPS;
            let ms = if drawing { 1 } else { 10 };
            let ms = scaled_delay(ms, self.warp).as_secs_f64() * 1000.0;
            if ms > self.budget {
                return false;
            }
            self.budget -= ms;
            if drawing {
                // 0x1000c166f..0x1000c17eb: column 0..79, row 0..24, character
                // 32..232 and an attribute byte.
                let (x, y) = (self.rng.below(79) as usize, self.rng.below(24) as usize);
                let ch = cp437(32 + self.rng.below(200) as u8);
                let attr = self.rng.below(256) as u8;
                if x < self.screen.cols && y < self.screen.rows {
                    let cell = &mut self.screen.cells[y * self.screen.cols + x];
                    (cell.ch, cell.fg, cell.bg) = (ch, attr & 15, attr >> 4 & 7);
                }
                self.drawn += 1;
            } else {
                self.waited += 1;
                if self.waited >= Self::STEPS {
                    return true;
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------

pub enum Program {
    Defrag(Defrag),
    Turbo(Player),
    Landmark(Box<Landmark>),
    Crash(Box<Crash>),
}
impl Program {
    pub fn defrag(warp: u8, auto: bool, idle: Option<u64>) -> Self {
        Self::Defrag(Defrag::new(warp, auto, idle))
    }
    pub fn crash(screen: &Screen, warp: u8) -> Self {
        Self::Crash(Box::new(Crash {
            screen: screen.clone(),
            rng: Rng::new(),
            drawn: 0,
            waited: 0,
            budget: 0.0,
            warp,
        }))
    }
    pub fn turbo(warp: u8) -> Self {
        Self::Turbo(Player::new(tp_steps(&mut Rng::new()), warp))
    }
    pub fn landmark(warp: u8, auto: bool, idle: Option<u64>) -> Self {
        Self::Landmark(Box::new(Landmark::new(warp, auto, idle)))
    }
    pub fn screen(&self) -> &Screen {
        match self {
            Self::Defrag(d) => &d.player.screen,
            Self::Turbo(p) => &p.screen,
            Self::Landmark(l) => &l.screen,
            Self::Crash(c) => &c.screen,
        }
    }
    /// Advance one frontend tick. Returns true once the program has ended.
    pub fn tick(&mut self, tones: &mut Tones) -> bool {
        match self {
            Self::Defrag(d) => d.tick(tones),
            Self::Turbo(p) => p.tick(tones),
            Self::Landmark(l) => l.tick(tones),
            Self::Crash(c) => c.tick(),
        }
    }
    /// Returns true when the key ends the program.
    pub fn key(&mut self, key: BenchKey) -> bool {
        match self {
            Self::Defrag(d) => d.key(),
            Self::Turbo(_) | Self::Crash(_) => true,
            Self::Landmark(l) => l.key(key),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(s: &Screen, r: usize) -> String {
        s.cells[(r - 1) * 80..r * 80].iter().map(|c| c.ch).collect()
    }
    fn run(player: &mut Player, ticks: usize) -> bool {
        let mut tones = Vec::new();
        (0..ticks).any(|_| player.tick(&mut tones))
    }

    #[test]
    fn defrag_moves_stragglers_into_holes_then_waits() {
        let disk = defrag_disk(&mut Rng(1));
        let bad = disk.iter().filter(|&&c| c == BAD).count();
        assert!((2..=6).contains(&bad));
        let mut defrag = Defrag {
            player: Player::new(defrag_steps(disk, 9, false), 9),
            cancelled: false,
            patience: None,
        };
        assert!(!run(&mut defrag.player, 100));
        assert!(defrag.player.waiting_for_key());
        let s = &defrag.player.screen;
        assert!(row(s, 20).contains("100%%"));
        assert!(row(s, 25).contains("Press any key to return to DOS"));
        assert!(defrag.key());
    }
    #[test]
    fn defrag_first_screen_and_cancel() {
        let mut defrag = Defrag::new(5, false, None);
        let mut tones = Vec::new();
        defrag.player.tick(&mut tones);
        let s = &defrag.player.screen;
        assert_eq!(
            row(s, 20),
            " │ Cluster 0                       0%% │ │ ■ - Used        ■ - Unused         │ "
        );
        assert_eq!((s.cells[80 + 2].ch, s.cells[80 + 2].fg), ('X', 15));
        assert!(!defrag.key());
        assert!(!defrag.player.tick(&mut tones));
        assert!(row(&defrag.player.screen, 25).contains("Defragmentation cancelled."));
        assert!(run(&mut defrag.player, 100));
    }
    #[test]
    fn turbo_demo_types_compiles_and_returns() {
        let steps = tp_steps(&mut Rng(1));
        let text: Vec<String> = steps.iter().map(|s| s.screen.text()).collect();
        assert!(text[0].contains("Press F10 to activate the menus."));
        assert!(text[1].contains("Create a new file in a new Edit window"));
        assert!(text.iter().any(|t| t.contains("╚═ 25:5 ═")));
        assert!(text.iter().any(|t| t.contains("Line number:       51")));
        assert!(text.iter().any(|t| t.contains("Total lines:     1842")));
        assert_eq!(steps.len(), 772);
        let mut player = Player::new(steps, 9);
        assert!(run(&mut player, 200));
    }
    #[test]
    fn landmark_title_rows_match_binary_order() {
        let s = landmark_title();
        assert!(row(&s, 8).contains("S y s t e m  S p e e d  T e s t"));
        assert!(row(&s, 10).contains("V e r s i o n  6.00"));
        assert!(
            row(&s, 15).contains("Copyright (C) 1993 Landmark Research International Corporation")
        );
        assert!(row(&s, 25)
            .trim()
            .starts_with("Press a key or a mouse button"));
        assert_eq!((s.cells[24 * 80 + 20].fg, s.cells[24 * 80 + 20].bg), (0, 7));
    }
    #[test]
    fn unattended_programs_end_by_themselves() {
        let mut tones = Vec::new();
        let mut l = Landmark::new(9, true, None);
        assert!(row(&l.screen, 6).contains("MHz AT"));
        assert!((0..299).all(|_| !l.tick(&mut tones)));
        assert!(l.tick(&mut tones));
        // With autorun on the title times out, then the idle main screen.
        let mut l = Landmark::new(9, false, Some(5));
        assert!((0..300).all(|_| !l.tick(&mut tones)));
        assert!(!l.title);
        assert!((0..299).all(|_| !l.tick(&mut tones)));
        assert!(l.tick(&mut tones));
        let mut d = Defrag::new(9, true, None);
        assert!((0..200).any(|_| d.tick(&mut tones)));
        let mut d = Defrag::new(9, false, Some(5));
        assert!((0..600).any(|_| d.tick(&mut tones)));
    }
    #[test]
    fn crash_scribbles_over_the_screen_then_ends() {
        let mut p = Program::crash(&Screen::new(80, 25), 5);
        let mut tones = Vec::new();
        // 500 cells at 1 ms, then 500 waits of 5 ms at warp 5.
        assert!((0..170).all(|_| !p.tick(&mut tones)));
        assert!(p.screen().cells.iter().any(|c| c.ch != ' '));
        assert!((0..20).any(|_| p.tick(&mut tones)));
        assert!(p.key(BenchKey::Other));
    }
    #[test]
    fn landmark_main_screen_and_keys() {
        let mut l = Landmark::new(5, false, None);
        assert!(!l.key(BenchKey::Other));
        l.tick(&mut Vec::new());
        assert!(row(&l.screen, 6).contains("║    850 MHz AT with a  2125 MHz 80287."));
        assert!(row(&l.screen, 14).starts_with("   CPU :██████████████████  850."));
        assert!(row(&l.screen, 23).starts_with(&format!("{}chr/ms", " ".repeat(32))));
        assert!(!l.key(BenchKey::Function(3)));
        assert!(row(&l.screen, 12).starts_with("        600   960  1320"));
        assert!(row(&l.screen, 14).starts_with("   CPU :████  850."));
        assert!(!l.key(BenchKey::Return));
        l.results();
        assert!(row(&l.screen, 14).starts_with("   CPU :< below scale >  225."));
        assert!(l.key(BenchKey::Escape));
    }
}
