//! Helpers the modules share: SHA-256 in the lowercase hex records use,
//! the fixed timestamp format, whitespace flattening and one-line cuts,
//! atomic replacement of a file, and creation that never overwrites.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::{Error, Result};

/// The one form the index stores a timestamp in: UTC with six fractional
/// digits and `Z`, fixed width so that text order is time order.
pub(crate) const FIXED_TS: &[time::format_description::BorrowedFormatItem<'static>] = time::macros::format_description!(
    "[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:6]Z"
);

/// `text` with every run of whitespace, line breaks included, as one space.
pub(crate) fn flatten(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `text` on one line, cut at `max` characters (an ellipsis marks a cut).
/// Unlike `lessons::detect::one_line` it does not trim before the ellipsis.
pub(crate) fn one_line(text: &str, max: usize) -> String {
    let flat = flatten(text);
    if flat.chars().count() <= max {
        return flat;
    }
    let mut out: String = flat.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// SHA-256 of `bytes`.
pub(crate) fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// Lowercase hex, the form hashes take in records.
pub(crate) fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(char::from(DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    out
}

/// Copies the files under `from` to `to`, creating directories. Links are
/// not followed and not copied.
pub(crate) fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    for entry in walkdir::WalkDir::new(from).follow_links(false) {
        let entry = entry.map_err(io::Error::from)?;
        let relative = entry.path().strip_prefix(from).expect("under its root");
        let target = to.join(relative);
        if entry.file_type().is_dir() {
            fs::create_dir_all(&target).map_err(|e| Error::io_at(&target, e))?;
        } else if entry.file_type().is_file() {
            fs::copy(entry.path(), &target).map_err(|e| Error::io_at(&target, e))?;
        }
    }
    Ok(())
}

/// Opens `path` for writing, truncating it, and creates it 0600 when it is
/// new (`docs/designs/common.md`, rule 4).
fn create_private(path: &Path, new_only: bool) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true);
    if new_only {
        options.create_new(true);
    } else {
        options.create(true).truncate(true);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(crate::perms::FILE_MODE);
    }
    options.open(path)
}

/// How hard a write works to survive a power loss.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Durability {
    /// `File::sync_all`. On macOS that is `fcntl(F_FULLFSYNC)`, which asks
    /// the drive to empty its own cache and costs milliseconds. Every file
    /// cyber cannot rebuild uses this.
    Full,
    /// Plain `fsync(2)` on Apple platforms. Elsewhere it is `Full`, which
    /// on Linux is already `fsync`. Only for state the next hook or ingest
    /// rewrites: see [`write_atomic_relaxed`].
    Relaxed,
}

#[cfg(test)]
thread_local! {
    /// Writes made on this thread, `(full, relaxed)`, so a test can pin
    /// which files take which path.
    pub(crate) static WRITES: std::cell::Cell<(usize, usize)> =
        const { std::cell::Cell::new((0, 0)) };
    /// Folder syncs made on this thread, so a test can pin which writes
    /// make their rename durable.
    pub(crate) static FOLDER_SYNCS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Replaces `path` with `bytes` atomically. A hidden temporary file beside
/// it, `.<name>.tmp` (for a record, `.<id>.json.tmp`), is created 0600,
/// written and synced, takes the old file's permissions when there was
/// one (so a write never widens them), and is renamed over `path`; then
/// the folder is synced, so the rename survives a power loss too (best
/// effort: the rename has happened by then). A reader sees the old bytes
/// or the new ones, never a mix.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    write_atomic_with(path, bytes, Durability::Full)
}

/// [`write_atomic`] with a plain `fsync` instead of a full flush: the same
/// bytes, the same temporary file and rename, only a cheaper sync.
///
/// Only these files may use it, because a power loss can cost them the
/// latest write and the next hook or ingest rewrites them:
///
/// - the hook state of a session (`context/topic.rs`), and the chip it had
///   (`chips.rs`);
/// - `lessons-asked.json` (`lessons::mark_asked`);
/// - the rules cache (`lessons/rules_cache.rs`);
/// - session records while the session runs (`Session::save`). A session's
///   end, which carries its handoff, uses `Session::save_durable`.
///
/// Nor is the rename: the folder is not synced after it, as it is for
/// [`write_atomic`]. Notes, receipts, snapshots, proposals, packs, guard files,
/// config, dreaming and ingest state keep [`write_atomic`].
pub(crate) fn write_atomic_relaxed(path: &Path, bytes: &[u8]) -> Result<()> {
    write_atomic_with(path, bytes, Durability::Relaxed)
}

