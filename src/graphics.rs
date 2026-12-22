use crate::screen::{Screen, PALETTE};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::Path,
    sync::Arc,
};

#[derive(Clone)]
pub struct Font {
    pub bits: Arc<Vec<u8>>,
    lookup: Arc<HashMap<char, usize>>,
    faces: Arc<BTreeMap<String, BTreeMap<String, Vec<String>>>>,
    active_face: Option<&'static str>,
    sprites: Arc<BTreeMap<String, Sprite>>,
}
pub struct Sprite {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<Option<[u8; 3]>>,
}
#[derive(serde::Deserialize)]
struct SpriteData {
    windows: BTreeMap<String, Vec<String>>,
    palette: Vec<[u8; 3]>,
}
impl Font {
    pub fn load(path: &Path) -> Result<Self, String> {
        let bits = fs::read(path.join("font.bin")).map_err(|e| {
            format!("Missing recovered font: {e}. Run python3 tools/export_reference.py")
        })?;
        if bits.len() != 4096 {
            return Err("font.bin must contain 256 8x16 glyphs".into());
        }
        let chars: Vec<String> =
            serde_json::from_slice(&fs::read(path.join("cp437.json")).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        let mut lookup = HashMap::new();
        for (i, c) in chars.iter().enumerate() {
            if let Some(c) = c.chars().next() {
                lookup.insert(c, i);
            }
        }
        // CP437 control cells have graphical meanings, not Unicode controls.
        for (i, c) in " ☺☻♥♦♣♠•◘○◙♂♀♪♫☼►◄↕‼¶§▬↨↑↓→←∟↔▲▼".chars().enumerate()
        {
            lookup.insert(c, i);
        }
        let faces = serde_json::from_slice(
            &fs::read(path.join("fonts.json"))
                .map_err(|e| format!("Missing recovered fonts: {e}. Run tools/recover_art.py"))?,
        )
        .map_err(|e| e.to_string())?;
        let data: SpriteData = serde_json::from_slice(
            &fs::read(path.join("sprites.json")).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let mut sprites = BTreeMap::new();
        for (name, rows) in data.windows {
            let width = rows.iter().map(String::len).max().unwrap_or(0) / 2;
            let height = rows.len();
            let mut pixels = vec![None; width * height];
            for (y, row) in rows.iter().enumerate() {
                for (x, pair) in row.as_bytes().chunks_exact(2).enumerate() {
                    if pair != b".." {
                        let value = u8::from_str_radix(
                            std::str::from_utf8(pair).map_err(|e| e.to_string())?,
                            16,
                        )
                        .map_err(|e| e.to_string())?;
                        pixels[y * width + x] = data.palette.get(value as usize).copied();
                    }
                }
            }
            sprites.insert(
                name,
                Sprite {
                    width,
                    height,
                    pixels,
                },
            );
        }
        Ok(Self {
            bits: Arc::new(bits),
            lookup: Arc::new(lookup),
            faces: Arc::new(faces),
            active_face: None,
            sprites: Arc::new(sprites),
        })
    }
    /// Empty glyphs, for tests that need geometry only.
    #[cfg(test)]
    pub fn blank() -> Self {
        Self {
            bits: Arc::new(vec![0; 4096]),
            lookup: Arc::default(),
            faces: Arc::default(),
            active_face: None,
            sprites: Arc::default(),
        }
    }
    pub fn face(&self, name: &'static str) -> Self {
        let mut font = self.clone();
        font.active_face = Some(name);
        font
    }
    pub fn sprite(&self, name: &str) -> Option<&Sprite> {
        self.sprites.get(name)
    }
    /// Advance used by `text` for the currently selected recovered face.
    pub fn text_width(&self, text: &str) -> i32 {
        let Some(table) = self.active_face.and_then(|face| self.faces.get(face)) else {
            return text.chars().count() as i32 * 8;
        };
        text.chars()
            .map(|ch| {
                let ch = if matches!(self.active_face, Some("c64" | "gem")) {
                    ch.to_ascii_uppercase()
                } else {
                    ch
                };
                table
                    .get(&ch.to_string())
                    .or_else(|| table.get("?"))
                    .map(|rows| rows.iter().map(String::len).max().unwrap_or(5) as i32 + 1)
                    .unwrap_or(8)
            })
            .sum()
    }
    /// An 8x8 glyph of the game font `face` (invFont 0x10006aba0, '#' = lit);
    /// characters it lacks are blank. Data recovered before that table was
    /// exported falls back to every other row of the text font (not original).
    pub fn glyph8x8(&self, face: &str, ch: char) -> [u8; 8] {
        let mut out = [0; 8];
        if let Some(table) = self.faces.get(face) {
            if let Some(rows) = table.get(&ch.to_string()).or_else(|| table.get(" ")) {
                for (bits, row) in out.iter_mut().zip(rows) {
                    for (x, dot) in row.bytes().take(8).enumerate() {
                        *bits |= u8::from(dot == b'#') << (7 - x);
                    }
                }
            }
        } else {
            let code = self.code(ch);
            for (y, bits) in out.iter_mut().enumerate() {
                *bits = self.bits[code * 16 + y * 2 + 1];
            }
        }
        out
    }
    fn code(&self, ch: char) -> usize {
        *self.lookup.get(&ch).unwrap_or(&63)
    }
}

pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}
impl Frame {
    pub fn sprite(&mut self, font: &Font, name: &str, x: i32, y: i32, scale: i32) {
        if let Some(sprite) = font.sprite(name) {
            for yy in 0..sprite.height {
                for xx in 0..sprite.width {
                    if let Some(color) = sprite.pixels[yy * sprite.width + xx] {
                        self.rect(
                            x + xx as i32 * scale,
                            y + yy as i32 * scale,
                            scale,
                            scale,
                            color,
                        );
                    }
                }
            }
        }
    }
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; width * height * 4],
        }
    }
    pub fn clear(&mut self, color: [u8; 3]) {
        for p in self.pixels.chunks_exact_mut(4) {
            p.copy_from_slice(&[color[0], color[1], color[2], 255]);
        }
    }
    pub fn pixel(&mut self, x: i32, y: i32, c: [u8; 3]) {
        if x >= 0 && y >= 0 && (x as usize) < self.width && (y as usize) < self.height {
            let n = (y as usize * self.width + x as usize) * 4;
            self.pixels[n..n + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: [u8; 3]) {
        for yy in y.max(0)..(y + h).min(self.height as i32) {
            for xx in x.max(0)..(x + w).min(self.width as i32) {
                self.pixel(xx, yy, c);
            }
        }
    }
    pub fn outline(&mut self, x: i32, y: i32, w: i32, h: i32, c: [u8; 3]) {
        self.rect(x, y, w, 1, c);
        self.rect(x, y + h - 1, w, 1, c);
        self.rect(x, y, 1, h, c);
        self.rect(x + w - 1, y, 1, h, c);
    }
    #[allow(clippy::too_many_arguments)] // Low-level blit primitive: explicit geometry/colors.
    pub fn glyph(
        &mut self,
        font: &Font,
        ch: char,
        x: i32,
        y: i32,
        scale_x: i32,
        fg: [u8; 3],
        bg: Option<[u8; 3]>,
    ) {
        let code = font.code(ch);
        for row in 0..16 {
            let bits = font.bits[code * 16 + row];
            for col in 0..8 {
                let color = if bits & (1 << (7 - col)) != 0 {
                    Some(fg)
                } else {
                    bg
                };
                if let Some(c) = color {
                    self.rect(x + col * scale_x, y + row as i32, scale_x, 1, c);
                }
            }
        }
    }
    pub fn text(&mut self, font: &Font, text: &str, x: i32, y: i32, fg: [u8; 3]) {
        if let Some(face) = font.active_face {
            let mut xx = x;
            for ch in text.chars() {
                xx += self.art_glyph(font, face, ch, xx, y, 1, 1, fg);
            }
            return;
        }
        for (i, ch) in text.chars().enumerate() {
            self.glyph(font, ch, x + i as i32 * 8, y, 1, fg, None);
        }
    }
    #[allow(clippy::too_many_arguments)] // Low-level blit primitive: independent X/Y scaling.
    pub fn art_glyph(
        &mut self,
        font: &Font,
        face: &str,
        ch: char,
        x: i32,
        y: i32,
        sx: i32,
        sy: i32,
        fg: [u8; 3],
    ) -> i32 {
        let Some(table) = font.faces.get(face) else {
            return 8 * sx;
        };
        let key = if face == "c64" || face == "gem" {
            ch.to_ascii_uppercase()
        } else {
            ch
        }
        .to_string();
        let Some(rows) = table.get(&key).or_else(|| table.get("?")) else {
            return 8 * sx;
        };
        for (yy, row) in rows.iter().enumerate() {
            for (xx, pixel) in row.chars().enumerate() {
                if pixel == '#' {
                    self.rect(x + xx as i32 * sx, y + yy as i32 * sy, sx, sy, fg);
                }
            }
        }
        (rows.iter().map(String::len).max().unwrap_or(5) as i32 + 1) * sx
    }
    pub fn screen(&mut self, font: &Font, screen: &Screen, blink: bool, c64: bool) {
        if c64 {
            // cmdBootC64 palette at 0x100187fb0; present() is 360x248,
            // with a 40x25 8x8 text area and 20px/24px borders.
            let bg = [66, 66, 231];
            let fg = [165, 165, 255];
            self.clear(fg);
            self.rect(20, 24, 320, 200, bg);
            for y in 0..screen.rows {
                for x in 0..screen.cols {
                    self.art_glyph(
                        font,
                        "c64",
                        screen.cells[y * screen.cols + x].ch,
                        20 + x as i32 * 8,
                        24 + y as i32 * 8,
                        1,
                        1,
                        fg,
                    );
                }
            }
            if blink && screen.cursor {
                self.rect(20 + screen.x as i32 * 8, 24 + screen.y as i32 * 8, 8, 8, fg);
            }
            return;
        }
        let sx = if screen.cols == 40 { 2 } else { 1 };
        for y in 0..screen.rows {
            for x in 0..screen.cols {
                let c = screen.cells[y * screen.cols + x];
                let fg = if c64 {
                    [124, 112, 218]
                } else {
                    PALETTE[c.fg.min(15) as usize]
                };
                let bg = if c64 {
                    [53, 40, 121]
                } else {
                    PALETTE[c.bg.min(15) as usize]
                };
                if c64 {
                    self.rect((x * 16) as i32, (y * 16) as i32, 16, 16, bg);
                    self.art_glyph(
                        font,
                        "c64",
                        c.ch,
                        (x * 16) as i32,
                        (y * 16) as i32,
                        2,
                        2,
                        fg,
                    );
                } else {
                    self.glyph(
                        font,
                        c.ch,
                        (x * 8 * sx) as i32,
                        (y * 16) as i32,
                        sx as i32,
                        fg,
                        Some(bg),
                    );
                }
            }
        }
        if screen.cursor && blink {
            self.rect(
                (screen.x * 8 * sx) as i32,
                (screen.y * 16 + 14) as i32,
                (8 * sx) as i32,
                2,
                if c64 {
                    [124, 112, 218]
                } else {
                    PALETTE[screen.fg.min(15) as usize]
                },
            );
        }
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let file = fs::File::create(path).map_err(|e| e.to_string())?;
        let mut encoder = png::Encoder::new(file, self.width as u32, self.height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer
            .write_image_data(&self.pixels)
            .map_err(|e| e.to_string())
    }
    /// QLSession windows, constructor 0x10007a7b0 (x,y,w,h on the 512x256 canvas) and colours set in
    /// startSuperBasic 0x100074370 (paper,ink): ch0 console (0,206,512,50) 0/4, ch1 (256,0,256,202)
    /// 2/7, ch2 (0,0,256,202) 7/2; ch1/ch2 have border width 1, colour 7. drawBorder 0x10011df80
    /// and cls 0x10011e1e0 use two horizontal pixels per border unit and one vertical pixel.
    /// startSuperBasic 0x10007445e initializes the windows in ch0, ch1, ch2 order. QL colours:
    /// 0 black,1 blue,2 red,3 magenta,4 green,5 cyan,6 yellow,7 white. Our Screen holds a single text grid, so the console
    /// shows its most recent five 85-column lines (the real console is 5 rows high).
    pub fn ql_screen(&mut self, font: &Font, screen: &Screen, blink: bool) {
        const QL: [[u8; 3]; 8] = [
            [0, 0, 0],
            [0, 0, 255],
            [255, 0, 0],
            [255, 0, 255],
            [0, 255, 0],
            [0, 255, 255],
            [255, 255, 0],
            [255, 255, 255],
        ];
        self.clear(QL[0]);
        self.rect(256, 0, 256, 202, QL[2]);
        self.rect(256, 0, 2, 202, QL[7]);
        self.rect(510, 0, 2, 202, QL[7]);
        self.rect(256, 0, 256, 1, QL[7]);
        self.rect(256, 201, 256, 1, QL[7]);
        self.rect(0, 0, 256, 202, QL[7]);
        let last = screen.y.min(screen.rows - 1);
        let first = (last + 1).saturating_sub(5);
        for (line, y) in (first..=last).enumerate() {
            for x in 0..screen.cols.min(85) {
                self.art_glyph(
                    font,
                    "ql",
                    screen.cells[y * screen.cols + x].ch,
                    x as i32 * 6,
                    206 + line as i32 * 10,
                    1,
                    1,
                    QL[4],
                );
            }
        }
        if blink && screen.cursor {
            self.rect(
                screen.x as i32 * 6,
                206 + (last - first) as i32 * 10,
                6,
                10,
                QL[4],
            );
        }
    }
    pub fn load_png(path: &Path) -> Result<Self, String> {
        let file = fs::File::open(path).map_err(|e| e.to_string())?;
        let mut decoder = png::Decoder::new(file);
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
        let mut data = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut data).map_err(|e| e.to_string())?;
        let mut frame = Self::new(info.width as usize, info.height as usize);
        let channels = info.color_type.samples();
        for (p, src) in frame
            .pixels
            .chunks_exact_mut(4)
            .zip(data[..info.buffer_size()].chunks_exact(channels))
        {
            let rgb = if channels < 3 {
                [src[0]; 3]
            } else {
                [src[0], src[1], src[2]]
            };
            p.copy_from_slice(&[
                rgb[0],
                rgb[1],
                rgb[2],
                if channels == 4 { src[3] } else { 255 },
            ]);
        }
        Ok(frame)
    }
    pub fn blit(&mut self, src: &Self, x: i32, y: i32) {
        for yy in 0..src.height {
            for xx in 0..src.width {
                let n = (yy * src.width + xx) * 4;
                self.pixel(
                    x + xx as i32,
                    y + yy as i32,
                    [src.pixels[n], src.pixels[n + 1], src.pixels[n + 2]],
                );
            }
        }
    }
}
