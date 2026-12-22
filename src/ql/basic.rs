//! SuperBASIC: tokens, lines, expressions and number formatting. Statements are
//! run by `shell.rs`.

use std::collections::HashMap;

pub const BAD_LINE: &str = "bad line";
pub const BAD_EXPR: &str = "error in expression";

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Num(f64),
    Str(String),
    Word(String),
    Sym(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Num(f64),
    Str(String),
}

const SYMBOLS: [&str; 22] = [
    "<=", ">=", "<>", "==", "+", "-", "*", "/", "^", "(", ")", ",", ";", ":", "=", "<", ">", "\\",
    "!", "#", "&", "'",
];

/// The `qlKeywords` table (0x100193990), and GOTO as one word.
const KEYWORDS: [&str; 70] = [
    "PRINT",
    "CLS",
    "PAPER",
    "INK",
    "FILL",
    "CIRCLE",
    "LINE",
    "POINT",
    "AT",
    "PAUSE",
    "BEEP",
    "REMark",
    "STOP",
    "FOR",
    "TO",
    "STEP",
    "END",
    "NEXT",
    "REPeat",
    "EXIT",
    "IF",
    "THEN",
    "ELSE",
    "GO",
    "LET",
    "RUN",
    "LIST",
    "NEW",
    "CLEAR",
    "DIR",
    "LOAD",
    "LRUN",
    "MERGE",
    "SAVE",
    "CALL",
    "EXEC",
    "EXEC_W",
    "BOOT",
    "MOD",
    "DIV",
    "AND",
    "OR",
    "NOT",
    "XOR",
    "RND",
    "INT",
    "ABS",
    "SQRT",
    "SIN",
    "COS",
    "TAN",
    "PI",
    "LEN",
    "CHR$",
    "DATE$",
    "BORDER",
    "CSIZE",
    "WINDOW",
    "MODE",
    "SCALE",
    "DEFine",
    "PROCedure",
    "RETurn",
    "DELETE",
    "FORMAT",
    "OVER",
    "UNDER",
    "FLASH",
    "STRIP",
    "GOTO",
];

/// `qlKeyword`: any case, and the mixed case keywords may be cut down to their
/// capitals.
pub fn keyword(word: &str) -> Option<&'static str> {
    let upper = word.to_ascii_uppercase();
    let table = &KEYWORDS;
    if let Some(k) = table.iter().find(|k| k.to_ascii_uppercase() == upper) {
        return Some(k);
    }
    table.iter().copied().find(|k| {
        let capitals = k.chars().take_while(|c| c.is_ascii_uppercase()).count();
        capitals < k.len()
            && k.chars().any(|c| c.is_ascii_lowercase())
            && upper.len() >= capitals
            && k.to_ascii_uppercase().starts_with(&upper)
    })
}

/// A token and the byte range it covers.
fn scan(line: &str) -> Result<Vec<(Tok, usize, usize)>, ()> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < line.len() {
        let rest = &line[at..];
        let c = rest.chars().next().ok_or(())?;
        let (token, length) = if c.is_whitespace() {
            at += c.len_utf8();
            continue;
        } else if c.is_ascii_digit() || c == '.' {
            let n = rest
                .find(|c: char| !(c.is_ascii_digit() || c == '.'))
                .unwrap_or(rest.len());
            (Tok::Num(rest[..n].parse().map_err(|_| ())?), n)
        } else if c == '"' || c == '\'' {
            let n = rest[1..].find(c).ok_or(())?;
            (Tok::Str(rest[1..1 + n].to_owned()), n + 2)
        } else if c.is_alphabetic() || c == '_' {
            let mut n = rest
                .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            if rest[n..].starts_with(['$', '%']) {
                n += 1;
            }
            let word = &rest[..n];
            if keyword(word) == Some("REMark") {
                out.push((Tok::Word(word.to_owned()), at, line.len()));
                break;
            }
            (Tok::Word(word.to_owned()), n)
        } else {
            let s = SYMBOLS.iter().find(|s| rest.starts_with(**s)).ok_or(())?;
            (Tok::Sym(s), s.len())
        };
        out.push((token, at, at + length));
        at += length;
    }
    Ok(out)
}

pub fn tokenize(line: &str) -> Result<Vec<Tok>, ()> {
    Ok(scan(line)?.into_iter().map(|t| t.0).collect())
}

