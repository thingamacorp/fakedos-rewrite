//! The Sinclair QL (`QLSession`, run by cmdBootQL 0x100073740): SuperBASIC, the
//! microdrive cartridge and the Psion programs Easel and Abacus.
//!
//! The original is one blocking function on its own thread. Here it is an async
//! function polled once per frame: every `.await` is a place where the original
//! sleeps or waits for a key.

mod abacus;
mod basic;
mod canvas;
mod cart;
mod easel;
mod psion;
mod shell;

pub use canvas::PALETTE;

use crate::ghost::{RandomSource, SystemRandom};
use crate::graphics::Frame;
use crate::guest::QlAct;
use crate::machine::scaled_delay;
use canvas::{Canvas, Window};
use std::{
    cell::RefCell,
    collections::VecDeque,
    future::Future,
    pin::Pin,
    rc::Rc,
    task::{Context, Poll, Waker},
    time::{Duration, Instant},
};

/// A `DOSKey`: a character, or the tag and code of translateEvent (0x100030b80).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QlKey {
    Char(char),
    Code(u16),
}
pub const UP: u16 = 0x100;
pub const DOWN: u16 = 0x101;
pub const LEFT: u16 = 0x102;
pub const RIGHT: u16 = 0x103;
pub const F1: u16 = 0x10a;
pub const F2: u16 = 0x10b;
pub const F3: u16 = 0x10c;
pub const F4: u16 = 0x10d;
pub const F5: u16 = 0x10e;
pub const ESCAPE: u16 = 0x200;
pub const ENTER: u16 = 0x201;
pub const BACKSPACE: u16 = 0x202;
pub const TAB: u16 = 0x203;
pub const CTRL_C: u16 = 0x204;

/// How cmdBootQL leaves (0x100073937).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QlExit {
    /// Codes 0 and 1 (CALL, BOOT): DOS boots again.
    Reboot,
    /// Code 2 (Escape): the DOS banner without a reboot.
    Dos,
    /// The `exit` command: FakeDOS ends.
    Quit,
}

