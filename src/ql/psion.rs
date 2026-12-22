//! What Abacus and Easel share: the loading screen, the control area, the input
//! and status lines, help and the prompts (`runPsion` 0x100121730 and the `ps*`
//! methods).

use super::abacus::Abacus;
use super::canvas::Canvas;
use super::cart::{App, Cart, Content};
use super::easel::Easel;
use super::{QlKey, Run, Sys};
use super::{BACKSPACE, ENTER, ESCAPE, F1, F2};

/// The one-line questions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ask {
    Load,
    Save,
    Goto,
    Format,
    Title,
    NewData,
    View,
}

/// `PsMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum Mode {
    #[default]
    Idle,
    /// After F3.
    Command,
    /// Easel's Change submenu.
    Change,
    /// Typing a cell or title; the string is the prompt.
    Entry(&'static str),
    Ask(Ask, &'static str),
    /// Zap (false) or Quit (true), waiting for Enter.
    Confirm(bool),
}

/// `PsState`.
pub(super) struct Ui {
    pub mode: Mode,
    pub input: String,
    /// The input is a suggestion: typing replaces it.
    suggestion: bool,
    pub message: String,
    pub show_control: bool,
    pub file: String,
}
impl Default for Ui {
    fn default() -> Self {
        Self {
            mode: Mode::Idle,
            input: String::new(),
            suggestion: false,
            message: String::new(),
            show_control: true,
            file: String::new(),
        }
    }
}

impl Ui {
    pub fn idle(&mut self) {
        self.mode = Mode::Idle;
        self.input.clear();
        self.suggestion = false;
    }
    pub fn entry(&mut self, prompt: &'static str, input: impl Into<String>) {
        self.mode = Mode::Entry(prompt);
        self.input = input.into();
        self.suggestion = false;
    }
    pub fn ask(&mut self, ask: Ask, prompt: &'static str, suggestion: impl Into<String>) {
        self.mode = Mode::Ask(ask, prompt);
        self.input = suggestion.into();
        self.suggestion = true;
    }
    fn type_char(&mut self, c: char) {
        if (' '..='\u{7f}').contains(&c) && self.input.len() < 200 {
            self.input.push(c);
        }
    }
    /// Keys while typing an entry (0x100129593). Returns the trimmed text on Enter.
    pub fn entry_key(&mut self, key: QlKey, prompt: &str) -> Option<String> {
        match key {
            QlKey::Char(c) => self.type_char(c),
            QlKey::Code(ESCAPE) => self.idle(),
            QlKey::Code(ENTER) => {
                let text = self.input.trim().to_owned();
                self.idle();
                return Some(text);
            }
            QlKey::Code(BACKSPACE) => {
                self.input.pop();
                // An emptied value or formula is abandoned; text may be empty.
                if self.input.is_empty() && !prompt.starts_with("text") {
                    self.idle();
                }
            }
            _ => {}
        }
        None
    }
    /// `psEdit` (0x100131b50): keys for a question. True on Enter.
    pub fn edit_key(&mut self, key: QlKey) -> bool {
        match key {
            QlKey::Char(c) => {
                if std::mem::take(&mut self.suggestion) {
                    self.input.clear();
                }
                self.type_char(c);
            }
            QlKey::Code(ESCAPE) => self.idle(),
            QlKey::Code(ENTER) => return true,
            QlKey::Code(BACKSPACE) => {
                if std::mem::take(&mut self.suggestion) {
                    self.input.clear();
                } else {
                    self.input.pop();
                }
            }
            _ => {}
        }
        false
    }
    /// The F keys the two programs treat alike. True if used.
    pub fn function_key(&mut self, code: u16) -> bool {
        match code {
            F2 => self.show_control = !self.show_control,
            super::F3 => self.mode = Mode::Command,
            _ => return false,
        }
        true
    }
}

/// What a key asks the shell to do.
pub(super) enum Effect {
    None,
    Quit,
    Help,
    Load(String),
    Save(String),
}
pub(super) fn is_help(key: QlKey) -> bool {
    key == QlKey::Code(F1)
}

/// The file name with the program's suffix.
pub(super) fn file_name(input: &str, suffix: &str) -> String {
    let mut name = input.trim().to_lowercase();
    if !name.ends_with(suffix) {
        name.push_str(suffix);
    }
    name
}

pub(super) trait Program {
    const HELP: &'static [&'static str];
    fn ui(&mut self) -> &mut Ui;
    fn render(&mut self, canvas: &mut Canvas);
    fn key(&mut self, key: QlKey) -> Effect;
    /// False if the file is not one of this program's documents.
    fn load(&mut self, content: &Content) -> bool;
    fn document(&self) -> Content;
}

/// A menu column: title, two lines of help and whether it is highlighted.
pub(super) type Column<'a> = (&'a str, &'a str, &'a str, bool);