/// `qlNormalize`: the line as typed, with keywords in their canonical spelling.
pub fn normalize(line: &str) -> String {
    let Ok(tokens) = scan(line) else {
        return line.to_owned();
    };
    let mut out = String::new();
    let mut done = 0;
    for (token, start, end) in tokens {
        if let Tok::Word(w) = token {
            if let Some(k) = keyword(&w) {
                out.push_str(&line[done..start]);
                out.push_str(k);
                // REMark covers the rest of the line, which is kept.
                done = if k == "REMark" { start + w.len() } else { end };
            }
        }
    }
    out.push_str(&line[done..]);
    out
}

/// `qlSyntaxOK` (0x10010f290): tokens, balanced brackets, no dangling operator.
pub fn syntax_ok(line: &str) -> bool {
    let Ok(tokens) = tokenize(line) else {
        return false;
    };
    let mut depth = 0i32;
    for t in &tokens {
        match t {
            Tok::Sym("(") => depth += 1,
            Tok::Sym(")") => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return false;
        }
    }
    let dangling = matches!(
        tokens.last(),
        Some(Tok::Sym(
            "+" | "-" | "*" | "/" | "^" | "=" | "<" | ">" | "(" | "&" | ","
        ))
    );
    depth == 0 && !tokens.is_empty() && !dangling
}

/// `qlSplit`: statements are separated by ':'; IF takes the rest of the line.
pub fn split(tokens: Vec<Tok>) -> Vec<Vec<Tok>> {
    let mut out = Vec::new();
    let mut statement: Vec<Tok> = Vec::new();
    for t in tokens {
        let conditional =
            matches!(statement.first(), Some(Tok::Word(w)) if keyword(w) == Some("IF"));
        if t == Tok::Sym(":") && !conditional {
            if !statement.is_empty() {
                out.push(std::mem::take(&mut statement));
            }
        } else {
            statement.push(t);
        }
    }
    if !statement.is_empty() {
        out.push(statement);
    }
    out
}

/// `qlFormat` (0x1001126a0): whole numbers plainly, others like "%.7g".
pub fn format(v: f64) -> String {
    if v.is_finite() && v == v.round() && v.abs() < 1e9 {
        return format!("{}", v as i64);
    }
    if !v.is_finite() {
        return format!("{v}");
    }
    let scientific = format!("{v:.6e}");
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let trim = |s: &str| -> String {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_owned()
        } else {
            s.to_owned()
        }
    };
    if (-4..7).contains(&exponent) {
        trim(&format!("{v:.*}", (6 - exponent).max(0) as usize))
    } else {
        format!("{}e{exponent:+}", trim(mantissa))
    }
}

/// Expression evaluation over a token slice.
pub struct Expr<'a> {
    pub tokens: &'a [Tok],
    pub at: usize,
    pub vars: &'a HashMap<String, Value>,
    pub random: &'a mut dyn FnMut() -> u64,
    /// The DATE$ text.
    pub date: String,
}

fn number(v: Value) -> Result<f64, &'static str> {
    match v {
        Value::Num(n) => Ok(n),
        Value::Str(s) => s.trim().parse().map_err(|_| BAD_EXPR),
    }
}
fn text(v: Value) -> String {
    match v {
        Value::Num(n) => format(n),
        Value::Str(s) => s,
    }
}
fn truth(b: bool) -> Value {
    Value::Num(f64::from(u8::from(b)))
}
type Result_ = Result<Value, &'static str>;

