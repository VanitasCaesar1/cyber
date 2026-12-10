//! Writing and undoing a chip, for the person only
//! (`docs/designs/chips.md`, "Writing a chip", "What a write checks",
//! "Undo" and "The log of writes").
//!
//! [`write`] and [`undo`] are the only code that changes a chip. Each takes
//! an [`accept::PersonConfirmed`] by value, bound to its action and to what
//! the person was shown, and runs its checks in the design's order, 6 to 9
//! while the chip's lock is held. Each refusal is a [`WriteError`] whose
//! `Display` is the line the person reads, and writes nothing.
//!
//! The hook, `hippo_chip`, `chip show` and [`super::list`] never call
//! anything here: they keep refusing a chip over the cap before reading it.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::accept::{Action, PersonConfirmed};
use crate::packs::{escape, is_hidden};
use crate::person_log::{self, Digest, Entry};
use crate::util::{hex, sha256, write_atomic, write_atomic_unique};

use super::{dir, grouped, is_link, on, open, CAP};

/// The most a chip may hold for [`read_for_edit`] and check 6 to read, so a
/// chip another editor left over the cap can still be fixed here.
pub const EDIT_MAX: u64 = 65_536;
/// How long a write waits for the chip's lock, and how often it tries.
const LOCK_WAIT: Duration = Duration::from_secs(5);
const LOCK_POLL: Duration = Duration::from_millis(50);
/// An undo record is deleted by the sweep after this many days.
const RECORD_KEEP_DAYS: u64 = 90;
/// A write's leftover temporary file is deleted by the sweep after this.
const TEMP_KEEP: Duration = Duration::from_secs(86_400);
/// A record is a chip's text twice, escaped, and a few fields.
const RECORD_MAX: u64 = 256 * 1024;

/// `$HIPPO_HOME/chips-undo/`: each chip's undo record and lock. Outside the
/// chips folder, so nothing lists a record as a chip.
pub fn undo_dir(home: &Path) -> PathBuf {
    home.join("chips-undo")
}

fn record_path(home: &Path, name: &str) -> PathBuf {
    undo_dir(home).join(format!("{name}.json"))
}

fn lock_path(home: &Path, name: &str) -> PathBuf {
    undo_dir(home).join(format!("{name}.lock"))
}

fn chip_path(home: &Path, name: &str) -> PathBuf {
    dir(home).join(format!("{name}.md"))
}

/// What the writer read before the question: no chip, or the chip's exact
/// bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expected {
    Absent,
    Bytes(Vec<u8>),
}

