//! QL Easel, the business graphics program (`renderEasel` 0x10012acb0,
//! `easelKey` 0x10012b420, `easelBars` 0x10012f5b0, `easelPie` 0x10012e800).

use super::basic::format;
use super::canvas::{mode4, Canvas};
use super::cart::Content;
use super::psion::{self, Ask, Effect, Menu, Mode, Program, Ui};
use super::{QlKey, ENTER, F1, F4, F5, LEFT, RIGHT, TAB};
use std::f64::consts::PI;

/// The static arrays at 0x100194dd8 and 0x100194d90.
const COMMANDS: [&str; 15] = [
    "Change",
    "Defaults",
    "Edit",
    "Files",
    "Highlight",
    "Kill",
    "Load",
    "Newdata",
    "Olddata",
    "Print",
    "Quit",
    "Rename",
    "Save",
    "View",
    "Zap",
];
const CHANGE: [&str; 2] = ["Format", "Text"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
/// Set colours in turn.
const SET_COLOURS: [u8; 3] = [4, 2, 7];
/// The display each format 0...7 gives: bar, mixed, stacked, line, pie.
const KINDS: [u8; 8] = [0, 1, 2, 3, 1, 2, 3, 7];
/// Pie slices, two colours dithered each (0x100194ee8).
const SLICES: [[u8; 2]; 6] = [[2, 2], [4, 4], [7, 7], [2, 4], [4, 7], [2, 7]];

#[derive(Clone, Debug)]
pub struct Set {
    pub name: String,
    pub values: Vec<Option<f64>>,
    colour: u8,
    /// Drawn as a line when bars are also shown.
    line: bool,
}

/// `QLEaselDoc`.
#[derive(Clone, Debug)]
pub struct Chart {
    pub title: String,
    pub labels: Vec<String>,
    pub sets: Vec<Set>,
    pub current: usize,
    pub format: usize,
}
impl Default for Chart {
    fn default() -> Self {
        Self {
            title: String::new(),
            labels: MONTHS.map(String::from).to_vec(),
            sets: vec![Set {
                name: "figures".into(),
                values: vec![None; 12],
                colour: 4,
                line: false,
            }],
            current: 0,
            format: 0,
        }
    }
}
impl Chart {
    /// `qlProductionChart` (0x100121ad0), the file chart_grf.
    pub fn production() -> Self {
        let set = |name: &str, values: [i32; 12], colour, line| Set {
            name: name.into(),
            values: values.iter().map(|&v| Some(f64::from(v))).collect(),
            colour,
            line,
        };
        Self {
            title: "Production Figures".into(),
            sets: vec![
                set(
                    "sales",
                    [42, 46, 51, 48, 54, 61, 58, 63, 67, 64, 70, 76],
                    4,
                    false,
                ),
                set(
                    "profits",
                    [11, 13, 16, 14, 17, 22, 18, 22, 23, 21, 25, 29],
                    7,
                    true,
                ),
                set(
                    "costs",
                    [31, 33, 35, 34, 37, 39, 40, 41, 44, 43, 45, 47],
                    2,
                    false,
                ),
            ],
            format: 1,
            ..Self::default()
        }
    }
    fn kind(&self) -> u8 {
        KINDS[self.format.min(7)]
    }
    fn set(&self) -> &Set {
        &self.sets[self.current.min(self.sets.len() - 1)]
    }
    /// Use the set called `name`, adding it if there is none.
    fn select_or_add(&mut self, name: &str, values: Option<Vec<Option<f64>>>) {
        let found = self.sets.iter().position(|s| s.name == name);
        self.current = match found {
            Some(i) => {
                if let Some(values) = values {
                    self.sets[i].values = values;
                }
                i
            }
            // GUESS: a bound on the number of sets.
            None if self.sets.len() >= 64 => self.current,
            None => {
                self.sets.push(Set {
                    name: name.into(),
                    values: values.unwrap_or_else(|| vec![None; self.labels.len()]),
                    colour: SET_COLOURS[self.sets.len() % 3],
                    line: false,
                });
                self.sets.len() - 1
            }
        };
    }
    /// `easelFormula` (0x100132060): "name = expression over sets and numbers",
    /// evaluated column by column. False if not understood.
    pub fn formula(&mut self, text: &str) -> bool {
        let text = text.to_lowercase();
        let Some((target, expression)) = text.split_once('=') else {
            return false;
        };
        let target = target.trim();
        if target.is_empty()
            || !target.chars().all(char::is_alphanumeric)
            || expression.contains('=')
        {
            return false;
        }
        let expression: Vec<char> = expression.chars().filter(|c| !c.is_whitespace()).collect();
        let mut values = Vec::with_capacity(self.labels.len());
        for column in 0..self.labels.len() {
            let mut p = Formula {
                chart: self,
                text: &expression,
                at: 0,
                column,
                nesting: 0,
            };
            match p.expression() {
                Some(v) if p.at == expression.len() => values.push(v),
                _ => return false,
            }
        }
        self.select_or_add(target, Some(values));
        true
    }
}

/// One column of a formula: the outer `None` is a syntax error, the inner one an
/// empty value.
struct Formula<'a> {
    chart: &'a Chart,
    text: &'a [char],
    at: usize,
    column: usize,
    nesting: u32,
}
impl Formula<'_> {
    fn take(&mut self, c: char) -> bool {
        let found = self.text.get(self.at) == Some(&c);
        self.at += usize::from(found);
        found
    }
    fn run(&mut self, f: impl Fn(&char) -> bool) -> String {
        let s: String = self.text[self.at..].iter().take_while(|c| f(c)).collect();
        self.at += s.chars().count();
        s
    }
    fn expression(&mut self) -> Option<Option<f64>> {
        let mut v = self.term()?;
        loop {
            let sign = if self.take('+') {
                1.0
            } else if self.take('-') {
                -1.0
            } else {
                return Some(v);
            };
            let w = self.term()?;
            v = v.zip(w).map(|(a, b)| a + sign * b);
        }
    }
    fn term(&mut self) -> Option<Option<f64>> {
        let mut v = self.primary()?;
        loop {
            let divide = if self.take('*') {
                false
            } else if self.take('/') {
                true
            } else {
                return Some(v);
            };
            let w = self.primary()?;
            v = v.zip(w).and_then(|(a, b)| match divide {
                false => Some(a * b),
                true => (b != 0.0).then(|| a / b),
            });
        }
    }
    fn primary(&mut self) -> Option<Option<f64>> {
        self.nesting += 1;
        if self.nesting > 64 {
            return None;
        }
        let v = if self.take('(') {
            let v = self.expression()?;
            self.take(')').then_some(v)
        } else if self.take('-') {
            self.primary().map(|v| v.map(|n| -n))
        } else if self
            .text
            .get(self.at)
            .is_some_and(|c| c.is_ascii_digit() || *c == '.')
        {
            let n = self.run(|c| c.is_ascii_digit() || *c == '.');
            n.parse().ok().map(Some)
        } else {
            let name = self.run(|c| c.is_alphanumeric());
            let set = self.chart.sets.iter().find(|s| s.name == name)?;
            Some(set.values.get(self.column).copied().flatten())
        };
        self.nesting -= 1;
        v
    }
}

