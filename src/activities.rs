//! Interactive reconstructions. Geometry/gameplay not yet instruction-equivalent.
use crate::{
    graphics::{Font, Frame},
    machine::{Activity, Mode},
    screen::PALETTE,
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
    pub snake: VecDeque<(i32, i32)>,
    direction: (i32, i32),
    food: (i32, i32),
    blocks: Vec<u8>,
    piece: usize,
    rotation: usize,
    px: i32,
    py: i32,
    ship: i32,
    shots: Vec<(i32, i32)>,
    aliens: Vec<(i32, i32)>,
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
            snake: VecDeque::from([(15, 12), (14, 12), (13, 12)]),
            direction: (1, 0),
            food: (24, 12),
            blocks: vec![0; 200],
            piece: 2,
            rotation: 0,
            px: 3,
            py: 0,
            ship: 300,
            shots: Vec::new(),
            aliens: (0..5)
                .flat_map(|y| (0..10).map(move |x| (80 + x * 42, 60 + y * 24)))
                .collect(),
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
            self.score += (removed * 100) as u32;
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
            Activity::Snake => {
                let d = match key {
                    Key::Left => (-1, 0),
                    Key::Right => (1, 0),
                    Key::Up => (0, -1),
                    Key::Down => (0, 1),
                    _ => (0, 0),
                };
                if d != (0, 0) && d != (-self.direction.0, -self.direction.1) {
                    self.direction = d;
                }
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
                Key::Left => self.ship = (self.ship - 12).max(10),
                Key::Right => self.ship = (self.ship + 12).min(610),
                Key::Space => self.shots.push((self.ship + 8, 350)),
                _ => {}
            },
            Activity::Landmark
            | Activity::Crash
            | Activity::Pentagon
            | Activity::Turbo
            | Activity::Setup => return matches!(key, Key::Enter | Key::Space),
            _ => {}
        }
        false
    }
    pub fn tick(&mut self, activity: Activity) {
        self.ticks += 1;
        if self.over {
            return;
        }
        match activity {
            Activity::Snake if self.ticks % 7 == 0 => {
                let head = self.snake[0];
                let next = (head.0 + self.direction.0, head.1 + self.direction.1);
                if next.0 < 1
                    || next.0 >= 39
                    || next.1 < 3
                    || next.1 >= 24
                    || self.snake.contains(&next)
                {
                    self.over = true;
                } else {
                    self.snake.push_front(next);
                    if next == self.food {
                        self.score += 10;
                        loop {
                            self.food = (
                                (self.random() % 38) as i32 + 1,
                                (self.random() % 21) as i32 + 3,
                            );
                            if !self.snake.contains(&self.food) {
                                break;
                            }
                        }
                    } else {
                        self.snake.pop_back();
                    }
                }
            }
            Activity::Tetris if self.ticks % 25 == 0 => self.drop(),
            Activity::Invaders => {
                for s in &mut self.shots {
                    s.1 -= 7;
                }
                self.shots.retain(|s| s.1 > 20);
                for s in &mut self.shots {
                    if let Some(i) = self
                        .aliens
                        .iter()
                        .position(|a| (a.0 - s.0).abs() < 15 && (a.1 - s.1).abs() < 12)
                    {
                        self.aliens.remove(i);
                        s.1 = -100;
                        self.score += 10;
                    }
                }
                if self.ticks % 30 == 0 {
                    let d = if (self.ticks / 600) % 2 == 0 { 5 } else { -5 };
                    for a in &mut self.aliens {
                        a.0 += d;
                        if self.ticks % 600 == 0 {
                            a.1 += 12;
                        }
                    }
                }
                if self.aliens.is_empty() || self.aliens.iter().any(|a| a.1 > 330) {
                    self.over = true;
                }
            }
            _ => {}
        }
    }
    pub fn render(&self, activity: Activity, frame: &mut Frame, font: &Font) {
        let white = PALETTE[15];
        let yellow = PALETTE[14];
        let cyan = PALETTE[11];
        frame.clear(PALETTE[1]);
        match activity {
            Activity::Landmark => {
                frame.text(
                    font,
                    "LANDMARK System Speed Test Version 6.00",
                    72,
                    16,
                    white,
                );
                frame.text(
                    font,
                    "System Speed Test for FakeDOS '95 Computer",
                    56,
                    48,
                    yellow,
                );
                frame.text(font, "(c) 1993 by Dr. K. Blume, Germany", 100, 72, white);
                frame.outline(24, 112, 592, 232, white);
                for (i, label) in [
                    "IBM PC/XT     4.77 MHz",
                    "IBM AT           8 MHz",
                    "486DX           33 MHz",
                    "Your Pentium   166 MHz",
                ]
                .iter()
                .enumerate()
                {
                    let y = 136 + i as i32 * 44;
                    frame.text(font, label, 40, y, white);
                    let w = [12, 24, 100, 340][i];
                    frame.rect(
                        250,
                        y,
                        w.min((self.ticks * 3) as i32),
                        14,
                        if i == 3 { yellow } else { cyan },
                    );
                }
                frame.text(
                    font,
                    "F3/F4=CPU/FPU Scale   F5/F6=Vid Scale",
                    80,
                    360,
                    white,
                );
            }
            Activity::Defrag => {
                frame.text(font, "Microsoft Defrag", 248, 16, white);
                frame.text(font, "Defragmenting drive C:", 32, 48, yellow);
                for i in 0..640 {
                    let x = 32 + (i % 40) * 14;
                    let y = 80 + (i / 40) * 15;
                    let color = if i < (self.ticks as i32 * 2).min(640) {
                        PALETTE[11]
                    } else if i % 7 == 0 {
                        PALETTE[7]
                    } else {
                        PALETTE[3]
                    };
                    frame.rect(x, y, 12, 12, color);
                }
                frame.text(
                    font,
                    &format!("{}% complete", (self.ticks * 100 / 320).min(100)),
                    240,
                    344,
                    white,
                );
            }
            Activity::Crash => {
                frame.clear(PALETTE[1]);
                frame.text(font, " Windows ", 280, 80, white);
                for (i, s) in [
                    "A fatal exception 0E has occurred at 0028:C0005338 in VXD VMM(01)",
                    "+ 00004338. The current application will be terminated.",
                    "",
                    "* Press any key to terminate the current application.",
                    "* Press CTRL+ALT+DEL again to restart your computer. You will",
                    "  lose any unsaved information in all applications.",
                    "",
                    "Press any key to continue _",
                ]
                .iter()
                .enumerate()
                {
                    frame.text(font, s, 32, 128 + i as i32 * 24, white);
                }
            }
            Activity::Pentagon => {
                frame.clear([0, 0, 0]);
                for (i, s) in [
                    "UNITED STATES DEPARTMENT OF DEFENSE",
                    "AUTHORIZED PERSONNEL ONLY",
                    "",
                    "SECURITY VIOLATION DETECTED",
                    "ACCESS DENIED",
                    "",
                    "CONNECTION TERMINATED",
                ]
                .iter()
                .enumerate()
                {
                    frame.text(
                        font,
                        s,
                        80,
                        72 + i as i32 * 32,
                        if i >= 3 { PALETTE[12] } else { PALETTE[10] },
                    );
                }
            }
            Activity::Snake => {
                frame.clear([0, 0, 0]);
                frame.text(
                    font,
                    &format!("DOS SNAKE                 Score: {}", self.score),
                    16,
                    8,
                    yellow,
                );
                frame.outline(8, 40, 624, 352, PALETTE[7]);
                for &(x, y) in &self.snake {
                    frame.rect(x * 16, y * 16, 14, 14, PALETTE[10]);
                }
                frame.rect(self.food.0 * 16, self.food.1 * 16, 12, 12, PALETTE[12]);
            }
            Activity::Tetris => {
                frame.clear([0, 0, 0]);
                frame.text(font, "FAKETRIS", 288, 8, cyan);
                frame.outline(215, 47, 162, 322, white);
                for y in 0..20 {
                    for x in 0..10 {
                        let c = self.blocks[y * 10 + x];
                        if c > 0 {
                            frame.rect(
                                216 + x as i32 * 16,
                                48 + y as i32 * 16,
                                15,
                                15,
                                PALETTE[c as usize + 8],
                            );
                        }
                    }
                }
                for (dx, dy) in self.shape(self.rotation) {
                    frame.rect(
                        216 + (self.px + dx) * 16,
                        48 + (self.py + dy) * 16,
                        15,
                        15,
                        PALETTE[self.piece + 9],
                    );
                }
                frame.text(font, &format!("Score {}", self.score), 400, 112, white);
                frame.text(font, "Arrows: move/rotate", 400, 160, white);
                frame.text(font, "Space: drop", 400, 184, white);
            }
            Activity::Invaders => {
                frame.clear([0, 0, 0]);
                frame.text(
                    font,
                    &format!("FAKE INVADERS     SCORE {:06}", self.score),
                    112,
                    8,
                    white,
                );
                for &(x, y) in &self.aliens {
                    frame.text(font, "╔╦╗", x, y, PALETTE[10]);
                }
                frame.rect(self.ship, 356, 24, 8, cyan);
                frame.rect(self.ship + 8, 348, 8, 8, cyan);
                for &(x, y) in &self.shots {
                    frame.rect(x, y, 2, 8, yellow);
                }
            }
            Activity::Turbo => {
                frame.clear(PALETTE[1]);
                frame.text(
                    font,
                    " File  Edit  Search  Run  Compile  Debug  Tools  Options  Help",
                    0,
                    0,
                    white,
                );
                frame.outline(0, 16, 640, 352, cyan);
                for (i, s) in [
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
                    frame.text(font, s, 16, 40 + i as i32 * 16, yellow);
                }
                frame.rect(0, 384, 640, 16, PALETTE[7]);
                frame.text(
                    font,
                    "F1 Help  F2 Save  F3 Open  Alt-F9 Compile  F9 Make  F10 Menu",
                    0,
                    384,
                    PALETTE[0],
                );
            }
            Activity::Setup => {
                frame.clear(PALETTE[1]);
                frame.text(font, "ROM PCI/ISA BIOS (2A59CF54)", 208, 16, white);
                frame.text(font, "CMOS SETUP UTILITY", 248, 40, white);
                frame.text(font, "AWARD SOFTWARE, INC.", 240, 64, white);
                frame.outline(24, 96, 592, 240, white);
                for (i, s) in [
                    "STANDARD CMOS SETUP",
                    "BIOS FEATURES SETUP",
                    "CHIPSET FEATURES SETUP",
                    "POWER MANAGEMENT SETUP",
                    "PNP/PCI CONFIGURATION",
                    "LOAD SETUP DEFAULTS",
                    "SAVE & EXIT SETUP",
                    "EXIT WITHOUT SAVING",
                ]
                .iter()
                .enumerate()
                {
                    frame.text(
                        font,
                        s,
                        64,
                        112 + i as i32 * 24,
                        if i == 0 { yellow } else { white },
                    );
                }
            }
            Activity::Shell => {}
        }
        if self.over {
            frame.rect(160, 180, 320, 64, PALETTE[4]);
            frame.text(font, "GAME OVER - Press Enter", 224, 204, white);
        }
        if !matches!(
            activity,
            Activity::Snake | Activity::Tetris | Activity::Invaders
        ) {
            frame.text(
                font,
                "ESC: return to DOS",
                16,
                frame.height as i32 - 20,
                white,
            );
        }
    }
}

