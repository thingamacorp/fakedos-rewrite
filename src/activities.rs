//! Interactive reconstructions. Geometry/gameplay not yet instruction-equivalent.
use crate::{
    faketris::Faketris,
    graphics::{Font, Frame},
    invaders::Invaders,
    machine::Activity,
    programs::{BenchKey, Program, Tones},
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
    /// A letter key, lower case.
    Char(char),
    Function(u8),
    Home,
    End,
    PageUp,
    PageDown,
    Other,
}
pub struct Activities {
    pub ticks: u64,
    pub trail: VecDeque<(i32, i32)>,
    direction: (i32, i32),
    saver_screen: Option<Screen>,
    invaders: Invaders,
    tetris: Faketris,
    seed: u64,
    /// Warp factor for the full-screen programs' delays; set by the frontend.
    pub warp: u8,
    /// Tones requested by a program, drained by the frontend.
    pub tones: Tones,
    /// Set when the running activity ends by itself.
    pub done: bool,
    program: Option<Program>,
    /// Typed by AutoMode (or "ft auto").
    auto: bool,
    /// Seconds after which a program the user started gives up waiting, with
    /// autorun on.
    idle: Option<u64>,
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
            // cmdRunsaver 0x1000c610a initializes five (1,1) positions, 1-based.
            trail: VecDeque::from([(1, 1); 5]),
            direction: (1, 1),
            saver_screen: None,
            invaders: Invaders::new(19912026),
            tetris: Faketris::new(19912026),
            seed: 19912026,
            warp: 5,
            tones: Vec::new(),
            done: false,
            program: None,
            auto: false,
            idle: None,
        }
    }
    /// Select the unattended paths; call before the program's first step.
    pub fn set_unattended(&mut self, auto: bool, idle: Option<u64>) {
        self.auto = auto;
        self.idle = idle.filter(|_| !auto);
        self.tetris.set_unattended(auto, self.idle, self.warp);
    }
    /// Start the games from a different random sequence.
    pub fn reseed(&mut self, seed: u64) {
        self.invaders = Invaders::new(seed);
        self.tetris = Faketris::new(seed);
        self.tetris.set_unattended(self.auto, self.idle, self.warp);
    }
    /// Tones requested by the games since the last call.
    pub fn take_sounds(&mut self) -> Vec<(f32, u64)> {
        let mut sounds = std::mem::take(&mut self.invaders.sounds);
        sounds.append(&mut self.tetris.sounds);
        sounds.append(&mut self.tones);
        sounds
    }
    fn random(&mut self) -> u64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        self.seed
    }
    fn program(&mut self, activity: Activity) -> Option<&mut Program> {
        if self.program.is_none() {
            self.program = match activity {
                Activity::Defrag => Some(Program::defrag(self.warp, self.auto, self.idle)),
                Activity::Turbo => Some(Program::turbo(self.warp)),
                Activity::Landmark => Some(Program::landmark(self.warp, self.auto, self.idle)),
                _ => None,
            };
        }
        self.program.as_mut()
    }
    /// The saver and the crash draw over what is on the screen.
    pub fn start_on(&mut self, activity: Activity, screen: &Screen) {
        let mut snapshot = screen.clone();
        snapshot.cursor = false;
        match activity {
            Activity::Saver => self.saver_screen = Some(snapshot),
            Activity::Crash => self.program = Some(Program::crash(&snapshot, self.warp)),
            _ => {}
        }
    }
    fn saver_cell(&mut self, (x, y): (i32, i32), ch: char, fg: u8) {
        if let Some(s) = &mut self.saver_screen {
            if x >= 1 && y >= 1 && (x as usize) <= s.cols && (y as usize) <= s.rows {
                put(s, x as usize, y as usize, &ch.to_string(), fg, 0);
            }
        }
    }
    pub fn key(&mut self, activity: Activity, key: Key) -> bool {
        match activity {
            Activity::Tetris => return self.tetris.key(key),
            Activity::Invaders => return self.invaders.key(key),
            _ => {}
        }
        // The DOS programs have their own rules for Escape.
        if let Some(program) = self.program(activity) {
            return program.key(bench_key(key));
        }
        if matches!(key, Key::Escape) {
            return true;
        }
        // cmdRunsaver exits on any queued key, not just escape.
        activity == Activity::Saver
    }
    pub fn key_up(&mut self, key: Key) {
        self.invaders.key_up(key);
    }
    pub fn clear_held_keys(&mut self) {
        self.invaders.clear_held_keys();
    }
    pub fn tick(&mut self, activity: Activity) {
        self.ticks += 1;
        let mut tones = std::mem::take(&mut self.tones);
        if let Some(program) = self.program(activity) {
            self.done |= program.tick(&mut tones);
        }
        self.tones = tones;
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
            Activity::Tetris => {
                self.tetris.tick();
                self.done |= self.tetris.finished;
            }
            Activity::Invaders => self.done = self.invaders.tick(),
            _ => {}
        }
    }
    pub fn render(&self, activity: Activity, frame: &mut Frame, font: &Font) {
        frame.clear(PALETTE[1]);
        match activity {
            Activity::Landmark | Activity::Defrag | Activity::Turbo | Activity::Crash => {
                if let Some(program) = &self.program {
                    frame.screen(font, program.screen(), false, false);
                }
            }
            Activity::Saver => {
                if let Some(s) = &self.saver_screen {
                    frame.screen(font, s, false, false);
                }
            }
            Activity::Tetris => frame.screen(font, &self.tetris.screen(), false, false),
            Activity::Invaders => self.invaders.render(frame, font),
            Activity::Shell => {}
        }
    }
}