/// Why a write, an undo or a read for editing refused. `Display` is the
/// line the person reads; each names what to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteError {
    /// Check 1: no chips folder.
    Off(PathBuf),
    /// Check 2: the name as typed.
    BadName(String),
    /// Check 4.
    OverCap {
        name: String,
        bytes: u64,
    },
    Empty {
        name: String,
    },
    NotUtf8 {
        name: String,
    },
    /// A control or direction character, at `line` (1-based).
    Hidden {
        name: String,
        ch: char,
        line: usize,
    },
    /// Checks 3 and 6: `what` names the file.
    NotRegular {
        what: String,
    },
    /// Check 5.
    Busy {
        name: String,
    },
    /// Check 6.
    Changed {
        name: String,
    },
    /// Check 6 and [`read_for_edit`]: over 64 KiB.
    TooLarge {
        name: String,
        bytes: u64,
    },
    /// The new text is what the chip already holds.
    Unchanged {
        name: String,
    },
    NothingToUndo {
        name: String,
    },
    /// The undo record isn't one `hippo chip write` made.
    BadRecord {
        name: String,
    },
    /// The record is not the one whose diff the person was shown.
    RecordChanged {
        name: String,
    },
    /// The chip was edited after the write an undo would reverse.
    ChangedAfterWrite {
        name: String,
    },
    /// The proof was made for another action, name or bytes.
    WrongProof,
    Io(String),
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WriteError::Off(path) => write!(
                f,
                "hippo: chips are off; create {} to turn them on.",
                path.display()
            ),
            WriteError::BadName(n) => write!(
                f,
                "hippo: {} is not a chip name: a letter, then letters, digits or -, at most 32 characters; nothing written.",
                quoted(n)
            ),
            WriteError::OverCap { name, bytes } => write!(
                f,
                "hippo: {name} would be {} bytes, over the {}-byte cap; nothing written.",
                grouped(*bytes),
                grouped(CAP)
            ),
            WriteError::Empty { name } => {
                write!(f, "hippo: {name} would be empty; nothing written.")
            }
            WriteError::NotUtf8 { name } => {
                write!(f, "hippo: {name} is not UTF-8 text; nothing written.")
            }
            WriteError::Hidden { name, ch, line } => write!(
                f,
                "hippo: {name} has {} (U+{:04X}) on line {line}; nothing written.",
                if ch.is_control() {
                    "a control character"
                } else {
                    "a hidden or direction character"
                },
                u32::from(*ch)
            ),
            WriteError::NotRegular { what } => {
                write!(f, "hippo: {what} is not a regular file; nothing written.")
            }
            WriteError::Busy { name } => {
                write!(f, "hippo: {name} is being written by another hippo; try again.")
            }
            WriteError::Changed { name } => write!(
                f,
                "hippo: {name} changed since it was read; nothing written. Run the command again."
            ),
            WriteError::TooLarge { name, bytes } => write!(
                f,
                "hippo: {name} is {} bytes, too large to edit here; open $HIPPO_HOME/chips/{name}.md in an editor.",
                grouped(*bytes)
            ),
            WriteError::Unchanged { name } => {
                write!(f, "hippo: {name} already holds that text; nothing written.")
            }
            WriteError::NothingToUndo { name } => {
                write!(f, "hippo: nothing to undo for {name}.")
            }
            WriteError::BadRecord { name } => write!(
                f,
                "hippo: the undo record for {name} is not one hippo chip write made; nothing undone."
            ),
            WriteError::RecordChanged { name } => write!(
                f,
                "hippo: the undo record for {name} changed since you were asked; nothing undone."
            ),
            WriteError::ChangedAfterWrite { name } => write!(
                f,
                "hippo: {name} changed after hippo chip write; nothing undone."
            ),
            WriteError::WrongProof => write!(
                f,
                "hippo: the confirmation was not for this chip and these bytes; nothing written."
            ),
            WriteError::Io(why) => write!(f, "hippo: {why}"),
        }
    }
}

impl std::error::Error for WriteError {}

/// Text from outside, shown in a message with its hidden characters
/// escaped.
fn quoted(text: &str) -> String {
    let shown: String = text.chars().take(40).collect();
    let more = if shown.len() < text.len() { "…" } else { "" };
    format!("\"{}{more}\"", escape(&shown))
}

fn io_err(path: &Path, err: io::Error) -> WriteError {
    WriteError::Io(format!("{}: {err}", escape(&path.display().to_string())))
}

/// SHA-256 of `bytes`, lowercase hex: the `after_sha256` and
/// `record_sha256` a proof is bound to.
pub fn digest(bytes: &[u8]) -> String {
    hex(&sha256(bytes))
}

/// Check 1: the chips folder exists. A write never creates it.
pub fn check_on(home: &Path) -> std::result::Result<(), WriteError> {
    if on(home) {
        Ok(())
    } else {
        Err(WriteError::Off(dir(home)))
    }
}

/// Check 2: the name, lower-cased as reads lower-case it.
pub fn check_name(name: &str) -> std::result::Result<String, WriteError> {
    super::name(name).ok_or_else(|| WriteError::BadName(name.to_owned()))
}

/// Check 3: reads the `--from` file once, as chips are read: opened with
/// `O_NOFOLLOW | O_NONBLOCK`, a regular file by `fstat`, at most
/// `CAP + 1` bytes. A file over the cap is [`WriteError::OverCap`] with the
/// name `name`.
pub fn read_source(path: &Path, name: &str) -> std::result::Result<Vec<u8>, WriteError> {
    let what = escape(&path.display().to_string());
    match read_raw(path, CAP)? {
        Raw::Absent => Err(WriteError::Io(format!("{what}: no such file"))),
        Raw::NotRegular => Err(WriteError::NotRegular { what }),
        Raw::TooLarge(bytes) => Err(WriteError::OverCap {
            name: name.to_owned(),
            bytes,
        }),
        Raw::Bytes(bytes) => Ok(bytes),
    }
}

