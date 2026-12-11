use std::path::{Path, PathBuf};

use cyber_core::chips::{self, Listed, Problem, Unreadable};
use cyber_core::config::Config;
use cyber_core::hooks;

use crate::data::Fix;
use crate::loadout_edit::Editor;

pub const CAP_BYTES: u64 = chips::CAP;

pub const NEAR_PERCENT: u64 = 90;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Fits,
    OverCap,
    Empty,
    Unreadable(&'static str),
    BadName,
    ChangedOnDisk,
    Unsaved,
}

impl State {
    pub fn words(&self) -> String {
        match self {
            State::Fits => "Fits".to_owned(),
            State::OverCap => "Over the cap".to_owned(),
            State::Empty => "Unreadable: empty".to_owned(),
            State::Unreadable(why) => format!("Unreadable: {why}"),
            State::BadName => "Bad name".to_owned(),
            State::ChangedOnDisk => "Changed on disk".to_owned(),
            State::Unsaved => "Unsaved".to_owned(),
        }
    }

    pub fn line(&self) -> Option<String> {
        match self {
            State::Fits | State::Unsaved => None,
            State::OverCap => Some(format!(
                "Over the {}-byte cap; sessions get none of it",
                grouped(CAP_BYTES)
            )),
            other => Some(other.words()),
        }
    }

    pub fn is_problem(&self) -> bool {
        !matches!(self, State::Fits | State::ChangedOnDisk | State::Unsaved)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    Ok,
    Near,
    Over,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChipRow {
    pub name: String,
    pub letter: char,
    pub heading: Option<String>,
    pub bytes: u64,
    pub state: State,
    pub path: PathBuf,
    pub defaults: Vec<String>,
    pub can_open: bool,
}

pub fn is_regular_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file())
}

impl ChipRow {
    pub fn cap_health(&self) -> Health {
        health(self.bytes, chips::CAP)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoadoutData {
    pub folder: PathBuf,
    pub on: bool,
    pub chips: Vec<ChipRow>,
    pub create: Option<Fix>,
}

pub fn health(used: u64, limit: u64) -> Health {
    if used > limit {
        Health::Over
    } else if used * 100 > limit * NEAR_PERCENT {
        Health::Near
    } else {
        Health::Ok
    }
}

pub use cyber_core::chips::grouped;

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
            defaults: Vec::new(),
            can_open: false,
            name: e.name.clone(),
        });
    }
    rows.sort_by(|a, b| a.name.cmp(&b.name));
    rows
}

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
    let defaults = Config::load_quiet_in(home)
        .map(|c| c.remember.chip_defaults)
        .unwrap_or_default();
    let mut chips = rows(&listed, &folder);
    for row in &mut chips {
        row.defaults = default_scopes(&defaults, &row.name);
    }
    LoadoutData {
        folder,
        on: true,
        chips,
        create: None,
    }
}

pub fn default_scopes(entries: &[String], chip: &str) -> Vec<String> {
    entries
        .iter()
        .filter(|e| chips::entry_problem(e).is_none())
        .filter_map(|entry| {
            let (scope, named) = entry.rsplit_once('=')?;
            if chips::name(named.trim()).as_deref() != Some(chip) {
                return None;
            }
            let scope = scope.trim();
            Some(match scope.strip_prefix("profile:") {
                Some(profile) => format!("the {profile} profile"),
                None => short_folder(scope.strip_prefix("project:").unwrap_or(scope)),
            })
        })
        .collect()
}

fn short_folder(folder: &str) -> String {
    let parts: Vec<&str> = folder
        .split('/')
        .filter(|p| !p.is_empty() && *p != "~")
        .collect();
    parts[parts.len().saturating_sub(2)..].join("/")
}

pub fn default_words(scopes: &[String]) -> Option<String> {
    let shown: Vec<&str> = scopes.iter().take(2).map(String::as_str).collect();
    if shown.is_empty() {
        return None;
    }
    let mut out = format!("Default for {}", shown.join(", "));
    if scopes.len() > 2 {
        out.push_str(&format!(" and {} more", scopes.len() - 2));
    }
    Some(out)
}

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
                defaults: Vec::new(),
            }
        })
        .collect()
}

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
                "Unreadable: empty",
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
