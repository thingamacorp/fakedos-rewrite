//! The preferences window (`PreferencesWindowController`), drawn by the rewrite in
//! place of AppKit controls. Panes, wording, ranges and the About pane's order come
//! from the pane builders (0x1000e2e60..0x1000ef0a0, 0x100109bf0); the looks are an
//! approximation. Its Updates and Log panes are left out, as the rewrite has neither
//! an updater nor a command log, and so is the lock-on-exit switch.
use super::{
    config,
    monitor::{self, Monitor},
    paint::{self, Rect, Rgb},
};
use crate::{
    graphics::{Font, Frame},
    settings::Settings,
};
use std::{path::PathBuf, time::Instant};

pub const WIDTH: usize = 880;
pub const HEIGHT: usize = 660;
const SIDEBAR: f32 = 220.0;

const BACKGROUND: Rgb = [30, 30, 32];
const SIDE: Rgb = [40, 40, 43];
const BOX: Rgb = [44, 44, 48];
const LINE: Rgb = [62, 62, 68];
const TEXT: Rgb = [235, 235, 240];
const DIM: Rgb = [150, 150, 158];
const ACCENT: Rgb = [10, 132, 255];
const CONTROL: Rgb = [86, 86, 94];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    General,
    Autorun,
    Sound,
    Security,
    About,
}
impl Pane {
    const ALL: [Self; 5] = [
        Self::General,
        Self::Autorun,
        Self::Sound,
        Self::Security,
        Self::About,
    ];
    fn title(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Autorun => "Autorun",
            Self::Sound => "Sound",
            Self::Security => "Security",
            Self::About => "About",
        }
    }
    /// `SettingsPane.tint` colours, approximately.
    fn tint(self) -> Rgb {
        match self {
            Self::General => [142, 147, 156],
            Self::Autorun => [48, 185, 77],
            Self::Sound => [255, 55, 95],
            Self::Security => [47, 124, 246],
            Self::About => [94, 92, 230],
        }
    }
    /// The text under the pane's heading (`makeHero` 0x100106b70).
    fn description(self) -> &'static str {
        match self {
            Self::General => "When FakeDOS takes over the computer, how fast the show runs, and the snake saver inside DOS.",
            Self::Autorun => "When nobody types, the ghost writer takes over: it types DOS commands, boots other systems and clicks around. Any key or mouse move takes back control.",
            Self::Sound => "The PC speaker and the floppy drives of FakeDOS: set the volume, switch all sounds off, or only those of a single system.",
            Self::Security => "Keep helpful bystanders from ending the show at a trade-show booth.",
            Self::About => "",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Idle,
    Warp,
    Saver,
    SaverStart,
    AutoRun,
    AutoTypeStart,
    AutoDelay,
    AutoMix,
    /// Index into `Settings::guest_levels`.
    Guest(usize),
    Sound,
    Volume,
    SoundDos,
    SoundAtari,
    SoundQl,
    SoundWindows,
    Break,
}