fn sync(file: &File, durability: Durability) -> io::Result<()> {
    #[cfg(test)]
    WRITES.with(|w| {
        let (full, relaxed) = w.get();
        w.set(match durability {
            Durability::Full => (full + 1, relaxed),
            Durability::Relaxed => (full, relaxed + 1),
        });
    });
    match durability {
        Durability::Full => file.sync_all(),
        // std's sync_all is F_FULLFSYNC here; ask for a plain fsync,
        // retried on EINTR as std does.
        #[cfg(target_vendor = "apple")]
        Durability::Relaxed => {
            use std::os::fd::AsRawFd as _;
            loop {
                // SAFETY: the descriptor belongs to `file`, which outlives the call.
                if unsafe { libc::fsync(file.as_raw_fd()) } == 0 {
                    return Ok(());
                }
                let err = io::Error::last_os_error();
                if err.kind() != io::ErrorKind::Interrupted {
                    return Err(err);
                }
            }
        }
        // Elsewhere sync_all is already fsync (Linux) or the only choice.
        #[cfg(not(target_vendor = "apple"))]
        Durability::Relaxed => file.sync_all(),
    }
}

fn write_atomic_with(path: &Path, bytes: &[u8], durability: Durability) -> Result<()> {
    let Some(temp) = temp_beside(path) else {
        let err = io::Error::new(io::ErrorKind::InvalidInput, "not a file path");
        return Err(Error::io_at(path, err));
    };
    let permissions = fs::metadata(path).ok().map(|m| m.permissions());
    let _ = fs::remove_file(&temp);
    let written = create_private(&temp, false)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            if let Some(permissions) = permissions {
                file.set_permissions(permissions)?;
            }
            sync(&file, durability)
        })
        .and_then(|()| fs::rename(&temp, path));
    if let Err(err) = written {
        let _ = fs::remove_file(&temp);
        return Err(Error::io_at(path, err));
    }
    if durability == Durability::Full {
        sync_folder(path);
    }
    Ok(())
}

/// Syncs the folder that holds `path`, so a rename into it survives a
/// power loss. Best effort: the rename has happened by then, so a failure
/// here does not make the write fail.
fn sync_folder(path: &Path) {
    #[cfg(test)]
    FOLDER_SYNCS.with(|n| n.set(n.get() + 1));
    let folder = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    if let Ok(folder) = File::open(folder) {
        let _ = folder.sync_all();
    }
}

/// Creates `path` holding `bytes` and never replaces an existing file: the
/// name is claimed with `create_new`, then filled by [`write_atomic`].
pub(crate) fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    create_private(path, true).map_err(|e| Error::io_at(path, e))?;
    write_atomic(path, bytes).inspect_err(|_| {
        let _ = fs::remove_file(path);
    })
}

/// [`write_atomic`] for a file that more than one writer may replace, or
/// whose folder another program can write: the temporary file has a name of
/// its own, `.<name>.<16 random hex>.tmp`, so no other writer and no planted
/// link can share it.
///
/// It is created `O_CREAT | O_EXCL | O_NOFOLLOW` and 0600 (a name already
/// taken is never reused: a new one is tried), written, synced, given the
/// old file's permissions when there was one, and renamed over `path`; then
/// the folder is synced (best effort: the rename has happened by then).
/// A reader sees the old bytes or the new ones, never a mix.
///
/// Only `chips.rs` and the skill toggles' writer call it
/// (`docs/designs/chips.md`, "What a write checks"). `write_atomic` keeps
/// its fixed temporary name and its callers.
pub(crate) fn write_atomic_unique(path: &Path, bytes: &[u8]) -> Result<()> {
    write_atomic_unique_with(path, bytes, &mut random_suffix)
}

/// 16 random lowercase hex digits.
fn random_suffix() -> String {
    let mut raw = [0u8; 8];
    if getrandom::fill(&mut raw).is_err() {
        // No randomness: the clock and the process still make a name that
        // `create_new` will refuse to reuse.
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        raw = ((nanos as u64) ^ u64::from(std::process::id())).to_le_bytes();
    }
    hex(&raw)
}

