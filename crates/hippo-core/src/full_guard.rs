//! The checks `hippo ingest --full` makes before it swaps in a new index.
//!
//! A full ingest builds the index again from the transcripts that exist.
//! Agents delete old transcripts, so the index can hold sessions whose
//! transcript is gone, and a rebuild would drop them: the index is then the
//! only copy. [`check`] counts those sessions and refuses unless the person
//! asked to drop them (`--drop-missing`). It also refuses when the disk
//! holding the index clearly cannot take a second copy of it.
//!
//! The sessions are read with a plain read-only query on the `sessions`
//! table, so the check works for an index of any format that has one.

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};

use crate::error::{Error, Result};
use crate::index::FILE_NAME;

/// How long the read-only checks wait for a writer, in milliseconds.
const BUSY_MS: u64 = 5000;

/// Headroom over the size of the current index that a rebuild needs free:
/// the new index can be a little larger than the old one.
const MARGIN_PERCENT: u64 = 10;

/// The sessions a full ingest would drop, as far as the index says.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Missing {
    /// How many parsed sessions point at a transcript that does not exist.
    pub count: u64,
    /// How many of those each tool has, by tool name, sorted.
    pub by_tool: Vec<(String, u64)>,
    /// The earliest `first_turn` among them.
    pub earliest: Option<String>,
    /// The latest `last_turn` among them.
    pub latest: Option<String>,
}

/// Whether the transcript a session is stored at still exists. A session in
/// a database is stored at `<file>#<session id>`: the file is what is
/// looked for.
fn transcript_exists(stored: &str) -> bool {
    if Path::new(stored).exists() {
        return true;
    }
    match stored.rsplit_once('#') {
        Some((file, _)) => Path::new(file).is_file(),
        None => false,
    }
}

/// The refusal for an index the check cannot read: with nothing known
/// about what a rebuild would drop, it does not go on.
fn unreadable(path: &Path, err: &dyn std::fmt::Display) -> Error {
    Error::FullIngestRefused(format!(
        "hippo ingest --full cannot read {} to check what it would drop: {err}. \
         Nothing was changed. To rebuild anyway, run: hippo ingest --full --drop-missing",
        path.display()
    ))
}

/// The parsed sessions in the index at `home` whose transcript is gone.
/// No index file is no sessions. An index that cannot be read is an error:
/// the check never passes for lack of an answer.
pub(crate) fn missing_sessions(home: &Path) -> Result<Missing> {
    let path = home.join(FILE_NAME);
    if !path.is_file() {
        return Ok(Missing::default());
    }
    let conn = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| unreadable(&path, &e))?;
    conn.busy_timeout(std::time::Duration::from_millis(BUSY_MS))
        .map_err(|e| unreadable(&path, &e))?;
    let mut stmt = conn
        .prepare(
            "SELECT tool, transcript_path, first_turn, last_turn FROM sessions WHERE error IS NULL",
        )
        .map_err(|e| unreadable(&path, &e))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<String>>(3)?,
            ))
        })
        .map_err(|e| unreadable(&path, &e))?;
    let mut missing = Missing::default();
    let mut tools: std::collections::BTreeMap<String, u64> = Default::default();
    for row in rows {
        let (tool, stored, first, last) = row.map_err(|e| unreadable(&path, &e))?;
        if transcript_exists(&stored) {
            continue;
        }
        missing.count += 1;
        *tools.entry(tool).or_default() += 1;
        if let Some(first) = first {
            if missing.earliest.as_ref().is_none_or(|e| first < *e) {
                missing.earliest = Some(first);
            }
        }
        if let Some(last) = last {
            if missing.latest.as_ref().is_none_or(|l| last > *l) {
                missing.latest = Some(last);
            }
        }
    }
    missing.by_tool = tools.into_iter().collect();
    Ok(missing)
}

/// The date part of an RFC 3339 timestamp.
fn day(stamp: &str) -> &str {
    stamp.split('T').next().unwrap_or(stamp)
}

