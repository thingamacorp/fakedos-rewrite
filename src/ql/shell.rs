//! SuperBASIC's console: power on, the line editor, the program and its
//! statements (`QLSession.run` 0x100073e30 and what it calls).

use super::basic::{self, format, Expr, Tok, Value, BAD_LINE};
use super::canvas::{mode4, Window};
use super::cart::{App, Cart, Content, File};
use super::{psion, random, QlExit, QlKey, QlSound, Run, Signal, Sys};
use super::{BACKSPACE, CTRL_C, ENTER, ESCAPE, F1, F2, UP};
use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const CONSOLE: usize = 0;
const OUTPUT: usize = 1;
const LISTING: usize = 2;

/// The three windows of startSuperBasic (0x10007445e).
pub(super) fn windows() -> [Window; 3] {
    [
        Window::new(0, 206, 512, 50, 0, 4, 0, 0),
        Window::new(256, 0, 256, 202, 2, 7, 1, 7),
        Window::new(0, 0, 256, 202, 7, 2, 1, 7),
    ]
}

pub(super) fn start_super_basic(sys: &Sys) {
    let mut io = sys.io();
    let io = &mut *io;
    io.canvas.clear();
    io.cursor = None;
    for w in &mut io.windows {
        w.draw_border(&mut io.canvas);
        w.cls(&mut io.canvas);
    }
}

struct Statement {
    line: u16,
    tokens: Vec<Tok>,
}

struct For {
    name: String,
    end: f64,
    step: f64,
    resume: usize,
    line: u16,
    /// The short form, closed by the end of its line.
    inline: bool,
}

struct Repeat {
    name: String,
    resume: usize,
}

enum Flow {
    Next,
    Jump(usize),
    /// Statements to run in place of the rest of an IF.
    Branch(Vec<Vec<Tok>>),
}

struct Shell {
    sys: Sys,
    cart: Cart,
    program: BTreeMap<u16, String>,
    vars: HashMap<String, Value>,
    loops: Vec<For>,
    repeats: Vec<Repeat>,
    /// The line of the direct command `RUN`, `LRUN` or `GO TO` wants to start at.
    start: Option<u16>,
}

pub(super) async fn run(sys: Sys) -> QlExit {
    let mut shell = Shell {
        sys,
        cart: Cart::default(),
        program: BTreeMap::new(),
        vars: HashMap::new(),
        loops: Vec::new(),
        repeats: Vec::new(),
        start: None,
    };
    match shell.session().await {
        Err(Signal::Exit(exit)) => exit,
        // Nothing else can reach this level.
        _ => QlExit::Dos,
    }
}

/// "mdvN_name" split into drive and name; drive 1 without a prefix.
fn device(name: &str) -> (u32, String) {
    let b = name.as_bytes();
    if b.len() >= 5 && b[..3].eq_ignore_ascii_case(b"mdv") && b[3].is_ascii_digit() && b[4] == b'_'
    {
        (u32::from(b[3] - b'0'), name[5..].to_owned())
    } else {
        (1, name.to_owned())
    }
}

/// "1984 " and the host's month, day and time (UTC, as the DOS clock here).
fn date_string() -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    // Days since 1 March 0000, then the civil calendar.
    let z = secs / 86_400 + 719_468;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let t = secs % 86_400;
    std::format!(
        "1984 {} {day:02} {:02}:{:02}:{:02}",
        MONTHS[month as usize - 1],
        t / 3600,
        t / 60 % 60,
        t % 60
    )
}

fn word_is(t: Option<&Tok>, k: &str) -> bool {
    matches!(t, Some(Tok::Word(w)) if basic::keyword(w) == Some(k))
}

/// The variable name a statement starts with, if it is not a keyword.
fn variable(t: Option<&Tok>) -> Option<String> {
    match t {
        Some(Tok::Word(w)) if basic::keyword(w).is_none() => Some(w.to_lowercase()),
        _ => None,
    }
}

/// The index of the first `END <kind> <name>` from `from` on.
fn find_end(statements: &[Statement], from: usize, kind: &str, name: &str) -> Option<usize> {
    (from..statements.len()).find(|&i| {
        let t = &statements[i].tokens;
        word_is(t.first(), "END")
            && word_is(t.get(1), kind)
            && variable(t.get(2)).as_deref() == Some(name)
    })
}

