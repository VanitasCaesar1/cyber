//! The search sheet, headless: ⌘K and the top bar open it, Esc closes it, the groups read as
//! headings and lists, the arrows move, and a row copies or opens.

use hippo_app::search::{Action, Group, Item, Results};
use hippo_app::shell::Section;
use hippo_app::{State, view};
use hippo_core::hooks::AgentDirs;
use rune::{Env, Key, KeyEvent, Mods, Runtime};
use serde_json::Value;

fn runtime() -> Runtime<State> {
    let state = State {
        home: "/nonexistent-hippo-home".into(),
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
    // The window's key handler, which a bare runtime does not carry.
    rt.on_key = hippo_app::spec().on_key;
    rt.frame(0.0);
    rt
}

fn cmd(c: char) -> KeyEvent {
    KeyEvent {
        key: Key::Command(c),
        mods: Mods {
            cmd: true,
            ..Mods::default()
        },
    }
}

fn press(rt: &mut Runtime<State>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    rt.frame(1.0 / 60.0);
}

fn item(key: &str, title: &str, action: Action) -> Item {
    Item {
        key: key.into(),
        title: title.into(),
        detail: "a detail".into(),
        action,
    }
}

fn found() -> Results {
    Results {
        query: "migrations".into(),
        memory: Group {
            total: 1,
            items: vec![item(
                "memory/1",
                "Run migrations before tests",
                Action::Copy("Run migrations first.".into()),
            )],
        },
        notes: Group {
            total: 7,
            items: (0..5)
                .map(|i| {
                    item(
                        &format!("note/{i}"),
                        &format!("Note {i}"),
                        Action::Copy(String::new()),
                    )
                })
                .collect(),
        },
        sessions: Group {
            total: 1,
            items: vec![item(
                "session/abc",
                "Claude Code, 9 Dec",
                Action::Copy("hippo show session abc".into()),
            )],
        },
        problem: None,
    }
}

fn nodes(tree: &Value) -> Vec<&Value> {
    let mut out = vec![tree];
    if let Some(children) = tree["children"].as_array() {
        for child in children {
            out.extend(nodes(child));
        }
    }
    out
}

fn has(tree: &Value, role: &str, name: &str) -> bool {
    nodes(tree)
        .iter()
        .any(|n| n["role"] == role && n["name"] == name)
}

#[test]
fn command_k_and_the_search_button_open_the_sheet_and_escape_closes_it() {
    let mut rt = runtime();
    assert!(!rt.state.search.open);
    rt.key(cmd('k'));
    rt.frame(1.0 / 60.0);
    assert!(rt.state.search.open, "⌘K opens it");
    rt.settle_all();
    rt.frame(0.0);
    press(&mut rt, Key::Escape);
    assert!(!rt.state.search.open, "Esc closes it");
    rt.click("search");
    rt.frame(1.0 / 60.0);
    assert!(rt.state.search.open, "the top bar's button opens it");
    rt.key(cmd('k'));
    rt.frame(1.0 / 60.0);
    assert!(!rt.state.search.open, "⌘K again closes it");
}

#[test]
fn the_command_digits_switch_sections() {
    let mut rt = runtime();
    for (c, section) in [
        ('2', Section::Memory),
        ('3', Section::Activity),
        ('4', Section::Settings),
        ('1', Section::Home),
        (',', Section::Settings),
    ] {
        rt.key(cmd(c));
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.section, section, "⌘{c}");
    }
}

#[test]
fn groups_are_headings_with_their_counts_and_lists_of_named_rows() {
    let mut rt = runtime();
    rt.state.search.open = true;
    rt.state.search.query.text = "migrations".into();
    rt.state.search.results = found();
    rt.frame(1.0 / 60.0);
    rt.settle_all();
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(has(&tree, "heading", "Memory, 1"));
    assert!(has(&tree, "heading", "Notes, 7"));
    assert!(has(&tree, "heading", "Sessions, 1"));
    assert!(has(
        &tree,
        "button",
        "Run migrations before tests: a detail"
    ));
    let rows = nodes(&tree)
        .iter()
        .filter(|n| {
            n["role"] == "button"
                && n["name"]
                    .as_str()
                    .is_some_and(|s| s.ends_with(": a detail"))
        })
        .count();
    assert_eq!(rows, 1 + 5 + 1, "at most five a group");
}

#[test]
fn the_arrows_move_and_stop_at_the_ends_and_a_row_copies_its_command() {
    let mut rt = runtime();
    rt.state.search.open = true;
    rt.state.search.results = found();
    rt.frame(1.0 / 60.0);
    rt.settle_all();
    rt.frame(0.0);
    press(&mut rt, Key::Up);
    assert_eq!(rt.state.search.selected, 0, "no row above the first");
    for _ in 0..20 {
        press(&mut rt, Key::Down);
    }
    assert_eq!(rt.state.search.selected, 6, "the last of seven rows");
    rt.click("search/row/6");
    rt.frame(1.0 / 60.0);
    assert_eq!(
        rt.state.copied.as_ref().map(|c| c.0.as_str()),
        Some("search/copy/hippo show session abc")
    );
}

#[test]
fn nothing_found_names_the_query_and_keeps_the_field() {
    let mut rt = runtime();
    rt.state.search.open = true;
    rt.state.search.results = Results {
        query: "zebra".into(),
        ..Results::default()
    };
    rt.state.search.query.text = "zebra".into();
    rt.frame(1.0 / 60.0);
    rt.settle_all();
    rt.frame(0.0);
    assert!(rt.find("search/empty").is_some());
    assert!(rt.find("search/input").is_some(), "the field stays");
}

#[test]
fn an_empty_field_shows_no_results_and_no_empty_state() {
    let mut rt = runtime();
    rt.state.search.open = true;
    rt.frame(1.0 / 60.0);
    rt.settle_all();
    rt.frame(0.0);
    assert!(rt.find("search/input").is_some());
    assert!(rt.find("search/empty").is_none());
}

#[test]
fn a_query_that_finds_nothing_in_a_home_that_is_not_there_is_nothing_found() {
    let mut s = State {
        home: "/nonexistent-hippo-home".into(),
        dirs: AgentDirs::default(),
        ..State::default()
    };
    s.ask_now("anything");
    assert!(s.search.results.is_empty());
    assert_eq!(s.search.results.query, "anything");
}

#[test]
fn a_typed_query_is_searched_in_the_background_and_the_answer_names_its_query() {
    let mut s = State {
        home: "/nonexistent-hippo-home".into(),
        dirs: AgentDirs::default(),
        ..State::default()
    };
    s.search.query.text = " anything ".into();
    s.ask();
    for _ in 0..100 {
        if let Some(found) = s.search.loader.take() {
            assert_eq!(found.query, "anything", "trimmed");
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("no answer in two seconds");
}
