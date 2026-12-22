//! QL Abacus, the spreadsheet (`renderAbacus` 0x1001277f0, `abacusKey`
//! 0x100129520, the `ab*` functions from 0x100122e30).

use super::canvas::Canvas;
use super::cart::Content;
use super::psion::{self, Ask, Effect, Menu, Mode, Program, Ui};
use super::{QlKey, DOWN, ENTER, F1, F4, F5, LEFT, RIGHT, TAB, UP};
use std::collections::BTreeMap;

const COLUMNS: i32 = 64;
const LAST_ROW: i32 = 255;
/// The static array at 0x100194800.
const COMMANDS: [&str; 16] = [
    "Copy", "Design", "Echo", "Files", "Grid", "Help", "Insert", "Justify", "Load", "Order",
    "Print", "Quit", "Save", "Units", "Windows", "Zap",
];

#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Text(String),
    Number(f64),
    Formula(String),
}

/// Cells by (column from 0, row from 1).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet(pub BTreeMap<(i32, i32), Cell>);

impl Sheet {
    /// `qlAccountsSheet`, the file accounts_aba.
    pub fn accounts() -> Self {
        let mut s = Sheet::default();
        let mut put = |name: &str, cell| {
            if let Some(at) = parse_ref(name) {
                s.0.insert(at, cell);
            }
        };
        let text = |t: &str| Cell::Text(t.into());
        put("A1", text("ACCOUNTS"));
        put("B1", text("1984"));
        let columns = ["B", "C", "D", "E", "F", "G"];
        let months = ["   Jan", "   Feb", "   Mar", "   Apr", "   May", "   Jun"];
        let sales = [4200.0, 4650.0, 5100.0, 4800.0, 5400.0, 6100.0];
        let costs = [3100.0, 3300.0, 3550.0, 3400.0, 3700.0, 3900.0];
        put("A3", text("Sales"));
        put("A4", text("Costs"));
        put("A5", text("Profit"));
        for (i, c) in columns.into_iter().enumerate() {
            put(&format!("{c}2"), text(months[i]));
            put(&format!("{c}3"), Cell::Number(sales[i]));
            put(&format!("{c}4"), Cell::Number(costs[i]));
            put(&format!("{c}5"), Cell::Formula(format!("{c}3-{c}4")));
        }
        for (row, label, formula) in [
            (7, "Sum sales", "sum(B3:G3)"),
            (8, "Sum costs", "sum(B4:G4)"),
            (9, "Sum profit", "sum(B5:G5)"),
            (10, "Average", "ave(B5:G5)"),
        ] {
            put(&format!("A{row}"), text(label));
            put(&format!("B{row}"), Cell::Formula(formula.into()));
        }
        s
    }
    /// `abValue`: `None` for text and for formulas that cannot be read.
    pub fn value(&self, at: (i32, i32)) -> Option<f64> {
        self.value_at(at, 0, &mut 10_000)
    }
    fn value_at(&self, at: (i32, i32), depth: u32, budget: &mut u32) -> Option<f64> {
        match self.0.get(&at)? {
            Cell::Text(_) => None,
            Cell::Number(n) => Some(*n),
            Cell::Formula(f) => self.evaluate(f, depth, budget),
        }
    }
    /// `abEval`. The depth limit is the original's; `budget` stops formulas that
    /// refer to each other many times over.
    fn evaluate(&self, formula: &str, depth: u32, budget: &mut u32) -> Option<f64> {
        if depth > 19 || *budget == 0 {
            return None;
        }
        *budget -= 1;
        let text: Vec<char> = formula
            .to_uppercase()
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        let mut p = Parser {
            sheet: self,
            text: &text,
            at: 0,
            depth,
            nesting: 0,
            budget,
        };
        let v = p.expression()?;
        (p.at == text.len()).then_some(v)
    }
}