/// Check 4: the text is UTF-8, not empty or only whitespace, at most
/// [`CAP`] bytes and has no hidden characters (those `packs::is_hidden`
/// names), except a tab, a line feed and a carriage return directly before
/// a line feed. Returns the text.
pub fn check_text<'a>(name: &str, bytes: &'a [u8]) -> std::result::Result<&'a str, WriteError> {
    let name = name.to_owned();
    let Ok(text) = std::str::from_utf8(bytes) else {
        return Err(WriteError::NotUtf8 { name });
    };
    if text.trim().is_empty() {
        return Err(WriteError::Empty { name });
    }
    if bytes.len() as u64 > CAP {
        return Err(WriteError::OverCap {
            name,
            bytes: bytes.len() as u64,
        });
    }
    let mut line = 1;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\n' => line += 1,
            '\t' => {}
            '\r' if chars.peek() == Some(&'\n') => {}
            c if is_hidden(c) => return Err(WriteError::Hidden { name, ch: c, line }),
            _ => {}
        }
    }
    Ok(text)
}

/// What [`read_raw`] found.
enum Raw {
    Absent,
    NotRegular,
    TooLarge(u64),
    Bytes(Vec<u8>),
}

/// Opens `path` without following a link and without blocking, checks the
/// open file is a regular file of at most `max` bytes and reads it. One
/// byte more than `max` is read, which catches a file that grew after the
/// `fstat`.
fn read_raw(path: &Path, max: u64) -> std::result::Result<Raw, WriteError> {
    let mut file = match open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Raw::Absent),
        Err(e) if is_link(&e, path) => return Ok(Raw::NotRegular),
        Err(e) => return Err(io_err(path, e)),
    };
    let meta = file.metadata().map_err(|e| io_err(path, e))?;
    if !meta.is_file() {
        return Ok(Raw::NotRegular);
    }
    if meta.len() > max {
        return Ok(Raw::TooLarge(meta.len()));
    }
    let mut bytes = Vec::with_capacity(usize::try_from(meta.len()).unwrap_or(0));
    (&mut file)
        .take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| io_err(path, e))?;
    if bytes.len() as u64 > max {
        return Ok(Raw::TooLarge(bytes.len() as u64));
    }
    Ok(Raw::Bytes(bytes))
}

/// The chip's entry, up to [`EDIT_MAX`] bytes: `None` when absent.
fn read_entry(home: &Path, name: &str) -> std::result::Result<Option<Vec<u8>>, WriteError> {
    match read_raw(&chip_path(home, name), EDIT_MAX)? {
        Raw::Absent => Ok(None),
        Raw::NotRegular => Err(WriteError::NotRegular {
            what: format!("chip {name}"),
        }),
        Raw::TooLarge(bytes) => Err(WriteError::TooLarge {
            name: name.to_owned(),
            bytes,
        }),
        Raw::Bytes(b) => Ok(Some(b)),
    }
}

/// A chip as the editor reads it: whole, up to 64 KiB, whatever the cap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Editable {
    pub bytes: Vec<u8>,
    /// The text, when the bytes are UTF-8.
    pub text: Option<String>,
    /// Whether the bytes pass check 4. When not, a write that replaces them
    /// leaves no undo record ([`Editable::why_not_undoable`]).
    pub fits: bool,
}

impl Editable {
    /// Why saving over this chip can't be undone, as the question says it
    /// (`This save can't be undone: <reason>.`); `None` when it can.
    pub fn why_not_undoable(&self, name: &str) -> Option<&'static str> {
        why_unrecordable(name, &self.bytes)
    }
}

