use std::ffi::CString;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};

use super::record::{self, Previous, Record};
use super::tools::Tools;
use super::trust::APP_NAME;
use super::Paths;
use crate::error::{Error, Result};
use crate::perms;
use crate::util::write_atomic;

pub const JOURNAL_FORMAT: u32 = 1;

const SHARED_DIR_MODE: u32 = 0o775;
const SHARED_FILE_MODE: u32 = 0o664;
const LOCK_AGE: Duration = Duration::hours(1);
const LOCK_TRIES: usize = 5;

fn refused(message: impl Into<String>) -> Error {
    Error::Refused(message.into())
}

pub fn check_writable(paths: &Paths) -> Result<()> {
    let denied = || {
        refused(format!(
            "This account can't write to {}. Run this from an administrator account.",
            paths.apps.display()
        ))
    };
    let Ok(dir) = CString::new(paths.apps.as_os_str().as_bytes()) else {
        return Err(denied());
    };
    // SAFETY: the pointer comes from a live CString that outlives the call.
    if unsafe { libc::access(dir.as_ptr(), libc::W_OK) } == 0 {
        Ok(())
    } else {
        Err(denied())
    }
}

fn set_mode(path: &Path, mode: u32) -> Result<()> {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).map_err(|e| Error::io_at(path, e))
}