impl Shell {
    async fn session(&mut self) -> Run {
        self.power_on().await?;
        loop {
            match self.sys.read_key(false, 0).await? {
                QlKey::Code(F1 | F2) => break,
                QlKey::Code(ESCAPE) => return Err(Signal::Exit(QlExit::Dos)),
                _ => {}
            }
        }
        start_super_basic(&self.sys);
        self.sys.whirr(1500).await?;
        let mut last = String::new();
        loop {
            let line = self.edit_line(&last).await?;
            if !line.trim().is_empty() {
                last = line.clone();
            }
            self.enter_line(&line).await?;
        }
    }

    /// 0x1000740f0.
    async fn power_on(&mut self) -> Run {
        self.sys.garbage(false);
        self.sys.pause(900).await?;
        let mut io = self.sys.io();
        io.canvas.clear();
        io.canvas.text("F1 ... monitor", 214, 190, 7);
        io.canvas.text("F2 ... TV", 214, 202, 7);
        io.canvas.text("© 1983 Sinclair Research Ltd", 172, 230, 7);
        Ok(())
    }

    fn print(&self, window: usize, text: &str) {
        let mut io = self.sys.io();
        let io = &mut *io;
        io.windows[window].print(&mut io.canvas, text);
    }
    fn newline(&self, window: usize) {
        self.print(window, "\n");
    }
    fn report(&self, message: &str) {
        self.print(CONSOLE, message);
        self.newline(CONSOLE);
    }
    fn show_cursor(&self, visible: bool) {
        let mut io = self.sys.io();
        let w = &io.windows[CONSOLE];
        let (x, y, width, height) = w.cursor_rect();
        let ink = w.ink;
        io.cursor = visible.then_some((x, y, width, height, ink));
    }
    fn rub_out(&self) {
        let mut io = self.sys.io();
        let io = &mut *io;
        io.windows[CONSOLE].backspace(&mut io.canvas);
    }

    /// 0x1000748d0. Cursor up on an empty line recalls the last one.
    async fn edit_line(&mut self, last: &str) -> Run<String> {
        let mut line = String::new();
        loop {
            self.show_cursor(true);
            let key = self.sys.read_key(true, line.chars().count()).await?;
            match key {
                QlKey::Char(c) if (' '..='\u{7f}').contains(&c) => {
                    line.push(c);
                    self.print(CONSOLE, c.encode_utf8(&mut [0; 4]));
                }
                QlKey::Code(ESCAPE) => return Err(Signal::Exit(QlExit::Dos)),
                QlKey::Code(ENTER) => {
                    self.show_cursor(false);
                    self.newline(CONSOLE);
                    return Ok(line);
                }
                QlKey::Code(BACKSPACE) if line.pop().is_some() => self.rub_out(),
                QlKey::Code(UP) if line.is_empty() && !last.is_empty() => {
                    line = last.to_owned();
                    self.print(CONSOLE, last);
                }
                _ => {}
            }
        }
    }

    /// 0x100074ee0: a numbered line edits the program, anything else runs.
    async fn enter_line(&mut self, line: &str) -> Run {
        let line = line.trim();
        if line.is_empty() {
            return Ok(());
        }
        let digits: String = line.chars().take_while(char::is_ascii_digit).collect();
        if digits.is_empty() {
            return self.run_direct(line).await;
        }
        let rest = line[digits.len()..].trim();
        match digits.parse::<u16>() {
            Ok(n @ 1..=32767) => {
                if rest.is_empty() {
                    self.program.remove(&n);
                } else if basic::syntax_ok(rest) {
                    self.program.insert(n, basic::normalize(rest));
                } else {
                    self.report(BAD_LINE);
                }
            }
            _ => self.report(BAD_LINE),
        }
        Ok(())
    }

    async fn run_direct(&mut self, line: &str) -> Run {
        let Ok(tokens) = basic::tokenize(line) else {
            self.report(BAD_LINE);
            return Ok(());
        };
        let statements: Vec<Statement> = basic::split(tokens)
            .into_iter()
            .map(|tokens| Statement { line: 0, tokens })
            .collect();
        let mut result = self.run_statements(statements, 0, false).await;
        // RUN and its relatives leave the direct line for the program.
        while result.is_ok() {
            let Some(from) = self.start.take() else {
                break;
            };
            result = self.run_program(from).await;
        }
        self.loops.retain(|l| l.line != 0);
        match result {
            Err(Signal::Error(message)) => self.report(&message),
            Err(Signal::Exit(exit)) => return Err(Signal::Exit(exit)),
            _ => {}
        }
        Ok(())
    }