/// `niceScale` (0x100131ee0): the top of the value axis and the grid step.
pub fn nice_scale(max: f64) -> (f64, f64) {
    if !(max > 0.0 && max.is_finite()) {
        return (10.0, 1.0);
    }
    let mut unit = 1.0;
    if max > 10.0 {
        while max / unit > 10.0 {
            unit *= 10.0;
        }
    } else if max < 1.0 {
        while max / unit < 1.0 && unit > 1e-300 {
            unit /= 10.0;
        }
    }
    for m in [0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0] {
        let step = m * unit;
        if max / step <= 8.0 {
            return ((max / step).ceil() * step, step);
        }
    }
    (max, 0.125 * max)
}

fn round(v: f64) -> i32 {
    v.round().clamp(-1e6, 1e6) as i32
}

fn title(c: &mut Canvas, chart: &Chart) {
    c.fill(0, 44, 512, 170, 0);
    c.text(&chart.title, 48, 48, 7);
}

/// A two pixel thick line.
fn thick_line(c: &mut Canvas, from: (i32, i32), to: (i32, i32), colour: u8) {
    for down in 0..2 {
        let (mut x, mut y) = (from.0, from.1 + down);
        let (x1, y1) = (to.0, to.1 + down);
        let (dx, dy) = ((x1 - x).abs(), -(y1 - y).abs());
        let (sx, sy) = ((x1 - x).signum(), (y1 - y).signum());
        let mut error = dx + dy;
        for _ in 0..4000 {
            c.set(x, y, colour);
            if (x, y) == (x1, y1) {
                break;
            }
            let twice = 2 * error;
            if twice >= dy {
                error += dy;
                x += sx;
            }
            if twice <= dx {
                error += dx;
                y += sy;
            }
        }
    }
}

