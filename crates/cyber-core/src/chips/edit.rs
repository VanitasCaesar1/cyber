use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::DirBuilderExt as _;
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

pub const EDIT_MAX: u64 = 65_536;
const LOCK_WAIT: Duration = Duration::from_secs(5);
const LOCK_POLL: Duration = Duration::from_millis(50);
const RECORD_KEEP_DAYS: u64 = 90;
const TEMP_KEEP: Duration = Duration::from_secs(86_400);
const RECORD_MAX: u64 = 256 * 1024;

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expected {
    Absent,
    Bytes(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteError {
    Off(PathBuf),
    BadName(String),
    OverCap { name: String, bytes: u64 },
    Empty { name: String },
    NotUtf8 { name: String },
    Hidden { name: String, ch: char, line: usize },
    NotRegular { what: String },
    Busy { name: String },
    Changed { name: String },
    TooLarge { name: String, bytes: u64 },
    Unchanged { name: String },
    NothingToUndo { name: String },
    BadRecord { name: String },
    RecordChanged { name: String },
    ChangedAfterWrite { name: String },
    WrongProof,
    AlreadyOn(PathBuf),
    Io(String),
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WriteError::Off(path) => write!(
                f,
                "cyber: chips are off; create {} to turn them on.",
                path.display()
            ),
            WriteError::BadName(n) => write!(
                f,
                "cyber: {} is not a chip name: a letter, then letters, digits or -, at most 32 characters; nothing written.",
                quoted(n)
            ),
            WriteError::OverCap { name, bytes } => write!(
                f,
                "cyber: {name} would be {} bytes, over the {}-byte cap; nothing written.",
                grouped(*bytes),
                grouped(CAP)
            ),
            WriteError::Empty { name } => {
                write!(f, "cyber: {name} would be empty; nothing written.")
            }
            WriteError::NotUtf8 { name } => {
                write!(f, "cyber: {name} is not UTF-8 text; nothing written.")
            }
            WriteError::Hidden { name, ch, line } => write!(
                f,
                "cyber: {name} has {} (U+{:04X}) on line {line}; nothing written.",
                if ch.is_control() {
                    "a control character"
                } else {
                    "a hidden or direction character"
                },
                u32::from(*ch)
            ),
            WriteError::NotRegular { what } => {
                write!(f, "cyber: {what} is not a regular file; nothing written.")
            }
            WriteError::Busy { name } => {
                write!(f, "cyber: {name} is being written by another cyber; try again.")
            }
            WriteError::Changed { name } => write!(
                f,
                "cyber: {name} changed since it was read; nothing written. Run the command again."
            ),
            WriteError::TooLarge { name, bytes } => write!(
                f,
                "cyber: {name} is {} bytes, too large to edit here; open $CYBER_HOME/chips/{name}.md in an editor.",
                grouped(*bytes)
            ),
            WriteError::Unchanged { name } => {
                write!(f, "cyber: {name} already holds that text; nothing written.")
            }
            WriteError::NothingToUndo { name } => {
                write!(f, "cyber: nothing to undo for {name}.")
            }
            WriteError::BadRecord { name } => write!(
                f,
                "cyber: the undo record for {name} is not one cyber chip write made; nothing undone."
            ),
            WriteError::RecordChanged { name } => write!(
                f,
                "cyber: the undo record for {name} changed since you were asked; nothing undone."
            ),
            WriteError::ChangedAfterWrite { name } => write!(
                f,
                "cyber: {name} changed after cyber chip write; nothing undone."
            ),
            WriteError::WrongProof => write!(
                f,
                "cyber: the confirmation was not for this chip and these bytes; nothing written."
            ),
            WriteError::AlreadyOn(path) => {
                write!(f, "cyber: chips are already on: {} exists.", path.display())
            }
            WriteError::Io(why) => write!(f, "cyber: {why}"),
        }
    }
}

impl std::error::Error for WriteError {}

fn quoted(text: &str) -> String {
    let shown: String = text.chars().take(40).collect();
    let more = if shown.len() < text.len() { "…" } else { "" };
    format!("\"{}{more}\"", escape(&shown))
}

fn io_err(path: &Path, err: io::Error) -> WriteError {
    WriteError::Io(format!("{}: {err}", escape(&path.display().to_string())))
}

pub fn digest(bytes: &[u8]) -> String {
    hex(&sha256(bytes))
}

pub fn check_on(home: &Path) -> std::result::Result<(), WriteError> {
    if on(home) {
        Ok(())
    } else {
        Err(WriteError::Off(dir(home)))
    }
}

pub fn turn_on(
    home: &Path,
    confirmed: PersonConfirmed,
) -> std::result::Result<PathBuf, WriteError> {
    if !matches!(confirmed.action(), Action::ChipsOn) {
        return Err(WriteError::WrongProof);
    }
    let path = dir(home);
    let created = fs::DirBuilder::new().mode(0o700).create(&path);
    match created {
        Ok(()) => Ok(path),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(WriteError::AlreadyOn(path)),
        Err(e) => Err(io_err(&path, e)),
    }
}

pub fn check_name(name: &str) -> std::result::Result<String, WriteError> {
    super::name(name).ok_or_else(|| WriteError::BadName(name.to_owned()))
}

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

enum Raw {
    Absent,
    NotRegular,
    TooLarge(u64),
    Bytes(Vec<u8>),
}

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Editable {
    pub bytes: Vec<u8>,
    pub text: Option<String>,
    pub fits: bool,
}

impl Editable {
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

struct Lock {
    _file: File,
}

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

fn try_lock_now(home: &Path, name: &str) -> Option<Lock> {
    if !undo_dir(home).is_dir() {
        return None;
    }
    let file = lock_file(home, name).ok()?;
    file.try_lock().ok()?;
    Some(Lock { _file: file })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Undo {
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    pub before: Option<String>,
    pub after: String,
}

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoView {
    pub record: Undo,
    pub record_sha256: String,
    pub undoable: bool,
}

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoStatus {
    Recorded,
    Unavailable(&'static str),
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub name: String,
    pub before: Option<Digest>,
    pub after: Digest,
    pub undo: UndoStatus,
    pub log_error: Option<String>,
}

#[cfg(test)]
thread_local! {
    pub(super) static FAIL_RECORD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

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
    check_on(home)?;
    let name = check_name(name)?;
    let after_sha = digest(text);
    match confirmed.action() {
        Action::ChipWrite {
            name: n,
            after_sha256,
        } if *n == name && *after_sha256 == after_sha => {}
        _ => return Err(WriteError::WrongProof),
    }
    check_text(&name, text)?;
    let _lock = lock(home, &name, wait)?;
    let path = chip_path(home, &name);
    let current = read_entry(home, &name)?;
    match (expected, &current) {
        (Expected::Absent, None) => {}
        (Expected::Bytes(want), Some(now)) if want == now => {}
        _ => return Err(WriteError::Changed { name }),
    }
    if current.as_deref() == Some(text) {
        return Err(WriteError::Unchanged { name });
    }
    remove_leftovers(home, &name, None);
    write_atomic_unique(&path, text).map_err(|e| WriteError::Io(e.to_string()))?;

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undone {
    pub name: String,
    pub deleted: bool,
    pub before: Digest,
    pub after: Option<Digest>,
    pub log_error: Option<String>,
}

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
