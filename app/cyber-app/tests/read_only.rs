#![allow(clippy::disallowed_methods)]

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use cyber_app::data;
use cyber_core::hooks::AgentDirs;
use time::macros::datetime;

type Listing = Vec<(PathBuf, u64, SystemTime)>;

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

fn scratch() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let ws = tmp.path().join("ws");
    std::fs::create_dir_all(ws.join(".cyber")).unwrap();
    std::fs::create_dir_all(ws.join("notes")).unwrap();
    std::fs::write(
        ws.join(".cyber/cyber.toml"),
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
    {
        use cyber_core::adapters::Role;
        use cyber_core::index::{Index, SessionSource, Turn};
        use cyber_core::records::Tool;
        let mut index = Index::open(&home, true).unwrap();
        let turns = [Turn {
            ordinal: 0,
            role: Role::User,
            ts: datetime!(2026-12-08 10:00 UTC),
            tool_name: None,
            text: cyber_core::redact::redact("how do hooks run migrations"),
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

    let loaded = data::load(&home, &dirs, datetime!(2026-12-09 12:00 UTC)).unwrap();
    assert!(
        loaded.overview().unwrap().eligible <= 1,
        "the scratch home was read"
    );

    assert!(!loaded.settings().unwrap().dream_at.is_empty());
    assert!(cyber_app::settings::dir_size(&home).is_some());
    assert!(cyber_app::settings::free_bytes(&home).is_some());

    let chips = cyber_app::loadout::load(&home);
    assert!(chips.on && chips.chips.len() == 1, "the chip was read");

    let found = cyber_app::search::search(&home, "migrations");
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

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

#[test]
fn only_the_runner_spawns_a_process() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    let mut spawners = Vec::new();
    for f in files {
        let text = std::fs::read_to_string(&f).unwrap();
        let code = text.split("#[cfg(test)]").next().unwrap_or("");
        if code.contains("Command::new") || code.contains("process::Command") {
            spawners.push(f.strip_prefix(&src).unwrap().to_path_buf());
        }
    }
    assert_eq!(
        spawners,
        [PathBuf::from("run.rs")],
        "the runner is the one process-spawning path"
    );
}

#[test]
fn only_actions_writes_a_rule_or_installs_a_hook() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    let writes = [
        "lessons::keep_rule",
        "lessons::dismiss",
        "lessons::undo",
        "lessons::restore",
        "hooks::install_file",
        "hooks::install(",
        "hooks::install_all",
    ];
    let mut writers = Vec::new();
    for f in files {
        let text = std::fs::read_to_string(&f).unwrap();
        let code = text.split("#[cfg(test)]").next().unwrap_or("");
        if writes.iter().any(|w| code.contains(w)) {
            writers.push(f.strip_prefix(&src).unwrap().to_path_buf());
        }
    }
    assert_eq!(
        writers,
        [PathBuf::from("actions.rs")],
        "a rule is kept or dismissed, and a hook installed, in actions.rs alone"
    );
}

#[test]
fn turning_chips_on_is_the_one_write_that_makes_a_folder_and_it_makes_only_that_folder() {
    let (tmp, home) = scratch();
    std::fs::remove_dir_all(home.join("chips")).unwrap();
    let before = snapshot(tmp.path());
    assert!(!cyber_app::loadout::load(&home).on);
    assert_eq!(snapshot(tmp.path()), before, "reading made nothing");

    let made = cyber_app::loadout_edit::confirm_turn_on(
        &home,
        &cyber_app::loadout_edit::Person::present(),
    )
    .unwrap();
    assert_eq!(made, home.join("chips"));

    let after = snapshot(tmp.path());
    let added: Vec<_> = after.iter().filter(|e| !before.contains(e)).collect();
    assert_eq!(added.len(), 1, "{added:?}");
    assert_eq!(added[0].0, home.join("chips"));
    assert!(
        before
            .iter()
            .all(|(p, ..)| after.iter().any(|(q, ..)| q == p)),
        "nothing was removed"
    );
    assert!(cyber_app::loadout::load(&home).on);
}

fn sources_containing(needles: &[&str]) -> Vec<PathBuf> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    let mut found = Vec::new();
    for f in files {
        let text = std::fs::read_to_string(&f).unwrap();
        let code = text.split("#[cfg(test)]").next().unwrap_or("");
        if needles.iter().any(|n| code.contains(n)) {
            found.push(f.strip_prefix(&src).unwrap().to_path_buf());
        }
    }
    found
}

#[test]
fn only_prefs_rs_writes_the_preferences() {
    assert_eq!(
        sources_containing(&["NSUserDefaults"]),
        [PathBuf::from("prefs.rs")],
        "the appearance is stored through NSUserDefaults in prefs.rs alone"
    );
}

#[test]
fn only_login_rs_registers_the_login_item() {
    assert_eq!(
        sources_containing(&["SMAppService"]),
        [PathBuf::from("login.rs")],
        "Open at login is read from and written to the service in login.rs alone"
    );
}

#[test]
fn the_app_stores_no_preference_in_a_file() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let prefs = std::fs::read_to_string(src.join("prefs.rs")).unwrap();
    let code = prefs.split("#[cfg(test)]").next().unwrap_or("");
    assert!(!code.contains("std::fs"), "prefs.rs writes no file");
}