/// Bar, mixed, stacked and line graphs, with the crosswire over `cross`.
fn bars(c: &mut Canvas, chart: &Chart, cross: Option<usize>) {
    let kind = chart.kind();
    // The plain bar format shows only the current set.
    let shown: Vec<&Set> = if kind == 0 {
        vec![chart.set()]
    } else {
        chart.sets.iter().collect()
    };
    let (lines, bars): (Vec<&Set>, Vec<&Set>) = shown.iter().partition(|s| kind == 3 || s.line);
    let columns = chart.labels.len().max(1);
    let value = |s: &Set, i: usize| s.values.get(i).copied().flatten();
    let positive = |s: &Set, i: usize| value(s, i).unwrap_or(0.0).max(0.0);
    let mut max = 0.0f64;
    for i in 0..columns {
        if kind == 2 {
            max = max.max(bars.iter().map(|s| positive(s, i)).sum());
            for s in &lines {
                max = max.max(positive(s, i));
            }
        } else {
            for s in &shown {
                max = max.max(positive(s, i));
            }
        }
    }
    let (top, step) = nice_scale(max);
    let height = |v: f64| round(196.0 - 130.0 * v / top);
    title(c, chart);
    for i in 0..64 {
        let v = f64::from(i) * step;
        if v > top + 0.5 * step {
            break;
        }
        let y = height(v);
        for x in (48..=500).step_by(2) {
            c.set(x, y, 4);
        }
        let label = format(v);
        c.text(&label, 42 - 6 * label.len() as i32, y - 4, 4);
    }
    for y in 66..=196 {
        c.set(48, y, 7);
    }
    c.fill(48, 196, 453, 1, 7);
    let slot = 452.0 / columns as f64;
    let bar = match (slot as i32 - 8) / bars.len().max(1) as i32 {
        w if w < 3 => 2,
        w => w,
    };
    for (i, label) in chart.labels.iter().enumerate() {
        let left = i as f64 * slot + 48.0;
        let centre = round(left + 0.5 * slot);
        c.text(label, centre - 3 * label.chars().count() as i32, 200, 4);
        let x = left as i32 + 4;
        if kind == 2 {
            let mut base = 0.0;
            for s in &bars {
                let low = height(base);
                base += positive(s, i);
                let high = height(base);
                let colour = mode4(s.colour.into());
                c.fill(x, high, slot as i32 - 8, low - high, colour);
            }
        } else {
            for (j, s) in bars.iter().enumerate() {
                let Some(v) = value(s, i) else {
                    continue;
                };
                let y = height(v.max(0.0));
                let colour = mode4(s.colour.into());
                c.fill(x + j as i32 * bar, y, bar - 1, 196 - y, colour);
            }
        }
    }
    for s in &lines {
        let colour = mode4(s.colour.into());
        let mut previous = None;
        for i in 0..columns {
            let Some(v) = value(s, i) else {
                previous = None;
                continue;
            };
            let at = (
                round(i as f64 * slot + 48.0 + 0.5 * slot),
                height(v.max(0.0)),
            );
            if let Some(from) = previous {
                thick_line(c, from, at, colour);
            }
            c.fill(at.0 - 1, at.1 - 1, 3, 3, colour);
            previous = Some(at);
        }
    }
    if chart.sets.len() >= 2 {
        let rows = chart.sets.len().min(16) as i32;
        let (y, h) = (174 - 10 * rows, 10 * rows + 16);
        c.fill(58, y, 100, h, 0);
        c.frame(58, y, 100, h, 7);
        c.text("KEY", 99, y + 3, 7);
        for (i, s) in chart.sets.iter().take(16).enumerate() {
            let row = y + 15 + 10 * i as i32;
            let colour = mode4(s.colour.into());
            if s.line || kind == 3 {
                c.fill(64, row + 4, 12, 2, colour);
            } else {
                c.fill(64, row + 1, 12, 7, colour);
            }
            let mut letters = s.name.chars();
            let name: String = letters
                .next()
                .map(|f| f.to_uppercase().collect::<String>() + letters.as_str())
                .unwrap_or_default();
            c.text(&name.chars().take(12).collect::<String>(), 82, row, 7);
        }
    }
    if let Some(i) = cross {
        let x = round(i as f64 * slot + 48.0 + 0.5 * slot);
        for y in (66..=194).step_by(2) {
            c.set(x, y, 7);
        }
    }
}

