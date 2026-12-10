//! Home, headless: the same view the window draws, run in Rune's headless runtime over
//! `HomeData` made by hand, with assertions on its accessibility tree and its handlers.

use hippo_app::data::{Fix, HomeData, Inputs, Need};
use hippo_app::{State, view};
use hippo_core::config::Config;
use hippo_core::coverage::{self, AgentRate, Coverage, Measure, Rate, RepositoryRate};
use hippo_core::hooks::AgentDirs;
use rune::{Env, Runtime};
use serde_json::Value;
use std::path::Path;
use time::Duration;
use time::macros::datetime;

/// A report of a home with nothing to measure from, to fill in.
fn base() -> Coverage {
    let Measure::NotMeasured { coverage, .. } = coverage::measure(
        &Config::defaults_in(Path::new("/nonexistent-hippo-home")),
        None,
        &AgentDirs::default(),
        Duration::days(14),
        datetime!(2026-12-09 12:00 UTC),
    ) else {
        panic!("a home that is not there measures nothing");
    };
    coverage
}

fn working() -> Coverage {
    let mut c = base();
    c.eligible = 214;
    c.covered = 211;
    c.by_agent = vec![AgentRate {
        name: "claude-code".into(),
        rate: Rate::of(214, 211),
    }];
    c.by_repository = vec![
        RepositoryRate {
            name: "acme/api".into(),
            key: None,
            rate: Rate::of(120, 120),
        },
        RepositoryRate {
            name: "acme/web".into(),
            key: None,
            rate: Rate::of(94, 91),
        },
    ];
    c
}

