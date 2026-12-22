//! The decorative CRT monitor of the welcome and About windows (`CRTMonitorView`,
//! `CRTGlassView`, `CRTPowerButton`). Geometry and colours are from `draw`
//! (0x100029390), `layout` (0x100014790), `makeOverlay` (0x10002b000), the button's
//! `draw` (0x10002b77d) and `CRTArt`. Shadows, blurs, the afterglow dot and the
//! timing curves are approximations of Core Graphics.
use super::{
    demo::Demo,
    paint::{self, Rect, Rgb},
};
use crate::graphics::{Font, Frame};
use ab_glyph::{Font as _, FontVec, ScaleFont};
use std::{path::Path, time::Instant};

/// `CRTMonitorView(width:)` 460 (0x100004ca1, 0x100109cc8).
pub const WIDTH: f32 = 460.0;
/// (width - 50) * 3/4 + 26 + 9.6 + 32.8 + 12.8 (0x100028f10..).
pub const HEIGHT: f32 = 388.7;
/// The picture: the case inset by 1, then by 24, 4:3.
const SCREEN: Rect = Rect::new(25.0, 25.0, 410.0, 307.5);

const CASE_TOP: Rgb = [38, 43, 38];
const CASE_BOTTOM: Rgb = [20, 24, 20];
const CASE_RING: Rgb = [49, 56, 49];
const TUBE_RING: Rgb = [11, 13, 11];
const TUBE_GLOW: Rgb = [0, 255, 65];
const CHIN_TEXT: Rgb = [111, 124, 111];
const BUTTON_TOP: Rgb = [43, 49, 43];
const BUTTON_BOTTOM: Rgb = [26, 30, 26];
const BUTTON_BORDER: Rgb = [59, 68, 59];
const BUTTON_EDGE: Rgb = [11, 13, 11];
const BUTTON_TEXT: Rgb = [139, 151, 139];
const BUTTON_TEXT_HOVER: Rgb = [181, 194, 181];
const LED_ON: Rgb = [0, 255, 65];
const LED_OFF: Rgb = [28, 42, 31];
const BEAM: Rgb = [200, 255, 210];
/// `labelFont` size and kerning (0x100014474, 0x100029c.. kern 1.972).
const LABEL_SIZE: f32 = 19.72;
const LABEL_KERN: f32 = 1.972;

/// Power animation lengths (`animateOn` 0x10001603c, `animateOff` 0x10001720b).
const ON_SECONDS: f32 = 0.75;
const OFF_SECONDS: f32 = 0.55;

/// The original's VT323 for the two labels, from the user's copy of the app;
/// without it the VGA font is used.
pub struct Label(Option<FontVec>);

impl Label {
    pub fn load(assets: &Path) -> Self {
        Self(
            std::fs::read(assets.join("VT323-Regular.ttf"))
                .ok()
                .and_then(|bytes| FontVec::try_from_vec(bytes).ok()),
        )
    }

    fn scale(font: &FontVec) -> f32 {
        // AppKit sizes are per em, ab_glyph's per ascent-to-descent height.
        LABEL_SIZE * font.height_unscaled() / font.units_per_em().unwrap_or(1000.0)
    }

    pub fn width(&self, s: &str) -> f32 {
        match &self.0 {
            Some(font) => {
                let scaled = font.as_scaled(Self::scale(font));
                s.chars()
                    .map(|c| scaled.h_advance(font.glyph_id(c)) + LABEL_KERN)
                    .sum()
            }
            None => s.chars().count() as f32 * (8.0 + LABEL_KERN),
        }
    }

    /// Draw `s` with its left edge at `x`, centred vertically on `cy`.
    fn draw(&self, f: &mut Frame, vga: &Font, s: &str, x: f32, cy: f32, color: Rgb) {
        let Some(font) = &self.0 else {
            for (i, c) in s.chars().enumerate() {
                let x = x + i as f32 * (8.0 + LABEL_KERN);
                paint::text(f, vga, &c.to_string(), x, cy - 8.0, 1.0, color, 1.0);
            }
            return;
        };
        let scale = Self::scale(font);
        let scaled = font.as_scaled(scale);
        let baseline = cy + (scaled.ascent() + scaled.descent()) / 2.0;
        let mut pen = x;
        for c in s.chars() {
            let id = font.glyph_id(c);
            let glyph = id.with_scale_and_position(scale, ab_glyph::point(pen, baseline));
            if let Some(outline) = font.outline_glyph(glyph) {
                let bounds = outline.px_bounds();
                outline.draw(|gx, gy, a| {
                    paint::blend(
                        f,
                        bounds.min.x as i32 + gx as i32,
                        bounds.min.y as i32 + gy as i32,
                        color,
                        a,
                    );
                });
            }
            pen += scaled.h_advance(id) + LABEL_KERN;
        }
    }
}