struct Parser<'a> {
    sheet: &'a Sheet,
    text: &'a [char],
    at: usize,
    depth: u32,
    nesting: u32,
    budget: &'a mut u32,
}
impl Parser<'_> {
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
    fn expression(&mut self) -> Option<f64> {
        let mut v = self.term()?;
        loop {
            if self.take('+') {
                v += self.term()?;
            } else if self.take('-') {
                v -= self.term()?;
            } else {
                return Some(v);
            }
        }
    }
    fn term(&mut self) -> Option<f64> {
        let mut v = self.primary()?;
        loop {
            if self.take('*') {
                v *= self.primary()?;
            } else if self.take('/') {
                let d = self.primary()?;
                v = if d == 0.0 { f64::NAN } else { v / d };
            } else {
                return Some(v);
            }
        }
    }
    fn reference(&mut self) -> Option<(i32, i32)> {
        let mut name = self.run(char::is_ascii_alphabetic);
        name += &self.run(char::is_ascii_digit);
        parse_ref(&name)
    }
    fn primary(&mut self) -> Option<f64> {
        self.nesting += 1;
        if self.nesting > 64 {
            return None;
        }
        let v = if self.take('(') {
            let v = self.expression()?;
            self.take(')').then_some(v)
        } else if self.take('-') {
            self.primary().map(|v| -v)
        } else if self
            .text
            .get(self.at)
            .is_some_and(|c| c.is_ascii_digit() || *c == '.')
        {
            self.run(|c| c.is_ascii_digit() || *c == '.').parse().ok()
        } else {
            let start = self.at;
            let word = self.run(char::is_ascii_alphabetic);
            if ["SUM", "AVE", "MAX", "MIN", "COUNT"].contains(&word.as_str()) && self.take('(') {
                self.function(&word)
            } else {
                self.at = start;
                let at = self.reference()?;
                // Empty and text cells count as nothing.
                Some(
                    self.sheet
                        .value_at(at, self.depth + 1, self.budget)
                        .unwrap_or(0.0),
                )
            }
        };
        self.nesting -= 1;
        v
    }
    /// The rest of "SUM(B3:G3)".
    fn function(&mut self, name: &str) -> Option<f64> {
        let a = self.reference()?;
        let b = if self.take(':') { self.reference()? } else { a };
        if !self.take(')') {
            return None;
        }
        let (columns, rows) = (a.0.min(b.0)..=a.0.max(b.0), a.1.min(b.1)..=a.1.max(b.1));
        let mut values = Vec::new();
        for (&at, _) in self.sheet.0.iter() {
            if columns.contains(&at.0) && rows.contains(&at.1) {
                values.extend(self.sheet.value_at(at, self.depth + 1, self.budget));
            }
        }
        let sum: f64 = values.iter().sum();
        // GUESS: functions of no values are 0.
        Some(match name {
            "SUM" => sum,
            "COUNT" => values.len() as f64,
            "AVE" if values.is_empty() => 0.0,
            "AVE" => sum / values.len() as f64,
            "MAX" => values.into_iter().reduce(f64::max).unwrap_or(0.0),
            _ => values.into_iter().reduce(f64::min).unwrap_or(0.0),
        })
    }
}

/// `abColName`: A...Z, then AA...
pub fn column_name(column: i32) -> String {
    let letter = |n: i32| char::from(b'A' + (n % 26) as u8);
    if column < 26 {
        letter(column).to_string()
    } else {
        format!("{}{}", letter(column / 26 - 1), letter(column))
    }
}

/// `abParseRef`: "B12" to (1, 12).
pub fn parse_ref(name: &str) -> Option<(i32, i32)> {
    let name: String = name.chars().filter(|c| !c.is_whitespace()).collect();
    let name = name.to_ascii_uppercase();
    let letters = name.chars().take_while(char::is_ascii_uppercase).count();
    if !(1..=2).contains(&letters) {
        return None;
    }
    let (letters, digits) = name.split_at(letters);
    let column = letters.bytes().fold(0, |n, b| n * 26 + i32::from(b - b'@')) - 1;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let row = digits.parse().ok()?;
    (column < COLUMNS && (1..=LAST_ROW).contains(&row)).then_some((column, row))
}

/// `abFormat` (0x1001253c0).
pub fn format(value: Option<f64>) -> String {
    match value {
        None => String::new(),
        Some(v) if !v.is_finite() => "ERROR".into(),
        Some(v) if v == v.round() && v.abs() < 1e9 => format!("{}", v as i64),
        Some(v) => format!("{v:.2}"),
    }
}

/// `AbacusState`.
pub struct Abacus {
    ui: Ui,
    pub cells: Sheet,
    pub column: i32,
    pub row: i32,
    left: i32,
    top: i32,
}
impl Default for Abacus {
    fn default() -> Self {
        Self {
            ui: Ui::default(),
            cells: Sheet::default(),
            column: 0,
            row: 1,
            left: 0,
            top: 1,
        }
    }
}

