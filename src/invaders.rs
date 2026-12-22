//! Fake Invaders, reconstructed from runFaInvaders 0x100064260 and its inv*
//! helpers. Geometry is in the original 320x200 pixel mode; drawing doubles it.
use crate::{
    activities::Key,
    graphics::{Font, Frame},
    screen::PALETTE,
};

// Sprites: hex digits are palette indices, '.' is transparent. Static arrays at
// 0x10018a538/a4b0 (A), a428/a3a0 (B), a318/a290 (C), a148 (ship), a1f0 (UFO).
type Sprite<const H: usize> = [&'static str; H];
#[rustfmt::skip]
const ALIENS: [[Sprite<8>; 2]; 3] = [
    [
        ["....bbbb....", "..bbbbbbbb..", ".bb0bbbb0bb.", ".bbbbbbbbbb.",
         "...b.bb.b...", "..b..bb..b..", ".b..b..b..b.", "............"],
        ["....bbbb....", "..bbbbbbbb..", ".bb0bbbb0bb.", ".bbbbbbbbbb.",
         "...bb..bb...", "..b......b..", "...b....b...", "............"],
    ],
    [
        ["...a....a...", "....a..a....", "...aaaaaa...", "..aa0aa0aa..",
         ".aaaaaaaaaa.", ".a.aaaaaa.a.", ".a.a....a.a.", "....aaaa...."],
        ["...a....a...", "a...a..a...a", "a..aaaaaa..a", "aaaa0aa0aaaa",
         "aaaaaaaaaaaa", ".aaaaaaaaaa.", "..a......a..", ".a........a."],
    ],
    [
        ["....eeee....", "...eeeeee...", "..ee0ee0ee..", "..eeeeeeee..",
         "...e....e...", "..e.e..e.e..", ".e........e.", "............"],
        ["....eeee....", "...eeeeee...", "..ee0ee0ee..", "..eeeeeeee..",
         "...ee..ee...", "..ee....ee..", "....e..e....", "............"],
    ],
];
#[rustfmt::skip]
const SHIP: Sprite<8> = [
    "......aa......", "......aa......", "...aaaaaaaa...", "..aaaaaaaaaa..",
    ".aaaaaaaaaaaa.", ".aaaaaaaaaaaa.", ".aaaaaaaaaaaa.", ".aaaaaaaaaaaa.",
];
#[rustfmt::skip]
const UFO: Sprite<7> = [
    ".....44444......", "...444444444....", ".4444e4e4e4444..", "444444444444444.",
    ".4.4.4.4.4.4.4..", "................", "................",
];
/// invInitWave tables: sprite type (0x10018a638) and score (0x10018a688) by row.
const ROW_TYPE: [usize; 5] = [0, 1, 1, 2, 2];
const ROW_SCORE: [u32; 5] = [30, 20, 20, 10, 10];
/// invUpdateUFO 0x10018a5f0.
const UFO_SCORE: [u32; 4] = [50, 100, 150, 300];
/// Frontend ticks (about 16 ms) per 1/30 s game step (0x10015d7f0).
const TICKS_PER_STEP: u64 = 2;
/// Ticks per 80 ms phase of the hit flash.
const FLASH_PHASE: u32 = 5;

#[derive(Clone, Copy)]
pub(crate) struct Alien {
    pub(crate) x: i32,
    pub(crate) y: i32,
    col: usize,
    row: usize,
    alive: bool,
}
#[derive(Clone, Copy)]
pub(crate) struct Ufo {
    pub(crate) x: i32,
    dx: i32,
    pub(crate) score: u32,
}
struct Star {
    x: i32,
    y: i32,
    color: u8,
    twinkle: bool,
    phase: u64,
    period: u64,
}
/// 22x16 destructible bitmap; true is solid.
pub(crate) struct Bunker {
    x: i32,
    pub(crate) solid: [bool; 22 * 16],
}
/// invBunkerShape 0x10006aac0: bevelled top, arch cut from the bottom.
fn bunker(x: i32) -> Bunker {
    let mut solid = [false; 22 * 16];
    for (i, cell) in solid.iter_mut().enumerate() {
        let (cx, cy) = (i % 22, i / 22);
        *cell = match cy {
            0..=2 => cx >= 3 - cy && cx < 19 + cy,
            3..=10 => true,
            _ => !(6..16).contains(&cx),
        };
    }
    Bunker { x, solid }
}
const BUNKER_Y: i32 = 152;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Phase {
    Title,
    Play,
    Over,
}

pub struct Invaders {
    pub(crate) phase: Phase,
    paused: bool,
    ticks: u64,
    frame: u64,
    stars: Vec<Star>,
    pub(crate) aliens: Vec<Alien>,
    direction: i32,
    step_timer: u32,
    pub(crate) step_interval: u32,
    animation: usize,
    pub(crate) ship: i32,
    pub(crate) lives: u32,
    left: bool,
    right: bool,
    /// Player bullets and alien bullets, as top pixel positions.
    pub(crate) shots: Vec<(i32, i32)>,
    pub(crate) bombs: Vec<(i32, i32)>,
    pub(crate) ufo: Option<Ufo>,
    next_ufo: u64,
    popup: (u32, u64),
    pub(crate) bunkers: Vec<Bunker>,
    pub(crate) score: u32,
    pub(crate) wave: u32,
    /// Remaining ticks of the blocking three-colour player-hit flash.
    flash: u32,
    seed: u64,
    /// (frequency, milliseconds) for DOSSound.tone, drained by the frontend.
    pub(crate) sounds: Vec<(f32, u64)>,
}

impl Invaders {
    pub fn new(seed: u64) -> Self {
        let mut game = Self {
            phase: Phase::Title,
            paused: false,
            ticks: 0,
            frame: 0,
            stars: Vec::new(),
            aliens: Vec::new(),
            direction: 1,
            step_timer: 0,
            step_interval: 30,
            animation: 0,
            ship: 153,
            lives: 3,
            left: false,
            right: false,
            shots: Vec::new(),
            bombs: Vec::new(),
            ufo: None,
            next_ufo: 0,
            popup: (0, 0),
            bunkers: [71, 123, 175, 227].map(bunker).into(),
            score: 0,
            wave: 0,
            flash: 0,
            seed: seed | 1,
            sounds: Vec::new(),
        };
        // invTitleSequence 0x100064600: 80 random stars.
        game.stars = (0..80)
            .map(|_| Star {
                x: game.below(320) as i32,
                y: game.below(200) as i32,
                color: [7, 8, 11, 12, 15][game.below(5) as usize],
                twinkle: game.below(3) == 0,
                phase: game.below(120),
                period: 60 + game.below(81),
            })
            .collect();
        game.init_wave();
        game
    }
    // xorshift stands in for Swift's system generator.
    fn below(&mut self, n: u64) -> u64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        self.seed % n
    }
    /// invInitWave 0x10006bb10. Lives, bunkers and ship position carry over.
    fn init_wave(&mut self) {
        self.aliens = (0..5)
            .flat_map(|row| {
                (0..11).map(move |col| Alien {
                    x: 24 + col as i32 * 16,
                    y: 32 + row as i32 * 14,
                    col,
                    row,
                    alive: true,
                })
            })
            .collect();
        self.direction = 1;
        self.step_interval = 30u32.saturating_sub(4 * self.wave).max(6);
        self.step_timer = 0;
        self.frame = 0;
        self.shots.clear();
        self.bombs.clear();
        self.ufo = None;
        self.next_ufo = 600 + self.below(301);
    }
    /// invGameLoop 0x1000664c0 key handling. Returns true to exit to DOS.
    pub fn key(&mut self, key: Key) -> bool {
        match self.phase {
            // Any key starts the game.
            Phase::Title => self.phase = Phase::Play,
            // invWaitForReplay 0x100069bb0.
            Phase::Over => match key {
                Key::Char('y') | Key::Enter => {
                    let seed = self.below(u64::MAX);
                    let sounds = std::mem::take(&mut self.sounds);
                    *self = Self::new(seed);
                    self.sounds = sounds;
                    self.phase = Phase::Play;
                }
                Key::Char('n' | 'q') | Key::Escape => return true,
                _ => {}
            },
            Phase::Play => match key {
                Key::Escape | Key::Char('q') => return true,
                Key::Char('p') => self.paused = !self.paused,
                _ if self.paused => {}
                Key::Left => self.left = true,
                Key::Right => self.right = true,
                Key::Space if self.flash == 0 && self.shots.is_empty() => {
                    self.shots.push((self.ship + 7, 176));
                    self.sounds.push((1200.0, 30));
                }
                _ => {}
            },
        }
        false
    }
    pub fn key_up(&mut self, key: Key) {
        match key {
            Key::Left => self.left = false,
            Key::Right => self.right = false,
            _ => {}
        }
    }
    pub fn clear_held_keys(&mut self) {
        self.left = false;
        self.right = false;
    }
    /// One frontend tick. Returns true when the title screen times out.
    pub fn tick(&mut self) -> bool {
        self.ticks += 1;
        if self.phase == Phase::Play && self.flash > 0 {
            self.flash -= 1;
            if self.flash == 0 {
                self.after_hit();
            }
            return false;
        }
        if !self.ticks.is_multiple_of(TICKS_PER_STEP) {
            return false;
        }
        match self.phase {
            // 30 s without a key returns to DOS.
            Phase::Title => return self.ticks >= 900 * TICKS_PER_STEP,
            Phase::Play if !self.paused => self.update(),
            _ => {}
        }
        false
    }
    /// invUpdate 0x1000675b0.
    pub(crate) fn update(&mut self) {
        self.frame += 1;
        let movement = 3 * (i32::from(self.right) - i32::from(self.left));
        self.ship = (self.ship + movement).clamp(8, 298);
        self.step_timer += 1;
        if self.step_timer >= self.step_interval {
            self.step_timer = 0;
            self.step_swarm();
            self.animation ^= 1;
        }
        for s in &mut self.shots {
            s.1 -= 5;
        }
        self.shots.retain(|s| s.1 > 15);
        for b in &mut self.bombs {
            b.1 += 2;
        }
        self.bombs.retain(|b| b.1 < 201);
        if self.frame.is_multiple_of(14) {
            self.spawn_bomb();
        }
        self.update_ufo();
        self.resolve_collisions();
        if !self.aliens.iter().any(|a| a.alive) {
            self.wave += 1;
            self.init_wave();
        }
    }
    /// invStepSwarm 0x10006bcf0: edges come from the living aliens only.
    fn step_swarm(&mut self) {
        let live = || self.aliens.iter().filter(|a| a.alive);
        let (Some(min), Some(max)) = (live().map(|a| a.x).min(), live().map(|a| a.x + 12).max())
        else {
            return;
        };
        let bounce = (self.direction > 0 && max + 4 > 311) || (self.direction < 0 && min - 4 <= 8);
        for a in &mut self.aliens {
            if bounce {
                a.y += 6;
            } else {
                a.x += self.direction * 4;
            }
        }
        if bounce {
            self.direction = -self.direction;
        }
        if self.aliens.iter().any(|a| a.alive && a.y + 8 >= 180) {
            self.lives = 0;
            self.phase = Phase::Over;
        }
    }
    /// invSpawnAlienShot 0x10006bec0: the lowest alien of a random column,
    /// with at most wave+3 bombs in the air.
    fn spawn_bomb(&mut self) {
        let mut lowest: [Option<Alien>; 11] = [None; 11];
        for &a in self.aliens.iter().filter(|a| a.alive) {
            if lowest[a.col].is_none_or(|b| a.y > b.y) {
                lowest[a.col] = Some(a);
            }
        }
        let columns: Vec<Alien> = lowest.into_iter().flatten().collect();
        if columns.is_empty() {
            return;
        }
        let a = columns[self.below(columns.len() as u64) as usize];
        if self.bombs.len() < self.wave as usize + 3 {
            self.bombs.push((a.x + 6, a.y + 8));
        }
    }
    /// invUpdateUFO 0x100069ea0.
    fn update_ufo(&mut self) {
        let mut ufo = match self.ufo {
            Some(ufo) => ufo,
            None if self.frame < self.next_ufo => return,
            None => {
                let from_left = self.below(2) == 0;
                let score = UFO_SCORE[self.below(4) as usize];
                self.sounds.push((220.0, 40));
                let (x, dx) = if from_left { (-16, 2) } else { (336, -2) };
                Ufo { x, dx, score }
            }
        };
        ufo.x += ufo.dx;
        if ufo.x <= -21 || ufo.x >= 325 {
            self.ufo = None;
            self.next_ufo = self.frame + 900 + self.below(601);
            return;
        }
        self.ufo = Some(ufo);
        if self.frame.is_multiple_of(12) {
            let hz = 200 + self.below(61);
            self.sounds.push((hz as f32, 18));
        }
    }
    /// invBunkerHit 0x10006c3d0: any solid cell within the square around the
    /// bullet counts, then a disc of the same radius is blasted away.
    fn bunker_hit(&mut self, (x, y): (i32, i32), radius: i32) -> bool {
        for bunker in &mut self.bunkers {
            let (lx, ly) = (x - bunker.x, y - BUNKER_Y);
            if !(0..22).contains(&lx) || !(0..16).contains(&ly) {
                continue;
            }
            let cells = || {
                (-radius..=radius)
                    .flat_map(move |dy| (-radius..=radius).map(move |dx| (dx, dy)))
                    .filter(move |&(dx, dy)| {
                        (0..22).contains(&(lx + dx)) && (0..16).contains(&(ly + dy))
                    })
            };
            let index = |(dx, dy): (i32, i32)| ((ly + dy) * 22 + lx + dx) as usize;
            if cells().any(|c| bunker.solid[index(c)]) {
                for c @ (dx, dy) in cells() {
                    if dx * dx + dy * dy <= radius * radius {
                        bunker.solid[index(c)] = false;
                    }
                }
                return true;
            }
        }
        false
    }
    /// invResolveCollisions 0x10006a0e0.
    fn resolve_collisions(&mut self) {
        for i in (0..self.shots.len()).rev() {
            let (x, y) = self.shots[i];
            let hit = self.aliens.iter().position(|a| {
                a.alive && (a.x..a.x + 12).contains(&x) && (a.y..a.y + 8).contains(&y)
            });
            if let Some(a) = hit {
                self.aliens[a].alive = false;
                self.score += ROW_SCORE[self.aliens[a].row];
                self.step_interval = self.step_interval.saturating_sub(1).max(4);
                self.sounds
                    .push((600.0 - 30.0 * self.wave.min(19) as f32, 50));
            } else if let Some(ufo) = self
                .ufo
                .filter(|u| (u.x..u.x + 16).contains(&x) && (18..25).contains(&y))
            {
                self.score += ufo.score;
                self.popup = (ufo.score, self.frame + 60);
                self.ufo = None;
                self.next_ufo = self.frame + 900 + self.below(601);
                self.sounds
                    .extend([(900.0, 40), (1100.0, 40), (1300.0, 60)]);
            } else if !self.bunker_hit((x, y), 2) {
                continue;
            }
            self.shots.remove(i);
        }
        for i in (0..self.bombs.len()).rev() {
            let (x, y) = self.bombs[i];
            if self.bunker_hit((x, y), 3) {
                self.bombs.remove(i);
            } else if (self.ship..self.ship + 14).contains(&x) && (180..188).contains(&y) {
                self.bombs.remove(i);
                // invPlayerHit 0x10006a560.
                self.lives = self.lives.saturating_sub(1);
                self.sounds
                    .extend([(160.0, 100), (120.0, 120), (80.0, 150)]);
                self.flash = 3 * FLASH_PHASE;
                return;
            }
        }
    }
    fn after_hit(&mut self) {
        if self.lives > 0 {
            self.ship = 153;
            self.bombs.clear();
        } else {
            self.phase = Phase::Over;
        }
    }
    pub fn render(&self, frame: &mut Frame, font: &Font) {
        frame.clear([0, 0, 0]);
        if self.phase == Phase::Title {
            self.render_title(frame, font);
            return;
        }
        text(
            frame,
            font,
            &format!("SCORE {:05}", self.score),
            4,
            4,
            15,
            1,
        );
        let wave = format!("WAVE {}", self.wave + 1);
        text(frame, font, &wave, 132, 4, 15, 1);
        text(frame, font, &format!("LIVES {}", self.lives), 256, 4, 15, 1);
        rect(frame, 0, 14, 320, 1, 10);
        let (value, until) = self.popup;
        if self.frame < until && value > 0 {
            text(frame, font, &value.to_string(), 152, 20, 4, 1);
        }
        for bunker in &self.bunkers {
            for (i, _) in bunker.solid.iter().enumerate().filter(|(_, &s)| s) {
                let (x, y) = (bunker.x + i as i32 % 22, BUNKER_Y + i as i32 / 22);
                rect(frame, x, y, 1, 1, 11);
            }
        }
        for a in self.aliens.iter().filter(|a| a.alive) {
            let art = &ALIENS[ROW_TYPE[a.row]][self.animation];
            sprite(frame, a.x, a.y, art);
        }
        if let Some(ufo) = self.ufo {
            sprite(frame, ufo.x, 18, &UFO);
        }
        sprite(frame, self.ship, 180, &SHIP);
        rect(frame, 0, 190, 320, 1, 10);
        for &(x, y) in &self.shots {
            rect(frame, x, y, 1, 4, 15);
        }
        // invRenderBullets: a zigzag that alternates with (x + y) mod 4.
        for &(x, y) in &self.bombs {
            let swap = i32::from((x + y).rem_euclid(4) >= 2);
            rect(frame, x + swap, y, 1, 2, 14);
            rect(frame, x + 1 - swap, y + 2, 1, 2, 14);
        }
        if self.flash > 0 {
            let color = [14, 4, 0][2 - ((self.flash - 1) / FLASH_PHASE).min(2) as usize];
            rect(frame, self.ship - 2, 178, 18, 12, color);
        }
        if self.paused {
            text(frame, font, "PAUSED", 132, 100, 14, 2);
        }
        if self.phase == Phase::Over {
            // invRenderGameOver 0x100069500.
            rect(frame, 58, 68, 204, 64, 14);
            rect(frame, 60, 70, 200, 60, 0);
            text(frame, font, "GAME OVER", 100, 80, 4, 2);
            text(frame, font, "PLAY AGAIN ? Y / N", 84, 110, 15, 1);
        }
    }
    fn render_title(&self, frame: &mut Frame, font: &Font) {
        let n = self.ticks / TICKS_PER_STEP + 1;
        for s in &self.stars {
            if !(s.twinkle && (n + s.phase) % s.period < 6) {
                rect(frame, s.x, s.y, 1, 1, s.color);
            }
        }
        // The UFO crosses one pixel per step and wraps from 336 to -16.
        sprite(frame, ((n - 1) % 353) as i32 - 15, 6, &UFO);
        centered(frame, font, "FAKE INVADERS", 26, 8, 2, 2);
        centered(frame, font, "FAKE INVADERS", 22, 10, 2, 0);
        centered(frame, font, "FOR FAKEDOS", 46, 15, 1, 0);
        centered(frame, font, "- SCORE ADVANCE TABLE -", 68, 14, 1, 0);
        sprite(frame, 96, 86, &UFO);
        let animation = (n / 20 % 2) as usize;
        for (i, (label, color)) in [
            ("= ??? POINTS", 15),
            ("=  30 POINTS", 11),
            ("=  20 POINTS", 10),
            ("=  10 POINTS", 14),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 86 + 16 * i as i32;
            if i > 0 {
                sprite(frame, 98, y, &ALIENS[i - 1][animation]);
            }
            text(frame, font, label, 128, y, color, 1);
        }
        sprite(frame, 153, 158, &SHIP);
        if (n / 15) % 2 == 0 {
            centered(frame, font, "PRESS ANY KEY TO PLAY", 180, 14, 1, 0);
        }
        // The copyright line is only drawn for the first two seconds.
        if n <= 60 {
            let line = "(C) 2026 K. R\u{d6}SSLER & R. KIRCHHOFF";
            centered(frame, font, line, 192, 11, 1, 0);
        }
    }
}