fn why_unrecordable(name: &str, bytes: &[u8]) -> Option<&'static str> {
    match check_text(name, bytes) {
        Ok(_) => None,
        Err(WriteError::OverCap { .. }) => Some("the chip on disk is over the cap"),
        Err(WriteError::Empty { .. }) => Some("the chip on disk is empty"),
        Err(WriteError::NotUtf8 { .. }) => Some("the chip on disk is not UTF-8 text"),
        Err(_) => Some("the chip on disk has a control or direction character"),
    }
}

/// The chip's bytes for editing: opened as check 3 does and read whole up to
/// 64 KiB, whatever the cap. `Ok(None)` when there is no such chip. The only
/// read past the cap, for `hippo chip write` and the app's editor. Above
/// 64 KiB: [`WriteError::TooLarge`].
pub fn read_for_edit(home: &Path, name: &str) -> std::result::Result<Option<Editable>, WriteError> {
    check_on(home)?;
    let name = check_name(name)?;
    let Some(bytes) = read_entry(home, &name)? else {
        return Ok(None);
    };
    let text = String::from_utf8(bytes.clone()).ok();
    let fits = check_text(&name, &bytes).is_ok();
    Ok(Some(Editable { bytes, text, fits }))
}

// ---------------------------------------------------------------------------
// The lock

/// The chip's lock, held while the value lives.
struct Lock {
    _file: File,
}

/// Opens (creating, 0600) the lock file of `name`; `None` when `chips-undo/`
/// can't be made.
fn lock_file(home: &Path, name: &str) -> std::result::Result<File, WriteError> {
    let folder = undo_dir(home);
    crate::perms::create_private_dir(&folder).map_err(|e| WriteError::Io(e.to_string()))?;
    let path = lock_path(home, name);
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(crate::perms::FILE_MODE);
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(&path).map_err(|e| io_err(&path, e))?;
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return Err(WriteError::NotRegular {
            what: format!("the lock file of {name}"),
        });
    }
    Ok(file)
}

/// Takes the exclusive lock of `name` with `try_lock`, trying again every 50
/// ms for at most `wait`.
fn lock(home: &Path, name: &str, wait: Duration) -> std::result::Result<Lock, WriteError> {
    let file = lock_file(home, name)?;
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Lock { _file: file }),
            Err(fs::TryLockError::WouldBlock) => {
                if start.elapsed() >= wait {
                    return Err(WriteError::Busy {
                        name: name.to_owned(),
                    });
                }
                thread::sleep(LOCK_POLL);
            }
            Err(fs::TryLockError::Error(e)) => return Err(io_err(&lock_path(home, name), e)),
        }
    }
}

/// The lock of `name` if it is free right now; `None` when held, or when
/// `chips-undo/` doesn't exist (the sweep makes nothing).
fn try_lock_now(home: &Path, name: &str) -> Option<Lock> {
    if !undo_dir(home).is_dir() {
        return None;
    }
    let file = lock_file(home, name).ok()?;
    file.try_lock().ok()?;
    Some(Lock { _file: file })
}

// ---------------------------------------------------------------------------
// The undo record

/// The undo record of a chip's last `hippo chip write`
/// (`chips-undo/<name>.json`): both are the person's own chip text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Undo {
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    /// What the write replaced; `None` when the write created the chip.
    pub before: Option<String>,
    /// What the write wrote.
    pub after: String,
}

/// A record read and checked: it parses, `before` passes check 4 and
/// differs from `after`.
fn parse_record(name: &str, bytes: &[u8]) -> std::result::Result<Undo, WriteError> {
    let bad = || WriteError::BadRecord {
        name: name.to_owned(),
    };
    let record: Undo = serde_json::from_slice(bytes).map_err(|_| bad())?;
    if let Some(before) = &record.before {
        if check_text(name, before.as_bytes()).is_err() || *before == record.after {
            return Err(bad());
        }
    }
    Ok(record)
}

fn read_record(home: &Path, name: &str) -> std::result::Result<Option<Vec<u8>>, WriteError> {
    match read_raw(&record_path(home, name), RECORD_MAX)? {
        Raw::Absent => Ok(None),
        Raw::NotRegular | Raw::TooLarge(_) => Err(WriteError::BadRecord {
            name: name.to_owned(),
        }),
        Raw::Bytes(b) => Ok(Some(b)),
    }
}