pub(super) enum Menu<'a> {
    Columns(&'a [Column<'a>]),
    List(&'a str, &'a [&'a str]),
}

/// The control area (`psControl`, 0x1001258a0).
pub(super) fn control(c: &mut Canvas, menu: Menu) {
    c.frame(0, 0, 104, 42, 7);
    let keys = [
        ("HELP      ", "F1"),
        ("PROMPTS   ", "F2"),
        ("COMMANDS  ", "F3"),
        ("CANCEL   ", "ESC"),
    ];
    for (i, (name, key)) in keys.iter().enumerate() {
        let y = 10 * i as i32 + 1;
        c.text(name, 4, y, 2);
        c.text(key, 4 + 6 * name.len() as i32, y, 4);
    }
    match menu {
        Menu::Columns(columns) => {
            let width = 406 / columns.len().max(1) as i32;
            for (i, &(title, first, second, highlight)) in columns.iter().enumerate() {
                let x = i as i32 * width + 106;
                let w = if i + 1 == columns.len() {
                    512 - x
                } else {
                    width - 2
                };
                c.frame(x, 0, w, 42, 7);
                if highlight {
                    c.fill(x + 1, 1, w - 2, 10, 2);
                }
                c.text(title, x + 5, 1, if highlight { 7 } else { 2 });
                c.text(first, x + 5, 11, 4);
                c.text(second, x + 5, 21, 4);
            }
        }
        Menu::List(title, commands) => {
            c.frame(106, 0, 406, 42, 7);
            c.text(title, 112, 1, 2);
            for (i, command) in commands.iter().enumerate() {
                let (x, y) = (112 + 66 * (i as i32 % 6), 10 * (i as i32 / 6) + 11);
                let (initial, rest) = command.split_at(1);
                c.text(initial, x, y, 2);
                c.text(rest, x + 6, y, 4);
            }
        }
    }
}

/// The input line and its cursor cell (`psInputLine`, 0x100126dc0).
pub(super) fn input_line(c: &mut Canvas, ui: &Ui) -> (i32, i32, i32, i32, u8) {
    let text = match ui.mode {
        Mode::Entry(prompt) | Mode::Ask(_, prompt) => format!("{prompt}{}", ui.input),
        Mode::Command => "COMMAND".to_owned(),
        Mode::Change => "COMMAND Change: Format or Text".to_owned(),
        _ => ui.message.clone(),
    };
    let skip = text.chars().count().saturating_sub(83);
    let text: String = text.chars().skip(skip).collect();
    c.fill(0, 216, 512, 10, 0);
    c.text(&text, 4, 216, 7);
    (4 + 6 * text.chars().count() as i32, 216, 6, 10, 4)
}

/// The two black-on-green lines at the bottom (`psStatus`, 0x100127090).
pub(super) fn status(c: &mut Canvas, first: &str, second: &str) {
    c.fill(0, 228, 512, 28, 4);
    for (line, y) in [(first, 231), (second, 243)] {
        let line: String = line.chars().take(83).collect();
        c.text(&line, 6, y, 0);
    }
}

/// `psLoading` (0x100125510).
fn loading(c: &mut Canvas, app: App) {
    let (name, kind) = match app {
        App::Abacus => ("QL ABACUS", "spreadsheet"),
        App::Easel => ("QL EASEL", "business graphics"),
    };
    c.clear();
    c.frame(136, 82, 240, 84, 7);
    c.frame(138, 83, 236, 82, 7);
    let loading = format!("LOADING {name}");
    for (text, y, colour) in [
        (loading.as_str(), 92, 7),
        ("version 2.35", 109, 4),
        (kind, 126, 4),
        ("Copyright © 1984 PSION SYSTEMS", 143, 2),
    ] {
        c.text(text, 256 - 3 * text.chars().count() as i32, y, colour);
    }
}

/// `psHelp` (0x100127260): a box over the program, until a key.
async fn help(sys: &Sys, lines: &[&str]) -> Run {
    {
        let mut io = sys.io();
        io.cursor = None;
        let c = &mut io.canvas;
        let height = 12 * lines.len() as i32 + 18;
        c.fill(40, 58, 432, height, 0);
        c.frame(40, 58, 432, height, 7);
        for (i, line) in lines.iter().enumerate() {
            let (y, colour) = match i {
                0 => (66, 2),
                _ => (78 + 12 * (i as i32 - 1), 4),
            };
            c.text(line, 52, y, colour);
        }
    }
    sys.read_key(true, 0).await?;
    Ok(())
}

async fn drive<P: Program>(sys: &Sys, cart: &mut Cart, mut program: P) -> Run {
    loop {
        {
            let mut io = sys.io();
            program.render(&mut io.canvas);
            let cursor = input_line(&mut io.canvas, program.ui());
            io.cursor = Some(cursor);
        }
        let key = sys.read_key(true, 0).await?;
        match program.key(key) {
            Effect::None => {}
            Effect::Quit => break,
            Effect::Help => help(sys, P::HELP).await?,
            Effect::Load(name) => {
                sys.whirr(1500).await?;
                match cart.find(&name) {
                    Some(content) if program.load(content) => program.ui().file = name,
                    _ => program.ui().message = format!("File not found: {name}"),
                }
            }
            Effect::Save(name) => {
                sys.whirr(1500).await?;
                if cart.save_document(&name, program.document()) {
                    program.ui().file = name;
                } else {
                    program.ui().message = "Drive full".into();
                }
            }
        }
    }
    Ok(())
}

pub(super) async fn run(sys: &Sys, cart: &mut Cart, app: App) -> Run {
    sys.whirr(900).await?;
    loading(&mut sys.io().canvas, app);
    sys.io().cursor = None;
    sys.whirr(2200).await?;
    let result = match app {
        App::Abacus => drive(sys, cart, Abacus::default()).await,
        App::Easel => drive(sys, cart, Easel::default()).await,
    };
    sys.io().cursor = None;
    result
}