fn refusal_for_missing(missing: &Missing) -> String {
    let tools = missing
        .by_tool
        .iter()
        .map(|(tool, n)| format!("{tool} {n}"))
        .collect::<Vec<_>>()
        .join(", ");
    let span = match (&missing.earliest, &missing.latest) {
        (Some(a), Some(b)) => format!(", from {} to {}", day(a), day(b)),
        _ => String::new(),
    };
    format!(
        "hippo ingest --full would drop {} indexed session{} whose transcript no longer exists ({tools}{span}). \
         A full ingest rebuilds the index from the transcripts on disk, so the index may hold the only copy of these. \
         Nothing was changed. `hippo ingest` keeps them. \
         To rebuild anyway and lose them, run: hippo ingest --full --drop-missing",
        missing.count,
        if missing.count == 1 { "" } else { "s" },
    )
}

/// The bytes the index at `home` takes on disk: the file and its sidecars.
fn index_bytes(home: &Path) -> u64 {
    let base = home.join(FILE_NAME);
    ["", "-wal", "-shm"]
        .iter()
        .map(|suffix| {
            let mut name = base.clone().into_os_string();
            name.push(suffix);
            fs::metadata(PathBuf::from(name)).map_or(0, |m| m.len())
        })
        .sum()
}

/// The bytes a crashed rebuild left as `index.sqlite.tmp` and its sidecars.
/// A rebuild removes them first, so they count as free.
fn leftover_bytes(home: &Path) -> u64 {
    let base = home.join(format!("{FILE_NAME}.tmp"));
    ["", "-wal", "-shm"]
        .iter()
        .map(|suffix| {
            let mut name = base.clone().into_os_string();
            name.push(suffix);
            fs::metadata(PathBuf::from(name)).map_or(0, |m| m.len())
        })
        .sum()
}

/// Free bytes for an unprivileged writer on the filesystem holding `dir`.
fn free_bytes(dir: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    // SAFETY: an all-zero `statvfs` is a valid value to overwrite.
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `c` is a valid C string and `stat` a valid out pointer.
    if unsafe { libc::statvfs(c.as_ptr(), &mut stat) } != 0 {
        return None;
    }
    #[allow(clippy::unnecessary_cast)]
    Some((stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64))
}

fn mib(bytes: u64) -> u64 {
    bytes.div_ceil(1024 * 1024)
}

/// The refusal when `free` bytes cannot take a new copy of an index of
/// `size` bytes, else none.
fn refusal_for_space(size: u64, free: u64, home: &Path) -> Option<String> {
    let needed = size.saturating_add(size / 100 * MARGIN_PERCENT);
    if free >= needed {
        return None;
    }
    Some(format!(
        "hippo ingest --full needs about {} MiB free beside {} to build a new index while the old one stays, and {} MiB is free. \
         Nothing was changed. Free some space and run it again.",
        mib(needed),
        home.display(),
        mib(free),
    ))
}

/// The sessions in the index being built (`new`, open on `conn`) that the
/// index at `old` has and the new one lacks, counted after the files were
/// read and before the swap. This catches what the early check cannot:
/// transcripts deleted while the rebuild ran, files outside the configured
/// roots, sessions deleted inside a database that remains, and files that
/// no longer parse.
pub(crate) fn lost_in_rebuild(conn: &Connection, old: &Path) -> Result<u64> {
    if !old.is_file() {
        return Ok(0);
    }
    let uri = format!("file:{}?mode=ro", uri_escape(old));
    let run = || -> rusqlite::Result<u64> {
        conn.execute("ATTACH DATABASE ?1 AS old", [&uri])?;
        let counted: rusqlite::Result<i64> = conn.query_row(
            "SELECT count(*) FROM old.sessions WHERE error IS NULL \
             AND id NOT IN (SELECT id FROM main.sessions WHERE error IS NULL)",
            [],
            |row| row.get(0),
        );
        let _ = conn.execute("DETACH DATABASE old", []);
        Ok(counted?.max(0) as u64)
    };
    run().map_err(|e| unreadable(old, &e))
}

