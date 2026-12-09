//! A part of a search that cannot be read is said, not shown as nothing found.

// A test builds a temporary home, which writes.
#![allow(clippy::disallowed_methods)]

use hippo_app::search::search;

#[test]
fn a_workspace_that_cannot_be_read_says_the_notes_were_not_searched() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let ws = tmp.path().join("ws");
    std::fs::create_dir_all(ws.join(".hippo")).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    // A workspace file that is not TOML.
    std::fs::write(ws.join(".hippo/hippo.toml"), "notes_dir = [[[\n").unwrap();
    std::fs::write(
        home.join("config.toml"),
        format!(
            "workspace = {:?}\ntranscript_roots = []\n",
            ws.to_string_lossy()
        ),
    )
    .unwrap();

    let r = search(&home, "migrations");
    let problem = r.problem.expect("the failure is said");
    assert!(problem.starts_with("Notes can't be searched"), "{problem}");
    assert!(r.notes.items.is_empty());
    assert!(
        !home.join("index.sqlite").exists(),
        "a search does not create the index"
    );
}