impl Abacus {
    /// `abacusMove` (0x100131db0): 8 columns and 15 rows are in view.
    fn go(&mut self, columns: i32, rows: i32) {
        self.column = (self.column + columns).clamp(0, COLUMNS - 1);
        self.row = (self.row + rows).clamp(1, LAST_ROW);
        self.left = self.left.min(self.column).max(self.column - 7);
        self.top = self.top.min(self.row).max(self.row - 14);
    }
    fn name(&self) -> String {
        format!("{}{}", column_name(self.column), self.row)
    }
    fn reset_view(&mut self) {
        (self.column, self.row, self.left, self.top) = (0, 1, 0, 1);
    }
    fn set(&mut self, cell: Option<Cell>) {
        let at = (self.column, self.row);
        match cell {
            // GUESS: a bound on the number of cells typed in.
            Some(c) if self.cells.0.len() < 4096 => {
                self.cells.0.insert(at, c);
            }
            _ => {
                self.cells.0.remove(&at);
            }
        }
    }
    fn answer(&mut self, ask: Ask, input: &str) -> Effect {
        match ask {
            Ask::Load => return Effect::Load(psion::file_name(input, "_aba")),
            Ask::Save => return Effect::Save(psion::file_name(input, "_aba")),
            Ask::Goto => match parse_ref(input) {
                Some((c, r)) => self.go(c - self.column, r - self.row),
                None => self.ui.message = "Invalid cell reference".into(),
            },
            _ => {}
        }
        Effect::None
    }
    fn command(&mut self, c: char) -> Effect {
        match c.to_ascii_uppercase() {
            'Z' => {
                self.ui.mode = Mode::Confirm(false);
                self.ui.message = "Zap: ENTER clears the grid, ESC cancels".into();
            }
            'Q' => {
                self.ui.mode = Mode::Confirm(true);
                self.ui.message = "Quit: ENTER leaves Abacus, ESC stays".into();
            }
            'L' => self.ui.ask(Ask::Load, "file> ", "accounts_aba"),
            'S' => {
                let file = match self.ui.file.as_str() {
                    "" => "sheet_aba".to_owned(),
                    f => f.to_owned(),
                };
                self.ui.ask(Ask::Save, "file> ", file);
            }
            'P' => self.ui.message = "Print: the printer is not responding".into(),
            'H' => return Effect::Help,
            _ => self.ui.message = "Not available in this version".into(),
        }
        Effect::None
    }
    fn idle_key(&mut self, key: QlKey) -> Effect {
        self.ui.message.clear();
        match key {
            QlKey::Code(UP) => self.go(0, -1),
            QlKey::Code(DOWN) => self.go(0, 1),
            QlKey::Code(LEFT) => self.go(-1, 0),
            QlKey::Code(RIGHT | TAB) => self.go(1, 0),
            QlKey::Code(F1) => return Effect::Help,
            QlKey::Code(F4) => self.ui.message = "Not available in this version".into(),
            QlKey::Code(F5) => self.ui.ask(Ask::Goto, "goto> ", "A1"),
            QlKey::Code(code) => {
                self.ui.function_key(code);
            }
            QlKey::Char('"') => self.ui.entry("text> \"", ""),
            QlKey::Char(c) if c > ' ' && c <= '\u{7f}' => {
                let value = c.is_ascii_digit() || matches!(c, '.' | '-' | '+') || c < '+';
                let prompt = if value { "value> " } else { "formula> " };
                self.ui.entry(prompt, c);
            }
            QlKey::Char(_) => {}
        }
        Effect::None
    }
}

