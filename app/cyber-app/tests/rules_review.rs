#![allow(clippy::disallowed_methods)]

use std::path::PathBuf;

use cyber_app::loadout_edit::Person;
use cyber_app::ui::toast::Kind;
use cyber_app::{State, scenes, view};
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

fn runtime(home: &std::path::Path, person: Person) -> Runtime<State> {
    let mut s = State {
        home: home.to_path_buf(),
        dirs: AgentDirs::default(),
        person,
        ..State::default()
    };
    s.load_now();
    s.open_rules("need/waiting");
    let mut rt = Runtime::new(
        s,
        view,
        (1100.0, 720.0),
        Env {
            system_dark: true,
            scale: 1.0,
        },
    );
    rt.on_key = cyber_app::spec().on_key;
    rt.frame(0.0);
    rt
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

fn rule_cards(rt: &Runtime<State>) -> Vec<String> {
    nodes(&rt.accessibility_json())
        .iter()
        .filter_map(|n| n["key"].as_str())
        .filter(|k| k.starts_with("rule/") && k.matches('/').count() == 1)
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_sheet_shows_one_rule_with_its_whole_text_and_its_place() {
    let (_tmp, home) = scratch(3);
    let rt = runtime(&home, Person::present());
    assert_eq!(rule_cards(&rt), [format!("rule/{NEWEST}")]);
    assert!(says(&rt, "1 of 3"));
    assert!(says(&rt, "Drafted"));
    assert!(says(&rt, "names a command: cargo"));
    assert!(says(&rt, "Name the branch before the first push"));
}

#[test]
fn keeping_a_repository_lesson_makes_a_repository_rule_never_a_note_or_a_person_rule() {
    let (_tmp, home) = scratch(0);
    let mut repo = serde_json::to_value(lesson(
        NEWEST,
        12,
        "Run the checks",
        "Run just check before every push.",
    ))
    .unwrap();
    repo["scope"] = "repository".into();
    repo["repository"] = "github.com/acme/api".into();
    serde_json::from_value::<Lesson>(repo)
        .unwrap()
        .save(&home)
        .unwrap();
    let mut rt = runtime(&home, Person::present());
    assert_eq!(rule_cards(&rt), [format!("rule/{NEWEST}")]);
    press(&mut rt, Key::Enter);
    assert_eq!(status(&home, NEWEST), LessonStatus::Kept);
    let kept = lessons::list(&home).unwrap().remove(0);
    assert_eq!(
        kept.rule_scope(),
        Some(lessons::RuleScope::Repository("github.com/acme/api".into()))
    );
    assert!(kept.target.is_none());
    assert!(lessons::kept_person_rules(&home).is_empty());
}

#[test]
fn a_long_rule_is_shown_whole_and_wrapped() {
    let (_tmp, home) = scratch(3);
    let mut rt = runtime(&home, Person::present());
    press(&mut rt, Key::Right);
    assert_eq!(rule_cards(&rt), [format!("rule/{MIDDLE}")]);
    assert!(says(
        &rt,
        "Skipping the seed makes the suite fail in ways that look unrelated."
    ));
    assert!(!says(&rt, "\u{2026}"), "nothing is cut");
}

#[test]
fn return_keeps_the_rule_and_the_next_one_comes_in() {
    let (_tmp, home) = scratch(3);
    let mut rt = runtime(&home, Person::present());
    press(&mut rt, Key::Enter);
    assert_eq!(status(&home, NEWEST), LessonStatus::Kept);
    assert_eq!(status(&home, MIDDLE), LessonStatus::Pending);
    assert_eq!(rule_cards(&rt), [format!("rule/{MIDDLE}")]);
    assert!(says(&rt, "1 of 2"));
    let toast = rt.state.toasts.visible().last().unwrap();
    assert_eq!(toast.options.kind, Kind::Undo);
}

#[test]
fn the_cross_dismisses_with_an_undo_that_brings_the_rule_back_as_the_current_card() {
    let (_tmp, home) = scratch(3);
    let mut rt = runtime(&home, Person::present());
    click(&mut rt, "rules/dismiss");
    assert_eq!(status(&home, NEWEST), LessonStatus::Dismissed);
    assert_eq!(rule_cards(&rt), [format!("rule/{MIDDLE}")]);
    let toast = rt.state.toasts.visible().last().unwrap();
    assert_eq!(toast.options.kind, Kind::Undo);
    assert_eq!(toast.options.title, "Rule dismissed");
    let id = toast.id;
    click(&mut rt, &format!("toast/{id}/undo"));
    assert_eq!(status(&home, NEWEST), LessonStatus::Pending);
    assert_eq!(rule_cards(&rt), [format!("rule/{NEWEST}")]);
    assert!(says(&rt, "1 of 3"));
}

#[test]
fn dismissing_asks_nothing_first() {
    let (_tmp, home) = scratch(2);
    let mut rt = runtime(&home, Person::present());
    click(&mut rt, "rules/dismiss");
    assert!(!has_key(&rt, "chip-sheet/confirm"));
    assert!(rt.state.confirm.is_none());
}

#[test]
fn the_arrow_keys_move_between_rules_without_deciding() {
    let (_tmp, home) = scratch(3);
    let mut rt = runtime(&home, Person::present());
    press(&mut rt, Key::Right);
    assert_eq!(rule_cards(&rt), [format!("rule/{MIDDLE}")]);
    assert!(says(&rt, "2 of 3"));
    press(&mut rt, Key::Right);
    assert_eq!(rule_cards(&rt), [format!("rule/{OLDEST}")]);
    press(&mut rt, Key::Right);
    assert_eq!(
        rule_cards(&rt),
        [format!("rule/{OLDEST}")],
        "it stops at the end"
    );
    press(&mut rt, Key::Left);
    press(&mut rt, Key::Left);
    assert_eq!(rule_cards(&rt), [format!("rule/{NEWEST}")]);
    for id in [NEWEST, MIDDLE, OLDEST] {
        assert_eq!(
            status(&home, id),
            LessonStatus::Pending,
            "nothing was decided"
        );
    }
}

#[test]
fn previous_and_next_buttons_move_too_and_stop_at_the_ends() {
    let (_tmp, home) = scratch(2);
    let mut rt = runtime(&home, Person::present());
    let tree = rt.accessibility_json();
    assert!(disabled(button(&tree, "Previous rule").unwrap()));
    assert!(!disabled(button(&tree, "Next rule").unwrap()));
    click(&mut rt, "rules/next");
    assert_eq!(rule_cards(&rt), [format!("rule/{MIDDLE}")]);
    let tree = rt.accessibility_json();
    assert!(!disabled(button(&tree, "Previous rule").unwrap()));
    assert!(disabled(button(&tree, "Next rule").unwrap()));
}

#[test]
fn after_the_last_decision_the_sheet_says_it_is_done_with_one_action() {
    let (_tmp, home) = scratch(1);
    let mut rt = runtime(&home, Person::present());
    press(&mut rt, Key::Enter);
    assert!(rule_cards(&rt).is_empty());
    assert!(has_key(&rt, "state/rules"));
    assert!(says(&rt, "You're all caught up"));
    let tree = rt.accessibility_json();
    let buttons: Vec<&str> = nodes(&tree)
        .into_iter()
        .filter(|n| n["role"] == "button" || n["role"] == "default-button")
        .filter(|n| !n["key"].as_str().is_some_and(|k| k.starts_with("toast/")))
        .filter_map(|n| n["name"].as_str())
        .collect();
    assert_eq!(buttons, ["Done"]);
    click(&mut rt, "rules/done");
    assert!(rt.state.acts.sheet.is_none());
}

#[test]
fn the_empty_state_comes_after_a_dismiss_as_well_and_undo_leaves_it() {
    let (_tmp, home) = scratch(1);
    let mut rt = runtime(&home, Person::present());
    click(&mut rt, "rules/dismiss");
    assert!(has_key(&rt, "state/rules"));
    let id = rt.state.toasts.visible().last().unwrap().id;
    click(&mut rt, &format!("toast/{id}/undo"));
    assert!(!has_key(&rt, "state/rules"));
    assert_eq!(rule_cards(&rt), [format!("rule/{NEWEST}")]);
}

#[test]
fn when_an_agent_opened_the_app_every_control_is_disabled_with_the_reason() {
    let (_tmp, home) = scratch(2);
    let mut rt = runtime(
        &home,
        Person {
            agent: Some(("CLAUDECODE", "Claude Code")),
            headless: false,
        },
    );
    let reason = "Opened by Claude Code, so changes are off. Quit Cyber and open it from the Dock or Finder.";
    let tree = rt.accessibility_json();
    for name in ["Keep", "Dismiss"] {
        let b = button(&tree, name).unwrap_or_else(|| panic!("{name} is shown"));
        assert!(disabled(b), "{name} is disabled");
        assert_eq!(b["description"], reason, "{name} says why");
    }
    press(&mut rt, Key::Enter);
    press(&mut rt, Key::Backspace);
    for id in [NEWEST, MIDDLE] {
        assert_eq!(status(&home, id), LessonStatus::Pending);
    }
}

#[test]
fn the_dismiss_key_and_the_cross_say_what_they_are() {
    let (_tmp, home) = scratch(2);
    let rt = runtime(&home, Person::present());
    let tree = rt.accessibility_json();
    let dismiss = button(&tree, "Dismiss").unwrap();
    assert!(!disabled(dismiss));
}

#[test]
fn backspace_dismisses_the_current_rule() {
    let (_tmp, home) = scratch(2);
    let mut rt = runtime(&home, Person::present());
    press(&mut rt, Key::Backspace);
    assert_eq!(status(&home, NEWEST), LessonStatus::Dismissed);
    assert_eq!(rule_cards(&rt), [format!("rule/{MIDDLE}")]);
}

#[test]
fn escape_closes_the_sheet_and_there_is_no_second_cross() {
    let (_tmp, home) = scratch(2);
    let mut rt = runtime(&home, Person::present());
    let tree = rt.accessibility_json();
    let names: Vec<&str> = nodes(&tree)
        .into_iter()
        .filter(|n| n["role"] == "button")
        .filter_map(|n| n["name"].as_str())
        .collect();
    assert_eq!(names.iter().filter(|n| **n == "Close").count(), 0);
    assert!(names.contains(&"Done"));
    press(&mut rt, Key::Escape);
    assert!(rt.state.acts.sheet.is_none());
}

#[test]
fn a_home_row_opens_the_sheet_at_its_rule_with_the_cross_just_before_keep() {
    let mut s = State::default();
    scenes::repository_panel(&mut s);
    let mut rt = Runtime::new(
        s,
        view,
        (1100.0, 720.0),
        Env {
            system_dark: true,
            scale: 1.0,
        },
    );
    rt.on_key = cyber_app::spec().on_key;
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    let order: Vec<&str> = nodes(&tree)
        .into_iter()
        .filter_map(|n| n["key"].as_str())
        .filter(|k| k.starts_with("here/rule/01SAMPLERULE000000000000A/"))
        .collect();
    let at = |suffix: &str| {
        order
            .iter()
            .position(|k| k.ends_with(suffix))
            .unwrap_or_else(|| panic!("{suffix} in {order:?}"))
    };
    assert!(at("/open") < at("/dismiss") && at("/dismiss") + 1 == at("/keep"));
    rt.click("here/rule/01SAMPLERULE000000000000A/open");
    rt.frame(1.0 / 60.0);
    assert!(matches!(
        rt.state.acts.sheet,
        Some(cyber_app::actions::Sheet::Rules { .. })
    ));
    assert_eq!(
        rt.state.current_rule().map(|r| r.id.as_str()),
        Some("01SAMPLERULE000000000000A")
    );
}

fn answer_of(home: &std::path::Path, id: &str) -> Option<cyber_core::fleet::marks::Answer> {
    let held = cyber_core::fleet::marks::Marks::load(home).unwrap()?;
    held.marks
        .get(&cyber_core::fleet::marks::lesson_key(id))
        .map(|m| m.answer)
}

fn ask_toast(rt: &Runtime<State>) -> Option<u64> {
    rt.state
        .toasts
        .visible()
        .iter()
        .find(|t| t.options.title == "Where does this rule go?")
        .map(|t| t.id)
}

#[test]
fn on_a_primary_keeping_a_rule_offers_this_machine_or_the_fleet_and_the_choice_is_recorded() {
    use cyber_core::fleet::marks::{Answer, Marks};
    let (_tmp, home) = scratch(2);
    Marks::minted().save(&home).unwrap();
    let mut rt = runtime(&home, Person::present());
    click(&mut rt, "rules/keep");
    assert_eq!(answer_of(&home, NEWEST), Some(Answer::Undecided));
    let id = ask_toast(&rt).expect("the question is offered");
    assert!(has_key(&rt, &format!("toast/{id}/first")));
    assert!(says(&rt, "Name the branch"));
    click(&mut rt, &format!("toast/{id}/second"));
    assert_eq!(answer_of(&home, NEWEST), Some(Answer::Fleet));
    assert!(says(&rt, "Rule goes to the fleet"));
    assert!(ask_toast(&rt).is_none());
}

#[test]
fn this_machine_is_a_choice_too() {
    use cyber_core::fleet::marks::{Answer, Marks};
    let (_tmp, home) = scratch(2);
    Marks::minted().save(&home).unwrap();
    let mut rt = runtime(&home, Person::present());
    click(&mut rt, "rules/keep");
    let id = ask_toast(&rt).unwrap();
    click(&mut rt, &format!("toast/{id}/first"));
    assert_eq!(answer_of(&home, NEWEST), Some(Answer::ThisMachine));
    assert!(says(&rt, "Rule stays on this machine"));
}

#[test]
fn off_a_primary_keeping_a_rule_asks_nothing_about_the_fleet() {
    let (_tmp, home) = scratch(2);
    let mut rt = runtime(&home, Person::present());
    click(&mut rt, "rules/keep");
    assert_eq!(status(&home, NEWEST), LessonStatus::Kept);
    assert!(ask_toast(&rt).is_none());
    assert!(!home.join("fleet").join("marks.json").exists());
}

#[test]
fn an_answer_under_an_agent_is_refused_and_the_rule_stays_undecided() {
    use cyber_core::fleet::marks::{Answer, Marks};
    let (_tmp, home) = scratch(2);
    Marks::minted().save(&home).unwrap();
    let mut rt = runtime(&home, Person::present());
    click(&mut rt, "rules/keep");
    let id = ask_toast(&rt).unwrap();
    rt.state.person = Person {
        agent: Some(("CLAUDECODE", "Claude Code")),
        headless: false,
    };
    click(&mut rt, &format!("toast/{id}/second"));
    assert_eq!(answer_of(&home, NEWEST), Some(Answer::Undecided));
}
