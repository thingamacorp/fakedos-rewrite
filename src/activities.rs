//! Interactive reconstructions. Geometry/gameplay not yet instruction-equivalent.
use crate::{
    graphics::{Font, Frame},
    machine::{Activity, Mode},
    screen::{Screen, PALETTE},
};
use std::collections::VecDeque;

#[derive(Clone, Copy)]
pub enum Key {
    Left,
    Right,
    Up,
    Down,
    Enter,
    Space,
    Escape,
    Other,
}
pub struct Activities {
    pub ticks: u64,
    pub score: u32,
    lines: u32,
    pub trail: VecDeque<(i32, i32)>,
    direction: (i32, i32),
    saver_screen: Option<Screen>,
    blocks: Vec<u8>,
    piece: usize,
    rotation: usize,
    px: i32,
    py: i32,
    ship: i32,
    shots: Vec<(i32, i32)>,
    aliens: Vec<(i32, i32, u8)>,
    inv_left: bool,
    inv_right: bool,
    inv_direction: i32,
    inv_step_timer: u32,
    inv_step_interval: u32,
    inv_wave: u32,
    pub over: bool,
    seed: u64,
}
const SHAPES: [[(i32, i32); 4]; 7] = [
    [(0, 1), (1, 1), (2, 1), (3, 1)],
    [(1, 0), (2, 0), (1, 1), (2, 1)],
    [(1, 0), (0, 1), (1, 1), (2, 1)],
    [(1, 0), (2, 0), (0, 1), (1, 1)],
    [(0, 0), (1, 0), (1, 1), (2, 1)],
    [(0, 0), (0, 1), (1, 1), (2, 1)],
    [(2, 0), (0, 1), (1, 1), (2, 1)],
];
// 0xff is transparent; the other bytes are VGA palette indices. Static arrays at
// 0x10018a538, 0x10018a428, 0x10018a318 and 0x10018a148 respectively.
const INVADER_A: [&str; 8] = [
    "....bbbb....",
    "..bbbbbbbb..",
    ".bb0bbbb0bb.",
    ".bbbbbbbbbb.",
    "...b.bb.b...",
    "..b..bb..b..",
    ".b..b..b..b.",
    "............",
];
const INVADER_B: [&str; 8] = [
    "...a....a...",
    "....a..a....",
    "...aaaaaa...",
    "..aa0aa0aa..",
    ".aaaaaaaaaa.",
    ".a.aaaaaa.a.",
    ".a.a....a.a.",
    "....aaaa....",
];
const INVADER_C: [&str; 8] = [
    "....eeee....",
    "...eeeeee...",
    "..ee0ee0ee..",
    "..eeeeeeee..",
    "...e....e...",
    "..e.e..e.e..",
    ".e........e.",
    "............",
];
const INVADER_PLAYER: [&str; 8] = [
    "......aa......",
    "......aa......",
    "...aaaaaaaa...",
    "..aaaaaaaaaa..",
    ".aaaaaaaaaaaa.",
    ".aaaaaaaaaaaa.",
    ".aaaaaaaaaaaa.",
    ".aaaaaaaaaaaa.",
];