/// Copies the old index's scope rows into the index being built (`new`,
/// open on `conn`) for every session both hold, replacing the rows the
/// walk wrote. No old index, or one without the table, changes nothing.
/// An old index that can't be read (a rebuild `--drop-missing` forced)
/// keeps the fresh rows with a warning: only a failed write is an error.
pub(crate) fn keep_scopes(conn: &Connection, old: &Path) -> Result<()> {
    if !old.is_file() {
        return Ok(());
    }
    let uri = format!("file:{}?mode=ro", uri_escape(old));
    if let Err(err) = conn.execute("ATTACH DATABASE ?1 AS old", [&uri]) {
        tracing::warn!(path = %old.display(), "cannot read the old index's scopes: {err}");
        return Ok(());
    }
    let has = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM old.sqlite_master WHERE name = 'session_scopes')",
        [],
        |row| row.get::<_, bool>(0),
    );
    let copied = match has {
        Ok(true) => conn
            .execute(
                "INSERT OR REPLACE INTO main.session_scopes \
                 SELECT s.* FROM old.session_scopes s \
                 WHERE s.session_id IN (SELECT id FROM main.sessions)",
                [],
            )
            .map(drop)
            .map_err(Error::from),
        Ok(false) => Ok(()),
        Err(err) => {
            tracing::warn!(path = %old.display(), "cannot read the old index's scopes: {err}");
            Ok(())
        }
    };
    let _ = conn.execute("DETACH DATABASE old", []);
    copied
}

