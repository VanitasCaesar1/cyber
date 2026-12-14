#![allow(clippy::disallowed_methods)]

use std::path::PathBuf;

use cyber_app::loadout_edit::Person;
use cyber_app::memory::Phase;
use cyber_app::shell::Section;
use cyber_app::ui::toast::Kind;
use cyber_app::{State, search, view};
use cyber_core::hooks::AgentDirs;
use cyber_core::lessons::{self, Lesson, Status as LessonStatus};
use rune::{Env, Key, KeyEvent, Mods, Runtime};
use serde_json::Value;

const NEWEST: &str = "01J00000000000000000000R03";
const MIDDLE: &str = "01J00000000000000000000R02";
const OLDEST: &str = "01J00000000000000000000R01";

fn lesson(id: &str, hour: u8, title: &str, rule: &str) -> Lesson {
    let at = format!("2026-12-08T{hour:02}:00:00Z");
    let record = serde_json::json!({
        "id": id,
        "kind": "correction",
        "key": format!("k-{id}"),
        "title": title,
        "rule": rule,
        "evidence": [{
            "session": "s1",
            "ordinal": 0,
            "project": "api",
            "at": at,
            "quote": "format it",
        }],
        "seen": {"sessions": 3, "profiles": [], "first": at, "last": at},
        "status": "pending",
        "created": at,
        "updated": at,
        "why": "names a command: cargo",
    });
    serde_json::from_value(record).expect("a lesson record")
}

fn scratch(count: usize) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("config.toml"), "transcript_roots = []\n").unwrap();
    let rules = [
        (
            OLDEST,
            10,
            "Run the formatter",
            "Run cargo fmt before every commit.",
        ),
        (
            MIDDLE,
            11,
            "Seed the data",
            "Seed the data after the migrations run, then check the schema. Skipping the seed makes the suite fail in ways that look unrelated.",
        ),
        (
            NEWEST,
            12,
            "Name the branch",
            "Name the branch before the first push.",
        ),
    ];
    for (id, hour, title, rule) in rules.into_iter().rev().take(count) {
        lesson(id, hour, title, rule).save(&home).unwrap();
    }
    (tmp, home)
}

fn settle(rt: &mut Runtime<State>) {
    rt.invalidate();
    rt.frame(1.0 / 60.0);
    rt.frame(1.0);
}

fn press(rt: &mut Runtime<State>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    settle(rt);
}

fn click(rt: &mut Runtime<State>, key: &str) {
    rt.click(key);
    settle(rt);
}

fn nodes(tree: &Value) -> Vec<&Value> {
    let mut out = vec![tree];
    for child in tree["children"].as_array().into_iter().flatten() {
        out.extend(nodes(child));
    }
    out
}

fn has_key(rt: &Runtime<State>, key: &str) -> bool {
    nodes(&rt.accessibility_json())
        .iter()
        .any(|n| n["key"] == key)
}

fn says(rt: &Runtime<State>, words: &str) -> bool {
    nodes(&rt.accessibility_json()).iter().any(|n| {
        ["name", "label", "value"]
            .iter()
            .any(|f| n[*f].as_str().is_some_and(|t| t.contains(words)))
    })
}

fn status(home: &std::path::Path, id: &str) -> LessonStatus {
    lessons::list(home)
        .unwrap()
        .into_iter()
        .find(|l| l.id.to_string() == id)
        .unwrap()
        .status
}

fn button<'a>(tree: &'a Value, name: &str) -> Option<&'a Value> {
    nodes(tree)
        .into_iter()
        .find(|n| (n["role"] == "button" || n["role"] == "default-button") && n["name"] == name)
}

fn disabled(node: &Value) -> bool {
    node["states"]
        .as_array()
        .is_some_and(|s| s.iter().any(|v| v == "disabled"))
}

fn runtime(home: &std::path::Path, person: Person) -> Runtime<State> {
    let mut s = State {
        home: home.to_path_buf(),
        dirs: AgentDirs::default(),
        person,
        ..State::default()
    };
    s.load_now();
    s.open_memory(None);
    let mut rt = Runtime::new(
        s,
        view,
        (1280.0, 760.0),
        Env {
            system_dark: true,
            scale: 1.0,
        },
    );
    rt.on_key = cyber_app::spec().on_key;
    rt.frame(0.0);
    rt
}

