//! The app only reads: loading what each screen draws leaves a home as it was.
//!
//! Every screen's data is read over a scratch home that has what the reads would write if
//! they could: a workspace whose `hippo.toml` tightens a security setting (`[guard] fail =
//! "closed"` on a machine that has accepted nothing, which `Workspace::load` records under
//! `accepted/`), an index, sessions, a lesson, a note, chips, and a hook log. The files are
//! listed with their sizes and modification times before and after, and the two lists must be
//! the same. SQLite's own `-wal` and `-shm` scratch beside a WAL index, which any reader may
//! leave, is the one thing left out of the list.
//!
//! This is the test `app/clippy.toml` names for what clippy cannot see: a write made inside a
//! `hippo-core` function.

// A test builds a temporary home, which writes.
#![allow(clippy::disallowed_methods)]

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use hippo_app::data;
use hippo_core::hooks::AgentDirs;
use time::macros::datetime;

type Listing = Vec<(PathBuf, u64, SystemTime)>;

/// Every file under `dir`, with size and modification time; empty folders too, so a created
/// folder shows. SQLite's `-wal` and `-shm` are left out.
fn snapshot(dir: &Path) -> Listing {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let mut empty = true;
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            empty = false;
            let name = e.file_name().to_string_lossy().into_owned();
            let meta = std::fs::symlink_metadata(e.path()).unwrap();
            if meta.is_dir() {
                stack.push(e.path());
            } else if !(name.ends_with("-wal") || name.ends_with("-shm")) {
                out.push((e.path(), meta.len(), meta.modified().unwrap()));
            }
        }
        if empty {
            out.push((d.clone(), 0, SystemTime::UNIX_EPOCH));
        }
    }
    out.sort();
    out
}

/// A home with a workspace whose file tightens a setting, an index with a session, a lesson,
/// a note and chips.
///
/// The workspace is the case that wrote: its file sets `[guard] fail = "closed"`, a tightening.
fn scratch() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let ws = tmp.path().join("ws");
    std::fs::create_dir_all(ws.join(".hippo")).unwrap();
    std::fs::create_dir_all(ws.join("notes")).unwrap();
    std::fs::write(
        ws.join(".hippo/hippo.toml"),
        "notes_dir = \"notes\"\nentry_note = \"notes/A.md\"\n\n[guard]\nfail = \"closed\"\n",
    )
    .unwrap();
    std::fs::write(
        ws.join("notes/A.md"),
        "# A\n\nRun migrations before tests.\n",
    )
    .unwrap();
    std::fs::create_dir_all(home.join("chips")).unwrap();
    std::fs::write(home.join("chips/craft.md"), "# Craft\nUI work.\n").unwrap();
    std::fs::write(
        home.join("config.toml"),
        format!(
            "workspace = {:?}\ntranscript_roots = []\n",
            ws.to_string_lossy()
        ),
    )
    .unwrap();
    // An index with a session, written by the engine, then closed.
    {
        use hippo_core::adapters::Role;
        use hippo_core::index::{Index, SessionSource, Turn};
        use hippo_core::records::Tool;
        let mut index = Index::open(&home, true).unwrap();
        let turns = [Turn {
            ordinal: 0,
            role: Role::User,
            ts: datetime!(2026-12-08 10:00 UTC),
            tool_name: None,
            text: hippo_core::redact::redact("how do hooks run migrations"),
        }];
        let source = SessionSource {
            id: "s1",
            tool: Tool::ClaudeCode,
            transcript_path: Path::new("/t/s1.jsonl"),
            file_hash: "h1",
        };
        index.replace_session(&source, &turns).unwrap();
    }
    (tmp, home)
}

#[test]
fn loading_each_screen_leaves_the_home_as_it_was() {
    let (tmp, home) = scratch();
    let dirs = AgentDirs {
        user_home: Some(tmp.path().to_path_buf()),
        claude_config_dir: None,
        codex_home: None,
    };
    let before = snapshot(tmp.path());
    assert!(
        !before
            .iter()
            .any(|(p, _, _)| p.starts_with(home.join("accepted"))),
        "nothing is recorded yet"
    );

    // Home's data.
    let loaded = data::load(&home, &dirs, datetime!(2026-12-09 12:00 UTC));
    assert!(loaded.eligible <= 1, "the scratch home was read");

    // Settings: its own parts come with Home's data; the size walk and the free space are reads.
    assert!(!loaded.settings.dream_at.is_empty());
    assert!(hippo_app::settings::dir_size(&home).is_some());
    assert!(hippo_app::settings::free_bytes(&home).is_some());

    // The Loadout's chips, with the size of each and what Claude Code would be given.
    let chips = hippo_app::loadout::load(&home);
    assert!(chips.on && chips.chips.len() == 1, "the chip was read");

    // Search: rules, notes and the index.
    let found = hippo_app::search::search(&home, "migrations");
    assert_eq!(found.problem, None);
    assert_eq!(found.notes.total, 1, "the note was searched");
    assert_eq!(found.sessions.total, 1, "the index was searched");

    let after = snapshot(tmp.path());
    assert_eq!(
        before, after,
        "reading changed, created or removed a file under the home"
    );
    assert!(
        !home.join("accepted").exists(),
        "a tightened setting is not recorded by a read"
    );
}
