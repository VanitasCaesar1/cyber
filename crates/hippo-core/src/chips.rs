//! Chips: the person's own instructions for one kind of work, one Markdown
//! file each in `$HIPPO_HOME/chips/` (`docs/designs/chips.md`).
//!
//! What the prompt hook, `hippo chip` and the `hippo_chip` MCP tool share:
//! the name rule, the first-line rule, reading a chip with its misses and
//! their lines, listing the folder, and the chip a session had
//! (`hook-state/chips/<id>.json`). The folder existing is what turns chips
//! on ([`on`]). Nothing here writes a chip but [`write`] and [`undo`],
//! which take the person's confirmation (`edit.rs`).

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::error::{Error, Result};
use crate::hook_log::IdSource;
use crate::util::write_atomic_relaxed;

mod count;
mod diff;
mod edit;

pub use count::{session_chip, stats, How, SessionChip, Stats};
pub use diff::{unified as unified_diff, Diff};
pub use edit::{
    check_name, check_on, check_text, digest, read_for_edit, read_source, undo, undo_dir,
    undo_record, write, Editable, Expected, Undo, UndoStatus, UndoView, Undone, WriteError,
    Written, EDIT_MAX,
};

/// The most bytes a chip may hold.
pub const CAP: u64 = 9_000;
/// The longest chip name.
pub const MAX_NAME: usize = 32;
/// Session state not changed for this many days is removed by [`sweep`].
pub const KEEP_DAYS: u64 = 90;
/// The most chip names a no-such-chip line lists.
const LISTED_IN_MISS: usize = 10;

/// `$HIPPO_HOME/chips/`.
pub fn dir(home: &Path) -> PathBuf {
    home.join("chips")
}

/// Whether chips are on: the chips folder exists.
pub fn on(home: &Path) -> bool {
    dir(home).is_dir()
}

/// `name` as a chip name, lower-cased: `[a-z][a-z0-9-]{0,31}`, either
/// case. `None` for anything else, so no name holds a `/` or a `.`.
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

/// The chip a prompt names: its first non-empty line, and only that line,
/// is `chip: <name>` (`^[ \t]*chip:[ \t]*(<name>)[ \t]*$`, the key and the
/// name in either case). Lines holding only spaces and tabs are empty.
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

/// A chip as delivered: the header, a blank line, then the file as
/// written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chip {
    pub name: String,
    pub text: String,
}

impl Chip {
    /// `hippo chip: <name>`, a blank line, and the text. What the hook,
    /// `hippo chip show` and `hippo_chip` print, and what a budget loses.
    pub fn delivered(&self) -> String {
        format!("hippo chip: {}\n\n{}", self.name, self.text)
    }
}

/// Why a chip file can't be delivered as it is, though it exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unreadable {
    /// A symbolic link, a FIFO, a folder: anything but a regular file.
    NotRegular,
    /// No text, or only whitespace.
    Empty,
    NotUtf8,
    /// The open or the read failed (for example, no permission).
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
        let path = format!("$HIPPO_HOME/chips/{name}.md");
        match self {
            Unreadable::NotRegular => format!("Make {path} a plain file."),
            Unreadable::Empty => format!("Write the chip into {path}."),
            Unreadable::NotUtf8 => format!("Save {path} as UTF-8 text."),
            Unreadable::Failed => format!("Check that you can read {path}."),
        }
    }
}

/// Why a named chip wasn't delivered. The hook log's `chip_via` keeps the
/// kind: `no-such-chip`, `over-cap` or `unreadable`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Miss {
    /// No chip has the name, or the name isn't a chip name.
    NoSuchChip,
    OverCap {
        bytes: u64,
    },
    Unreadable(Unreadable),
}

/// Reads the chip `name` from `home`'s chips folder.
///
/// The file is opened without following a symbolic link and without
/// blocking (a FIFO), then checked on the open file: a regular file of at
/// most [`CAP`] bytes. At most `CAP + 1` bytes are read, which catches a
/// file that grew after the check. Line endings are kept as written.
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

