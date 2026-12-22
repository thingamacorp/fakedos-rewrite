//! `QLCanvas` and `QLWindow`: a 512x256 bitmap of colour indices, 6x10 text and
//! the SuperBASIC graphics primitives.

pub const WIDTH: i32 = 512;
pub const HEIGHT: i32 = 256;
/// The eight QL colours.
pub const PALETTE: [[u8; 3]; 8] = [
    [0, 0, 0],
    [0, 0, 255],
    [255, 0, 0],
    [255, 0, 255],
    [0, 255, 0],
    [0, 255, 255],
    [255, 255, 0],
    [255, 255, 255],
];

/// The 512 pixel mode shows four colours: `c & 6`, with 6 drawn as 7.
pub fn mode4(colour: i64) -> u8 {
    match (colour & 6) as u8 {
        6 => 7,
        c => c,
    }
}

pub struct Canvas {
    pub pixels: Vec<u8>,
    /// `qlFont`: 96 glyphs of 10 rows from code 32, bit 7 leftmost.
    font: Vec<u8>,
}

impl Canvas {
    pub fn new(font: Vec<u8>) -> Self {
        Self {
            pixels: vec![0; (WIDTH * HEIGHT) as usize],
            font,
        }
    }
    pub fn set(&mut self, x: i32, y: i32, c: u8) {
        if (0..WIDTH).contains(&x) && (0..HEIGHT).contains(&y) {
            self.pixels[(y * WIDTH + x) as usize] = c;
        }
    }
    pub fn get(&self, x: i32, y: i32) -> u8 {
        self.pixels[(y * WIDTH + x) as usize]
    }
    pub fn clear(&mut self) {
        self.pixels.fill(0);
    }
    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, c: u8) {
        for yy in y.max(0)..(y.saturating_add(h)).min(HEIGHT) {
            for xx in x.max(0)..(x.saturating_add(w)).min(WIDTH) {
                self.set(xx, yy, c);
            }
        }
    }
    /// A one pixel outline (`QLCanvas.frame`, 0x100120700).
    pub fn frame(&mut self, x: i32, y: i32, w: i32, h: i32, c: u8) {
        self.fill(x, y, w, 1, c);
        self.fill(x, y + h - 1, w, 1, c);
        self.fill(x, y, 1, h, c);
        self.fill(x + w - 1, y, 1, h, c);
    }
    /// The ten rows of a character. '£' and '©' take the slots of '`' and DEL;
    /// anything else outside ASCII is blank.
    fn glyph(&self, ch: char) -> [u8; 10] {
        let index = match ch {
            '£' => 64,
            '©' => 95,
            ' '..='\u{7f}' => ch as usize - 32,
            _ => 0,
        };
        let mut rows = [0; 10];
        if let Some(bits) = self.font.get(index * 10..index * 10 + 10) {
            rows.copy_from_slice(bits);
        }
        rows
    }
    fn draw_glyph(&mut self, ch: char, x: i32, y: i32, ink: u8, paper: Option<u8>) {
        for (row, bits) in self.glyph(ch).into_iter().enumerate() {
            for column in 0..6 {
                if bits & (0x80 >> column) != 0 {
                    self.set(x + column, y + row as i32, ink);
                } else if let Some(paper) = paper {
                    self.set(x + column, y + row as i32, paper);
                }
            }
        }
    }
    /// Transparent text (`QLCanvas.text`, 0x10011dc60).
    pub fn text(&mut self, s: &str, x: i32, y: i32, ink: u8) {
        for (i, ch) in s.chars().enumerate() {
            self.draw_glyph(ch, x + 6 * i as i32, y, ink, None);
        }
    }
}

/// One of the three SuperBASIC windows (constructor 0x10007a7b0).
#[derive(Clone)]
pub struct Window {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    pub paper: u8,
    pub ink: u8,
    border: i32,
    border_colour: u8,
    pub col: i32,
    pub row: i32,
    pub fill: bool,
    cursor: (f64, f64),
}

fn round(v: f64) -> i32 {
    v.round().clamp(-1e7, 1e7) as i32
}