/// [`write_atomic_unique`] with the temporary name's random part given, so
/// a test can plant a file at a name that would be tried.
pub(crate) fn write_atomic_unique_with(
    path: &Path,
    bytes: &[u8],
    suffix: &mut dyn FnMut() -> String,
) -> Result<()> {
    let Some(name) = path.file_name() else {
        let err = io::Error::new(io::ErrorKind::InvalidInput, "not a file path");
        return Err(Error::io_at(path, err));
    };
    let permissions = fs::symlink_metadata(path)
        .ok()
        .filter(|m| m.is_file())
        .map(|m| m.permissions());
    let mut taken = 0;
    let (temp, mut file) = loop {
        let mut temp_name = OsString::from(".");
        temp_name.push(name);
        temp_name.push(".");
        temp_name.push(suffix());
        temp_name.push(".tmp");
        let temp = path.with_file_name(temp_name);
        match create_exclusive(&temp) {
            Ok(file) => break (temp, file),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists && taken < 16 => taken += 1,
            Err(err) => return Err(Error::io_at(&temp, err)),
        }
    };
    let written = (|| {
        file.write_all(bytes)?;
        if let Some(permissions) = permissions {
            file.set_permissions(permissions)?;
        }
        sync(&file, Durability::Full)?;
        fs::rename(&temp, path)
    })();
    if let Err(err) = written {
        let _ = fs::remove_file(&temp);
        return Err(Error::io_at(path, err));
    }
    sync_folder(path);
    Ok(())
}

/// Creates `path` 0600 with `O_CREAT | O_EXCL | O_NOFOLLOW`: it fails when
/// anything, a link included, is already there.
fn create_exclusive(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(crate::perms::FILE_MODE);
        options.custom_flags(libc::O_NOFOLLOW);
    }
    options.open(path)
}

/// `.<name>.tmp` beside `path`; `None` when `path` has no file name.
fn temp_beside(path: &Path) -> Option<PathBuf> {
    let mut name = OsString::from(".");
    name.push(path.file_name()?);
    name.push(".tmp");
    Some(path.with_file_name(name))
}

