//! VGA text buffer, independent of the OS and renderer. Coordinates are zero-based.
pub const PALETTE: [[u8; 3]; 16] = [
    [0, 0, 0],
    [0, 0, 170],
    [0, 170, 0],
    [0, 170, 170],
    [170, 0, 0],
    [170, 0, 170],
    [170, 85, 0],
    [170, 170, 170],
    [85, 85, 85],
    [85, 85, 255],
    [85, 255, 85],
    [85, 255, 255],
    [255, 85, 85],
    [255, 85, 255],
    [255, 255, 85],
    [255, 255, 255],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub fg: u8,
    pub bg: u8,
}
impl Default for Cell {
    fn default() -> Self {
        Self {
            ch: ' ',
            fg: 7,
            bg: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Screen {
    pub cols: usize,
    pub rows: usize,
    pub cells: Vec<Cell>,
    pub x: usize,
    pub y: usize,
    pub fg: u8,
    pub bg: u8,
    pub cursor: bool,
}

impl Screen {
    pub fn new(cols: usize, rows: usize) -> Self {
        assert!(cols > 0 && rows > 0);
        Self {
            cols,
            rows,
            cells: vec![Cell::default(); cols * rows],
            x: 0,
            y: 0,
            fg: 7,
            bg: 0,
            cursor: true,
        }
    }
    pub fn clear(&mut self) {
        self.cells.fill(Cell {
            ch: ' ',
            fg: self.fg,
            bg: self.bg,
        });
        self.x = 0;
        self.y = 0;
    }
    pub fn resize(&mut self, cols: usize, rows: usize) {
        assert!(cols > 0 && rows > 0);
        self.cols = cols;
        self.rows = rows;
        self.cells = vec![
            Cell {
                ch: ' ',
                fg: self.fg,
                bg: self.bg
            };
            cols * rows
        ];
        self.x = 0;
        self.y = 0;
    }
    pub fn goto(&mut self, x: usize, y: usize) {
        self.x = x.min(self.cols - 1);
        self.y = y.min(self.rows - 1);
    }
    pub fn at(&mut self, x: usize, y: usize, text: &str, fg: u8, bg: u8) {
        for (i, ch) in text.chars().enumerate() {
            if x + i < self.cols && y < self.rows {
                self.cells[y * self.cols + x + i] = Cell { ch, fg, bg };
            }
        }
    }
    pub fn newline(&mut self) {
        self.x = 0;
        if self.y + 1 == self.rows {
            self.cells.copy_within(self.cols.., 0);
            let start = (self.rows - 1) * self.cols;
            self.cells[start..].fill(Cell {
                ch: ' ',
                fg: self.fg,
                bg: self.bg,
            });
        } else {
            self.y += 1;
        }
    }
    pub fn put(&mut self, ch: char) {
        match ch {
            '\r' => self.x = 0,
            '\n' => self.newline(),
            '\u{8}' => {
                if self.x > 0 {
                    self.x -= 1;
                    self.cells[self.y * self.cols + self.x].ch = ' ';
                }
            }
            '\t' => {
                let count = 8 - self.x % 8;
                for _ in 0..count {
                    self.put(' ');
                }
            }
            _ => {
                self.cells[self.y * self.cols + self.x] = Cell {
                    ch,
                    fg: self.fg,
                    bg: self.bg,
                };
                self.x += 1;
                if self.x == self.cols {
                    self.newline();
                }
            }
        }
    }
    pub fn write(&mut self, text: &str) {
        for ch in text.chars() {
            self.put(ch);
        }
    }
    pub fn writeln(&mut self, text: &str) {
        self.write(text);
        self.newline();
    }
    pub fn text(&self) -> String {
        self.cells
            .chunks(self.cols)
            .map(|row| {
                row.iter()
                    .map(|c| c.ch)
                    .collect::<String>()
                    .trim_end()
                    .to_owned()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
    pub fn border(&mut self, x: usize, y: usize, w: usize, h: usize, title: &str) {
        if w < 2 || h < 2 {
            return;
        }
        self.at(x, y, &format!("╔{}╗", "═".repeat(w - 2)), 15, 1);
        self.at(x, y + h - 1, &format!("╚{}╝", "═".repeat(w - 2)), 15, 1);
        for yy in y + 1..y + h - 1 {
            self.at(x, yy, &format!("║{}║", " ".repeat(w - 2)), 15, 1);
        }
        self.at(x + 2, y, title, 14, 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wrapping_and_scroll() {
        let mut s = Screen::new(3, 2);
        s.write("abcdef");
        assert_eq!(s.text(), "def\n");
        assert_eq!((s.x, s.y), (0, 1));
    }
    #[test]
    fn backspace_no_underflow() {
        let mut s = Screen::new(80, 25);
        s.put('\u{8}');
        assert_eq!(s.x, 0);
    }
    #[test]
    fn cursor_clamped() {
        let mut s = Screen::new(80, 25);
        s.goto(999, 999);
        assert_eq!((s.x, s.y), (79, 24));
    }
}