fn invader_sprite(frame: &mut Frame, x: i32, y: i32, sprite: &[&str; 8]) {
    for (dy, row) in sprite.iter().enumerate() {
        for (dx, byte) in row.bytes().enumerate() {
            let color = match byte {
                b'0'..=b'9' => Some(byte - b'0'),
                b'a'..=b'f' => Some(byte - b'a' + 10),
                _ => None,
            };
            if let Some(color) = color {
                frame.rect(
                    (x + dx as i32) * 2,
                    (y + dy as i32) * 2,
                    2,
                    2,
                    PALETTE[color as usize],
                );
            }
        }
    }
}
impl Default for Activities {
    fn default() -> Self {
        Self::new()
    }
}
impl Activities {
    pub fn new() -> Self {
        Self {
            ticks: 0,
            score: 0,
            lines: 0,
            // cmdRunsaver 0x1000c610a initializes five (1,1) positions, 1-based.
            trail: VecDeque::from([(1, 1); 5]),
            direction: (1, 1),
            saver_screen: None,
            blocks: vec![0; 200],
            piece: 2,
            rotation: 0,
            px: 3,
            py: 0,
            ship: 153,
            shots: Vec::new(),
            aliens: (0..5)
                .flat_map(|y| (0..11).map(move |x| (24 + x * 16, 32 + y * 14, y as u8)))
                .collect(),
            inv_left: false,
            inv_right: false,
            inv_direction: 1,
            inv_step_timer: 0,
            inv_step_interval: 30,
            inv_wave: 0,
            over: false,
            seed: 19912026,
        }
    }
    fn random(&mut self) -> u64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        self.seed
    }
    pub fn start_saver(&mut self, screen: &Screen) {
        let mut snapshot = screen.clone();
        snapshot.cursor = false;
        self.saver_screen = Some(snapshot);
    }
    fn saver_cell(&mut self, (x, y): (i32, i32), ch: char, fg: u8) {
        if let Some(s) = &mut self.saver_screen {
            if x >= 1 && y >= 1 && (x as usize) <= s.cols && (y as usize) <= s.rows {
                put(s, x as usize, y as usize, &ch.to_string(), fg, 0);
            }
        }
    }
    fn shape(&self, rotation: usize) -> Vec<(i32, i32)> {
        SHAPES[self.piece]
            .iter()
            .map(|&(mut x, mut y)| {
                if self.piece != 1 {
                    for _ in 0..rotation % 4 {
                        (x, y) = (2 - y, x);
                    }
                }
                (x, y)
            })
            .collect()
    }
    fn fits(&self, x: i32, y: i32, rotation: usize) -> bool {
        self.shape(rotation).iter().all(|&(dx, dy)| {
            let (x, y) = (x + dx, y + dy);
            (0..10).contains(&x)
                && (0..20).contains(&y)
                && self.blocks[y as usize * 10 + x as usize] == 0
        })
    }
    fn drop(&mut self) {
        if self.fits(self.px, self.py + 1, self.rotation) {
            self.py += 1;
        } else {
            for (dx, dy) in self.shape(self.rotation) {
                let (x, y) = (self.px + dx, self.py + dy);
                if (0..10).contains(&x) && (0..20).contains(&y) {
                    self.blocks[y as usize * 10 + x as usize] = self.piece as u8 + 1;
                }
            }
            let mut rows: Vec<Vec<u8>> = self
                .blocks
                .chunks(10)
                .filter(|r| r.contains(&0))
                .map(|r| r.to_vec())
                .collect();
            let removed = 20 - rows.len();
            // faketrisLineScore 0x100073210; cmdFaketris updates level after scoring.
            let level = self.lines / 10 + 1;
            self.score += match removed {
                1 => 100,
                2 => 300,
                3 => 500,
                4 => 800,
                _ => 0,
            } * level;
            self.lines += removed as u32;
            for _ in 0..removed {
                rows.insert(0, vec![0; 10]);
            }
            self.blocks = rows.concat();
            self.piece = (self.random() % 7) as usize;
            self.rotation = 0;
            self.px = 3;
            self.py = 0;
            if !self.fits(self.px, self.py, 0) {
                self.over = true;
            }
        }
    }
    pub fn key(&mut self, activity: Activity, key: Key) -> bool {
        if matches!(key, Key::Escape) {
            return true;
        }
        if self.over {
            return matches!(key, Key::Enter | Key::Space);
        }
        match activity {
            Activity::Saver => {
                // cmdRunsaver exits on any queued key, not just escape.
                return true;
            }
            Activity::Tetris => match key {
                Key::Left => {
                    if self.fits(self.px - 1, self.py, self.rotation) {
                        self.px -= 1;
                    }
                }
                Key::Right => {
                    if self.fits(self.px + 1, self.py, self.rotation) {
                        self.px += 1;
                    }
                }
                Key::Up => {
                    if self.fits(self.px, self.py, self.rotation + 1) {
                        self.rotation = (self.rotation + 1) % 4;
                    }
                }
                Key::Down => self.drop(),
                Key::Space => {
                    while self.fits(self.px, self.py + 1, self.rotation) {
                        self.py += 1;
                    }
                    self.drop();
                }
                _ => {}
            },
            Activity::Invaders => match key {
                Key::Left => self.inv_left = true,
                Key::Right => self.inv_right = true,
                Key::Space if self.shots.is_empty() => self.shots.push((self.ship + 7, 176)),
                _ => {}
            },
            Activity::Landmark if self.ticks < 120 => self.ticks = 120,
            Activity::Landmark
            | Activity::Crash
            | Activity::Pentagon
            | Activity::Turbo
            | Activity::Setup => return matches!(key, Key::Enter | Key::Space),
            _ => {}
        }
        false
    }
    pub fn key_up(&mut self, key: Key) {
        match key {
            Key::Left => self.inv_left = false,
            Key::Right => self.inv_right = false,
            _ => {}
        }
    }
    pub fn clear_held_keys(&mut self) {
        self.inv_left = false;
        self.inv_right = false;
    }
    pub fn tick(&mut self, activity: Activity) {
        self.ticks += 1;
        if self.over {
            return;
        }
        match activity {
            // cmdRunsaver sleeps 0.05 seconds per step; frontend ticks at 60 Hz.
            Activity::Saver if self.ticks % 3 == 0 => {
                let tail = *self.trail.back().unwrap();
                let head = self.trail[0];
                self.saver_cell(tail, ' ', 7);
                self.saver_cell(head, 'o', 7);
                let (mut x, mut y) = (head.0 + self.direction.0, head.1 + self.direction.1);
                let x_bounce = !(1..80).contains(&x);
                if x_bounce {
                    self.direction.0 = -self.direction.0;
                    x = head.0 + self.direction.0;
                }
                let y_bounce = !(1..25).contains(&y);
                if y_bounce {
                    self.direction.1 = -self.direction.1;
                    y = head.1 + self.direction.1;
                }
                if (x_bounce || y_bounce) && self.random() & 1 == 0 {
                    // The original independently samples random bits; xorshift substitutes for Swift RNG.
                    if self.random() & 1 == 0 {
                        y = head.1;
                    } else {
                        x = head.0;
                    }
                }
                self.trail.push_front((x, y));
                self.trail.pop_back();
                self.saver_cell((x, y), 'O', 15);
            }
            Activity::Tetris if self.ticks % 25 == 0 => self.drop(),
            Activity::Invaders => {
                // invUpdate 0x10006760a: opposing held keys cancel.
                self.ship =
                    (self.ship + 3 * (self.inv_right as i32 - self.inv_left as i32)).clamp(8, 298);
                for s in &mut self.shots {
                    s.1 -= 5;
                }
                // invUpdate 0x10006775c removes player bullets at y <= 15.
                self.shots.retain(|s| s.1 > 15);
                for s in &mut self.shots {
                    if let Some(i) = self.aliens.iter().position(|a| {
                        (a.0..a.0 + 12).contains(&s.0) && (a.1..a.1 + 8).contains(&s.1)
                    }) {
                        let (_, _, row) = self.aliens.remove(i);
                        s.1 = -100;
                        // invInitWave's row score table at 0x10018a688.
                        self.score += [30, 20, 20, 10, 10][row as usize];
                        // invResolveCollisions 0x10006a22b: each kill speeds
                        // the current formation, down to a four-tick interval.
                        self.inv_step_interval = self.inv_step_interval.saturating_sub(1).max(4);
                    }
                }
                self.shots.retain(|s| s.1 > 15);
                self.inv_step_timer += 1;
                if self.inv_step_timer >= self.inv_step_interval {
                    self.inv_step_timer = 0;
                    // invStepSwarm 0x10006bcf0 uses live formation edges;
                    // on reversal it descends instead of moving horizontally.
                    let min_x = self.aliens.iter().map(|a| a.0).min().unwrap_or(0);
                    let max_x = self.aliens.iter().map(|a| a.0 + 12).max().unwrap_or(0);
                    let bounce = !self.aliens.is_empty()
                        && ((self.inv_direction > 0 && max_x + 4 > 311)
                            || (self.inv_direction < 0 && min_x - 4 <= 8));
                    for a in &mut self.aliens {
                        if bounce {
                            a.1 += 6;
                        } else {
                            a.0 += self.inv_direction * 4;
                        }
                    }
                    if bounce {
                        self.inv_direction = -self.inv_direction;
                    }
                    if self.aliens.iter().any(|a| a.1 + 8 >= 180) {
                        self.over = true;
                    }
                }
                // invUpdate 0x10006785e advances to a fresh wave; invInitWave
                // 0x10006bb10 resets the formation and clears player bullets.
                if self.aliens.is_empty() {
                    self.aliens = (0..5)
                        .flat_map(|y| (0..11).map(move |x| (24 + x * 16, 32 + y * 14, y as u8)))
                        .collect();
                    self.shots.clear();
                    self.inv_wave += 1;
                    self.inv_direction = 1;
                    self.inv_step_timer = 0;
                    self.inv_step_interval = 30u32.saturating_sub(4 * self.inv_wave).max(6);
                }
            }
            _ => {}
        }
    }
    /// faketrisDrawChrome 0x10006f8e0 / DrawPlayfield 0x100070ce0 / DrawStats 0x100070370 /
    /// DrawNext 0x100070640. Frame corners 0xc9/0xbb/0xc8/0xbc: col 30..51, rows 2..23; board cells
    /// are two 0xdb columns from col 31, rows 3..22; side panel at col 55 (SCORE r3, LEVEL r6,
    /// LINES r9, NEXT r12 with a 12x6 box r13..18); help text rows 20..24 in fg 8.
    /// Piece colour mapping is a GUESS. DrawStats writes each value left-aligned in ten columns.
    fn tetris_screen(&self) -> Screen {
        let mut s = filled(7, 0);
        put(&mut s, 34, 1, "F A K E   T E T R I S", 14, 0);
        put(
            &mut s,
            30,
            2,
            &format!("\u{2554}{}\u{2557}", "\u{2550}".repeat(20)),
            7,
            0,
        );
        for r in 3..23 {
            put(&mut s, 30, r, "\u{2551}", 7, 0);
            put(&mut s, 51, r, "\u{2551}", 7, 0);
        }
        put(
            &mut s,
            30,
            23,
            &format!("\u{255a}{}\u{255d}", "\u{2550}".repeat(20)),
            7,
            0,
        );
        const COLORS: [u8; 8] = [0, 3, 1, 2, 6, 4, 5, 9];
        for y in 0..20 {
            for x in 0..10 {
                let c = self.blocks[y * 10 + x] as usize;
                if c > 0 {
                    put(
                        &mut s,
                        31 + x * 2,
                        3 + y,
                        "\u{2588}\u{2588}",
                        COLORS[c.min(7)],
                        0,
                    );
                }
            }
        }
        for (dx, dy) in self.shape(self.rotation) {
            let (x, y) = (self.px + dx, self.py + dy);
            if (0..10).contains(&x) && (0..20).contains(&y) {
                put(
                    &mut s,
                    31 + x as usize * 2,
                    3 + y as usize,
                    "\u{2588}\u{2588}",
                    COLORS[(self.piece + 1).min(7)],
                    0,
                );
            }
        }
        put(&mut s, 55, 3, "SCORE", 7, 0);
        put(&mut s, 55, 4, &format!("{:<10}", self.score), 15, 0);
        put(&mut s, 55, 6, "LEVEL", 7, 0);
        put(
            &mut s,
            55,
            7,
            &format!("{:<10}", self.lines / 10 + 1),
            15,
            0,
        );
        put(&mut s, 55, 9, "LINES", 7, 0);
        put(&mut s, 55, 10, &format!("{:<10}", self.lines), 15, 0);
        put(&mut s, 55, 12, "NEXT", 7, 0);
        put(
            &mut s,
            55,
            13,
            &format!("\u{250c}{}\u{2510}", "\u{2500}".repeat(10)),
            7,
            0,
        );
        for r in 14..18 {
            put(&mut s, 55, r, "\u{2502}", 7, 0);
            put(&mut s, 66, r, "\u{2502}", 7, 0);
        }
        put(
            &mut s,
            55,
            18,
            &format!("\u{2514}{}\u{2518}", "\u{2500}".repeat(10)),
            7,
            0,
        );
        for (r, t) in [
            (20, "LEFT/RIGHT Move"),
            (21, "DOWN       Soft drop"),
            (22, "UP         Rotate"),
            (23, "SPACE      Hard drop"),
            (24, "P pause  Q quit"),
        ] {
            put(&mut s, 55, r, t, 8, 0);
        }
        s
    }
    pub fn render(&self, activity: Activity, frame: &mut Frame, font: &Font) {
        let white = PALETTE[15];
        let yellow = PALETTE[14];
        frame.clear(PALETTE[1]);
        match activity {
            Activity::Landmark => {
                // Title screen first (waits for a key in the original), then the main screen.
                let screen = if self.ticks < 120 {
                    landmark_title()
                } else {
                    landmark_main(((self.ticks - 120) as f64 / 180.0).min(1.0))
                };
                frame.screen(font, &screen, false, false);
            }
            Activity::Defrag => frame.screen(font, &defrag(self.ticks), false, false),
            Activity::Crash => frame.screen(font, &bluescreen(), false, false),
            Activity::Pentagon => frame.screen(font, &pentagon(), false, false),
            Activity::Saver => {
                if let Some(s) = &self.saver_screen {
                    frame.screen(font, s, false, false);
                }
            }
            Activity::Tetris => frame.screen(font, &self.tetris_screen(), false, false),
            Activity::Invaders => {
                frame.clear([0, 0, 0]);
                // HUD is still a GUESS; sprites and 320x200 geometry are from the binary.
                frame.text(
                    font,
                    &format!("FAKE INVADERS     SCORE {:06}", self.score),
                    112,
                    8,
                    white,
                );
                for &(x, y, row) in &self.aliens {
                    let sprite = if row == 0 {
                        &INVADER_A
                    } else if row < 3 {
                        &INVADER_B
                    } else {
                        &INVADER_C
                    };
                    invader_sprite(frame, x, y, sprite);
                }
                invader_sprite(frame, self.ship, 180, &INVADER_PLAYER);
                frame.rect(0, 380, 640, 2, PALETTE[10]);
                for &(x, y) in &self.shots {
                    frame.rect(x * 2, y * 2, 2, 8, yellow); // bullet height/colour GUESSES
                }
            }
            Activity::Turbo => frame.screen(font, &turbo_ide(), false, false),
            Activity::Setup => frame.screen(font, &bios_summary(), false, false),
            Activity::Shell => {}
        }
        if self.over {
            frame.rect(160, 180, 320, 64, PALETTE[4]);
            frame.text(font, "GAME OVER - Press Enter", 224, 204, white);
        }
    }
}