fn rows(rt: &Runtime<State>) -> Vec<String> {
    nodes(&rt.accessibility_json())
        .iter()
        .filter_map(|n| n["key"].as_str())
        .filter_map(|k| k.strip_prefix("memory/row/"))
        .map(str::to_owned)
        .collect()
}

#[test]
fn memory_lists_the_waiting_rules_newest_first_and_shows_the_first_in_full() {
    let (_tmp, home) = scratch(3);
    let rt = runtime(&home, Person::present());
    assert_eq!(rows(&rt), [NEWEST, MIDDLE, OLDEST]);
    assert!(says(&rt, "Name the branch before the first push."));
    assert!(says(&rt, "names a command: cargo"));
    assert!(says(&rt, "format it"), "the evidence is quoted");
    assert!(button(&rt.accessibility_json(), "Keep").is_some());
}

#[test]
fn keeping_a_rule_moves_it_to_in_use_with_an_undo_toast() {
    let (_tmp, home) = scratch(3);
    let mut rt = runtime(&home, Person::present());
    click(&mut rt, "memory/keep");
    assert_eq!(status(&home, NEWEST), LessonStatus::Kept);
    assert_eq!(status(&home, MIDDLE), LessonStatus::Pending);
    assert_eq!(rt.state.memory.selected.as_deref(), Some(MIDDLE));
    assert_eq!(
        rt.state.toasts.visible().last().unwrap().options.kind,
        Kind::Undo
    );
    click(&mut rt, "memory/state/in-use");
    assert_eq!(rows(&rt), [NEWEST]);
    assert!(button(&rt.accessibility_json(), "Undo").is_some());
}

#[test]
fn edit_and_keep_writes_the_changed_text_and_marks_it_edited() {
    let (_tmp, home) = scratch(1);
    let mut rt = runtime(&home, Person::present());
    click(&mut rt, "memory/edit");
    assert!(has_key(&rt, "memory/edit/input"));
    rt.state.memory.edit.as_mut().unwrap().text = rune::TextEdit::new("Name the branch first.");
    click(&mut rt, "memory/edit/keep");
    let lesson = lessons::list(&home)
        .unwrap()
        .into_iter()
        .find(|l| l.id.to_string() == NEWEST)
        .unwrap();
    assert_eq!(lesson.status, LessonStatus::Kept);
    assert_eq!(lesson.rule, "Name the branch first.");
    assert!(lesson.kept.as_ref().is_some_and(|k| k.edited));
}

#[test]
fn cancel_leaves_the_rule_waiting_and_unchanged() {
    let (_tmp, home) = scratch(1);
    let mut rt = runtime(&home, Person::present());
    click(&mut rt, "memory/edit");
    click(&mut rt, "memory/edit/cancel");
    assert!(rt.state.memory.edit.is_none());
    assert_eq!(status(&home, NEWEST), LessonStatus::Pending);
}

#[test]
fn dismissing_retires_the_rule_and_the_toast_undo_brings_it_back() {
    let (_tmp, home) = scratch(2);
    let mut rt = runtime(&home, Person::present());
    click(&mut rt, "memory/dismiss");
    assert_eq!(status(&home, NEWEST), LessonStatus::Dismissed);
    assert_eq!(rows(&rt), [MIDDLE]);
    click(&mut rt, "memory/state/retired");
    assert_eq!(rows(&rt), [NEWEST]);
    let id = rt.state.toasts.visible().last().unwrap().id;
    click(&mut rt, &format!("toast/{id}/undo"));
    assert_eq!(status(&home, NEWEST), LessonStatus::Pending);
    assert!(rows(&rt).is_empty(), "Retired is empty again");
    click(&mut rt, "memory/state/current");
    assert_eq!(rows(&rt), [NEWEST, MIDDLE]);
}