/// An undo record read for an offer: the record, its SHA-256 (the
/// `record_sha256` the question and the app's sheet bind to) and whether an
/// undo can run now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoView {
    pub record: Undo,
    pub record_sha256: String,
    /// True only when the record passed its checks and the chip on disk
    /// equals its `after`. The CLI and the app offer an undo only then.
    pub undoable: bool,
}

/// The undo record of `name`: `Ok(None)` when there is none. A record that
/// isn't one `hippo chip write` made is [`WriteError::BadRecord`]. Reads
/// without the lock: [`undo`] checks again under it.
pub fn undo_record(home: &Path, name: &str) -> std::result::Result<Option<UndoView>, WriteError> {
    check_on(home)?;
    let name = check_name(name)?;
    let Some(bytes) = read_record(home, &name)? else {
        return Ok(None);
    };
    let record = parse_record(&name, &bytes)?;
    let undoable =
        matches!(read_entry(home, &name), Ok(Some(now)) if now == record.after.as_bytes());
    Ok(Some(UndoView {
        record_sha256: digest(&bytes),
        record,
        undoable,
    }))
}

// ---------------------------------------------------------------------------
// Write

/// Whether the undo record of a write exists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoStatus {
    /// `hippo chip undo` can put the chip back.
    Recorded,
    /// The chip it replaced fails check 4, so undo could never put that text
    /// back: no record, and the old one is removed. The question said so.
    Unavailable(&'static str),
    /// The record couldn't be written; the old one is removed: `written, but
    /// it can't be undone: <reason>`.
    Failed(String),
}

/// What a write did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub name: String,
    /// `None` for a new chip.
    pub before: Option<Digest>,
    pub after: Digest,
    pub undo: UndoStatus,
    /// Why the log line couldn't be written, when it couldn't. The chip is
    /// written either way.
    pub log_error: Option<String>,
}

#[cfg(test)]
thread_local! {
    /// Fails the next undo-record write on this thread, so a test can see
    /// the old record removed.
    pub(super) static FAIL_RECORD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Makes the chip `name`, or replaces it, with `text`, for the person
/// (`docs/designs/chips.md`, "What a write checks", in order).
///
/// `expected` is what the caller read before the question: no chip, or its
/// exact bytes (from [`read_for_edit`]). `confirmed` must be a
/// [`Action::ChipWrite`] for this name and the SHA-256 of `text`, the bytes
/// shown. Nothing is read again after the question: `text` is what is
/// written.
pub fn write(
    home: &Path,
    name: &str,
    text: &[u8],
    expected: &Expected,
    confirmed: PersonConfirmed,
) -> std::result::Result<Written, WriteError> {
    write_waiting(home, name, text, expected, confirmed, LOCK_WAIT)
}

fn write_waiting(
    home: &Path,
    name: &str,
    text: &[u8],
    expected: &Expected,
    confirmed: PersonConfirmed,
    wait: Duration,
) -> std::result::Result<Written, WriteError> {
    check_on(home)?; // 1
    let name = check_name(name)?; // 2
    let after_sha = digest(text);
    match confirmed.action() {
        Action::ChipWrite {
            name: n,
            after_sha256,
        } if *n == name && *after_sha256 == after_sha => {}
        _ => return Err(WriteError::WrongProof),
    }
    // 3, reading `--from`, is the caller's: `text` is already in memory.
    check_text(&name, text)?; // 4
    let _lock = lock(home, &name, wait)?; // 5
    let path = chip_path(home, &name);
    let current = read_entry(home, &name)?; // 6
    match (expected, &current) {
        (Expected::Absent, None) => {}
        (Expected::Bytes(want), Some(now)) if want == now => {}
        _ => return Err(WriteError::Changed { name }),
    }
    if current.as_deref() == Some(text) {
        return Err(WriteError::Unchanged { name });
    }
    remove_leftovers(home, &name, None); // 9
    write_atomic_unique(&path, text).map_err(|e| WriteError::Io(e.to_string()))?; // 7

    // 8: the record and the log line, after the rename.
    let at = OffsetDateTime::now_utc();
    let after_text = String::from_utf8_lossy(text).into_owned();
    let undo = match &current {
        None => record(home, &name, at, None, after_text),
        Some(old) => match why_unrecordable(&name, old) {
            None => record(
                home,
                &name,
                at,
                Some(String::from_utf8_lossy(old).into_owned()),
                after_text,
            ),
            Some(why) => {
                let _ = fs::remove_file(record_path(home, &name));
                UndoStatus::Unavailable(why)
            }
        },
    };
    let before = current.as_deref().map(Digest::of);
    let after = Digest::of(text);
    let log_error = person_log::append(
        home,
        at,
        confirmed.via(),
        &Entry::ChipWrite {
            name: name.clone(),
            before: before.clone(),
            after: after.clone(),
        },
    )
    .err()
    .map(|e| e.to_string());
    Ok(Written {
        name,
        before,
        after,
        undo,
        log_error,
    })
}

/// Writes the undo record; when it can't be written, removes the old one.
fn record(
    home: &Path,
    name: &str,
    at: OffsetDateTime,
    before: Option<String>,
    after: String,
) -> UndoStatus {
    let path = record_path(home, name);
    let result = (|| -> std::result::Result<(), String> {
        #[cfg(test)]
        if FAIL_RECORD.with(|f| f.replace(false)) {
            return Err("test: the record write failed".to_owned());
        }
        let bytes = serde_json::to_vec(&Undo { at, before, after }).map_err(|e| e.to_string())?;
        write_atomic(&path, &bytes).map_err(|e| e.to_string())
    })();
    match result {
        Ok(()) => UndoStatus::Recorded,
        Err(why) => {
            let _ = fs::remove_file(&path);
            UndoStatus::Failed(why)
        }
    }
}

// ---------------------------------------------------------------------------
// Undo

/// What an undo did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undone {
    pub name: String,
    /// The undo deleted the chip, which the write it reversed had created.
    pub deleted: bool,
    /// The chip before the undo.
    pub before: Digest,
    /// The chip after it; `None` when it was deleted.
    pub after: Option<Digest>,
    pub log_error: Option<String>,
}