impl Expr<'_> {
    pub fn peek(&self) -> Option<&Tok> {
        self.tokens.get(self.at)
    }
    pub fn symbol(&mut self, s: &str) -> bool {
        let found = matches!(self.peek(), Some(Tok::Sym(x)) if *x == s);
        self.at += usize::from(found);
        found
    }
    pub fn word(&mut self, k: &str) -> bool {
        let found = matches!(self.peek(), Some(Tok::Word(w)) if keyword(w) == Some(k));
        self.at += usize::from(found);
        found
    }
    pub fn value(&mut self) -> Result_ {
        self.nested(0)
    }
    /// OR and XOR, the loosest level. `depth` stops runaway brackets.
    fn nested(&mut self, depth: u32) -> Result_ {
        if depth > 64 {
            return Err(BAD_EXPR);
        }
        let mut v = self.and(depth)?;
        loop {
            let xor = if self.word("OR") {
                false
            } else if self.word("XOR") {
                true
            } else {
                return Ok(v);
            };
            let (a, b) = (number(v)? != 0.0, number(self.and(depth)?)? != 0.0);
            v = truth(if xor { a != b } else { a || b });
        }
    }
    fn and(&mut self, depth: u32) -> Result_ {
        let mut v = self.not(depth)?;
        while self.word("AND") {
            let a = number(v)? != 0.0;
            let b = number(self.not(depth)?)? != 0.0;
            v = truth(a && b);
        }
        Ok(v)
    }
    fn not(&mut self, depth: u32) -> Result_ {
        let mut negate = 0;
        while self.word("NOT") {
            negate += 1;
        }
        let mut v = self.compare(depth)?;
        for _ in 0..negate {
            v = truth(number(v)? == 0.0);
        }
        Ok(v)
    }
    fn compare(&mut self, depth: u32) -> Result_ {
        let mut v = self.concat(depth)?;
        while let Some(&Tok::Sym(op @ ("=" | "==" | "<" | ">" | "<=" | ">=" | "<>"))) = self.peek()
        {
            self.at += 1;
            let w = self.concat(depth)?;
            let order = match (&v, &w) {
                (Value::Str(a), Value::Str(b)) if op == "==" => {
                    a.to_lowercase().cmp(&b.to_lowercase())
                }
                (Value::Str(a), Value::Str(b)) => a.cmp(b),
                _ => {
                    let (a, b) = (number(v.clone())?, number(w)?);
                    // GUESS: "==" between numbers allows rounding error.
                    if op == "==" && (a - b).abs() <= 1e-7 * a.abs().max(b.abs()) {
                        std::cmp::Ordering::Equal
                    } else {
                        a.partial_cmp(&b).ok_or(BAD_EXPR)?
                    }
                }
            };
            v = truth(match op {
                "=" | "==" => order.is_eq(),
                "<>" => order.is_ne(),
                "<" => order.is_lt(),
                ">" => order.is_gt(),
                "<=" => order.is_le(),
                _ => order.is_ge(),
            });
        }
        Ok(v)
    }
    fn concat(&mut self, depth: u32) -> Result_ {
        let mut v = self.sum(depth)?;
        while self.symbol("&") {
            v = Value::Str(text(v) + &text(self.sum(depth)?));
        }
        Ok(v)
    }
    fn sum(&mut self, depth: u32) -> Result_ {
        let mut v = self.product(depth)?;
        loop {
            let minus = if self.symbol("+") {
                false
            } else if self.symbol("-") {
                true
            } else {
                return Ok(v);
            };
            let (a, b) = (number(v)?, number(self.product(depth)?)?);
            v = Value::Num(if minus { a - b } else { a + b });
        }
    }
    fn product(&mut self, depth: u32) -> Result_ {
        let mut v = self.power(depth)?;
        loop {
            let op = if self.symbol("*") {
                '*'
            } else if self.symbol("/") {
                '/'
            } else if self.word("MOD") {
                '%'
            } else if self.word("DIV") {
                'd'
            } else {
                return Ok(v);
            };
            let (a, b) = (number(v)?, number(self.power(depth)?)?);
            if op != '*' && b == 0.0 {
                return Err("overflow");
            }
            v = Value::Num(match op {
                '*' => a * b,
                '/' => a / b,
                '%' => a % b,
                _ => (a / b).floor(),
            });
        }
    }
    fn power(&mut self, depth: u32) -> Result_ {
        let v = self.unary(depth)?;
        if self.symbol("^") {
            if depth > 64 {
                return Err(BAD_EXPR);
            }
            let e = number(self.power(depth + 1)?)?;
            return Ok(Value::Num(number(v)?.powf(e)));
        }
        Ok(v)
    }
    fn unary(&mut self, depth: u32) -> Result_ {
        let mut minus = false;
        let mut signed = false;
        loop {
            if self.symbol("-") {
                minus = !minus;
            } else if !self.symbol("+") {
                break;
            }
            signed = true;
        }
        let v = self.primary(depth)?;
        if !signed {
            return Ok(v);
        }
        let n = number(v)?;
        Ok(Value::Num(if minus { -n } else { n }))
    }
    fn bracketed(&mut self, depth: u32) -> Result_ {
        if !self.symbol("(") {
            return Err(BAD_LINE);
        }
        let v = self.nested(depth + 1)?;
        if !self.symbol(")") {
            return Err(BAD_LINE);
        }
        Ok(v)
    }
    fn primary(&mut self, depth: u32) -> Result_ {
        let token = self.peek().cloned().ok_or(BAD_EXPR)?;
        match token {
            Tok::Num(n) => {
                self.at += 1;
                Ok(Value::Num(n))
            }
            Tok::Str(s) => {
                self.at += 1;
                Ok(Value::Str(s))
            }
            Tok::Sym("(") => self.bracketed(depth),
            Tok::Sym(_) => Err(BAD_EXPR),
            Tok::Word(w) => {
                self.at += 1;
                match keyword(&w) {
                    Some(k) => self.function(k, depth),
                    None => Ok(self
                        .vars
                        .get(&w.to_lowercase())
                        .cloned()
                        .unwrap_or_else(|| {
                            if w.ends_with('$') {
                                Value::Str(String::new())
                            } else {
                                Value::Num(0.0)
                            }
                        })),
                }
            }
        }
    }
    fn function(&mut self, name: &str, depth: u32) -> Result_ {
        Ok(match name {
            "PI" => Value::Num(std::f64::consts::PI),
            "DATE$" => Value::Str(self.date.clone()),
            "RND" => {
                if !self.symbol("(") {
                    let fraction = ((self.random)() >> 11) as f64 / (1u64 << 53) as f64;
                    return Ok(Value::Num(fraction));
                }
                let mut low = 0.0;
                let mut high = number(self.nested(depth + 1)?)?;
                if self.word("TO") {
                    low = high;
                    high = number(self.nested(depth + 1)?)?;
                }
                if !self.symbol(")") {
                    return Err(BAD_LINE);
                }
                let (low, high) = (low.trunc(), high.trunc());
                if high < low {
                    return Err(BAD_EXPR);
                }
                let span = (high - low).min(1e15) as u64 + 1;
                Value::Num(low + ((self.random)() % span) as f64)
            }
            "INT" => Value::Num(number(self.bracketed(depth)?)?.floor()),
            "ABS" => Value::Num(number(self.bracketed(depth)?)?.abs()),
            "SQRT" => {
                let n = number(self.bracketed(depth)?)?;
                if n < 0.0 {
                    return Err("out of range");
                }
                Value::Num(n.sqrt())
            }
            "SIN" => Value::Num(number(self.bracketed(depth)?)?.sin()),
            "COS" => Value::Num(number(self.bracketed(depth)?)?.cos()),
            "TAN" => Value::Num(number(self.bracketed(depth)?)?.tan()),
            "LEN" => Value::Num(text(self.bracketed(depth)?).chars().count() as f64),
            "CHR$" => {
                let n = number(self.bracketed(depth)?)?;
                if !(0.0..256.0).contains(&n) {
                    return Err("out of range");
                }
                Value::Str((n as u8 as char).to_string())
            }
            _ => return Err(BAD_EXPR),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(s: &str) -> Result_ {
        let tokens = tokenize(s).unwrap();
        let vars = HashMap::new();
        let mut random = || 7;
        Expr {
            tokens: &tokens,
            at: 0,
            vars: &vars,
            random: &mut random,
            date: String::new(),
        }
        .value()
    }

    #[test]
    fn expressions() {
        assert_eq!(eval("2+3*4^2"), Ok(Value::Num(50.0)));
        assert_eq!(eval("7 DIV 2 + 7 MOD 2"), Ok(Value::Num(4.0)));
        assert_eq!(eval("RND(2 TO 7)"), Ok(Value::Num(3.0)));
        assert_eq!(eval("'a' & 1.5"), Ok(Value::Str("a1.5".into())));
        assert_eq!(eval("1/0"), Err("overflow"));
        assert_eq!(eval("SQRT(-1)"), Err("out of range"));
    }

    #[test]
    fn numbers_and_keywords() {
        assert_eq!(format(1234.0), "1234");
        assert_eq!(format(1.0 / 3.0), "0.3333333");
        assert_eq!(format(2.5e12), "2.5e+12");
        assert_eq!(keyword("rep"), Some("REPeat"));
        assert_eq!(keyword("def"), Some("DEFine"));
        assert_eq!(keyword("pri"), None);
        assert_eq!(
            normalize("print 1: rem keep print"),
            "PRINT 1: REMark keep print"
        );
        assert!(syntax_ok("x = (1+2)"));
        assert!(!syntax_ok("x = (1+2"));
        assert!(!syntax_ok("x = 1 +"));
    }
}
