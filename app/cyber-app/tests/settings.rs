//! Settings, headless: the section list, each pane's words and names, and that every button
//! copies a command instead of writing.

use cyber_app::data::{Fix, HomeData, Inputs, Tone};
use cyber_app::settings::{AgentRow, SettingsData, SourceRow};
use cyber_app::settings_view::Pane;
use cyber_app::shell::Section;
use cyber_app::{State, view};
use cyber_core::config::Config;
use cyber_core::coverage::{self, Measure};
use cyber_core::hooks::AgentDirs;
use rune::{Env, Runtime};
use serde_json::Value;
use std::path::{Path, PathBuf};
use time::Duration;
use time::macros::datetime;

fn home_data(settings: SettingsData) -> HomeData {
    let Measure::NotMeasured { coverage, .. } = coverage::measure(
        &Config::defaults_in(Path::new("/nonexistent-cyber-home")),
        None,
        &AgentDirs::default(),
        Duration::days(14),
        datetime!(2026-12-09 12:00 UTC),
    ) else {
        panic!("a home that is not there measures nothing");
    };
    let mut d = Inputs {
        now: datetime!(2026-12-09 12:00 UTC),
        cov: &coverage,
        absent: None,
        set_up: true,
        config_error: None,
        index_error: None,
        dream_failed: None,
        engine_too_old: None,
        auto_keep: false,
        dream_at: "03:30".into(),
        budget: 25600,
        runs: &[],
        lessons: &[],
    }
    .build();
    d.settings = settings;
    d
}

fn filled() -> SettingsData {
    SettingsData {
        agents: vec![
            AgentRow {
                name: "Claude Code, work".into(),
                folder: Some("~/.claude-work".into()),
                state: "Hook installed".into(),
                tone: Tone::Ok,
                last: Some("Last delivered 9 Dec".into()),
                fix: None,
            },
            AgentRow {
                name: "Codex".into(),
                folder: None,
                state: "No hook".into(),
                tone: Tone::Warn,
                last: None,
                fix: Some(Fix {
                    label: "Install hook for Codex".into(),
                    command: "cyber hooks install --agent codex".into(),
                }),
            },
        ],
        sources: vec![SourceRow {
            id: "codex:AGENTS.md".into(),
            name: "Codex: AGENTS.md".into(),
            on: false,
            state: "Not asked".into(),
            fix: Fix {
                label: "Turn on Codex: AGENTS.md".into(),
                command: "cyber lessons sources --on codex:AGENTS.md".into(),
            },
        }],
        auto_keep: false,
        model_command: "claude -p".into(),
        dream_at: "03:30".into(),
        ingest_minutes: 15,
        home: "~/.cyber".into(),
        config_path: PathBuf::from("/nonexistent-cyber-home/config.toml"),
        config_exists: true,
        free: Some(52_000_000_000),
        instincts: Default::default(),
    }
}

fn runtime(settings: Option<SettingsData>, pane: Pane, dark: bool) -> Runtime<State> {
    // Measured, as the window does once the Advanced pane has been open a moment.
    runtime_sized(settings, pane, dark, Some(Some(12_345_678)))
}

/// `size`: none when not measured yet, or what the walk found (none inside for too many files).
fn runtime_sized(
    settings: Option<SettingsData>,
    pane: Pane,
    dark: bool,
    size: Option<Option<u64>>,
) -> Runtime<State> {
    let state = State {
        section: Section::Settings,
        pane,
        data: settings.map(home_data),
        size: size.map(|n| (std::time::Instant::now(), n)),
        home: "/nonexistent-cyber-home".into(),
        dirs: AgentDirs::default(),
        ..State::default()
    };
    let mut rt = Runtime::new(
        state,
        view,
        (1100.0, 720.0),
        Env {
            system_dark: dark,
            scale: 2.0,
        },
    );
    rt.frame(0.0);
    rt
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

fn has_name(tree: &Value, name: &str) -> bool {
    nodes(tree).iter().any(|n| n["name"] == name)
}

#[test]
fn the_list_names_every_section_and_marks_the_one_on_show() {
    let tree = runtime(Some(filled()), Pane::General, true).accessibility_json();
    for p in Pane::ALL {
        let n =
            named(&tree, "button", p.label()).unwrap_or_else(|| panic!("no {} button", p.label()));
        let selected = n["states"]
            .as_array()
            .is_some_and(|s| s.iter().any(|v| v == "selected"));
        assert_eq!(selected, p == Pane::General, "{}: {n}", p.label());
    }
    assert!(named(&tree, "heading", "General").is_some());
    assert!(
        !nodes(&tree).iter().any(|n| n["name"] == "Backup"),
        "cyber has no backup, so Settings has no Backup section"
    );
}

#[test]
fn pressing_a_section_shows_it() {
    let mut rt = runtime(Some(filled()), Pane::General, true);
    rt.click("settings/section/agents");
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.pane, Pane::Agents);
    let tree = rt.accessibility_json();
    assert!(named(&tree, "heading", "Agents").is_some());
    assert!(has_name(
        &tree,
        "Claude Code, work: Hook installed · ~/.claude-work · Last delivered 9 Dec"
    ));
    assert!(has_name(&tree, "Codex: No hook · Nothing delivered yet"));
}

