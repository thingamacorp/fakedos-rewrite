//! Typing rules traced at 0x10000f0a0 and 0x1000ddc40.
use crate::reference::GhostCommand;
use std::collections::VecDeque;

#[derive(Debug, Clone)]
pub enum Keystroke {
    Char(char),
    Backspace,
    Wait(u64),
}

/// A source of the unsigned 64-bit values returned by `_swift_stdlib_random`.
/// Production uses the operating system random source; tests can supply fixed values.
pub trait RandomSource {
    fn random_u64(&mut self) -> u64;
}

pub struct SystemRandom;
impl RandomSource for SystemRandom {
    fn random_u64(&mut self) -> u64 {
        let mut bytes = [0u8; 8];
        getrandom::getrandom(&mut bytes).expect("operating system random source unavailable");
        u64::from_ne_bytes(bytes)
    }
}

/// `AutoTypeStart` default: DOSLogic init stores 15 at +0x50 (0x1000b279a);
/// editLine waits that many seconds on a semaphore before AutoMode.run (0x1000b4005..0x1000b40de).
pub const IDLE_START_SECS: u64 = 15;
/// `AutoDelay` default: DOSLogic init stores 5 at +0x70 (0x1000b27bd); AutoMode.run
/// calls mydelay(1000) that many times after a command (0x10000ff5f).
pub const AUTO_DELAY_SECS: u64 = 5;
/// `AutoMix` default 2 (0x1000b2802); `mixCommands` table at 0x100193478.
pub const DEFAULT_MIX: usize = 2;
pub const MIX_COMMANDS: [usize; 5] = [20, 10, 5, 3, 2];
/// `AutoGuest.weights` at 0x1001933f8, indexed by level 0...3.
pub const LEVEL_WEIGHTS: [u64; 4] = [0, 1, 2, 4];
/// `AutoGuest.defaultLevels` (0x1000121f0) gives every guest level 2.
pub const DEFAULT_LEVEL: usize = 2;
/// Static case deck copied at 0x10000f456 (object at 0x100180760): cases 1...30 without
/// the two no-op cases 23 and 28.
pub const DECK: [u32; 28] = [
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 24, 25, 26, 27,
    29, 30,
];

/// Guests in the order of the `runGuest` jump table (0x100010bc4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Guest {
    Linux,
    /// Types "boot" and loops bootDOSOnce with flag +0xa0 set (0x100010b1d). Index 1 is
    /// AutoWin9 in DOSConfig.save's key table (0x10002ee96 + 0x57e, entry 1 -> 0x10002eef6).
    Win95,
    C64,
    Atari,
    Ql,
}
impl Guest {
    pub const ALL: [Guest; 5] = [
        Guest::Linux,
        Guest::Win95,
        Guest::C64,
        Guest::Atari,
        Guest::Ql,
    ];
    /// What runGuest types first (0x1000108cf, 0x100010b1d, 0x100010a05, 0x100010a90, 0x10001095a).
    pub fn typed(self) -> &'static str {
        match self {
            Guest::Linux => "boot linux",
            Guest::Win95 => "boot",
            Guest::C64 => "boot c64",
            Guest::Atari => "ata",
            Guest::Ql => "ql",
        }
    }
}

/// Shuffled case deck: refilled and shuffled when empty (0x10000f885..0x10000f8b7),
/// then popped from the end (0x10000f8fd).
pub struct Deck {
    cards: Vec<u32>,
}
impl Deck {
    pub fn new() -> Self {
        Self { cards: Vec::new() }
    }
    pub fn next<R: RandomSource>(&mut self, random: &mut R) -> u32 {
        if self.cards.is_empty() {
            self.cards = DECK.to_vec();
            // Fisher-Yates; Swift's shuffle(using:) bit stream cannot be reproduced.
            for i in (1..self.cards.len()).rev() {
                let j = (random.random_u64() % (i as u64 + 1)) as usize;
                self.cards.swap(i, j);
            }
        }
        self.cards.pop().unwrap()
    }
}
impl Default for Deck {
    fn default() -> Self {
        Self::new()
    }
}

