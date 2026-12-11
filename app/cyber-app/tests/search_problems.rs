#![allow(clippy::disallowed_methods)]

use cyber_app::search::search;

#[test]
fn a_workspace_that_cannot_be_read_says_the_notes_were_not_searched() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let ws = tmp.path().join("ws");
    std::fs::create_dir_all(ws.join(".cyber")).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(ws.join(".cyber/cyber.toml"), "notes_dir = [[[\n").unwrap();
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
    assert!(
        problem.detail.starts_with("Notes can't be searched"),
        "{}",
        problem.detail
    );
    assert!(r.notes.items.is_empty());
    assert!(
        !home.join("index.sqlite").exists(),
        "a search does not create the index"
    );
}
