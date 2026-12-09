//! What the Loadout shows, read through `hippo_core::chips` (`docs/designs/chips.md`): the
//! chips folder's entries, each with its first heading, its size against the 9 000-byte cap,
//! its state in words, and how much of Claude Code's 10 000-character hook limit its delivery
//! takes.
//!
//! Read-only: the app lists, shows and opens a chip, and writes none. Editing and saving a
//! chip, glyphs, the other agents' limits, the skills a chip names and the Scorecard are not
//! here.

use std::path::{Path, PathBuf};

use hippo_core::chips::{self, Chip, Listed, Problem, Unreadable};
use hippo_core::hooks;

use crate::data::Fix;

/// The most characters Claude Code takes from one string of a hook's output
/// (chips.md, "Claude Code's output limit"). A longer string is saved to a file and the agent
/// gets a preview, so a chip is delivered whole only below it.
pub const CLAUDE_CODE_LIMIT: usize = 10_000;

/// The most bytes a chip may hold (`hippo_core::chips::CAP`), as the number the board prints.
pub const CAP_BYTES: u64 = chips::CAP;

/// Past this share of a limit the fraction carries a warning.
pub const NEAR_PERCENT: u64 = 90;

/// A chip's state, in the order chips.md's `list` decides it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// Readable, within the cap: every agent can be given it.
    Fits,
    /// Larger than the cap: no agent is given it.
    OverCap,
    /// No text, or only whitespace.
    Empty,
    /// Not a regular file, not UTF-8, or not readable; why, in words.
    Unreadable(&'static str),
    /// The file name is not a chip name, so no prompt can name it.
    BadName,
}

impl State {
    /// The words printed on the socket. Never colour alone.
    pub fn words(&self) -> String {
        match self {
            State::Fits => "Fits".to_owned(),
            State::OverCap => "Over the cap".to_owned(),
            State::Empty => "Empty".to_owned(),
            State::Unreadable(why) => format!("Unreadable: {why}"),
            State::BadName => "Bad name".to_owned(),
        }
    }

    /// A chip no agent can be given.
    pub fn is_problem(&self) -> bool {
        *self != State::Fits
    }
}

/// How full a limit is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    Ok,
    Near,
    Over,
}

/// One chip: a row of `hippo chip list`, plus what the app adds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChipRow {
    pub name: String,
    /// The name's first letter in upper case, or the first one no earlier chip uses.
    pub letter: char,
    /// The chip's first `# ` heading.
    pub heading: Option<String>,
    pub bytes: u64,
    pub state: State,
    /// The characters of what Claude Code is given (header, blank line, text); none when the
    /// chip is not delivered.
    pub delivered_chars: Option<usize>,
    pub path: PathBuf,
    /// The file is a regular file, so "Open in editor" may be offered. A link is not: the
    /// system opens what a link points to, which could be an app or a script, and hippo
    /// itself refuses a chip that is a link (chips.md).
    pub can_open: bool,
}

/// Whether `path` itself, not what a link there points to, is a regular file.
pub fn is_regular_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file())
}

impl ChipRow {
    /// The cap's health for this chip.
    pub fn cap_health(&self) -> Health {
        health(self.bytes, chips::CAP)
    }

    /// Claude Code's limit's health, when the chip is delivered.
    pub fn claude_health(&self) -> Option<Health> {
        self.delivered_chars
            .map(|c| health(c as u64, CLAUDE_CODE_LIMIT as u64))
    }
}

/// Everything the Loadout draws.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoadoutData {
    /// `$HIPPO_HOME/chips`.
    pub folder: PathBuf,
    /// The folder exists, which is what turns chips on.
    pub on: bool,
    pub chips: Vec<ChipRow>,
    /// The command that creates the folder, when there is none.
    pub create: Option<Fix>,
}

/// Fraction health: near above 90% of the limit, over above the limit.
pub fn health(used: u64, limit: u64) -> Health {
    if used > limit {
        Health::Over
    } else if used * 100 > limit * NEAR_PERCENT {
        Health::Near
    } else {
        Health::Ok
    }
}

/// `3 412`: digits in groups of three with a space, as chips.md writes byte counts.
pub fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// Reads the chips folder of `home`.
pub fn load(home: &Path) -> LoadoutData {
    let folder = chips::dir(home);
    let Some(listed) = chips::list(home) else {
        let command = format!("mkdir {}", hooks::shell_quote(&folder.to_string_lossy()));
        return LoadoutData {
            folder,
            on: false,
            chips: Vec::new(),
            create: Some(Fix {
                label: "Create the chips folder".to_owned(),
                command,
            }),
        };
    };
    let chips = rows(&listed, &folder, |name| {
        chips::read(home, name)
            .ok()
            .map(|c: Chip| c.delivered().chars().count())
    });
    LoadoutData {
        folder,
        on: true,
        chips,
        create: None,
    }
}