    /// The whole program, entered at the first line from `from` on.
    async fn run_program(&mut self, from: u16) -> Run {
        if from == 0 {
            self.vars.clear();
        }
        self.loops.clear();
        self.repeats.clear();
        let mut statements = Vec::new();
        for (&line, text) in &self.program {
            let Ok(tokens) = basic::tokenize(text) else {
                return Err(Signal::Error(std::format!("At line {line} {BAD_LINE}")));
            };
            statements.extend(
                basic::split(tokens)
                    .into_iter()
                    .map(|tokens| Statement { line, tokens }),
            );
        }
        let first = statements.iter().position(|s| s.line >= from);
        let first = first.unwrap_or(statements.len());
        self.run_statements(statements, first, true).await
    }

    /// Escape or Ctrl+C breaks a program; other keys wait for the next line.
    fn check_break(&self) -> Run {
        self.sys.check_takeover()?;
        if self.sys.ghosting() {
            return Ok(());
        }
        let mut io = self.sys.io();
        let is_break = |k: &QlKey| matches!(k, QlKey::Code(ESCAPE | CTRL_C));
        if io.keys.iter().any(is_break) {
            io.keys.retain(|k| !is_break(k));
            return Err(Signal::Stop);
        }
        Ok(())
    }

    async fn run_statements(
        &mut self,
        statements: Vec<Statement>,
        first: usize,
        running: bool,
    ) -> Run {
        let mut at = first;
        let mut steps = 0u32;
        while at < statements.len() {
            self.check_break()?;
            steps += 1;
            // Let the screen be shown while a program spins.
            if steps % 500 == 0 {
                self.sys.frame().await;
            }
            let line = statements[at].line;
            let mut queue = vec![statements[at].tokens.clone()];
            let mut jumped = false;
            let mut next = at + 1;
            while let Some(tokens) = queue.pop() {
                let flow = self
                    .statement(&tokens, &statements, at, running)
                    .await
                    .map_err(|e| match e {
                        Signal::Error(m) if running && !m.starts_with("At line") => {
                            Signal::Error(std::format!("At line {line} {m}"))
                        }
                        e => e,
                    })?;
                match flow {
                    Flow::Next => {}
                    Flow::Jump(to) => {
                        next = to;
                        jumped = true;
                        break;
                    }
                    Flow::Branch(branch) => queue.extend(branch.into_iter().rev()),
                }
                if self.start.is_some() {
                    return Ok(());
                }
            }
            // The end of a line closes its short FOR loops.
            while !jumped && statements.get(next).map(|s| s.line) != Some(line) {
                let Some(l) = self.loops.last().filter(|l| l.inline && l.line == line) else {
                    break;
                };
                let name = l.name.clone();
                if let Some(to) = self.next_loop(&name)? {
                    self.check_break()?;
                    steps += 1;
                    if steps % 500 == 0 {
                        self.sys.frame().await;
                    }
                    next = to;
                    break;
                }
            }
            at = next;
        }
        Ok(())
    }

    /// `nextLoop`: the resume point while the loop goes on.
    fn next_loop(&mut self, name: &str) -> Run<Option<usize>> {
        let i = self
            .loops
            .iter()
            .rposition(|l| l.name == name)
            .ok_or(BAD_LINE)?;
        self.loops.truncate(i + 1);
        let value = match self.vars.get(name) {
            Some(Value::Num(n)) => *n,
            _ => 0.0,
        } + self.loops[i].step;
        let l = &self.loops[i];
        if (l.step >= 0.0 && value <= l.end) || (l.step < 0.0 && value >= l.end) {
            let resume = l.resume;
            self.vars.insert(name.to_owned(), Value::Num(value));
            Ok(Some(resume))
        } else {
            self.loops.pop();
            Ok(None)
        }
    }

