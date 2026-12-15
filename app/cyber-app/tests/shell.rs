use cyber_app::loadout_edit::Person;
use cyber_app::shell::Section;
use cyber_app::ui::error::{AppError, ErrorCode};
use cyber_app::ui::state::Loadable;
use cyber_app::{State, view};
use cyber_core::hooks::AgentDirs;
use rune::{Env, Key, KeyEvent, Mods, Runtime};
use serde_json::Value;

fn runtime(dark: bool) -> Runtime<State> {
    let env = Env {
        system_dark: dark,
        scale: 2.0,
    };
    let state = State {
        home: "/nonexistent-cyber-home".into(),
        dirs: AgentDirs::default(),
        person: Person::present(),
        ..State::default()
    };
    let mut rt = Runtime::new(state, view, (1100.0, 720.0), env);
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

fn cmd_ctrl(c: char) -> KeyEvent {
    KeyEvent {
        key: Key::Command(c),
        mods: Mods {
            cmd: true,
            ctrl: true,
            ..Mods::default()
        },
    }
}

#[test]
fn the_window_builds_in_both_appearances_with_the_sidebar_and_the_toolbar() {
    for dark in [true, false] {
        let rt = runtime(dark);
        let tree = rt.accessibility_json();
        let list = nodes(&tree)
            .into_iter()
            .find(|n| n["role"] == "tab-list" && n["name"] == "Sections")
            .expect("the sections are a tab list");
        let tabs: Vec<&str> = list["children"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|c| c["name"].as_str())
            .collect();
        assert_eq!(
            tabs,
            ["Home", "Memory", "Chips", "Activity", "Settings"],
            "dark={dark}"
        );
        assert!(
            named(&tree, "tab", "Home").is_some_and(selected),
            "the current section's row is selected, dark={dark}"
        );
        assert!(
            named(&tree, "tab", "Chips").is_some_and(|n| !selected(n)),
            "and no other is, dark={dark}"
        );
        for button in ["Search", "Hide sidebar"] {
            assert!(
                named(&tree, "button", button).is_some(),
                "the {button} button has a name, dark={dark}"
            );
        }
        assert!(
            named(&tree, "heading", "Cyber").is_some(),
            "the mark and the name are one heading, dark={dark}"
        );
        assert!(
            named(&tree, "heading", "Home").is_some(),
            "the toolbar names the section, dark={dark}"
        );
    }
}

#[test]
fn the_sidebar_runs_the_full_height_and_the_toolbar_spans_the_rest() {
    let rt = runtime(true);
    let (side, _) = rt.presented("sidebar").expect("the sidebar");
    assert_eq!(side, [0.0, 0.0, 248.0, 720.0]);
    let (bar, _) = rt.presented("top-bar").expect("the toolbar");
    assert_eq!(bar, [248.0, 0.0, 852.0, 48.0]);
    let (body, _) = rt.presented("body").expect("the section");
    assert_eq!((body[0], body[1]), (248.0, 48.0));
}

#[test]
fn a_section_opens_from_its_row() {
    let mut rt = runtime(true);
    rt.click("sidebar/section/chips");
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.section, Section::Loadout);
    assert!(rt.find("home/loading").is_none(), "and Home is gone");
    let tree = rt.accessibility_json();
    assert!(named(&tree, "tab", "Chips").is_some_and(selected));
    assert!(named(&tree, "heading", "Chips").is_some());
    assert!(named(&tree, "tab", "Memory").is_some_and(|n| !selected(n)));
}

#[test]
fn memory_opens_from_its_row() {
    let mut rt = runtime(true);
    rt.click("sidebar/section/memory");
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.section, Section::Memory);
    let tree = rt.accessibility_json();
    assert!(named(&tree, "tab", "Memory").is_some_and(selected));
    assert!(named(&tree, "heading", "Memory").is_some());
}

