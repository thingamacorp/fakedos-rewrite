//! The Windows 95 desktop (W95Session / W95Canvas in the original), 640x480 indexed colour.
//! Addresses are x86-64 addresses in the original binary. Anything marked GUESS was not recovered.

use crate::{
    graphics::{Font, Frame},
    machine::scaled_delay,
    vfs::Filesystem,
};
use std::{
    path::Path,
    time::{Duration, Instant},
};

mod demo;

/// W95Canvas palette (the 16 VGA colours in Windows order).
const C: [[u8; 3]; 16] = [
    [0, 0, 0],
    [128, 0, 0],
    [0, 128, 0],
    [128, 128, 0],
    [0, 0, 128],
    [128, 0, 128],
    [0, 128, 128],
    [192, 192, 192],
    [128, 128, 128],
    [255, 0, 0],
    [0, 255, 0],
    [255, 255, 0],
    [0, 0, 255],
    [255, 0, 255],
    [0, 255, 255],
    [255, 255, 255],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Rect {
    const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn has(&self, px: i32, py: i32) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
    }
}

/// What the frontend has to do after an input or a timer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Leave the desktop for the DOS prompt.
    Exit,
    /// A disk click (SoundEffect 9) during the startup/shutdown pictures.
    Click,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    MyComputer,
    ControlPanel,
    Printers,
    RecycleBin,
    Folder(String),
}
impl Kind {
    /// openWindow 0x1000a0830.
    fn size(&self) -> (i32, i32) {
        match self {
            Kind::MyComputer => (330, 230),
            Kind::ControlPanel | Kind::Folder(_) => (420, 300),
            Kind::Printers | Kind::RecycleBin => (300, 200),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Action {
    Open(Kind),
    /// Run a program that does not exist on the fake disk: "Cannot find the file".
    Run {
        name: String,
        path: String,
    },
    /// A file on the fake disk: anything but COMMAND crashes Windows.
    Execute(String),
    FloppyA,
    Network,
    NewHardware,
    DosPrompt,
    RunDialog,
    ShutDown,
    Nothing,
}

#[derive(Clone)]
struct Item {
    label: String,
    icon: &'static str,
    action: Action,
}
fn item(label: &str, icon: &'static str, action: Action) -> Item {
    Item {
        label: label.into(),
        icon,
        action,
    }
}
fn program(label: &str, icon: &'static str, path: &str) -> Item {
    item(
        label,
        icon,
        Action::Run {
            name: label.into(),
            path: path.into(),
        },
    )
}

/// openWindow 0x1000a0830 item lists.
fn window_items(kind: &Kind, fs: &Filesystem) -> Vec<Item> {
    match kind {
        Kind::MyComputer => vec![
            item("3\u{bd} Floppy (A:)", "floppy", Action::FloppyA),
            item(
                "Ms-dos (C:)",
                "hardDrive",
                Action::Open(Kind::Folder("C:\\".into())),
            ),
            item(
                "Control Panel",
                "controlPanel",
                Action::Open(Kind::ControlPanel),
            ),
            item("Printers", "printers", Action::Open(Kind::Printers)),
        ],
        Kind::ControlPanel => {
            let mut items = vec![item(
                "Add New Hardware",
                "unknownDevice",
                Action::NewHardware,
            )];
            for (label, cpl) in [
                ("Add/Remove Programs", "APPWIZ"),
                ("Date/Time", "TIMEDATE"),
                ("Display", "DESK"),
                ("Fonts", "MAIN"),
                ("Keyboard", "MAIN"),
                ("Modems", "MODEM"),
                ("Mouse", "MAIN"),
                ("Multimedia", "MMSYS"),
                ("Network", "NETCPL"),
                ("Passwords", "PASSWORD"),
                ("Regional Settings", "INTL"),
                ("Sounds", "MMSYS"),
                ("System", "SYSDM"),
            ] {
                items.push(program(
                    label,
                    "program",
                    &format!("C:\\WINDOWS\\SYSTEM\\{cpl}.CPL"),
                ));
            }
            items.push(item("Printers", "printers", Action::Open(Kind::Printers)));
            items
        }
        Kind::Printers => vec![program(
            "Add Printer",
            "printers",
            "C:\\WINDOWS\\SYSTEM\\MSPRINT.DLL",
        )],
        Kind::RecycleBin => Vec::new(),
        Kind::Folder(path) => folder_items(path, fs),
    }
}

/// Folder view: "." and ".." dropped, directories first, each group sorted; directory
/// labels are capitalised, file labels keep the full DOS name.
fn folder_items(path: &str, fs: &Filesystem) -> Vec<Item> {
    let entries = fs.directories.get(path).cloned().unwrap_or_default();
    let (mut dirs, mut files): (Vec<_>, Vec<_>) = entries
        .into_iter()
        .filter(|e| e.name != "." && e.name != "..")
        .partition(|e| e.directory);
    dirs.sort_by_key(|e| e.full_name());
    files.sort_by_key(|e| e.full_name());
    let base = path.trim_end_matches('\\');
    let dirs = dirs.iter().map(|e| {
        item(
            &capitalize(&e.full_name()),
            "folder",
            Action::Open(Kind::Folder(format!("{base}\\{}", e.full_name()))),
        )
    });
    let files = files.iter().map(|e| {
        let name = e.full_name();
        let icon = match e.ext.as_str() {
            "EXE" | "COM" | "BAT" => "program",
            _ => "document",
        };
        item(&name, icon, Action::Execute(name.clone()))
    });
    dirs.chain(files).collect()
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f
            .to_uppercase()
            .chain(c.flat_map(char::to_lowercase))
            .collect(),
        None => String::new(),
    }
}

fn title_of(kind: &Kind) -> (String, &'static str) {
    match kind {
        Kind::MyComputer => ("My Computer".into(), "myComputer16"),
        Kind::ControlPanel => ("Control Panel".into(), "program16"),
        Kind::Printers => ("Printers".into(), "folder16"),
        Kind::RecycleBin => ("Recycle Bin".into(), "recycleBin16"),
        Kind::Folder(p) if p == "C:\\" => ("Ms-dos (C:)".into(), "folder16"),
        Kind::Folder(p) => (capitalize(p.rsplit('\\').next().unwrap_or(p)), "folder16"),
    }
}

struct Window {
    id: u32,
    kind: Kind,
    title: String,
    icon: &'static str,
    rect: Rect,
    restore: Option<Rect>,
    minimized: bool,
    scroll: i32,
    selected: Option<usize>,
    items: Vec<Item>,
}
impl Window {
    /// drawWindow 0x1000ae910: columns, visible rows and total rows of the icon grid.
    fn grid(&self) -> (i32, i32, i32) {
        let cols = ((self.rect.w - 32) / 75).max(1);
        let rows = ((self.rect.h - 73) / 62).max(1);
        let total = (self.items.len() as i32 + cols - 1) / cols;
        (cols, rows, total)
    }
    fn has_scroll(&self) -> bool {
        let (_, rows, total) = self.grid();
        total > rows
    }
    /// Cell origin of item `i`, if it is on screen.
    fn cell(&self, i: usize) -> Option<(i32, i32)> {
        let (cols, _, _) = self.grid();
        let row = i as i32 / cols - self.scroll;
        let x = self.rect.x + 8 + (i as i32 % cols) * 75;
        let y = self.rect.y + 47 + row * 62;
        let visible = row >= 0 && (row == 0 || y + 50 <= self.rect.y + self.rect.h - 24);
        visible.then_some((x, y))
    }
    fn item_at(&self, x: i32, y: i32) -> Option<usize> {
        (0..self.items.len()).find(|&i| {
            self.cell(i)
                .is_some_and(|(cx, cy)| Rect::new(cx, cy, 75, 60).has(x, y))
        })
    }
    fn caption(&self) -> Rect {
        Rect::new(self.rect.x + 3, self.rect.y + 3, self.rect.w - 6, 18)
    }
    /// caption 0x10013b580 button rectangles: close, maximise, minimise.
    fn caption_buttons(&self) -> [Rect; 3] {
        let c = self.caption();
        let bx = c.x + c.w - 18;
        [
            Rect::new(bx, c.y + 2, 16, 14),
            Rect::new(bx - 18, c.y + 2, 16, 14),
            Rect::new(bx - 34, c.y + 2, 16, 14),
        ]
    }
    fn scrollbar(&self) -> Rect {
        Rect::new(
            self.rect.x + self.rect.w - 21,
            self.rect.y + 43,
            16,
            self.rect.h - 69,
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MenuKind {
    Start,
    Programs,
    Accessories,
    StartUp,
    Documents,
    Settings,
    Find,
}
struct MenuItem {
    label: &'static str,
    icon: &'static str,
    action: Action,
    submenu: Option<MenuKind>,
    disabled: bool,
    separator: bool,
}
fn entry(label: &'static str, icon: &'static str, action: Action) -> MenuItem {
    MenuItem {
        label,
        icon,
        action,
        submenu: None,
        disabled: false,
        separator: false,
    }
}
fn sub(label: &'static str, icon: &'static str, menu: MenuKind) -> MenuItem {
    MenuItem {
        submenu: Some(menu),
        ..entry(label, icon, Action::Nothing)
    }
}
fn disabled(label: &'static str, icon: &'static str) -> MenuItem {
    MenuItem {
        disabled: true,
        ..entry(label, icon, Action::Nothing)
    }
}
fn run(label: &'static str, icon: &'static str, path: &str) -> MenuItem {
    entry(
        label,
        icon,
        Action::Run {
            name: label.into(),
            path: path.into(),
        },
    )
}

/// startItems 0x1000ae110.
fn menu_items(kind: MenuKind) -> Vec<MenuItem> {
    match kind {
        MenuKind::Start => vec![
            sub("Programs", "startPrograms", MenuKind::Programs),
            sub("Documents", "startDocuments", MenuKind::Documents),
            sub("Settings", "startSettings", MenuKind::Settings),
            sub("Find", "startFind", MenuKind::Find),
            run("Help", "startHelp", "C:\\WINDOWS\\WINHELP.EXE"),
            entry("Run...", "startRun", Action::RunDialog),
            MenuItem {
                separator: true,
                ..disabled("", "")
            },
            entry("Shut Down...", "shutDown", Action::ShutDown),
        ],
        MenuKind::Programs => vec![
            sub("Accessories", "folder16", MenuKind::Accessories),
            sub("StartUp", "folder16", MenuKind::StartUp),
            run(
                "Microsoft Exchange",
                "program16",
                "C:\\PROGRA~1\\MICROS~1\\EXCHNG32.EXE",
            ),
            entry("MS-DOS Prompt", "msdos16", Action::DosPrompt),
            run(
                "The Microsoft Network",
                "program16",
                "C:\\PROGRA~1\\THEMIC~1\\MSNVIEWR.EXE",
            ),
            entry(
                "Windows Explorer",
                "program16",
                Action::Open(Kind::Folder("C:\\".into())),
            ),
        ],
        MenuKind::Accessories => vec![
            run("Calculator", "program16", "C:\\WINDOWS\\CALC.EXE"),
            run("Notepad", "document16", "C:\\WINDOWS\\NOTEPAD.EXE"),
            run("Paint", "program16", "C:\\WINDOWS\\PBRUSH.EXE"),
            run(
                "WordPad",
                "document16",
                "C:\\PROGRA~1\\ACCESS~1\\WORDPAD.EXE",
            ),
        ],
        MenuKind::StartUp | MenuKind::Documents => vec![disabled("(Empty)", "document16")],
        MenuKind::Settings => vec![
            entry(
                "Control Panel",
                "program16",
                Action::Open(Kind::ControlPanel),
            ),
            entry("Printers", "folder16", Action::Open(Kind::Printers)),
            disabled("Taskbar...", "program16"),
        ],
        MenuKind::Find => vec![
            disabled("Files or Folders...", "document16"),
            disabled("Computer...", "myComputer16"),
        ],
    }
}

struct Menu {
    kind: MenuKind,
    rect: Rect,
}
impl Menu {
    /// Item rectangles (itemRect): 32px Start rows with a 9px separator, 20px submenu rows.
    fn item_rects(&self) -> Vec<Rect> {
        let r = self.rect;
        let mut y = r.y + 3;
        menu_items(self.kind)
            .iter()
            .map(|it| {
                let rect = if self.kind == MenuKind::Start {
                    Rect::new(r.x + 25, y, r.w - 28, if it.separator { 9 } else { 32 })
                } else {
                    Rect::new(r.x + 3, y, r.w - 6, 20)
                };
                y += rect.h;
                rect
            })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum DialogKind {
    Message {
        title: String,
        lines: Vec<String>,
        buttons: Vec<&'static str>,
        retry: Option<Action>,
    },
    NewHardware {
        choice: usize,
    },
    Copying {
        started: Instant,
        length: Duration,
    },
    Run {
        text: String,
    },
    ShutDown {
        choice: usize,
    },
}

/// Texts of drawDialog 0x1000a5120.
const SHUTDOWN_CHOICES: [&str; 4] = [
    "Shut down the computer?",
    "Restart the computer?",
    "Restart the computer in MS-DOS mode?",
    "Close all programs and log on as a different user?",
];
const DRIVER_CHOICES: [&str; 4] = [
    "Windows default driver",
    "Driver from disk provided by hardware manufacturer",
    "Do not install a driver (Windows will not prompt you again)",
    "Select from a list of alternate drivers",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Starting(Instant),
    Desktop,
    ShuttingDown {
        restart: bool,
        until: Instant,
    },
    SafeToTurnOff(Instant),
    /// The blue screen (w95Bluescreen 0x100096400), until a key or this instant.
    Bluescreen(Instant),
    /// The shutdown picture at the end of AutoMode's demo.
    Leaving(Instant),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Press {
    Start,
    Caption { id: u32, button: usize },
    Dialog(usize),
}

struct Drag {
    id: u32,
    grab: (i32, i32),
    at: (i32, i32),
}

struct Picture {
    palette: Vec<[u8; 3]>,
    pixels: Vec<u8>,
}
impl Picture {
    fn load(path: &Path) -> Option<Self> {
        let raw = std::fs::read(path).ok()?;
        if raw.len() != 768 + 640 * 480 {
            return None;
        }
        Some(Self {
            palette: raw[..768]
                .chunks_exact(3)
                .map(|c| [c[0], c[1], c[2]])
                .collect(),
            pixels: raw[768..].to_vec(),
        })
    }
}

pub struct Win95 {
    windows: Vec<Window>,
    next_id: u32,
    desktop_selected: Option<usize>,
    menus: Vec<Menu>,
    hover: (i32, i32),
    dialog: Option<DialogKind>,
    press: Option<Press>,
    drag: Option<Drag>,
    /// An action waiting for the fake disk (busyWait): hourglass pointer meanwhile.
    pending: Option<(Instant, Action)>,
    hardware_at: Option<Instant>,
    phase: Phase,
    now: Instant,
    warp: u8,
    next_click: Instant,
    seed: u64,
    started: Instant,
    start_picture: Option<Picture>,
    shutdown_picture: Option<Picture>,
    safe_picture: Option<Picture>,
    demo: demo::Demo,
}

/// (label, sprite) of the desktop icons (table 0x10018e2b8).
const DESKTOP_ICONS: [(&str, &str); 3] = [
    ("My Computer", "myComputer"),
    ("Network Neighborhood", "network"),
    ("Recycle Bin", "recycleBin"),
];

/// `max((10 - warp) / 9, 0.25) * ms`, the picture timing of boot 0x100097440.
fn picture_time(ms: u64, warp: u8) -> Duration {
    scaled_delay(ms, warp).max(Duration::from_millis(ms / 4))
}

impl Win95 {
    pub fn new(data: &Path, now: Instant, warp: u8) -> Self {
        let start_picture = Picture::load(&data.join("win95_start.raw"));
        let phase = if start_picture.is_some() {
            Phase::Starting(now + picture_time(4200, warp))
        } else {
            Phase::Desktop
        };
        Self {
            windows: Vec::new(),
            next_id: 0,
            desktop_selected: None,
            menus: Vec::new(),
            hover: (0, 0),
            dialog: None,
            press: None,
            drag: None,
            pending: None,
            hardware_at: (phase == Phase::Desktop).then(|| now + picture_time(3000, warp)),
            phase,
            now,
            warp,
            next_click: now,
            seed: 0x9e37_79b9_7f4a_7c15,
            started: now,
            start_picture,
            shutdown_picture: Picture::load(&data.join("win95_shutdown.raw")),
            safe_picture: Picture::load(&data.join("win95_safe.raw")),
            demo: demo::Demo::new(now),
        }
    }

    /// The blue screen is the 80x25 text screen; everything else is 640x480.
    pub fn frame_size(&self) -> (usize, usize) {
        match self.phase {
            Phase::Bluescreen(_) => (640, 400),
            _ => (640, 480),
        }
    }

    fn random(&mut self, range: u64) -> u64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        self.seed % range
    }

    /// Advance timers. Returns a click to play or the request to leave the desktop.
    pub fn tick(&mut self, now: Instant) -> Option<Outcome> {
        self.now = now;
        match self.phase {
            Phase::Starting(until) if now >= until => {
                self.phase = Phase::Desktop;
                // 2000 ms of disk activity on the desktop, then up to 3000 ms more until the
                // New Hardware dialog.
                self.demo.from = now + scaled_delay(2000, self.warp);
                self.hardware_at = Some(self.demo.from + picture_time(3000, self.warp));
            }
            Phase::ShuttingDown { restart, until } if now >= until => {
                if restart {
                    self.restart(now);
                } else if self.safe_picture.is_some() {
                    self.phase = Phase::SafeToTurnOff(now + Duration::from_secs(5));
                } else {
                    return Some(Outcome::Exit);
                }
            }
            Phase::SafeToTurnOff(until) | Phase::Bluescreen(until) | Phase::Leaving(until)
                if now >= until =>
            {
                return Some(Outcome::Exit)
            }
            _ => {}
        }
        if matches!(
            self.phase,
            Phase::Starting(_) | Phase::ShuttingDown { .. } | Phase::Leaving(_)
        ) && now >= self.next_click
        {
            let gap = 50 + self.random(200);
            self.next_click = now + Duration::from_millis(gap);
            return Some(Outcome::Click);
        }
        if self.phase == Phase::Desktop
            && self.dialog.is_none()
            && self.hardware_at.is_some_and(|t| now >= t)
        {
            self.hardware_at = None;
            self.menus.clear();
            self.dialog = Some(DialogKind::NewHardware { choice: 0 });
        }
        if let Some(DialogKind::Copying { started, length }) = self.dialog {
            if now >= started + length {
                self.dialog = None;
            }
        }
        None
    }

    fn restart(&mut self, now: Instant) {
        self.windows.clear();
        self.menus.clear();
        self.dialog = None;
        self.desktop_selected = None;
        self.pending = None;
        self.hardware_at = None;
        self.phase = if self.start_picture.is_some() {
            Phase::Starting(now + picture_time(4200, self.warp))
        } else {
            Phase::Desktop
        };
    }

    fn active_id(&self) -> Option<u32> {
        self.windows
            .iter()
            .rev()
            .find(|w| !w.minimized)
            .map(|w| w.id)
    }
    fn index(&self, id: u32) -> Option<usize> {
        self.windows.iter().position(|w| w.id == id)
    }
    fn raise(&mut self, id: u32) {
        if let Some(i) = self.index(id) {
            let mut w = self.windows.remove(i);
            w.minimized = false;
            self.windows.push(w);
        }
    }

    /// openWindow 0x1000a0830: an already open window is raised; new ones cascade by 24px.
    fn open(&mut self, kind: Kind, fs: &Filesystem) {
        if let Some(id) = self.windows.iter().find(|w| w.kind == kind).map(|w| w.id) {
            self.raise(id);
            return;
        }
        let (w, h) = kind.size();
        let n = self.windows.len() as i32;
        let rect = Rect::new(
            (40 + 24 * n).min(640 - w).max(0),
            (30 + 24 * n).min(452 - h).max(0),
            w,
            h,
        );
        let (title, icon) = title_of(&kind);
        let items = window_items(&kind, fs);
        self.next_id += 1;
        self.windows.push(Window {
            id: self.next_id,
            kind,
            title,
            icon,
            rect,
            restore: None,
            minimized: false,
            scroll: 0,
            selected: None,
            items,
        });
    }

    fn message(
        &mut self,
        title: &str,
        lines: &[&str],
        buttons: &[&'static str],
        retry: Option<Action>,
    ) {
        self.dialog = Some(DialogKind::Message {
            title: title.into(),
            lines: lines.iter().map(|s| (*s).into()).collect(),
            buttons: buttons.to_vec(),
            retry,
        });
    }

    /// perform 0x10009d530: the fake disk works for a while before anything happens.
    fn perform(&mut self, action: Action) {
        let ms = match action {
            Action::Nothing => return,
            Action::FloppyA => 1500,
            Action::Run { .. } => 300,
            Action::Execute(_) => 700,
            Action::Open(_) => 600,
            _ => 0,
        };
        self.pending = Some((self.now + scaled_delay(ms, self.warp), action));
    }

    fn complete(&mut self, action: Action, fs: &Filesystem) -> Option<Outcome> {
        match action {
            Action::Open(kind) => {
                // A new window crashes one time in twelve, except under the ghost
                // (0x10009da91).
                let new = !self.windows.iter().any(|w| w.kind == kind);
                if new && self.demo.script.is_none() && self.random(12) == 0 {
                    self.bluescreen();
                } else {
                    self.open(kind, fs);
                }
            }
            Action::Execute(name) => {
                if name.to_uppercase().starts_with("COMMAND") {
                    return Some(Outcome::Exit);
                }
                self.bluescreen();
            }
            // w95CannotFind 0x1000972f0.
            Action::Run { name, path } => {
                let first = format!("Cannot find the file '{path}' (or one of its");
                self.message(
                    &name,
                    &[
                        &first,
                        "components). Make sure the path and filename are correct and",
                        "that all required libraries are available.",
                    ],
                    &["OK"],
                    None,
                );
            }
            Action::FloppyA => self.message(
                "3\u{bd} Floppy (A:)",
                &["A:\\ is not accessible.", "", "The device is not ready."],
                &["Retry", "Cancel"],
                Some(Action::FloppyA),
            ),
            Action::Network => self.message(
                "Network Neighborhood",
                &[
                    "Unable to browse the network.",
                    "",
                    "The network is not accessible.",
                ],
                &["OK"],
                None,
            ),
            Action::NewHardware => self.dialog = Some(DialogKind::NewHardware { choice: 0 }),
            Action::RunDialog => {
                self.dialog = Some(DialogKind::Run {
                    text: String::new(),
                })
            }
            Action::ShutDown => self.dialog = Some(DialogKind::ShutDown { choice: 0 }),
            Action::DosPrompt => return Some(Outcome::Exit),
            Action::Nothing => {}
        }
        None
    }

    fn bluescreen(&mut self) {
        // The ghost's is left after 4 s; otherwise autorun gives up after
        // max(AutoTypeStart, 5) s (0x100096840..0x100096898).
        let secs = if self.demo.script.is_some() {
            4
        } else {
            self.demo.autorun.map_or(3600, |s| s.max(5))
        };
        self.menus.clear();
        self.dialog = None;
        self.demo.script = None;
        self.phase = Phase::Bluescreen(self.now + Duration::from_secs(secs));
    }

    fn finish_pending(&mut self, fs: &Filesystem) -> Option<Outcome> {
        match &self.pending {
            Some((t, _)) if self.now >= *t => {
                let (_, action) = self.pending.take()?;
                self.complete(action, fs)
            }
            _ => None,
        }
    }

    /// Call once per frame after `tick`.
    pub fn update(&mut self, now: Instant, fs: &Filesystem, font: &Font) -> Option<Outcome> {
        let out = self.tick(now);
        let done = self.finish_pending(fs);
        done.or_else(|| self.run_demo(font, fs)).or(out)
    }

    /// dialogRect 0x1000a22d0.
    fn dialog_rect(&self, dialog: &DialogKind, font: &Font) -> Rect {
        match dialog {
            DialogKind::Message { lines, buttons, .. } => {
                let text = lines.iter().map(|l| width(font, l)).max().unwrap_or(0);
                let w = (text + 80).max(buttons.len() as i32 * 81 + 20);
                let h = lines.len() as i32 * 13 + 100;
                Rect::new((640 - w) / 2, (480 - h) / 2, w, h)
            }
            DialogKind::NewHardware { .. } => Rect::new(110, 90, 420, 256),
            DialogKind::Copying { .. } => Rect::new(140, 180, 360, 110),
            DialogKind::Run { .. } => Rect::new(8, 284, 350, 160),
            DialogKind::ShutDown { .. } => Rect::new(130, 120, 380, 210),
        }
    }

    /// dialogButtons / dialogButtonRects 0x10009f4a0: 75x23 buttons at 81px pitch.
    fn dialog_buttons(&self, font: &Font) -> Vec<(&'static str, Rect)> {
        let Some(dialog) = &self.dialog else {
            return Vec::new();
        };
        let r = self.dialog_rect(dialog, font);
        let (labels, x, y): (Vec<&str>, i32, i32) = match dialog {
            DialogKind::Message { buttons, .. } => {
                let n = buttons.len() as i32;
                (
                    buttons.clone(),
                    r.x + (r.w - (n * 81 - 6)) / 2,
                    r.y + r.h - 35,
                )
            }
            DialogKind::NewHardware { .. } => (
                vec!["OK", "Cancel", "Help"],
                r.x + r.w - 249,
                r.y + r.h - 36,
            ),
            DialogKind::Copying { .. } => (Vec::new(), 0, 0),
            DialogKind::Run { .. } => (
                vec!["OK", "Cancel", "Browse..."],
                r.x + r.w - 239,
                r.y + r.h - 36,
            ),
            DialogKind::ShutDown { .. } => {
                (vec!["Yes", "No", "Help"], r.x + r.w - 249, r.y + r.h - 36)
            }
        };
        labels
            .into_iter()
            .enumerate()
            .map(|(i, l)| (l, Rect::new(x + 81 * i as i32, y, 75, 23)))
            .collect()
    }

    /// radioRects 0x1000a2970.
    fn radio_rects(&self) -> Vec<Rect> {
        match &self.dialog {
            Some(DialogKind::NewHardware { .. }) => (0..4)
                .map(|i| Rect::new(132, 198 + 22 * i, 360, 18))
                .collect(),
            Some(DialogKind::ShutDown { .. }) => (0..4)
                .map(|i| Rect::new(192, 176 + 22 * i, 300, 18))
                .collect(),
            _ => Vec::new(),
        }
    }

    fn dialog_close(&self, font: &Font) -> Option<Rect> {
        let r = self.dialog_rect(self.dialog.as_ref()?, font);
        Some(Rect::new(r.x + r.w - 21, r.y + 5, 16, 14))
    }

    /// Press dialog button `i`; `None` is the close box.
    fn dialog_button(&mut self, i: Option<usize>) -> Option<Outcome> {
        let dialog = self.dialog.take()?;
        match (dialog, i) {
            (DialogKind::Message { retry: Some(a), .. }, Some(0)) => self.perform(a),
            (DialogKind::NewHardware { .. }, Some(0)) => {
                // GUESS: duration of the copy; tick 0x100099490 was not decoded.
                self.dialog = Some(DialogKind::Copying {
                    started: self.now,
                    length: picture_time(3000, self.warp),
                });
            }
            (d @ DialogKind::NewHardware { .. }, Some(2))
            | (d @ DialogKind::ShutDown { .. }, Some(2)) => self.dialog = Some(d),
            (DialogKind::Run { text }, Some(0)) => return self.run_command(&text),
            (d @ DialogKind::Run { .. }, Some(2)) => self.dialog = Some(d),
            (DialogKind::ShutDown { choice }, Some(0)) => {
                if choice == 2 {
                    return Some(Outcome::Exit);
                }
                if choice == 3 {
                    // GUESS: logging on again just restarts the desktop.
                    self.restart(self.now);
                } else if self.shutdown_picture.is_some() {
                    self.windows.clear();
                    self.phase = Phase::ShuttingDown {
                        restart: choice == 1,
                        until: self.now + picture_time(3000, self.warp),
                    };
                } else if choice == 1 {
                    self.restart(self.now);
                } else {
                    return Some(Outcome::Exit);
                }
            }
            _ => {}
        }
        None
    }

    fn run_command(&mut self, text: &str) -> Option<Outcome> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        // perform 0x10009d530: anything starting with "COMMAND" opens the DOS prompt.
        if text.to_uppercase().starts_with("COMMAND") {
            return Some(Outcome::Exit);
        }
        self.perform(Action::Run {
            name: text.into(),
            path: text.into(),
        });
        None
    }

    /// Typed text goes to the Run dialog.
    pub fn text_input(&mut self, text: &str) {
        if let Some(DialogKind::Run { text: t }) = &mut self.dialog {
            for c in text.chars().filter(|c| !c.is_control()) {
                if t.chars().count() < 40 {
                    t.push(c);
                }
            }
        }
    }
    pub fn backspace(&mut self) {
        if let Some(DialogKind::Run { text }) = &mut self.dialog {
            text.pop();
        }
    }
    pub fn enter(&mut self) -> Option<Outcome> {
        if self.safe_screen_input() {
            return Some(Outcome::Exit);
        }
        match self.dialog {
            Some(DialogKind::Copying { .. }) | None => None,
            Some(_) => self.dialog_button(Some(0)),
        }
    }
    /// Escape closes a dialog or menu; returns false if there was nothing to close.
    pub fn escape(&mut self) -> bool {
        if !self.menus.is_empty() {
            self.menus.clear();
            true
        } else {
            matches!(self.phase, Phase::Desktop) && self.dialog.take().is_some()
        }
    }
    /// Any key or click on "safe to turn off" or the blue screen ends the session.
    pub fn safe_screen_input(&self) -> bool {
        matches!(self.phase, Phase::SafeToTurnOff(_) | Phase::Bluescreen(_))
    }

    fn open_start(&mut self) {
        // openStartMenu 0x10009e7e0.
        let h: i32 = 6 + menu_items(MenuKind::Start)
            .iter()
            .map(|i| if i.separator { 9 } else { 32 })
            .sum::<i32>();
        self.menus = vec![Menu {
            kind: MenuKind::Start,
            rect: Rect::new(2, 454 - h, 168, h),
        }];
    }

    /// openSubmenu 0x10009ddf0.
    fn open_submenu(&mut self, level: usize, kind: MenuKind, from: Rect, font: &Font) {
        if self.menus.get(level + 1).is_some_and(|m| m.kind == kind) {
            return;
        }
        self.menus.truncate(level + 1);
        let items = menu_items(kind);
        let w = items
            .iter()
            .map(|i| width(font, i.label))
            .max()
            .unwrap_or(0)
            + 56;
        let h = 20 * items.len() as i32 + 6;
        self.menus.push(Menu {
            kind,
            rect: Rect::new(
                (from.x + from.w).min(640 - w),
                (from.y - 3).min(452 - h).max(0),
                w,
                h,
            ),
        });
    }

    fn menu_hit(&self, x: i32, y: i32) -> Option<(usize, Option<usize>)> {
        self.menus.iter().enumerate().rev().find_map(|(level, m)| {
            m.rect
                .has(x, y)
                .then(|| (level, m.item_rects().iter().position(|r| r.has(x, y))))
        })
    }

    /// Task buttons, ordered by window creation (taskButtonRects 0x10009e8f0).
    fn task_buttons(&self) -> Vec<(u32, Rect)> {
        let mut ids: Vec<u32> = self.windows.iter().map(|w| w.id).collect();
        ids.sort_unstable();
        let bw = (508 / ids.len().max(1) as i32).min(153);
        ids.into_iter()
            .enumerate()
            .map(|(i, id)| (id, Rect::new(60 + i as i32 * bw, 456, bw - 3, 22)))
            .collect()
    }

    fn desktop_icon_at(x: i32, y: i32) -> Option<usize> {
        (0..3).find(|&i| Rect::new(2, i as i32 * 75 + 6, 74, 62).has(x, y))
    }

    pub fn pointer_moved(&mut self, x: i32, y: i32, font: &Font) {
        let font = font.face("windows");
        self.hover = (x, y);
        if let Some(d) = &mut self.drag {
            d.at = (x, y);
        }
        if let Some((level, Some(i))) = self.menu_hit(x, y) {
            let kind = self.menus[level].kind;
            let rect = self.menus[level].item_rects()[i];
            match menu_items(kind)[i].submenu {
                Some(sub) => self.open_submenu(level, sub, rect, &font),
                None => self.menus.truncate(level + 1),
            }
        }
    }

    pub fn mouse_down(
        &mut self,
        x: i32,
        y: i32,
        clicks: u8,
        font: &Font,
        fs: &Filesystem,
    ) -> Option<Outcome> {
        let font = font.face("windows");
        self.hover = (x, y);
        match self.phase {
            Phase::SafeToTurnOff(_) | Phase::Bluescreen(_) => return Some(Outcome::Exit),
            Phase::Starting(_) | Phase::ShuttingDown { .. } | Phase::Leaving(_) => return None,
            Phase::Desktop => {}
        }
        if self.pending.is_some() {
            return None;
        }
        if self.dialog.is_some() {
            if self.dialog_close(&font).is_some_and(|r| r.has(x, y)) {
                return self.dialog_button(None);
            }
            if let Some(i) = self.radio_rects().iter().position(|r| r.has(x, y)) {
                if let Some(DialogKind::NewHardware { choice } | DialogKind::ShutDown { choice }) =
                    &mut self.dialog
                {
                    *choice = i;
                }
            }
            if let Some(i) = self
                .dialog_buttons(&font)
                .iter()
                .position(|b| b.1.has(x, y))
            {
                self.press = Some(Press::Dialog(i));
            }
            return None;
        }
        if Rect::new(2, 456, 54, 22).has(x, y) {
            if self.menus.is_empty() {
                self.open_start();
            } else {
                self.menus.clear();
            }
            self.press = Some(Press::Start);
            return None;
        }
        if !self.menus.is_empty() {
            match self.menu_hit(x, y) {
                Some((level, Some(i))) => {
                    let kind = self.menus[level].kind;
                    let rect = self.menus[level].item_rects()[i];
                    let it = menu_items(kind).swap_remove(i);
                    if let Some(sub) = it.submenu {
                        self.open_submenu(level, sub, rect, &font);
                    } else if !it.disabled {
                        self.menus.clear();
                        self.perform(it.action);
                    }
                }
                Some(_) => {}
                None => self.menus.clear(),
            }
            return self.finish_pending(fs);
        }
        if y >= 452 {
            if let Some(&(id, _)) = self.task_buttons().iter().find(|b| b.1.has(x, y)) {
                if self.active_id() == Some(id) {
                    if let Some(i) = self.index(id) {
                        self.windows[i].minimized = true;
                    }
                } else {
                    self.raise(id);
                }
            }
            return None;
        }
        if let Some(id) = self
            .windows
            .iter()
            .rev()
            .find(|w| !w.minimized && w.rect.has(x, y))
            .map(|w| w.id)
        {
            self.raise(id);
            self.window_down(x, y, clicks);
            return self.finish_pending(fs);
        }
        self.desktop_selected = Self::desktop_icon_at(x, y);
        if clicks >= 2 {
            match self.desktop_selected {
                Some(0) => self.perform(Action::Open(Kind::MyComputer)),
                Some(1) => self.perform(Action::Network),
                Some(2) => self.perform(Action::Open(Kind::RecycleBin)),
                _ => {}
            }
        }
        self.finish_pending(fs)
    }

    /// windowDown 0x10009ebc0 for the (now topmost) window.
    fn window_down(&mut self, x: i32, y: i32, clicks: u8) {
        let Some(w) = self.windows.last_mut() else {
            return;
        };
        if let Some(button) = w.caption_buttons().iter().position(|r| r.has(x, y)) {
            self.press = Some(Press::Caption { id: w.id, button });
        } else if w.caption().has(x, y) {
            if clicks >= 2 {
                toggle_max(w);
            } else if w.restore.is_none() {
                self.drag = Some(Drag {
                    id: w.id,
                    grab: (x, y),
                    at: (x, y),
                });
            }
        } else if w.has_scroll() && w.scrollbar().has(x, y) {
            let bar = w.scrollbar();
            let (_, rows, total) = w.grid();
            // Arrows step one row; the track pages.
            let step = if y < bar.y + 16 {
                -1
            } else if y >= bar.y + bar.h - 16 {
                1
            } else if y < bar.y + bar.h / 2 {
                -rows
            } else {
                rows
            };
            w.scroll = (w.scroll + step).clamp(0, total - rows);
        } else {
            w.selected = w.item_at(x, y);
            if clicks >= 2 {
                if let Some(action) = w.selected.map(|i| w.items[i].action.clone()) {
                    self.perform(action);
                }
            }
        }
    }

    pub fn mouse_up(&mut self, x: i32, y: i32, font: &Font) -> Option<Outcome> {
        let font = font.face("windows");
        if let Some(d) = self.drag.take() {
            if let Some(i) = self.index(d.id) {
                let r = &mut self.windows[i].rect;
                // GUESS: keep part of the caption reachable.
                r.x = (r.x + x - d.grab.0).clamp(40 - r.w, 600);
                r.y = (r.y + y - d.grab.1).clamp(0, 432);
            }
        }
        match self.press.take()? {
            Press::Dialog(i) => {
                if self
                    .dialog_buttons(&font)
                    .get(i)
                    .is_some_and(|b| b.1.has(x, y))
                {
                    return self.dialog_button(Some(i));
                }
            }
            Press::Caption { id, button } => {
                let i = self.index(id)?;
                if self.windows[i].caption_buttons()[button].has(x, y) {
                    match button {
                        0 => {
                            self.windows.remove(i);
                        }
                        1 => toggle_max(&mut self.windows[i]),
                        _ => self.windows[i].minimized = true,
                    }
                }
            }
            Press::Start => {}
        }
        None
    }

    // ---- drawing ----

    pub fn render(&self, frame: &mut Frame, font: &Font, mouse: (i32, i32)) {
        if matches!(self.phase, Phase::Bluescreen(_)) {
            frame.clear(C[0]);
            frame.screen(font, &crate::activities::bluescreen(), false, false);
            return;
        }
        let mouse = self.pointer(mouse);
        let ui = font.face("windows");
        let font = &ui;
        let picture = match self.phase {
            Phase::Starting(_) => self.start_picture.as_ref(),
            Phase::ShuttingDown { .. } | Phase::Leaving(_) => self.shutdown_picture.as_ref(),
            Phase::SafeToTurnOff(_) => self.safe_picture.as_ref(),
            Phase::Desktop | Phase::Bluescreen(_) => None,
        };
        if let Some(p) = picture {
            // boot 0x100097440: rows 466..479 of the start picture are an animated bar using
            // palette entries 240..255, advancing every 80 ms.
            let step = (self.now.saturating_duration_since(self.started).as_millis() / 80) as i64;
            let animate = matches!(self.phase, Phase::Starting(_));
            for y in 0..480usize {
                for x in 0..640usize {
                    let index = if animate && y >= 466 {
                        0xf0 | (((x as i64 / 40 - step) & 0xf) as u8)
                    } else {
                        p.pixels[y * 640 + x]
                    };
                    frame.pixel(x as i32, y as i32, p.palette[index as usize]);
                }
            }
            return;
        }
        frame.clear(C[6]);
        self.draw_desktop_icons(frame, font);
        let active = self.dialog.is_none().then(|| self.active_id()).flatten();
        for w in self.windows.iter().filter(|w| !w.minimized) {
            self.draw_window(frame, font, w, active == Some(w.id));
        }
        if let Some(d) = &self.drag {
            if let Some(i) = self.index(d.id) {
                let r = self.windows[i].rect;
                drag_outline(
                    frame,
                    Rect::new(r.x + d.at.0 - d.grab.0, r.y + d.at.1 - d.grab.1, r.w, r.h),
                );
            }
        }
        self.draw_taskbar(frame, font);
        for menu in &self.menus {
            self.draw_menu(frame, font, menu);
        }
        if let Some(dialog) = &self.dialog {
            if matches!(dialog, DialogKind::ShutDown { .. }) {
                dim(frame);
            }
            self.draw_dialog(frame, font, dialog);
        }
        let pointer = if self.pending.is_some() {
            "hourglass"
        } else {
            "pointer"
        };
        frame.sprite(font, pointer, mouse.0, mouse.1, 1);
    }

    /// renderScene 0x1000a2e80.
    fn draw_desktop_icons(&self, frame: &mut Frame, font: &Font) {
        for (i, (label, sprite)) in DESKTOP_ICONS.iter().enumerate() {
            let y = i as i32 * 75 + 6;
            let selected = self.desktop_selected == Some(i);
            icon(frame, font, sprite, 23, y, selected);
            label_block(frame, font, label, 39, y + 35, selected, C[15]);
        }
    }

    /// drawWindow 0x1000ae910.
    fn draw_window(&self, frame: &mut Frame, font: &Font, w: &Window, active: bool) {
        let Rect { x, y, w: ww, h } = w.rect;
        fill(frame, w.rect, 7);
        raised(frame, w.rect);
        frame.outline(x + 2, y + 2, ww - 4, h - 4, C[7]);
        caption(frame, font, w.caption(), Some(w.icon), &w.title, active);
        for (i, r) in w.caption_buttons().iter().enumerate() {
            caption_button(frame, font, *r, i);
        }
        let mut mx = x + 9;
        for title in ["File", "Edit", "View", "Help"] {
            frame.text(font, title, mx, y + 25, C[0]);
            mx += width(font, title) + 12;
        }
        let client = Rect::new(x + 3, y + 41, ww - 6, h - 65);
        fill(frame, client, 15);
        sunken(frame, client);
        if w.has_scroll() {
            let (_, rows, total) = w.grid();
            scrollbar(
                frame,
                w.scrollbar(),
                rows as f32 / total as f32,
                w.scroll as f32 / (total - rows).max(1) as f32,
            );
        }
        for (i, it) in w.items.iter().enumerate() {
            let Some((ix, iy)) = w.cell(i) else {
                continue;
            };
            let selected = w.selected == Some(i);
            icon(frame, font, it.icon, ix + 21, iy, selected);
            label_block(frame, font, &it.label, ix + 37, iy + 35, selected, C[0]);
        }
        thin_sunken(frame, Rect::new(x + 3, y + h - 22, ww - 6, 19));
        let n = w.items.len();
        frame.text(font, &format!("{n} object(s)"), x + 8, y + h - 18, C[0]);
    }

    /// drawTaskbar 0x1000a4220.
    fn draw_taskbar(&self, frame: &mut Frame, font: &Font) {
        frame.rect(0, 452, 640, 28, C[7]);
        frame.rect(0, 452, 640, 1, C[15]);
        let open = !self.menus.is_empty();
        let o = i32::from(open);
        let start = Rect::new(2, 456, 54, 22);
        if open {
            fill(frame, start, 7);
            frame.outline(start.x, start.y, start.w, start.h, C[0]);
            frame.rect(start.x + 1, start.y + 1, start.w - 2, 1, C[8]);
            frame.rect(start.x + 1, start.y + 1, 1, start.h - 2, C[8]);
        } else {
            raised(frame, start);
        }
        frame.sprite(font, "flag16", 5 + o, 459 + o, 1);
        bold(frame, font, "Start", 23 + o, 461 + o, C[0]);
        let active = self.active_id();
        for (id, r) in self.task_buttons() {
            let Some(w) = self.index(id).map(|i| &self.windows[i]) else {
                continue;
            };
            let down = active == Some(id);
            if down {
                pressed(frame, r);
            } else {
                fill(frame, r, 7);
                raised(frame, r);
            }
            frame.sprite(font, w.icon, r.x + 4, 459, 1);
            let mut title = w.title.clone();
            while width(font, &title) > r.w - 28 && title.chars().count() >= 2 {
                title.pop();
            }
            if down {
                bold(frame, font, &title, r.x + 23, 461, C[0]);
            } else {
                frame.text(font, &title, r.x + 23, 461, C[0]);
            }
        }
        thin_sunken(frame, Rect::new(573, 456, 65, 22));
        let time = crate::machine::time_string();
        let time = &time[..5];
        frame.text(font, time, 606 - width(font, time) / 2, 461, C[0]);
    }

    /// drawMenu 0x1000afdd0.
    fn draw_menu(&self, frame: &mut Frame, font: &Font, menu: &Menu) {
        let r = menu.rect;
        fill(frame, r, 7);
        raised(frame, r);
        let start = menu.kind == MenuKind::Start;
        if start {
            fill(frame, Rect::new(r.x + 3, r.y + 3, 21, r.h - 6), 8);
            banner(frame, font, r.x + 3, r.y + r.h - 4);
        }
        let rects = menu.item_rects();
        let level = self.menus.iter().position(|m| m.kind == menu.kind);
        let child = level.and_then(|l| self.menus.get(l + 1)).map(|m| m.kind);
        for (it, ir) in menu_items(menu.kind).iter().zip(&rects) {
            if it.separator {
                frame.rect(ir.x + 1, ir.y + 3, ir.w - 2, 1, C[8]);
                frame.rect(ir.x + 1, ir.y + 4, ir.w - 2, 1, C[15]);
                continue;
            }
            let lit = !it.disabled
                && (ir.has(self.hover.0, self.hover.1)
                    || it.submenu.is_some() && it.submenu == child);
            if lit {
                fill(frame, *ir, 4);
            }
            let (ix, iy, tx, ty, ay) = if start {
                (r.x + 28, ir.y, r.x + 66, ir.y + 11, ir.y + 12)
            } else {
                (r.x + 6, ir.y + 2, r.x + 28, ir.y + 4, ir.y + 6)
            };
            frame.sprite(font, it.icon, ix, iy, 1);
            if it.disabled {
                frame.text(font, it.label, tx + 1, ty + 1, C[15]);
                frame.text(font, it.label, tx, ty, C[8]);
            } else {
                frame.text(font, it.label, tx, ty, C[if lit { 15 } else { 0 }]);
            }
            if it.submenu.is_some() {
                tinted(
                    frame,
                    font,
                    "glyph_arrow",
                    r.x + r.w - 12,
                    ay,
                    C[if lit { 15 } else { 0 }],
                );
            }
        }
    }

    /// drawDialog 0x1000a5120.
    fn draw_dialog(&self, frame: &mut Frame, font: &Font, dialog: &DialogKind) {
        let r = self.dialog_rect(dialog, font);
        let Rect { x, y, .. } = r;
        fill(frame, r, 7);
        raised(frame, r);
        frame.outline(x + 2, y + 2, r.w - 4, r.h - 4, C[7]);
        let title = match dialog {
            DialogKind::Message { title, .. } => title.as_str(),
            DialogKind::NewHardware { .. } => "New Hardware Found",
            DialogKind::Copying { .. } => "Copying Files...",
            DialogKind::Run { .. } => "Run",
            DialogKind::ShutDown { .. } => "Shut Down Windows",
        };
        caption(
            frame,
            font,
            Rect::new(x + 3, y + 3, r.w - 6, 18),
            None,
            title,
            true,
        );
        if let Some(c) = self.dialog_close(font) {
            caption_button(frame, font, c, 0);
        }
        match dialog {
            DialogKind::Message { lines, .. } => {
                frame.sprite(font, "error", x + 14, y + 34, 1);
                for (i, line) in lines.iter().enumerate() {
                    frame.text(font, line, x + 60, y + 36 + 13 * i as i32, C[0]);
                }
            }
            DialogKind::NewHardware { choice } => {
                frame.sprite(font, "unknownDevice", x + 14, y + 34, 1);
                bold(frame, font, "Unknown Device", x + 62, y + 42, C[0]);
                frame.rect(x + 12, y + 76, r.w - 25, 1, C[8]);
                frame.rect(x + 12, y + 77, r.w - 25, 1, C[15]);
                frame.text(
                    font,
                    "Select which driver you want to install for your new hardware:",
                    x + 14,
                    y + 88,
                    C[0],
                );
                self.draw_radios(frame, font, &DRIVER_CHOICES, *choice);
            }
            DialogKind::Copying { started, length } => {
                frame.text(
                    font,
                    "Building driver information database...",
                    x + 14,
                    y + 40,
                    C[0],
                );
                // GUESS: progress bar layout.
                let bar = Rect::new(x + 14, y + 62, r.w - 28, 18);
                thin_sunken(frame, bar);
                let done = self.now.saturating_duration_since(*started).as_secs_f32()
                    / length.as_secs_f32().max(0.001);
                let blocks = ((bar.w - 4) / 10) as f32 * done.min(1.0);
                for i in 0..blocks as i32 {
                    fill(frame, Rect::new(bar.x + 2 + i * 10, bar.y + 3, 8, 12), 4);
                }
            }
            DialogKind::Run { text } => {
                frame.sprite(font, "startRun", x + 14, y + 34, 1);
                frame.text(
                    font,
                    "Type the name of a program, folder, or document, and",
                    x + 56,
                    y + 32,
                    C[0],
                );
                frame.text(font, "Windows will open it for you.", x + 56, y + 45, C[0]);
                frame.text(font, "Open:", x + 14, y + 80, C[0]);
                let field = Rect::new(x + 56, y + 76, r.w - 72, 21);
                fill(frame, field, 15);
                sunken(frame, field);
                frame.text(font, text, x + 61, y + 81, C[0]);
                frame.rect(x + 62 + width(font, text), y + 80, 1, 13, C[0]);
            }
            DialogKind::ShutDown { choice } => {
                frame.sprite(font, "shutDown", x + 16, y + 34, 1);
                frame.text(font, "Are you sure you want to:", x + 64, y + 36, C[0]);
                self.draw_radios(frame, font, &SHUTDOWN_CHOICES, *choice);
            }
        }
        for (i, (label, br)) in self.dialog_buttons(font).into_iter().enumerate() {
            let down = self.press == Some(Press::Dialog(i)) && br.has(self.hover.0, self.hover.1);
            button(frame, font, label, br, i == 0, down);
        }
    }

    fn draw_radios(&self, frame: &mut Frame, font: &Font, labels: &[&str], choice: usize) {
        for (i, (r, label)) in self.radio_rects().iter().zip(labels).enumerate() {
            let glyph = if i == choice {
                "glyph_radioOn"
            } else {
                "glyph_radioOff"
            };
            frame.sprite(font, glyph, r.x, r.y + 2, 1);
            frame.text(font, label, r.x + 22, r.y + 3, C[0]);
        }
    }
}

fn toggle_max(w: &mut Window) {
    // toggleMax 0x1000a0520: maximised windows are (0,0,640,452).
    match w.restore.take() {
        Some(r) => w.rect = r,
        None => {
            w.restore = Some(w.rect);
            w.rect = Rect::new(0, 0, 640, 452);
        }
    }
    w.scroll = 0;
}

// ---- W95Canvas primitives ----

fn fill(f: &mut Frame, r: Rect, c: usize) {
    f.rect(r.x, r.y, r.w, r.h, C[c]);
}
/// W95Canvas.raised 0x10013cec0 (without the face fill): 15/0 outer, 7/8 inner bevel.
fn raised(f: &mut Frame, r: Rect) {
    let Rect { x, y, w, h } = r;
    f.rect(x, y + h - 1, w, 1, C[0]);
    f.rect(x + w - 1, y, 1, h, C[0]);
    f.rect(x, y, w - 1, 1, C[15]);
    f.rect(x, y, 1, h - 1, C[15]);
    f.rect(x + 1, y + h - 2, w - 2, 1, C[8]);
    f.rect(x + w - 2, y + 1, 1, h - 2, C[8]);
}
/// W95Canvas.sunken 0x10013bdb0.
fn sunken(f: &mut Frame, r: Rect) {
    let Rect { x, y, w, h } = r;
    f.rect(x, y, w, 1, C[8]);
    f.rect(x, y, 1, h, C[8]);
    f.rect(x, y + h - 1, w, 1, C[15]);
    f.rect(x + w - 1, y, 1, h, C[15]);
    f.rect(x + 1, y + 1, w - 2, 1, C[0]);
    f.rect(x + 1, y + 1, 1, h - 2, C[0]);
    f.rect(x + 1, y + h - 2, w - 2, 1, C[7]);
    f.rect(x + w - 2, y + 1, 1, h - 2, C[7]);
}
/// W95Canvas.thinSunken 0x10013c9f0.
fn thin_sunken(f: &mut Frame, r: Rect) {
    let Rect { x, y, w, h } = r;
    f.rect(x, y, w, 1, C[8]);
    f.rect(x, y, 1, h, C[8]);
    f.rect(x, y + h - 1, w, 1, C[15]);
    f.rect(x + w - 1, y, 1, h, C[15]);
}
/// W95Canvas.pressed 0x10013ccd0.
fn pressed(f: &mut Frame, r: Rect) {
    let Rect { x, y, w, h } = r;
    fill(f, r, 7);
    f.outline(x, y, w, h, C[0]);
    f.rect(x + 1, y + 1, w - 2, 1, C[8]);
    f.rect(x + 1, y + 1, 1, h - 2, C[8]);
}
/// W95Canvas.dim 0x10013d610: black on every other pixel.
fn dim(f: &mut Frame) {
    for y in 0..480 {
        for x in (y & 1..640).step_by(2) {
            f.pixel(x, y, C[0]);
        }
    }
}
/// W95Canvas.dotted 0x10013b1d0.
fn dotted(f: &mut Frame, r: Rect, c: [u8; 3]) {
    let mut dot = |x: i32, y: i32| {
        if (x + y) & 1 == 0 {
            f.pixel(x, y, c);
        }
    };
    for x in r.x..r.x + r.w {
        dot(x, r.y);
        dot(x, r.y + r.h - 1);
    }
    for y in r.y..r.y + r.h {
        dot(r.x, y);
        dot(r.x + r.w - 1, y);
    }
}
/// GUESS: a 3px checkered frame for W95Canvas.dragOutline 0x100139db0.
fn drag_outline(f: &mut Frame, r: Rect) {
    for y in r.y..r.y + r.h {
        for x in r.x..r.x + r.w {
            let edge = x - r.x < 3 || y - r.y < 3 || r.x + r.w - x <= 3 || r.y + r.h - y <= 3;
            if edge && (x + y) & 1 == 0 {
                f.pixel(x, y, C[0]);
            }
        }
    }
}
/// W95Canvas.scrollbar 0x10013c3a0: dithered track, 16px arrow buttons and a raised thumb.
fn scrollbar(f: &mut Frame, r: Rect, size: f32, pos: f32) {
    for y in r.y..r.y + r.h {
        for x in r.x..r.x + r.w {
            f.pixel(x, y, C[if (x + y) & 1 == 0 { 15 } else { 7 }]);
        }
    }
    for (up, y) in [(true, r.y), (false, r.y + r.h - 16)] {
        let b = Rect::new(r.x, y, 16, 16);
        fill(f, b, 7);
        raised(f, b);
        for row in 0..4 {
            let half = if up { row } else { 3 - row };
            f.rect(r.x + 7 - half, y + 6 + row, half * 2 + 1, 1, C[0]);
        }
    }
    let track = r.h - 32;
    let thumb = ((track as f32 * size) as i32).max(8).min(track);
    let b = Rect::new(
        r.x,
        r.y + 16 + ((track - thumb) as f32 * pos) as i32,
        16,
        thumb,
    );
    fill(f, b, 7);
    raised(f, b);
}

/// Original textWidth: glyph widths plus 1px gaps, without the trailing gap.
fn width(font: &Font, s: &str) -> i32 {
    (font.text_width(s) - 1).max(0)
}
/// GUESS: bold is a 1px double strike.
fn bold(f: &mut Frame, font: &Font, s: &str, x: i32, y: i32, c: [u8; 3]) {
    f.text(font, s, x, y, c);
    f.text(font, s, x + 1, y, c);
}
/// Draw a sprite's opaque pixels in one colour (glyphs).
fn tinted(f: &mut Frame, font: &Font, name: &str, x: i32, y: i32, c: [u8; 3]) {
    if let Some(s) = font.sprite(name) {
        for (i, p) in s.pixels.iter().enumerate() {
            if p.is_some() {
                f.pixel(x + (i % s.width) as i32, y + (i / s.width) as i32, c);
            }
        }
    }
}
/// blit(sprite, x, y, selected): selected icons get a 50% colour-4 checkerboard.
fn icon(f: &mut Frame, font: &Font, name: &str, x: i32, y: i32, selected: bool) {
    f.sprite(font, name, x, y, 1);
    if let (true, Some(s)) = (selected, font.sprite(name)) {
        for (i, p) in s.pixels.iter().enumerate() {
            let (col, row) = (i % s.width, i / s.width);
            if p.is_some() && (col + row) & 1 == 1 {
                f.pixel(x + col as i32, y + row as i32, C[4]);
            }
        }
    }
}

/// w95Wrap(label, 70): wrap at spaces, splitting words that are too long on their own.
fn wrap(font: &Font, label: &str, max: i32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in label.split_whitespace() {
        let candidate = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if width(font, &candidate) <= max {
            line = candidate;
            continue;
        }
        if !line.is_empty() {
            lines.push(std::mem::take(&mut line));
        }
        // GUESS: over-long words break between characters.
        for ch in word.chars() {
            line.push(ch);
            if width(font, &line) > max && line.chars().count() > 1 {
                line.pop();
                lines.push(std::mem::replace(&mut line, ch.to_string()));
            }
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// Icon label under desktop (renderScene) and window (drawWindow) icons: centred lines at a
/// 12px pitch, highlighted and ringed with a dotted focus box when selected.
fn label_block(
    f: &mut Frame,
    font: &Font,
    label: &str,
    centre: i32,
    y: i32,
    selected: bool,
    color: [u8; 3],
) {
    let lines = wrap(font, label, 70);
    let mut widest = 0;
    for (i, line) in lines.iter().enumerate() {
        let lw = width(font, line) + 4;
        widest = widest.max(lw);
        let (x, y) = (centre - lw / 2, y + 12 * i as i32);
        if selected {
            fill(f, Rect::new(x, y, lw, 12), 4);
        }
        f.text(font, line, x + 2, y, if selected { C[15] } else { color });
    }
    if selected {
        let r = Rect::new(centre - widest / 2, y, widest, lines.len() as i32 * 12);
        dotted(f, r, C[11]);
    }
}

/// W95Canvas.caption 0x10013b580 (buttons drawn separately).
fn caption(f: &mut Frame, font: &Font, r: Rect, icon: Option<&str>, title: &str, active: bool) {
    fill(f, r, if active { 4 } else { 8 });
    let mut x = r.x + 3;
    if let Some(name) = icon {
        f.sprite(font, name, r.x + 2, r.y + 1, 1);
        x = r.x + 21;
    }
    bold(f, font, title, x, r.y + 4, C[if active { 15 } else { 7 }]);
}
fn caption_button(f: &mut Frame, font: &Font, r: Rect, which: usize) {
    fill(f, r, 7);
    raised(f, r);
    let (glyph, dx) = [("glyph_close", 4), ("glyph_max", 3), ("glyph_min", 4)][which];
    tinted(f, font, glyph, r.x + dx, r.y + 3, C[0]);
}
/// W95Canvas.button 0x10013d6a0; default buttons get a black frame.
fn button(f: &mut Frame, font: &Font, label: &str, r: Rect, default: bool, down: bool) {
    let inner = if default {
        f.outline(r.x, r.y, r.w, r.h, C[0]);
        Rect::new(r.x + 1, r.y + 1, r.w - 2, r.h - 2)
    } else {
        r
    };
    if down {
        pressed(f, inner);
    } else {
        fill(f, inner, 7);
        raised(f, inner);
    }
    let o = i32::from(down);
    f.text(
        font,
        label,
        r.x + (r.w - width(font, label)) / 2 + o,
        r.y + 7 + o,
        C[0],
    );
}

/// W95Session.banner 0x1000a7160: "Windows" (colour 7) and a double-size "95" (colour 15) on a
/// 22px strip, rotated a quarter turn counter-clockwise; drawn upwards from `bottom`.
fn banner(f: &mut Frame, font: &Font, x: i32, bottom: i32) {
    let first = width(font, "Windows");
    let mut draw = |text: &str, tx: i32, ty: i32, scale: i32, c: [u8; 3]| {
        // Render into a small mask with the bitmap font, then rotate.
        let w = font.text_width(text) + 2;
        let mut mask = Frame::new(w as usize, 16);
        bold(&mut mask, font, text, 0, 0, [255, 255, 255]);
        for my in 0..16 {
            for mx in 0..w {
                if mask.pixels[(my * w + mx) as usize * 4] != 255 {
                    continue;
                }
                for d in 0..scale * scale {
                    let (u, v) = (tx + mx * scale + d % scale, ty + my * scale + d / scale);
                    if (0..22).contains(&v) {
                        f.pixel(x + v, bottom - 1 - u, c);
                    }
                }
            }
        }
    };
    draw("Windows", 4, 5, 1, C[7]);
    draw("95", first + 7, 1, 2, C[15]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Win95 {
        let now = Instant::now();
        // warp 10: no waits. No pictures in an empty directory.
        Win95::new(Path::new("/nonexistent"), now, 10)
    }
    fn fs() -> Filesystem {
        Filesystem::default()
    }

    #[test]
    fn windows_have_per_kind_sizes_and_cascade() {
        let mut s = session();
        s.open(Kind::MyComputer, &fs());
        s.open(Kind::ControlPanel, &fs());
        s.open(Kind::Printers, &fs());
        let rects: Vec<Rect> = s.windows.iter().map(|w| w.rect).collect();
        assert_eq!(rects[0], Rect::new(40, 30, 330, 230));
        assert_eq!(rects[1], Rect::new(64, 54, 420, 300));
        assert_eq!(rects[2], Rect::new(88, 78, 300, 200));
        assert_eq!(s.windows[1].items.len(), 15);
        // Reopening raises instead of duplicating.
        s.open(Kind::MyComputer, &fs());
        assert_eq!(s.windows.len(), 3);
        assert_eq!(s.windows[2].kind, Kind::MyComputer);
    }

    #[test]
    fn start_menu_geometry_and_task_buttons() {
        let mut s = session();
        s.open_start();
        assert_eq!(s.menus[0].rect, Rect::new(2, 215, 168, 239));
        s.open(Kind::MyComputer, &fs());
        s.open(Kind::Printers, &fs());
        let buttons = s.task_buttons();
        assert_eq!(buttons[0].1, Rect::new(60, 456, 150, 22));
        assert_eq!(buttons[1].1, Rect::new(213, 456, 150, 22));
    }
}