    fn assign(&mut self, tokens: &[Tok]) -> Run {
        let name = variable(tokens.first()).ok_or(BAD_LINE)?;
        if tokens.get(1) != Some(&Tok::Sym("=")) {
            return Err(BAD_LINE.into());
        }
        let mut at = 2;
        let value = self.expression(tokens, &mut at)?;
        if at != tokens.len() {
            return Err(BAD_LINE.into());
        }
        let value = if name.ends_with('$') {
            Value::Str(match value {
                Value::Num(n) => format(n),
                Value::Str(s) => s,
            })
        } else {
            Value::Num(match value {
                Value::Num(n) => n,
                Value::Str(s) => s.trim().parse().map_err(|_| basic::BAD_EXPR)?,
            })
        };
        // GUESS: a bound, so that a runaway program cannot use up memory.
        if self.vars.len() < 10_000 {
            self.vars.insert(name, value);
        }
        Ok(())
    }

    fn expression(&mut self, tokens: &[Tok], at: &mut usize) -> Run<Value> {
        let mut rng = || random(u64::MAX);
        let mut e = Expr {
            tokens,
            at: *at,
            vars: &self.vars,
            random: &mut rng,
            date: date_string(),
        };
        let value = e.value()?;
        *at = e.at;
        Ok(value)
    }
    fn number(&mut self, tokens: &[Tok], at: &mut usize) -> Run<f64> {
        match self.expression(tokens, at)? {
            Value::Num(n) => Ok(n),
            Value::Str(s) => Ok(s.trim().parse().map_err(|_| basic::BAD_EXPR)?),
        }
    }
    fn comma(tokens: &[Tok], at: &mut usize) -> Run {
        if tokens.get(*at) != Some(&Tok::Sym(",")) {
            return Err(BAD_LINE.into());
        }
        *at += 1;
        Ok(())
    }
    /// `count` expressions separated by commas.
    fn numbers(&mut self, tokens: &[Tok], at: &mut usize, count: usize) -> Run<Vec<f64>> {
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            if i > 0 {
                Self::comma(tokens, at)?;
            }
            out.push(self.number(tokens, at)?);
        }
        Ok(out)
    }
    /// An optional "#n," before a statement's arguments.
    fn channel(&mut self, tokens: &[Tok], at: &mut usize, default: usize) -> Run<usize> {
        if tokens.get(*at) != Some(&Tok::Sym("#")) {
            return Ok(default);
        }
        *at += 1;
        let n = self.number(tokens, at)?;
        if matches!(tokens.get(*at), Some(Tok::Sym("," | ";"))) {
            *at += 1;
        }
        if !(0.0..3.0).contains(&n) {
            return Err("channel not open".into());
        }
        Ok(n as usize)
    }

    fn print_statement(&mut self, tokens: &[Tok]) -> Run {
        let mut at = 1;
        let w = self.channel(tokens, &mut at, OUTPUT)?;
        let mut open = false;
        while at < tokens.len() {
            open = true;
            match tokens[at] {
                Tok::Sym(";") => at += 1,
                Tok::Sym(",") => {
                    at += 1;
                    let (col, cols) = {
                        let io = self.sys.io();
                        (io.windows[w].col, io.windows[w].cols())
                    };
                    let to = (col / 8 + 1) * 8;
                    if to >= cols {
                        self.newline(w);
                    } else {
                        self.print(w, &" ".repeat((to - col) as usize));
                    }
                }
                Tok::Sym("\\") => {
                    at += 1;
                    self.newline(w);
                }
                Tok::Sym("!") => {
                    at += 1;
                    if self.sys.io().windows[w].col > 0 {
                        self.print(w, " ");
                    }
                }
                _ => {
                    let text = match self.expression(tokens, &mut at)? {
                        Value::Num(n) => format(n),
                        Value::Str(s) => s,
                    };
                    self.print(w, &text);
                    open = false;
                }
            }
        }
        if !open {
            self.newline(w);
        }
        Ok(())
    }

    /// Run `f` on a window and the canvas.
    fn draw(&self, window: usize, f: impl FnOnce(&mut Window, &mut super::canvas::Canvas)) {
        let mut io = self.sys.io();
        let io = &mut *io;
        f(&mut io.windows[window], &mut io.canvas);
    }

    async fn statement(
        &mut self,
        tokens: &[Tok],
        statements: &[Statement],
        here: usize,
        running: bool,
    ) -> Run<Flow> {
        let Some(Tok::Word(word)) = tokens.first() else {
            return Err(BAD_LINE.into());
        };
        let Some(key) = basic::keyword(word) else {
            if tokens.get(1) == Some(&Tok::Sym("=")) {
                self.assign(tokens)?;
                return Ok(Flow::Next);
            }
            return Err("bad name".into());
        };
        let mut at = 1;
        let next = here + 1;
        match key {
            "REMark" | "THEN" => {}
            "PRINT" => self.print_statement(tokens)?,
            "CLS" => {
                let w = self.channel(tokens, &mut at, OUTPUT)?;
                self.draw(w, |w, c| w.cls(c));
            }
            "PAPER" | "INK" | "FILL" => {
                let w = self.channel(tokens, &mut at, OUTPUT)?;
                let n = self.number(tokens, &mut at)?.trunc();
                self.draw(w, |w, _| match key {
                    "PAPER" => w.paper = mode4(n as i64),
                    "INK" => w.ink = mode4(n as i64),
                    _ => w.fill = n != 0.0,
                });
            }
            "AT" => {
                let w = self.channel(tokens, &mut at, OUTPUT)?;
                let v = self.numbers(tokens, &mut at, 2)?;
                self.draw(w, |w, _| w.at(v[0], v[1]));
            }
            "CIRCLE" => {
                let w = self.channel(tokens, &mut at, OUTPUT)?;
                let v = self.numbers(tokens, &mut at, 3)?;
                self.draw(w, |w, c| w.circle(c, v[0], v[1], v[2]));
                self.sys.pause(45).await?;
            }
            "POINT" => {
                let w = self.channel(tokens, &mut at, OUTPUT)?;
                let v = self.numbers(tokens, &mut at, 2)?;
                self.draw(w, |w, c| w.point(c, v[0], v[1]));
            }
            "LINE" => {
                let w = self.channel(tokens, &mut at, OUTPUT)?;
                let mut from = if word_is(tokens.get(at), "TO") {
                    self.sys.io().windows[w].graphics_cursor()
                } else {
                    let v = self.numbers(tokens, &mut at, 2)?;
                    (v[0], v[1])
                };
                if !word_is(tokens.get(at), "TO") {
                    self.draw(w, |w, c| w.point(c, from.0, from.1));
                }
                while word_is(tokens.get(at), "TO") {
                    at += 1;
                    let v = self.numbers(tokens, &mut at, 2)?;
                    let to = (v[0], v[1]);
                    self.draw(w, |w, c| w.line(c, from, to));
                    from = to;
                    self.sys.pause(15).await?;
                }
            }
            "PAUSE" => {
                let n = if at < tokens.len() {
                    self.number(tokens, &mut at)?
                } else {
                    0.0
                };
                self.pause_statement(n).await?;
            }
            "BEEP" => {
                if at == tokens.len() {
                    self.sys.sound(QlSound::Stop);
                } else {
                    let v = self.numbers(tokens, &mut at, 2)?;
                    while at < tokens.len() {
                        Self::comma(tokens, &mut at)?;
                        self.number(tokens, &mut at)?;
                    }
                    // Duration is in units of 72 µs; 0 is until the next BEEP.
                    let ms = if v[0] <= 0.0 {
                        3000.0
                    } else {
                        (v[0] * 0.072).clamp(20.0, 3000.0)
                    };
                    let hz = 11447.0 / (v[1] + 10.6);
                    if hz.is_finite() && hz > 0.0 {
                        self.sys.sound(QlSound::Tone(hz as f32, ms as u64));
                    }
                }
            }
            "STOP" => return Err(Signal::Stop),
            "FOR" => return self.for_statement(tokens, statements, here),
            "END" => {
                if word_is(tokens.get(1), "FOR") {
                    let name = variable(tokens.get(2)).ok_or(BAD_LINE)?;
                    if let Some(to) = self.next_loop(&name)? {
                        return Ok(Flow::Jump(to));
                    }
                } else if word_is(tokens.get(1), "REPeat") {
                    let name = variable(tokens.get(2)).ok_or(BAD_LINE)?;
                    let r = self.repeats.iter().rev().find(|r| r.name == name);
                    return Ok(Flow::Jump(r.ok_or(BAD_LINE)?.resume));
                } else if !word_is(tokens.get(1), "IF") {
                    return Err(BAD_LINE.into());
                }
            }
            "NEXT" => {
                let name = variable(tokens.get(1)).ok_or(BAD_LINE)?;
                if self.loops.iter().any(|l| l.name == name) {
                    if let Some(to) = self.next_loop(&name)? {
                        return Ok(Flow::Jump(to));
                    }
                } else {
                    let r = self.repeats.iter().rev().find(|r| r.name == name);
                    return Ok(Flow::Jump(r.ok_or(BAD_LINE)?.resume));
                }
            }
            "REPeat" => {
                let name = variable(tokens.get(1)).ok_or(BAD_LINE)?;
                self.repeats.retain(|r| r.name != name);
                self.repeats.push(Repeat { name, resume: next });
            }
            "EXIT" => return self.exit_statement(tokens, statements, here, running).await,
            "IF" => return self.if_statement(tokens, statements, running),
            "GO" | "GOTO" => {
                if key == "GO" {
                    if !word_is(tokens.get(at), "TO") {
                        return Err(BAD_LINE.into());
                    }
                    at += 1;
                }
                let n = self.number(tokens, &mut at)?;
                return Ok(self.go_to(n, statements, running));
            }
            "LET" => self.assign(&tokens[1..])?,
            "RUN" => {
                let from = if at < tokens.len() {
                    self.number(tokens, &mut at)? as u16
                } else {
                    0
                };
                // A program's own RUN starts again from the direct level.
                self.start = Some(from);
            }
            "LIST" => self.list(tokens)?,
            "NEW" => {
                self.program.clear();
                self.vars.clear();
                if running {
                    return Err(Signal::Stop);
                }
            }
            "CLEAR" => self.vars.clear(),
            "DIR" => self.directory(tokens).await?,
            "LOAD" | "LRUN" | "MERGE" => {
                if self.load(tokens, key).await? && running {
                    return Ok(Flow::Jump(statements.len()));
                }
            }
            "SAVE" => self.save(tokens).await?,
            "EXEC" | "EXEC_W" => {
                let name = self.file_name(tokens)?;
                let (drive, name) = device(&name);
                self.sys.whirr(if drive == 1 { 800 } else { 1200 }).await?;
                let app = match self.cart.find(&name).filter(|_| drive == 1) {
                    None => return Err("not found".into()),
                    Some(Content::Exec(app)) => *app,
                    Some(_) => return Err("bad parameter".into()),
                };
                self.exec(app).await?;
            }
            "CALL" => self.crash().await?,
            "BOOT" => {
                if at < tokens.len()
                    && !matches!(&tokens[at], Tok::Word(w) if w.eq_ignore_ascii_case("DOS"))
                {
                    self.report("only available from DOS");
                } else {
                    self.sys.io().canvas.clear();
                    self.sys.pause(400).await?;
                    return Err(Signal::Exit(QlExit::Reboot));
                }
            }
            "BORDER" | "CSIZE" | "WINDOW" | "SCALE" | "MODE" | "DEFine" | "PROCedure"
            | "RETurn" | "DELETE" | "FORMAT" | "OVER" | "UNDER" | "FLASH" | "STRIP" => {
                return Err("not implemented yet".into())
            }
            _ => return Err(BAD_LINE.into()),
        }
        Ok(Flow::Next)
    }

    /// PAUSE n: n fiftieths of a second, or an hour; any key ends it.
    async fn pause_statement(&mut self, n: f64) -> Run {
        let duration = if n > 0.0 {
            Duration::from_secs_f64((n / 50.0).min(3600.0))
        } else {
            Duration::from_secs(3600)
        };
        let until = self.sys.now() + self.sys.scaled(duration.as_millis() as u64);
        while self.sys.now() < until {
            self.sys.check_takeover()?;
            if !self.sys.ghosting() && self.sys.io().keys.pop_front().is_some() {
                break;
            }
            // The ghost cannot end an endless pause.
            if self.sys.ghosting() && n <= 0.0 {
                break;
            }
            self.sys.frame().await;
        }
        Ok(())
    }

    fn for_statement(
        &mut self,
        tokens: &[Tok],
        statements: &[Statement],
        here: usize,
    ) -> Run<Flow> {
        let name = variable(tokens.get(1)).ok_or(BAD_LINE)?;
        if tokens.get(2) != Some(&Tok::Sym("=")) {
            return Err(BAD_LINE.into());
        }
        let mut at = 3;
        let from = self.number(tokens, &mut at)?;
        if !word_is(tokens.get(at), "TO") {
            return Err(BAD_LINE.into());
        }
        at += 1;
        let end = self.number(tokens, &mut at)?;
        let mut step = 1.0;
        if word_is(tokens.get(at), "STEP") {
            at += 1;
            step = self.number(tokens, &mut at)?;
        }
        self.vars.insert(name.clone(), Value::Num(from));
        let closing = find_end(statements, here + 1, "FOR", &name);
        self.loops.retain(|l| l.name != name);
        let line = statements[here].line;
        if (step >= 0.0 && from > end) || (step < 0.0 && from < end) {
            return Ok(Flow::Jump(match closing {
                Some(i) => i + 1,
                None => statements[here..]
                    .iter()
                    .position(|s| s.line != line)
                    .map_or(statements.len(), |n| here + n),
            }));
        }
        self.loops.push(For {
            name,
            end,
            step,
            resume: here + 1,
            line,
            inline: closing.is_none(),
        });
        Ok(Flow::Next)
    }

    async fn exit_statement(
        &mut self,
        tokens: &[Tok],
        statements: &[Statement],
        here: usize,
        running: bool,
    ) -> Run<Flow> {
        let Some(name) = variable(tokens.get(1)) else {
            if running || tokens.len() > 1 {
                return Err(BAD_LINE.into());
            }
            self.password().await?;
            return Ok(Flow::Next);
        };
        let line = statements[here].line;
        let kind = if let Some(i) = self.loops.iter().rposition(|l| l.name == name) {
            self.loops.truncate(i);
            "FOR"
        } else if let Some(i) = self.repeats.iter().rposition(|r| r.name == name) {
            self.repeats.truncate(i);
            "REPeat"
        } else if running {
            return Err(BAD_LINE.into());
        } else {
            return Ok(Flow::Next);
        };
        Ok(Flow::Jump(
            match find_end(statements, here + 1, kind, &name) {
                Some(i) => i + 1,
                None => statements[here..]
                    .iter()
                    .position(|s| s.line != line)
                    .map_or(statements.len(), |n| here + n),
            },
        ))
    }

    fn go_to(&mut self, n: f64, statements: &[Statement], running: bool) -> Flow {
        let n = n.clamp(0.0, 32767.0) as u16;
        if !running {
            self.start = Some(n.max(1));
            return Flow::Next;
        }
        Flow::Jump(
            statements
                .iter()
                .position(|s| s.line >= n)
                .unwrap_or(statements.len()),
        )
    }

    fn if_statement(
        &mut self,
        tokens: &[Tok],
        statements: &[Statement],
        running: bool,
    ) -> Run<Flow> {
        let mut at = 1;
        let condition = self.number(tokens, &mut at)? != 0.0;
        if word_is(tokens.get(at), "THEN") || tokens.get(at) == Some(&Tok::Sym(":")) {
            at += 1;
        }
        let rest = &tokens[at..];
        if rest.is_empty() {
            return Err("not implemented yet".into());
        }
        let other = rest.iter().position(|t| word_is(Some(t), "ELSE"));
        let branch = match (condition, other) {
            (true, Some(i)) => &rest[..i],
            (true, None) => rest,
            (false, Some(i)) => &rest[i + 1..],
            (false, None) => return Ok(Flow::Next),
        };
        if let [Tok::Num(n)] = branch {
            return Ok(self.go_to(*n, statements, running));
        }
        // A nested IF keeps the rest of the branch.
        Ok(Flow::Branch(basic::split(branch.to_vec())))
    }

    /// LIST [n [TO [m]]] into the white window.
    fn list(&mut self, tokens: &[Tok]) -> Run {
        let mut at = 1;
        let (mut first, mut last) = (0.0, 32767.0);
        if at < tokens.len() && !word_is(tokens.get(at), "TO") {
            first = self.number(tokens, &mut at)?;
            last = first;
        }
        if word_is(tokens.get(at), "TO") {
            at += 1;
            last = if at < tokens.len() {
                self.number(tokens, &mut at)?
            } else {
                32767.0
            };
        }
        self.draw(LISTING, |w, c| w.cls(c));
        for (&n, text) in &self.program {
            if (first..=last).contains(&f64::from(n)) {
                self.print(LISTING, &std::format!("{n} {text}\n"));
            }
        }
        Ok(())
    }

    /// A name given bare or as a string.
    fn file_name(&mut self, tokens: &[Tok]) -> Run<String> {
        match tokens.get(1) {
            Some(Tok::Word(w)) => Ok(w.clone()),
            Some(Tok::Str(s)) => Ok(s.clone()),
            _ => Err("bad name".into()),
        }
    }

    async fn directory(&mut self, tokens: &[Tok]) -> Run {
        let drive = match tokens.get(1) {
            None => 1,
            Some(_) => device(&self.file_name(tokens)?).0,
        };
        self.sys.whirr(if drive == 1 { 3000 } else { 1200 }).await?;
        if drive != 1 {
            return Err("not found".into());
        }
        self.print(
            OUTPUT,
            &std::format!("FAKEDOS\n{}/221 sectors\n", self.cart.free),
        );
        for File { name, .. } in &self.cart.files {
            self.print(OUTPUT, &std::format!("{name}\n"));
        }
        Ok(())
    }

    /// LOAD, LRUN and MERGE. True if the program changed or a Psion program ran.
    async fn load(&mut self, tokens: &[Tok], key: &str) -> Run<bool> {
        let name = self.file_name(tokens)?;
        let (drive, name) = device(&name);
        self.sys.whirr(if drive == 1 { 1500 } else { 1200 }).await?;
        let content = self.cart.find(&name).filter(|_| drive == 1).cloned();
        match content.ok_or("not found")? {
            Content::Basic(lines) => {
                if key != "MERGE" {
                    self.program.clear();
                }
                for (n, text) in lines {
                    self.program.insert(n, basic::normalize(&text));
                }
                if key == "LRUN" {
                    self.vars.clear();
                    self.start = Some(0);
                }
                Ok(true)
            }
            Content::Exec(app) => {
                self.exec(app).await?;
                Ok(false)
            }
            _ => Err(BAD_LINE.into()),
        }
    }

    async fn save(&mut self, tokens: &[Tok]) -> Run {
        let name = self.file_name(tokens)?;
        let (drive, name) = device(&name);
        if drive != 1 {
            return Err("not found".into());
        }
        if name.is_empty() {
            return Err("bad name".into());
        }
        if self.cart.find(&name).is_some() {
            return Err("already exists".into());
        }
        if self.cart.free < 3 {
            return Err("drive full".into());
        }
        self.sys.whirr(1500).await?;
        let lines = self.program.iter().map(|(&n, t)| (n, t.clone())).collect();
        self.cart.save_document(&name, Content::Basic(lines));
        Ok(())
    }

    async fn exec(&mut self, app: App) -> Run {
        psion::run(&self.sys, &mut self.cart, app).await?;
        start_super_basic(&self.sys);
        Ok(())
    }

    /// CALL anything: the machine goes down.
    async fn crash(&mut self) -> Run {
        for _ in 0..5 {
            self.sys.garbage(true);
            self.sys.pause(280).await?;
        }
        self.sys.pause(1200).await?;
        Err(Signal::Exit(QlExit::Reboot))
    }

    /// `exit` (0x100078f80).
    async fn password(&mut self) -> Run {
        self.print(CONSOLE, "Password: ");
        let mut typed = String::new();
        loop {
            self.show_cursor(true);
            match self.sys.read_key(false, 0).await? {
                QlKey::Char(c) if (' '..='\u{7f}').contains(&c) => {
                    typed.push(c);
                    self.print(CONSOLE, "*");
                }
                QlKey::Code(BACKSPACE) if typed.pop().is_some() => self.rub_out(),
                QlKey::Code(ESCAPE) => return Err(Signal::Exit(QlExit::Dos)),
                QlKey::Code(ENTER) => break,
                _ => {}
            }
        }
        self.show_cursor(false);
        self.newline(CONSOLE);
        if typed == self.sys.io().options.password {
            return Err(Signal::Exit(QlExit::Quit));
        }
        self.report("wrong password");
        Ok(())
    }
}