#[test]
fn the_sections_are_one_stop_and_up_and_down_move_between_them() {
    let mut rt = runtime(true);
    press(&mut rt, Key::Tab);
    assert_eq!(rt.presented_focus_key(), Some("search"));
    press(&mut rt, Key::Tab);
    assert_eq!(rt.presented_focus_key(), Some("sidebar/section/home"));
    press(&mut rt, Key::Down);
    assert_eq!(rt.presented_focus_key(), Some("sidebar/section/memory"));
    press(&mut rt, Key::Down);
    assert_eq!(rt.presented_focus_key(), Some("sidebar/section/chips"));
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.section, Section::Loadout, "Return opens it");
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Text(" ".to_owned()));
    assert_eq!(rt.state.section, Section::Activity, "Space does too");
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Text(" ".to_owned()));
    assert_eq!(rt.state.section, Section::Settings);
    press(&mut rt, Key::Up);
    assert_eq!(rt.presented_focus_key(), Some("sidebar/section/activity"));
    press(&mut rt, Key::Tab);
    assert!(
        !rt.presented_focus_key()
            .is_some_and(|k| k.starts_with("sidebar/section/")),
        "Tab leaves the list: it is one stop"
    );
}

#[test]
fn control_command_s_and_the_toolbar_button_hide_the_sidebar_and_it_is_remembered() {
    let mut rt = runtime(true);
    rt.key(cmd_ctrl('s'));
    for _ in 0..60 {
        rt.frame(1.0 / 60.0);
    }
    assert!(!rt.state.sidebar);
    assert!(rt.state.prefs.sidebar_hidden(), "the choice is kept");
    assert!(rt.find("sidebar").is_none());
    let (bar, _) = rt.presented("top-bar").expect("the toolbar");
    assert_eq!(
        (bar[0], bar[2]),
        (0.0, 1100.0),
        "the toolbar takes the width"
    );
    let tree = rt.accessibility_json();
    assert!(named(&tree, "button", "Show sidebar").is_some());
    assert!(
        named(&tree, "button", "Search").is_some(),
        "Search moves to the toolbar"
    );
    rt.click("toolbar/sidebar");
    rt.frame(1.0 / 60.0);
    assert!(rt.state.sidebar);
    assert!(!rt.state.prefs.sidebar_hidden());
    assert!(rt.find("sidebar").is_some());
}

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
fn the_sidebars_search_opens_the_sheet_and_read_again_reads() {
    let mut rt = runtime(true);
    rt.click("search");
    rt.frame(1.0 / 60.0);
    assert!(rt.state.search.open, "Search opens the dialog");
    press(&mut rt, Key::Escape);
    assert!(!rt.state.search.open);

    assert!(!rt.state.loader.is_pending());
    rt.state.read_at = Some(cyber_app::shell::local_now());
    rt.frame(1.0 / 60.0);
    rt.click("sidebar/read");
    assert!(read_lands(&mut rt), "Read again starts a read");
}

#[test]
fn command_r_reads_again_like_the_sidebars_button() {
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
            missing: 0,
            tone,
        })
    };

    let ok = read(4, 4, Tone::Ok);
    assert_eq!(ok.words, "Hooks set up for 4 agents");
    assert_eq!(ok.tone, Some(Tone::Ok));

    let warn = read(3, 4, Tone::Warn);
    assert_eq!(warn.words, "1 agent needs its hook");

    let gap = Reading::of(&Hooks {
        with_hook: 1,
        found: 1,
        missing: 1,
        tone: Tone::Warn,
    });
    assert_eq!(gap.words, "1 hook to set up");
    assert_eq!(gap.tone, Some(Tone::Warn));
    assert!(gap.full.contains("1 profile has no hook yet"));
    assert!(warn.full.contains("3 of 4 agents found have their hook"));
    let bad = read(2, 4, Tone::Bad);
    assert_eq!(bad.words, "Sessions start without memory");
    assert!(bad.full.contains("without memory"), "{}", bad.full);

    let none = read(0, 0, Tone::Ok);
    assert_eq!(none.words, "No agent found");
    assert_eq!(none.tone, None);
}

