//! Faketris, reconstructed from cmdFaketris 0x10006d050 and its faketris* helpers.
use crate::{activities::Key, screen::Screen};

/// faketrisShapes 0x10006f030: four explicit rotation states per type, in the
/// order I, O, T, S, Z, J, L (static tuple arrays from 0x10018a800).
const SHAPES: [[[(i32, i32); 4]; 4]; 7] = [
    [
        [(0, 1), (1, 1), (2, 1), (3, 1)],
        [(2, 0), (2, 1), (2, 2), (2, 3)],
        [(0, 2), (1, 2), (2, 2), (3, 2)],
        [(1, 0), (1, 1), (1, 2), (1, 3)],
    ],
    [[(1, 0), (2, 0), (1, 1), (2, 1)]; 4],
    [
        [(1, 0), (0, 1), (1, 1), (2, 1)],
        [(1, 0), (1, 1), (2, 1), (1, 2)],
        [(0, 1), (1, 1), (2, 1), (1, 2)],
        [(1, 0), (0, 1), (1, 1), (1, 2)],
    ],
    [
        [(1, 0), (2, 0), (0, 1), (1, 1)],
        [(1, 0), (1, 1), (2, 1), (2, 2)],
        [(1, 1), (2, 1), (0, 2), (1, 2)],
        [(0, 0), (0, 1), (1, 1), (1, 2)],
    ],
    [
        [(0, 0), (1, 0), (1, 1), (2, 1)],
        [(2, 0), (1, 1), (2, 1), (1, 2)],
        [(0, 1), (1, 1), (1, 2), (2, 2)],
        [(1, 0), (0, 1), (1, 1), (0, 2)],
    ],
    [
        [(0, 0), (0, 1), (1, 1), (2, 1)],
        [(1, 0), (2, 0), (1, 1), (1, 2)],
        [(0, 1), (1, 1), (2, 1), (2, 2)],
        [(1, 0), (1, 1), (0, 2), (1, 2)],
    ],
    [
        [(2, 0), (0, 1), (1, 1), (2, 1)],
        [(1, 0), (1, 1), (1, 2), (2, 2)],
        [(0, 1), (1, 1), (2, 1), (0, 2)],
        [(0, 0), (1, 0), (1, 1), (1, 2)],
    ],
];
/// faketrisColors 0x10006f680.
const COLORS: [u8; 7] = [11, 14, 13, 10, 12, 9, 6];
/// The main loop sleeps mydelay(16); one frontend tick is taken as 16 ms.
const TICK_MS: u64 = 16;

pub struct Faketris {
    pub(crate) blocks: [u8; 200],
    pub(crate) piece: usize,
    pub(crate) next: usize,
    pub(crate) rotation: usize,
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) score: u32,
    pub(crate) lines: u32,
    pub(crate) over: bool,
    paused: bool,
    /// Ticks since the last fall; `None` after a hard drop, which back-dates the
    /// fall timer to 1970 so the piece locks on the next iteration.
    since_fall: Option<u64>,
    seed: u64,
    /// (frequency, milliseconds) for DOSSound.tone, drained by the frontend.
    pub(crate) sounds: Vec<(f32, u64)>,
}

