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
    /// hippo cannot rebuild uses this.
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
}

/// Replaces `path` with `bytes` atomically. A hidden temporary file beside
/// it, `.<name>.tmp` (for a record, `.<id>.json.tmp`), is created 0600,
/// written and synced, takes the old file's permissions when there was
/// one (so a write never widens them), and is renamed over `path`. A
/// reader sees the old bytes or the new ones, never a mix.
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
/// The rename was never durable either, since the directory is not synced
/// after it. Notes, receipts, snapshots, proposals, packs, guard files,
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
    Ok(())
}

/// Creates `path` holding `bytes` and never replaces an existing file: the
/// name is claimed with `create_new`, then filled by [`write_atomic`].
pub(crate) fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    create_private(path, true).map_err(|e| Error::io_at(path, e))?;
    write_atomic(path, bytes).inspect_err(|_| {
        let _ = fs::remove_file(path);
    })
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
/// can find it still held. A real `hippo` process never spawns while it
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
    const VAR: &str = "HIPPO_TEST_RERUN";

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
/// output goes into a closed pipe (`hippo dream | head`) ends quietly,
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