fn rect(frame: &mut Frame, x: i32, y: i32, w: i32, h: i32, color: u8) {
    frame.rect(x * 2, y * 2, w * 2, h * 2, PALETTE[color as usize]);
}
fn sprite(frame: &mut Frame, x: i32, y: i32, art: &[&str]) {
    for (dy, row) in art.iter().enumerate() {
        for (dx, byte) in row.bytes().enumerate() {
            if let Some(color) = (byte as char).to_digit(16) {
                rect(frame, x + dx as i32, y + dy as i32, 1, 1, color as u8);
            }
        }
    }
}
/// invDrawText 0x100067160 / invDrawGlyph 0x10006b540; strings are uppercased.
fn text(frame: &mut Frame, font: &Font, s: &str, x: i32, y: i32, color: u8, scale: i32) {
    for (i, ch) in s.to_uppercase().chars().enumerate() {
        let left = x + i as i32 * 8 * scale;
        for (row, bits) in font.glyph8x8("invaders", ch).into_iter().enumerate() {
            for col in (0..8).filter(|col| bits & (0x80 >> col) != 0) {
                let py = y + row as i32 * scale;
                rect(frame, left + col * scale, py, scale, scale, color);
            }
        }
    }
}
/// invDrawCentered 0x100066f50.
fn centered(frame: &mut Frame, font: &Font, s: &str, y: i32, color: u8, scale: i32, dx: i32) {
    let x = (320 - 8 * scale * s.chars().count() as i32) / 2 + dx;
    text(frame, font, s, x, y, color, scale);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn game() -> Invaders {
        let mut g = Invaders::new(7);
        g.phase = Phase::Play;
        g
    }
    fn living(g: &Invaders) -> usize {
        g.aliens.iter().filter(|a| a.alive).count()
    }
    fn solid(b: &Bunker) -> usize {
        b.solid.iter().filter(|&&s| s).count()
    }
    #[test]
    fn title_waits_for_a_key_and_times_out_after_thirty_seconds() {
        let mut g = Invaders::new(1);
        assert!((0..1799).all(|_| !g.tick()));
        assert!(g.tick());
        assert!(!g.key(Key::Escape));
        assert_eq!(g.phase, Phase::Play);
    }
    #[test]
    fn wave_layout_single_shot_and_alien_score() {
        let mut g = game();
        assert_eq!(living(&g), 55);
        assert_eq!((g.aliens[0].x, g.aliens[0].y), (24, 32));
        assert_eq!((g.aliens[54].x, g.aliens[54].y), (184, 88));
        g.key(Key::Space);
        g.key(Key::Space);
        assert_eq!(g.shots, [(160, 176)]);
        g.shots[0] = (24, 37);
        g.update();
        assert_eq!((g.score, living(&g), g.step_interval), (30, 54, 29));
    }
    #[test]
    fn player_shot_expires_above_the_hud_line() {
        let mut g = game();
        g.shots.push((0, 21));
        g.update();
        assert_eq!(g.shots, [(0, 16)]);
        g.update();
        assert!(g.shots.is_empty());
    }
    #[test]
    fn held_keys_and_formation_edges() {
        let mut g = game();
        g.key(Key::Left);
        g.update();
        assert_eq!(g.ship, 150);
        g.key(Key::Right);
        g.update();
        assert_eq!(g.ship, 150);
        g.key_up(Key::Left);
        g.update();
        assert_eq!(g.ship, 153);
        g.aliens.truncate(1);
        g.aliens[0].x = 296;
        g.step_swarm();
        assert_eq!((g.aliens[0].x, g.aliens[0].y, g.direction), (296, 38, -1));
    }
    #[test]
    fn cleared_wave_keeps_bunkers_and_lives() {
        let mut g = game();
        g.aliens.iter_mut().for_each(|a| a.alive = false);
        g.lives = 2;
        g.bunkers[0].solid = [false; 352];
        g.update();
        assert_eq!(
            (living(&g), g.wave, g.step_interval, g.lives),
            (55, 1, 26, 2)
        );
        assert_eq!(solid(&g.bunkers[0]), 0);
    }
    #[test]
    fn bombs_drop_from_the_lowest_row_and_are_capped() {
        let mut g = game();
        for _ in 0..14 {
            g.update();
        }
        assert_eq!(g.bombs.len(), 1);
        assert_eq!(g.bombs[0].1, 96);
        for _ in 0..10 {
            g.spawn_bomb();
        }
        assert_eq!(g.bombs.len(), 3);
    }
    #[test]
    fn bunkers_erode_from_both_sides() {
        let mut g = game();
        // 352 cells less the 12 bevel cells and the 10x5 arch.
        assert_eq!(solid(&g.bunkers[0]), 290);
        g.shots.push((74, 172));
        g.update();
        assert!(g.shots.is_empty());
        let after = solid(&g.bunkers[0]);
        assert!(after < 290);
        g.bombs.push((88, 150));
        g.update();
        assert!(g.bombs.is_empty());
        assert!(solid(&g.bunkers[0]) < after);
    }
    #[test]
    fn three_hits_end_the_game_and_y_replays() {
        let mut g = game();
        for lives in (0..3).rev() {
            g.ship = 8;
            g.bombs = vec![(10, 180)];
            g.update();
            assert_eq!(g.lives, lives);
            assert_eq!(g.phase, Phase::Play);
            for _ in 0..3 * FLASH_PHASE {
                g.tick();
            }
        }
        assert_eq!(g.phase, Phase::Over);
        assert!(!g.key(Key::Space));
        assert!(!g.key(Key::Char('y')));
        assert_eq!((g.phase, g.lives, g.score), (Phase::Play, 3, 0));
        g.phase = Phase::Over;
        assert!(g.key(Key::Char('n')));
    }
    #[test]
    fn ufo_scores_and_shows_a_popup() {
        let mut g = game();
        g.next_ufo = 1;
        g.update();
        let ufo = g.ufo.expect("spawned");
        g.ufo = Some(Ufo {
            x: 100,
            dx: 2,
            ..ufo
        });
        g.shots.push((105, 27));
        g.update();
        assert!(g.ufo.is_none());
        assert_eq!(g.score, ufo.score);
        assert_eq!(g.popup, (ufo.score, g.frame + 60));
    }
    #[test]
    fn pause_freezes_the_game_and_q_quits() {
        let mut g = game();
        g.key(Key::Char('p'));
        for _ in 0..100 {
            g.tick();
        }
        assert_eq!(g.frame, 0);
        g.key(Key::Char('p'));
        g.tick();
        g.tick();
        assert_eq!(g.frame, 1);
        assert!(g.key(Key::Char('q')));
    }
}