/// Puts back what the last `hippo chip write` of `name` replaced, or deletes
/// the chip when that write created it (`docs/designs/chips.md`, "Undo").
///
/// `confirmed` must be an [`Action::ChipUndo`] for this name and the
/// SHA-256 of the record whose diff was shown; the record read under the
/// lock must hash to it. The record is checked before it is trusted, since an
/// agent's file tools can reach hippo's home.
pub fn undo(
    home: &Path,
    name: &str,
    confirmed: PersonConfirmed,
) -> std::result::Result<Undone, WriteError> {
    undo_waiting(home, name, confirmed, LOCK_WAIT)
}

fn undo_waiting(
    home: &Path,
    name: &str,
    confirmed: PersonConfirmed,
    wait: Duration,
) -> std::result::Result<Undone, WriteError> {
    check_on(home)?;
    let name = check_name(name)?;
    let record_sha256 = match confirmed.action() {
        Action::ChipUndo {
            name: n,
            record_sha256,
        } if *n == name => record_sha256.clone(),
        _ => return Err(WriteError::WrongProof),
    };
    let _lock = lock(home, &name, wait)?;
    let Some(bytes) = read_record(home, &name)? else {
        return Err(WriteError::NothingToUndo { name });
    };
    if digest(&bytes) != record_sha256 {
        return Err(WriteError::RecordChanged { name });
    }
    let record = parse_record(&name, &bytes)?;
    // Check 6, with the record's `after` as the expected bytes.
    let now = match read_entry(home, &name) {
        Ok(Some(now)) if now == record.after.as_bytes() => now,
        Ok(_) => return Err(WriteError::ChangedAfterWrite { name }),
        Err(WriteError::TooLarge { .. }) => return Err(WriteError::ChangedAfterWrite { name }),
        Err(e) => return Err(e),
    };
    let path = chip_path(home, &name);
    remove_leftovers(home, &name, None);
    let after = match &record.before {
        Some(before) => {
            write_atomic_unique(&path, before.as_bytes())
                .map_err(|e| WriteError::Io(e.to_string()))?;
            Some(Digest::of(before.as_bytes()))
        }
        None => {
            fs::remove_file(&path).map_err(|e| io_err(&path, e))?;
            if let Ok(folder) = File::open(dir(home)) {
                let _ = folder.sync_all();
            }
            None
        }
    };
    let _ = fs::remove_file(record_path(home, &name));
    let before = Digest::of(&now);
    let log_error = person_log::append(
        home,
        OffsetDateTime::now_utc(),
        confirmed.via(),
        &Entry::ChipUndo {
            name: name.clone(),
            before: before.clone(),
            after: after.clone(),
        },
    )
    .err()
    .map(|e| e.to_string());
    Ok(Undone {
        deleted: after.is_none(),
        name,
        before,
        after,
        log_error,
    })
}

