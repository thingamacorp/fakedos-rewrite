//! The Control Panel accessory: drawControlPanel 0x1000460a0, clicks from
//! dialogPressed 0x10003dbf0.

use super::*;

pub(super) struct Panel {
    key_click: bool,
    bell: bool,
    repeat_delay: f32,
    repeat_rate: f32,
    double_click: u8,
    colour: usize,
    rgb: [f32; 3],
    /// Which repeat slider follows the pointer.
    dragging: Option<usize>,
}
impl Default for Panel {
    fn default() -> Self {
        Self {
            key_click: true,
            bell: true,
            repeat_delay: 0.35,
            repeat_rate: 0.6,
            double_click: 3,
            colour: 0,
            rgb: [1.0; 3],
            dragging: None,
        }
    }
}

impl Gem {
    pub(super) fn panel_down(&mut self, x: i32, y: i32) {
        if rect(152, 84, 22, 22).has(x, y) {
            self.panel.dragging = None;
            self.dialog = None;
        } else if rect(168, 152, 101, 21).has(x, y) {
            self.panel.key_click ^= true;
            self.live.click |= self.panel.key_click;
        } else if rect(320, 152, 61, 21).has(x, y) {
            // The bell's 120 ms tone is not played here.
            self.panel.bell ^= true;
        } else if (280..=456).contains(&x) && (187..=201).contains(&y) {
            self.panel.dragging = Some(0);
            self.panel_drag(x);
        } else if (280..=456).contains(&x) && (213..=227).contains(&y) {
            self.panel.dragging = Some(1);
            self.panel_drag(x);
        } else if let Some(i) = (0..2).find(|&i| rect(224 + 32 * i, 278, 27, 27).has(x, y)) {
            self.panel.colour = i as usize;
        } else if let Some(n) = (0..5).find(|&n| rect(280 + 36 * n, 240, 29, 25).has(x, y)) {
            self.panel.double_click = n as u8 + 1;
        }
    }

    pub(super) fn panel_drag(&mut self, x: i32) {
        let value = ((x - 288) as f32 / 160.0).clamp(0.0, 1.0);
        match self.panel.dragging {
            Some(0) => self.panel.repeat_delay = value,
            Some(1) => self.panel.repeat_rate = value,
            _ => {}
        }
    }

    pub(super) fn panel_up(&mut self) {
        self.panel.dragging = None;
    }

    pub(super) fn draw_panel(&self, f: &mut Frame, font: &Font) {
        let p = &self.panel;
        f.rect(149, 81, 342, 258, WHITE);
        f.outline(149, 81, 342, 258, BLACK);
        for t in 0..2 {
            f.outline(152 + t, 84 + t, 336 - 2 * t, 252 - 2 * t, BLACK);
        }
        f.rect(152, 105, 336, 1, BLACK);
        f.rect(173, 84, 1, 21, BLACK);
        self.draw_art(f, "closer", 155, 87, false);
        f.text(font, "Control Panel", 278, 87, BLACK);

        let text = |f: &mut Frame, s: &str, x: i32, y: i32| {
            f.text(font, s, x, y, BLACK);
        };
        let boxed = |f: &mut Frame, x: i32, y: i32, w: i32, h: i32| f.outline(x, y, w, h, BLACK);

        let time = crate::machine::time_string();
        let hour: u32 = time.get(..2).and_then(|h| h.parse().ok()).unwrap_or(0);
        let shown = match hour % 12 {
            0 => 12,
            h => h,
        };
        let half = if hour < 12 { "AM" } else { "PM" };
        text(f, "Time", 168, 120);
        boxed(f, 208, 116, 90, 24);
        let clock = format!("{shown:02}:{} {half}", time.get(3..5).unwrap_or("00"));
        text(f, &clock, 216, 120);
        text(f, "Date", 320, 120);
        boxed(f, 360, 116, 90, 24);
        let (month, day) = today();
        text(f, &format!("{month:02}/{day:02}/87"), 368, 120);

        for (x, on, label) in [(168, p.key_click, "Key Click"), (320, p.bell, "Bell")] {
            boxed(f, x, 152, 20, 20);
            if on {
                f.rect(x + 3, 155, 14, 14, BLACK);
            }
            text(f, label, x + 28, 154);
        }
        text(f, "Repeat Delay", 168, 186);
        slider(f, rect(280, 187, 176, 14), p.repeat_delay);
        text(f, "Repeat Rate", 168, 212);
        slider(f, rect(280, 213, 176, 14), p.repeat_rate);

        text(f, "Double Click", 168, 244);
        for n in 1..=5 {
            let x = 280 + 36 * (n - 1);
            boxed(f, x, 240, 28, 24);
            text(f, &n.to_string(), x + 10, 244);
            if i32::from(p.double_click) == n {
                invert(f, rect(x + 1, 241, 26, 22));
            }
        }

        text(f, "Colors", 168, 284);
        for i in 0..2 {
            let x = 224 + 32 * i as i32;
            f.rect(x + 4, 282, 18, 18, if i == 0 { WHITE } else { BLACK });
            for t in 0..if p.colour == i { 2 } else { 1 } {
                boxed(f, x + t, 278 + t, 26 - 2 * t, 26 - 2 * t);
            }
        }
        for (i, label) in ["R", "G", "B"].iter().enumerate() {
            let x = 300 + 60 * i as i32;
            text(f, label, x, 284);
            slider(f, rect(x + 12, 285, 36, 14), p.rgb[i]);
        }
    }
}

/// drawSlider: a dithered track, a 1px frame around it and a white 16px thumb.
fn slider(f: &mut Frame, r: Rect, value: f32) {
    dither(f, r);
    f.outline(r.x - 1, r.y - 1, r.w + 2, r.h + 2, BLACK);
    let x = r.x + ((r.w - 16) as f32 * value).round() as i32;
    f.rect(x, r.y, 16, r.h, WHITE);
    f.outline(x, r.y, 16, r.h, BLACK);
}

/// Today's month and day (UTC, like the other fake clocks' date source).
fn today() -> (u64, u64) {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86_400);
    // Civil-from-days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (month, day)
}