/// The pie of the current set's positive values, clockwise from the top.
fn pie(c: &mut Canvas, chart: &Chart) {
    title(c, chart);
    let slices: Vec<(&str, f64)> = chart
        .labels
        .iter()
        .zip(&chart.set().values)
        .filter_map(|(l, v)| v.filter(|v| *v > 0.0).map(|v| (l.as_str(), v)))
        .collect();
    let total: f64 = slices.iter().map(|s| s.1).sum();
    if !(total > 0.0 && total.is_finite()) {
        return;
    }
    let mut starts = Vec::with_capacity(slices.len());
    let mut sum = 0.0;
    for &(_, v) in &slices {
        starts.push(sum / total * 2.0 * PI);
        sum += v;
    }
    for y in 74..198 {
        for x in 163..=349 {
            let (dx, dy) = (f64::from(x - 256) / 93.0, f64::from(y - 136) / 62.0);
            if dx * dx + dy * dy > 1.0 {
                continue;
            }
            let mut angle = dx.atan2(-dy);
            if angle < 0.0 {
                angle += 2.0 * PI;
            }
            let slice = starts.iter().rposition(|&s| angle >= s).unwrap_or(0);
            c.set(x, y, SLICES[slice % 6][((x + y) & 1) as usize]);
        }
    }
    for (i, &(label, v)) in slices.iter().enumerate() {
        let middle = starts[i] + v / total * PI;
        let (x, y) = (
            round(middle.sin() * 119.0 + 256.0),
            round(middle.cos() * -74.0 + 136.0),
        );
        let text = format!("{label} {}%", round(v / total * 100.0));
        c.text(&text, x - 3 * text.chars().count() as i32, y - 5, 7);
    }
}

/// `EaselState`.
#[derive(Default)]
pub struct Easel {
    ui: Ui,
    pub chart: Chart,
    cross: usize,
    show_cross: bool,
}