// ---------------------------------------------------------------------------
// Leftovers and the sweep

/// The chip name in a write's temporary file name,
/// `.<name>.md.<16 hex>.tmp`; `None` for any other name.
fn leftover_name(file: &str) -> Option<&str> {
    let inner = file.strip_prefix('.')?.strip_suffix(".tmp")?;
    let (rest, random) = inner.rsplit_once('.')?;
    let ok = random.len() == 16
        && random
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let name = rest.strip_suffix(".md")?;
    (ok && super::name(name).as_deref() == Some(name)).then_some(name)
}

/// Removes the leftover temporary files of a crashed write: those of `name`
/// when given, else all. With `older`, only those not modified for that
/// long. The caller holds the name's lock.
fn remove_leftovers(home: &Path, name: &str, older: Option<(SystemTime, Duration)>) {
    let Ok(entries) = fs::read_dir(dir(home)) else {
        return;
    };
    for e in entries.flatten() {
        let file = e.file_name();
        if file.to_str().and_then(leftover_name) != Some(name) {
            continue;
        }
        if !leftover_old_enough(&e.path(), older) {
            continue;
        }
        let _ = fs::remove_file(e.path());
    }
}

fn leftover_old_enough(path: &Path, older: Option<(SystemTime, Duration)>) -> bool {
    let Some((now, limit)) = older else {
        return true;
    };
    fs::symlink_metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| now.duration_since(t).ok())
        .is_some_and(|age| age > limit)
}

/// What [`super::sweep`] does for writes: deletes undo records not changed
/// for 90 days, and leftover temporary files over a day old, for every
/// name, each under that name's lock taken with `try_lock` (a name whose
/// lock is held is skipped). Never deletes a `*.lock` file: removing a lock
/// another writer holds would let a second writer in. Errors are ignored:
/// this runs inside a hook.
pub(super) fn sweep_writes(home: &Path, now: SystemTime) {
    if !on(home) {
        return;
    }
    let limit = Duration::from_secs(RECORD_KEEP_DAYS * 86_400);
    if let Ok(entries) = fs::read_dir(undo_dir(home)) {
        for e in entries.flatten() {
            let file = e.file_name();
            let Some(name) = file
                .to_str()
                .and_then(|f| f.strip_suffix(".json"))
                .filter(|n| super::name(n).as_deref() == Some(*n))
            else {
                continue;
            };
            if !e.file_type().is_ok_and(|t| t.is_file())
                || !leftover_old_enough(&e.path(), Some((now, limit)))
            {
                continue;
            }
            if let Some(_held) = try_lock_now(home, name) {
                let _ = fs::remove_file(e.path());
            }
        }
    }
    let Ok(entries) = fs::read_dir(dir(home)) else {
        return;
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            let file = e.file_name();
            let name = leftover_name(file.to_str()?)?.to_owned();
            leftover_old_enough(&e.path(), Some((now, TEMP_KEEP))).then_some(name)
        })
        .collect();
    names.sort();
    names.dedup();
    for name in names {
        if let Some(_held) = try_lock_now(home, &name) {
            remove_leftovers(home, &name, Some((now, TEMP_KEEP)));
        }
    }
}

#[cfg(test)]
mod tests;