// ---------------------------------------------------------------------------------------------
// 80x25 text-mode screens. The original draws all of these through DOSScreen cells (1-based
// col/row, attribute = fg | bg<<8), so they are rebuilt as Screen buffers and rendered with the
// CP437 atlas. Addresses refer to the x86-64 slice of the original binary.
// ---------------------------------------------------------------------------------------------
fn bench_key(key: Key) -> BenchKey {
    match key {
        Key::Escape => BenchKey::Escape,
        Key::Enter => BenchKey::Return,
        Key::Char('+') | Key::PageUp => BenchKey::Faster,
        Key::Char('-') | Key::Home => BenchKey::Slower,
        Key::PageDown => BenchKey::VideoUp,
        Key::End => BenchKey::VideoDown,
        Key::Function(n) => BenchKey::Function(n),
        Key::Char(c @ '1'..='4') => BenchKey::Cycle(c as u8 - b'1'),
        _ => BenchKey::Other,
    }
}

fn put(s: &mut Screen, col: usize, row: usize, text: &str, fg: u8, bg: u8) {
    s.at(col - 1, row - 1, text, fg, bg);
}
fn filled(fg: u8, bg: u8) -> Screen {
    let mut s = Screen::new(80, 25);
    s.fg = fg;
    s.bg = bg;
    s.clear();
    s
}

/// Windows 95's blue screen (the DOS CRASH command does not show it).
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saver_moves_on_original_interval_and_any_key_exits() {
        let mut game = Activities::new();
        let mut screen = Screen::new(80, 25);
        screen.at(10, 10, "KEEP", 3, 0);
        game.start_on(Activity::Saver, &screen);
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
    fn row(s: &Screen, r: usize) -> String {
        s.cells[(r - 1) * s.cols..r * s.cols]
            .iter()
            .map(|c| c.ch)
            .collect()
    }
    #[test]
    fn bluescreen_uses_recovered_text() {
        let s = bluescreen();
        assert!(row(&s, 10).contains("0028:C0011E36 in VXD VMM(01) +"));
        assert!(row(&s, 11).contains("00010E36."));
        assert_eq!(s.cells[0].bg, 1);
    }
}