#[derive(Clone, Debug, PartialEq)]
pub enum QlSound {
    /// Play a recording, replacing what plays.
    Play(&'static str),
    /// Loop a recording after it.
    Loop(&'static str),
    /// Hz and ms.
    Tone(f32, u64),
    Stop,
}

/// `QLSignal`: what unwinds the interpreter.
#[derive(Debug)]
enum Signal {
    Error(String),
    Exit(QlExit),
    Stop,
}
impl From<&str> for Signal {
    fn from(message: &str) -> Self {
        Signal::Error(message.to_owned())
    }
}
type Run<T = ()> = Result<T, Signal>;

#[derive(Clone)]
pub struct QlOptions {
    pub warp: u8,
    /// Started by AutoMode: the ghost presses F1 and runs its demo.
    pub ghost: bool,
    /// The idle demo after this many seconds without a key (AutoTypeStart).
    pub idle_secs: Option<u64>,
    /// The `exit` password.
    pub password: String,
}
impl Default for QlOptions {
    fn default() -> Self {
        Self {
            warp: 1,
            ghost: false,
            idle_secs: None,
            password: String::new(),
        }
    }
}

struct Ghost {
    actions: VecDeque<QlAct>,
    typing: VecDeque<char>,
}

struct Io {
    canvas: Canvas,
    /// ch0 the console, ch1 output, ch2 listings.
    windows: [Window; 3],
    /// Block cursor: x, y, w, h and colour.
    cursor: Option<(i32, i32, i32, i32, u8)>,
    options: QlOptions,
    now: Instant,
    start: Instant,
    keys: VecDeque<QlKey>,
    ghost: Option<Ghost>,
    taken_over: bool,
    sounds: Vec<QlSound>,
}

#[derive(Clone)]
struct Sys(Rc<RefCell<Io>>);

/// Ready after one more frame.
struct NextFrame(bool);
impl Future for NextFrame {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> {
        if self.0 {
            return Poll::Ready(());
        }
        self.0 = true;
        Poll::Pending
    }
}

fn random(n: u64) -> u64 {
    SystemRandom.random_u64() % n
}

impl Sys {
    fn io(&self) -> std::cell::RefMut<'_, Io> {
        self.0.borrow_mut()
    }
    fn now(&self) -> Instant {
        self.io().now
    }
    fn scaled(&self, ms: u64) -> Duration {
        scaled_delay(ms, self.io().options.warp)
    }
    async fn frame(&self) {
        NextFrame(false).await
    }
    fn sound(&self, s: QlSound) {
        self.io().sounds.push(s);
    }
    fn ghosting(&self) -> bool {
        self.io().ghost.is_some()
    }
    /// `takeover` (0x1000767c0): a key stops the ghost and is flushed; Escape
    /// also leaves the QL.
    fn check_takeover(&self) -> Run {
        let mut io = self.io();
        if io.ghost.is_none() || io.keys.is_empty() {
            return Ok(());
        }
        let escape = io.keys.contains(&QlKey::Code(ESCAPE));
        io.ghost = None;
        io.keys.clear();
        io.taken_over = true;
        if escape {
            return Err(Signal::Exit(QlExit::Dos));
        }
        Ok(())
    }
    /// Sleep for `ms`, warp scaled. Typed keys stay buffered.
    async fn pause(&self, ms: u64) -> Run {
        let until = self.now() + self.scaled(ms);
        loop {
            self.check_takeover()?;
            if self.now() >= until {
                return Ok(());
            }
            self.frame().await;
        }
    }
    /// The next ghost key (0x100076be3...0x10007707f); `None` when its script
    /// has run out.
    async fn ghost_key(&self) -> Run<Option<QlKey>> {
        loop {
            self.check_takeover()?;
            let next = self.io().ghost.as_mut().map(|g| {
                if let Some(c) = g.typing.pop_front() {
                    Ok(c)
                } else {
                    Err(g.actions.pop_front())
                }
            });
            match next {
                None => return Ok(None),
                Some(Ok(c)) => {
                    self.pause(60 + random(101)).await?;
                    // A takeover during the pause ends the typing.
                    return Ok(self.ghosting().then_some(QlKey::Char(c)));
                }
                Some(Err(Some(QlAct::Wait(ms)))) => self.pause(ms).await?,
                Some(Err(Some(QlAct::Type(text)))) => {
                    if let Some(g) = self.io().ghost.as_mut() {
                        g.typing = text.chars().collect();
                    }
                }
                Some(Err(Some(QlAct::Key(code)))) => {
                    self.pause(200 + random(201)).await?;
                    return Ok(self.ghosting().then_some(QlKey::Code(code)));
                }
                Some(Err(None)) => {
                    self.io().ghost = None;
                    return Ok(None);
                }
            }
            // Zero length pauses at warp 9 must not starve the frame loop.
            self.frame().await;
        }
    }
    /// `readKey` (0x100076000). With `idle`, AutoTypeStart seconds without a key
    /// start the ghost: `erase` backspaces first, then the demo.
    async fn read_key(&self, idle: bool, erase: usize) -> Run<QlKey> {
        let waiting_since = self.now();
        loop {
            if self.ghosting() {
                if let Some(key) = self.ghost_key().await? {
                    return Ok(key);
                }
                continue;
            }
            if let Some(key) = self.io().keys.pop_front() {
                return Ok(key);
            }
            let idle_secs = self.io().options.idle_secs.filter(|_| idle);
            if let Some(secs) = idle_secs {
                let limit = Duration::from_secs(if secs > 4 { secs } else { 5 });
                if self.now().duration_since(waiting_since) >= limit {
                    let mut actions: VecDeque<QlAct> =
                        std::iter::repeat_n(QlAct::Key(BACKSPACE), erase).collect();
                    actions.extend(crate::guest::ql_ghost_demo());
                    self.io().ghost = Some(Ghost {
                        actions,
                        typing: VecDeque::new(),
                    });
                    continue;
                }
            }
            self.frame().await;
        }
    }
    /// Microdrive noise for `ms` (warp scaled).
    async fn whirr(&self, ms: u64) -> Run {
        self.sound(QlSound::Play("microdrive_start"));
        self.sound(QlSound::Loop("microdrive_run"));
        let result = self.pause(ms).await;
        self.sound(QlSound::Stop);
        result
    }
    /// Random colour noise, in bands during a crash (0x10007a0b0).
    fn garbage(&self, stripes: bool) {
        const COLOURS: [u8; 4] = [0, 2, 4, 7];
        let mut io = self.io();
        io.cursor = None;
        let mut rng = SystemRandom;
        let mut next = move || rng.random_u64();
        let mut row = 0;
        while row < canvas::HEIGHT {
            let (end, band, flag) = if stripes {
                let run = (next() % 12) as i32;
                let band = COLOURS[(next() % 4) as usize];
                ((row + run + 2).min(canvas::HEIGHT), band, next())
            } else {
                (canvas::HEIGHT, 0, 0)
            };
            for y in row..end {
                for x in 0..canvas::WIDTH {
                    let c = if stripes && (flag & 0x20000 != 0 || next() & 0x20000 != 0) {
                        band
                    } else {
                        COLOURS[(next() % 4) as usize]
                    };
                    io.canvas.set(x, y, c);
                }
            }
            row = end;
        }
    }
}

/// A running QL.
pub struct Ql {
    sys: Sys,
    future: Pin<Box<dyn Future<Output = QlExit>>>,
    exit: Option<QlExit>,
}

impl Ql {
    /// `font` is `qlFont` as recovered into fonts.json: ten rows per character.
    pub fn new(font: Vec<u8>, options: QlOptions, now: Instant) -> Self {
        let ghost = options.ghost.then(|| {
            // waitForF1F2: the array at 0x10018b5a0, then ghostDemo.
            let mut actions: VecDeque<QlAct> =
                [QlAct::Wait(1500), QlAct::Key(F1), QlAct::Wait(1200)].into();
            actions.extend(crate::guest::ql_ghost_demo());
            Ghost {
                actions,
                typing: VecDeque::new(),
            }
        });
        let sys = Sys(Rc::new(RefCell::new(Io {
            canvas: Canvas::new(font),
            windows: shell::windows(),
            cursor: None,
            options,
            now,
            start: now,
            keys: VecDeque::new(),
            ghost,
            taken_over: false,
            sounds: Vec::new(),
        })));
        let future = Box::pin(shell::run(sys.clone()));
        Self {
            sys,
            future,
            exit: None,
        }
    }
    pub fn key(&mut self, key: QlKey) {
        let mut io = self.sys.io();
        // editLine keeps 128 keys of type ahead.
        if io.keys.len() < 128 {
            io.keys.push_back(key);
        }
    }
    /// Run up to the next wait. Returns how the QL was left, once it was.
    pub fn update(&mut self, now: Instant) -> Option<QlExit> {
        self.sys.io().now = now;
        if self.exit.is_none() {
            let mut context = Context::from_waker(Waker::noop());
            if let Poll::Ready(exit) = self.future.as_mut().poll(&mut context) {
                self.exit = Some(exit);
            }
        }
        self.exit
    }
    /// True once after a key has taken the QL over from the ghost.
    pub fn take_takeover(&mut self) -> bool {
        std::mem::take(&mut self.sys.io().taken_over)
    }
    pub fn ghosting(&self) -> bool {
        self.sys.ghosting()
    }
    pub fn take_sounds(&mut self) -> Vec<QlSound> {
        std::mem::take(&mut self.sys.io().sounds)
    }
    /// Draw the 512x256 canvas and, while it blinks on, the block cursor.
    pub fn render(&self, frame: &mut Frame) {
        let io = self.sys.io();
        for y in 0..canvas::HEIGHT {
            for x in 0..canvas::WIDTH {
                frame.pixel(x, y, PALETTE[io.canvas.get(x, y) as usize & 7]);
            }
        }
        // present (0x1000770d0): on while floor(seconds * 2.5) is odd.
        if io.now.duration_since(io.start).as_millis() / 400 % 2 == 1 {
            if let Some((x, y, w, h, c)) = io.cursor {
                frame.rect(x, y, w, h, PALETTE[c as usize & 7]);
            }
        }
    }
}

#[cfg(test)]
mod tests;
