//! The window, headless: the same view the window draws, run in Rune's headless runtime,
//! with assertions on its accessibility tree (desktop.md, "Checked without a person").

use cyber_app::shell::Section;
use cyber_app::{State, view};
use cyber_core::hooks::AgentDirs;
use rune::{Env, Key, KeyEvent, Mods, Runtime};
use serde_json::Value;

fn runtime(dark: bool) -> Runtime<State> {
    let env = Env {
        system_dark: dark,
        scale: 2.0,
    };
    // A home that is not there: a press on Read again reads it, never the real one.
    let state = State {
        home: "/nonexistent-cyber-home".into(),
        dirs: AgentDirs::default(),
        ..State::default()
    };
    let mut rt = Runtime::new(state, view, (1100.0, 720.0), env);
    // The window's key handler, which a bare runtime does not carry.
    rt.on_key = cyber_app::spec().on_key;
    rt.frame(0.0);
    rt
}

fn press(rt: &mut Runtime<State>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    rt.frame(1.0 / 60.0);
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

fn selected(n: &Value) -> bool {
    n["states"]
        .as_array()
        .is_some_and(|s| s.iter().any(|v| v == "selected"))
}

/// Every node of the accessibility tree, depth first.
fn nodes(tree: &Value) -> Vec<&Value> {
    let mut out = vec![tree];
    if let Some(children) = tree["children"].as_array() {
        for child in children {
            out.extend(nodes(child));
        }
    }
    out
}

fn named<'a>(tree: &'a Value, role: &str, name: &str) -> Option<&'a Value> {
    nodes(tree)
        .into_iter()
        .find(|n| n["role"] == role && n["name"] == name)
}

#[test]
fn the_window_builds_in_both_appearances_with_the_top_bar_and_the_rail() {
    for dark in [true, false] {
        let rt = runtime(dark);
        let tree = rt.accessibility_json();
        let list = nodes(&tree)
            .into_iter()
            .find(|n| n["role"] == "tab-list" && n["name"] == "Sections")
            .expect("the section tabs are a tab list");
        let tabs: Vec<&str> = list["children"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|c| c["name"].as_str())
            .collect();
        assert_eq!(
            tabs,
            ["Home", "Memory", "Loadout", "Settings"],
            "dark={dark}"
        );
        assert!(
            named(&tree, "tab", "Home").is_some_and(selected),
            "the current section's tab is selected, dark={dark}"
        );
        assert!(
            named(&tree, "tab", "Memory").is_some_and(|n| !selected(n)),
            "and no other is, dark={dark}"
        );
        for button in ["Search", "Needs you", "Read again"] {
            assert!(
                named(&tree, "button", button).is_some(),
                "the rail's {button} button has a name, dark={dark}"
            );
        }
        assert!(
            named(&tree, "heading", "Cyber").is_some(),
            "the mark and the name are one heading, dark={dark}"
        );
    }
}

#[test]
fn the_top_bar_is_48_points_the_rail_48_wide_and_the_bar_spans_the_window() {
    let rt = runtime(true);
    let (bar, _) = rt.presented("top-bar").expect("the top bar");
    assert_eq!(bar, [0.0, 0.0, 1100.0, 48.0]);
    let (rail, _) = rt.presented("rail").expect("the rail");
    assert_eq!((rail[0], rail[1], rail[2]), (0.0, 48.0, 48.0));
}

#[test]
fn a_section_opens_from_its_tab() {
    let mut rt = runtime(true);
    rt.click("top-bar/tab/memory");
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.section, Section::Memory);
    assert!(
        rt.find("placeholder/memory").is_some(),
        "Memory's panel is on screen"
    );
    assert!(rt.find("home/loading").is_none(), "and Home is gone");
    let tree = rt.accessibility_json();
    assert!(named(&tree, "tab", "Memory").is_some_and(selected));
}