// Windows 95 UI palette (sprites.json palette[0..16], recovered from 0x10013dc30).
const W95: [[u8; 3]; 16] = [
    [0, 0, 0],
    [128, 0, 0],
    [0, 128, 0],
    [128, 128, 0],
    [0, 0, 128],
    [128, 0, 128],
    [0, 128, 128],
    [192, 192, 192],
    [128, 128, 128],
    [255, 0, 0],
    [0, 255, 0],
    [255, 255, 0],
    [0, 0, 255],
    [255, 0, 255],
    [0, 255, 255],
    [255, 255, 255],
];

/// W95Canvas.raised 0x10013cec0: fill 7, then 1px bevels in the order 7,7 / 0,0 / 15,15 / 8,8
/// (outer black+white, inner grey+dark grey).
fn w95_raised(f: &mut Frame, x: i32, y: i32, w: i32, h: i32) {
    f.rect(x, y, w, h, W95[7]);
    f.rect(x, y + h - 1, w, 1, W95[0]);
    f.rect(x + w - 1, y, 1, h, W95[0]);
    f.rect(x, y, w - 1, 1, W95[15]);
    f.rect(x, y, 1, h - 1, W95[15]);
    f.rect(x + 1, y + h - 2, w - 2, 1, W95[8]);
    f.rect(x + w - 2, y + 1, 1, h - 2, W95[8]);
}
/// W95Canvas.thinSunken 0x10013c9f0: 8 top/left, 15 bottom/right.
fn w95_thin_sunken(f: &mut Frame, x: i32, y: i32, w: i32, h: i32) {
    f.rect(x, y, w, 1, W95[8]);
    f.rect(x, y, 1, h, W95[8]);
    f.rect(x, y + h - 1, w, 1, W95[15]);
    f.rect(x + w - 1, y, 1, h, W95[15]);
}
/// W95Canvas.pressed 0x10013ccd0: fill 7, black frame, 8 inner top/left.
fn w95_pressed(f: &mut Frame, x: i32, y: i32, w: i32, h: i32) {
    f.rect(x, y, w, h, W95[7]);
    f.outline(x, y, w, h, W95[0]);
    f.rect(x + 1, y + 1, w - 2, 1, W95[8]);
    f.rect(x + 1, y + 1, 1, h - 2, W95[8]);
}