#[test]
fn undoing_an_in_use_rule_retires_it_and_the_toast_undo_keeps_it_again() {
    let (_tmp, home) = scratch(1);
    let mut rt = runtime(&home, Person::present());
    click(&mut rt, "memory/keep");
    click(&mut rt, "memory/state/in-use");
    click(&mut rt, "memory/undo");
    assert_eq!(status(&home, NEWEST), LessonStatus::Dismissed);
    click(&mut rt, "memory/state/retired");
    assert_eq!(rows(&rt), [NEWEST]);
    assert!(says(&rt, "Undone"));
    let id = rt.state.toasts.visible().last().unwrap().id;
    click(&mut rt, &format!("toast/{id}/undo"));
    assert_eq!(status(&home, NEWEST), LessonStatus::Kept);
    click(&mut rt, "memory/state/in-use");
    assert_eq!(rows(&rt), [NEWEST]);
}

#[test]
fn the_letters_keep_dismiss_and_the_arrows_move() {
    let (_tmp, home) = scratch(3);
    let mut rt = runtime(&home, Person::present());
    press(&mut rt, Key::Down);
    assert_eq!(rt.state.memory.selected.as_deref(), Some(MIDDLE));
    press(&mut rt, Key::Text("k".to_owned()));
    assert_eq!(status(&home, MIDDLE), LessonStatus::Kept);
    press(&mut rt, Key::Text("d".to_owned()));
    assert_eq!(status(&home, OLDEST), LessonStatus::Dismissed);
    assert_eq!(status(&home, NEWEST), LessonStatus::Pending);
}

#[test]
fn when_an_agent_opened_the_app_nothing_can_be_written_from_memory() {
    let (_tmp, home) = scratch(2);
    let mut rt = runtime(
        &home,
        Person {
            agent: Some(("CLAUDECODE", "Claude Code")),
            headless: false,
        },
    );
    let tree = rt.accessibility_json();
    for name in ["Keep", "Dismiss", "Edit and keep"] {
        let b = button(&tree, name).unwrap_or_else(|| panic!("{name} is shown"));
        assert!(disabled(b), "{name} is disabled");
    }
    press(&mut rt, Key::Text("k".to_owned()));
    press(&mut rt, Key::Text("d".to_owned()));
    for id in [NEWEST, MIDDLE] {
        assert_eq!(status(&home, id), LessonStatus::Pending);
    }
}

#[test]
fn search_opens_a_kept_rule_in_memory_on_its_own_state() {
    let (_tmp, home) = scratch(2);
    let mut rt = runtime(&home, Person::present());
    click(&mut rt, "memory/keep");
    rt.state.go_to(search::Place::Home);
    settle(&mut rt);
    assert_eq!(rt.state.section, Section::Home);
    rt.state.search.open = true;
    rt.state.ask_now("branch");
    rt.frame(1.0 / 60.0);
    rt.settle_all();
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    let found = nodes(&tree)
        .into_iter()
        .filter_map(|n| n["key"].as_str())
        .find(|k| k.starts_with("search/row/"))
        .expect("the rule is found")
        .to_owned();
    rt.click(&found);
    settle(&mut rt);
    assert!(!rt.state.search.open);
    assert_eq!(rt.state.section, Section::Memory);
    assert_eq!(rt.state.memory.phase, Some(Phase::InUse));
    assert_eq!(rt.state.memory.selected.as_deref(), Some(NEWEST));
    assert_eq!(rows(&rt), [NEWEST]);
}

#[test]
fn the_filter_by_text_narrows_the_list_and_no_match_says_so() {
    let (_tmp, home) = scratch(3);
    let mut rt = runtime(&home, Person::present());
    rt.state.memory.query = rune::TextEdit::new("seed");
    settle(&mut rt);
    assert_eq!(rows(&rt), [MIDDLE]);
    rt.state.memory.query = rune::TextEdit::new("zebra");
    settle(&mut rt);
    assert!(rows(&rt).is_empty());
    assert!(has_key(&rt, "state/memory/empty"));
}

#[test]
fn with_no_rules_memory_invites_a_run() {
    let (_tmp, home) = scratch(0);
    let rt = runtime(&home, Person::present());
    assert!(rows(&rt).is_empty());
    assert!(has_key(&rt, "state/memory/empty"));
    assert!(has_key(&rt, "memory/empty/run"));
}
