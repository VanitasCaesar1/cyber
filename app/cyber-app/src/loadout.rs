//! What the Loadout shows, read through `cyber_core::chips` (`docs/designs/chips.md`): the
//! chips folder's entries, each with its first heading, its size against the 9 000-byte cap
//! (the one limit desktop.md shows), and its state in words.
//!
//! This file only reads: it lists the chips and decides each socket's state. Editing and saving
//! a chip is `loadout_edit.rs`, which writes through `cyber_core::chips::write` and `undo`
//! and nothing else. The skills a chip names and the Scorecard are not here.

use std::path::{Path, PathBuf};

use cyber_core::chips::{self, Listed, Problem, Unreadable};
use cyber_core::hooks;

use crate::data::Fix;
use crate::loadout_edit::Editor;

/// The most bytes a chip may hold (`cyber_core::chips::CAP`), as the number the board prints.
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
    /// The editor holds changes to this chip, and the file's bytes are no longer the bytes the
    /// editor opened.
    ChangedOnDisk,
    /// The editor holds changes to this chip (or a new chip that is not written yet).
    Unsaved,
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
            State::ChangedOnDisk => "Changed on disk".to_owned(),
            State::Unsaved => "Unsaved".to_owned(),
        }
    }

    /// A chip no agent can be given.
    pub fn is_problem(&self) -> bool {
        !matches!(self, State::Fits | State::ChangedOnDisk | State::Unsaved)
    }
}

/// How full a limit is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    Ok,
    Near,
    Over,
}

/// One chip: a row of `cyber chip list`, plus what the app adds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChipRow {
    pub name: String,
    /// The name's first letter in upper case, from the name alone (desktop.md, "Telling chips
    /// apart"), so it never changes when another chip is added or removed.
    pub letter: char,
    /// The chip's first `# ` heading.
    pub heading: Option<String>,
    pub bytes: u64,
    pub state: State,
    pub path: PathBuf,
    /// The file is a regular file, so "Open in editor" may be offered. A link is not: the
    /// system opens what a link points to, which could be an app or a script, and cyber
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
}

/// Everything the Loadout draws.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoadoutData {
    /// `$CYBER_HOME/chips`.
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

/// The state a socket prints: the file's own, with the editor's changes over it. The first that
/// holds, as desktop.md lists them: bad name, unreadable, changed on disk, over the cap, unsaved,
/// fits. A socket judges the file on disk, so its size and state change when a save lands, not
/// as the person types.
pub fn socket_state(disk: &State, editor: Option<&Editor>) -> State {
    let dirty = editor.is_some_and(Editor::dirty);
    match disk {
        State::BadName | State::Unreadable(_) => disk.clone(),
        _ if dirty && editor.is_some_and(|e| e.changed_on_disk) => State::ChangedOnDisk,
        State::OverCap => State::OverCap,
        _ if dirty => State::Unsaved,
        other => other.clone(),
    }
}

/// The board's rows: the chips folder's, and the new chips being written that have no file yet,
/// by name.
pub fn board(data: &LoadoutData, editors: &[Editor]) -> Vec<ChipRow> {
    let mut rows = data.chips.clone();
    for e in editors.iter().filter(|e| e.is_new()) {
        if rows.iter().any(|r| r.name == e.name) {
            continue;
        }
        rows.push(ChipRow {
            letter: letter_for(&e.name),
            heading: None,
            bytes: 0,
            state: State::Unsaved,
            path: data.folder.join(format!("{}.md", e.name)),
            can_open: false,
            name: e.name.clone(),
        });
    }
    rows.sort_by(|a, b| a.name.cmp(&b.name));
    rows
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
    let chips = rows(&listed, &folder);
    LoadoutData {
        folder,
        on: true,
        chips,
        create: None,
    }
}

/// The rows for a listing.
pub fn rows(listed: &[Listed], folder: &Path) -> Vec<ChipRow> {
    listed
        .iter()
        .map(|l| {
            let letter = letter_for(&l.name);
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

/// The name's first letter or digit in upper case, or `?` when it has none. It comes from the
/// name alone, so two chips can share a letter; the name tells them apart (desktop.md).
pub fn letter_for(name: &str) -> char {
    name.chars()
        .find(|c| c.is_ascii_alphanumeric())
        .map_or('?', |c| c.to_ascii_uppercase())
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
    fn a_letter_comes_from_the_name_alone() {
        let l = [
            listed("craft", 10, None),
            listed("cheat", 10, None),
            listed("architect", 10, None),
            listed("cc", 10, None),
        ];
        let r = rows(&l, Path::new("/h/chips"));
        let letters: String = r.iter().map(|c| c.letter).collect();
        // Each takes its own first letter, whatever the others are: craft and cheat share C.
        assert_eq!(letters, "CCAC");
        assert_eq!(rows(&l[1..2], Path::new("/h/chips"))[0].letter, 'C');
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
        let r = rows(&l, Path::new("/h/chips"));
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
        assert_eq!(r[5].path, Path::new("/h/chips/g.md"));
    }

    #[test]
    fn a_home_with_no_chips_folder_is_off_and_names_the_command_that_makes_it() {
        let d = load(Path::new("/nonexistent-cyber-home"));
        assert!(!d.on);
        assert!(d.chips.is_empty());
        assert_eq!(
            d.create.unwrap().command,
            "mkdir /nonexistent-cyber-home/chips"
        );
    }
}