impl Window {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        paper: u8,
        ink: u8,
        border: i32,
        border_colour: u8,
    ) -> Self {
        Self {
            x,
            y,
            w,
            h,
            paper,
            ink,
            border,
            border_colour,
            col: 0,
            row: 0,
            fill: false,
            cursor: (0.0, 0.0),
        }
    }
    /// The area inside the border: vertical borders are twice as wide.
    fn inner(&self) -> (i32, i32, i32, i32) {
        (
            self.x + 2 * self.border,
            self.y + self.border,
            self.w - 4 * self.border,
            self.h - 2 * self.border,
        )
    }
    pub fn cols(&self) -> i32 {
        self.inner().2 / 6
    }
    pub fn rows(&self) -> i32 {
        self.inner().3 / 10
    }
    pub fn draw_border(&self, c: &mut Canvas) {
        let b = self.border;
        if b == 0 {
            return;
        }
        let (x, y, w, h, k) = (self.x, self.y, self.w, self.h, self.border_colour);
        c.fill(x, y, w, b, k);
        c.fill(x, y + h - b, w, b, k);
        c.fill(x, y, 2 * b, h, k);
        c.fill(x + w - 2 * b, y, 2 * b, h, k);
    }
    pub fn cls(&mut self, c: &mut Canvas) {
        let (x, y, w, h) = self.inner();
        c.fill(x, y, w, h, self.paper);
        (self.col, self.row) = (0, 0);
    }
    pub fn newline(&mut self, c: &mut Canvas) {
        self.col = 0;
        self.row += 1;
        if self.row >= self.rows() {
            self.scroll(c);
            self.row = self.rows() - 1;
        }
    }
    fn scroll(&mut self, c: &mut Canvas) {
        let (x, y, w, h) = self.inner();
        for yy in y..y + h - 10 {
            for xx in x..x + w {
                let below = c.get(xx, yy + 10);
                c.set(xx, yy, below);
            }
        }
        c.fill(x, y + h - 10, w, 10, self.paper);
    }
    pub fn put(&mut self, c: &mut Canvas, ch: char) {
        if ch == '\n' {
            self.newline(c);
            return;
        }
        if self.col >= self.cols() {
            self.newline(c);
        }
        let (x, y, ..) = self.inner();
        c.draw_glyph(
            ch,
            x + 6 * self.col,
            y + 10 * self.row,
            self.ink,
            Some(self.paper),
        );
        self.col += 1;
    }
    pub fn print(&mut self, c: &mut Canvas, s: &str) {
        for ch in s.chars() {
            self.put(c, ch);
        }
    }
    pub fn backspace(&mut self, c: &mut Canvas) {
        if self.col > 0 {
            self.col -= 1;
        } else if self.row > 0 {
            self.row -= 1;
            self.col = self.cols() - 1;
        } else {
            return;
        }
        let (x, y, ..) = self.inner();
        c.fill(x + 6 * self.col, y + 10 * self.row, 6, 10, self.paper);
    }
    /// The solid block cursor's cell.
    pub fn cursor_rect(&self) -> (i32, i32, i32, i32) {
        let (x, y, ..) = self.inner();
        (x + 6 * self.col, y + 10 * self.row, 6, 10)
    }
    pub fn at(&mut self, row: f64, col: f64) {
        self.row = (row as i32).clamp(0, self.rows() - 1);
        self.col = (col as i32).clamp(0, self.cols() - 1);
    }
    /// Graphics units: the window is 100 high, origin bottom left, and one x unit
    /// is 1.5 y units (0x10011e9c0, 0x10011ea30).
    fn gx(&self, x: f64) -> i32 {
        let (x0, _, _, h) = self.inner();
        round(x0 as f64 + x * (h as f64 / 100.0) * 1.5)
    }
    fn gy(&self, y: f64) -> i32 {
        let (_, y0, _, h) = self.inner();
        round((y0 + h - 1) as f64 + y * (h as f64 / -100.0))
    }
    fn plot(&self, c: &mut Canvas, x: i32, y: i32) {
        let (x0, y0, w, h) = self.inner();
        if (x0..x0 + w).contains(&x) && (y0..y0 + h).contains(&y) {
            c.set(x, y, self.ink);
        }
    }
    pub fn point(&mut self, c: &mut Canvas, x: f64, y: f64) {
        self.plot(c, self.gx(x), self.gy(y));
        self.cursor = (x, y);
    }
    pub fn line(&mut self, c: &mut Canvas, from: (f64, f64), to: (f64, f64)) {
        let (mut x, mut y) = (self.gx(from.0), self.gy(from.1));
        let (x1, y1) = (self.gx(to.0), self.gy(to.1));
        let (dx, dy) = ((x1 - x).abs(), -(y1 - y).abs());
        let (sx, sy) = ((x1 - x).signum(), (y1 - y).signum());
        let mut err = dx + dy;
        // GUESS: a bound on absurd coordinates; the pixels are clipped anyway.
        for _ in 0..100_000 {
            self.plot(c, x, y);
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
        self.cursor = to;
    }
    /// The end of the last POINT or LINE.
    pub fn graphics_cursor(&self) -> (f64, f64) {
        self.cursor
    }
    /// 0x10011ec90: scan rows for the sides, then columns for top and bottom.
    pub fn circle(&mut self, c: &mut Canvas, x: f64, y: f64, r: f64) {
        let (cx, cy) = (self.gx(x) as f64, self.gy(y) as f64);
        let ry = r * self.inner().3 as f64 / 100.0;
        let rx = 1.5 * ry;
        if !(ry > 0.0 && ry < 1e5) {
            return;
        }
        for row in (cy - ry).floor() as i32..=(cy + ry).ceil() as i32 {
            let t = (row as f64 - cy) / ry;
            if t.abs() > 1.0 {
                continue;
            }
            let half = (1.0 - t * t).sqrt() * rx;
            let (left, right) = (round(cx - half), round(cx + half));
            if self.fill {
                for px in left..=right {
                    self.plot(c, px, row);
                }
            } else {
                self.plot(c, left, row);
                self.plot(c, right, row);
            }
        }
        if !self.fill {
            for col in (cx - rx).floor() as i32..=(cx + rx).ceil() as i32 {
                let s = (col as f64 - cx) / rx;
                if s.abs() > 1.0 {
                    continue;
                }
                let half = (1.0 - s * s).sqrt() * ry;
                self.plot(c, col, round(cy - half));
                self.plot(c, col, round(cy + half));
            }
        }
    }
}
