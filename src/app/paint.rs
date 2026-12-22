//! Alpha-blended drawing on a [`Frame`] for the application windows: a stand-in for
//! the AppKit and Core Graphics calls the original makes. Coordinates are logical
//! pixels with y pointing down (the original's monitor view is flipped too).
use crate::graphics::{Font, Frame};

pub type Rgb = [u8; 3];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn inset(self, d: f32) -> Self {
        Self::new(self.x + d, self.y + d, self.w - 2.0 * d, self.h - 2.0 * d)
    }
    pub fn offset(self, dx: f32, dy: f32) -> Self {
        Self::new(self.x + dx, self.y + dy, self.w, self.h)
    }
    pub fn max_x(self) -> f32 {
        self.x + self.w
    }
    pub fn max_y(self) -> f32 {
        self.y + self.h
    }
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.max_x() && y >= self.y && y < self.max_y()
    }
    /// Signed distance from a point to the edge of this rectangle with elliptical
    /// corners of radii `rx`, `ry` (negative inside). Approximate inside the corners.
    pub fn distance(self, x: f32, y: f32, rx: f32, ry: f32) -> f32 {
        let (rx, ry) = (
            rx.min(self.w / 2.0).max(0.001),
            ry.min(self.h / 2.0).max(0.001),
        );
        let dx = (x - (self.x + self.w / 2.0)).abs() - (self.w / 2.0 - rx);
        let dy = (y - (self.y + self.h / 2.0)).abs() - (self.h / 2.0 - ry);
        if dx > 0.0 && dy > 0.0 {
            ((dx / rx).hypot(dy / ry) - 1.0) * rx.min(ry)
        } else {
            (dx - rx).max(dy - ry)
        }
    }
}

/// Source-over compositing of `c` with opacity `a` onto one pixel.
pub fn blend(f: &mut Frame, x: i32, y: i32, c: Rgb, a: f32) {
    if a <= 0.0 || x < 0 || y < 0 || x as usize >= f.width || y as usize >= f.height {
        return;
    }
    let a = a.min(1.0);
    let n = (y as usize * f.width + x as usize) * 4;
    let p = &mut f.pixels[n..n + 4];
    let under = f32::from(p[3]) / 255.0 * (1.0 - a);
    let out = a + under;
    for i in 0..3 {
        p[i] = ((f32::from(c[i]) * a + f32::from(p[i]) * under) / out).round() as u8;
    }
    p[3] = (out * 255.0).round() as u8;
}

/// Call `shade(x, y)` for every pixel centre within `area`.
pub fn shade(f: &mut Frame, area: Rect, mut shade: impl FnMut(f32, f32) -> Option<(Rgb, f32)>) {
    let x0 = area.x.floor().max(0.0) as i32;
    let y0 = area.y.floor().max(0.0) as i32;
    let x1 = (area.max_x().ceil() as i32).min(f.width as i32);
    let y1 = (area.max_y().ceil() as i32).min(f.height as i32);
    for y in y0..y1 {
        for x in x0..x1 {
            if let Some((c, a)) = shade(x as f32 + 0.5, y as f32 + 0.5) {
                blend(f, x, y, c, a);
            }
        }
    }
}

pub fn coverage(distance: f32) -> f32 {
    (0.5 - distance).clamp(0.0, 1.0)
}

pub fn fill_round(f: &mut Frame, r: Rect, rx: f32, ry: f32, c: Rgb, a: f32) {
    shade(f, r, |x, y| {
        Some((c, a * coverage(r.distance(x, y, rx, ry))))
    });
}
pub fn fill(f: &mut Frame, r: Rect, c: Rgb, a: f32) {
    fill_round(f, r, 0.0, 0.0, c, a);
}
/// A `width` wide line just inside the rounded rectangle.
pub fn stroke_round(f: &mut Frame, r: Rect, radius: f32, width: f32, c: Rgb, a: f32) {
    shade(f, r, |x, y| {
        let d = r.distance(x, y, radius, radius);
        Some((c, a * (coverage(d) - coverage(d + width))))
    });
}
/// A soft shadow or glow around a rounded rectangle, `blur` wide (as `NSShadow`).
pub fn glow(f: &mut Frame, r: Rect, rx: f32, ry: f32, blur: f32, c: Rgb, a: f32) {
    shade(f, r.inset(-blur), |x, y| {
        let t = (0.5 - r.distance(x, y, rx, ry) / blur).clamp(0.0, 1.0);
        Some((c, a * t * t * (3.0 - 2.0 * t)))
    });
}