impl Faketris {
    pub fn new(seed: u64) -> Self {
        let mut game = Self {
            blocks: [0; 200],
            piece: 0,
            next: 0,
            rotation: 0,
            x: 3,
            y: 0,
            score: 0,
            lines: 0,
            over: false,
            paused: false,
            since_fall: Some(0),
            seed: seed | 1,
            sounds: Vec::new(),
        };
        game.piece = game.random_piece();
        game.next = game.random_piece();
        game
    }
    // xorshift stands in for Swift's system generator.
    fn random_piece(&mut self) -> usize {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed % 7) as usize
    }
    pub(crate) fn level(&self) -> u32 {
        self.lines / 10 + 1
    }
    fn fits(&self, x: i32, y: i32, rotation: usize) -> bool {
        SHAPES[self.piece][rotation].iter().all(|&(dx, dy)| {
            let (x, y) = (x + dx, y + dy);
            (0..10).contains(&x)
                && (0..20).contains(&y)
                && self.blocks[y as usize * 10 + x as usize] == 0
        })
    }
    pub(crate) fn lock(&mut self) {
        for (dx, dy) in SHAPES[self.piece][self.rotation] {
            let (x, y) = (self.x + dx, self.y + dy);
            if (0..10).contains(&x) && (0..20).contains(&y) {
                self.blocks[y as usize * 10 + x as usize] = self.piece as u8 + 1;
            }
        }
        let mut kept = [0; 200];
        let mut row = 20;
        for r in self.blocks.chunks(10).rev().filter(|r| r.contains(&0)) {
            row -= 1;
            kept[row * 10..row * 10 + 10].copy_from_slice(r);
        }
        self.blocks = kept;
        if row > 0 {
            let level = self.level();
            self.lines += row as u32;
            // faketrisLineScore 0x100073210 uses the level before the clear.
            self.score += [100, 300, 500, 800][row.min(4) - 1] * level;
            self.sounds.push(if self.level() == level {
                (1200.0, 80)
            } else {
                (1600.0, 120)
            });
        }
        self.piece = self.next;
        self.next = self.random_piece();
        (self.x, self.y, self.rotation) = (3, 0, 0);
        if !self.fits(3, 0, 0) {
            self.over = true;
            self.sounds.push((200.0, 700));
        }
    }
    pub fn tick(&mut self) {
        if self.over || self.paused {
            return;
        }
        // 0x10006d6f0: max(100, 800 - (level - 1) * 60) milliseconds.
        let gravity = 800u64
            .saturating_sub(60 * u64::from(self.level() - 1))
            .max(100);
        let elapsed = self.since_fall.map(|t| t + 1);
        self.since_fall = elapsed;
        if elapsed.is_some_and(|t| t * TICK_MS < gravity) {
            return;
        }
        if self.fits(self.x, self.y + 1, self.rotation) {
            self.y += 1;
        } else {
            self.lock();
        }
        self.since_fall = Some(0);
    }
    /// Returns true when the game exits to DOS.
    pub fn key(&mut self, key: Key) -> bool {
        if matches!(key, Key::Escape | Key::Char('q')) {
            return true;
        }
        if self.over {
            if matches!(key, Key::Char('y') | Key::Space | Key::Enter) {
                let sounds = std::mem::take(&mut self.sounds);
                *self = Self::new(self.seed);
                self.sounds = sounds;
            }
            return false;
        }
        if matches!(key, Key::Char('p')) {
            self.paused = !self.paused;
        }
        if self.paused {
            return false;
        }
        match key {
            Key::Left if self.fits(self.x - 1, self.y, self.rotation) => self.x -= 1,
            Key::Right if self.fits(self.x + 1, self.y, self.rotation) => self.x += 1,
            // Up turns to the previous rotation state (0x10006e9dd), trying
            // the kick table at 0x10018a798: -1, +1, -2, +2.
            Key::Up => {
                let rotation = (self.rotation + 3) % 4;
                for dx in [0, -1, 1, -2, 2] {
                    if self.fits(self.x + dx, self.y, rotation) {
                        self.x += dx;
                        self.rotation = rotation;
                        break;
                    }
                }
            }
            // Soft drop scores one point per row and never locks (0x10006eb24).
            Key::Down if self.fits(self.x, self.y + 1, self.rotation) => {
                self.y += 1;
                self.score += 1;
            }
            // Hard drop scores two per row (0x10006ec98).
            Key::Space => {
                while self.fits(self.x, self.y + 1, self.rotation) {
                    self.y += 1;
                    self.score += 2;
                }
                self.since_fall = None;
            }
            _ => {}
        }
        false
    }
    /// faketrisDrawChrome 0x10006f8e0 / DrawPlayfield 0x100070ce0 / DrawPiece
    /// 0x1000713d0 / DrawStats 0x100070370 / DrawNext 0x100070640 / overlays
    /// 0x100071280 and 0x100071710. Coordinates are 1-based text cells.
    pub fn screen(&self) -> Screen {
        let mut s = Screen::new(80, 25);
        s.cursor = false;
        let mut put = |col: usize, row: usize, text: &str, fg: u8, bg: u8| {
            s.at(col - 1, row - 1, text, fg, bg);
        };
        put(34, 1, "F A K E   T E T R I S", 14, 0);
        let bar = "\u{2550}".repeat(20);
        put(30, 2, &format!("\u{2554}{bar}\u{2557}"), 7, 0);
        for r in 3..23 {
            put(30, r, "\u{2551}", 7, 0);
            put(51, r, "\u{2551}", 7, 0);
        }
        put(30, 23, &format!("\u{255a}{bar}\u{255d}"), 7, 0);
        const BLOCK: &str = "\u{2588}\u{2588}";
        for (i, &c) in self.blocks.iter().enumerate() {
            if c > 0 {
                put(
                    31 + i % 10 * 2,
                    3 + i / 10,
                    BLOCK,
                    COLORS[c as usize - 1],
                    0,
                );
            }
        }
        if !self.over {
            for (dx, dy) in SHAPES[self.piece][self.rotation] {
                let (x, y) = (self.x + dx, self.y + dy);
                if (0..10).contains(&x) && (0..20).contains(&y) {
                    let (col, row) = (31 + x as usize * 2, 3 + y as usize);
                    put(col, row, BLOCK, COLORS[self.piece], 0);
                }
            }
        }
        for (label, row, value) in [
            ("SCORE", 3, self.score),
            ("LEVEL", 6, self.level()),
            ("LINES", 9, self.lines),
        ] {
            put(55, row, label, 7, 0);
            put(55, row + 1, &format!("{value:<10}"), 15, 0);
        }
        put(55, 12, "NEXT", 7, 0);
        let line = "\u{2500}".repeat(10);
        put(55, 13, &format!("\u{250c}{line}\u{2510}"), 7, 0);
        for r in 14..18 {
            put(55, r, "\u{2502}", 7, 0);
            put(66, r, "\u{2502}", 7, 0);
        }
        put(55, 18, &format!("\u{2514}{line}\u{2518}"), 7, 0);
        for (dx, dy) in SHAPES[self.next][0] {
            let (col, row) = (57 + dx as usize * 2, 14 + dy as usize);
            put(col, row, BLOCK, COLORS[self.next], 0);
        }
        for (r, t) in [
            (20, "LEFT/RIGHT Move"),
            (21, "DOWN       Soft drop"),
            (22, "UP         Rotate"),
            (23, "SPACE      Hard drop"),
            (24, "P pause  Q quit"),
        ] {
            put(55, r, t, 8, 0);
        }
        if self.over {
            let blank = " ".repeat(20);
            let score = format!(" Score: {:<7}     ", self.score);
            for (row, text) in [
                &blank,
                "     GAME OVER      ",
                &blank,
                &score,
                &blank,
                " Y = Play again     ",
                " Q = Quit           ",
                &blank,
            ]
            .into_iter()
            .enumerate()
            {
                put(31, 10 + row, text, 15, 4);
            }
        } else if self.paused {
            put(35, 12, "   PAUSED   ", 15, 4);
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(s: &Screen, r: usize) -> String {
        s.cells[(r - 1) * s.cols..r * s.cols]
            .iter()
            .map(|c| c.ch)
            .collect()
    }
    fn game(piece: usize) -> Faketris {
        let mut g = Faketris::new(1);
        g.piece = piece;
        g
    }
    #[test]
    fn line_score_uses_level_before_clear_and_level_up_tone() {
        let mut g = game(1);
        g.lines = 9;
        g.y = 18;
        for i in (180..200).filter(|i| !matches!(i % 10, 4 | 5)) {
            g.blocks[i] = 1;
        }
        g.lock();
        assert_eq!((g.score, g.lines, g.level()), (300, 11, 2));
        assert!(g.blocks.iter().all(|&c| c == 0));
        assert_eq!(g.sounds, [(1600.0, 120)]);
    }
    #[test]
    fn drops_score_per_row_and_hard_drop_locks_on_next_tick() {
        let mut g = game(1);
        g.key(Key::Down);
        assert_eq!((g.y, g.score), (1, 1));
        g.key(Key::Space);
        assert_eq!((g.y, g.score), (18, 35));
        assert_eq!(g.blocks[184], 0);
        g.tick();
        assert_eq!((g.blocks[184], g.y), (2, 0));
    }
    #[test]
    fn gravity_follows_level_delay() {
        let mut g = game(2);
        for _ in 0..49 {
            g.tick();
        }
        assert_eq!(g.y, 0);
        g.tick();
        assert_eq!(g.y, 1);
        g.lines = 200;
        for _ in 0..7 {
            g.tick();
        }
        assert_eq!(g.y, 2);
    }
    #[test]
    fn up_rotates_to_previous_state_and_kicks() {
        let mut g = game(2);
        g.key(Key::Up);
        assert_eq!(g.rotation, 3);
        // Vertical I against the right wall needs a two-column kick.
        let mut g = game(0);
        (g.rotation, g.x, g.y) = (1, 7, 5);
        g.key(Key::Up);
        assert_eq!((g.rotation, g.x), (0, 6));
    }
    #[test]
    fn pause_game_over_and_replay_keys() {
        let mut g = game(2);
        g.key(Key::Char('p'));
        g.key(Key::Left);
        assert_eq!(g.x, 3);
        assert!(row(&g.screen(), 12).contains("PAUSED"));
        g.key(Key::Char('p'));
        g.over = true;
        g.score = 42;
        assert!(row(&g.screen(), 11).contains("GAME OVER"));
        assert!(row(&g.screen(), 13).contains(" Score: 42     "));
        assert!(!g.key(Key::Left));
        assert!(!g.key(Key::Char('y')));
        assert_eq!((g.over, g.score), (false, 0));
        assert!(g.key(Key::Char('q')));
    }
    #[test]
    fn stats_and_next_piece_positions() {
        let mut g = game(2);
        (g.score, g.lines, g.next) = (123, 21, 0);
        let s = g.screen();
        let value = |r| row(&s, r).chars().skip(54).take(10).collect::<String>();
        assert_eq!(value(4), "123       ");
        assert_eq!(value(7), "3         ");
        assert_eq!(value(10), "21        ");
        let cell = &s.cells[14 * s.cols + 56];
        assert_eq!((cell.ch, cell.fg), ('\u{2588}', 11));
    }
}
