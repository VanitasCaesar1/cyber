use std::time::Duration;

use crate::tokens::motion::{ARRIVE, NAME};

pub const STILL: &str = "Your agents remember.";
pub const FALLBACK: [&str; 3] = ["Claude Code", "Codex", "Cursor"];
pub const MOST: usize = 3;

const LEAST_WAIT: f32 = 0.004;
const ROLLS_AT_MOST: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub struct Typer {
    names: Vec<String>,
    next: Option<Vec<String>>,
    index: usize,
    at: f32,
}

impl Default for Typer {
    fn default() -> Self {
        Typer {
            names: FALLBACK.iter().map(|n| (*n).to_owned()).collect(),
            next: None,
            index: 0,
            at: -(ARRIVE.enter + 2.0 * ARRIVE.gap),
        }
    }
}

impl Typer {
    pub fn seek(mut self, index: usize, secs: f32) -> Typer {
        self.index = index % self.names.len();
        self.at = secs;
        self
    }

    pub fn name(&self) -> &str {
        &self.names[self.index]
    }

    pub fn names(&self) -> &[String] {
        &self.names
    }

    pub fn offer(&mut self, names: Vec<String>) {
        if names.is_empty() || names == self.names {
            return;
        }
        self.next = Some(names);
    }

    fn letters(&self) -> usize {
        self.name().chars().count()
    }

    fn typed_in(&self) -> f32 {
        self.letters() as f32 * NAME.letter_in
    }

    fn held_until(&self) -> f32 {
        self.typed_in() + NAME.hold
    }

    fn span(&self) -> f32 {
        self.held_until() + self.letters() as f32 * NAME.letter_out
    }

    fn visible(&self) -> usize {
        let n = self.letters();
        if self.at < self.typed_in() {
            (self.at / NAME.letter_in) as usize
        } else if self.at < self.held_until() {
            n
        } else {
            n.saturating_sub(((self.at - self.held_until()) / NAME.letter_out) as usize)
        }
    }

    pub fn typing(&self) -> bool {
        self.at < self.typed_in() || self.at >= self.held_until()
    }

    pub fn shown(&self) -> &str {
        let name = self.name();
        match name.char_indices().nth(self.visible()) {
            Some((end, _)) => &name[..end],
            None => name,
        }
    }

    fn roll(&mut self) {
        match self.next.take() {
            Some(names) => {
                let same = names.len() > 1 && names[0] == self.name();
                self.index = usize::from(same);
                self.names = names;
            }
            None => self.index = (self.index + 1) % self.names.len(),
        }
    }

    pub fn advance(&mut self, secs: f32) -> bool {
        let before = (self.index, self.visible(), self.typing());
        self.at += secs;
        let mut rolls = 0;
        while self.at >= self.span() {
            self.at -= self.span();
            self.roll();
            rolls += 1;
            if rolls == ROLLS_AT_MOST {
                self.at = 0.0;
                break;
            }
        }
        rolls > 0 || before != (self.index, self.visible(), self.typing())
    }

    pub fn wait(&self) -> Duration {
        let left = if self.at < 0.0 {
            -self.at
        } else if self.at < self.typed_in() {
            NAME.letter_in - self.at % NAME.letter_in
        } else if self.at < self.held_until() {
            self.held_until() - self.at
        } else {
            NAME.letter_out - (self.at - self.held_until()) % NAME.letter_out
        };
        Duration::from_secs_f32(left.max(LEAST_WAIT))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(t: &mut Typer, secs: f32) {
        let mut left = secs;
        while left > 0.0 {
            let step = left.min(0.001);
            t.advance(step);
            left -= step;
        }
    }

    fn at_zero() -> Typer {
        Typer::default().seek(0, 0.0)
    }

    #[test]
    fn it_types_a_letter_every_55_ms_holds_1_6_s_and_erases_a_letter_every_26_ms() {
        let mut t = at_zero();
        assert_eq!(t.shown(), "");
        run(&mut t, 0.056);
        assert_eq!(t.shown(), "C");
        run(&mut t, 0.055 * 5.0);
        assert_eq!(t.shown(), "Claude");
        run(&mut t, 0.055 * 5.0);
        assert_eq!(t.shown(), "Claude Code");
        assert!(!t.typing());
        run(&mut t, 1.5);
        assert_eq!(t.shown(), "Claude Code");
        run(&mut t, 0.15);
        assert!(t.typing());
        assert!(t.shown().len() < "Claude Code".len());
        run(&mut t, 0.026 * 11.0);
        assert_eq!(t.name(), "Codex");
        assert_eq!(t.shown(), "");
    }

    #[test]
    fn it_cycles_the_names_it_was_given_and_waits_for_the_name_to_end_to_swap() {
        let mut t = at_zero();
        run(&mut t, 0.5);
        t.offer(vec!["Codex".to_owned(), "Gemini CLI".to_owned()]);
        assert_eq!(t.name(), "Claude Code");
        run(&mut t, 2.2);
        assert_eq!(t.names(), ["Codex", "Gemini CLI"]);
        assert_eq!(t.name(), "Codex");
        let mut seen = Vec::new();
        for _ in 0..4 {
            seen.push(t.name().to_owned());
            run(&mut t, 0.055 * 12.0 + 1.6 + 0.026 * 12.0);
        }
        assert!(seen.contains(&"Gemini CLI".to_owned()), "{seen:?}");
    }

    #[test]
    fn a_name_that_ends_the_list_does_not_repeat_the_one_just_shown() {
        let mut t = at_zero();
        t.offer(vec!["Claude Code".to_owned(), "Codex".to_owned()]);
        run(&mut t, 0.055 * 11.0 + 1.6 + 0.026 * 11.0 + 0.01);
        assert_eq!(t.name(), "Codex");
    }

    #[test]
    fn it_waits_out_the_arrival_before_the_first_letter_and_never_waits_zero() {
        let mut t = Typer::default();
        assert_eq!(t.shown(), "");
        assert!(t.wait() > Duration::from_millis(300));
        run(&mut t, 0.2);
        assert_eq!(t.shown(), "");
        assert!(t.wait() >= Duration::from_millis(4));
    }

    #[test]
    fn a_long_gap_rolls_at_most_a_few_names_and_never_loops() {
        let mut t = at_zero();
        assert!(t.advance(10_000.0));
        assert!(t.at < t.span());
    }
}