/// The rows for a listing. `delivered` says how many characters a chip is delivered as, for the
/// chips that can be.
pub fn rows(
    listed: &[Listed],
    folder: &Path,
    delivered: impl Fn(&str) -> Option<usize>,
) -> Vec<ChipRow> {
    let mut used: Vec<char> = Vec::new();
    listed
        .iter()
        .map(|l| {
            let letter = letter_for(&l.name, &used);
            used.push(letter);
            let state = match l.problem {
                None => State::Fits,
                Some(Problem::OverCap) => State::OverCap,
                Some(Problem::BadName) => State::BadName,
                Some(Problem::Unreadable(Unreadable::Empty)) => State::Empty,
                Some(Problem::Unreadable(Unreadable::NotRegular)) => {
                    State::Unreadable("not a regular file")
                }
                Some(Problem::Unreadable(Unreadable::NotUtf8)) => {
                    State::Unreadable("not UTF-8 text")
                }
                Some(Problem::Unreadable(Unreadable::Failed)) => {
                    State::Unreadable("could not be read")
                }
            };
            let path = folder.join(format!("{}.md", l.name));
            ChipRow {
                delivered_chars: (state == State::Fits).then(|| delivered(&l.name)).flatten(),
                can_open: is_regular_file(&path),
                name: l.name.clone(),
                letter,
                heading: l.heading.clone(),
                bytes: l.bytes,
                state,
                path,
            }
        })
        .collect()
}

/// The name's first letter in upper case; when an earlier chip has it, the first letter of the
/// name no earlier chip has. A name with no such letter takes its first one anyway, and a name
/// that does not start with a letter or digit takes `?`.
pub fn letter_for(name: &str, used: &[char]) -> char {
    let up = |c: char| c.to_ascii_uppercase();
    let mut letters = name.chars().filter(|c| c.is_ascii_alphanumeric()).map(up);
    let first = letters.next();
    match first {
        None => '?',
        Some(f) if !used.contains(&f) => f,
        Some(f) => name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(up)
            .find(|c| !used.contains(c))
            .unwrap_or(f),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(name: &str, bytes: u64, problem: Option<Problem>) -> Listed {
        Listed {
            name: name.to_owned(),
            heading: Some(name.to_owned()),
            bytes,
            problem,
        }
    }

    #[test]
    fn byte_counts_are_grouped_as_chips_md_writes_them() {
        assert_eq!(grouped(9_000), "9 000");
        assert_eq!(grouped(412), "412");
        assert_eq!(grouped(1_234_567), "1 234 567");
    }

    #[test]
    fn a_fraction_is_near_above_ninety_percent_and_over_above_the_limit() {
        assert_eq!(health(8_100, 9_000), Health::Ok);
        assert_eq!(health(8_101, 9_000), Health::Near);
        assert_eq!(health(9_000, 9_000), Health::Near);
        assert_eq!(health(9_001, 9_000), Health::Over);
    }

    #[test]
    fn a_letter_is_the_names_first_unless_an_earlier_chip_has_it() {
        let l = [
            listed("craft", 10, None),
            listed("cheat", 10, None),
            listed("architect", 10, None),
            listed("cc", 10, None),
        ];
        let r = rows(&l, Path::new("/h/chips"), |_| None);
        let letters: String = r.iter().map(|c| c.letter).collect();
        // craft takes C; cheat's first letter C is taken, so H; architect takes A; cc has only C
        // and C is taken, so it keeps C.
        assert_eq!(letters, "CHAC");
    }

    #[test]
    fn each_problem_is_a_state_in_words() {
        let l = [
            listed("a", 9_001, Some(Problem::OverCap)),
            listed("b", 0, Some(Problem::Unreadable(Unreadable::Empty))),
            listed("c", 4, Some(Problem::Unreadable(Unreadable::NotUtf8))),
            listed("d", 4, Some(Problem::Unreadable(Unreadable::NotRegular))),
            listed("e_f", 4, Some(Problem::BadName)),
            listed("g", 400, None),
        ];
        let r = rows(&l, Path::new("/h/chips"), |_| Some(430));
        let words: Vec<String> = r.iter().map(|c| c.state.words()).collect();
        assert_eq!(
            words,
            [
                "Over the cap",
                "Empty",
                "Unreadable: not UTF-8 text",
                "Unreadable: not a regular file",
                "Bad name",
                "Fits"
            ]
        );
        assert!(r[..5].iter().all(|c| c.delivered_chars.is_none()));
        assert_eq!(r[5].delivered_chars, Some(430));
        assert_eq!(r[5].path, Path::new("/h/chips/g.md"));
    }

    #[test]
    fn a_home_with_no_chips_folder_is_off_and_names_the_command_that_makes_it() {
        let d = load(Path::new("/nonexistent-hippo-home"));
        assert!(!d.on);
        assert!(d.chips.is_empty());
        assert_eq!(
            d.create.unwrap().command,
            "mkdir /nonexistent-hippo-home/chips"
        );
    }
}
