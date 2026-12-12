use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::error::{Error, Result};
use crate::hook_log::IdSource;
use crate::scorecard::Arm;
use crate::util::write_atomic_relaxed;

mod count;
mod diff;
mod edit;

pub use count::{session_chip, session_runs, session_since, stats, How, SessionChip, Stats};
pub use diff::{unified as unified_diff, Diff};
pub use edit::{
    check_name, check_on, check_text, digest, read_for_edit, read_source, turn_on, undo, undo_dir,
    undo_record, write, Editable, Expected, Undo, UndoStatus, UndoView, Undone, WriteError,
    Written, EDIT_MAX,
};

pub const CAP: u64 = 9_000;
pub const MAX_NAME: usize = 32;
pub const KEEP_DAYS: u64 = 90;
const LISTED_IN_MISS: usize = 10;

pub fn dir(home: &Path) -> PathBuf {
    home.join("chips")
}

pub fn on(home: &Path) -> bool {
    dir(home).is_dir()
}

pub fn name(name: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    let b = lower.as_bytes();
    let ok = !b.is_empty()
        && b.len() <= MAX_NAME
        && b[0].is_ascii_lowercase()
        && b[1..]
            .iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-');
    ok.then_some(lower)
}

pub fn named_in(prompt: &str) -> Option<String> {
    let line = prompt
        .lines()
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .find(|l| !l.trim_matches([' ', '\t']).is_empty())?;
    let rest = line.trim_start_matches([' ', '\t']);
    let key = rest.get(..5)?;
    if !key.eq_ignore_ascii_case("chip:") {
        return None;
    }
    name(rest[5..].trim_matches([' ', '\t']))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chip {
    pub name: String,
    pub text: String,
}

impl Chip {
    pub fn delivered(&self) -> String {
        format!("cyber chip: {}\n\n{}", self.name, self.text)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unreadable {
    NotRegular,
    Empty,
    NotUtf8,
    Failed,
}

impl Unreadable {
    fn says(self) -> &'static str {
        match self {
            Unreadable::NotRegular => "is not a regular file",
            Unreadable::Empty => "is empty",
            Unreadable::NotUtf8 => "is not UTF-8 text",
            Unreadable::Failed => "could not be read",
        }
    }

    fn fix(self, name: &str) -> String {
        let path = format!("$CYBER_HOME/chips/{name}.md");
        match self {
            Unreadable::NotRegular => format!("Make {path} a plain file."),
            Unreadable::Empty => format!("Write the chip into {path}."),
            Unreadable::NotUtf8 => format!("Save {path} as UTF-8 text."),
            Unreadable::Failed => format!("Check that you can read {path}."),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Miss {
    NoSuchChip,
    OverCap { bytes: u64 },
    Unreadable(Unreadable),
}

pub fn read(home: &Path, name: &str) -> std::result::Result<Chip, Miss> {
    let name = self::name(name).ok_or(Miss::NoSuchChip)?;
    let path = dir(home).join(format!("{name}.md"));
    let mut file = match open(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(Miss::NoSuchChip),
        Err(e) if is_link(&e, &path) => return Err(Miss::Unreadable(Unreadable::NotRegular)),
        Err(_) => return Err(Miss::Unreadable(Unreadable::Failed)),
    };
    let meta = file
        .metadata()
        .map_err(|_| Miss::Unreadable(Unreadable::Failed))?;
    if !meta.is_file() {
        return Err(Miss::Unreadable(Unreadable::NotRegular));
    }
    if meta.len() > CAP {
        return Err(Miss::OverCap { bytes: meta.len() });
    }
    let mut bytes = Vec::with_capacity(usize::try_from(meta.len()).unwrap_or(0));
    (&mut file)
        .take(CAP + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Miss::Unreadable(Unreadable::Failed))?;
    if bytes.len() as u64 > CAP {
        return Err(Miss::OverCap {
            bytes: bytes.len() as u64,
        });
    }
    let text = String::from_utf8(bytes).map_err(|_| Miss::Unreadable(Unreadable::NotUtf8))?;
    if text.trim().is_empty() {
        return Err(Miss::Unreadable(Unreadable::Empty));
    }
    Ok(Chip { name, text })
}

fn open(path: &Path) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(not(unix))]
    {
        if fs::symlink_metadata(path)?.file_type().is_symlink() {
            return Err(io::Error::other("symbolic link"));
        }
    }
    options.open(path)
}

fn is_link(err: &io::Error, path: &Path) -> bool {
    #[cfg(unix)]
    if err.raw_os_error() == Some(libc::ELOOP) {
        return true;
    }
    let _ = err;
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

pub fn miss_line(asked: &str, miss: Miss, listed: &[String]) -> String {
    match miss {
        Miss::NoSuchChip => {
            let who = match name(asked) {
                Some(n) => format!("no chip named {n}"),
                None => "no chip by that name".to_owned(),
            };
            let chips = if listed.is_empty() {
                "none".to_owned()
            } else if listed.len() > LISTED_IN_MISS {
                format!(
                    "{} and {} more",
                    listed[..LISTED_IN_MISS].join(", "),
                    listed.len() - LISTED_IN_MISS
                )
            } else {
                listed.join(", ")
            };
            format!("cyber: {who}. Chips: {chips} (cyber chip list).")
        }
        Miss::OverCap { bytes } => {
            let n = name(asked).unwrap_or_default();
            format!(
                "cyber: chip {n} is {} bytes, over the {}-byte cap; not loaded. Shorten $CYBER_HOME/chips/{n}.md.",
                grouped(bytes),
                grouped(CAP)
            )
        }
        Miss::Unreadable(u) => {
            let n = name(asked).unwrap_or_default();
            format!("cyber: chip {n} {}; not loaded. {}", u.says(), u.fix(&n))
        }
    }
}

pub fn refusal_line(had: &str, asked: &str) -> String {
    format!(
        "cyber: this session already has chip {had}. Start a new session with \"chip: {asked}\"."
    )
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    OverCap,
    Unreadable(Unreadable),
    BadName,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    pub heading: Option<String>,
    pub bytes: u64,
    pub problem: Option<Problem>,
}

pub fn list(home: &Path) -> Option<Vec<Listed>> {
    let entries = fs::read_dir(dir(home)).ok()?;
    let mut out = Vec::new();
    for e in entries.flatten() {
        let file = e.file_name();
        let Some(file) = file.to_str() else { continue };
        let Some(stem) = file.strip_suffix(".md") else {
            continue;
        };
        if file.starts_with('.') {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(e.path()) else {
            continue;
        };
        if meta.is_dir() {
            continue;
        }
        let entry = match name(stem) {
            None => Listed {
                name: stem.to_owned(),
                heading: None,
                bytes: meta.len(),
                problem: Some(Problem::BadName),
            },
            Some(n) => match read(home, &n) {
                Ok(chip) => Listed {
                    heading: heading(&chip.text),
                    bytes: chip.text.len() as u64,
                    name: n,
                    problem: None,
                },
                Err(Miss::OverCap { bytes }) => Listed {
                    name: n,
                    heading: None,
                    bytes,
                    problem: Some(Problem::OverCap),
                },
                Err(Miss::Unreadable(u)) => Listed {
                    name: n,
                    heading: None,
                    bytes: meta.len(),
                    problem: Some(Problem::Unreadable(u)),
                },
                Err(Miss::NoSuchChip) => continue,
            },
        };
        out.push(entry);
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Some(out)
}

pub fn deliverable(home: &Path) -> Vec<String> {
    list(home)
        .unwrap_or_default()
        .into_iter()
        .filter(|l| l.problem.is_none())
        .map(|l| l.name)
        .collect()
}

fn heading(text: &str) -> Option<String> {
    text.lines()
        .find_map(|l| l.strip_prefix("# "))
        .map(|h| h.trim().to_owned())
        .filter(|h| !h.is_empty())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Via {
    Named,
    Default,
    HeldOut,
    OverCap,
    Unreadable,
    NoSuchChip,
    None,
    Resumed,
}

impl Via {
    pub fn of_miss(miss: Miss) -> Via {
        match miss {
            Miss::NoSuchChip => Via::NoSuchChip,
            Miss::OverCap { .. } => Via::OverCap,
            Miss::Unreadable(_) => Via::Unreadable,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum From {
    Env,
    Project,
    Profile,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chip: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<Via>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<From>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held_out: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arm: Option<Arm>,
}

pub fn state_dir(home: &Path) -> PathBuf {
    crate::context::topic::dir(home).join("chips")
}

pub fn state_path(home: &Path, session: &str) -> PathBuf {
    state_dir(home).join(format!("{}.json", crate::adapters::dsh::id_part(session)))
}

impl State {
    pub fn load(home: &Path, session: &str) -> Option<State> {
        let bytes = fs::read(state_path(home, session)).ok()?;
        let state: State = serde_json::from_slice(&bytes).ok()?;
        let held_ok = state
            .held_out
            .as_deref()
            .is_none_or(|held| name(held).as_deref() == Some(held));
        if !held_ok {
            return None;
        }
        match &state.chip {
            Some(chip) => (name(chip).as_deref() == Some(chip.as_str())).then_some(state),
            None => state.via.is_some().then_some(state),
        }
    }

    pub fn save(&self, home: &Path, session: &str, id: &IdSource) -> Result<bool> {
        if *id == IdSource::Generated {
            return Ok(false);
        }
        let d = state_dir(home);
        fs::create_dir_all(&d).map_err(|e| Error::io_at(&d, e))?;
        write_atomic_relaxed(&state_path(home, session), &serde_json::to_vec(self)?)?;
        Ok(true)
    }
}

pub const ENV_VAR: &str = "CYBER_CHIP";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Names {
    Chip,
    Loadout,
}

impl Names {
    pub fn word(self) -> &'static str {
        match self {
            Names::Chip => "chip",
            Names::Loadout => "loadout",
        }
    }

    fn no_separator(self) -> &'static str {
        match self {
            Names::Chip => "it has no `=` before the chip",
            Names::Loadout => "it has no `=` before the loadout",
        }
    }

    fn not_a_name(self) -> &'static str {
        match self {
            Names::Chip => "the chip is not a chip name",
            Names::Loadout => "the loadout is not a loadout name",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Profile { profile: String, name: String },
    Project { folder: PathBuf, name: String },
}

pub fn entry_problem(entry: &str) -> Option<&'static str> {
    entry_problem_for(Names::Chip, entry)
}

pub fn entry_problem_for(names: Names, entry: &str) -> Option<&'static str> {
    parse_entry(names, entry, Some(Path::new("/"))).err()
}

pub fn normalise_entry(entry: &str) -> std::result::Result<String, &'static str> {
    normalise_entry_for(Names::Chip, entry)
}

pub fn normalise_entry_for(names: Names, entry: &str) -> std::result::Result<String, &'static str> {
    let entry = entry.trim();
    parse_entry(names, entry, Some(Path::new("/")))?;
    let (scope, named) = entry.rsplit_once('=').expect("parsed, so it has an '='");
    let named = name(named.trim()).expect("parsed, so it is a name");
    Ok(format!("{}={named}", scope.trim_end()))
}

fn parse_entry(
    names: Names,
    entry: &str,
    home: Option<&Path>,
) -> std::result::Result<Entry, &'static str> {
    let (scope, named) = entry.trim().rsplit_once('=').ok_or(names.no_separator())?;
    let name = name(named.trim()).ok_or(names.not_a_name())?;
    let scope = scope.trim();
    if let Some(profile) = scope.strip_prefix("profile:") {
        let ok = !profile.is_empty()
            && profile
                .chars()
                .all(|c| !c.is_whitespace() && !c.is_control() && c != '/' && c != '=');
        return if ok {
            Ok(Entry::Profile {
                profile: profile.to_owned(),
                name,
            })
        } else {
            Err("the profile is empty or not a profile name")
        };
    }
    if let Some(folder) = scope.strip_prefix("project:") {
        let expanded = crate::config::expand_tilde_in(folder, home)
            .ok_or("the folder starts with ~ and there is no home folder")?;
        if !(folder.starts_with("~/") || folder.starts_with('/')) || !expanded.is_absolute() {
            return Err("the folder is not absolute");
        }
        if expanded
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err("the folder has a `..`");
        }
        return Ok(Entry::Project {
            folder: expanded,
            name,
        });
    }
    Err("it starts with neither `profile:` nor `project:`")
}

pub fn parse_entries(entries: &[String], home: Option<&Path>) -> Vec<Entry> {
    parse_entries_for(Names::Chip, entries, home)
}

pub fn parse_entries_for(names: Names, entries: &[String], home: Option<&Path>) -> Vec<Entry> {
    entries
        .iter()
        .filter_map(|e| parse_entry(names, e, home).ok())
        .collect()
}

pub fn env_chip(value: Option<std::ffi::OsString>) -> Option<String> {
    let value = value?.into_string().ok()?;
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

pub fn default_for(
    entries: &[Entry],
    profile: &str,
    folder: &Path,
    env: Option<&str>,
) -> Option<(String, From)> {
    if let Some(chip) = env {
        return Some((chip.to_owned(), From::Env));
    }
    scoped_default(entries, profile, folder).map(|(name, scope)| {
        let from = match scope {
            Scope::Project => From::Project,
            Scope::Profile => From::Profile,
        };
        (name, from)
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Project,
    Profile,
}

pub fn scoped_default(entries: &[Entry], profile: &str, folder: &Path) -> Option<(String, Scope)> {
    let real = std::cell::OnceCell::new();
    let holds = |entry: &Path| {
        folder.starts_with(entry) || {
            let folder = real.get_or_init(|| fs::canonicalize(folder).ok());
            matches!((folder, fs::canonicalize(entry)), (Some(f), Ok(e)) if f.starts_with(&e))
        }
    };
    let project = entries
        .iter()
        .filter_map(|e| match e {
            Entry::Project { folder: f, name } if holds(f) => Some((f.components().count(), name)),
            _ => None,
        })
        .max_by_key(|(depth, _)| *depth);
    if let Some((_, name)) = project {
        return Some((name.clone(), Scope::Project));
    }
    entries.iter().find_map(|e| match e {
        Entry::Profile { profile: p, name } if p == profile => Some((name.clone(), Scope::Profile)),
        _ => None,
    })
}

pub fn sweep(home: &Path, now: SystemTime) {
    edit::sweep_writes(home, now);
    let Ok(entries) = fs::read_dir(state_dir(home)) else {
        return;
    };
    let limit = Duration::from_secs(KEEP_DAYS * 86_400);
    for e in entries.flatten() {
        if e.file_name().to_string_lossy().starts_with('.')
            || !e.file_type().is_ok_and(|t| t.is_file())
        {
            continue;
        }
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|age| age > limit);
        if old {
            let _ = fs::remove_file(e.path());
        }
    }
}

#[cfg(test)]
mod tests;