impl Program for Abacus {
    const HELP: &'static [&'static str] = &[
        "QL ABACUS HELP",
        "cursor keys move the cursor, F5 goes to a cell",
        "type a number, or a formula like B3-B4 or sum(B3:G3)",
        "type \" first to enter text",
        "F3 then a letter: Load, Save, Zap clears, Quit",
        "press any key to continue",
    ];
    fn ui(&mut self) -> &mut Ui {
        &mut self.ui
    }
    fn key(&mut self, key: QlKey) -> Effect {
        match self.ui.mode {
            Mode::Entry(prompt) => {
                if let Some(text) = self.ui.entry_key(key, prompt) {
                    self.set(if text.is_empty() {
                        None
                    } else if prompt.starts_with("text") {
                        Some(Cell::Text(text))
                    } else {
                        Some(
                            text.parse()
                                .map_or_else(|_| Cell::Formula(text), Cell::Number),
                        )
                    });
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
                    self.cells = Sheet::default();
                    self.reset_view();
                    self.ui.file.clear();
                }
            }
            Mode::Command | Mode::Change => {
                // Any key leaves the command menu.
                self.ui.idle();
                self.ui.message.clear();
                match key {
                    QlKey::Char(c) => return self.command(c),
                    k if psion::is_help(k) => return Effect::Help,
                    _ => {}
                }
            }
            Mode::Idle => return self.idle_key(key),
        }
        Effect::None
    }
    fn load(&mut self, content: &Content) -> bool {
        let Content::Sheet(sheet) = content else {
            return false;
        };
        self.cells = sheet.clone();
        self.reset_view();
        true
    }
    fn document(&self) -> Content {
        Content::Sheet(self.cells.clone())
    }
    fn render(&mut self, c: &mut Canvas) {
        c.clear();
        if self.ui.show_control {
            if self.ui.mode == Mode::Command {
                psion::control(c, Menu::List("COMMANDS", &COMMANDS));
            } else {
                let entry = match self.ui.mode {
                    Mode::Entry(p) if p.starts_with("text") => 2,
                    Mode::Entry(_) => 1,
                    _ => 0,
                };
                psion::control(
                    c,
                    Menu::Columns(&[
                        ("MOVE", "cursor keys", "F5 goto cell", entry == 0),
                        (
                            "DATA or FORMULA",
                            "type a number",
                            "or a formula",
                            entry == 1,
                        ),
                        ("TEXT", "type \" then", "the text", entry == 2),
                    ]),
                );
            }
        }
        for i in 0..8 {
            let name = column_name(self.left + i);
            c.text(&name, 54 + 60 * i - 3 * name.len() as i32, 44, 4);
        }
        for i in 0..15 {
            let row = (self.top + i).to_string();
            c.text(&row, 18 - 6 * row.len() as i32, 54 + 10 * i, 4);
        }
        c.fill(
            24 + 60 * (self.column - self.left),
            54 + 10 * (self.row - self.top),
            60,
            10,
            2,
        );
        for i in 0..8 {
            for j in 0..15 {
                let at = (self.left + i, self.top + j);
                let y = 54 + 10 * j;
                match self.cells.0.get(&at) {
                    None => {}
                    Some(Cell::Text(t)) => {
                        let t: String = t.chars().take(10).collect();
                        c.text(&t, 25 + 60 * i, y, 7);
                    }
                    Some(_) => {
                        let v: String = format(self.cells.value(at)).chars().take(9).collect();
                        c.text(&v, 81 + 60 * i - 6 * v.len() as i32, y, 7);
                    }
                }
            }
        }
        let at = (self.column, self.row);
        let (kind, shown) = match self.cells.0.get(&at) {
            None => ("empty", String::new()),
            Some(Cell::Text(t)) => ("text", format!("\"{t}")),
            Some(Cell::Number(n)) => ("numeric", format(Some(*n))),
            Some(Cell::Formula(f)) => {
                ("formula", format!("{f} = {}", format(self.cells.value(at))))
            }
        };
        let (mut last_column, mut last_row) = (0, 1);
        for &(column, row) in self.cells.0.keys() {
            last_column = last_column.max(column);
            last_row = last_row.max(row);
        }
        let count = self.cells.0.len();
        let memory = if count < 188 { 86 - count / 4 } else { 40 };
        psion::status(
            c,
            &format!("{}  {shown}", self.name()),
            &format!(
                "{kind:<12}used to {}{last_row}     memory left {memory}%     {}",
                column_name(last_column),
                self.ui.file
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accounts_add_up() {
        let s = Sheet::accounts();
        let value = |n| s.value(parse_ref(n).unwrap());
        assert_eq!(value("B5"), Some(1100.0));
        assert_eq!(value("B7"), Some(30250.0));
        assert_eq!(value("B9"), Some(9300.0));
        assert_eq!(format(value("B10")), "1550");
        assert_eq!(value("A1"), None);
    }

    #[test]
    fn references_and_errors() {
        assert_eq!(parse_ref(" b12 "), Some((1, 12)));
        assert_eq!(parse_ref("BL255"), Some((63, 255)));
        assert_eq!(parse_ref("BM1"), None);
        assert_eq!(column_name(26), "AA");
        let mut s = Sheet::default();
        s.0.insert((0, 1), Cell::Formula("A1+A1+1".into()));
        s.0.insert((1, 1), Cell::Formula("1/0".into()));
        s.0.insert((2, 1), Cell::Formula("1+".into()));
        assert!(s.value((0, 1)).is_some());
        assert_eq!(format(s.value((1, 1))), "ERROR");
        assert_eq!(s.value((2, 1)), None);
    }
}
