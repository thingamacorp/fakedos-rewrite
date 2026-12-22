//! The microdrive cartridge in MDV1_ (`defaultCart`, 0x10007a440). It lives only
//! as long as the QL session.

use super::{abacus::Sheet, easel::Chart};

/// Free sectors of 221.
pub const FREE_SECTORS: i64 = 96;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum App {
    Abacus,
    Easel,
}

#[derive(Clone, Debug)]
pub enum Content {
    /// Numbered SuperBASIC lines.
    Basic(Vec<(u16, String)>),
    Exec(App),
    Sheet(Sheet),
    Chart(Chart),
    /// Quill and Archive documents. The programs themselves are not on the
    /// cartridge, nor anywhere in the original.
    Document,
}

#[derive(Clone, Debug)]
pub struct File {
    pub name: String,
    pub content: Content,
}

pub struct Cart {
    pub files: Vec<File>,
    pub free: i64,
}

/// `qlDemoProgram` (0x10018be48).
const DEMO: [&str; 13] = [
    "100 REMark FakeDOS colour demo",
    "110 PAPER 0 : INK 7 : CLS",
    "120 FOR n = 1 TO 30",
    "130 INK RND(2 TO 7) : FILL 1",
    "140 x = RND(10 TO 75) : y = RND(10 TO 90)",
    "150 CIRCLE x, y, RND(3 TO 9)",
    "160 FILL 0",
    "170 END FOR n",
    "180 INK 4",
    "190 FOR a = 0 TO 84 STEP 4",
    "200 LINE 0,a TO a,100",
    "210 END FOR a",
    "220 INK 7 : AT 18,1 : PRINT \"QL rules!\"",
];

fn basic(lines: &[&str]) -> Content {
    Content::Basic(
        lines
            .iter()
            .filter_map(|l| {
                let (number, text) = l.split_once(' ')?;
                Some((number.parse().ok()?, text.to_owned()))
            })
            .collect(),
    )
}

impl Default for Cart {
    fn default() -> Self {
        let file = |name: &str, content| File {
            name: name.to_owned(),
            content,
        };
        Self {
            files: vec![
                file(
                    "boot",
                    basic(&[
                        "100 PRINT \"FakeDOS demo cartridge\"",
                        "110 PRINT \"LRUN mdv1_demo_bas for colours\"",
                        "120 PRINT \"EXEC_W mdv1_abacus or mdv1_easel\"",
                    ]),
                ),
                file("abacus", Content::Exec(App::Abacus)),
                file("easel", Content::Exec(App::Easel)),
                file("demo_bas", basic(&DEMO)),
                file(
                    "hello_bas",
                    basic(&[
                        "100 REMark hello",
                        "110 FOR i = 1 TO 10",
                        "120 PRINT \"Hello from FakeDOS! \"; i",
                        "130 END FOR i",
                    ]),
                ),
                file("accounts_aba", Content::Sheet(Sheet::accounts())),
                file("chart_grf", Content::Chart(Chart::production())),
                file("letter_doc", Content::Document),
                file("address_dbf", Content::Document),
            ],
            free: FREE_SECTORS,
        }
    }
}

impl Cart {
    /// `findFile`: names compare without case.
    pub fn find(&self, name: &str) -> Option<&Content> {
        let name = name.to_lowercase();
        self.files
            .iter()
            .find(|f| f.name.to_lowercase() == name)
            .map(|f| &f.content)
    }
    /// The saving of documents (`psSave`, 0x1001274d0): replace, or add if at
    /// least three sectors are free.
    pub fn save_document(&mut self, name: &str, content: Content) -> bool {
        let lower = name.to_lowercase();
        if let Some(f) = self
            .files
            .iter_mut()
            .find(|f| f.name.to_lowercase() == lower)
        {
            f.content = content;
            return true;
        }
        if self.free < 3 {
            return false;
        }
        self.files.push(File {
            name: name.to_owned(),
            content,
        });
        self.free -= 3;
        true
    }
}