/// Keyframes: the value at `t` in 0..1.
fn keys(times: &[f32], values: &[f32], t: f32) -> f32 {
    for i in 1..times.len() {
        if t <= times[i] {
            let k = ((t - times[i - 1]) / (times[i] - times[i - 1])).clamp(0.0, 1.0);
            // GUESS: ease in and out for the original's timing functions.
            let k = k * k * (3.0 - 2.0 * k);
            return values[i - 1] + (values[i] - values[i - 1]) * k;
        }
    }
    values[values.len() - 1]
}

pub struct Monitor {
    pub demo: Demo,
    powered: bool,
    /// When the last power switch happened; `None` without animation.
    switched: Option<Instant>,
    pub hover: bool,
    /// Origin of the cursor blink.
    created: Instant,
    label: Label,
    /// Scanlines, sheen, vignette and inner shadow over the picture.
    overlay: Frame,
}

impl Monitor {
    pub fn new(label: Label, powered: bool, now: Instant, seed: u64) -> Self {
        Self {
            demo: Demo::new(now, seed),
            powered,
            switched: None,
            hover: false,
            created: now,
            label,
            overlay: overlay(),
        }
    }

    pub fn powered(&self) -> bool {
        self.powered
    }

    pub fn set_power(&mut self, on: bool, now: Instant) {
        if on == self.powered {
            return;
        }
        self.powered = on;
        self.switched = Some(now);
        if on {
            // powerOn clears the screen and starts the demo over (0x1000140d0).
            self.demo.restart(now);
        }
    }

    pub fn show_history(&mut self, text: &str, now: Instant) {
        self.set_power(true, now);
        self.demo.show_history(now, text);
    }

    /// The POWER button, relative to the monitor's top left corner.
    pub fn button(&self) -> Rect {
        let w = self.label.width("POWER").ceil() + 27.4 + 9.6 + 1.0;
        Rect::new(SCREEN.max_x() - 4.8 - w, SCREEN.max_y() + 9.6, w, 32.8)
    }

    /// A click at monitor coordinates.
    pub fn click(&mut self, x: f32, y: f32, now: Instant) {
        if self.button().contains(x, y) {
            self.set_power(!self.powered, now);
        } else if SCREEN.contains(x, y) {
            self.demo.answer(now);
        }
    }

    pub fn tick(&mut self, now: Instant) {
        if self.powered {
            self.demo.tick(now);
        }
    }

    pub fn render(&self, f: &mut Frame, vga: &Font, x: f32, y: f32, now: Instant) {
        let case = Rect::new(x, y, WIDTH, HEIGHT);
        // Drop shadow: black 0.7, blur 60, 24 down (0x100028fd8..).
        paint::glow(f, case.offset(0.0, 24.0), 23.4, 23.4, 60.0, [0; 3], 0.7);
        paint::fill_round(f, case, 23.4, 23.4, CASE_RING, 1.0);
        self.case_face(f, case.inset(1.0));
        let screen = SCREEN.offset(x, y);
        let tube = screen.inset(-3.0);
        paint::glow(f, tube, 19.0, 23.8, 28.0, TUBE_GLOW, 0.14);
        paint::fill_round(f, tube, 19.0, 23.8, TUBE_RING, 1.0);
        self.label.draw(
            f,
            vga,
            "FAKEDOS VGA",
            screen.x + 4.8,
            screen.max_y() + 25.0,
            CHIN_TEXT,
        );
        self.glass(f, vga, screen, now);
        self.power_button(f, vga, self.button().offset(x, y));
    }

