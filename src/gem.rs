//! The Atari GEM desktop (GemSession / GemCanvas in the original), 640x400 monochrome.
//! Addresses are x86-64 addresses in the original binary. Anything marked GUESS was not recovered.
//! Text is the 8x16 bitmap font (GemCanvas.text 0x100034750); icon labels use the small face.

use crate::graphics::{Font, Frame};
use std::{collections::BTreeMap, path::Path};

mod demo;
mod panel;
use demo::{Effect, Live, Phase};

pub use crate::win95::{Outcome, Rect};

const BLACK: [u8; 3] = [0, 0, 0];
const WHITE: [u8; 3] = [255, 255, 255];

const fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect { x, y, w, h }
}

// GemDeskIcon static array at 0x100187de0: label, drive letter, x, y.
const DESK_ICONS: [(&str, Option<char>, i32, i32); 3] = [
    ("FLOPPY DISK", Some('A'), 8, 28),
    ("FLOPPY DISK", Some('B'), 8, 92),
    ("TRASH", None, 8, 336),
];

/// GemSession.buttonPressed 0x10003cf00 tests the 32x32 artwork and 72x10 label separately.
pub fn desk_icon_at(x: i32, y: i32) -> Option<usize> {
    DESK_ICONS.iter().position(|&(_, _, ix, iy)| {
        rect(ix + 20, iy, 32, 32).has(x, y) || rect(ix, iy + 33, 72, 10).has(x, y)
    })
}

/// gemMenus 0x100031f40.
const MENUS: [(&str, &[&str]); 4] = [
    (
        "Desk",
        &["Desktop Info...", "-", "Control Panel", "VT52 Emulator"],
    ),
    (
        "File",
        &[
            "Open",
            "Show Info...",
            "-",
            "New Folder...",
            "Close",
            "Close Window",
            "-",
            "Format...",
        ],
    ),
    (
        "View",
        &[
            "Show as Icons",
            "Show as Text",
            "-",
            "Sort by Name",
            "Sort by Date",
            "Sort by Size",
            "Sort by Type",
        ],
    ),
    (
        "Options",
        &[
            "Install Disk Drive...",
            "Install Application...",
            "-",
            "Set Preferences...",
            "Save Desktop",
            "Print Screen",
        ],
    ),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct File {
    pub name: &'static str,
    pub size: u32,
    pub date: &'static str,
    pub time: &'static str,
    pub folder: bool,
}
const fn file(name: &'static str, size: u32, date: &'static str, time: &'static str) -> File {
    File {
        name,
        size,
        date,
        time,
        folder: false,
    }
}
const fn folder(name: &'static str, date: &'static str, time: &'static str) -> File {
    File {
        folder: true,
        ..file(name, 0, date, time)
    }
}

/// The disk in drive A:, gemFloppy 0x1000323e0.
pub fn listing(path: &str) -> &'static [File] {
    match path {
        "A:\\" => {
            &const {
                [
                    folder("AUTO", "03-14-87", "10:12 am"),
                    folder("GAMES", "06-02-87", "07:45 pm"),
                    folder("GRAPHICS", "06-02-87", "07:46 pm"),
                    folder("UTILITY", "11-21-87", "02:30 pm"),
                    file("1ST_WORD.PRG", 61702, "09-12-86", "11:20 am"),
                    file("BASIC.PRG", 141012, "11-20-85", "09:00 am"),
                    file("CONTROL.ACC", 15808, "11-20-85", "09:00 am"),
                    file("DESKTOP.INF", 474, "01-08-88", "06:58 pm"),
                    file("EMULATOR.ACC", 11776, "11-20-85", "09:00 am"),
                    file("README.TXT", 2210, "02-17-88", "04:05 pm"),
                ]
            }
        }
        "A:\\AUTO\\" => {
            &const {
                [
                    file("FOLDR100.PRG", 1290, "03-14-87", "10:12 am"),
                    file("CACHE080.PRG", 2510, "06-30-87", "08:41 pm"),
                ]
            }
        }
        "A:\\GAMES\\" => {
            &const {
                [
                    file("CHESS.PRG", 41216, "04-04-87", "08:15 pm"),
                    file("FAKEINV.PRG", 24576, "05-17-88", "11:11 pm"),
                    file("FAKETRIS.PRG", 18944, "05-17-88", "11:12 pm"),
                    file("HISCORE.DAT", 128, "05-30-88", "01:42 am"),
                    file("MIDIMAZE.PRG", 54682, "03-01-87", "06:30 pm"),
                ]
            }
        }
        "A:\\GRAPHICS\\" => {
            &const {
                [
                    file("DEGAS.PRG", 52312, "02-10-86", "03:20 pm"),
                    file("NEOCHROM.PRG", 37760, "12-01-85", "10:00 am"),
                    file("FUJI.PI3", 32034, "04-22-86", "09:15 pm"),
                    file("ROBOT.PI3", 32034, "08-19-86", "11:48 pm"),
                ]
            }
        }
        "A:\\UTILITY\\" => {
            &const {
                [
                    file("ARC.TTP", 33550, "05-05-87", "01:05 pm"),
                    file("DISKCOPY.TOS", 9216, "07-07-86", "05:30 pm"),
                    file("RAMDISK.PRG", 1834, "10-02-86", "07:12 pm"),
                    file("SETCLOCK.PRG", 3120, "01-15-87", "08:00 am"),
                ]
            }
        }
        _ => &[],
    }
}