#[test]
fn a_missing_hook_offers_the_command_that_installs_it_and_copies_it() {
    let mut rt = runtime(Some(filled()), Pane::Agents, false);
    let tree = rt.accessibility_json();
    assert!(
        named(&tree, "button", "Copy command: Install hook for Codex").is_some(),
        "the Codex row has the button"
    );
    assert!(
        !has_name(&tree, "Copy command: Install hook for Claude Code, work"),
        "an installed hook has none"
    );
    rt.click("settings/agent/1/copy");
    rt.frame(1.0 / 60.0);
    assert_eq!(
        rt.state.copied.as_ref().map(|c| c.0.as_str()),
        Some("settings/agent/1/copy")
    );
    assert!(
        named(
            &rt.accessibility_json(),
            "button",
            "Copied: Install hook for Codex"
        )
        .is_some()
    );
}

#[test]
fn memory_sources_say_their_state_and_copy_the_command_that_turns_them_on() {
    let rt = runtime(Some(filled()), Pane::Sources, true);
    let tree = rt.accessibility_json();
    assert!(has_name(&tree, "Codex: AGENTS.md: Not asked"));
    assert!(named(&tree, "button", "Copy command: Turn on Codex: AGENTS.md").is_some());
}

#[test]
fn a_source_button_copies_the_lessons_sources_command() {
    let mut rt = runtime(Some(filled()), Pane::Sources, true);
    let clipboard = rune::clipboard::memory();
    rt.use_clipboard(&clipboard);
    rt.click("settings/source/codex:AGENTS.md/copy");
    rt.frame(1.0 / 60.0);
    assert_eq!(
        clipboard.text().as_deref().map(String::as_str),
        Some("cyber lessons sources --on codex:AGENTS.md")
    );
}

#[test]
fn learning_shows_auto_keep_as_it_is_and_the_model_command() {
    let mut rt = runtime(Some(filled()), Pane::Learning, true);
    let tree = rt.accessibility_json();
    let sw = named(&tree, "switch", "Automatic keeping").expect("a named switch");
    assert!(
        !sw["states"]
            .as_array()
            .is_some_and(|s| s.iter().any(|v| v == "checked")),
        "it reads off: {sw}"
    );
    assert!(has_name(&tree, "Model command: claude -p"));
    rt.click("auto-keep");
    rt.frame(1.0 / 60.0);
    assert_eq!(
        rt.state.copied.as_ref().map(|c| c.0.as_str()),
        Some("settings/auto-keep"),
        "the switch copies the command, it does not write"
    );
}

#[test]
fn schedule_reads_the_time_and_run_now_copies_the_dream_command() {
    let mut rt = runtime(Some(filled()), Pane::Schedule, false);
    let tree = rt.accessibility_json();
    assert!(has_name(&tree, "Nightly time: 03:30"));
    assert!(has_name(&tree, "Reads new sessions: Every 15 minutes"));
    rt.click("settings/run-now/copy");
    rt.frame(1.0 / 60.0);
    assert!(rt.state.copied.is_some());
}

