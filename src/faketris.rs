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
    bot: Option<Bot>,
    /// Ticks at the game over screen before leaving, and since the last key.
    patience: Option<u64>,
    idle: u64,
    pub(crate) finished: bool,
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
            bot: None,
            patience: None,
            idle: 0,
            finished: false,
            sounds: Vec::new(),
        };
        game.piece = game.random_piece();
        game.next = game.random_piece();
        game
    }
    /// `auto` lets cmdFaketris play by itself; `idle` is the game over timeout
    /// (seconds) of a player's game with autorun on.
    pub(crate) fn set_unattended(&mut self, auto: bool, idle: Option<u64>, warp: u8) {
        self.bot = auto.then(Bot::default);
        // 0x10006ed99: the bot's game over stays for mydelay(2000); a player's for max(5, AutoTypeStart) s (0x10006d866).
        self.patience = if auto {
            Some(crate::machine::scaled_delay(2000, warp).as_millis() as u64 / TICK_MS)
        } else {
            idle.map(|secs| secs.saturating_mul(1000) / TICK_MS)
        };
    }
    // xorshift stands in for Swift's system generator.
    fn random(&mut self, n: u64) -> u64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        self.seed % n
    }
    fn random_piece(&mut self) -> usize {
        self.random(7) as usize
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
        if let Some(bot) = &mut self.bot {
            bot.target = None;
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
        self.idle += 1;
        if self.over {
            self.finished = self.patience.is_some_and(|limit| self.idle > limit);
            // The bot's two seconds start at the end of the game.
            return;
        }
        if self.paused {
            return;
        }
        self.bot_step();
        if self.over {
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
    /// One pass of the bot, 0x10006da78..0x10006e5c3.
    fn bot_step(&mut self) {
        let Some(mut bot) = self.bot.take() else {
            return;
        };
        bot.ticks += 1;
        let (rotation, column) = match bot.target {
            Some(target) => target,
            None => {
                // After 45 s it stops trying, so that the game ends.
                let target = if bot.ticks * TICK_MS > 45_000 {
                    (self.rotation, 3 + self.random(3) as i32)
                } else {
                    self.plan()
                };
                bot.target = Some(target);
                bot.wait_rows = 1 + self.random(4) as i32;
                bot.aligned_y = None;
                target
            }
        };
        let since = (bot.ticks - bot.moved) * TICK_MS;
        if rotation != self.rotation {
            if since >= 280 {
                let before = self.rotation;
                self.turn();
                bot.moved = bot.ticks;
                if self.rotation == before {
                    bot.target = Some((before, column));
                }
            }
        } else if column != self.x {
            if since >= 120 {
                let x = self.x + if self.x < column { 1 } else { -1 };
                if self.fits(x, self.y, self.rotation) {
                    self.x = x;
                } else {
                    bot.target = Some((rotation, self.x));
                }
                bot.moved = bot.ticks;
            }
        } else if self.y - *bot.aligned_y.get_or_insert(self.y) >= bot.wait_rows {
            self.hard_drop();
        }
        self.bot = Some(bot);
    }
    /// faketrisPlanBestMove 0x100072c80 with a mistake chance of 0.6.
    fn plan(&mut self) -> (usize, i32) {
        let mut moves = Vec::new();
        for rotation in 0..4 {
            for x in -2..=10 {
                if !self.fits(x, 0, rotation) {
                    continue;
                }
                let mut y = 0;
                while self.fits(x, y + 1, rotation) {
                    y += 1;
                }
                let mut blocks = self.blocks;
                for (dx, dy) in SHAPES[self.piece][rotation] {
                    blocks[((y + dy) * 10 + x + dx) as usize] = 1;
                }
                moves.push((evaluate(&blocks), (rotation, x)));
            }
        }
        if moves.is_empty() {
            return (self.rotation, self.x);
        }
        moves.sort_by(|a, b| b.0.total_cmp(&a.0));
        let n = moves.len() as u64;
        // A mistake is a random choice outside the best two fifths.
        let pick = if n >= 2 && self.random(10) < 6 {
            let skip = if n < 3 { 1 } else { 2 * n / 5 };
            skip + self.random(n - skip)
        } else {
            0
        };
        moves[pick as usize].1
    }
    /// Up: the previous rotation state, trying the kick table.
    fn turn(&mut self) {
        let rotation = (self.rotation + 3) % 4;
        for dx in [0, -1, 1, -2, 2] {
            if self.fits(self.x + dx, self.y, rotation) {
                self.x += dx;
                self.rotation = rotation;
                break;
            }
        }
    }
    /// Two points per row (0x10006ec98).
    fn hard_drop(&mut self) {
        while self.fits(self.x, self.y + 1, self.rotation) {
            self.y += 1;
            self.score += 2;
        }
        self.since_fall = None;
    }
    /// Returns true when the game exits to DOS.
    pub fn key(&mut self, key: Key) -> bool {
        self.idle = 0;
        // While the bot plays any key leaves (0x10006d5a3).
        if self.bot.is_some() || matches!(key, Key::Escape | Key::Char('q')) {
            return true;
        }
        if self.over {
            if matches!(key, Key::Char('y') | Key::Space | Key::Enter) {
                let sounds = std::mem::take(&mut self.sounds);
                let patience = self.patience;
                *self = Self::new(self.seed);
                self.sounds = sounds;
                self.patience = patience;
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
            Key::Up => self.turn(),
            // Soft drop scores one point per row and never locks (0x10006eb24).
            Key::Down if self.fits(self.x, self.y + 1, self.rotation) => {
                self.y += 1;
                self.score += 1;
            }
            // Hard drop scores two per row (0x10006ec98).
            Key::Space => self.hard_drop(),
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

/// Where the bot wants the current piece.
#[derive(Default)]
struct Bot {
    target: Option<(usize, i32)>,
    ticks: u64,
    /// `ticks` at the last turn or sideways step.
    moved: u64,
    /// Once in place it lets the piece fall this many rows, then drops it.
    wait_rows: i32,
    aligned_y: Option<i32>,
}

/// faketrisEvaluate 0x100072780: aggregate height, full rows, holes, bumpiness.
fn evaluate(blocks: &[u8; 200]) -> f64 {
    let mut heights = [0i32; 10];
    let mut holes = 0;
    for x in 0..10 {
        for y in 0..20 {
            if blocks[y * 10 + x] != 0 {
                if heights[x] == 0 {
                    heights[x] = 20 - y as i32;
                }
            } else if heights[x] != 0 {
                holes += 1;
            }
        }
    }
    let height: i32 = heights.iter().sum();
    let bumps: i32 = heights.windows(2).map(|w| (w[0] - w[1]).abs()).sum();
    let full = blocks.chunks(10).filter(|r| !r.contains(&0)).count();
    -0.510066 * f64::from(height) + 0.760666 * full as f64
        - 0.35663 * f64::from(holes)
        - 0.184483 * f64::from(bumps)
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
    fn bot_plays_loses_and_leaves() {
        let mut g = Faketris::new(7);
        g.set_unattended(true, None, 5);
        let mut ticks = 0;
        while !g.over {
            g.tick();
            ticks += 1;
            assert!(ticks < 20_000);
        }
        assert!(g.score > 0);
        assert!((0..100).any(|_| {
            g.tick();
            g.finished
        }));
        let mut g = Faketris::new(7);
        g.set_unattended(true, None, 5);
        assert!(g.key(Key::Left));
    }
    #[test]
    fn evaluation_prefers_a_flat_full_row() {
        let mut flat = [0; 200];
        flat[190..].fill(1);
        let mut tower = [0; 200];
        for y in 10..20 {
            tower[y * 10] = 1;
        }
        assert!(evaluate(&flat) > evaluate(&tower));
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