impl Easel {
    fn columns(&self) -> usize {
        self.chart.labels.len().max(1)
    }
    fn put(&mut self, value: Option<f64>) {
        let current = self.chart.current.min(self.chart.sets.len() - 1);
        if let Some(v) = self.chart.sets[current].values.get_mut(self.cross) {
            *v = value;
        }
        self.cross = (self.cross + 1).min(self.columns() - 1);
        self.show_cross = true;
    }
    fn insert_column(&mut self) {
        // GUESS: a bound that keeps the columns drawable.
        if self.columns() >= 60 {
            return;
        }
        let at = (self.cross + 1).min(self.chart.labels.len());
        self.chart.labels.insert(at, String::new());
        for s in &mut self.chart.sets {
            s.values.insert(at.min(s.values.len()), None);
        }
        self.cross = at;
    }
    fn answer(&mut self, ask: Ask, input: &str) -> Effect {
        match ask {
            Ask::Load => return Effect::Load(psion::file_name(input, "_grf")),
            Ask::Save => return Effect::Save(psion::file_name(input, "_grf")),
            Ask::Format => match input.trim().parse() {
                Ok(f @ 0..=7) => self.chart.format = f,
                _ => self.ui.message = "Formats are 0 to 7".into(),
            },
            Ask::Title => self.chart.title = input.trim().to_owned(),
            Ask::NewData => {
                let name = input.trim().to_lowercase();
                if !name.is_empty() {
                    self.chart.select_or_add(&name, None);
                }
            }
            Ask::View => {
                let name = input.trim().to_lowercase();
                match self.chart.sets.iter().position(|s| s.name == name) {
                    Some(i) => self.chart.current = i,
                    None => self.ui.message = format!("No figures called {name}"),
                }
            }
            Ask::Goto => {}
        }
        Effect::None
    }
    fn command(&mut self, c: char) -> Effect {
        match c.to_ascii_uppercase() {
            'C' => self.ui.mode = Mode::Change,
            'L' => self.ui.ask(Ask::Load, "file> ", "chart_grf"),
            'S' => {
                let file = match self.ui.file.as_str() {
                    "" => "chart2_grf".to_owned(),
                    f => f.to_owned(),
                };
                self.ui.ask(Ask::Save, "file> ", file);
            }
            'N' => {
                let name = format!("data{}", self.chart.sets.len() + 1);
                self.ui.ask(Ask::NewData, "name> ", name);
            }
            'V' => {
                let name = self.chart.set().name.clone();
                self.ui.ask(Ask::View, "view> ", name);
            }
            'Z' => {
                self.ui.mode = Mode::Confirm(false);
                self.ui.message = "Zap: ENTER clears the graph, ESC cancels".into();
            }
            'Q' => {
                self.ui.mode = Mode::Confirm(true);
                self.ui.message = "Quit: ENTER leaves Easel, ESC stays".into();
            }
            'P' => self.ui.message = "Print: the printer is not responding".into(),
            _ => self.ui.message = "Not available in this version".into(),
        }
        Effect::None
    }
    fn idle_key(&mut self, key: QlKey) -> Effect {
        self.ui.message.clear();
        match key {
            QlKey::Code(LEFT) => {
                self.cross = self.cross.saturating_sub(1);
                self.show_cross = true;
            }
            QlKey::Code(RIGHT) => {
                self.cross = (self.cross + 1).min(self.columns() - 1);
                self.show_cross = true;
            }
            QlKey::Code(TAB) => {
                self.cross = (self.cross + 1) % self.columns();
                self.show_cross = true;
            }
            QlKey::Code(F1) => return Effect::Help,
            // F4 clears the value under the crosswire.
            QlKey::Code(F4) => {
                let current = self.chart.current.min(self.chart.sets.len() - 1);
                if let Some(v) = self.chart.sets[current].values.get_mut(self.cross) {
                    *v = None;
                }
            }
            QlKey::Code(F5) => self.insert_column(),
            QlKey::Code(code) => {
                self.ui.function_key(code);
            }
            QlKey::Char('"') => self.ui.entry("text> \"", ""),
            QlKey::Char(c) if c > ' ' && c <= '\u{7f}' => {
                let number = c.is_ascii_digit() || matches!(c, '.' | '+') || c <= '-';
                let prompt = if number { "number> " } else { "formula> " };
                self.ui.entry(prompt, c);
            }
            QlKey::Char(_) => {}
        }
        Effect::None
    }
    fn status(&self) -> (String, String) {
        let set = self.chart.set();
        let style = match self.chart.kind() {
            7 => "pie",
            kind if kind == 3 || set.line => "line",
            _ => "bar 0",
        };
        let mode = match self.ui.mode {
            Mode::Entry(_) => "Enter Data",
            Mode::Idle => "View Data",
            _ => "Command",
        };
        (
            format!(
                "Format {}     Figures: {}     Style: {style}",
                self.chart.format, set.name
            ),
            format!(
                "Mode: {mode}          Memory used: 23          {}",
                self.ui.file
            ),
        )
    }
}