/// Percent-escapes a path for a SQLite `file:` URI.
fn uri_escape(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut out = String::new();
    for &b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The refusal when `count` sessions of the old index are not in the new one.
pub(crate) fn refusal_for_lost(count: u64) -> Error {
    Error::FullIngestRefused(format!(
        "hippo ingest --full would drop {count} indexed session{} it did not read again: the transcript is gone, \
         lies outside the configured transcript roots, or no longer parses. \
         The index was not changed. `hippo ingest` keeps them. \
         To rebuild anyway and lose them, run: hippo ingest --full --drop-missing",
        if count == 1 { "" } else { "s" },
    ))
}

/// Refuses a full ingest that would drop sessions whose transcripts are
/// gone (unless `drop_missing`), or that has too little disk to run. Called
/// with the ingest lock held, before anything is written.
pub(crate) fn check(home: &Path, drop_missing: bool) -> Result<()> {
    if !drop_missing {
        let missing = missing_sessions(home)?;
        if missing.count > 0 {
            return Err(Error::FullIngestRefused(refusal_for_missing(&missing)));
        }
    }
    let size = index_bytes(home);
    if size > 0 {
        if let Some(free) = free_bytes(home).map(|f| f.saturating_add(leftover_bytes(home))) {
            if let Some(message) = refusal_for_space(size, free, home) {
                return Err(Error::FullIngestRefused(message));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index_with(home: &Path, rows: &[(&str, &str, Option<&str>)]) {
        let conn = Connection::open(home.join(FILE_NAME)).unwrap();
        conn.execute_batch(
            "CREATE TABLE sessions(id TEXT PRIMARY KEY, tool TEXT NOT NULL, transcript_path TEXT NOT NULL, first_turn TEXT, last_turn TEXT, file_hash TEXT NOT NULL, error TEXT);",
        )
        .unwrap();
        for (i, (tool, path, error)) in rows.iter().enumerate() {
            conn.execute(
                "INSERT INTO sessions VALUES(?1, ?2, ?3, '2026-01-02T03:04:05Z', '2026-02-03T00:00:00Z', 'h', ?4)",
                rusqlite::params![format!("s{i}"), tool, path, error],
            )
            .unwrap();
        }
    }

    #[test]
    fn an_unreadable_index_is_refused_not_passed() {
        let home = tempfile::tempdir().unwrap();
        // Garbage bytes.
        fs::write(home.path().join(FILE_NAME), vec![7u8; 4096]).unwrap();
        let err = check(home.path(), false).unwrap_err().to_string();
        assert!(err.contains("cannot read"), "{err}");
        assert!(err.contains("Nothing was changed"), "{err}");
        check(home.path(), true).unwrap();
        // A database without a sessions table.
        fs::remove_file(home.path().join(FILE_NAME)).unwrap();
        let conn = Connection::open(home.path().join(FILE_NAME)).unwrap();
        conn.execute_batch("CREATE TABLE other(x);").unwrap();
        drop(conn);
        let err = check(home.path(), false).unwrap_err();
        assert!(matches!(err, Error::FullIngestRefused(_)), "{err}");
    }

    #[test]
    fn leftover_and_wal_bytes_are_counted() {
        let home = tempfile::tempdir().unwrap();
        fs::write(home.path().join(FILE_NAME), [0u8; 100]).unwrap();
        fs::write(home.path().join("index.sqlite-wal"), [0u8; 50]).unwrap();
        fs::write(home.path().join("index.sqlite.tmp"), [0u8; 30]).unwrap();
        assert_eq!(index_bytes(home.path()), 150);
        assert_eq!(leftover_bytes(home.path()), 30);
    }

    #[test]
    fn uri_escape_keeps_paths_safe() {
        assert_eq!(
            uri_escape(Path::new("/a b/c#d?e%f")),
            "/a%20b/c%23d%3Fe%25f"
        );
    }

    #[test]
    fn no_index_means_nothing_missing() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(missing_sessions(home.path()).unwrap(), Missing::default());
        check(home.path(), false).unwrap();
    }

    #[test]
    fn counts_only_parsed_sessions_whose_file_is_gone() {
        let home = tempfile::tempdir().unwrap();
        let kept = home.path().join("kept.jsonl");
        fs::write(&kept, "x").unwrap();
        let db = home.path().join("opencode.db");
        fs::write(&db, "x").unwrap();
        let in_db = format!("{}#ses_1", db.display());
        let gone_in_db = format!("{}#ses_2", home.path().join("no.db").display());
        let kept = kept.to_string_lossy().into_owned();
        index_with(
            home.path(),
            &[
                ("claude-code", &kept, None),
                ("claude-code", "/no/such/a.jsonl", None),
                ("codex", "/no/such/b.jsonl", None),
                ("codex", "/no/such/failed.jsonl", Some("bad")),
                ("opencode", &in_db, None),
                ("opencode", &gone_in_db, None),
            ],
        );
        let missing = missing_sessions(home.path()).unwrap();
        assert_eq!(missing.count, 3);
        assert_eq!(
            missing.by_tool,
            vec![
                ("claude-code".to_owned(), 1),
                ("codex".to_owned(), 1),
                ("opencode".to_owned(), 1)
            ]
        );
        assert_eq!(missing.earliest.as_deref(), Some("2026-01-02T03:04:05Z"));
        assert_eq!(missing.latest.as_deref(), Some("2026-02-03T00:00:00Z"));
    }

    #[test]
    fn refuses_unless_told_to_drop() {
        let home = tempfile::tempdir().unwrap();
        index_with(home.path(), &[("claude-code", "/no/such/a.jsonl", None)]);
        let err = check(home.path(), false).unwrap_err().to_string();
        assert!(err.contains("would drop 1 indexed session "), "{err}");
        assert!(err.contains("claude-code 1"), "{err}");
        assert!(err.contains("from 2026-01-02 to 2026-02-03"), "{err}");
        assert!(err.contains("--drop-missing"), "{err}");
        check(home.path(), true).unwrap();
    }

    #[test]
    fn refuses_when_the_disk_is_too_small() {
        let home = Path::new("/h");
        let size = 100 * 1024 * 1024;
        assert!(refusal_for_space(size, size * 2, home).is_none());
        assert!(refusal_for_space(size, size + size / 10, home).is_none());
        let message = refusal_for_space(size, size / 2, home).unwrap();
        assert!(message.contains("110 MiB"), "{message}");
        assert!(message.contains("50 MiB is free"), "{message}");
        assert!(message.contains("Nothing was changed"), "{message}");
    }

    #[test]
    fn free_space_of_a_real_directory_is_known() {
        let dir = tempfile::tempdir().unwrap();
        assert!(free_bytes(dir.path()).unwrap() > 0);
    }
}