pub fn desktop(
    mode: Mode,
    frame: &mut Frame,
    font: &Font,
    menu: bool,
    window: Option<&str>,
    mouse: (i32, i32),
) {
    let windows = mode == Mode::Windows;
    let ui_font = font.face(if windows { "windows" } else { "gem" });
    let font = &ui_font;
    let light = [192, 192, 192];
    let dark = [64, 64, 64];
    let black = [0, 0, 0];
    frame.clear(if windows { [0, 128, 128] } else { [0, 160, 0] });
    if !windows {
        for y in (0..frame.height as i32).step_by(2) {
            for x in ((y % 4) / 2..640).step_by(2) {
                frame.pixel(x, y, [0, 0, 0]);
            }
        }
        frame.rect(0, 0, 640, 20, light);
        frame.text(font, " Desk   File   View   Options", 8, 2, black);
    }
    let icons = if windows {
        vec!["My Computer", "Network", "Recycle Bin", "MS-DOS Prompt"]
    } else {
        vec!["FLOPPY DISK", "HARD DISK", "TRASH"]
    };
    for (i, label) in icons.iter().enumerate() {
        let y = 40 + i as i32 * 80;
        if windows {
            let name = ["myComputer", "network", "recycleBin", "msdos16"][i];
            frame.sprite(font, name, 26, y, if i == 3 { 2 } else { 1 });
        } else {
            frame.rect(26, y, 32, 26, light);
            frame.outline(26, y, 32, 26, black);
            frame.rect(
                30,
                y + 4,
                24,
                14,
                if windows {
                    [0, 0, 128]
                } else {
                    [255, 255, 255]
                },
            );
        }
        frame.text(
            font,
            label,
            8,
            y + 30,
            if windows { [255, 255, 255] } else { black },
        );
    }
    let bottom = frame.height as i32 - 28;
    if windows {
        frame.rect(0, bottom, 640, 28, light);
        frame.outline(3, bottom + 3, 64, 23, [255, 255, 255]);
        frame.sprite(font, "flag16", 7, bottom + 5, 1);
        frame.text(font, "Start", 28, bottom + 6, black);
        frame.text(font, "12:00", 588, bottom + 6, black);
    }
    if menu {
        frame.rect(3, bottom - 200, 200, 200, light);
        frame.outline(3, bottom - 200, 200, 200, dark);
        for (i, s) in [
            "Programs  >",
            "Documents >",
            "Settings  >",
            "Find      >",
            "Help",
            "Run...",
            "Shut Down...",
        ]
        .iter()
        .enumerate()
        {
            if windows {
                frame.sprite(
                    font,
                    [
                        "startPrograms",
                        "startDocuments",
                        "startSettings",
                        "startFind",
                        "startHelp",
                        "startRun",
                        "shutDown",
                    ][i],
                    8,
                    bottom - 190 + i as i32 * 27,
                    1,
                );
            }
            frame.text(font, s, 32, bottom - 188 + i as i32 * 27, black);
        }
    }
    if let Some(title) = window {
        let (x, y, w, h) = (160, 72, 440, 280);
        frame.rect(x, y, w, h, light);
        frame.outline(x, y, w, h, [255, 255, 255]);
        frame.outline(x + 1, y + 1, w - 2, h - 2, dark);
        frame.rect(
            x + 4,
            y + 4,
            w - 8,
            20,
            if windows { [0, 0, 128] } else { black },
        );
        frame.text(font, title, x + 10, y + 6, [255, 255, 255]);
        frame.rect(x + w - 24, y + 6, 16, 16, light);
        if windows {
            frame.sprite(font, "glyph_close", x + w - 21, y + 8, 1);
        } else {
            frame.text(font, "x", x + w - 20, y + 6, black);
        }
        frame.text(font, "File  Edit  View  Help", x + 8, y + 28, black);
        frame.rect(x + 8, y + 52, w - 16, h - 64, [255, 255, 255]);
        for (i, s) in [
            "AUTOEXEC.BAT",
            "CONFIG.SYS",
            "COMMAND.COM",
            "DOS",
            "WINDOWS",
            "PROGRAMME",
            "TEMP",
        ]
        .iter()
        .enumerate()
        {
            frame.text(font, s, x + 24, y + 64 + i as i32 * 24, black);
        }
    }
    // Local software pointer; system cursor is hidden by the frontend.
    if windows {
        frame.sprite(font, "pointer", mouse.0, mouse.1, 1);
    } else {
        for dy in 0..14 {
            for dx in 0..=(dy / 2) {
                frame.pixel(
                    mouse.0 + dx,
                    mouse.1 + dy,
                    if dx == 0 || dx == dy / 2 {
                        black
                    } else {
                        [255, 255, 255]
                    },
                );
            }
        }
    }
}
