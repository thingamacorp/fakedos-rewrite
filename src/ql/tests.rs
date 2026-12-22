use super::*;

const STEP: Duration = Duration::from_millis(100);

struct Rig {
    ql: Ql,
    now: Instant,
    exit: Option<QlExit>,
}
impl Rig {
    fn new(options: QlOptions) -> Self {
        let now = Instant::now();
        let font = vec![0xaa; 960];
        Self {
            ql: Ql::new(font, options, now),
            now,
            exit: None,
        }
    }
    /// Past power on and F1, at SuperBASIC's editor.
    fn booted() -> Self {
        let mut r = Self::new(QlOptions {
            warp: 9,
            password: "secret".into(),
            ..QlOptions::default()
        });
        r.run(3);
        r.code(F1);
        r
    }
    fn run(&mut self, frames: usize) {
        for _ in 0..frames {
            self.now += STEP;
            self.exit = self.ql.update(self.now);
        }
    }
    fn code(&mut self, code: u16) {
        self.ql.key(QlKey::Code(code));
        self.run(30);
    }
    fn typed(&mut self, text: &str) {
        for c in text.chars() {
            self.ql.key(QlKey::Char(c));
        }
        self.run(3);
    }
    fn line(&mut self, text: &str) {
        self.typed(text);
        self.code(ENTER);
    }
    fn pixel(&self, x: i32, y: i32) -> u8 {
        self.ql.sys.io().canvas.get(x, y)
    }
    fn window(&self, i: usize) -> (i32, i32) {
        let io = self.ql.sys.io();
        (io.windows[i].col, io.windows[i].row)
    }
}

#[test]
fn power_on_then_three_windows() {
    let r = Rig::booted();
    assert_eq!(r.pixel(100, 100), 7); // window #2
    assert_eq!(r.pixel(400, 100), 2); // window #1
    assert_eq!(r.pixel(257, 100), 7); // its border is two pixels wide
    assert_eq!(r.pixel(258, 100), 2);
    assert_eq!(r.pixel(400, 240), 0); // console
}

#[test]
fn a_program_is_entered_listed_and_run() {
    let mut r = Rig::booted();
    r.line("10 for i = 1 to 3");
    r.line("20 print i");
    r.line("30 end for i");
    r.line("run");
    assert_eq!(r.window(1), (0, 3));
    r.line("cls : for i = 1 to 4 : print ! i;");
    assert_eq!(r.window(1), (7, 0));
    r.line("list");
    assert_eq!(r.window(2), (0, 3));
}

#[test]
fn the_demo_program_draws() {
    let mut r = Rig::booted();
    r.line("LRUN mdv1_demo_bas");
    r.run(200);
    let colours = |r: &Rig, colour| {
        (258..510)
            .flat_map(|x| (1..201).map(move |y| (x, y)))
            .filter(|&(x, y)| r.pixel(x, y) == colour)
            .count()
    };
    assert!(colours(&r, 4) > 500, "circles and lines");
    assert!(colours(&r, 0) > 1000, "paper 0");
    // AT 18,1 then "QL rules!" and a newline.
    assert_eq!(r.window(1), (0, 19));
}

#[test]
fn errors_go_to_the_console() {
    let mut r = Rig::booted();
    r.line("10 print 1/0");
    r.line("run");
    // The two typed lines and the error.
    assert_eq!(r.window(0), (0, 3));
    r.line("window 1");
    assert_eq!(r.window(0), (0, 4));
}

#[test]
fn a_loop_can_be_broken() {
    let mut r = Rig::booted();
    r.line("repeat x : end repeat x");
    r.run(5);
    r.code(ESCAPE);
    // Break stops the program; the editor is back.
    assert_eq!(r.exit, None);
    r.line("print 1");
    assert_eq!(r.window(1), (0, 1));
}

#[test]
fn ways_out() {
    let mut r = Rig::booted();
    r.code(ESCAPE);
    assert_eq!(r.exit, Some(QlExit::Dos));
    let mut r = Rig::booted();
    r.line("CALL 0");
    r.run(40);
    assert_eq!(r.exit, Some(QlExit::Reboot));
    let mut r = Rig::booted();
    r.line("BOOT DOS");
    assert_eq!(r.exit, Some(QlExit::Reboot));
    let mut r = Rig::booted();
    r.line("exit");
    r.line("wrong");
    assert_eq!(r.exit, None);
    r.line("exit");
    r.line("secret");
    assert_eq!(r.exit, Some(QlExit::Quit));
}

#[test]
fn saving_uses_sectors_and_refuses_names_in_use() {
    let mut r = Rig::booted();
    r.line("10 stop");
    r.line("save mdv1_mine");
    assert_eq!(r.window(0), (0, 2));
    r.line("save mdv1_mine");
    assert_eq!(r.window(0), (0, 4)); // the line and "already exists"
    r.line("save mdv2_other");
    assert_eq!(r.window(0), (0, 4)); // scrolled: five rows
}

#[test]
fn both_psion_programs_load_their_documents() {
    let mut r = Rig::booted();
    r.line("exec_w mdv1_abacus");
    r.code(F3);
    r.typed("l");
    r.code(ENTER);
    // The cursor cell is red behind A1.
    assert_eq!(r.pixel(78, 55), 2);
    r.code(F3);
    r.typed("q");
    r.code(ENTER);
    assert_eq!(r.pixel(100, 100), 7); // back in SuperBASIC
    r.line("exec_w mdv1_easel");
    r.code(F3);
    r.typed("l");
    r.code(ENTER);
    assert_eq!(r.pixel(48, 100), 7); // value axis
    assert_eq!(r.pixel(100, 230), 4); // status lines
    r.code(F3);
    r.typed("c");
    r.typed("f");
    r.typed("7");
    r.code(ENTER);
    assert_ne!(r.pixel(256, 100), 0); // the pie
    assert_eq!(r.pixel(48, 100), 0);
}

#[test]
fn the_ghost_runs_both_demos_and_leaves_by_call() {
    for _ in 0..2 {
        let mut r = Rig::new(QlOptions {
            warp: 9,
            ghost: true,
            ..QlOptions::default()
        });
        r.run(20_000);
        assert_eq!(r.exit, Some(QlExit::Reboot));
    }
}

#[test]
fn a_key_takes_over_from_the_ghost() {
    let mut r = Rig::new(QlOptions {
        ghost: true,
        ..QlOptions::default()
    });
    r.run(5);
    r.typed("x");
    assert!(r.ql.take_takeover());
    assert!(!r.ql.ghosting());
    assert_eq!(r.exit, None);
    let mut r = Rig::new(QlOptions {
        ghost: true,
        ..QlOptions::default()
    });
    r.code(ESCAPE);
    assert_eq!(r.exit, Some(QlExit::Dos));
}

#[test]
fn an_idle_editor_starts_the_demo() {
    let mut r = Rig::new(QlOptions {
        warp: 9,
        idle_secs: Some(5),
        ..QlOptions::default()
    });
    r.run(3);
    r.code(F1);
    r.typed("abc");
    r.run(60);
    assert!(r.ql.ghosting());
}