/// Piecewise linear colour of a gradient at `t`.
pub fn mix(stops: &[(f32, Rgb, f32)], t: f32) -> (Rgb, f32) {
    let first = stops[0];
    if t <= first.0 {
        return (first.1, first.2);
    }
    for w in stops.windows(2) {
        let ((t0, c0, a0), (t1, c1, a1)) = (w[0], w[1]);
        if t <= t1 {
            let k = (t - t0) / (t1 - t0).max(f32::EPSILON);
            let c = [0, 1, 2].map(|i| (f32::from(c0[i]) * (1.0 - k) + f32::from(c1[i]) * k) as u8);
            return (c, a0 + (a1 - a0) * k);
        }
    }
    let last = stops[stops.len() - 1];
    (last.1, last.2)
}

pub fn disc(f: &mut Frame, cx: f32, cy: f32, radius: f32, c: Rgb, a: f32) {
    let r = Rect::new(cx - radius, cy - radius, radius * 2.0, radius * 2.0);
    fill_round(f, r, radius, radius, c, a);
}

/// Text in the recovered VGA font, at any size. `size` 1.0 is 8x16 per character.
/// The original uses the system font; this is the rewrite's substitute.
pub fn text(f: &mut Frame, font: &Font, s: &str, x: f32, y: f32, size: f32, c: Rgb, a: f32) {
    let mut cell = Frame::new(8, 16);
    let (x, y) = (x.round(), y.round());
    for (i, ch) in printable(s).chars().enumerate() {
        cell.clear([0, 0, 0]);
        cell.glyph(font, ch, 0, 0, 1, [255; 3], None);
        let left = x + i as f32 * 8.0 * size;
        let area = Rect::new(left, y, 8.0 * size, 16.0 * size);
        shade(f, area, |px, py| {
            // 4x4 samples per pixel keep fractional sizes even.
            let mut lit = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    let gx = (px - 0.5 + (sx as f32 + 0.5) / 4.0 - left) / size;
                    let gy = (py - 0.5 + (sy as f32 + 0.5) / 4.0 - y) / size;
                    if (0.0..8.0).contains(&gx)
                        && (0.0..16.0).contains(&gy)
                        && cell.pixels[(gy as usize * 8 + gx as usize) * 4] != 0
                    {
                        lit += 1;
                    }
                }
            }
            Some((c, a * lit as f32 / 16.0))
        });
    }
}

pub fn text_width(s: &str, size: f32) -> f32 {
    printable(s).chars().count() as f32 * 8.0 * size
}

/// Replace typographic characters CP437 lacks.
pub fn printable(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '’' | '‘' => '\'',
            '“' | '”' => '"',
            '…' => '.',
            '©' => 'c',
            '—' => '-',
            c => c,
        })
        .collect()
}

/// Greedy word wrap to `width` characters, keeping explicit newlines.
pub fn wrap(s: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    for paragraph in s.split('\n') {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
                out.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        out.push(line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blending_over_transparent_and_opaque_pixels() {
        let mut f = Frame::new(2, 1);
        blend(&mut f, 0, 0, [200, 100, 0], 0.5);
        assert_eq!(&f.pixels[..4], &[200, 100, 0, 128]);
        f.clear([0, 0, 0]);
        blend(&mut f, 1, 0, [200, 100, 0], 0.5);
        assert_eq!(&f.pixels[4..], &[100, 50, 0, 255]);
    }

    #[test]
    fn rounded_corners_and_wrapping() {
        let r = Rect::new(0.0, 0.0, 100.0, 50.0);
        assert!(r.distance(1.0, 1.0, 20.0, 20.0) > 0.0);
        assert!(r.distance(50.0, 25.0, 20.0, 20.0) < 0.0);
        assert_eq!(wrap("aa bb cc\ndd", 5), ["aa bb", "cc", "dd"]);
    }
}