/// (label, sprite) for the three icons built in renderScene 0x1000a2e80 / table 0x10018e2b8.
const W95_ICONS: [(&str, &str); 3] = [
    ("My Computer", "myComputer"),
    ("Network Neighborhood", "network"),
    ("Recycle Bin", "recycleBin"),
];
/// Top-level Start menu, startItems tables at 0x1000ae110 (sprite names from the same table).
const W95_START: [(&str, &str); 7] = [
    ("Programs", "startPrograms"),
    ("Documents", "startDocuments"),
    ("Settings", "startSettings"),
    ("Find", "startFind"),
    ("Help", "startHelp"),
    ("Run...", "startRun"),
    ("Shut Down...", "shutDown"),
];

/// Hit rectangles (x, y, w, h) shared with the frontend; derived from the drawing code above.
pub const W95_CLOSE_BOX: (i32, i32, i32, i32) = (40 + 310 - 21, 30 + 5, 16, 14);
pub const GEM_CLOSE_BOX: (i32, i32, i32, i32) = (164, 75, 14, 12);
// GemDeskIcon static array at 0x100187de0: label, drive letter, x, y.
pub const GEM_DESK_ICONS: [(&str, Option<char>, i32, i32); 3] = [
    ("FLOPPY DISK", Some('A'), 8, 28),
    ("FLOPPY DISK", Some('B'), 8, 92),
    ("TRASH", None, 8, 336),
];
/// GemSession.buttonPressed 0x10003cf00 tests the 32x32 artwork and 72x10 label separately.
pub fn gem_desk_icon_at(x: i32, y: i32) -> Option<usize> {
    GEM_DESK_ICONS.iter().position(|&(_, _, ix, iy)| {
        ((ix + 20..ix + 52).contains(&x) && (iy..iy + 32).contains(&y))
            || ((ix..ix + 72).contains(&x) && (iy + 33..iy + 43).contains(&y))
    })
}

// Row strings recovered from gemArtFloppy (0x10004a350) and gemArtTrash
// (0x10004a5c0). Spaces are transparent; dots and hashes are white and black.
fn gem_icon_art(frame: &mut Frame, x: i32, y: i32, floppy: bool) {
    let rows: Vec<&str> = if floppy {
        let mut rows = vec![
            "",
            "  #########################",
            "  #......#............#....#",
            "  #......#.......####.#.....#",
        ];
        rows.extend(std::iter::repeat_n("  #......#.......####.#......#", 6));
        rows.extend([
            "  #......#............#......#",
            "  #......##############......#",
        ]);
        rows.extend(std::iter::repeat_n("  #..........................#", 3));
        rows.push("  #...####################...#");
        rows.extend(std::iter::repeat_n("  #...#..................#...#", 10));
        rows.extend(std::iter::repeat_n("  ###.#..................#...#", 3));
        rows.extend([
            "  #...#..................#...#",
            "  ############################",
        ]);
        rows
    } else {
        let mut rows = vec![
            "",
            "            ########",
            "            #......#",
            "     ######################",
            "     #....................#",
            "     ######################",
            "        ################",
            "        #..............#",
        ];
        rows.extend(std::iter::repeat_n("        #..#...##...#..#", 20));
        rows.extend(["        #..............#", "        ################"]);
        rows
    };
    for (dy, row) in rows.iter().enumerate() {
        for (dx, pixel) in row.bytes().enumerate() {
            match pixel {
                b'#' => frame.pixel(x + dx as i32, y + dy as i32, [0, 0, 0]),
                b'.' => frame.pixel(x + dx as i32, y + dy as i32, [255, 255, 255]),
                _ => {}
            }
        }
    }
}
/// Shut Down row of the Start menu: last 32px row above the taskbar (y 419..451 on 640x480).
pub const W95_SHUTDOWN_MIN_Y: i32 = 480 - 28 - 2 - 32;

pub fn desktop(
    mode: Mode,
    frame: &mut Frame,
    font: &Font,
    menu: bool,
    window: Option<&str>,
    mouse: (i32, i32),
) {
    if mode == Mode::Windows {
        w95_desktop(frame, font, menu, window, mouse);
    } else {
        gem_desktop(frame, font, window, mouse);
    }
}