/// The visible `*.json` files in `dir`, sorted; none when `dir` is missing.
/// Hidden files, such as a write's temporary file, are passed over.
pub(crate) fn json_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(Error::io_at(dir, err)),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| Error::io_at(dir, e))?;
        let path = entry.path();
        let hidden = entry.file_name().as_encoded_bytes().starts_with(b".");
        let is_json = path.extension().is_some_and(|ext| ext == "json");
        if !hidden && is_json && path.is_file() {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

/// Makes the tests that spawn processes and the tests that take the ingest
/// lock run one at a time. While the kernel spawns a child, the child holds
/// a copy of every open file of the test process until it execs, the ingest
/// lock among them, so an ingest that drops its lock and takes it again
/// can find it still held. A real `cyber` process never spawns while it
/// holds that lock.
#[cfg(test)]
pub(crate) fn serial() -> std::sync::MutexGuard<'static, ()> {
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Running a test alone in a process of its own, for a test that needs its
/// own environment. It goes through here instead of `std::env::set_var`: the
/// child is given its environment when it starts, so no thread of the test
/// process changes the environment while another reads it. C code such as
/// `localtime_r` reads it without Rust's lock, and [`serial()`] cannot stop
/// that.
#[cfg(test)]
pub(crate) mod rerun {
    /// Marks the child process [`alone`] starts; its value is the test.
    const VAR: &str = "CYBER_TEST_RERUN";

    /// Whether this process is the child [`alone`] started for `test`.
    pub(crate) fn is_child(test: &str) -> bool {
        std::env::var_os(VAR).is_some_and(|value| value == test)
    }

    /// Runs `test` (its path in this binary, as `cargo test` prints it)
    /// alone in a new process of this test binary, with `vars` added to its
    /// environment, and panics unless it ran and passed. The caller holds
    /// [`super::serial()`], as every test that spawns a process does.
    pub(crate) fn alone(test: &str, vars: &[(&str, &std::ffi::OsStr)]) {
        let exe = std::env::current_exe().expect("the test binary");
        let out = std::process::Command::new(exe)
            .args([test, "--exact", "--test-threads=1", "--nocapture"])
            .env(VAR, test)
            .envs(vars.iter().copied())
            .stdin(std::process::Stdio::null())
            .output()
            .expect("the test binary runs");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success() && stdout.contains("test result: ok. 1 passed"),
            "{test} failed in its own process:\n{stdout}\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

/// Restores the default action for `SIGPIPE` on Unix, so a command whose
/// output goes into a closed pipe (`cyber dream | head`) ends quietly,
/// as other command-line tools do, instead of panicking in `println!`.
/// Does nothing elsewhere.
pub fn default_sigpipe() {
    #[cfg(unix)]
    // SAFETY: called once at the start of `main`, before any other thread
    // exists; setting a signal's disposition to its default is sound.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_in_lowercase_hex() {
        assert_eq!(
            hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn write_atomic_replaces_and_keeps_permissions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("note.md");
        fs::write(&path, "old\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        }
        write_atomic(&path, b"new\n").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new\n");
        assert!(!temp_beside(&path).unwrap().exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn write_atomic_relaxed_writes_the_same_bytes_and_replaces() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        fs::write(&path, "old\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        }
        WRITES.with(|w| w.set((0, 0)));
        write_atomic_relaxed(&path, b"new\n").unwrap();
        assert_eq!(WRITES.with(|w| w.get()), (0, 1));
        assert_eq!(fs::read(&path).unwrap(), b"new\n");
        assert!(!temp_beside(&path).unwrap().exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        let fresh = dir.path().join("fresh.json");
        write_atomic_relaxed(&fresh, b"{}").unwrap();
        assert_eq!(fs::read(&fresh).unwrap(), b"{}");
        write_atomic(&path, b"full\n").unwrap();
        assert_eq!(WRITES.with(|w| w.get()), (1, 2));
    }

    #[test]
    fn durable_writes_sync_their_folder_and_relaxed_ones_do_not() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("note.md");
        let syncs = || FOLDER_SYNCS.with(|n| n.get());
        FOLDER_SYNCS.with(|n| n.set(0));
        write_atomic_relaxed(&path, b"relaxed\n").unwrap();
        assert_eq!(syncs(), 0);
        write_atomic(&path, b"full\n").unwrap();
        assert_eq!(syncs(), 1);
        write_atomic_unique(&path, b"unique\n").unwrap();
        assert_eq!(syncs(), 2);
        assert_eq!(fs::read(&path).unwrap(), b"unique\n");
    }

    #[cfg(unix)]
    #[test]
    fn write_atomic_unique_replaces_syncs_and_leaves_no_temporary_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("craft.md");
        // A new file is 0600.
        WRITES.with(|w| w.set((0, 0)));
        write_atomic_unique(&path, b"one\n").unwrap();
        assert_eq!(WRITES.with(|w| w.get()), (1, 0), "a full sync");
        assert_eq!(fs::read(&path).unwrap(), b"one\n");
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&path), 0o600);
        // A replaced file keeps its mode.
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        write_atomic_unique(&path, b"two\n").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"two\n");
        assert_eq!(mode(&path), 0o640);
        let names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names, ["craft.md"], "no temporary file is left");
    }

    #[cfg(unix)]
    #[test]
    fn write_atomic_unique_names_its_temporary_file_with_16_random_hex_digits() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("craft.md");
        let mut seen = Vec::new();
        // The temporary name is `.craft.md.<hex>.tmp`: the rename needs it
        // to be beside the target, and the sweep matches this pattern.
        let hold = dir.path().join(".craft.md.0000000000000000.tmp");
        fs::write(&hold, b"x").unwrap();
        let mut next = || {
            let n = random_suffix();
            seen.push(n.clone());
            if seen.len() == 1 {
                "0000000000000000".to_owned()
            } else {
                n
            }
        };
        write_atomic_unique_with(&path, b"ok", &mut next).unwrap();
        assert_eq!(seen.len(), 2, "a taken name is never reused");
        assert!(seen.iter().all(|s| s.len() == 16
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())));
        assert_ne!(seen[0], seen[1], "two writes pick different names");
        assert_eq!(fs::read(&hold).unwrap(), b"x");
    }

    #[cfg(unix)]
    #[test]
    fn write_atomic_unique_refuses_a_folder_and_cleans_up() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("craft.md");
        fs::create_dir(&path).unwrap();
        fs::write(path.join("inside"), b"x").unwrap();
        assert!(write_atomic_unique(&path, b"x").is_err());
        let names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(
            names,
            ["craft.md"],
            "the failed write left no temporary file"
        );
    }

    #[test]
    fn write_new_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("snapshot.md");
        write_new(&path, b"first\n").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"first\n");
        let err = write_new(&path, b"second\n").unwrap_err();
        assert!(
            matches!(&err, Error::Io(e) if e.kind() == io::ErrorKind::AlreadyExists),
            "{err}"
        );
        assert_eq!(fs::read(&path).unwrap(), b"first\n");
        assert!(!temp_beside(&path).unwrap().exists());
    }

    #[test]
    fn one_line_flattens_and_cuts() {
        assert_eq!(flatten(" a \n\t b  c "), "a b c");
        assert_eq!(one_line("a  b\nc", 5), "a b c");
        assert_eq!(one_line("abcdef", 4), "abc…");
        assert_eq!(one_line("abcdef", 0), "…");
    }
}
