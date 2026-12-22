//! The scripted pointer of the Windows 95 and GEM demos. Both desktops resolve their
//! own targets; this module plays waits, glides, clicks and drags.
//! GEM: glide 0x100047db0; Windows 95: glide 0x1000a8490, ghostClick 0x1000a8850.

use std::{
    collections::VecDeque,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// `max((10 - warp) / 9, 0.25) * ms`: the timing of ghost waits, glides and boot pictures.
pub fn ghost_time(ms: u64, warp: u8) -> Duration {
    let factor = (f64::from(10 - warp.min(10)) / 9.0).max(0.25);
    Duration::from_secs_f64(ms as f64 * factor / 1000.0)
}

#[derive(Clone, Copy)]
pub struct Rng(u64);
impl Rng {
    pub fn new() -> Self {
        let t = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64);
        Self(t.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n.max(1)
    }
    /// `base - spread ..= base + spread`.
    pub fn near(&mut self, base: i32, spread: i32) -> i32 {
        base - spread + self.below(2 * spread as u64 + 1) as i32
    }
    fn unit(&mut self) -> f64 {
        self.below(1 << 32) as f64 / (1u64 << 32) as f64
    }
}
impl Default for Rng {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step<T> {
    Wait(u64),
    Move(T),
    Click,
    DoubleClick,
    /// Press, glide by (dx, dy) in 1200 ms, release.
    Drag(i32, i32),
    /// Windows 95 only: close the open menus, or else the dialog.
    Dismiss,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event<T> {
    /// Resolve this target and call [`Script::glide`], or ignore it to skip the move.
    Target(T),
    Move(i32, i32),
    /// Left button pressed; the argument is the click count.
    Down(u8),
    Up,
    Dismiss,
    Finished,
}

/// How long a glide over `distance` pixels takes (before warp scaling).
#[derive(Clone, Copy)]
pub struct Timing {
    pub base: f64,
    pub min: f64,
    pub max: f64,
}

enum Micro {
    Down(u8),
    Up,
    /// Not warp scaled.
    Pause(u64),
    Drag(i32, i32),
}

struct Glide {
    from: (f64, f64),
    control: (f64, f64),
    to: (f64, f64),
    start: Instant,
    length: Duration,
}

pub struct Script<T> {
    steps: VecDeque<Step<T>>,
    micro: VecDeque<Micro>,
    glide: Option<Glide>,
    until: Option<Instant>,
    pub pos: (i32, i32),
    timing: Timing,
    warp: u8,
    pub rng: Rng,
    /// Set on the first poll: input is ignored for 0.4 s after it.
    started: Option<Instant>,
    /// Accumulated |dx| + |dy| of the user's pointer.
    moved: i32,
    last_user: Option<(i32, i32)>,
}

impl<T: Clone> Script<T> {
    pub fn new(steps: Vec<Step<T>>, start: (i32, i32), timing: Timing, warp: u8) -> Self {
        Self {
            steps: steps.into(),
            micro: VecDeque::new(),
            glide: None,
            until: None,
            pos: start,
            timing,
            warp,
            rng: Rng::new(),
            started: None,
            moved: 0,
            last_user: None,
        }
    }

    pub fn extend(&mut self, steps: impl IntoIterator<Item = Step<T>>) {
        self.steps.extend(steps);
    }

    /// detectTakeover (GEM 0x10003bda0, Windows 95 0x10009aec0): nothing counts for 0.4 s.
    pub fn armed(&self, now: Instant) -> bool {
        self.started
            .is_some_and(|t| now.saturating_duration_since(t) >= Duration::from_millis(400))
    }

    /// The user's pointer moved; true once it has moved more than 4 pixels in total.
    pub fn user_moved(&mut self, x: i32, y: i32, now: Instant) -> bool {
        let last = self.last_user.replace((x, y));
        if let (Some((px, py)), true) = (last, self.armed(now)) {
            self.moved += (x - px).abs() + (y - py).abs();
        }
        self.moved > 4
    }

    /// Start moving to `to`, along a quadratic curve bent by up to 18% of the distance.
    pub fn glide(&mut self, to: (i32, i32), now: Instant) {
        self.glide_for(to, now, None);
    }

    fn glide_for(&mut self, to: (i32, i32), now: Instant, fixed: Option<u64>) {
        let from = (f64::from(self.pos.0), f64::from(self.pos.1));
        let to = (f64::from(to.0), f64::from(to.1));
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let distance = dx.hypot(dy);
        if distance < 1.0 {
            return;
        }
        let ms = fixed.map_or_else(
            || (1.1 * distance + self.timing.base).clamp(self.timing.min, self.timing.max),
            |ms| ms as f64,
        );
        let bend = distance * (self.rng.unit() * 0.36 - 0.18);
        let control = (
            (from.0 + to.0) / 2.0 - dy / distance * bend,
            (from.1 + to.1) / 2.0 + dx / distance * bend,
        );
        self.glide = Some(Glide {
            from,
            control,
            to,
            start: now,
            length: ghost_time(ms as u64, self.warp).max(Duration::from_millis(50)),
        });
    }

    /// The next thing to do at `now`; `None` while waiting or gliding between updates.
    pub fn poll(&mut self, now: Instant) -> Option<Event<T>> {
        self.started.get_or_insert(now);
        if let Some(g) = &self.glide {
            let t = (now.saturating_duration_since(g.start).as_secs_f64() / g.length.as_secs_f64())
                .min(1.0);
            let s = t * t * (3.0 - 2.0 * t);
            let at = |a: f64, b: f64, c: f64| {
                (a * (1.0 - s) * (1.0 - s) + b * 2.0 * s * (1.0 - s) + c * s * s).round() as i32
            };
            let pos = (
                at(g.from.0, g.control.0, g.to.0).clamp(0, 639),
                at(g.from.1, g.control.1, g.to.1).clamp(0, 479),
            );
            if t >= 1.0 {
                self.glide = None;
            }
            if pos == self.pos {
                return None;
            }
            self.pos = pos;
            return Some(Event::Move(pos.0, pos.1));
        }
        if self.until.is_some_and(|t| now < t) {
            return None;
        }
        self.until = None;
        if let Some(micro) = self.micro.pop_front() {
            return match micro {
                Micro::Down(n) => Some(Event::Down(n)),
                Micro::Up => Some(Event::Up),
                Micro::Pause(ms) => {
                    self.until = Some(now + Duration::from_millis(ms));
                    None
                }
                Micro::Drag(dx, dy) => {
                    let to = (
                        (self.pos.0 + dx).clamp(0, 639),
                        (self.pos.1 + dy).clamp(0, 479),
                    );
                    self.glide_for(to, now, Some(1200));
                    None
                }
            };
        }
        match self.steps.pop_front() {
            None => Some(Event::Finished),
            Some(Step::Wait(ms)) => {
                self.until = Some(now + ghost_time(ms, self.warp));
                None
            }
            Some(Step::Move(target)) => Some(Event::Target(target)),
            Some(Step::Click) => {
                self.micro.extend([Micro::Pause(60), Micro::Up]);
                Some(Event::Down(1))
            }
            Some(Step::DoubleClick) => {
                self.micro.extend([
                    Micro::Pause(60),
                    Micro::Up,
                    Micro::Pause(70),
                    Micro::Down(2),
                    Micro::Pause(60),
                    Micro::Up,
                ]);
                Some(Event::Down(1))
            }
            Some(Step::Drag(dx, dy)) => {
                self.micro.extend([Micro::Drag(dx, dy), Micro::Up]);
                Some(Event::Down(1))
            }
            Some(Step::Dismiss) => Some(Event::Dismiss),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_double_click_glides_first_and_arrives() {
        let timing = Timing {
            base: 300.0,
            min: 350.0,
            max: 1300.0,
        };
        let mut s: Script<()> = Script::new(
            vec![Step::Move(()), Step::DoubleClick],
            (320, 200),
            timing,
            9,
        );
        let mut now = Instant::now();
        let mut events = Vec::new();
        for _ in 0..1000 {
            match s.poll(now) {
                Some(Event::Target(())) => s.glide((40, 40), now),
                Some(Event::Finished) => break,
                Some(e) => events.push(e),
                None => {}
            }
            now += Duration::from_millis(16);
        }
        assert_eq!(s.pos, (40, 40));
        let buttons: Vec<_> = events
            .into_iter()
            .filter(|e| !matches!(e, Event::Move(..)))
            .collect();
        assert_eq!(
            buttons,
            [Event::Down(1), Event::Up, Event::Down(2), Event::Up]
        );
    }
}
