//! What moves by itself on the GEM desktop: the boot sequence (0x100038720), the fake
//! disk (runPending 0x10003a470) with its grow box, the bombs (0x100038c10) and the
//! ghost (fullScript 0x100050590, resumeScript 0x10003b0c0).

use super::*;
use crate::ghost_pointer::{ghost_time, Event, Rng, Script, Step, Timing};
use std::time::{Duration, Instant};

/// Interactive GEM restarts its demo after this long without input (cmdBootAtari never
/// sets fromAutorun, so AutoTypeStart does not apply).
const IDLE: Duration = Duration::from_secs(60);
/// glide 0x100047db0.
const TIMING: Timing = Timing {
    base: 300.0,
    min: 350.0,
    max: 1300.0,
};

/// A ghost target, resolved against the screen at the time of the move (0x100047220).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Target {
    DeskIcon(usize),
    Title(&'static str),
    Item(&'static str, &'static str),
    Button(&'static str),
    Entry(&'static str),
    PanelClose,
    PanelKeyClick,
    TitleBar,
    Program,
    Nowhere,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Effect {
    OpenWindow(String),
    OpenFolder(String),
    Up,
    Launch(&'static str),
    WriteProtected,
}

pub(super) struct Pending {
    until: Instant,
    effect: Effect,
    /// The grow box: from, to, and when it started.
    grow: Option<(Rect, Rect)>,
    growing: Option<Instant>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase {
    /// Stages: black, white, bare desktop, menu bar, icons.
    Boot {
        stage: usize,
        until: Instant,
    },
    Desktop,
    /// The white screen of a .TOS or .TTP program.
    Tos(Instant),
    Bombs {
        count: u64,
        until: Instant,
    },
    Blank(Instant),
}

/// Boot waits; true where the floppy rattles.
const BOOT: [(u64, bool); 5] = [
    (300, false),
    (1600, true),
    (700, true),
    (150, false),
    (400, false),
];

pub(super) struct Live {
    /// False for a desktop that was never booted (tests): everything is immediate.
    pub timed: bool,
    pub now: Instant,
    pub warp: u8,
    pub rng: Rng,
    pub phase: Phase,
    pub pending: Option<Pending>,
    pub script: Option<Script<Target>>,
    /// The script is AutoMode's, which ends in the bombs.
    pub guest: bool,
    pub last_input: Instant,
    next_click: Instant,
    pub click: bool,
}
impl Live {
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            timed: false,
            now,
            warp: 1,
            rng: Rng::new(),
            phase: Phase::Desktop,
            pending: None,
            script: None,
            guest: false,
            last_input: now,
            next_click: now,
            click: false,
        }
    }
}

/// The stack and static arrays of fullScript: 0x1001872c0, the View section
/// 0x100187778 and the tail built at 0x10005060d.
fn full_script(view: bool, drag: (i32, i32)) -> Vec<Step<Target>> {
    use Step::{Click, DoubleClick, Drag, Move, Wait};
    use Target::*;
    let mut s = vec![
        Wait(1500),
        Move(DeskIcon(0)),
        Wait(250),
        DoubleClick,
        Wait(900),
        Move(Title("Desk")),
        Wait(500),
        Move(Item("Desk", "Desktop Info...")),
        Wait(350),
        Click,
        Wait(3000),
        Move(Button("OK")),
        Wait(300),
        Click,
        Wait(700),
        Move(Title("Desk")),
        Wait(400),
        Move(Item("Desk", "Control Panel")),
        Wait(300),
        Click,
        Wait(1200),
        Move(PanelKeyClick),
        Wait(300),
        Click,
        Wait(1500),
        Move(PanelClose),
        Wait(300),
        Click,
        Wait(600),
    ];
    if view {
        for (item, wait) in [("Show as Text", 2200), ("Show as Icons", 800)] {
            s.extend([
                Move(Title("View")),
                Wait(400),
                Move(Item("View", item)),
                Wait(300),
                Click,
                Wait(wait),
            ]);
        }
    }
    s.extend([
        Move(TitleBar),
        Wait(250),
        Drag(drag.0, drag.1),
        Wait(800),
        Move(Entry("GAMES")),
        Wait(300),
        DoubleClick,
        Wait(1200),
        Move(Program),
        Wait(500),
        DoubleClick,
    ]);
    s
}

impl Gem {
    /// Start the machine from its black screen.
    pub fn boot(&mut self, now: Instant, warp: u8) {
        let live = &mut self.live;
        live.timed = true;
        live.now = now;
        live.warp = warp;
        live.last_input = now;
        live.phase = Phase::Boot {
            stage: 0,
            until: now + ghost_time(BOOT[0].0, warp),
        };
    }

    /// AutoMode's demo (cmdBootAtari "AUTORUN"). The View menu section is a coin toss.
    pub fn start_demo(&mut self) {
        let rng = &mut self.live.rng;
        let view = rng.below(2) == 0;
        let drag = (rng.below(121) as i32 - 80, rng.below(31) as i32 + 10);
        self.live.guest = true;
        self.live.script = Some(Script::new(
            full_script(view, drag),
            (320, 200),
            TIMING,
            self.live.warp,
        ));
    }

    /// resumeScript 0x10003b0c0: tidy up, then run a program.
    fn resume_script(&self) -> Vec<Step<Target>> {
        use Step::{Click, DoubleClick, Move, Wait};
        use Target::*;
        let mut s = vec![Wait(800)];
        if self.menu.is_some() {
            s.extend([Move(Nowhere), Click, Wait(400)]);
        }
        if self.viewing_readme {
            s.extend([Click, Wait(400)]);
        }
        let close = match &self.dialog {
            Some(Dialog::DesktopInfo) => Some(Button("OK")),
            Some(Dialog::ControlPanel) => Some(PanelClose),
            Some(Dialog::Alert { buttons, .. }) => buttons.first().map(|b| Button(b.0)),
            None => None,
        };
        if let Some(target) = close {
            s.extend([Move(target), Wait(300), Click, Wait(500)]);
        }
        if self.windows.is_empty() {
            s.extend([Move(DeskIcon(0)), Wait(250), DoubleClick, Wait(900)]);
        }
        s.extend([Move(Program), Wait(500), DoubleClick]);
        s
    }

    /// Where the pointer is drawn: the ghost's, or the user's.
    pub(super) fn pointer(&self, mouse: (i32, i32)) -> (i32, i32) {
        self.live.script.as_ref().map_or(mouse, |s| s.pos)
    }

    /// A key or button while the ghost runs takes the desktop over (0x10003bda0); it is
    /// swallowed either way. False if there is no ghost.
    pub fn takeover(&mut self) -> bool {
        self.live.last_input = self.live.now;
        let Some(script) = &self.live.script else {
            return false;
        };
        if script.armed(self.live.now) {
            self.release();
        }
        true
    }

    fn release(&mut self) {
        self.live.script = None;
        self.drag = None;
        self.pressed = None;
    }

    /// The user's pointer moved. True if that just took the desktop from the ghost.
    pub fn user_moved(&mut self, x: i32, y: i32) -> bool {
        self.live.last_input = self.live.now;
        let Some(script) = &mut self.live.script else {
            self.pointer_moved(x, y);
            return false;
        };
        let took = script.user_moved(x, y, self.live.now);
        if took {
            self.release();
            self.pointer_moved(x, y);
        }
        took
    }

    /// Inputs are ignored while booting, bombing or waiting for the disk.
    pub(super) fn busy(&self) -> bool {
        self.live.phase != Phase::Desktop || self.live.pending.is_some()
    }

    pub(super) fn perform(&mut self, effect: Effect, from: Option<Rect>) {
        if !self.live.timed {
            self.apply(effect);
            return;
        }
        let ms = match effect {
            Effect::OpenWindow(_) | Effect::WriteProtected => 700,
            Effect::OpenFolder(_) => 600,
            Effect::Up => 400,
            Effect::Launch(_) => 1200 + self.live.rng.below(601),
        };
        let to = match effect {
            Effect::OpenWindow(_) => {
                let n = self.windows.len() as i32;
                Some(rect(104 + 20 * n, 36 + 20 * n, 456, 300))
            }
            Effect::OpenFolder(_) => self.windows.last().map(|w| w.rect),
            Effect::Launch(_) => Some(rect(0, 20, 640, 380)),
            _ => None,
        };
        self.live.pending = Some(Pending {
            until: self.live.now + ghost_time(ms, self.live.warp),
            effect,
            grow: from.zip(to),
            growing: None,
        });
    }

    fn apply(&mut self, effect: Effect) {
        match effect {
            Effect::OpenWindow(path) => self.open_window(&path),
            Effect::OpenFolder(path) => {
                if let Some(w) = self.windows.last_mut() {
                    w.path = path;
                    w.scroll = 0;
                    w.selected = None;
                }
            }
            Effect::Up => {
                self.up();
            }
            Effect::Launch(name) => {
                if name.ends_with(".TOS") || name.ends_with(".TTP") {
                    self.live.phase = Phase::Tos(self.live.now + ghost_time(400, self.live.warp));
                } else {
                    self.bombs();
                }
            }
            Effect::WriteProtected => self.alert(
                &["The disk in drive A: is", "write-protected."],
                &[("OK", Then::Nothing)],
            ),
        }
    }

    /// Every program ends here.
    fn bombs(&mut self) {
        self.menu = None;
        self.dialog = None;
        self.viewing_readme = false;
        self.live.pending = None;
        self.release();
        let count = match self.live.rng.below(100) {
            0..40 => 2,
            40..75 => 3,
            75..90 => 4,
            _ => 5 + self.live.rng.below(4),
        };
        self.live.phase = Phase::Bombs {
            count,
            until: self.live.now + ghost_time(2500, self.live.warp),
        };
    }

    /// Advance everything. `idle` allows the desktop to start its own demo. `Exit`
    /// means the program crashed the machine: DOS is rebooted.
    pub fn tick(&mut self, now: Instant, idle: bool) -> Option<Outcome> {
        self.live.now = now;
        let warp = self.live.warp;
        match self.live.phase {
            Phase::Boot { stage, until } if now >= until => {
                self.live.phase = match BOOT.get(stage + 1) {
                    Some(&(ms, _)) => Phase::Boot {
                        stage: stage + 1,
                        until: now + ghost_time(ms, warp),
                    },
                    None => Phase::Desktop,
                };
                self.live.last_input = now;
            }
            Phase::Tos(until) if now >= until => self.bombs(),
            Phase::Bombs { until, .. } if now >= until => {
                self.live.phase = Phase::Blank(now + ghost_time(200, warp));
            }
            Phase::Blank(until) if now >= until => return Some(Outcome::Exit),
            _ => {}
        }
        self.run_pending(now);
        self.run_script(now);
        if idle
            && self.live.timed
            && !self.busy()
            && self.live.script.is_none()
            && now.saturating_duration_since(self.live.last_input) >= IDLE
        {
            self.live.guest = false;
            let steps = self.resume_script();
            let from = self.hover;
            self.live.script = Some(Script::new(steps, from, TIMING, warp));
        }
        // rattle 0x10003b420: seek clicks at random gaps of 0.18...0.45 s.
        let rattling = self.live.pending.is_some()
            || matches!(self.live.phase, Phase::Boot { stage, .. } if BOOT[stage].1);
        if rattling && now >= self.live.next_click {
            let gap = 180 + self.live.rng.below(271);
            self.live.next_click = now + Duration::from_millis(gap);
            self.live.click = true;
        }
        std::mem::take(&mut self.live.click).then_some(Outcome::Click)
    }

    fn run_pending(&mut self, now: Instant) {
        let Some(p) = &mut self.live.pending else {
            return;
        };
        if now < p.until {
            return;
        }
        if p.grow.is_some() {
            // growBox 0x1000409a0: eight frames of 1/60 s.
            let start = *p.growing.get_or_insert(now);
            if now.saturating_duration_since(start) < Duration::from_micros(8 * 16_667) {
                return;
            }
        }
        if let Some(p) = self.live.pending.take() {
            self.apply(p.effect);
        }
    }

    /// The grow box of the current frame.
    pub(super) fn grow_box(&self) -> Option<Rect> {
        let p = self.live.pending.as_ref()?;
        let (from, to) = p.grow?;
        let elapsed = self.live.now.saturating_duration_since(p.growing?);
        let t = ((elapsed.as_micros() / 16_667) as f32 + 1.0).min(8.0) / 8.0;
        let at = |a: i32, b: i32| (a as f32 + (b - a) as f32 * t).round() as i32;
        Some(rect(
            at(from.x, to.x),
            at(from.y, to.y),
            at(from.w, to.w),
            at(from.h, to.h),
        ))
    }

    fn run_script(&mut self, now: Instant) {
        // One glide position or button change per call keeps the drawing in step.
        for _ in 0..4 {
            if self.busy() {
                return;
            }
            let Some(script) = &mut self.live.script else {
                return;
            };
            let Some(event) = script.poll(now) else {
                return;
            };
            match event {
                Event::Target(target) => {
                    if let Some(to) = self.resolve(target) {
                        if let Some(script) = &mut self.live.script {
                            script.glide(to, now);
                        }
                    }
                }
                Event::Move(x, y) => {
                    self.pointer_moved(x, y.min(399));
                    return;
                }
                Event::Down(clicks) => {
                    let (x, y) = self.pointer((0, 0));
                    self.mouse_down(x, y, clicks);
                }
                Event::Up => {
                    let (x, y) = self.pointer((0, 0));
                    self.mouse_up(x, y);
                }
                Event::Dismiss => {}
                Event::Finished => {
                    self.release();
                    self.live.last_input = now;
                    if self.live.guest {
                        // fullScript is always followed by bombSequence.
                        self.bombs();
                    }
                }
            }
        }
    }

    pub(super) fn resolve(&mut self, target: Target) -> Option<(i32, i32)> {
        let mut rng = self.live.rng;
        let point = self.resolve_with(target, &mut rng);
        self.live.rng = rng;
        point
    }

    fn resolve_with(&mut self, target: Target, rng: &mut Rng) -> Option<(i32, i32)> {
        let panel = matches!(self.dialog, Some(Dialog::ControlPanel));
        Some(match target {
            Target::DeskIcon(i) => {
                let &(_, _, x, y) = DESK_ICONS.get(i)?;
                (rng.near(x + 36, 3), rng.near(y + 16, 3))
            }
            Target::Title(name) => {
                let i = MENUS.iter().position(|m| m.0 == name)?;
                let r = Self::title_rects()[i];
                (rng.near(r.x + r.w / 2, 6), 9)
            }
            Target::Item(menu, item) => {
                let m = self.menu.filter(|&m| MENUS[m].0 == menu)?;
                let i = MENUS[m].1.iter().position(|&n| n == item)?;
                let r = Self::dropdown(m);
                (
                    rng.near(r.x + 16 + 4 * item.len() as i32, 8),
                    r.y + 1 + 16 * i as i32 + 8,
                )
            }
            Target::Button(label) => match &self.dialog {
                Some(Dialog::DesktopInfo) => (rng.near(320, 8), rng.near(297, 2)),
                Some(Dialog::Alert { buttons, .. }) => {
                    let i = buttons.iter().position(|b| b.0 == label)?;
                    let r = *self.dialog_buttons().get(i)?;
                    (rng.near(r.x + r.w / 2, 8), rng.near(r.y + r.h / 2, 2))
                }
                _ => return None,
            },
            Target::Entry(name) => {
                let w = self.windows.last()?;
                let i = self.entries(&w.path).iter().position(|f| f.name == name)?;
                self.entry_point(i, rng)?
            }
            Target::Program => {
                let w = self.windows.last()?;
                let programs: Vec<usize> = self
                    .entries(&w.path)
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| is_program(f.name))
                    .map(|(i, _)| i)
                    .collect();
                if programs.is_empty() {
                    return None;
                }
                let i = programs[rng.below(programs.len() as u64) as usize];
                self.entry_point(i, rng)?
            }
            Target::PanelClose if panel => (rng.near(162, 2), rng.near(94, 2)),
            Target::PanelKeyClick if panel => (rng.near(178, 2), rng.near(162, 2)),
            Target::PanelClose | Target::PanelKeyClick => return None,
            Target::TitleBar => {
                let r = self.windows.last()?.rect;
                (r.x + 40 + rng.below(31) as i32, r.y + 10)
            }
            Target::Nowhere => (rng.near(600, 10), rng.near(390, 4)),
        })
    }

    /// Scroll entry `i` of the top window into view and pick a point on it.
    fn entry_point(&mut self, i: usize, rng: &mut Rng) -> Option<(i32, i32)> {
        let w = self.windows.last()?;
        if self.entry_rect(w, i).is_none() {
            let row = if self.as_text {
                i
            } else {
                i / Self::columns(w.rect) as usize
            };
            let scroll = (row as i32).min(self.max_scroll(w));
            self.windows.last_mut()?.scroll = scroll;
        }
        let w = self.windows.last()?;
        let r = self.entry_rect(w, i)?;
        Some(if self.as_text {
            (r.x + 40 + rng.below(31) as i32, r.y + r.h / 2)
        } else {
            (rng.near(r.x + 36, 3), rng.near(r.y + 16, 3))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Drive a booted desktop until it asks for DOS, recording what was seen.
    fn play(mut gem: Gem, idle: bool) -> (Vec<String>, Duration) {
        let start = Instant::now();
        let mut now = start;
        let mut seen: Vec<String> = Vec::new();
        for _ in 0..200_000 {
            let outcome = gem.tick(now, idle);
            let state = match (&gem.dialog, gem.live.phase) {
                (_, Phase::Bombs { .. }) => "bombs".into(),
                (Some(Dialog::DesktopInfo), _) => "info".into(),
                (Some(Dialog::ControlPanel), _) => "panel".into(),
                _ => gem.windows.last().map_or("", |w| &w.path).to_owned(),
            };
            if seen.last() != Some(&state) {
                seen.push(state);
            }
            if outcome == Some(Outcome::Exit) {
                return (seen, now - start);
            }
            now += Duration::from_millis(16);
        }
        panic!("the desktop never rebooted; saw {seen:?}");
    }

    #[test]
    fn automode_demo_opens_looks_around_and_crashes() {
        // The pointer's curve can cross the next menu title on the way to an item, which
        // drops that menu instead (as the original's would), so single runs vary.
        let mut full = false;
        for _ in 0..60 {
            let mut gem = Gem::new(Path::new("/nonexistent"));
            gem.boot(Instant::now(), 1);
            gem.start_demo();
            let (seen, took) = play(gem, false);
            assert!(seen.contains(&"bombs".into()), "{seen:?}");
            full |= seen
                == [
                    "",
                    "A:\\",
                    "info",
                    "A:\\",
                    "panel",
                    "A:\\",
                    "A:\\GAMES\\",
                    "bombs",
                    "A:\\GAMES\\",
                ];
            assert!(took > Duration::from_secs(20), "{took:?}");
        }
        assert!(full);
    }

    #[test]
    fn idle_desktop_runs_a_program_after_a_minute() {
        let mut gem = Gem::new(Path::new("/nonexistent"));
        gem.boot(Instant::now(), 1);
        let (seen, took) = play(gem, true);
        // A:\ itself holds programs, so no folder is visited.
        assert_eq!(seen, ["", "A:\\", "bombs", "A:\\"]);
        assert!(took > IDLE);
    }

    #[test]
    fn takeover_stops_the_ghost_after_its_grace_period() {
        let mut gem = Gem::new(Path::new("/nonexistent"));
        let now = Instant::now();
        gem.boot(now, 1);
        gem.live.phase = Phase::Desktop;
        gem.start_demo();
        gem.tick(now, false);
        assert!(gem.takeover());
        assert!(gem.live.script.is_some());
        gem.tick(now + Duration::from_millis(500), false);
        assert!(!gem.user_moved(10, 10));
        assert!(gem.user_moved(20, 10));
        assert!(!gem.takeover());
    }
}
