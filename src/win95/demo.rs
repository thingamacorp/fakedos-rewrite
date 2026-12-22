//! The Windows 95 ghost: run 0x100096010, runGhost 0x100097ef0, resolve 0x1000a78c0
//! and idleGhost 0x10009a1a0.

use super::*;
use crate::ghost_pointer::{ghost_time, Event, Rng, Script, Step, Timing};
use std::sync::atomic::{AtomicU8, Ordering};

/// An interactive desktop restarts a demo after this long without input. GUESS: the
/// AutoTypeStart variant (fromAutorun) is not distinguished from this.
const IDLE: Duration = Duration::from_secs(60);
/// glide 0x1000a8490.
const TIMING: Timing = Timing {
    base: 280.0,
    min: 300.0,
    max: 1200.0,
};

/// A ghost target (the six cases of resolve).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Target {
    DialogButton(&'static str),
    /// A row of the first open menu.
    Menu(&'static str),
    /// A row of the deepest open menu that has it.
    Submenu(&'static str),
    DesktopIcon(&'static str),
    WindowItem(&'static str),
    Start,
    /// A random visible file of the top window.
    RandomFile,
    Background,
}

pub(super) struct Demo {
    pub script: Option<Script<Target>>,
    /// The script is AutoMode's, so finishing it ends the session.
    pub guest: bool,
    /// AutoMode's script waits for the boot's disk activity to end.
    pub waiting: bool,
    pub from: Instant,
    pub last_input: Instant,
    /// AutoTypeStart in seconds while autorun is enabled.
    pub autorun: Option<u64>,
}
impl Demo {
    pub fn new(now: Instant) -> Self {
        Self {
            script: None,
            guest: false,
            waiting: false,
            from: now,
            last_input: now,
            autorun: None,
        }
    }
}

/// `ghostEndsWithBluescreen`: a process-wide toggle from a random start
/// (0x100096160), shared by both scripts. True picks the "Shut Down..." variant.
fn next_ending_shuts_down() -> bool {
    static STATE: AtomicU8 = AtomicU8::new(0);
    let value = match STATE.load(Ordering::Relaxed) {
        0 => Rng::new().below(2) == 0,
        v => v == 1,
    };
    STATE.store(if value { 2 } else { 1 }, Ordering::Relaxed);
    value
}

/// Static array 0x10018de40.
fn main_script() -> Vec<Step<Target>> {
    use Step::{Click, DoubleClick, Move, Wait};
    use Target::*;
    vec![
        Wait(3800),
        Move(DialogButton("Cancel")),
        Wait(300),
        Click,
        Wait(900),
        Move(Start),
        Wait(250),
        Click,
        Wait(700),
        Move(Menu("Programs")),
        Wait(900),
        Move(Submenu("Accessories")),
        Wait(1100),
        Move(Background),
        Wait(250),
        Click,
        Wait(700),
        Move(DesktopIcon("My Computer")),
        Wait(300),
        DoubleClick,
        Wait(1300),
        Move(WindowItem("Ms-dos (C:)")),
        Wait(300),
        DoubleClick,
        Wait(1800),
    ]
}

/// The "Shut Down..." endings, identical for both scripts (0x10018e158, 0x10018f4c8).
fn shut_down_ending() -> Vec<Step<Target>> {
    use Step::{Click, Move, Wait};
    use Target::*;
    vec![
        Move(Start),
        Wait(250),
        Click,
        Wait(800),
        Move(Menu("Shut Down...")),
        Wait(400),
        Click,
        Wait(1500),
        Move(DialogButton("Yes")),
        Wait(400),
        Click,
        Wait(1500),
    ]
}

/// ghostScript TFTv0_, 0x10018e0d0: running any file blue-screens.
fn crash_ending() -> Vec<Step<Target>> {
    use Step::{DoubleClick, Move, Wait};
    vec![Move(Target::RandomFile), Wait(500), DoubleClick, Wait(1500)]
}

/// idleGhost: 0x10018f288, then TFTv1_ (0x10018f4c8) or TFTv0_ (0x10018f320).
fn idle_script(shuts_down: bool) -> Vec<Step<Target>> {
    use Step::{Click, Dismiss, Move, Wait};
    use Target::*;
    let mut s = vec![Wait(400), Dismiss, Wait(300), Dismiss, Wait(600)];
    if shuts_down {
        s.extend(shut_down_ending());
    } else {
        s.extend([
            Move(Start),
            Wait(250),
            Click,
            Wait(700),
            Move(Menu("Programs")),
            Wait(800),
            Move(Submenu("Accessories")),
            Wait(500),
            Move(Submenu("Windows Explorer")),
            Wait(400),
            Click,
            Wait(1800),
        ]);
        s.extend(crash_ending());
    }
    s
}

impl Win95 {
    /// AutoMode's demo; it starts once the desktop has finished booting.
    pub fn start_demo(&mut self) {
        let mut steps = main_script();
        steps.extend(if next_ending_shuts_down() {
            shut_down_ending()
        } else {
            crash_ending()
        });
        self.demo.guest = true;
        self.demo.waiting = true;
        self.demo.script = Some(Script::new(steps, (320, 240), TIMING, self.warp));
    }

    /// Let the desktop run its own demos, given AutoTypeStart while autorun is on.
    pub fn set_autorun(&mut self, autorun: Option<u64>) {
        self.demo.autorun = autorun;
    }

    /// Where the pointer is drawn: the ghost's, or the user's.
    pub(super) fn pointer(&self, mouse: (i32, i32)) -> (i32, i32) {
        match &self.demo.script {
            Some(s) => s.pos,
            None => mouse,
        }
    }

    /// A key or button while the ghost runs takes the desktop over (0x10009aec0); it is
    /// swallowed either way. False if there is no ghost.
    pub fn takeover(&mut self) -> bool {
        self.demo.last_input = self.now;
        let Some(script) = &self.demo.script else {
            return false;
        };
        if script.armed(self.now) {
            self.release();
        }
        true
    }

    fn release(&mut self) {
        self.demo.script = None;
        self.demo.waiting = false;
        self.press = None;
        self.drag = None;
    }

    /// The user's pointer moved. True if that just took the desktop from the ghost.
    pub fn user_moved(&mut self, x: i32, y: i32, font: &Font) -> bool {
        self.demo.last_input = self.now;
        let Some(script) = &mut self.demo.script else {
            self.pointer_moved(x, y, font);
            return false;
        };
        let took = script.user_moved(x, y, self.now);
        if took {
            self.release();
            self.pointer_moved(x, y, font);
        }
        took
    }

    pub(super) fn run_demo(&mut self, font: &Font, fs: &Filesystem) -> Option<Outcome> {
        if self.phase != Phase::Desktop {
            self.demo.last_input = self.now;
            return None;
        }
        if self.demo.script.is_none()
            && self.demo.autorun.is_some()
            && self.pending.is_none()
            && self.now.saturating_duration_since(self.demo.last_input) >= IDLE
        {
            self.demo.guest = false;
            let steps = idle_script(next_ending_shuts_down());
            self.demo.script = Some(Script::new(steps, self.hover, TIMING, self.warp));
        }
        if self.demo.waiting {
            if self.now < self.demo.from {
                return None;
            }
            self.demo.waiting = false;
        }
        for _ in 0..4 {
            if self.pending.is_some() || self.phase != Phase::Desktop {
                return None;
            }
            let now = self.now;
            let event = self.demo.script.as_mut()?.poll(now)?;
            let at = self.demo.script.as_ref()?.pos;
            match event {
                Event::Target(target) => {
                    let mut rng = self.demo.script.as_ref()?.rng;
                    let to = self.resolve(target, font, &mut rng);
                    let script = self.demo.script.as_mut()?;
                    script.rng = rng;
                    if let Some(to) = to {
                        script.glide(to, now);
                    }
                }
                Event::Move(x, y) => {
                    self.pointer_moved(x, y, font);
                    return None;
                }
                Event::Down(clicks) => {
                    let out = self.mouse_down(at.0, at.1, clicks, font, fs);
                    if out.is_some() {
                        return out;
                    }
                }
                Event::Up => {
                    let out = self.mouse_up(at.0, at.1, font);
                    if out.is_some() {
                        return out;
                    }
                }
                Event::Dismiss => {
                    if self.menus.is_empty() {
                        self.dialog = None;
                    } else {
                        self.menus.clear();
                    }
                }
                Event::Finished => {
                    self.release();
                    self.demo.last_input = now;
                    // shutDownSequence(restart:). GUESS: only the picture is shown
                    // before the machine goes back to DOS.
                    self.windows.clear();
                    self.menus.clear();
                    self.dialog = None;
                    self.phase = Phase::Leaving(now + ghost_time(3000, self.warp));
                    return None;
                }
            }
        }
        None
    }

    pub(super) fn resolve(&self, target: Target, font: &Font, rng: &mut Rng) -> Option<(i32, i32)> {
        let row = |menu: &Menu, label: &str| {
            let i = menu_items(menu.kind)
                .iter()
                .position(|it| it.label == label)?;
            menu.item_rects().get(i).copied()
        };
        Some(match target {
            Target::DialogButton(label) => {
                let font = font.face("windows");
                let (_, r) = self
                    .dialog_buttons(&font)
                    .into_iter()
                    .find(|b| b.0 == label)?;
                (rng.near(r.x + r.w / 2, 6), r.y + r.h / 2)
            }
            Target::Menu(label) => {
                let r = row(self.menus.first()?, label)?;
                (r.x + 50 + rng.below(31) as i32, r.y + r.h / 2)
            }
            Target::Submenu(label) => {
                let r = self.menus.iter().rev().find_map(|m| row(m, label))?;
                (r.x + 40 + rng.below(21) as i32, r.y + r.h / 2)
            }
            Target::DesktopIcon(label) => {
                let i = DESKTOP_ICONS.iter().position(|d| d.0 == label)?;
                (rng.near(39, 4), 22 + 75 * i as i32)
            }
            Target::WindowItem(label) => {
                let w = self.windows.iter().rev().find(|w| !w.minimized)?;
                let i = w.items.iter().position(|it| it.label == label)?;
                let (x, y) = w.cell(i)?;
                (rng.near(x + 37, 3), y + 14)
            }
            Target::RandomFile => {
                let w = self.windows.iter().rev().find(|w| !w.minimized)?;
                // Files only: folders and other items are passed over (0x1000a8061).
                let cells: Vec<(i32, i32)> = (0..w.items.len())
                    .filter(|&i| {
                        matches!(&w.items[i].action, Action::Execute(name)
                            if !name.to_uppercase().starts_with("COMMAND"))
                    })
                    .filter_map(|i| w.cell(i))
                    .collect();
                if cells.is_empty() {
                    return None;
                }
                let (x, y) = cells[rng.below(cells.len() as u64) as usize];
                (x + 37, y + 14)
            }
            Target::Start => (rng.near(28, 6), 467),
            Target::Background => (rng.near(560, 20), 60 + rng.below(21) as i32),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn disk() -> Filesystem {
        let mut fs = Filesystem::default();
        let entry = |name: &str, ext: &str, directory| crate::vfs::Entry {
            name: name.into(),
            ext: ext.into(),
            directory,
            size: 1,
            date: String::new(),
            time: String::new(),
        };
        // The folder must never be the "random file".
        fs.directories.insert(
            "C:\\".into(),
            vec![entry("DOS", "", true), entry("EDIT", "EXE", false)],
        );
        fs
    }

    /// Run a desktop until it asks for DOS, recording what was seen.
    fn play(mut s: Win95) -> Vec<&'static str> {
        let fs = disk();
        let font = Font::blank();
        let mut now = s.now;
        let mut seen: Vec<&'static str> = Vec::new();
        for _ in 0..200_000 {
            let outcome = s.update(now, &fs, &font);
            let state = match (&s.dialog, s.phase) {
                (_, Phase::Bluescreen(_)) => "bluescreen",
                (_, Phase::ShuttingDown { .. } | Phase::Leaving(_)) => "shut down",
                (Some(DialogKind::NewHardware { .. }), _) => "new hardware",
                (Some(DialogKind::ShutDown { .. }), _) => "shut down?",
                _ if s.menus.len() == 2 && s.menus[1].kind == MenuKind::Accessories => "?",
                _ if s.menus.len() == 3 => "accessories",
                _ if s.windows.len() == 2 => "C:",
                _ if s.windows.len() == 1 => "My Computer",
                _ => "desktop",
            };
            if seen.last() != Some(&state) {
                seen.push(state);
            }
            if outcome == Some(Outcome::Exit) {
                return seen;
            }
            now += Duration::from_millis(16);
        }
        panic!("the desktop never left; saw {seen:?}");
    }

    #[test]
    fn automode_demo_visits_the_menus_and_disk_then_ends_both_ways() {
        let mut endings = Vec::new();
        for _ in 0..2 {
            let mut s = Win95::new(Path::new("/nonexistent"), Instant::now(), 1);
            s.start_demo();
            let seen = play(s);
            assert_eq!(
                seen[..7],
                [
                    "desktop",
                    "new hardware",
                    "desktop",
                    "accessories",
                    "desktop",
                    "My Computer",
                    "C:",
                ],
                "{seen:?}"
            );
            endings.push(*seen.last().unwrap());
        }
        endings.sort_unstable();
        // Without the recovered pictures "Yes" leaves at once, with C: still open.
        assert_eq!(endings, ["C:", "bluescreen"]);
    }
}
