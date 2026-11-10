//! Typing rules traced at 0x10000f0a0. Keyboard-neighbor selection is approximate.
use crate::reference::GhostCommand;
use std::collections::VecDeque;

#[derive(Debug, Clone)]
pub enum Keystroke {
    Char(char),
    Backspace,
    Wait(u64),
}
pub struct Ghost {
    seed: u64,
    pub events: VecDeque<Keystroke>,
    pub command: String,
    pub case: u32,
    index: usize,
}
impl Ghost {
    pub fn new(seed: u64) -> Self {
        Self {
            seed: seed.max(1),
            events: VecDeque::new(),
            command: String::new(),
            case: 0,
            index: 0,
        }
    }
    fn random(&mut self, n: u64) -> u64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        self.seed % n
    }
    pub fn start(&mut self, commands: &[GhostCommand]) {
        let valid = commands
            .iter()
            .filter(|c| !c.text.is_empty())
            .collect::<Vec<_>>();
        if valid.is_empty() {
            self.command = "dir".into();
            self.case = 7;
        } else {
            let c = valid[self.index % valid.len()];
            self.index += 1;
            self.case = c.case;
            self.command = if c.variants.is_empty() {
                c.text.clone()
            } else {
                c.variants[self.random(c.variants.len() as u64) as usize].clone()
            };
        }
        self.type_command(true);
    }
    pub fn explicit(&mut self, command: &str) {
        self.command = command.into();
        self.case = 0;
        self.type_command(false);
    }
    fn type_command(&mut self, errors: bool) {
        self.events.clear();
        for c in self.command.clone().chars() {
            if errors && self.random(10) == 6 {
                if let Some(n) = neighbor(c) {
                    self.events.push_back(Keystroke::Char(n));
                    self.events.push_back(Keystroke::Wait(1000));
                    self.events.push_back(Keystroke::Backspace);
                    self.events.push_back(Keystroke::Wait(500));
                }
            }
            if c == '@' {
                self.events.push_back(Keystroke::Wait(100));
            } else {
                self.events.push_back(Keystroke::Char(c));
            }
            let delay = if errors { self.random(1001) } else { 100 };
            self.events.push_back(Keystroke::Wait(delay));
        }
    }
}
fn neighbor(c: char) -> Option<char> {
    let lower = c.to_ascii_lowercase();
    for row in ["1234567890", "qwertyuiop", "asdfghjkl", "zxcvbnm"] {
        if let Some(p) = row.find(lower) {
            let b = row.as_bytes();
            return Some(
                b[if p + 1 < b.len() {
                    p + 1
                } else {
                    p.saturating_sub(1)
                }] as char,
            );
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typing_finishes_with_original_command() {
        let mut g = Ghost::new(42);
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
    fn markers_not_printed() {
        let mut g = Ghost::new(1);
        g.explicit("a@@b");
        assert_eq!(
            g.events
                .iter()
                .filter(|e| matches!(e, Keystroke::Char(_)))
                .count(),
            2
        );
    }
}
