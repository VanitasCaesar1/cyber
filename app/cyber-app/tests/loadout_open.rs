//! "Open in editor" is offered for a regular file only: the system opens what a link points
//! to, which could be an app or a script, and cyber itself refuses a chip that is a link.

// A test builds a temporary home with links, which writes.
#![allow(clippy::disallowed_methods)]

use std::os::unix::fs::symlink;

use cyber_app::data::HomeData;
use cyber_app::loadout::{self, LoadoutData};
use cyber_app::shell::Section;
use cyber_app::{State, view};
use cyber_core::hooks::AgentDirs;
use rune::{Env, Runtime};
use serde_json::Value;

fn runtime(loadout: LoadoutData) -> Runtime<State> {
    let mut d = cyber_app::data::load(
        std::path::Path::new("/nonexistent-cyber-home"),
        &AgentDirs::default(),
        time::macros::datetime!(2026-12-09 12:00 UTC),
    );
    d.loadout = loadout;
    let data: HomeData = d;
    let state = State {
        section: Section::Loadout,
        data: Some(data),
        home: "/nonexistent-cyber-home".into(),
        dirs: AgentDirs::default(),
        ..State::default()
    };
    let mut rt = Runtime::new(
        state,
        view,
        (1100.0, 720.0),
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    rt.frame(0.0);
    rt
}

fn has_button(tree: &Value, name: &str) -> bool {
    let mut stack = vec![tree];
    while let Some(n) = stack.pop() {
        if n["role"] == "button" && n["name"] == name {
            return true;
        }
        if let Some(children) = n["children"].as_array() {
            stack.extend(children);
        }
    }
    false
}

/// A home whose chips folder has a plain chip and a link to a file outside it.
fn home_with_a_link() -> (tempfile::TempDir, std::path::PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    std::fs::create_dir_all(home.join("chips")).unwrap();
    std::fs::write(home.join("chips/craft.md"), "# Craft\nUI work.\n").unwrap();
    std::fs::write(tmp.path().join("run.command"), "#!/bin/sh\n").unwrap();
    symlink(tmp.path().join("run.command"), home.join("chips/linked.md")).unwrap();
    (tmp, home)
}

#[test]
fn a_chip_that_is_a_link_is_not_offered_for_opening() {
    let (_tmp, home) = home_with_a_link();
    let data = loadout::load(&home);
    let row = |n: &str| data.chips.iter().find(|c| c.name == n).unwrap();
    assert!(row("craft").can_open);
    assert!(!row("linked").can_open, "a link is not a regular file");

    // The detail of the plain chip has the button; the detail of the link does not.
    let mut rt = runtime(data);
    rt.click("loadout/socket/craft");
    rt.frame(1.0 / 60.0);
    assert!(has_button(&rt.accessibility_json(), "Open in editor"));
    rt.click("loadout/socket/linked");
    rt.frame(2.0 / 60.0);
    assert!(
        !has_button(&rt.accessibility_json(), "Open in editor"),
        "no button for a link"
    );
}

#[test]
fn a_chip_swapped_for_a_link_after_the_read_is_not_opened() {
    let (tmp, home) = home_with_a_link();
    let data = loadout::load(&home);
    let mut rt = runtime(data);
    rt.click("loadout/socket/craft");
    rt.frame(1.0 / 60.0);
    // The file becomes a link after the board was read.
    std::fs::remove_file(home.join("chips/craft.md")).unwrap();
    symlink(tmp.path().join("run.command"), home.join("chips/craft.md")).unwrap();
    rt.click("loadout/open");
    rt.frame(2.0 / 60.0);
    assert!(rt.take_path_requests().is_empty(), "nothing was opened");
    assert!(rt.state.loadout_problem.is_some(), "and it says so");
}

#[test]
fn open_in_editor_is_a_named_button_that_asks_the_system_to_open_a_plain_chip() {
    let (_tmp, home) = home_with_a_link();
    let mut rt = runtime(loadout::load(&home));
    rt.click("loadout/socket/craft");
    rt.frame(1.0 / 60.0);
    assert!(has_button(&rt.accessibility_json(), "Open in editor"));
    rt.click("loadout/open");
    rt.frame(2.0 / 60.0);
    let asked = rt.take_path_requests();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].path, home.join("chips/craft.md"));
    assert!(rt.state.loadout_problem.is_none());
}