#[derive(Clone, Debug)]
enum Control {
    Switch(Field),
    Stepper(Field, i64, i64, &'static str),
    Slider(Field, i64, i64),
    Choice(Field, Vec<(String, i64)>),
    Password,
    Reset,
}

struct Row {
    title: &'static str,
    subtitle: &'static str,
    control: Control,
}

fn row(title: &'static str, subtitle: &'static str, control: Control) -> Row {
    Row {
        title,
        subtitle,
        control,
    }
}

fn sections(pane: Pane) -> Vec<(&'static str, Vec<Row>)> {
    use Control::*;
    match pane {
        Pane::General => vec![
            (
                "Starting FakeDOS",
                vec![
                    row(
                        "Launch FakeDOS after idle",
                        "Takes over the computer when nobody uses it. Needs the tray icon running.",
                        Choice(
                            Field::Idle,
                            config::IDLE_CHOICES
                                .iter()
                                .map(|&s| {
                                    let label = if s == 0 { "Off".into() } else { format!("{}m", s / 60) };
                                    (label, s as i64)
                                })
                                .collect(),
                        ),
                    ),
                    row(
                        "Warp factor",
                        "Speeds up everything FakeDOS simulates, in every system: boot screens, progress bars, program output and the ghost's typing.",
                        Slider(Field::Warp, 1, 9),
                    ),
                ],
            ),
            (
                "DOS Snake",
                vec![
                    row(
                        "Enable DOS Snake Screensaver",
                        "Eats the screen when nobody types at the DOS prompt. Only with Autorun off, otherwise the ghost takes over.",
                        Switch(Field::Saver),
                    ),
                    row("Starts after", "", Stepper(Field::SaverStart, 10, 3600, "seconds")),
                ],
            ),
            (
                "",
                vec![row(
                    "Reset all settings",
                    "Restores the factory defaults on every page.",
                    Reset,
                )],
            ),
        ],
        Pane::Autorun => {
            let levels = || {
                ["Off", "Rare", "Normal", "Often"]
                    .iter()
                    .enumerate()
                    .map(|(i, s)| ((*s).to_owned(), i as i64))
                    .collect()
            };
            vec![
                (
                    "Autorun",
                    vec![
                        row("Autorun", "Start the ghost writer when FakeDOS sits idle.", Switch(Field::AutoRun)),
                        row("Starts after", "", Stepper(Field::AutoTypeStart, 5, 300, "seconds of idle")),
                        // The original's stepper allows 0, which its own loader ignores.
                        row("Pause between commands", "The ghost \"thinks\" at the prompt before it types.", Stepper(Field::AutoDelay, 1, 30, "seconds")),
                        row("Leave DOS", "Left: mostly DOS. Right: mostly other systems.", Slider(Field::AutoMix, 0, 4)),
                    ],
                ),
                (
                    "Other systems",
                    vec![
                        row("Linux", "", Choice(Field::Guest(0), levels())),
                        row("Sinclair QL", "", Choice(Field::Guest(4), levels())),
                        row("Commodore 64", "", Choice(Field::Guest(2), levels())),
                        row("Atari ST", "", Choice(Field::Guest(3), levels())),
                        row("Windows 95", "Off only affects autorun. BOOT LINUX, ATA.EXE, QL.EXE, BOOT C64 and the Windows 95 boot menu always work by hand.", Choice(Field::Guest(1), levels())),
                    ],
                ),
            ]
        }
        Pane::Sound => vec![
            (
                "",
                vec![
                    row("Volume", "", Slider(Field::Volume, 0, 100)),
                    row("Sound effects", "All sounds of FakeDOS.", Switch(Field::Sound)),
                ],
            ),
            (
                "Per system",
                vec![
                    row("MS-DOS", "Every sound of the PC and its DOS programs", Switch(Field::SoundDos)),
                    row("Atari ST", "Every sound of the Atari ST", Switch(Field::SoundAtari)),
                    row("Sinclair QL", "Every sound of the Sinclair QL", Switch(Field::SoundQl)),
                    row("Windows 95", "Every sound of Windows 95. Linux and the Commodore 64 run silent, so they need no switch.", Switch(Field::SoundWindows)),
                ],
            ),
        ],
        Pane::Security => vec![
            (
                "Leaving FakeDOS",
                vec![row("EXIT password", "If set, the EXIT command asks for it. It is stored as plain text.", Password)],
            ),
            (
                "Behavior",
                vec![row("Allow Ctrl+C (Break)", "Ctrl+C stops a running command. Esc works either way: it quits programs and long listings and clears the prompt.", Switch(Field::Break))],
            ),
        ],
        Pane::About => Vec::new(),
    }
}

const WEBSITE: &str = "https://fakedos.com";
const DISCORD: &str = "https://discord.gg/4cEHyartfe";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hit {
    Nav(Pane),
    Set(Field, i64),
    Slide(Field, i64, i64),
    Password,
    Reset,
    ConfirmReset(bool),
    Link(&'static str),
    History,
    Monitor,
}

/// What the window must do for the model.
#[derive(Debug, PartialEq, Eq)]
pub enum Effect {
    None,
    Open(&'static str),
}

pub struct Preferences {
    config: PathBuf,
    pub settings: Settings,
    pub idle: u64,
    pub pane: Pane,
    pub monitor: Monitor,
    history: Option<String>,
    scroll: f32,
    content_height: f32,
    typing: bool,
    confirm: bool,
    dragging: Option<(Field, Rect, i64, i64)>,
    hits: Vec<(Rect, Hit)>,
    monitor_at: (f32, f32),
    pub error: Option<String>,
}

impl Preferences {
    pub fn new(
        config: PathBuf,
        pane: Pane,
        monitor: Monitor,
        history: Option<String>,
    ) -> Result<Self, String> {
        Ok(Self {
            settings: Settings::load(&config)?,
            idle: config::load_idle(&config),
            config,
            pane,
            monitor,
            history,
            scroll: 0.0,
            content_height: 0.0,
            typing: false,
            confirm: false,
            dragging: None,
            hits: Vec::new(),
            monitor_at: (0.0, 0.0),
            error: None,
        })
    }

    fn get(&self, field: Field) -> i64 {
        let s = &self.settings;
        match field {
            Field::Idle => self.idle as i64,
            Field::Warp => s.warp.into(),
            Field::Saver => s.saver.into(),
            Field::SaverStart => s.saver_start as i64,
            Field::AutoRun => s.auto_run.into(),
            Field::AutoTypeStart => s.auto_type_start as i64,
            Field::AutoDelay => s.auto_delay as i64,
            Field::AutoMix => s.auto_mix as i64,
            Field::Guest(i) => s.guest_levels[i] as i64,
            Field::Sound => s.sound.into(),
            Field::Volume => s.volume.into(),
            Field::SoundDos => s.sound_dos.into(),
            Field::SoundAtari => s.sound_atari.into(),
            Field::SoundQl => s.sound_ql.into(),
            Field::SoundWindows => s.sound_windows.into(),
            Field::Break => s.break_enabled.into(),
        }
    }

    /// Change a value and write it out at once, as the original does.
    pub fn set(&mut self, field: Field, value: i64) {
        if value == self.get(field) {
            return;
        }
        // The running show may have written the file since it was read.
        if let (Field::Idle, _) | (_, false) = (field, self.config.exists()) {
        } else if let Ok(settings) = Settings::load(&self.config) {
            self.settings = settings;
        }
        let on = value != 0;
        let n = value.max(0) as u64;
        let s = &mut self.settings;
        match field {
            Field::Idle => {
                self.idle = n;
                let result = config::save_idle(&self.config, n);
                self.error = result.err();
                return;
            }
            Field::Warp => s.warp = n as u8,
            Field::Saver => s.saver = on,
            Field::SaverStart => s.saver_start = n,
            Field::AutoRun => s.auto_run = on,
            Field::AutoTypeStart => s.auto_type_start = n,
            Field::AutoDelay => s.auto_delay = n,
            Field::AutoMix => s.auto_mix = n as usize,
            Field::Guest(i) => s.guest_levels[i] = n as usize,
            Field::Sound => s.sound = on,
            Field::Volume => s.volume = n as u8,
            Field::SoundDos => s.sound_dos = on,
            Field::SoundAtari => s.sound_atari = on,
            Field::SoundQl => s.sound_ql = on,
            Field::SoundWindows => s.sound_windows = on,
            Field::Break => s.break_enabled = on,
        }
        self.save();
    }

    fn save(&mut self) {
        self.error = config::save_settings(&self.config, &self.settings).err();
    }

    fn reset(&mut self) {
        self.settings = Settings::default();
        self.save();
        self.set(Field::Idle, config::DEFAULT_IDLE as i64);
    }

    /// The pane named as the original stores it in `FakeDOS_SettingsPane`.
    pub fn pane_named(name: &str) -> Option<Pane> {
        Pane::ALL
            .into_iter()
            .find(|p| p.title().eq_ignore_ascii_case(name))
    }

    pub fn remember_pane(&self) {
        // Only beside settings that exist: looking around creates nothing.
        if self.config.exists() {
            let _ = config::set_app_value(&self.config, "SettingsPane", self.pane.title());
        }
    }

    pub fn show(&mut self, pane: Pane) {
        self.pane = pane;
        self.scroll = 0.0;
        self.typing = false;
    }

    pub fn scroll_by(&mut self, dy: f32) {
        let limit = (self.content_height - HEIGHT as f32).max(0.0);
        self.scroll = (self.scroll + dy).clamp(0.0, limit);
    }

    pub fn typed(&mut self, text: &str) {
        if self.typing {
            self.settings
                .password
                .extend(text.chars().filter(|c| !c.is_control()));
            // The loader trims values, so spaces at the ends could never be typed.
            self.save();
        }
    }

    pub fn backspace(&mut self) {
        if self.typing && self.settings.password.pop().is_some() {
            self.save();
        }
    }

    /// Escape; `false` asks to close the window.
    pub fn escape(&mut self) -> bool {
        let used = self.confirm || self.typing;
        self.confirm = false;
        self.typing = false;
        used
    }

    pub fn press(&mut self, x: f32, y: f32, now: Instant) -> Effect {
        self.monitor.demo.answer(now);
        let hit = self
            .hits
            .iter()
            .rev()
            .find(|(r, _)| r.contains(x, y))
            .copied();
        self.typing = false;
        let Some((rect, hit)) = hit else {
            return Effect::None;
        };
        match hit {
            Hit::Nav(pane) => self.show(pane),
            Hit::Set(field, value) => self.set(field, value),
            Hit::Slide(field, min, max) => {
                self.dragging = Some((field, rect, min, max));
                self.drag(x);
            }
            Hit::Password => self.typing = true,
            Hit::Reset => self.confirm = true,
            Hit::ConfirmReset(yes) => {
                self.confirm = false;
                if yes {
                    self.reset();
                }
            }
            Hit::Link(url) => return Effect::Open(url),
            Hit::History => {
                if let Some(text) = self.history.clone() {
                    self.monitor.show_history(&text, now);
                    self.scroll = 0.0;
                }
            }
            Hit::Monitor => {
                self.monitor
                    .click(x - self.monitor_at.0, y - self.monitor_at.1, now);
            }
        }
        Effect::None
    }

    pub fn drag(&mut self, x: f32) {
        if let Some((field, r, min, max)) = self.dragging {
            let t = ((x - r.x - 7.0) / (r.w - 14.0)).clamp(0.0, 1.0);
            self.set(field, min + (t * (max - min) as f32).round() as i64);
        }
    }

    pub fn release(&mut self) {
        self.dragging = None;
    }

    pub fn hover(&mut self, x: f32, y: f32) {
        self.monitor.hover = self.pane == Pane::About
            && self
                .monitor
                .button()
                .contains(x - self.monitor_at.0, y - self.monitor_at.1);
    }

    pub fn render(&mut self, f: &mut Frame, font: &Font, now: Instant) {
        f.clear(BACKGROUND);
        self.hits.clear();
        let width = WIDTH as f32 - SIDEBAR;
        if self.pane == Pane::About {
            self.about(f, font, SIDEBAR, width, now);
        } else {
            self.page(f, font, SIDEBAR, width);
        }
        self.sidebar(f, font);
        if let Some(error) = &self.error {
            let bar = Rect::new(SIDEBAR, HEIGHT as f32 - 22.0, width, 22.0);
            paint::fill(f, bar, [120, 30, 30], 1.0);
            paint::text(f, font, error, bar.x + 8.0, bar.y + 3.0, 1.0, TEXT, 1.0);
        }
        if self.confirm {
            self.dialog(f, font);
        }
    }

    fn sidebar(&mut self, f: &mut Frame, font: &Font) {
        paint::fill(f, Rect::new(0.0, 0.0, SIDEBAR, HEIGHT as f32), SIDE, 1.0);
        paint::text(f, font, "Settings", 16.0, 18.0, 1.0, DIM, 1.0);
        for (i, pane) in Pane::ALL.into_iter().enumerate() {
            let r = Rect::new(10.0, 46.0 + i as f32 * 34.0, SIDEBAR - 20.0, 30.0);
            if pane == self.pane {
                paint::fill_round(f, r, 6.0, 6.0, ACCENT, 1.0);
            }
            let tile = Rect::new(r.x + 6.0, r.y + 5.0, 20.0, 20.0);
            paint::fill_round(f, tile, 5.0, 5.0, pane.tint(), 1.0);
            let initial = &pane.title()[..1];
            paint::text(f, font, initial, tile.x + 6.0, tile.y + 2.0, 1.0, TEXT, 1.0);
            paint::text(f, font, pane.title(), r.x + 36.0, r.y + 7.0, 1.0, TEXT, 1.0);
            self.hits.push((r, Hit::Nav(pane)));
        }
    }

    fn page(&mut self, f: &mut Frame, font: &Font, left: f32, width: f32) {
        let mut y = 24.0 - self.scroll;
        let tile = Rect::new(left + (width - 54.0) / 2.0, y, 54.0, 54.0);
        paint::fill_round(f, tile, 12.0, 12.0, self.pane.tint(), 1.0);
        let initial = &self.pane.title()[..1];
        paint::text(
            f,
            font,
            initial,
            tile.x + 15.0,
            tile.y + 6.0,
            2.5,
            TEXT,
            1.0,
        );
        y += 66.0;
        centred(f, font, self.pane.title(), left, width, y, 1.5, TEXT);
        y += 30.0;
        for line in paint::wrap(self.pane.description(), 62) {
            centred(f, font, &line, left, width, y, 1.0, DIM);
            y += 16.0;
        }
        y += 14.0;
        let (x, w) = (left + 30.0, width - 60.0);
        for (title, rows) in sections(self.pane) {
            if !title.is_empty() {
                paint::text(f, font, title, x + 4.0, y, 1.0, TEXT, 1.0);
                y += 22.0;
            }
            // A title and a wrapped subtitle on the left, the control below them
            // when it is wide, else on the right.
            let laid: Vec<_> = rows
                .into_iter()
                .map(|r| {
                    let wide = matches!(r.control, Control::Slider(..) | Control::Choice(..))
                        || matches!(r.control, Control::Stepper(..));
                    let chars = match r.control {
                        Control::Password => 46,
                        _ if wide => 70,
                        _ => 56,
                    };
                    let subtitle: Vec<String> = if r.subtitle.is_empty() {
                        Vec::new()
                    } else {
                        paint::wrap(r.subtitle, chars)
                    };
                    let text = 16.0 + subtitle.len() as f32 * 16.0;
                    let height = 16.0 + text + if wide { 32.0 } else { 0.0 };
                    (r, subtitle, wide, height.max(44.0))
                })
                .collect();
            let total: f32 = laid.iter().map(|r| r.3).sum();
            paint::fill_round(f, Rect::new(x, y, w, total), 10.0, 10.0, BOX, 1.0);
            for (i, (r, subtitle, wide, height)) in laid.into_iter().enumerate() {
                if i > 0 {
                    paint::fill(f, Rect::new(x + 12.0, y, w - 24.0, 1.0), LINE, 1.0);
                }
                paint::text(f, font, r.title, x + 14.0, y + 10.0, 1.0, TEXT, 1.0);
                for (n, line) in subtitle.iter().enumerate() {
                    let ly = y + 28.0 + n as f32 * 16.0;
                    paint::text(f, font, line, x + 14.0, ly, 1.0, DIM, 1.0);
                }
                let at_y = if wide {
                    y + height - 34.0
                } else {
                    y + (height - 24.0) / 2.0
                };
                self.control(f, font, &r.control, x + 14.0, x + w - 14.0, at_y);
                y += height;
            }
            y += 18.0;
        }
        self.content_height = y + self.scroll;
    }

    /// Draw a control with its left edge at `left` (wide ones) or its right edge
    /// at `right`.
    fn control(
        &mut self,
        f: &mut Frame,
        font: &Font,
        control: &Control,
        left: f32,
        right: f32,
        y: f32,
    ) {
        match control {
            Control::Switch(field) => {
                let on = self.get(*field) != 0;
                let r = Rect::new(right - 40.0, y + 1.0, 40.0, 22.0);
                paint::fill_round(f, r, 11.0, 11.0, if on { ACCENT } else { CONTROL }, 1.0);
                let knob = if on { r.max_x() - 11.0 } else { r.x + 11.0 };
                paint::disc(f, knob, r.y + 11.0, 9.0, [255; 3], 1.0);
                self.hits.push((r, Hit::Set(*field, i64::from(!on))));
            }
            Control::Stepper(field, min, max, unit) => {
                let value = self.get(*field);
                // Larger steps far from the start of a long range.
                let step = |v: i64| {
                    if v >= 600 {
                        60
                    } else if v >= 60 {
                        10
                    } else if v >= 30 {
                        5
                    } else {
                        1
                    }
                };
                let less = (value - step(value - 1)).max(*min);
                let more = (value + step(value)).min(*max);
                self.button(
                    f,
                    font,
                    "-",
                    Rect::new(left, y, 28.0, 24.0),
                    false,
                    Hit::Set(*field, less),
                );
                self.button(
                    f,
                    font,
                    "+",
                    Rect::new(left + 32.0, y, 28.0, 24.0),
                    false,
                    Hit::Set(*field, more),
                );
                let text = format!("{value} {unit}");
                paint::text(f, font, &text, left + 72.0, y + 4.0, 1.0, TEXT, 1.0);
            }
            Control::Slider(field, min, max) => {
                let value = self.get(*field);
                let r = Rect::new(left, y, 360.0, 24.0);
                let t = (value - min) as f32 / (max - min) as f32;
                let knob = r.x + 7.0 + t * (r.w - 14.0);
                paint::fill_round(
                    f,
                    Rect::new(r.x, r.y + 10.0, r.w, 4.0),
                    2.0,
                    2.0,
                    CONTROL,
                    1.0,
                );
                paint::fill_round(
                    f,
                    Rect::new(r.x, r.y + 10.0, knob - r.x, 4.0),
                    2.0,
                    2.0,
                    ACCENT,
                    1.0,
                );
                paint::disc(f, knob, r.y + 12.0, 8.0, [255; 3], 1.0);
                let text = match field {
                    Field::Volume => format!("{value} %"),
                    Field::AutoMix => String::new(),
                    _ => value.to_string(),
                };
                paint::text(f, font, &text, r.max_x() + 14.0, r.y + 4.0, 1.0, TEXT, 1.0);
                self.hits.push((r, Hit::Slide(*field, *min, *max)));
            }
            Control::Choice(field, choices) => {
                let value = self.get(*field);
                let mut x = left;
                for (label, choice) in choices {
                    let r = Rect::new(x, y, paint::text_width(label, 1.0) + 20.0, 24.0);
                    self.button(
                        f,
                        font,
                        label,
                        r,
                        value == *choice,
                        Hit::Set(*field, *choice),
                    );
                    x += r.w + 2.0;
                }
            }
            Control::Password => {
                let r = Rect::new(right - 180.0, y, 180.0, 24.0);
                paint::fill_round(f, r, 5.0, 5.0, BACKGROUND, 1.0);
                let border = if self.typing { ACCENT } else { CONTROL };
                paint::stroke_round(f, r, 5.0, 1.0, border, 1.0);
                let mut shown = "*".repeat(self.settings.password.chars().count().min(20));
                if self.typing {
                    shown.push('_');
                }
                paint::text(f, font, &shown, r.x + 6.0, r.y + 4.0, 1.0, TEXT, 1.0);
                self.hits.push((r, Hit::Password));
            }
            Control::Reset => {
                let r = Rect::new(right - 170.0, y, 170.0, 24.0);
                self.button(f, font, "Reset to Defaults...", r, false, Hit::Reset);
            }
        }
    }

    fn button(&mut self, f: &mut Frame, font: &Font, label: &str, r: Rect, chosen: bool, hit: Hit) {
        paint::fill_round(f, r, 5.0, 5.0, if chosen { ACCENT } else { CONTROL }, 1.0);
        let x = r.x + (r.w - paint::text_width(label, 1.0)) / 2.0;
        paint::text(f, font, label, x, r.y + (r.h - 16.0) / 2.0, 1.0, TEXT, 1.0);
        self.hits.push((r, hit));
    }

    fn about(&mut self, f: &mut Frame, font: &Font, left: f32, width: f32, now: Instant) {
        let mut y = 18.0 - self.scroll;
        let at = (left + (width - monitor::WIDTH) / 2.0, y);
        self.monitor_at = at;
        self.monitor.render(f, font, at.0, at.1, now);
        self.hits.push((
            Rect::new(at.0, at.1, monitor::WIDTH, monitor::HEIGHT),
            Hit::Monitor,
        ));
        y += monitor::HEIGHT + 20.0;
        let mut block = |f: &mut Frame, text: &str, size: f32, color: Rgb, gap: f32| {
            for line in paint::wrap(text, (480.0 / (8.0 * size)) as usize) {
                centred(f, font, &line, left, width, y, size, color);
                y += 16.0 * size + 1.0;
            }
            y += gap;
        };
        // The original: "FakeDOS for macOS".
        block(f, "FakeDOS", 1.5, TEXT, 4.0);
        block(f, "The most realistic DOS since DOS.", 1.0, TEXT, 8.0);
        block(
            f,
            "It simulates. It pretends. It lies convincingly.\nYour files are never touched.",
            1.0,
            DIM,
            10.0,
        );
        block(f, "Started in 1991 as a Turbo Pascal prank on a FidoNet BBS, lived its first life as a screen saver for Microsoft Windows and was rewritten in Swift for macOS.", 1.0, DIM, 10.0);
        block(
            f,
            "Version 2.06 \"Plaka Teller\"\nSchibulski goes to Bollywood",
            1.0,
            TEXT,
            8.0,
        );
        block(f, "This is an unofficial rewrite in Rust and SDL3, not affiliated with the authors of FakeDOS.", 1.0, DIM, 10.0);
        let mut links: Vec<(&str, Hit)> = vec![
            ("fakedos.com", Hit::Link(WEBSITE)),
            ("Join us on Discord", Hit::Link(DISCORD)),
        ];
        if self.history.is_some() {
            links.insert(1, ("Show the history on the monitor", Hit::History));
        }
        for (label, hit) in links {
            let w = paint::text_width(label, 1.0) + 24.0;
            let r = Rect::new(left + (width - w) / 2.0, y, w, 24.0);
            self.button(f, font, label, r, false, hit);
            y += 30.0;
        }
        y += 8.0;
        centred(
            f,
            font,
            "(c) 1991-2026 by Klaus Rössler & Roger Kirchhoff",
            left,
            width,
            y,
            1.0,
            DIM,
        );
        y += 20.0;
        centred(
            f,
            font,
            "May the FAKE be with you!",
            left,
            width,
            y,
            1.0,
            DIM,
        );
        self.content_height = y + 40.0 + self.scroll;
    }

    fn dialog(&mut self, f: &mut Frame, font: &Font) {
        // Only the dialog's buttons work while it is open.
        self.hits.clear();
        let all = Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32);
        paint::fill(f, all, [0; 3], 0.5);
        let r = Rect::new(240.0, 240.0, 400.0, 160.0);
        paint::fill_round(f, r, 12.0, 12.0, BOX, 1.0);
        centred(
            f,
            font,
            "Reset all settings to defaults?",
            r.x,
            r.w,
            r.y + 20.0,
            1.0,
            TEXT,
        );
        let detail = "This will restore all FakeDOS settings to their factory defaults. This cannot be undone.";
        for (i, line) in paint::wrap(detail, 44).iter().enumerate() {
            centred(
                f,
                font,
                line,
                r.x,
                r.w,
                r.y + 50.0 + i as f32 * 16.0,
                1.0,
                DIM,
            );
        }
        let cancel = Rect::new(r.x + 60.0, r.max_y() - 44.0, 120.0, 26.0);
        self.button(f, font, "Cancel", cancel, false, Hit::ConfirmReset(false));
        let reset = Rect::new(r.max_x() - 180.0, r.max_y() - 44.0, 120.0, 26.0);
        self.button(f, font, "Reset", reset, true, Hit::ConfirmReset(true));
    }
}

#[allow(clippy::too_many_arguments)] // A drawing primitive.
fn centred(f: &mut Frame, font: &Font, s: &str, left: f32, width: f32, y: f32, size: f32, c: Rgb) {
    let x = left + (width - paint::text_width(s, size)) / 2.0;
    paint::text(f, font, s, x, y, size, c, 1.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::monitor::Label;

    fn open(name: &str) -> (Preferences, PathBuf) {
        let dir = std::env::temp_dir().join(format!("fakedos-prefs-{name}-{}", std::process::id()));
        let now = Instant::now();
        let monitor = Monitor::new(Label::load(&dir), true, now, 1);
        let prefs = Preferences::new(dir.join("fdos.cfg"), Pane::General, monitor, None).unwrap();
        (prefs, dir)
    }

    #[test]
    fn changes_are_written_at_once() {
        let (mut prefs, dir) = open("write");
        assert!(!dir.exists(), "opening the window creates nothing");
        prefs.set(Field::Warp, 5);
        prefs.set(Field::Guest(1), 0);
        prefs.set(Field::Idle, 0);
        prefs.typing = true;
        prefs.typed("pw");
        prefs.backspace();
        let saved = Settings::load(&dir.join("fdos.cfg")).unwrap();
        assert_eq!(
            (saved.warp, saved.guest_levels[1], &*saved.password),
            (5, 0, "p")
        );
        assert_eq!(config::load_idle(&dir.join("fdos.cfg")), 0);
        prefs.reset();
        assert_eq!(
            Settings::load(&dir.join("fdos.cfg")).unwrap(),
            Settings::default()
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn every_control_maps_to_a_stored_value() {
        let (mut prefs, dir) = open("fields");
        for pane in Pane::ALL {
            for (_, rows) in sections(pane) {
                for row in rows {
                    let (field, value) = match row.control {
                        Control::Switch(field) => (field, 1 - prefs.get(field)),
                        Control::Stepper(field, min, ..) | Control::Slider(field, min, _) => {
                            (field, min)
                        }
                        Control::Choice(field, choices) => (field, choices[0].1),
                        Control::Password | Control::Reset => continue,
                    };
                    prefs.set(field, value);
                    assert_eq!(prefs.get(field), value, "{field:?}");
                }
            }
        }
        let saved = Settings::load(&dir.join("fdos.cfg")).unwrap();
        assert_eq!(saved, prefs.settings);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