    fn case_face(&self, f: &mut Frame, r: Rect) {
        // NSGradient at 80 degrees, locations 0, 0.7, 1 (0x1001835a8).
        let (dx, dy) = (80f32.to_radians().cos(), 80f32.to_radians().sin());
        let length = r.w * dx + r.h * dy;
        let stops = [
            (0.0, CASE_TOP, 1.0),
            (0.7, CASE_BOTTOM, 1.0),
            (1.0, CASE_BOTTOM, 1.0),
        ];
        paint::shade(f, r, |px, py| {
            let t = ((px - r.x) * dx + (py - r.y) * dy) / length;
            let (c, _) = paint::mix(&stops, t);
            Some((c, paint::coverage(r.distance(px, py, 22.4, 22.4))))
        });
        // The lit top edge: inside the face but not inside it moved down by 1.
        let lower = r.offset(0.0, 1.0);
        paint::shade(f, Rect::new(r.x, r.y, r.w, 22.4), |px, py| {
            let edge = paint::coverage(r.distance(px, py, 22.4, 22.4))
                - paint::coverage(lower.distance(px, py, 22.4, 22.4));
            Some(([255; 3], 0.07 * edge))
        });
    }

    fn glass(&self, f: &mut Frame, vga: &Font, screen: Rect, now: Instant) {
        let age = self
            .switched
            .map(|at| now.saturating_duration_since(at).as_secs_f32());
        // Size of the picture (as a fraction) and the white flash over it.
        let (sx, sy, flash) = match (self.powered, age) {
            (true, Some(a)) if a < ON_SECONDS => {
                let t = a / ON_SECONDS;
                (
                    keys(&[0.0, 0.3, 0.65, 1.0], &[0.015, 1.0, 1.0, 1.0], t),
                    keys(&[0.0, 0.3, 0.65, 1.0], &[0.006, 0.006, 1.02, 1.0], t),
                    keys(&[0.0, 0.3, 1.0], &[1.0, 1.0, 0.0], t),
                )
            }
            (false, Some(a)) if a < OFF_SECONDS => {
                let t = a / OFF_SECONDS;
                (
                    keys(&[0.0, 0.45, 0.78, 1.0], &[1.0, 1.0, 0.015, 0.0001], t),
                    keys(&[0.0, 0.45, 0.78, 1.0], &[1.0, 0.006, 0.006, 0.0001], t),
                    keys(&[0.0, 0.45, 0.78, 1.0], &[0.0, 1.0, 1.0, 0.0], t),
                )
            }
            (true, _) => (1.0, 1.0, 0.0),
            (false, _) => return,
        };
        let picture = Rect::new(
            screen.x + screen.w * (1.0 - sx) / 2.0,
            screen.y + screen.h * (1.0 - sy) / 2.0,
            screen.w * sx,
            screen.h * sy,
        );
        let mut text = Frame::new(640, 400);
        let blink = now.saturating_duration_since(self.created).as_millis() % 1000 < 500;
        text.screen(vga, &self.demo.screen, blink, false);
        let sample = |u: f32, v: f32| {
            let (u, v) = (u.clamp(0.0, 639.0), v.clamp(0.0, 399.0));
            let (x0, y0) = (u as usize, v as usize);
            let (fx, fy) = (u - x0 as f32, v - y0 as f32);
            let at = |x: usize, y: usize, i: usize| {
                f32::from(text.pixels[(y.min(399) * 640 + x.min(639)) * 4 + i])
            };
            [0, 1, 2].map(|i| {
                let top = at(x0, y0, i) * (1.0 - fx) + at(x0 + 1, y0, i) * fx;
                let bottom = at(x0, y0 + 1, i) * (1.0 - fx) + at(x0 + 1, y0 + 1, i) * fx;
                (top * (1.0 - fy) + bottom * fy) as u8
            })
        };
        paint::shade(f, picture, |px, py| {
            let c = sample(
                (px - picture.x) / picture.w * 640.0 - 0.5,
                (py - picture.y) / picture.h * 400.0 - 0.5,
            );
            Some((c, paint::coverage(screen.distance(px, py, 16.0, 20.8))))
        });
        if flash > 0.0 {
            paint::glow(f, picture, 2.0, 2.0, 14.0, BEAM, flash * 0.6);
            paint::fill_round(f, picture, 2.0, 2.0, [230, 255, 236], flash);
        }
        if sx >= 1.0 {
            composite(f, &self.overlay, screen.x, screen.y);
        }
    }