/// Opens for reading without following a link at the last component and
/// without blocking on a FIFO.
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

/// Whether an open failed because `path` is a symbolic link (`ELOOP` from
/// `O_NOFOLLOW`).
fn is_link(err: &io::Error, path: &Path) -> bool {
    #[cfg(unix)]
    if err.raw_os_error() == Some(libc::ELOOP) {
        return true;
    }
    let _ = err;
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// The line a miss gives the model and, where the agent can show it, the
/// person. Each names a command or a fix that works. `listed` is the
/// chips that can be delivered, for the no-such-chip line.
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
            format!("hippo: {who}. Chips: {chips} (hippo chip list).")
        }
        Miss::OverCap { bytes } => {
            let n = name(asked).unwrap_or_default();
            format!(
                "hippo: chip {n} is {} bytes, over the {}-byte cap; not loaded. Shorten $HIPPO_HOME/chips/{n}.md.",
                grouped(bytes),
                grouped(CAP)
            )
        }
        Miss::Unreadable(u) => {
            let n = name(asked).unwrap_or_default();
            format!("hippo: chip {n} {}; not loaded. {}", u.says(), u.fix(&n))
        }
    }
}

/// The line a prompt gets when it names `asked` in a session that already
/// has `had`: a session keeps its first chip.
pub fn refusal_line(had: &str, asked: &str) -> String {
    format!(
        "hippo: this session already has chip {had}. Start a new session with \"chip: {asked}\"."
    )
}

/// `n` in groups of three digits, as the miss lines write byte counts:
/// `11 204`.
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

/// Why `hippo chip list` shows an entry as not deliverable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    OverCap,
    Unreadable(Unreadable),
    /// The file name, without `.md`, isn't a chip name.
    BadName,
}

/// One entry of the chips folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// The file name without `.md`, lower-cased when it is a chip name.
    pub name: String,
    /// The chip's first line that starts with `# `, without the `# `.
    pub heading: Option<String>,
    pub bytes: u64,
    pub problem: Option<Problem>,
}

/// The chips folder's entries, sorted by name; `None` when there is no
/// folder. Only names ending in `.md` count; dotfiles and folders are
/// passed over.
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
                // Gone since the folder was read.
                Err(Miss::NoSuchChip) => continue,
            },
        };
        out.push(entry);
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Some(out)
}

/// The names of the chips that can be delivered, sorted: what a
/// no-such-chip line lists.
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

/// The chip a session had: written once a chip was delivered, read at
/// later prompts and at compaction or resume.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    pub chip: String,
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
}

/// `$HIPPO_HOME/hook-state/chips/`.
pub fn state_dir(home: &Path) -> PathBuf {
    crate::context::topic::dir(home).join("chips")
}

/// The session's state file. The `hippo` crate gets this path only from
/// here: the id is written as every adapter writes one.
pub fn state_path(home: &Path, session: &str) -> PathBuf {
    state_dir(home).join(format!("{}.json", crate::adapters::dsh::id_part(session)))
}

impl State {
    /// The session's chip; `None` when it has none, or when the file can't
    /// be parsed or names no chip (the next save replaces it).
    pub fn load(home: &Path, session: &str) -> Option<State> {
        let bytes = fs::read(state_path(home, session)).ok()?;
        let state: State = serde_json::from_slice(&bytes).ok()?;
        (name(&state.chip).as_deref() == Some(state.chip.as_str())).then_some(state)
    }

    /// Saves the session's chip. A session whose id hippo generated joins
    /// nothing later, so it gets no state: `Ok(false)`.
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

/// Removes session state not changed for [`KEEP_DAYS`] days, and what a
/// write leaves behind: undo records over 90 days old and a crashed
/// write's temporary files over a day old. Passes over
/// folders and dotfiles (an atomic write's `.<name>.tmp`). Errors are
/// ignored: this runs inside a hook.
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