impl Program for Easel {
    const HELP: &'static [&'static str] = &[
        "QL EASEL HELP",
        "cursor keys and TAB move the crosswire",
        "type a number and ENTER to set the value in that cell",
        "formulas work on whole sets: sales = sales * 1.1",
        "F3 then C, F: format 0 bar, 1 mixed, 2 stacked, 3 line, 7 pie",
        "F3 then Load, Save, Newdata, View, Zap or Quit",
        "press any key to continue",
    ];
    fn ui(&mut self) -> &mut Ui {
        &mut self.ui
    }
    fn key(&mut self, key: QlKey) -> Effect {
        match self.ui.mode {
            Mode::Entry(prompt) => {
                if let Some(text) = self.ui.entry_key(key, prompt) {
                    if prompt.starts_with("text") {
                        self.chart.title = text;
                    } else if prompt.starts_with("number") {
                        match text.parse() {
                            Ok(v) => self.put(Some(v)),
                            Err(_) => self.ui.message = "Not a number".into(),
                        }
                    } else if !self.chart.formula(&text) {
                        self.ui.message = "Formula not understood".into();
                    }
                }
            }
            Mode::Ask(ask, _) => {
                if self.ui.edit_key(key) {
                    let input = std::mem::take(&mut self.ui.input);
                    self.ui.idle();
                    return self.answer(ask, &input);
                }
            }
            Mode::Confirm(quit) => {
                self.ui.idle();
                self.ui.message.clear();
                if key == QlKey::Code(ENTER) {
                    if quit {
                        return Effect::Quit;
                    }
                    self.chart = Chart::default();
                    (self.cross, self.show_cross) = (0, false);
                    self.ui.file.clear();
                }
            }
            Mode::Command => {
                self.ui.idle();
                self.ui.message.clear();
                match key {
                    QlKey::Char(c) => return self.command(c),
                    k if psion::is_help(k) => return Effect::Help,
                    _ => {}
                }
            }
            Mode::Change => {
                self.ui.idle();
                match key {
                    QlKey::Char('f' | 'F') => {
                        let format = self.chart.format.to_string();
                        self.ui.ask(Ask::Format, "format> ", format);
                    }
                    QlKey::Char('t' | 'T') => {
                        let title = self.chart.title.clone();
                        self.ui.ask(Ask::Title, "text> ", title);
                    }
                    QlKey::Char(_) => self.ui.message = "Not available in this version".into(),
                    _ => {}
                }
            }
            Mode::Idle => return self.idle_key(key),
        }
        Effect::None
    }
    fn load(&mut self, content: &Content) -> bool {
        let Content::Chart(chart) = content else {
            return false;
        };
        self.chart = chart.clone();
        (self.cross, self.show_cross) = (0, false);
        true
    }
    fn document(&self) -> Content {
        Content::Chart(self.chart.clone())
    }
    fn render(&mut self, c: &mut Canvas) {
        c.clear();
        if self.ui.show_control {
            match self.ui.mode {
                Mode::Command => psion::control(c, Menu::List("COMMANDS", &COMMANDS)),
                Mode::Change => psion::control(c, Menu::List("CHANGE", &CHANGE)),
                mode => {
                    // GUESS: which column lights up follows Abacus.
                    let entry = match mode {
                        Mode::Entry("number> ") => 1,
                        Mode::Entry("formula> ") => 3,
                        Mode::Entry(_) => 2,
                        _ => 0,
                    };
                    psion::control(
                        c,
                        Menu::Columns(&[
                            ("CROSSWIRES", "cursor keys", "TAB next cell", entry == 0),
                            ("NUMBER", "type a value", "then ENTER", entry == 1),
                            ("TEXT", "type \" then", "the text", entry == 2),
                            ("FORMULA", "e.g. sales =", "sales * 1.1", entry == 3),
                        ]),
                    );
                }
            }
        }
        if self.chart.kind() == 7 {
            pie(c, &self.chart);
        } else {
            let cross = self.show_cross.then_some(self.cross);
            bars(c, &self.chart, cross);
        }
        let (first, second) = self.status();
        psion::status(c, &first, &second);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_are_round() {
        assert_eq!(nice_scale(76.0), (80.0, 10.0));
        assert_eq!(nice_scale(45.0), (50.0, 10.0));
        assert_eq!(nice_scale(0.0), (10.0, 1.0));
    }

    #[test]
    fn formulas_work_on_whole_sets() {
        let mut c = Chart::production();
        assert!(c.formula("Margin = sales - costs"));
        assert_eq!(c.sets[c.current].name, "margin");
        assert_eq!(c.sets[c.current].values[0], Some(11.0));
        assert!(c.formula("sales = sales * 2"));
        assert_eq!(c.sets[0].values[11], Some(152.0));
        assert!(!c.formula("x = nothing + 1"));
        assert!(!c.formula("sales + 1"));
        assert_eq!(c.sets.len(), 4);
    }
}