fn ensure_staging(paths: &Paths) -> Result<()> {
    let dir = paths.staging();
    match fs::create_dir(&dir) {
        Ok(()) => set_mode(&dir, SHARED_DIR_MODE),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(Error::io_at(&dir, e)),
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct LockText {
    pid: u32,
    home: PathBuf,
    at: String,
}

#[derive(Debug)]
pub struct Lock {
    path: PathBuf,
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn lock_is_stale(tools: &dyn Tools, text: &str) -> bool {
    let Ok(held) = serde_json::from_str::<LockText>(text) else {
        return true;
    };
    let old = OffsetDateTime::parse(&held.at, &Rfc3339)
        .map_or(true, |at| OffsetDateTime::now_utc() - at > LOCK_AGE);
    old || !tools.process_alive(held.pid)
}

pub fn lock(paths: &Paths, tools: &dyn Tools) -> Result<Lock> {
    let path = paths.lock_path();
    let now = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .map_err(|e| Error::Record(e.to_string()))?;
    let text = serde_json::to_string(&LockText {
        pid: std::process::id(),
        home: paths.home.clone(),
        at: now,
    })
    .map_err(|e| Error::Record(e.to_string()))?;
    for _ in 0..LOCK_TRIES {
        ensure_staging(paths)?;
        let temp = paths
            .staging()
            .join(format!("lock.{}.tmp", std::process::id()));
        fs::write(&temp, &text).map_err(|e| Error::io_at(&temp, e))?;
        set_mode(&temp, SHARED_FILE_MODE)?;
        let linked = fs::hard_link(&temp, &path);
        let _ = fs::remove_file(&temp);
        match linked {
            Ok(()) => return Ok(Lock { path }),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                let held = fs::read_to_string(&path).unwrap_or_default();
                if lock_is_stale(tools, &held) {
                    let _ = fs::remove_file(&path);
                    continue;
                }
                let pid = serde_json::from_str::<LockText>(&held).map_or(0, |l| l.pid);
                return Err(refused(format!(
                    "Another cyber app command is running (pid {pid}). Try again when it ends."
                )));
            }
            Err(e) => return Err(Error::io_at(&path, e)),
        }
    }
    Err(refused(
        "Couldn't take the cyber app lock. Try again when no other cyber app command is running.",
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Staged,
    Swapped,
    Archived,
}

impl Phase {
    pub fn name(self) -> &'static str {
        match self {
            Phase::Staged => "staged",
            Phase::Swapped => "swapped",
            Phase::Archived => "archived",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Journal {
    pub format: u32,
    pub phase: Phase,
    pub version: String,
    pub staged: PathBuf,
    pub archive: Option<PathBuf>,
    pub new_binary_sha256: String,
    pub old_binary_sha256: Option<String>,
    pub old_ours: bool,
    pub old_version: Option<String>,
    pub home: PathBuf,
    pub new_ours: bool,
    pub asset: Option<String>,
    pub asset_sha256: Option<String>,
}

pub fn read_journal(paths: &Paths) -> Result<Option<Journal>> {
    let file = paths.journal_path();
    let text = match fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::io_at(&file, e)),
    };
    let journal: Journal = serde_json::from_str(&text).map_err(|e| {
        refused(format!(
            "{} can't be read ({e}). Run cyber app status.",
            file.display()
        ))
    })?;
    Ok(Some(journal))
}

pub fn write_journal(paths: &Paths, journal: &Journal) -> Result<()> {
    let file = paths.journal_path();
    let mut text =
        serde_json::to_string_pretty(journal).map_err(|e| Error::Record(e.to_string()))?;
    text.push('\n');
    write_atomic(&file, text.as_bytes())?;
    set_mode(&file, SHARED_FILE_MODE)
}

pub fn from_another_home(paths: &Paths, journal: &Journal) -> Option<Error> {
    (journal.home != paths.home).then(|| {
        refused(format!(
            "A cyber app command from another account or home ({}) did not finish. Run cyber app status there first.",
            journal.home.display()
        ))
    })
}

fn remove_all(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => Err(e),
    }
    .map_err(|e| Error::io_at(path, e))
}

pub fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

pub fn clean_work(paths: &Paths) {
    for dir in [paths.new_dir(), paths.download_dir(), paths.removing_dir()] {
        let _ = remove_all(&dir);
    }
}

pub fn tidy(paths: &Paths) {
    let _ = fs::remove_dir(paths.staging());
}

pub fn clear_journal(paths: &Paths) -> Result<()> {
    remove_all(&paths.journal_path())
}

pub fn remove_previous(paths: &Paths) -> Result<()> {
    remove_all(&paths.previous_dir())?;
    remove_all(&paths.partial_dir())
}

fn archive_old(paths: &Paths, tools: &dyn Tools, from: &Path) -> Result<()> {
    remove_previous(paths)?;
    let previous = paths.previous_dir();
    perms::create_private_dir(&previous)?;
    let to = paths.previous_app();
    match tools.rename(from, &to) {
        Ok(()) => Ok(()),
        Err(e) if e.raw_os_error() == Some(libc::EXDEV) => {
            let partial = paths.partial_dir();
            perms::create_private_dir(&partial)?;
            tools
                .copy_tree(from, &partial.join(APP_NAME))
                .map_err(|why| refused(format!("Couldn't keep the previous Cyber ({why}).")))?;
            remove_all(&previous)?;
            tools
                .rename(&partial, &previous)
                .map_err(|e| Error::io_at(&previous, e))?;
            remove_all(from)
        }
        Err(e) => Err(Error::io_at(&to, e)),
    }
}

pub fn finish(paths: &Paths, tools: &dyn Tools, journal: &mut Journal) -> Result<()> {
    if journal.phase == Phase::Staged {
        journal.phase = Phase::Swapped;
        write_journal(paths, journal)?;
    }
    if journal.phase == Phase::Swapped {
        match &journal.archive {
            Some(_) => {
                if exists(&journal.staged) {
                    let held = journal.old_binary_sha256.is_some()
                        && record::binary_sha256(&paths.previous_app())
                            == journal.old_binary_sha256;
                    if held {
                        remove_all(&journal.staged)?;
                    } else {
                        archive_old(paths, tools, &journal.staged)?;
                    }
                }
            }
            None => {
                remove_all(&journal.staged)?;
                remove_previous(paths)?;
            }
        }
        journal.phase = Phase::Archived;
        write_journal(paths, journal)?;
    }
    if journal.new_ours {
        let mut record = Record::new(&journal.version, &paths.app(), &journal.new_binary_sha256);
        record.asset.clone_from(&journal.asset);
        record.asset_sha256.clone_from(&journal.asset_sha256);
        if journal.archive.is_some() && exists(&paths.previous_app()) {
            record.previous = Some(Previous {
                version: journal.old_version.clone(),
                ours: journal.old_ours,
            });
        }
        record::write(&paths.home, &record)?;
    } else {
        record::remove(&paths.home)?;
    }
    clear_journal(paths)?;
    clean_work(paths);
    Ok(())
}

pub fn stray(paths: &Paths) {
    clean_work(paths);
    let _ = remove_all(&paths.partial_dir());
}

pub fn recover(paths: &Paths, tools: &dyn Tools) -> Result<Vec<String>> {
    let Some(mut journal) = read_journal(paths)? else {
        stray(paths);
        return Ok(Vec::new());
    };
    if let Some(stop) = from_another_home(paths, &journal) {
        return Err(stop);
    }
    let installed = record::binary_sha256(&paths.app());
    let is_new = installed.as_deref() == Some(journal.new_binary_sha256.as_str());
    let is_old = installed == journal.old_binary_sha256;
    let version = journal.version.clone();
    if is_new {
        finish(paths, tools, &mut journal)?;
        return Ok(vec![format!(
            "Finished an interrupted Cyber {version} change."
        )]);
    }
    if journal.phase == Phase::Staged && is_old {
        clean_work(paths);
        clear_journal(paths)?;
        return Ok(vec![format!(
            "Cleared an interrupted Cyber {version} change; the installed app was not changed."
        )]);
    }
    Err(refused(
        "Cyber.app changed while a cyber app command was unfinished. Nothing was changed; run cyber app status.",
    ))
}
