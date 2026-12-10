#![allow(clippy::disallowed_methods)] // tests build temporary workspaces

mod common;

use std::fs;
use std::path::PathBuf;

use cyber_core::config::{self, InitOptions, Workspace};
use cyber_core::dream;
use cyber_view::brain;

fn history(ws: &Workspace) -> dream::History {
    dream::history(ws).unwrap()
}

#[test]
fn rows_are_sorted_by_path_with_titles_and_lint_counts() {
    let env = common::env();
    common::note(
        &env,
        "brain/b.md",
        "# Bee\n\nsee [[Nowhere]] and [[Nothing]]\n",
    );
    common::note(&env, "brain/Z.md", "---\ntype: topic\n---\n# Zed\n");
    common::note(
        &env,
        "brain/sub/a.md",
        "---\ntype: topic\n---\nno heading\n",
    );
    let ws = common::workspace(&env);
    let got = brain::load(&ws, &history(&ws));
    let paths: Vec<_> = got.rows.iter().map(|r| r.path.clone()).collect();
    // Byte order: upper-case before lower-case, `b.md` before `sub/`.
    assert_eq!(
        paths,
        ["brain/Z.md", "brain/b.md", "brain/sub/a.md"].map(PathBuf::from)
    );
    let titles: Vec<_> = got.rows.iter().map(|r| r.title.as_str()).collect();
    assert_eq!(titles, ["Zed", "Bee", "a"]);
    // `b.md`: missing frontmatter and two dangling links.
    let lint: Vec<_> = got.rows.iter().map(|r| r.lint).collect();
    assert_eq!(lint, [0, 3, 0]);
}

#[test]
fn a_title_with_a_hidden_character_is_escaped() {
    let env = common::env();
    common::note(&env, "brain/a.md", "# Safe\u{202E}Text\n");
    let ws = common::workspace(&env);
    let got = brain::load(&ws, &history(&ws));
    assert_eq!(got.rows[0].title, "Safe\\u{202E}Text");
}

/// A notes directory written `./brain` gives the paths `brain` gives.
#[test]
fn a_dot_slash_notes_directory_gives_the_same_row_paths() {
    let plain = common::env();
    common::note(&plain, "brain/a.md", "# A\n\n[[b]]\n");
    common::note(&plain, "brain/sub/b.md", "# B\n");
    let ws = common::workspace(&plain);
    let want = brain::load(&ws, &history(&ws));

    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let root = dir.path().join("work");
    fs::create_dir_all(root.join("brain/sub")).unwrap();
    config::init_in(
        &home,
        InitOptions {
            workspace: Some(root.clone()),
            notes_dir: Some("./brain".into()),
            entry_note: Some("brain/index.md".into()),
            add_roots: Vec::new(),
            force: false,
        },
    )
    .unwrap();
    fs::write(root.join("brain/a.md"), "# A\n\n[[b]]\n").unwrap();
    fs::write(root.join("brain/sub/b.md"), "# B\n").unwrap();
    let ws = Workspace::load(&config::Config::load_in(&home).unwrap()).unwrap();
    assert_eq!(ws.notes_dir.as_os_str(), "./brain");
    let got = brain::load(&ws, &history(&ws));

    let paths = |b: &brain::Brain| b.rows.iter().map(|r| r.path.clone()).collect::<Vec<_>>();
    assert_eq!(paths(&got), paths(&want));
}