#[test]
fn the_tabs_are_one_stop_and_left_and_right_move_between_them() {
    let mut rt = runtime(true);
    // Tab lands on the chosen tab (one stop for the four), Right and Left move to the next and
    // the previous. Rune's `tab` role opens a tab as focus reaches it, as the section capsule's
    // radio buttons did, so the section follows; Return and Space open the focused one too.
    press(&mut rt, Key::Tab);
    assert_eq!(rt.presented_focus_key(), Some("top-bar/tab/home"));
    press(&mut rt, Key::Right);
    assert_eq!(rt.presented_focus_key(), Some("top-bar/tab/memory"));
    assert_eq!(rt.state.section, Section::Memory);
    press(&mut rt, Key::Right);
    assert_eq!(rt.state.section, Section::Loadout);
    press(&mut rt, Key::Left);
    assert_eq!(rt.state.section, Section::Memory, "Left goes back");
    press(&mut rt, Key::Enter);
    assert_eq!(
        rt.state.section,
        Section::Memory,
        "Return opens the one focused"
    );
    press(&mut rt, Key::Text(" ".to_owned()));
    assert_eq!(rt.state.section, Section::Memory, "Space does too");
    press(&mut rt, Key::Tab);
    assert_ne!(
        rt.presented_focus_key(),
        Some("top-bar/tab/loadout"),
        "Tab leaves the tab list: it is one stop"
    );
}

/// Waits for the read a press started to land, as the window's tick would take it.
fn read_lands(rt: &mut Runtime<State>) -> bool {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while std::time::Instant::now() < until {
        if rt.state.loader.take().is_some() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    false
}

#[test]
fn the_rails_buttons_search_open_home_and_read_again() {
    let mut rt = runtime(true);
    rt.click("search");
    rt.frame(1.0 / 60.0);
    assert!(rt.state.search.open, "Search opens the dialog");
    press(&mut rt, Key::Escape);
    assert!(!rt.state.search.open);

    rt.state.section = Section::Settings;
    rt.frame(1.0 / 60.0);
    rt.click("bell");
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.section, Section::Home, "the bell opens Home");

    assert!(!rt.state.loader.is_pending());
    rt.click("reload");
    assert!(read_lands(&mut rt), "Read again starts a read");
}

#[test]
fn command_r_reads_again_like_the_rails_button() {
    let mut rt = runtime(true);
    assert!(!rt.state.loader.is_pending());
    rt.key(cmd('r'));
    rt.frame(1.0 / 60.0);
    assert!(read_lands(&mut rt), "⌘R starts a read");
}

#[test]
fn every_control_has_an_accessible_name() {
    for dark in [true, false] {
        let tree = runtime(dark).accessibility_json();
        for n in nodes(&tree) {
            let role = n["role"].as_str().unwrap_or("");
            if ["button", "switch", "radio-button", "link"].contains(&role) {
                let name = n["name"].as_str().unwrap_or("");
                assert!(!name.is_empty(), "a {role} has no name: {n}");
            }
        }
    }
}

#[test]
fn the_hooks_reading_says_check_or_problem_in_words_and_gives_the_reason_in_full() {
    use cyber_app::data::{Hooks, Tone};
    use cyber_app::shell::Reading;

    let read = |with_hook, found, tone| {
        Reading::of(&Hooks {
            with_hook,
            found,
            tone,
        })
    };

    let ok = read(4, 4, Tone::Ok);
    assert_eq!(ok.words, "Hooks 4 agents");
    assert_eq!(ok.tone, Some(Tone::Ok));

    // A warn or bad tone adds a word, so the tone is never colour alone.
    let warn = read(3, 4, Tone::Warn);
    assert_eq!(warn.words, "Hooks 3 of 4 · Check");
    assert!(warn.full.contains("3 of 4 agents found have their hook"));
    let bad = read(2, 4, Tone::Bad);
    assert_eq!(bad.words, "Hooks 2 of 4 · Problem");
    assert!(bad.full.contains("without memory"), "{}", bad.full);

    // No agent found: no tone, and a faint dot.
    let none = read(0, 0, Tone::Ok);
    assert_eq!(none.words, "Hooks: no agent found");
    assert_eq!(none.tone, None);
}