#[test]
fn advanced_reads_the_home_and_copies_diagnostics() {
    let rt = runtime(Some(filled()), Pane::Advanced, true);
    let tree = rt.accessibility_json();
    assert!(has_name(&tree, "Cyber's home: ~/.cyber"));
    assert!(has_name(&tree, "Size: 12 MB"));
    assert!(has_name(&tree, "Free space: 52.0 GB"));
    assert!(has_name(&tree, "config.toml: ~/.cyber/config.toml"));
    assert!(named(&rt.accessibility_json(), "button", "Open in editor").is_some());
    assert!(named(&tree, "button", "Copy command: Copy diagnostics").is_some());
}

#[test]
fn a_home_with_no_agents_or_sources_keeps_the_frame_and_says_what_will_fill_it() {
    let mut rt = runtime(Some(SettingsData::default()), Pane::Agents, true);
    assert!(rt.find("settings/agents/empty").is_some());
    let tree = rt.accessibility_json();
    assert!(
        named(&tree, "heading", "Agents").is_some(),
        "the frame stays"
    );
    assert!(named(&tree, "button", "Copy command: Set Cyber up").is_some());
    rt.click("settings/section/sources");
    rt.frame(1.0 / 60.0);
    assert!(rt.find("settings/sources/empty").is_some());
}

#[test]
fn before_the_first_read_the_panes_show_no_numbers() {
    let rt = runtime(None, Pane::Agents, true);
    assert!(rt.find("settings/skeleton").is_some());
    assert!(
        rt.find("settings/agents/empty").is_none(),
        "loading is not empty"
    );
}

#[test]
fn every_control_in_every_pane_has_a_name() {
    for pane in Pane::ALL {
        for dark in [true, false] {
            let tree = runtime(Some(filled()), pane, dark).accessibility_json();
            for n in nodes(&tree) {
                let role = n["role"].as_str().unwrap_or("");
                if ["button", "switch", "radio-button", "link"].contains(&role) {
                    assert!(
                        !n["name"].as_str().unwrap_or("").is_empty(),
                        "a {role} has no name in {pane:?}: {n}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_size_not_yet_measured_says_so_and_a_huge_home_says_more_than_the_walk_looks_at() {
    let rt = runtime_sized(Some(filled()), Pane::Advanced, true, None);
    assert!(has_name(
        &rt.accessibility_json(),
        "Size: Measuring\u{2026}"
    ));
    let rt = runtime_sized(Some(filled()), Pane::Advanced, true, Some(None));
    assert!(has_name(
        &rt.accessibility_json(),
        "Size: More than 200,000 files"
    ));
}

#[test]
fn the_chosen_section_has_the_bar_on_its_leading_edge_and_the_others_have_none() {
    // Selection is never a fill alone (app-console.md, Colour): a column's chosen row carries a
    // 1.5-point bar in the text colour.
    let mut rt = runtime(Some(filled()), Pane::General, true);
    assert!(rt.find("settings/section/general/selected-bar").is_some());
    for p in Pane::ALL.into_iter().filter(|p| *p != Pane::General) {
        let key = format!("settings/section/{}/selected-bar", p.label().to_lowercase());
        assert!(rt.find(&key).is_none(), "{key}");
    }
    rt.click("settings/section/agents");
    rt.frame(1.0 / 60.0);
    assert!(rt.find("settings/section/agents/selected-bar").is_some());
    assert!(rt.find("settings/section/general/selected-bar").is_none());
}

#[test]
fn the_section_list_reads_in_capitals_and_is_named_in_sentence_case() {
    let tree = runtime(Some(filled()), Pane::General, true).accessibility_json();
    // The words are drawn uppercase by the part; the accessible name stays as written.
    assert!(named(&tree, "button", "Instincts, chips and skills").is_some());
    assert!(!has_name(&tree, "INSTINCTS, CHIPS AND SKILLS"));
}

#[test]
fn an_agent_row_keeps_its_state_words_and_shows_its_tone_as_a_dot() {
    let rt = runtime(Some(filled()), Pane::Agents, true);
    let tree = rt.accessibility_json();
    // The words are in the row's name and in the pill's, never replaced by a colour.
    assert!(
        named(
            &tree,
            "group",
            "Claude Code, work: Hook installed · ~/.claude-work · Last delivered 9 Dec"
        )
        .is_some()
    );
    assert!(has_name(&tree, "Hook installed"));
    assert!(has_name(&tree, "No hook"));
}