#[test]
fn a_narrow_window_puts_the_sidebar_away_and_the_button_shows_it_without_saving() {
    let env = Env {
        system_dark: true,
        scale: 2.0,
    };
    let state = State {
        home: "/nonexistent-cyber-home".into(),
        dirs: AgentDirs::default(),
        person: Person::present(),
        ..State::default()
    };
    let mut rt = Runtime::new(state, view, (880.0, 600.0), env);
    rt.on_key = cyber_app::spec().on_key;
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    assert!(
        rt.find("sidebar").is_none(),
        "880 points leave no room for it"
    );
    assert!(rt.state.sidebar, "the saved choice is unchanged");
    rt.click("toolbar/sidebar");
    rt.frame(1.0 / 60.0);
    assert!(rt.find("sidebar").is_some(), "the button shows it for now");
    assert!(!rt.state.prefs.sidebar_hidden());
}

#[test]
fn when_the_index_cannot_be_read_the_sidebar_says_so_instead_of_loading_for_ever() {
    let mut rt = runtime(true);
    rt.state.data = Loadable::Failed(AppError::new(ErrorCode::IndexUnreadable, "locked"));
    rt.frame(1.0 / 60.0);
    rt.settle_all();
    rt.frame(0.0);
    assert!(rt.find("sidebar/repos/failed").is_some());
    assert!(rt.find("sidebar/repos/loading").is_none());
    let tree = rt.accessibility_json();
    assert!(named(&tree, "heading", "Repositories").is_some());
}

#[test]
fn a_section_shows_whole_on_the_frame_after_the_click_without_fading_in() {
    let mut rt = runtime(true);
    rt.click("sidebar/section/settings");
    rt.frame(1.0 / 60.0);
    let page = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("settings"))
        .expect("the Settings page");
    assert_eq!(page.opacity, 1.0);
    assert!(
        !rt.elements().iter().any(|e| e.exiting),
        "Home is gone at once, not fading out over Settings"
    );
    rt.click("settings/section/advanced");
    rt.frame(1.0 / 60.0);
    let pane = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("settings/pane/advanced"))
        .expect("the Advanced pane");
    assert_eq!(pane.opacity, 1.0);
}

#[test]
fn an_agent_started_app_has_one_notice_between_the_toolbar_and_the_body() {
    let state = State {
        home: "/nonexistent-cyber-home".into(),
        dirs: AgentDirs::default(),
        person: Person {
            agent: Some(("CLAUDECODE", "Claude Code")),
            headless: false,
        },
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
    let (bar, _) = rt.presented("top-bar").expect("the toolbar");
    let (notice, _) = rt.presented("chrome/agent-notice").expect("the notice");
    let (body, _) = rt.presented("body").expect("the section");
    assert_eq!(
        notice[1],
        bar[1] + bar[3],
        "the notice sits under the toolbar"
    );
    assert!(body[1] >= notice[1] + notice[3], "the body starts below it");
}

#[test]
fn shortcuts_wait_while_a_sheet_is_open() {
    let mut rt = runtime(true);
    rt.state.open_checks("test", false);
    rt.frame(1.0 / 60.0);
    let sidebar = rt.state.sidebar;
    for key in [cmd('3'), cmd('4'), cmd(','), cmd('k'), cmd_ctrl('s')] {
        rt.key(key);
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(rt.state.section, Section::Home);
    assert!(!rt.state.search.open);
    assert_eq!(rt.state.sidebar, sidebar);
    assert!(rt.state.acts.sheet.is_some(), "the sheet is still open");
    rt.state.close_action_sheet();
    rt.key(cmd('3'));
    rt.frame(1.0 / 60.0);
    assert_eq!(
        rt.state.section,
        Section::Loadout,
        "and work once it closes"
    );
}