/// W95Session.renderScene 0x1000a2e80 + drawTaskbar 0x1000a4220: 640x480 canvas, teal (index 6)
/// background, taskbar fill(0,452,640,28,7) with a white top line (row 452, colour 15), Start
/// button raised at (2,456,54,22) (pressed offset +1), flag16 sprite at (5,459), bold "Start"
/// at (23,461), sunken clock well at (573,456,65,22), clock text at x=606,y=461.
fn w95_desktop(
    frame: &mut Frame,
    font: &Font,
    menu: bool,
    window: Option<&str>,
    mouse: (i32, i32),
) {
    let ui = font.face("windows");
    let font = &ui;
    frame.clear(W95[6]);
    for (i, (label, sprite)) in W95_ICONS.iter().enumerate() {
        let y = i as i32 * 75 + 6;
        frame.sprite(font, sprite, 23, y, 1);
        // GUESS: wrap between words at 70px with 11px line spacing, pending original label analysis.
        let mut line = String::new();
        let mut line_y = y + 35;
        for word in label.split_whitespace() {
            let candidate = if line.is_empty() {
                word.to_owned()
            } else {
                format!("{line} {word}")
            };
            if !line.is_empty() && font.text_width(&candidate) > 70 {
                frame.text(
                    font,
                    &line,
                    39 - font.text_width(&line) / 2,
                    line_y,
                    W95[15],
                );
                line_y += 11;
                line.clear();
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        frame.text(
            font,
            &line,
            39 - font.text_width(&line) / 2,
            line_y,
            W95[15],
        );
    }
    if let Some(title) = window {
        w95_window(frame, font, title);
    }
    let bar = 452;
    frame.rect(0, bar, 640, 28, W95[7]);
    frame.rect(0, bar, 640, 1, W95[15]);
    let o = i32::from(menu);
    if menu {
        w95_pressed(frame, 2, bar + 4, 54, 22);
    } else {
        w95_raised(frame, 2, bar + 4, 54, 22);
    }
    frame.sprite(font, "flag16", 5 + o, bar + 7 + o, 1);
    frame.text(font, "Start", 23 + o, bar + 9 + o, W95[0]);
    w95_thin_sunken(frame, 573, bar + 4, 65, 22);
    let t = crate::machine::time_string();
    frame.text(font, &t[..5], 606, bar + 9, W95[0]);
    if menu {
        // openStartMenu 0x10009e7e0: x=2, width 168, height = 6 + 32/normal row + 9/separator,
        // bottom edge at y=bar+2. Items 0..6 are 32px rows, a separator precedes Shut Down.
        let h = 6 + 7 * 32 + 9;
        let y = bar + 2 - h;
        w95_raised(frame, 2, y, 168, h);
        // 21px banner strip (drawMenu fills colour 8 then 4; the "Windows 95" banner sprite built
        // at 0x1000a7160 is not reproduced).
        frame.rect(4, y + 2, 21, h - 4, W95[4]);
        let mut ry = y + 3;
        for (i, (label, sprite)) in W95_START.iter().enumerate() {
            if i == 6 {
                frame.rect(27, ry + 3, 139, 1, W95[8]);
                frame.rect(27, ry + 4, 139, 1, W95[15]);
                ry += 9;
            }
            frame.sprite(font, sprite, 28, ry, 1);
            frame.text(font, label, 68, ry + 10, W95[0]);
            if i < 4 {
                frame.text(font, ">", 158, ry + 10, W95[0]);
            }
            ry += 32;
        }
    }
    frame.sprite(font, "pointer", mouse.0, mouse.1, 1);
}

/// Window chrome from W95Canvas.caption (caption bar height 18, active colour 4) and sunken
/// client area. My Computer is 310x222 (0x1000a08fb); openWindow 0x1000a2028
/// places the first window at (40,30), cascading by 24 for additional windows.
/// GUESS: this single-window approximation uses My Computer's size for every title.
fn w95_window(frame: &mut Frame, font: &Font, title: &str) {
    let (w, h) = (310, 222);
    let (x, y) = (40, 30);
    w95_raised(frame, x, y, w, h);
    frame.rect(x + 3, y + 3, w - 6, 18, W95[4]);
    frame.sprite(font, "myComputer16", x + 5, y + 4, 1);
    frame.text(font, title, x + 24, y + 6, W95[15]);
    w95_raised(frame, x + w - 21, y + 5, 16, 14);
    frame.sprite(font, "glyph_close", x + w - 17, y + 9, 1);
    frame.text(font, "File  Edit  View  Help", x + 8, y + 26, W95[0]);
    frame.rect(x + 4, y + 44, w - 8, h - 48, W95[15]);
    w95_thin_sunken(frame, x + 3, y + 43, w - 6, h - 46);
    let items = [
        ("hardDrive", "(C:)"),
        ("floppy", "3\u{bd} Floppy (A:)"),
        ("controlPanel", "Control Panel"),
        ("printers", "Printers"),
    ];
    for (i, (sprite, label)) in items.iter().enumerate() {
        let ix = x + 20 + i as i32 * 70;
        frame.sprite(font, sprite, ix, y + 60, 1);
        frame.text(font, label, ix - 4, y + 96, W95[0]);
    }
}

/// GemSession.renderScene 0x100042090: 640x400 monochrome canvas. Dither fill (0,20,640,380),
/// menu bar fill(0,0,640,19,15) with titles from x=16, each (len+2)*8 wide, text at y=2
/// (menus from gemMenus 0x100031f40: Desk, File, View, Options), 72x10 icon label boxes
/// (drawIcon 0x10004fb90). Icon origins come from the GemDeskIcon static table.
fn gem_desktop(frame: &mut Frame, font: &Font, window: Option<&str>, mouse: (i32, i32)) {
    let ui = font.face("gem");
    let font = &ui;
    let (white, black) = ([255, 255, 255], [0, 0, 0]);
    frame.clear(white);
    // The dither() primitive exists (0x100033860) but its pattern was not decoded: checkerboard is a GUESS.
    for y in 20..400 {
        for x in 0..640 {
            if (x + y) % 2 == 0 {
                frame.pixel(x, y, black);
            }
        }
    }
    frame.rect(0, 0, 640, 19, white);
    frame.rect(0, 19, 640, 1, black);
    let mut x = 16;
    for title in ["Desk", "File", "View", "Options"] {
        frame.text(font, title, x + 8, 2, black);
        x += (title.len() as i32 + 2) * 8;
    }
    for &(label, drive, x, y) in &GEM_DESK_ICONS {
        gem_icon_art(frame, x + 20, y, drive.is_some());
        if let Some(drive) = drive {
            frame.text(font, &drive.to_string(), x + 32, y + 14, black);
        }
        frame.rect(x, y + 33, 72, 10, white);
        // drawIcon uses the small face at x + (72 - (6 * character count - 1))/2.
        let label_x = x + (72 - (6 * label.len() as i32 - 1)) / 2;
        frame.text(font, label, label_x, y + 35, black);
    }
    if let Some(title) = window {
        let (x, y, w, h) = (160, 72, 440, 280);
        frame.rect(x, y, w, h, white);
        frame.outline(x, y, w, h, black);
        frame.rect(x + 1, y + 1, w - 2, 18, white);
        for ly in (y + 4..y + 16).step_by(2) {
            frame.rect(x + 22, ly, w - 44, 1, black);
        }
        frame.rect(x + w / 2 - 40, y + 2, 80, 14, white);
        frame.text(font, title, x + w / 2 - 36, y + 5, black);
        frame.rect(x + 2, y + 19, w - 4, 1, black);
        frame.outline(x + 4, y + 3, 14, 12, black); // closer box (gemArtCloser sprite not blitted)
    }
    for dy in 0..14 {
        for dx in 0..=(dy / 2) {
            frame.pixel(
                mouse.0 + dx,
                mouse.1 + dy,
                if dx == 0 || dx == dy / 2 {
                    black
                } else {
                    white
                },
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// 80x25 text-mode screens. The original draws all of these through DOSScreen cells (1-based
// col/row, attribute = fg | bg<<8), so they are rebuilt as Screen buffers and rendered with the
// CP437 atlas. Addresses refer to the x86-64 slice of the original binary.
// ---------------------------------------------------------------------------------------------
fn put(s: &mut Screen, col: usize, row: usize, text: &str, fg: u8, bg: u8) {
    s.at(col - 1, row - 1, text, fg, bg);
}
fn fill_row(s: &mut Screen, row: usize, fg: u8, bg: u8) {
    put(s, 1, row, &" ".repeat(80), fg, bg);
}
fn filled(fg: u8, bg: u8) -> Screen {
    let mut s = Screen::new(80, 25);
    s.fg = fg;
    s.bg = bg;
    s.clear();
    s
}

/// cmdLandmark title screen, 0x1000c1d90. Logo rows are the literal cstrings (CP437 0x04 =
/// diamond) written from row 1, magenta (13); the "S y s t e m ..." captions continue rows 8/10.
pub fn landmark_title() -> Screen {
    let d = '\u{2666}';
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
    let mut s = filled(7, 0);
    for (i, l) in logo.iter().enumerate() {
        put(&mut s, 1, i + 1, &l.replace('D', &d.to_string()), 13, 0);
    }
    // Captions continue on the same line as logo rows 8 and 10 (written with write(), not writeln).
    let c8 = logo[7].chars().count();
    put(
        &mut s,
        1 + c8,
        8,
        "   S y s t e m  S p e e d  T e s t  ",
        7,
        0,
    );
    let c10 = logo[9].chars().count();
    put(&mut s, 1 + c10, 10, "          V e r s i o n  6.00", 7, 0);
    let text = [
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
    ];
    for (r, t) in text {
        put(&mut s, 1, r, t, 7, 0);
    }
    put(
        &mut s,
        1,
        25,
        "                  Press a key or a mouse button to continue...                 ",
        0,
        7,
    );
    s
}

/// drawMainScreen, 0x1000c33a0. Fixed geometry (rows, boxes, bar glyphs 0xdb, axes) is from the
/// binary; the numbers shown (CPU/FPU/video scores, type strings) come from timing loops in the
/// original and are GUESSES here. `progress` (0..=1) grows the bars.
pub fn landmark_main(progress: f64) -> Screen {
    let mut s = filled(15, 4);
    put(
        &mut s,
        1,
        1,
        " System Speed Test for FakeDOS '95 Computer                                     ",
        7,
        0,
    );
    put(
        &mut s,
        1,
        2,
        " (c) 1993 by Dr. K. Blume, Germany                                              ",
        7,
        0,
    );
    // Result box: cols 31..76, rows 4..10, CP437 double frame; fg 0xb/0xe chosen by a threshold
    // compare in the original (0xe assumed), bg 0.
    let (frame_fg, frame_bg) = (14, 0);
    put(
        &mut s,
        31,
        4,
        &format!("\u{2554}{}\u{2557}", "\u{2550}".repeat(45)),
        frame_fg,
        frame_bg,
    );
    let inner = [
        (
            5,
            " CPU Type : INTEL Pentium I  ",
            "    This computer performs like a",
        ),
        (6, " CPU Clock: 166 MHz", ""),
        (7, " FPU Type : Built-in", ""),
        (8, " Video    : VGA", "        FLOWER SYSTEMS UNLIMITED"),
        (9, "", "  Contact us right away for more details!"),
    ];
    for (r, left, text) in inner {
        put(&mut s, 1, r, &format!("{left:<30}"), 15, 4);
        put(
            &mut s,
            31,
            r,
            &format!("\u{2551}{text:<45}\u{2551}"),
            frame_fg,
            frame_bg,
        );
    }
    put(&mut s, 1, 10, " Scale    :                   ", 15, 4);
    put(
        &mut s,
        31,
        10,
        &format!("\u{255a}{}\u{255d}", "\u{2550}".repeat(45)),
        frame_fg,
        frame_bg,
    );
    let axis = "        0    1000  2000  3000  4000  5000  6000  7000  8000  9000  10000";
    let rule = format!("        \u{251c}{}\u{2524}", "\u{2500}".repeat(61));
    for (axis_row, label, score) in [(12, "   CPU :", 3400.0), (16, "   FPU :", 2100.0)] {
        put(&mut s, 1, axis_row, axis, 15, 4);
        put(&mut s, 1, axis_row + 1, &rule, 15, 4);
        put(&mut s, 1, axis_row + 2, label, 15, 4);
        let shown = score * progress;
        let n = ((shown / 10000.0) * 60.0) as usize;
        put(&mut s, 9, axis_row + 2, &"\u{2588}".repeat(n), 14, 4);
        put(&mut s, 10 + n, axis_row + 2, &format!("{shown:4.0}"), 15, 4);
    }
    put(&mut s, 1, 20, axis, 15, 4);
    put(&mut s, 1, 21, &rule, 15, 4);
    put(&mut s, 1, 22, " Video :", 15, 4);
    let n = ((900.0 * progress / 10000.0) * 60.0) as usize;
    put(&mut s, 9, 22, &"\u{2588}".repeat(n), 14, 4);
    fill_row(&mut s, 25, 7, 0);
    put(
        &mut s,
        1,
        25,
        "          F3/F4=CPU/FPU Scale  F5/F6=Vid Scale  F9=Retest  F10=Sound  ESC=End",
        7,
        0,
    );
    s
}

/// w95Bluescreen, 0x100096400: fg15/bg1 clear, " Windows " caption (fg1 on bg7) at row 8, then the
/// recovered message lines at rows 10,11,13,14,15,17 (rows from the table at 0x10018dda0).
pub fn bluescreen() -> Screen {
    let mut s = filled(15, 1);
    put(&mut s, 36, 8, " Windows ", 1, 7);
    let lines = [
        (
            10,
            "  A fatal exception 0E has occurred at 0028:C0011E36 in VXD VMM(01) +",
        ),
        (
            11,
            "  00010E36. The current application will be terminated.",
        ),
        (
            13,
            "  *  Press any key to terminate the current application.",
        ),
        (
            14,
            "  *  Press CTRL+ALT+DEL again to restart your computer. You will",
        ),
        (15, "     lose any unsaved information in all applications."),
        (17, "                         Press any key to continue "),
    ];
    for (r, t) in lines {
        put(&mut s, 1, r, t, 15, 1);
    }
    s
}

/// defragRenderCell 0x1000620b0 packs, per cell state 0..=4 (default 7/9/0xfe):
/// glyph 0xfe,0xfe,'X','r','W'; fg 7,1,15,15,15; bg 9,14,1,14,14 (read from the three movabs
/// constants 0x577258fefe / 0xf0f0f0107 / 0xe0e010e09). The state -> meaning mapping below
/// (0 used... 4 writing) follows the legend order at 0x100063190 and is partly a GUESS.
const DEFRAG_CELL: [(char, u8, u8); 5] = [
    ('\u{25a0}', 7, 9),
    ('\u{25a0}', 1, 14),
    ('X', 15, 1),
    ('r', 15, 14),
    ('W', 15, 14),
];

/// cmdDefrag screen, 0x10005fb50 and helpers. Geometry from the calls: top bar row 1 (fg15/bg0,
/// 0x100060b10, "Esc=Stop Defrag " at 0x100148400), bottom bar row 25 (fg12/bg0, "Microsoft
/// Defrag " at 0x100061b90), " Status " frame col 1,row 18, 39x6 (0x100060ec2), " Legend " frame
/// col 41,row 18, 38x6 (0x1000631cb), 0x50c = 1292 clusters (0x10005fc03). Map layout
/// (columns/rows) and progress pacing are GUESSES.
pub fn defrag(ticks: u64) -> Screen {
    let mut s = filled(7, 0);
    fill_row(&mut s, 1, 15, 0);
    put(&mut s, 1, 1, " Optimize", 15, 0);
    put(&mut s, 64, 1, "Esc=Stop Defrag ", 15, 0);
    let total = 1292u64;
    let done = (ticks * 6).min(total);
    for i in 0..(78 * 15) as u64 {
        let (x, y) = (2 + (i % 78) as usize, 3 + (i / 78) as usize);
        let state = if i * total / (78 * 15) < done {
            0
        } else if i % 11 == 0 {
            3
        } else {
            1
        };
        let (g, fg, bg) = DEFRAG_CELL[state];
        put(&mut s, x, y, &g.to_string(), fg, bg);
    }
    frame(&mut s, 1, 18, 39, 6, " Status ");
    let pct = (done * 100 / total) as usize;
    let secs = ticks / 60;
    put(&mut s, 3, 19, &format!("Cluster {done}"), 7, 0);
    put(
        &mut s,
        3,
        20,
        &format!(
            "{}{}",
            "\u{2588}".repeat(pct * 30 / 100),
            "\u{2591}".repeat(30 - pct * 30 / 100)
        ),
        7,
        0,
    );
    put(&mut s, 3, 21, &format!("{pct}%"), 7, 0);
    put(
        &mut s,
        3,
        22,
        &format!(
            "Elapsed Time: {}:{:02}:{:02}",
            secs / 3600,
            secs / 60 % 60,
            secs % 60
        ),
        7,
        0,
    );
    put(&mut s, 3, 23, "Full Optimization", 7, 0);
    frame(&mut s, 41, 18, 38, 6, " Legend ");
    let legend = [
        (19, 1, " - Used"),
        (20, 0, " - Unused"),
        (21, 3, " - Reading"),
        (22, 4, " - Writing"),
        (19, 2, " - Bad"),
        (20, 2, " - Unmovable"),
    ];
    for (i, (r, st, t)) in legend.iter().enumerate() {
        let col = if i < 4 { 43 } else { 62 };
        let (g, fg, bg) = DEFRAG_CELL[*st];
        put(&mut s, col, *r, &g.to_string(), fg, bg);
        put(&mut s, col + 1, *r, t, 7, 0);
    }
    put(&mut s, 43, 23, "Drive C:    1 block = 1 cluster", 7, 0);
    fill_row(&mut s, 25, 12, 0);
    put(&mut s, 1, 25, " Microsoft Defrag ", 12, 0);
    s
}

fn frame(s: &mut Screen, col: usize, row: usize, w: usize, h: usize, title: &str) {
    put(
        s,
        col,
        row,
        &format!("\u{250c}{}\u{2510}", "\u{2500}".repeat(w - 2)),
        7,
        0,
    );
    for r in 1..h - 1 {
        put(
            s,
            col,
            row + r,
            &format!("\u{2502}{}\u{2502}", " ".repeat(w - 2)),
            7,
            0,
        );
    }
    put(
        s,
        col,
        row + h - 1,
        &format!("\u{2514}{}\u{2518}", "\u{2500}".repeat(w - 2)),
        7,
        0,
    );
    put(s, col + (w - title.chars().count()) / 2, row, title, 15, 0);
}

/// cmdPentagon after the password prompt (0x1000c1970): black screen, lines written with
/// writeln. "ACCESS DENIED" replaces the invented DoD banner; the earlier banner text had no
/// support in the binary (strings: "Initializing modem.....", "ATDT 0,0015552318374",
/// "Wait while initializing logon procedure.......", "Connect to US headquarters",
/// "Enter password: ", "Access denied" + "NO CARRIER" pattern at 0x1000c1cb4/0x1000c1cdd).
pub fn pentagon() -> Screen {
    let mut s = filled(7, 0);
    for (i, t) in [
        "Initializing modem.....",
        "ATDT 0,0015552318374",
        "Wait while initializing logon procedure.......",
        "Connect to US headquarters",
        "Enter password: ",
        "Access denied",
        "NO CARRIER",
    ]
    .iter()
    .enumerate()
    {
        put(&mut s, 1, i + 1, t, 7, 0);
    }
    s
}

/// BIOS POST summary table (runBiosPost / bootDOSOnce, cstrings at 0x10014c150..). The original has
/// no "CMOS SETUP UTILITY" menu at all (no such strings; `SETUP` is not a dispatch command, only a
/// config-file comment mentions it), so the previous invented menu was removed and DEL shows this
/// summary instead. What DEL really does in the original is UNVERIFIED.
pub fn bios_summary() -> Screen {
    let mut s = filled(7, 0);
    put(&mut s, 1, 1, "  AWARD Modular BIOS v4.50PG", 7, 0);
    put(
        &mut s,
        1,
        2,
        "  Copyright (C) 1994-95, Award Software, Inc.",
        7,
        0,
    );
    let rows = [
        " CPU-Type      : Pentium                   Base Memory   :      640 K ",
        " Co-Processor  : Installed                 Ext. Memory   :    31744 K ",
        " CPU Clock     : 166 Mhz                   Cache Memory  :      256 K ",
        " Diskette Drive A : 1.44 MB, 3,5in.        Display Type      :  EGA/VGA",
        " Diskette Drive B : None                    Serial Port(s)    :  3F8 2F8",
        " Pri. Master Disk : User Type,  730 MB      Parallel Port(s)  :  3BC    ",
        " Sec. Master Disk : User Type, 2111 MB                                  ",
        " Pri. Slave Disk  : User Type, 1277 MB                                  ",
        " Sec. Slave Disk  : None                                                ",
        "Pipelined Burst Cache SRAM",
    ];
    for (i, r) in rows.iter().enumerate() {
        put(&mut s, 1, 5 + i, r, 7, 0);
    }
    put(&mut s, 1, 24, "Press DEL to enter SETUP", 7, 0);
    put(&mut s, 1, 25, "11/20/95-TRITON-PI-5XTP4-00", 7, 0);
    s
}

/// Turbo Pascal IDE, tpDrawIDE 0x10007c430 / tpDrawMenuBar 0x1000848f0 / tpDrawEditTitleBar
/// 0x100084aa0 / tpDrawStatusBar 0x100083c60. Evidence: row 1 fillRow fg0/bg7 menu bar with menu
/// text via tpPutText(col 2.., fg0, bg7) and hot-letters in fg4; rows 2..24 edit window
/// fg7/bg1 (fillRow(2,7,1)); title "FDOS.PAS" / "NONAME00" in the frame; row 25 status bar
/// fg0/bg7 with fg4 hot keys; welcome string at 0x100148d10. Menu item names, frame glyph
/// placement and the source listing are GUESSES (not decoded).
pub fn turbo_ide() -> Screen {
    let mut s = filled(7, 1);
    fill_row(&mut s, 1, 0, 7);
    let mut col = 2;
    for name in [
        "File", "Edit", "Search", "Run", "Compile", "Debug", "Tools", "Options", "Window", "Help",
    ] {
        let mut chars = name.chars();
        let first = chars.next().unwrap().to_string();
        put(&mut s, col, 1, &first, 4, 7);
        put(&mut s, col + 1, 1, chars.as_str(), 0, 7);
        col += name.len() + 2;
    }
    let (w, h) = (80usize, 23usize);
    put(
        &mut s,
        1,
        2,
        &format!("\u{2554}{}\u{2557}", "\u{2550}".repeat(w - 2)),
        7,
        1,
    );
    for r in 1..h - 1 {
        put(
            &mut s,
            1,
            2 + r,
            &format!("\u{2551}{}\u{2551}", " ".repeat(w - 2)),
            7,
            1,
        );
    }
    put(
        &mut s,
        1,
        2 + h - 1,
        &format!("\u{255a}{}\u{255d}", "\u{2550}".repeat(w - 2)),
        7,
        1,
    );
    put(&mut s, 33, 2, " FDOS.PAS ", 15, 1);
    put(&mut s, 1, 3, "\u{2551}", 7, 1);
    for (i, l) in [
        "program FakeDOS;",
        "",
        "uses Crt;",
        "",
        "begin",
        "  Writeln('May the FAKE be with you!');",
        "  Readln;",
        "end.",
    ]
    .iter()
    .enumerate()
    {
        put(&mut s, 3, 4 + i, l, 14, 1);
    }
    put(
        &mut s,
        3,
        23,
        "Welcome to Turbo Pascal.  Press F10 to activate the menus.",
        7,
        1,
    );
    fill_row(&mut s, 25, 0, 7);
    put(&mut s, 2, 25, "F1", 4, 7);
    put(&mut s, 5, 25, "Help", 0, 7);
    put(&mut s, 11, 25, "F2", 4, 7);
    put(&mut s, 14, 25, "Save", 0, 7);
    put(&mut s, 20, 25, "F3", 4, 7);
    put(&mut s, 23, 25, "Open", 0, 7);
    put(&mut s, 29, 25, "Alt-F9", 4, 7);
    put(&mut s, 36, 25, "Compile", 0, 7);
    put(&mut s, 45, 25, "F9", 4, 7);
    put(&mut s, 48, 25, "Make", 0, 7);
    put(&mut s, 55, 25, "F10", 4, 7);
    put(&mut s, 59, 25, "Menu", 0, 7);
    s
}

#[cfg(test)]
mod tests {
    #[test]
    fn gem_desktop_icon_hit_regions_follow_binary_rectangles() {
        use super::gem_desk_icon_at;
        assert_eq!(gem_desk_icon_at(28, 28), Some(0));
        assert_eq!(gem_desk_icon_at(59, 59), Some(0));
        assert_eq!(gem_desk_icon_at(60, 59), None);
        assert_eq!(gem_desk_icon_at(8, 61), Some(0));
        assert_eq!(gem_desk_icon_at(8, 71), None);
        assert_eq!(gem_desk_icon_at(28, 92), Some(1));
        assert_eq!(gem_desk_icon_at(28, 336), Some(2));
        assert_eq!(gem_desk_icon_at(8, 200), None);
    }

    #[test]
    fn gem_recovered_icon_pixels_preserve_transparency_and_rows() {
        let mut frame = crate::graphics::Frame::new(64, 64);
        frame.clear([12, 34, 56]);
        super::gem_icon_art(&mut frame, 0, 0, true);
        let pixel = |x: usize, y: usize| &frame.pixels[(y * 64 + x) * 4..][..3];
        assert_eq!(pixel(0, 1), &[12, 34, 56]);
        assert_eq!(pixel(2, 1), &[0, 0, 0]);
        assert_eq!(pixel(3, 2), &[255, 255, 255]);
        assert_eq!(pixel(2, 30), &[0, 0, 0]);
    }
    use super::*;
    #[test]
    fn invaders_wave_and_single_shot_match_binary() {
        let mut game = Activities::new();
        assert_eq!(game.aliens.len(), 55);
        assert_eq!(game.aliens[0], (24, 32, 0));
        assert_eq!(game.aliens[54], (184, 88, 4));
        assert_eq!(game.ship, 153);
        game.key(Activity::Invaders, Key::Space);
        game.key(Activity::Invaders, Key::Space);
        assert_eq!(game.shots, [(160, 176)]);
        game.shots[0] = (24, 37);
        game.tick(Activity::Invaders);
        assert_eq!(game.score, 30);
        assert_eq!(game.aliens.len(), 54);
    }
    #[test]
    fn faketris_line_score_uses_level_before_clear() {
        let mut game = Activities::new();
        game.lines = 9;
        game.piece = 1;
        game.px = 3;
        game.py = 18;
        for y in 18..20 {
            for x in 0..10 {
                if x != 4 && x != 5 {
                    game.blocks[y * 10 + x] = 1;
                }
            }
        }
        game.drop();
        assert_eq!(game.score, 300);
        assert_eq!(game.lines, 11);
        assert!(game.blocks.iter().all(|&cell| cell == 0));
    }
    #[test]
    fn faketris_stats_show_left_aligned_values() {
        let mut game = Activities::new();
        game.score = 123;
        game.lines = 21;
        let s = game.tetris_screen();
        let value = |r| row(&s, r).chars().skip(54).take(10).collect::<String>();
        assert_eq!(value(4), "123       ");
        assert_eq!(value(7), "3         ");
        assert_eq!(value(10), "21        ");
    }
    #[test]
    fn saver_moves_on_original_interval_and_any_key_exits() {
        let mut game = Activities::new();
        let mut screen = Screen::new(80, 25);
        screen.at(10, 10, "KEEP", 3, 0);
        game.start_saver(&screen);
        game.tick(Activity::Saver);
        game.tick(Activity::Saver);
        assert_eq!(game.trail[0], (1, 1));
        game.tick(Activity::Saver);
        assert_eq!(game.trail[0], (2, 2));
        let s = game.saver_screen.as_ref().unwrap();
        assert_eq!((s.cells[81].ch, s.cells[81].fg), ('O', 15));
        assert_eq!(s.cells[0].ch, 'o');
        assert_eq!(screen.cells[0].ch, ' ');
        assert!(game.key(Activity::Saver, Key::Other));
    }
    #[test]
    fn invaders_player_shot_expires_at_original_boundary() {
        let mut game = Activities::new();
        game.shots.push((0, 21));
        game.tick(Activity::Invaders);
        assert_eq!(game.shots, [(0, 16)]);
        game.tick(Activity::Invaders);
        assert!(game.shots.is_empty());
    }
    #[test]
    fn invaders_cleared_wave_starts_new_formation() {
        let mut game = Activities::new();
        game.aliens.clear();
        game.shots.push((0, 100));
        game.score = 100;
        game.tick(Activity::Invaders);
        assert!(!game.over);
        assert_eq!(game.aliens.len(), 55);
        assert_eq!(game.aliens[0], (24, 32, 0));
        assert_eq!(game.aliens[54], (184, 88, 4));
        assert!(game.shots.is_empty());
        assert_eq!(game.score, 100);
        assert_eq!(game.inv_step_interval, 26);
    }
    #[test]
    fn invaders_held_movement_and_formation_boundaries() {
        let mut game = Activities::new();
        game.key(Activity::Invaders, Key::Left);
        game.tick(Activity::Invaders);
        assert_eq!(game.ship, 150);
        game.key(Activity::Invaders, Key::Right);
        game.tick(Activity::Invaders);
        assert_eq!(game.ship, 150);
        game.key_up(Key::Left);
        game.tick(Activity::Invaders);
        assert_eq!(game.ship, 153);
        game.clear_held_keys();
        game.ship = 8;
        game.key(Activity::Invaders, Key::Left);
        game.tick(Activity::Invaders);
        assert_eq!(game.ship, 8);
        game.aliens = vec![(296, 32, 0)];
        game.inv_step_timer = 29;
        game.tick(Activity::Invaders);
        assert_eq!(game.aliens[0], (296, 38, 0));
        assert_eq!(game.inv_direction, -1);
    }
    fn row(s: &Screen, r: usize) -> String {
        s.cells[(r - 1) * s.cols..r * s.cols]
            .iter()
            .map(|c| c.ch)
            .collect()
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
    fn landmark_main_matches_fixed_geometry() {
        let s = landmark_main(1.0);
        assert!(row(&s, 1).starts_with(" System Speed Test for FakeDOS '95 Computer"));
        assert_eq!(s.cells[3 * 80 + 30].ch, '\u{2554}');
        assert!(row(&s, 20).contains("10000"));
        assert!(row(&s, 25).contains("F3/F4=CPU/FPU Scale"));
        assert_eq!(s.cells[0].bg, 0);
        assert_eq!(s.cells[5 * 80].bg, 4);
    }
    #[test]
    fn bluescreen_uses_recovered_text() {
        let s = bluescreen();
        assert!(row(&s, 10).contains("0028:C0011E36 in VXD VMM(01) +"));
        assert!(row(&s, 11).contains("00010E36."));
        assert_eq!(s.cells[0].bg, 1);
    }
    #[test]
    fn pentagon_ends_with_original_lines() {
        let s = pentagon();
        assert_eq!(row(&s, 2).trim(), "ATDT 0,0015552318374");
    }
}