/// gemReadme 0x100033600.
const README: [&str; 13] = [
    "ST-DISK  Version 1.2",
    "====================",
    "",
    "This disk contains a selection of",
    "public domain and demo programs.",
    "",
    "AUTO\\      boot-time helpers",
    "GAMES\\     MIDI Maze, Chess and more",
    "GRAPHICS\\  DEGAS, NEOchrome, pictures",
    "UTILITY\\   ARC, disk copy, RAM disk",
    "",
    "Have fun with your ATARI ST!",
    "",
];

/// drawDialog 0x100045040, the "Desktop Info..." box.
const DESKTOP_INFO: [&str; 4] = [
    "GEM, Graphics Environment Manager",
    "Copyright (c) 1985, Atari Corp.",
    "Digital Research, Inc.",
    "All Rights Reserved.",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Then {
    Nothing,
    ShowReadme,
    Print,
    WriteProtected,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Dialog {
    Alert {
        lines: Vec<String>,
        buttons: Vec<(&'static str, Then)>,
    },
    DesktopInfo,
    ControlPanel,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    Name,
    Date,
    Size,
    Type,
}

struct Window {
    path: String,
    rect: Rect,
    restore: Option<Rect>,
    scroll: i32,
    selected: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Drag {
    Move { grab: (i32, i32) },
    Size { grab: (i32, i32) },
}

/// The GemArt bitmaps (0x100034db0..0x100037ec0), recovered by tools/recover_gem.py.
#[derive(Default, serde::Deserialize)]
struct Art {
    art: BTreeMap<String, Vec<String>>,
}

pub struct Gem {
    windows: Vec<Window>,
    desk_selected: Option<usize>,
    menu: Option<usize>,
    hover: (i32, i32),
    dialog: Option<Dialog>,
    pressed: Option<usize>,
    drag: Option<Drag>,
    as_text: bool,
    sort: Sort,
    viewing_readme: bool,
    art: Art,
    panel: panel::Panel,
    live: Live,
}

fn is_program(name: &str) -> bool {
    [".PRG", ".APP", ".TOS", ".TTP"]
        .iter()
        .any(|x| name.ends_with(x))
}

impl Gem {
    pub fn new(data: &Path) -> Self {
        let art = std::fs::read(data.join("gem.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            windows: Vec::new(),
            desk_selected: None,
            menu: None,
            hover: (0, 0),
            dialog: None,
            pressed: None,
            drag: None,
            as_text: false,
            sort: Sort::Name,
            viewing_readme: false,
            art,
            panel: panel::Panel::default(),
            live: Live::new(),
        }
    }

    fn alert(&mut self, lines: &[&str], buttons: &[(&'static str, Then)]) {
        self.dialog = Some(Dialog::Alert {
            lines: lines.iter().map(|s| (*s).into()).collect(),
            buttons: buttons.to_vec(),
        });
    }
    fn write_protected(&mut self) {
        self.perform(Effect::WriteProtected, None);
    }

    /// Entries of a window in display order: folders first, then the View menu's order.
    fn entries(&self, path: &str) -> Vec<File> {
        let mut v = listing(path).to_vec();
        let ext = |f: &File| f.name.rsplit_once('.').map_or("", |p| p.1);
        let stamp = |f: &File| {
            let d = f.date;
            (d[6..].to_owned(), d[..5].to_owned(), f.time.ends_with("pm"))
        };
        // GUESS: listing 0x10003f5d0's tie-breaks.
        v.sort_by(|a, b| {
            b.folder.cmp(&a.folder).then_with(|| {
                match self.sort {
                    Sort::Name => std::cmp::Ordering::Equal,
                    Sort::Date => stamp(b).cmp(&stamp(a)),
                    Sort::Size => b.size.cmp(&a.size),
                    Sort::Type => ext(a).cmp(ext(b)),
                }
                .then_with(|| a.name.cmp(b.name))
            })
        });
        v
    }

    fn open_window(&mut self, path: &str) {
        if let Some(i) = self.windows.iter().position(|w| w.path == path) {
            let w = self.windows.remove(i);
            self.windows.push(w);
            return;
        }
        if self.windows.len() >= 4 {
            self.alert(
                &["No more windows.", "Close a window first."],
                &[("OK", Then::Nothing)],
            );
            return;
        }
        // runPending 0x10003a470: rect (104 + 20n, 36 + 20n, 456, 300).
        let n = self.windows.len() as i32;
        self.windows.push(Window {
            path: path.into(),
            rect: rect(104 + 20 * n, 36 + 20 * n, 456, 300),
            restore: None,
            scroll: 0,
            selected: None,
        });
    }

    fn open_desk_icon(&mut self, i: usize) {
        match i {
            // A window that is already open, or one too many, needs no disk.
            0 if self.windows.len() < 4 && self.windows.iter().all(|w| w.path != "A:\\") => {
                let (_, _, x, y) = DESK_ICONS[0];
                let from = rect(x + 20, y, 32, 32);
                self.perform(Effect::OpenWindow("A:\\".into()), Some(from));
            }
            0 => self.open_window("A:\\"),
            1 => self.alert(
                &["Please insert disk B", "into drive A."],
                &[("OK", Then::Nothing)],
            ),
            _ => self.alert(
                &[
                    "The TRASH cannot be opened.",
                    "Drag files onto it to",
                    "delete them.",
                ],
                &[("OK", Then::Nothing)],
            ),
        }
    }

    /// openEntry 0x100040560.
    fn open_entry(&mut self, i: usize) {
        let Some(w) = self.windows.last() else {
            return;
        };
        let Some(f) = self.entries(&w.path).get(i).copied() else {
            return;
        };
        let from = self.entry_rect(w, i);
        if f.folder {
            // A folder replaces the window's contents.
            let path = format!("{}{}\\", w.path, f.name);
            self.perform(Effect::OpenFolder(path), from);
            return;
        }
        if is_program(f.name) {
            self.perform(Effect::Launch(f.name), from);
            return;
        }
        let show = if f.name == "README.TXT" {
            Then::ShowReadme
        } else {
            Then::Nothing // GUESS: only README.TXT has recovered contents.
        };
        self.alert(
            &["You can only show or print", "this document."],
            &[
                ("Show", show),
                ("Print", Then::Print),
                ("Cancel", Then::Nothing),
            ],
        );
    }

    /// showInfo 0x100041660.
    fn show_info(&mut self) {
        let ok = [("OK", Then::Nothing)];
        if let Some(w) = self.windows.last() {
            if let Some(f) = w
                .selected
                .and_then(|i| self.entries(&w.path).get(i).copied())
            {
                // GUESS: exact spacing of the "Created:" and "Size:" lines.
                let created = format!("Created:  {}  {}", f.date, f.time);
                if f.folder {
                    self.alert(&[&format!("Folder {}", f.name), &created], &ok);
                } else {
                    self.alert(
                        &[
                            &format!("File {}", f.name),
                            &format!("Size:   {} bytes", f.size),
                            &created,
                        ],
                        &ok,
                    );
                }
                return;
            }
        }
        match self.desk_selected {
            Some(i @ (0 | 1)) => self.alert(
                &[
                    &format!("Disk drive {}:", ['A', 'B'][i]),
                    "Bytes used:    232982",
                    "Bytes free:    116736",
                ],
                &ok,
            ),
            Some(_) => self.alert(&["TRASH", "Files dragged here are", "deleted."], &ok),
            None => {}
        }
    }

    fn has_selection(&self) -> bool {
        self.desk_selected.is_some() || self.windows.last().is_some_and(|w| w.selected.is_some())
    }

    /// menuItemEnabled 0x100040d10.
    fn enabled(&self, item: &str) -> bool {
        match item {
            "-" | "Install Disk Drive..." | "Install Application..." | "Set Preferences..." => {
                false
            }
            "Open" | "Show Info..." => self.has_selection(),
            "New Folder..." | "Close" | "Close Window" => !self.windows.is_empty(),
            _ => true,
        }
    }
    /// menuItemChecked 0x100041020.
    fn checked(&self, item: &str) -> bool {
        match item {
            "Show as Icons" => !self.as_text,
            "Show as Text" => self.as_text,
            "Sort by Name" => self.sort == Sort::Name,
            "Sort by Date" => self.sort == Sort::Date,
            "Sort by Size" => self.sort == Sort::Size,
            "Sort by Type" => self.sort == Sort::Type,
            _ => false,
        }
    }

    /// Go up one folder; returns false at the root.
    fn up(&mut self) -> bool {
        let Some(w) = self.windows.last_mut() else {
            return false;
        };
        let trimmed = w.path.trim_end_matches('\\');
        let Some(at) = trimmed.rfind('\\') else {
            return false;
        };
        w.path.truncate(at + 1);
        w.scroll = 0;
        w.selected = None;
        true
    }

    /// menuAction 0x10003d250.
    fn menu_action(&mut self, item: &str) {
        match item {
            "Desktop Info..." => self.dialog = Some(Dialog::DesktopInfo),
            "Control Panel" => self.dialog = Some(Dialog::ControlPanel),
            "VT52 Emulator" => self.alert(
                &["No terminal device on", "the RS232 port."],
                &[("OK", Then::Nothing)],
            ),
            "Open" => {
                if let Some(i) = self.windows.last().and_then(|w| w.selected) {
                    self.open_entry(i);
                } else if let Some(i) = self.desk_selected {
                    self.open_desk_icon(i);
                }
            }
            "Show Info..." => self.show_info(),
            "New Folder..." | "Save Desktop" => self.write_protected(),
            "Close" => self.close(),
            "Close Window" => {
                self.windows.pop();
            }
            "Format..." => self.alert(
                &["Formatting erases all data", "on the disk in drive A:."],
                &[("OK", Then::WriteProtected), ("Cancel", Then::Nothing)],
            ),
            "Show as Icons" => self.set_text(false),
            "Show as Text" => self.set_text(true),
            "Sort by Name" => self.sort = Sort::Name,
            "Sort by Date" => self.sort = Sort::Date,
            "Sort by Size" => self.sort = Sort::Size,
            "Sort by Type" => self.sort = Sort::Type,
            "Print Screen" => self.printer(),
            _ => {}
        }
    }
    /// Leave a folder, or close the window at the root.
    fn close(&mut self) {
        match self.windows.last() {
            Some(w) if w.path.len() > 3 => self.perform(Effect::Up, None),
            _ => {
                self.windows.pop();
            }
        }
    }
    fn set_text(&mut self, text: bool) {
        self.as_text = text;
        for w in &mut self.windows {
            w.scroll = 0;
        }
    }
    fn printer(&mut self) {
        self.alert(
            &["The printer is not", "responding."],
            &[("OK", Then::Nothing)],
        );
    }

    // ---- geometry ----

    fn title_rects() -> [Rect; 4] {
        let mut x = 16;
        MENUS.map(|(t, _)| {
            let w = (t.len() as i32 + 2) * 8;
            let r = rect(x, 0, w, 19);
            x += w;
            r
        })
    }
    /// dropdownBox: (longest item + 4) * 8 + 2 wide, 16px rows below the bar.
    fn dropdown(menu: usize) -> Rect {
        let items = MENUS[menu].1;
        let w = (items.iter().map(|i| i.len()).max().unwrap_or(0) as i32 + 4) * 8 + 2;
        rect(
            Self::title_rects()[menu].x.min(640 - w),
            19,
            w,
            items.len() as i32 * 16 + 2,
        )
    }
    fn menu_item_at(menu: usize, x: i32, y: i32) -> Option<usize> {
        let r = Self::dropdown(menu);
        (r.has(x, y) && y > r.y && y < r.y + r.h - 1).then(|| ((y - r.y - 1) / 16) as usize)
    }

    /// Work area of a window: below the title and info lines, inside the scroll bars.
    fn content(w: Rect) -> Rect {
        rect(w.x + 1, w.y + 39, w.w - 21, w.h - 59)
    }
    fn columns(w: Rect) -> i32 {
        ((Self::content(w).w - 8) / 80).max(1)
    }
    /// entryRect 0x10003fdb0.
    fn entry_rect(&self, w: &Window, i: usize) -> Option<Rect> {
        let c = Self::content(w.rect);
        let r = if self.as_text {
            rect(c.x, c.y + 4 + (i as i32 - w.scroll) * 16, c.w, 16)
        } else {
            let cols = Self::columns(w.rect);
            let row = i as i32 / cols - w.scroll;
            rect(c.x + 8 + (i as i32 % cols) * 80, c.y + 8 + row * 52, 72, 43)
        };
        (r.y >= c.y && r.y + r.h <= c.y + c.h).then_some(r)
    }
    fn max_scroll(&self, w: &Window) -> i32 {
        let n = listing(&w.path).len() as i32;
        let c = Self::content(w.rect);
        let (rows, visible) = if self.as_text {
            (n, (c.h - 4) / 16)
        } else {
            let cols = Self::columns(w.rect);
            ((n + cols - 1) / cols, (c.h - 8 + 9) / 52)
        };
        (rows - visible.max(1)).max(0)
    }

    /// Closer, fuller, up arrow, down arrow, slider track, sizer.
    fn gadgets(w: Rect) -> [Rect; 6] {
        let right = w.x + w.w - 19;
        [
            rect(w.x, w.y, 20, 20),
            rect(w.x + w.w - 20, w.y, 20, 20),
            rect(right, w.y + 38, 19, 20),
            rect(right, w.y + w.h - 39, 19, 20),
            rect(right, w.y + 57, 19, w.h - 96),
            rect(right, w.y + w.h - 20, 19, 20),
        ]
    }

    fn dialog_buttons(&self) -> Vec<Rect> {
        match &self.dialog {
            Some(Dialog::DesktopInfo) => vec![rect(280, 286, 80, 22)],
            Some(Dialog::Alert { lines, buttons }) => {
                // alertButtons: right aligned, ending at x=476, 36px above the bottom.
                let b = Self::alert_rect(lines.len());
                let y = b.y + b.h - 33;
                let mut right = 476;
                let mut out: Vec<Rect> = buttons
                    .iter()
                    .rev()
                    .map(|(label, _)| {
                        let w = (label.len() as i32 * 8 + 16).max(80);
                        let r = rect(right - w, y, w, 22);
                        right -= w + 12;
                        r
                    })
                    .collect();
                out.reverse();
                out
            }
            Some(Dialog::ControlPanel) | None => Vec::new(),
        }
    }
    fn alert_rect(lines: usize) -> Rect {
        let h = (lines as i32 * 18 + 80).max(116);
        rect(137, (400 - h) / 2 - 3, 366, h)
    }

    // ---- input ----

    pub fn pointer_moved(&mut self, x: i32, y: i32) {
        self.hover = (x, y);
        if matches!(self.dialog, Some(Dialog::ControlPanel)) {
            self.panel_drag(x);
        }
        if self.busy() || self.dialog.is_some() || self.viewing_readme {
            return;
        }
        match self.drag {
            Some(Drag::Move { grab }) => {
                if let Some(w) = self.windows.last_mut() {
                    w.rect.x = (w.rect.x + x - grab.0).clamp(40 - w.rect.w, 600);
                    w.rect.y = (w.rect.y + y - grab.1).clamp(20, 380);
                    self.drag = Some(Drag::Move { grab: (x, y) });
                }
            }
            Some(Drag::Size { .. }) => {}
            None => {
                // GEM drops a menu as soon as the pointer reaches its title.
                if let Some(i) = Self::title_rects().iter().position(|r| r.has(x, y)) {
                    self.menu = Some(i);
                }
            }
        }
    }

    pub fn mouse_down(&mut self, x: i32, y: i32, clicks: u8) {
        self.hover = (x, y);
        if self.busy() {
            return;
        }
        if self.viewing_readme {
            self.viewing_readme = false;
            return;
        }
        if matches!(self.dialog, Some(Dialog::ControlPanel)) {
            self.panel_down(x, y);
            return;
        }
        if self.dialog.is_some() {
            self.pressed = self.dialog_buttons().iter().position(|r| r.has(x, y));
            return;
        }
        if let Some(menu) = self.menu {
            if let Some(i) = Self::menu_item_at(menu, x, y) {
                let item = MENUS[menu].1[i];
                if self.enabled(item) {
                    self.menu = None;
                    self.menu_action(item);
                }
                return;
            }
            if y >= 19 {
                self.menu = None;
            }
            return;
        }
        if y < 19 {
            self.menu = Self::title_rects().iter().position(|r| r.has(x, y));
            return;
        }
        if let Some(i) = self.windows.iter().rposition(|w| w.rect.has(x, y)) {
            let w = self.windows.remove(i);
            self.windows.push(w);
            self.desk_selected = None;
            self.window_down(x, y, clicks);
            return;
        }
        self.desk_selected = desk_icon_at(x, y);
        if let Some(w) = self.windows.last_mut() {
            w.selected = None;
        }
        if clicks >= 2 {
            if let Some(i) = self.desk_selected {
                self.open_desk_icon(i);
            }
        }
    }

    /// windowPressed 0x10003e060 for the top window.
    fn window_down(&mut self, x: i32, y: i32, clicks: u8) {
        let Some(w) = self.windows.last() else {
            return;
        };
        let r = w.rect;
        let max = self.max_scroll(w);
        let page = {
            let c = Self::content(r);
            (c.h / if self.as_text { 16 } else { 52 }).max(1)
        };
        let [closer, fuller, up, down, track, sizer] = Self::gadgets(r);
        if closer.has(x, y) {
            // GUESS: like GEM, the closer leaves a folder before closing the window.
            self.close();
            return;
        }
        let step = if up.has(x, y) {
            -1
        } else if down.has(x, y) {
            1
        } else if track.has(x, y) {
            if y < track.y + track.h / 2 {
                -page
            } else {
                page
            }
        } else {
            0
        };
        let w = self.windows.last_mut().expect("window exists");
        if step != 0 {
            w.scroll = (w.scroll + step).clamp(0, max);
        } else if fuller.has(x, y) {
            // toggleFull 0x1000403a0: full size is (0,20,640,380).
            match w.restore.take() {
                Some(old) => w.rect = old,
                None => {
                    w.restore = Some(w.rect);
                    w.rect = rect(0, 20, 640, 380);
                }
            }
            w.scroll = 0;
        } else if sizer.has(x, y) {
            self.drag = Some(Drag::Size { grab: (x, y) });
        } else if y < r.y + 19 {
            self.drag = Some(Drag::Move { grab: (x, y) });
        } else {
            let w = self.windows.last().expect("window exists");
            let hit = (0..listing(&w.path).len())
                .find(|&i| self.entry_rect(w, i).is_some_and(|e| e.has(x, y)));
            self.windows.last_mut().expect("window exists").selected = hit;
            if clicks >= 2 {
                if let Some(i) = hit {
                    self.open_entry(i);
                }
            }
        }
    }

    pub fn mouse_up(&mut self, x: i32, y: i32) {
        self.panel_up();
        match self.drag.take() {
            Some(Drag::Size { grab }) => {
                if let Some(w) = self.windows.last_mut() {
                    // GUESS: minimum size keeps the gadgets apart.
                    w.rect.w = (w.rect.w + x - grab.0).clamp(120, 640);
                    w.rect.h = (w.rect.h + y - grab.1).clamp(120, 380);
                    w.restore = None;
                    w.scroll = 0;
                }
            }
            Some(Drag::Move { .. }) | None => {}
        }
        if let Some(i) = self.pressed.take() {
            if self.dialog_buttons().get(i).is_some_and(|r| r.has(x, y)) {
                self.press_dialog(i);
            }
        }
    }

    fn press_dialog(&mut self, i: usize) {
        if let Some(Dialog::Alert { buttons, .. }) =
            self.dialog.take_if(|d| !matches!(d, Dialog::ControlPanel))
        {
            match buttons.get(i).map_or(Then::Nothing, |b| b.1) {
                Then::Nothing => {}
                Then::ShowReadme => self.viewing_readme = true,
                Then::Print => self.printer(),
                Then::WriteProtected => self.write_protected(),
            }
        }
    }

    /// Return presses the default button.
    pub fn enter(&mut self) {
        if self.viewing_readme {
            self.viewing_readme = false;
        } else if self.dialog.is_some() {
            self.press_dialog(0);
        }
    }
    /// Escape closes whatever is on top of the desktop; false if there was nothing.
    pub fn escape(&mut self) -> bool {
        std::mem::take(&mut self.viewing_readme)
            || self.dialog.take().is_some()
            || self.menu.take().is_some()
    }

    // ---- drawing ----

    pub fn render(&self, f: &mut Frame, font: &Font, mouse: (i32, i32)) {
        let mouse = self.pointer(mouse);
        let small = font.face("gem");
        // Boot stage 0 is black, stage 1 white; the menu titles come at stage 3 and the
        // icons at stage 4.
        let stage = match self.live.phase {
            Phase::Boot { stage, .. } => stage,
            Phase::Desktop => 4,
            Phase::Tos(_) => {
                f.clear(WHITE);
                return;
            }
            Phase::Bombs { count, .. } => {
                f.clear(BLACK);
                for i in 0..count as i32 {
                    self.draw_bomb(f, 32 * i, 184);
                }
                return;
            }
            Phase::Blank(_) => {
                f.clear(BLACK);
                return;
            }
        };
        f.clear(if stage == 0 { BLACK } else { WHITE });
        if stage < 2 {
            return;
        }
        if stage < 4 {
            dither(f, rect(0, 20, 640, 380));
            self.draw_menu_bar(f, font, stage == 3);
        } else if self.viewing_readme {
            // GUESS: layout of the "Show" text viewer.
            for (i, line) in README.iter().enumerate() {
                f.text(font, line, 0, i as i32 * 16, BLACK);
            }
        } else {
            // renderScene 0x100042090: dither(0,20,640,380), black where x+y is even.
            dither(f, rect(0, 20, 640, 380));
            for (i, &(label, drive, x, y)) in DESK_ICONS.iter().enumerate() {
                let art = if drive.is_some() { "floppy" } else { "trash" };
                self.draw_icon(f, &small, art, label, x, y, self.desk_selected == Some(i));
                if let Some(d) = drive {
                    // renderScene draws the drive letter with the 8x16 font at (+32,+14).
                    let selected = self.desk_selected == Some(i);
                    let c = if selected { WHITE } else { BLACK };
                    f.text(font, &d.to_string(), x + 32, y + 14, c);
                }
            }
            for (i, w) in self.windows.iter().enumerate() {
                let active = i + 1 == self.windows.len();
                self.draw_window(f, font, &small, w, active);
            }
            if let Some(Drag::Size { grab }) = self.drag {
                if let Some(w) = self.windows.last() {
                    let r = w.rect;
                    let (rw, rh) = (r.w + mouse.0 - grab.0, r.h + mouse.1 - grab.1);
                    dotted(f, rect(r.x, r.y, rw.max(120), rh.max(120)));
                }
            }
            if let Some(r) = self.grow_box() {
                dotted(f, r);
            }
            self.draw_menu_bar(f, font, true);
            self.draw_dialog(f, font);
        }
        let (name, offset) = if self.busy() {
            ("bee", 8)
        } else if matches!(self.drag, Some(Drag::Move { .. })) {
            ("hand", 8)
        } else {
            ("arrow", 0)
        };
        self.draw_art(f, name, mouse.0 - offset, mouse.1 - offset, false);
        if !self.art.art.contains_key(name) {
            f.rect(mouse.0, mouse.1, 2, 10, BLACK);
        }
    }

    /// The bomb art at twice its size; its '.' pixels are white on the black screen.
    fn draw_bomb(&self, f: &mut Frame, x: i32, y: i32) {
        let Some(rows) = self.art.art.get("bomb") else {
            f.rect(x + 8, y + 8, 16, 16, WHITE);
            return;
        };
        for (dy, row) in rows.iter().enumerate() {
            for (dx, pixel) in row.bytes().enumerate() {
                if pixel != b' ' {
                    let c = if pixel == b'#' { BLACK } else { WHITE };
                    f.rect(x + 2 * dx as i32, y + 2 * dy as i32, 2, 2, c);
                }
            }
        }
    }

    fn draw_art(&self, f: &mut Frame, name: &str, x: i32, y: i32, inverted: bool) {
        let Some(rows) = self.art.art.get(name) else {
            return;
        };
        for (dy, row) in rows.iter().enumerate() {
            for (dx, pixel) in row.bytes().enumerate() {
                let black = match pixel {
                    b'#' => !inverted,
                    b'.' => inverted,
                    _ => continue,
                };
                let c = if black { BLACK } else { WHITE };
                f.pixel(x + dx as i32, y + dy as i32, c);
            }
        }
    }

    /// drawIcon 0x10004fb90: 32x32 art above a 72x10 label box.
    #[allow(clippy::too_many_arguments)]
    fn draw_icon(
        &self,
        f: &mut Frame,
        small: &Font,
        art: &str,
        label: &str,
        x: i32,
        y: i32,
        selected: bool,
    ) {
        if self.art.art.contains_key(art) {
            self.draw_art(f, art, x + 20, y, selected);
        } else {
            f.rect(x + 22, y + 2, 28, 28, if selected { BLACK } else { WHITE });
            f.outline(x + 22, y + 2, 28, 28, BLACK);
        }
        let (bg, fg) = if selected {
            (BLACK, WHITE)
        } else {
            (WHITE, BLACK)
        };
        f.rect(x, y + 33, 72, 10, bg);
        let tx = x + (72 - (6 * label.len() as i32 - 1)) / 2;
        f.text(small, label, tx, y + 35, fg);
    }

    /// drawWindow 0x100043670.
    fn draw_window(&self, f: &mut Frame, font: &Font, small: &Font, w: &Window, active: bool) {
        let r = w.rect;
        f.rect(r.x, r.y, r.w, r.h, WHITE);
        f.outline(r.x, r.y, r.w, r.h, BLACK);
        // Title bar: closer, dotted drag area while active, path, fuller.
        f.rect(r.x, r.y + 19, r.w, 1, BLACK);
        f.rect(r.x + 19, r.y, 1, 19, BLACK);
        f.rect(r.x + r.w - 20, r.y, 1, 19, BLACK);
        if active {
            dots(f, rect(r.x + 20, r.y + 1, r.w - 40, 18));
            self.draw_art(f, "closer", r.x + 4, r.y + 4, false);
            self.draw_art(f, "fuller", r.x + r.w - 16, r.y + 3, false);
        }
        let title = format!(" {}*.* ", w.path);
        let tw = title.len() as i32 * 8;
        let tx = r.x + 20 + ((r.w - 40 - tw) / 2).max(0);
        f.rect(tx, r.y + 1, tw.min(r.w - 40), 18, WHITE);
        clipped_text(f, font, &title, tx, r.y + 2, (r.w - 40) / 8);
        let entries = self.entries(&w.path);
        let bytes: u32 = entries.iter().map(|e| e.size).sum();
        let info = format!("  {bytes} bytes used in {} items.", entries.len());
        clipped_text(f, font, &info, r.x + 1, r.y + 21, (r.w - 2) / 8);
        f.rect(r.x, r.y + 38, r.w, 1, BLACK);

        for (i, e) in entries.iter().enumerate() {
            let Some(er) = self.entry_rect(w, i) else {
                continue;
            };
            let selected = w.selected == Some(i);
            if self.as_text {
                // GUESS: column layout of textLine.
                let (name, ext) = e.name.split_once('.').unwrap_or((e.name, ""));
                let size = if e.folder {
                    String::new()
                } else {
                    e.size.to_string()
                };
                let mark = if e.folder { '\u{7f}' } else { ' ' };
                let line = format!("{mark} {name:<8} {ext:<3} {size:>7} {} {}", e.date, e.time);
                clipped_text(f, font, &line, er.x, er.y, er.w / 8);
                if selected {
                    invert(f, er);
                }
            } else {
                let art = if e.folder {
                    "folder"
                } else if is_program(e.name) {
                    "program"
                } else {
                    "document"
                };
                self.draw_icon(f, small, art, e.name, er.x, er.y, selected);
            }
        }

        // Scroll bars and size box.
        let [_, _, up, down, track, sizer] = Self::gadgets(r);
        f.rect(r.x + r.w - 20, r.y + 38, 1, r.h - 38, BLACK);
        f.rect(r.x, r.y + r.h - 20, r.w, 1, BLACK);
        for g in [up, down, sizer] {
            f.outline(g.x, g.y, g.w, g.h, BLACK);
        }
        let left = rect(r.x, r.y + r.h - 20, 20, 20);
        let right = rect(r.x + r.w - 39, r.y + r.h - 20, 20, 20);
        for g in [left, right] {
            f.outline(g.x, g.y, g.w, g.h, BLACK);
        }
        if active {
            self.draw_art(f, "up", up.x + 3, up.y + 3, false);
            self.draw_art(f, "down", down.x + 3, down.y + 2, false);
            self.draw_art(f, "left", left.x + 3, left.y + 2, false);
            self.draw_art(f, "right", right.x + 3, right.y + 2, false);
            self.draw_art(f, "sizer", sizer.x + 3, sizer.y + 4, false);
            let inner = rect(track.x + 1, track.y + 1, 17, track.h - 2);
            dither(f, inner);
            // vSlider 0x10003fac0.
            let max = self.max_scroll(w);
            let thumb = (inner.h / (max + 1)).max(16).min(inner.h);
            let y = inner.y + (inner.h - thumb) * w.scroll / max.max(1);
            f.rect(inner.x, y, inner.w, thumb, WHITE);
            f.outline(inner.x, y, inner.w, thumb, BLACK);
        }
    }

    fn draw_menu_bar(&self, f: &mut Frame, font: &Font, titled: bool) {
        f.rect(0, 0, 640, 19, WHITE);
        f.rect(0, 19, 640, 1, BLACK);
        if !titled {
            return;
        }
        let titles = Self::title_rects();
        for (i, ((title, _), r)) in MENUS.iter().zip(titles).enumerate() {
            f.text(font, title, r.x + 8, 2, BLACK);
            if self.menu == Some(i) {
                invert(f, r);
            }
        }
        let Some(menu) = self.menu else {
            return;
        };
        // drawDropdown 0x100045b30.
        let r = Self::dropdown(menu);
        f.rect(r.x, r.y, r.w, r.h, WHITE);
        f.outline(r.x, r.y, r.w, r.h, BLACK);
        for (i, item) in MENUS[menu].1.iter().enumerate() {
            let row = rect(r.x + 1, r.y + 1 + 16 * i as i32, r.w - 2, 16);
            if *item == "-" {
                f.text(font, &"-".repeat((row.w / 8) as usize), row.x, row.y, BLACK);
            } else {
                f.text(font, item, row.x + 16, row.y, BLACK);
                if self.checked(item) {
                    // A tick mark in the first column.
                    for (dx, dy) in [(3, 8), (4, 9), (5, 10), (6, 9), (7, 8), (8, 7), (9, 6)] {
                        f.rect(row.x + dx, row.y + dy, 1, 2, BLACK);
                    }
                }
            }
            if !self.enabled(item) {
                grey(f, row);
            } else if row.has(self.hover.0, self.hover.1) {
                invert(f, row);
            }
        }
    }

    /// drawDialog 0x100045040.
    fn draw_dialog(&self, f: &mut Frame, font: &Font) {
        let Some(dialog) = &self.dialog else {
            return;
        };
        let centred = |f: &mut Frame, s: &str, y: i32| {
            f.text(font, s, 320 - s.len() as i32 * 4, y, BLACK);
        };
        let box_of = |f: &mut Frame, r: Rect| {
            f.rect(r.x, r.y, r.w, r.h, WHITE);
            f.outline(r.x, r.y, r.w, r.h, BLACK);
            for i in 0..2 {
                f.outline(
                    r.x + 3 + i,
                    r.y + 3 + i,
                    r.w - 6 - 2 * i,
                    r.h - 6 - 2 * i,
                    BLACK,
                );
            }
        };
        let labels: Vec<&str> = match dialog {
            Dialog::ControlPanel => {
                self.draw_panel(f, font);
                return;
            }
            Dialog::DesktopInfo => {
                box_of(f, rect(149, 89, 342, 238));
                self.draw_art(f, "fuji", 304, 108, false);
                centred(f, "ATARI", 144);
                for (i, line) in DESKTOP_INFO.iter().enumerate() {
                    centred(f, line, 172 + 20 * i as i32);
                }
                vec!["OK"]
            }
            Dialog::Alert { lines, buttons } => {
                let r = Self::alert_rect(lines.len());
                box_of(f, r);
                self.draw_art(f, "note", 156, r.y + 18, false);
                for (i, line) in lines.iter().enumerate() {
                    f.text(font, line, 208, r.y + 18 + 18 * i as i32, BLACK);
                }
                buttons.iter().map(|b| b.0).collect()
            }
        };
        for (i, (label, r)) in labels.iter().zip(self.dialog_buttons()).enumerate() {
            f.rect(r.x, r.y, r.w, r.h, WHITE);
            // The default button has a 3px frame.
            for t in 0..if i == 0 { 3 } else { 1 } {
                f.outline(r.x + t, r.y + t, r.w - 2 * t, r.h - 2 * t, BLACK);
            }
            f.text(
                font,
                label,
                r.x + (r.w - label.len() as i32 * 8) / 2,
                r.y + 3,
                BLACK,
            );
            if self.pressed == Some(i) && r.has(self.hover.0, self.hover.1) {
                invert(f, r);
            }
        }
    }
}

fn clipped_text(f: &mut Frame, font: &Font, s: &str, x: i32, y: i32, columns: i32) {
    let s: String = s.chars().take(columns.max(0) as usize).collect();
    f.text(font, &s, x, y, BLACK);
}
fn each(r: Rect) -> impl Iterator<Item = (i32, i32)> {
    (r.y.max(0)..(r.y + r.h).min(400))
        .flat_map(move |y| (r.x.max(0)..(r.x + r.w).min(640)).map(move |x| (x, y)))
}
/// GemCanvas.dither 0x100033860.
fn dither(f: &mut Frame, r: Rect) {
    for (x, y) in each(r) {
        f.pixel(x, y, if (x + y) & 1 == 0 { BLACK } else { WHITE });
    }
}
/// GemCanvas.dots 0x100033990: black where both coordinates are even (relative to the screen
/// column and row, as the original computes it), white elsewhere.
fn dots(f: &mut Frame, r: Rect) {
    for (x, y) in each(r) {
        f.pixel(x, y, if (x | y) & 1 == 0 { BLACK } else { WHITE });
    }
}
/// GemCanvas.grey 0x100033b90: black pixels with odd x+y turn white.
fn grey(f: &mut Frame, r: Rect) {
    for (x, y) in each(r) {
        if (x + y) & 1 == 1 {
            f.pixel(x, y, WHITE);
        }
    }
}
/// GemCanvas.invert 0x100033ab0.
fn invert(f: &mut Frame, r: Rect) {
    for (x, y) in each(r) {
        let n = (y as usize * f.width + x as usize) * 4;
        let c = if f.pixels[n] == 0 { WHITE } else { BLACK };
        f.pixel(x, y, c);
    }
}
/// GemCanvas.xorDotted 0x100034090.
fn dotted(f: &mut Frame, r: Rect) {
    let edges = [
        rect(r.x, r.y, r.w, 1),
        rect(r.x, r.y + r.h - 1, r.w, 1),
        rect(r.x, r.y, 1, r.h),
        rect(r.x + r.w - 1, r.y, 1, r.h),
    ];
    for e in edges {
        for (x, y) in each(e) {
            if (x + y) & 1 == 0 {
                invert(f, rect(x, y, 1, 1));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_icon_hit_regions_follow_binary_rectangles() {
        assert_eq!(desk_icon_at(28, 28), Some(0));
        assert_eq!(desk_icon_at(59, 59), Some(0));
        assert_eq!(desk_icon_at(60, 59), None);
        assert_eq!(desk_icon_at(8, 61), Some(0));
        assert_eq!(desk_icon_at(8, 71), None);
        assert_eq!(desk_icon_at(28, 92), Some(1));
        assert_eq!(desk_icon_at(28, 336), Some(2));
        assert_eq!(desk_icon_at(8, 200), None);
    }

    #[test]
    fn drive_a_opens_browses_folders_and_limits_windows() {
        let mut gem = Gem::new(Path::new("/nonexistent"));
        gem.mouse_down(30, 40, 2);
        assert_eq!(gem.windows[0].rect, rect(104, 36, 456, 300));
        let first = gem.entry_rect(&gem.windows[0], 0).expect("visible");
        assert_eq!(first, rect(113, 83, 72, 43));
        gem.mouse_down(first.x + 1, first.y + 1, 2);
        assert_eq!(gem.windows[0].path, "A:\\AUTO\\");
        gem.menu_action("Close");
        assert_eq!(gem.windows[0].path, "A:\\");
        for path in [
            "A:\\AUTO\\",
            "A:\\GAMES\\",
            "A:\\UTILITY\\",
            "A:\\GRAPHICS\\",
        ] {
            gem.open_window(path);
        }
        assert_eq!(gem.windows.len(), 4);
        assert!(gem.dialog.is_some());
    }

    #[test]
    fn root_directory_matches_recovered_disk() {
        assert_eq!(listing("A:\\").len(), 10);
        assert_eq!(listing("A:\\GAMES\\").len(), 5);
    }
}