fn data(cov: &Coverage, set_up: bool) -> HomeData {
    Inputs {
        now: datetime!(2026-12-09 12:00 UTC),
        cov,
        absent: None,
        set_up,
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
    .build()
}

fn runtime(data: Option<HomeData>, dark: bool) -> Runtime<State> {
    let state = State {
        data,
        home: "/nonexistent-hippo-home".into(),
        dirs: AgentDirs::default(),
        ..State::default()
    };
    let env = Env {
        system_dark: dark,
        scale: 2.0,
    };
    let mut rt = Runtime::new(state, view, (1100.0, 720.0), env);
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
fn a_working_home_reads_as_sentences_in_both_appearances() {
    for dark in [true, false] {
        let mut d = data(&working(), true);
        d.start_block = Some(hippo_app::data::StartBlock {
            bytes: 1948,
            budget: 25600,
        });
        let tree = runtime(Some(d), dark).accessibility_json();
        assert!(
            named(&tree, "heading", "Cyber is working").is_some(),
            "dark={dark}"
        );
        assert!(
            named(&tree, "status", "98% of sessions got their memory").is_some(),
            "the sentence is one status, dark={dark}"
        );
        assert!(has_name(
            &tree,
            "Coverage, 14 days: 98% of 214 sessions got their memory, 3 missed"
        ));
        assert!(named(&tree, "heading", "Learning from: 1 agent · 2 repositories").is_some());
        assert!(
            has_name(&tree, "1.9 KB"),
            "the start block's size has a name"
        );
        assert!(has_name(&tree, "Kept by Cyber: 0"));
        assert!(has_name(&tree, "Repositories"));
    }
}

#[test]
fn every_control_on_home_has_a_name() {
    let mut d = data(&working(), true);
    d.needs.push(Need {
        key: "waiting",
        title: "2 rules wait for you".into(),
        fix: Some(Fix {
            label: "Review".into(),
            command: "cyber lessons".into(),
        }),
    });
    for dark in [true, false] {
        let tree = runtime(Some(d.clone()), dark).accessibility_json();
        for n in nodes(&tree) {
            let role = n["role"].as_str().unwrap_or("");
            if ["button", "switch", "radio-button", "link"].contains(&role) {
                assert!(
                    !n["name"].as_str().unwrap_or("").is_empty(),
                    "a {role} has no name: {n}"
                );
            }
        }
        assert!(
            named(&tree, "button", "Copy command: Review").is_some(),
            "a copy button says what it copies"
        );
    }
}

#[test]
fn the_bell_has_its_count_only_when_something_needs_the_person() {
    let mut d = data(&working(), true);
    assert!(runtime(Some(d.clone()), true).find("bell/count").is_none());
    d.needs.push(Need {
        key: "hook-failing",
        title: "A hook is failing".into(),
        fix: None,
    });
    assert!(runtime(Some(d), true).find("bell/count").is_some());
}

#[test]
fn a_clear_needs_you_says_so_and_keeps_its_frame() {
    let tree = runtime(Some(data(&working(), true)), true).accessibility_json();
    assert!(named(&tree, "heading", "Needs you").is_some());
    assert!(
        has_name(&tree, "Nothing needs you")
            || nodes(&tree)
                .iter()
                .any(|n| n["value"] == "Nothing needs you")
    );
}

#[test]
fn a_new_install_says_nothing_learned_and_when_the_first_run_is() {
    let d = data(&base(), false);
    let tree = runtime(Some(d), true).accessibility_json();
    assert!(named(&tree, "heading", "Nothing learned yet").is_some());
    assert!(
        named(
            &tree,
            "status",
            "Cyber learns from your sessions; the first nightly run is at 03:30"
        )
        .is_some()
    );
}

#[test]
fn the_fix_button_copies_its_command_and_then_says_so() {
    // A hook that is missing is the lead tile's button.
    let mut d = data(&working(), true);
    d.status.fix = Some(Fix {
        label: "Install hook in work2".into(),
        command: "cyber hooks install --agent claude-code --profile work2".into(),
    });
    let mut rt = runtime(Some(d), true);
    assert!(rt.state.copied.is_none());
    rt.click("fix");
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.copied.as_ref().map(|c| c.0.as_str()), Some("fix"));
    let tree = rt.accessibility_json();
    assert!(
        named(&tree, "button", "Copied: Install hook in work2").is_some(),
        "the button says Copied"
    );
}

#[test]
fn the_switch_shows_the_setting_and_copies_the_command_that_changes_it() {
    let mut d = data(&working(), true);
    d.auto_keep = true;
    let mut rt = runtime(Some(d), true);
    let clipboard = rune::clipboard::memory();
    rt.use_clipboard(&clipboard);
    let tree = rt.accessibility_json();
    let sw = named(&tree, "switch", "Automatic keeping").expect("a named switch");
    assert!(
        sw["states"]
            .as_array()
            .is_some_and(|s| s.iter().any(|v| v == "checked")),
        "it reads on: {sw}"
    );
    rt.click("auto-keep");
    rt.frame(1.0 / 60.0);
    assert_eq!(
        rt.state.copied.as_ref().map(|c| c.0.as_str()),
        Some("auto-keep")
    );
    // `hippo config set` only prints a change without `--yes`, so the copy has it.
    assert_eq!(
        clipboard.text().as_deref().map(String::as_str),
        Some("cyber config set auto_keep off --yes")
    );
    assert_eq!(
        hippo_app::home::auto_keep_command(false),
        "cyber config set auto_keep on --yes"
    );
}

#[test]
fn while_the_home_is_read_the_grid_keeps_its_shape_with_no_spinner() {
    let rt = runtime(None, true);
    assert!(
        rt.find("home/loading").is_some(),
        "the tile frames are there"
    );
    assert!(rt.find("skeleton/lead").is_some());
    let tree = rt.accessibility_json();
    assert!(
        !nodes(&tree).iter().any(|n| n["role"] == "progressbar"),
        "no spinner in the middle of the screen"
    );
}

#[test]
fn a_home_that_is_not_there_loads_as_a_new_install() {
    let mut s = State {
        home: "/nonexistent-hippo-home".into(),
        dirs: AgentDirs::default(),
        ..State::default()
    };
    s.load_now();
    let d = s.data.expect("loaded");
    assert_eq!(d.status.first, "Nothing learned yet");
    assert!(d.needs.is_empty());
    assert_eq!(d.days.len(), 14);
}