    fn power_button(&self, f: &mut Frame, vga: &Font, r: Rect) {
        let face = Rect::new(r.x, r.y, r.w, 30.8);
        paint::fill_round(f, face.offset(0.0, 2.0), 4.0, 4.0, BUTTON_EDGE, 1.0);
        let stops = [(0.0, BUTTON_TOP, 1.0), (1.0, BUTTON_BOTTOM, 1.0)];
        paint::shade(f, face, |px, py| {
            let (c, _) = paint::mix(&stops, (py - face.y) / face.h);
            Some((c, paint::coverage(face.distance(px, py, 4.0, 4.0))))
        });
        paint::stroke_round(f, face, 4.0, 1.0, BUTTON_BORDER, 1.0);
        let led = Rect::new(face.x + 9.6, face.y + face.h / 2.0 - 4.4, 8.8, 8.8);
        if self.powered {
            paint::glow(f, led, 4.4, 4.4, 14.0, LED_ON, 0.6);
            paint::glow(f, led, 4.4, 4.4, 6.0, LED_ON, 1.0);
            paint::fill_round(f, led, 4.4, 4.4, LED_ON, 1.0);
        } else {
            paint::fill_round(f, led, 4.4, 4.4, LED_OFF, 1.0);
        }
        let color = if self.hover {
            BUTTON_TEXT_HOVER
        } else {
            BUTTON_TEXT
        };
        self.label.draw(
            f,
            vga,
            "POWER",
            led.max_x() + 8.0,
            face.y + face.h / 2.0,
            color,
        );
    }
}

fn composite(dst: &mut Frame, src: &Frame, x: f32, y: f32) {
    for (i, p) in src.pixels.chunks_exact(4).enumerate() {
        let (sx, sy) = ((i % src.width) as i32, (i / src.width) as i32);
        paint::blend(
            dst,
            x as i32 + sx,
            y as i32 + sy,
            [p[0], p[1], p[2]],
            f32::from(p[3]) / 255.0,
        );
    }
}

/// `makeOverlay` (0x10002b000): a 1 pt line every 3 (black 0.12), a sheen (white
/// 0.05 to 0 at 0.45 of an ellipse), a vignette (black to 0.3 from 0.6 on) and an
/// inner shadow (black 0.6, blur 20).
fn overlay() -> Frame {
    let (w, h) = (SCREEN.w, SCREEN.h);
    let mut f = Frame::new(w.ceil() as usize, h.ceil() as usize);
    let all = Rect::new(0.0, 0.0, w, h);
    paint::shade(&mut f, all, |_, y| {
        (y as u32 % 3 == 0).then_some(([0; 3], 0.12))
    });
    paint::shade(&mut f, all, |x, y| {
        let t = ((x - 0.5 * w) / (0.79 * w)).hypot((y - 0.45 * h) / (0.71 * h));
        Some(([255; 3], 0.05 * (1.0 - t / 0.45).max(0.0)))
    });
    paint::shade(&mut f, all, |x, y| {
        let d = ((x - 0.5 * w) / (0.5 * w)).hypot((y - 0.5 * h) / (0.5 * h));
        let t = d / std::f32::consts::SQRT_2;
        Some(([0; 3], 0.3 * ((t - 0.6) / 0.4).clamp(0.0, 1.0)))
    });
    paint::shade(&mut f, all, |x, y| {
        let inside = -all.distance(x, y, 16.0, 20.8);
        Some(([0; 3], 0.6 * (1.0 - inside / 20.0).clamp(0.0, 1.0).powi(2)))
    });
    // Outside the rounded mask there is no picture to shade.
    for (i, p) in f.pixels.chunks_exact_mut(4).enumerate() {
        let (x, y) = (
            (i % w.ceil() as usize) as f32,
            (i / w.ceil() as usize) as f32,
        );
        let cover = paint::coverage(all.distance(x + 0.5, y + 0.5, 16.0, 20.8));
        p[3] = (f32::from(p[3]) * cover) as u8;
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_button_toggles_and_sits_in_the_chin() {
        let now = Instant::now();
        let mut m = Monitor::new(Label(None), true, now, 1);
        let b = m.button();
        assert!(b.y > SCREEN.max_y() && b.max_y() < HEIGHT && b.max_x() < SCREEN.max_x());
        m.click(b.x + 3.0, b.y + 3.0, now);
        assert!(!m.powered());
        m.click(b.x + 3.0, b.y + 3.0, now);
        assert!(m.powered());
        assert_eq!(keys(&[0.0, 0.5, 1.0], &[1.0, 3.0, 5.0], 0.5), 3.0);
    }
}