/// Number of DOS commands before the next guest (0x10000f680..0x10000f7bd).
/// With guests available the table value is scaled by Double.random(in: 0.75...1.25),
/// rounded to nearest, and raised to at least 2.
pub fn command_count<R: RandomSource>(mix: usize, guests_available: bool, random: &mut R) -> usize {
    let base = MIX_COMMANDS[mix.min(4)];
    if !guests_available {
        return base;
    }
    // 0x10000f6bd: next(upperBound: 2^53 + 1) times 2^-53, then 0.75 + 0.5 * u.
    let u = (random.random_u64() % ((1u64 << 53) + 1)) as f64 * 2f64.powi(-53);
    let scale = if u == 1.0 { 1.25 } else { 0.75 + 0.5 * u };
    ((base as f64 * scale).round() as usize).max(2)
}

/// Weighted guest choice (0x1000105e0): guests whose level weight is 0 are excluded.
pub fn pick_guest<R: RandomSource>(levels: &[usize; 5], random: &mut R) -> Option<Guest> {
    let weight = |i: usize| LEVEL_WEIGHTS[levels[i].min(3)];
    let total: u64 = (0..5).map(weight).sum();
    if total == 0 {
        return None;
    }
    let mut roll = random.random_u64() % total;
    for (i, g) in Guest::ALL.iter().enumerate() {
        let w = weight(i);
        if roll < w {
            return Some(*g);
        }
        roll -= w;
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Command,
    Guest(Guest),
}

/// AutoMode.run outer loop: `count` DOS commands, then one guest, repeat (0x10000f50a..0x10000ffc6).
pub struct Planner<R = SystemRandom> {
    random: R,
    remaining: usize,
    guest_due: bool,
    pub mix: usize,
    pub levels: [usize; 5],
}
impl Planner<SystemRandom> {
    pub fn new() -> Self {
        Self::with_random(SystemRandom)
    }
}
impl Default for Planner<SystemRandom> {
    fn default() -> Self {
        Self::new()
    }
}
impl<R: RandomSource> Planner<R> {
    pub fn with_random(random: R) -> Self {
        Self {
            random,
            remaining: 0,
            guest_due: false,
            mix: DEFAULT_MIX,
            levels: [DEFAULT_LEVEL; 5],
        }
    }
    pub fn next(&mut self) -> Step {
        if self.remaining == 0 {
            if self.guest_due {
                self.guest_due = false;
                if let Some(g) = pick_guest(&self.levels, &mut self.random) {
                    return Step::Guest(g);
                }
            }
            let guests = (0..5).any(|i| LEVEL_WEIGHTS[self.levels[i].min(3)] > 0);
            self.remaining = command_count(self.mix, guests, &mut self.random);
            self.guest_due = true;
        }
        self.remaining -= 1;
        Step::Command
    }

    /// AutoMode.run starts a new command-count cycle on each invocation
    /// (0x10000f50a); an interrupted invocation must not resume its old count.
    pub fn reset(&mut self) {
        self.remaining = 0;
        self.guest_due = false;
    }
}

pub struct Ghost<R = SystemRandom> {
    random: R,
    deck: Deck,
    pub keyboard_layout: KeyboardLayout,
    pub events: VecDeque<Keystroke>,
    pub command: String,
    pub case: u32,
}
impl Ghost<SystemRandom> {
    pub fn new(_seed: u64) -> Self {
        Self::with_random(SystemRandom)
    }
}
impl<R: RandomSource> Ghost<R> {
    pub fn with_random(random: R) -> Self {
        Self {
            random,
            deck: Deck::new(),
            keyboard_layout: KeyboardLayout::Qwerty,
            events: VecDeque::new(),
            command: String::new(),
            case: 0,
        }
    }
    fn random(&mut self, n: u64) -> u64 {
        assert!(n > 0 && n <= u32::MAX as u64);
        self.random.random_u64() % n
    }
    /// Draw the next case from the shuffled deck and type its command with typos.
    pub fn start(&mut self, commands: &[GhostCommand]) {
        let case = self.deck.next(&mut self.random);
        self.case = case;
        match commands
            .iter()
            .find(|c| c.case == case && !c.text.is_empty())
        {
            Some(c) => {
                // randomElement() over the variants (0x1000112f4); uniform, bit stream unreproducible.
                self.command = if c.variants.is_empty() {
                    c.text.clone()
                } else {
                    c.variants[self.random(c.variants.len() as u64) as usize].clone()
                };
            }
            // Only reachable without recovered data; a placeholder, not original behaviour.
            None => self.command = "dir".into(),
        }
        self.type_command(true);
    }
    pub fn explicit(&mut self, command: &str) {
        self.command = command.into();
        self.case = 0;
        self.type_command(false);
    }
    /// Type a guest's first command exactly like the DOS cases (typeslow with errors).
    pub fn guest(&mut self, guest: Guest) {
        self.command = guest.typed().into();
        self.case = 0;
        self.type_command(true);
    }
    /// `typeslow` with errors for a guest session, which keeps its own queue.
    pub fn typed(&mut self, text: &str) -> VecDeque<Keystroke> {
        self.command = text.into();
        self.case = 0;
        self.type_command(true);
        std::mem::take(&mut self.events)
    }
    /// typeslow with errors for text outside the command deck (debianLogin).
    pub fn type_text(&mut self, text: &str) {
        self.command = text.into();
        self.case = 0;
        self.type_command(true);
    }
    fn type_command(&mut self, errors: bool) {
        self.events.clear();
        for c in self.command.clone().chars() {
            if errors {
                // 0x10000f1cf uses `mulq`: RAX is the low product and RDX the
                // high product. The first branch tests RAX, not the high half.
                let (low, high) = product_parts(self.random.random_u64(), 10);
                let typo_high = if low <= 5 {
                    // 0x10000f1e0: redraw until the low product is at least 6.
                    loop {
                        let (low, high) = product_parts(self.random.random_u64(), 10);
                        if low >= 6 {
                            break high;
                        }
                    }
                } else {
                    high
                };
                // 0x10000f204 compares EDX (the low 32 bits of the high product)
                // with 6; for this multiplier that is equivalent to high == 6.
                if typo_high == 6 {
                    if let Some(n) = neighbor(c, self.keyboard_layout, &mut self.random) {
                        self.events.push_back(Keystroke::Char(n));
                        self.events.push_back(Keystroke::Wait(1000));
                        self.events.push_back(Keystroke::Backspace);
                        self.events.push_back(Keystroke::Wait(500));
                    }
                }
            }
            // 0x10000f280..0x10000f29a directly compare both inline string words
            // with the representation of "@"; equality jumps to 0x10000f2bd,
            // skipping the write at 0x10000f2f0 and doing mydelay(100) (0x10000f2c5).
            // Every character then falls into the common delay below.
            if c == '@' {
                self.events.push_back(Keystroke::Wait(100));
            } else {
                self.events.push_back(Keystroke::Char(c));
            }
            if errors {
                // 0x10000f343 tests RAX with ~0xf: redraw while the low product
                // is 0...15. RDX (the high product) is the delay in milliseconds.
                let delay = loop {
                    let (low, high) = product_parts(self.random.random_u64(), 1001);
                    if low & !0xf != 0 {
                        break high;
                    }
                };
                self.events.push_back(Keystroke::Wait(delay));
            } else {
                self.events.push_back(Keystroke::Wait(100));
            }
        }
    }
}

/// Low and high 64 bits of the full 128-bit product, matching `mulq`.
fn product_parts(value: u64, multiplier: u64) -> (u64, u64) {
    let product = (value as u128) * (multiplier as u128);
    (product as u64, (product >> 64) as u64)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyboardLayout {
    Qwerty,
    Qwertz,
}

impl KeyboardLayout {
    /// The macOS input source ID test at 0x1000ddac1..0x1000ddc28.
    /// Missing IDs, and IDs without these case-sensitive substrings, use QWERTY.
    pub fn from_macos_input_source_id(id: Option<&str>) -> Self {
        if id.is_some_and(|id| {
            ["German", "Austrian", "Swiss"]
                .iter()
                .any(|s| id.contains(s))
        }) {
            Self::Qwertz
        } else {
            Self::Qwerty
        }
    }
}

fn neighbor<R: RandomSource>(c: char, layout: KeyboardLayout, random: &mut R) -> Option<char> {
    // Arrays at 0x1001916a0..0x10019219f and 0x1001921a8..0x100192e10;
    // initializers at 0x1000dcf20 and 0x1000dd490 respectively. On non-macOS
    // hosts we default to QWERTY: no equivalent input-source ID is available here.
    let lower = c.to_lowercase().next()?;
    let choices = match layout {
        KeyboardLayout::Qwertz => match lower {
            'q' => "wa",
            'w' => "qeas",
            'e' => "wrsd",
            'r' => "etdf",
            't' => "rzfg",
            'z' => "tugh",
            'u' => "zihj",
            'i' => "uojk",
            'o' => "ipkl",
            'p' => "oülö",
            'ü' => "pöä",
            'a' => "qwsy",
            's' => "weadyx",
            'd' => "ersfxc",
            'f' => "rtdgcv",
            'g' => "tzfhvb",
            'h' => "zugjbn",
            'j' => "uihknm",
            'k' => "iojlm",
            'l' => "opkö",
            'ö' => "läpü",
            'ä' => "öü",
            'y' => "asx",
            'x' => "sdyc",
            'c' => "dfxv",
            'v' => "fgcb",
            'b' => "ghvn",
            'n' => "hjbm",
            'm' => "jkn",
            'ß' => "p0",
            _ => return None,
        },
        KeyboardLayout::Qwerty => match lower {
            'q' => "wa",
            'w' => "qeas",
            'e' => "wrsd",
            'r' => "etdf",
            't' => "ryfg",
            'y' => "tugh",
            'u' => "yihj",
            'i' => "uojk",
            'o' => "ipkl",
            'p' => "ol",
            'a' => "qwsz",
            's' => "weadzx",
            'd' => "ersfxc",
            'f' => "rtdgcv",
            'g' => "tyfhvb",
            'h' => "yugjbn",
            'j' => "uihknm",
            'k' => "iojlm",
            'l' => "opk",
            'z' => "asx",
            'x' => "sdzc",
            'c' => "dfxv",
            'v' => "fgcb",
            'b' => "ghvn",
            'n' => "hjbm",
            'm' => "jkn",
            _ => return None,
        },
    };
    // Swift next(upperBound:) uses a full-width product and rejection.
    let n = choices.chars().count() as u64;
    let threshold = n.wrapping_neg() % n;
    let index = loop {
        let (low, high) = product_parts(random.random_u64(), n);
        if low >= threshold {
            break high as usize;
        }
    };
    let result = choices.chars().nth(index).unwrap();
    Some(if c.is_uppercase() {
        result.to_uppercase().next().unwrap_or(result)
    } else {
        result
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FixedRandom(VecDeque<u64>);
    impl RandomSource for FixedRandom {
        fn random_u64(&mut self) -> u64 {
            self.0.pop_front().expect("unexpected random draw")
        }
    }
    fn ghost(values: &[u64]) -> Ghost<FixedRandom> {
        Ghost::with_random(FixedRandom(values.iter().copied().collect()))
    }

    #[test]
    fn typing_finishes_with_original_command() {
        let mut g = ghost(&[]);
        g.explicit("dir");
        let text: String = g
            .events
            .iter()
            .filter_map(|e| {
                if let Keystroke::Char(c) = e {
                    Some(c)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(text, "dir");
    }

    #[test]
    fn at_signs_are_pause_markers_not_typed() {
        // 0x10000f29a: "@" jumps to 0x10000f2bd (delay 100, no write).
        let mut g = ghost(&[]);
        g.explicit("a@@b");
        let text: String = g
            .events
            .iter()
            .filter_map(|e| {
                if let Keystroke::Char(c) = e {
                    Some(c)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(text, "ab");
        let waits = g
            .events
            .iter()
            .filter(|e| matches!(e, Keystroke::Wait(100)))
            .count();
        assert_eq!(waits, 4 + 2); // one common delay per character plus one per '@'
    }

    #[test]
    fn random_delay_uses_high_product_half_and_rejects_low_zero_to_15() {
        // `1` does not enter the typo redraw (low product 10, high 0).
        // `0` is rejected by the delay branch; the third value has high=123
        // and low=0x22, so it is accepted.
        let mut g = ghost(&[1, 0, 0x1f74e0082f0e93d2]);
        g.type_command_with_errors_for_test("x");
        assert!(matches!(g.events.back(), Some(Keystroke::Wait(123))));
    }

    #[test]
    fn typo_uses_second_high_product_after_low_product_redraw() {
        // First low product is zero (redraw); second low product is 0xe and
        // high product is 6, so the neighbor typo is emitted. The final value
        // selects a 123 ms delay without another typo draw.
        let mut g = ghost(&[0, 0x999999999999999b, 1, 0x1f74e0082f0e93d2]);
        g.type_command_with_errors_for_test("x");
        assert!(g.events.iter().any(|e| matches!(e, Keystroke::Backspace)));
        assert!(matches!(g.events.back(), Some(Keystroke::Wait(123))));
    }

    #[test]
    fn neighbors_follow_qwerty_table_and_preserve_case() {
        assert_eq!(
            neighbor('Q', KeyboardLayout::Qwerty, &mut FixedRandom([1].into())),
            Some('W')
        );
        assert_eq!(
            neighbor(
                'x',
                KeyboardLayout::Qwerty,
                &mut FixedRandom([u64::MAX].into())
            ),
            Some('c')
        );
        assert_eq!(
            neighbor('1', KeyboardLayout::Qwerty, &mut FixedRandom([].into())),
            None
        );
        assert_eq!(
            neighbor('@', KeyboardLayout::Qwerty, &mut FixedRandom([].into())),
            None
        );
    }

    #[test]
    fn qwertz_uses_character_indices_and_original_layout_detection() {
        assert_eq!(
            neighbor(
                'P',
                KeyboardLayout::Qwertz,
                &mut FixedRandom([u64::MAX].into())
            ),
            Some('Ö')
        );
        assert_eq!(
            neighbor(
                'Ü',
                KeyboardLayout::Qwertz,
                &mut FixedRandom([u64::MAX].into())
            ),
            Some('Ä')
        );
        assert_eq!(
            neighbor(
                'ß',
                KeyboardLayout::Qwertz,
                &mut FixedRandom([u64::MAX].into())
            ),
            Some('0')
        );
        for id in ["com.apple.keylayout.German", "Austrian", "SwissFrench"] {
            assert_eq!(
                KeyboardLayout::from_macos_input_source_id(Some(id)),
                KeyboardLayout::Qwertz
            );
        }
        assert_eq!(
            KeyboardLayout::from_macos_input_source_id(Some("german")),
            KeyboardLayout::Qwerty
        );
        assert_eq!(
            KeyboardLayout::from_macos_input_source_id(None),
            KeyboardLayout::Qwerty
        );
    }

    #[test]
    fn explicit_typing_does_not_consume_random_values() {
        let mut g = ghost(&[]);
        g.explicit("dir");
        assert!(g.events.iter().all(|e| !matches!(e, Keystroke::Backspace)));
        assert!(
            g.events
                .iter()
                .filter(|e| matches!(e, Keystroke::Wait(100)))
                .count()
                == 3
        );
    }

    #[test]
    fn deck_is_a_shuffled_permutation_without_noop_cases() {
        let mut d = Deck::new();
        let mut r = FixedRandom((1..=64).collect());
        let mut seen: Vec<u32> = (0..28).map(|_| d.next(&mut r)).collect();
        seen.sort();
        assert_eq!(seen, DECK.to_vec());
        assert!(!seen.contains(&23) && !seen.contains(&28));
    }

    #[test]
    fn command_count_scales_table_and_has_floor_of_two() {
        // u = 0 -> factor 0.75; mix level 4 (2 commands) is raised to the floor of 2.
        assert_eq!(
            command_count(2, false, &mut FixedRandom(VecDeque::new())),
            5
        );
        assert_eq!(command_count(0, true, &mut FixedRandom([0].into())), 15);
        assert_eq!(command_count(4, true, &mut FixedRandom([0].into())), 2);
    }

    #[test]
    fn guest_weights_exclude_level_zero() {
        let mut r = FixedRandom([0].into());
        assert_eq!(pick_guest(&[0, 0, 0, 0, 3], &mut r), Some(Guest::Ql));
        assert_eq!(pick_guest(&[0; 5], &mut FixedRandom(VecDeque::new())), None);
    }

    #[test]
    fn planner_runs_commands_then_a_guest() {
        // mix 2 without guests allowed would be 5; with default levels the first
        // count is round(5 * 0.75) = 4 (u = 0), then one guest.
        let mut p = Planner::with_random(FixedRandom([0, 0].into()));
        p.mix = 2;
        for _ in 0..4 {
            assert_eq!(p.next(), Step::Command);
        }
        assert!(matches!(p.next(), Step::Guest(_)));
    }

    #[test]
    fn interrupted_planner_starts_a_fresh_cycle() {
        let mut p = Planner::with_random(FixedRandom([0, 0].into()));
        assert_eq!(p.next(), Step::Command);
        p.reset();
        for _ in 0..4 {
            assert_eq!(p.next(), Step::Command);
        }
    }

    impl Ghost<FixedRandom> {
        fn type_command_with_errors_for_test(&mut self, command: &str) {
            self.command = command.into();
            self.type_command(true);
        }
    }
}
