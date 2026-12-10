//! Home, headless: the same view the window draws, run in Rune's headless runtime over
//! `HomeData` made by hand, with assertions on its accessibility tree and its handlers.

use cyber_app::data::{Fix, HomeData, Inputs, Need};
use cyber_app::home::Tab;
use cyber_app::{State, view};
use cyber_core::config::Config;
use cyber_core::coverage::{self, AgentRate, Coverage, Measure, Rate, RepositoryRate};
use cyber_core::hooks::AgentDirs;
use rune::{Env, Key, KeyEvent, Mods, Runtime};
use serde_json::Value;
use std::path::Path;
use time::Duration;
use time::macros::datetime;

/// A report of a home with nothing to measure from, to fill in.
fn base() -> Coverage {
    let Measure::NotMeasured { coverage, .. } = coverage::measure(
        &Config::defaults_in(Path::new("/nonexistent-cyber-home")),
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
        home: "/nonexistent-cyber-home".into(),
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
        d.start_block = Some(cyber_app::data::StartBlock {
            bytes: 1948,
            budget: 25600,
        });
        let mut rt = runtime(Some(d), dark);
        let tree = rt.accessibility_json();
        assert!(
            named(&tree, "heading", "Cyber is working").is_some(),
            "dark={dark}"
        );
        assert!(
            named(&tree, "status", "98% of sessions got their memory").is_some(),
            "the sentence is one status, dark={dark}"
        );
        assert!(
            named(&tree, "group", "98% of sessions got their memory").is_some(),
            "the coverage lead reads as a sentence, dark={dark}"
        );
        assert!(has_name(
            &tree,
            "Coverage, 14 days: 98% of 214 sessions got their memory, 3 missed"
        ));
        assert!(named(&tree, "heading", "Learning from: 1 agent · 2 repositories").is_some());
        assert!(has_name(&tree, "Repositories"));
        // The bottom tabs each have their words.
        rt.click("home/tab/start-block");
        rt.frame(1.0 / 60.0);
        assert!(
            has_name(&rt.accessibility_json(), "1.9 KB"),
            "the start block's size has a name"
        );
        rt.click("home/tab/this-week");
        rt.frame(1.0 / 60.0);
        assert!(has_name(&rt.accessibility_json(), "Kept by Cyber: 0"));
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
    let mut rt = runtime(Some(data(&working(), true)), true);
    // With nothing waiting, Home opens on THIS WEEK; the tab is still there to open.
    assert_eq!(rt.state.home_tab(), Tab::ThisWeek);
    rt.click("home/tab/needs-you");
    rt.frame(1.0 / 60.0);
    let tree = rt.accessibility_json();
    assert!(named(&tree, "tab", "Needs you").is_some());
    assert!(
        nodes(&tree)
            .iter()
            .any(|n| n["value"] == "Nothing needs you" || n["name"] == "Nothing needs you"),
        "the empty card says so"
    );
    assert!(
        rt.find("needs-you/empty").is_some(),
        "in its card, in the frame"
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
    // `cyber config set` only prints a change without `--yes`, so the copy has it.
    assert_eq!(
        clipboard.text().as_deref().map(String::as_str),
        Some("cyber config set auto_keep off --yes")
    );
    assert_eq!(
        cyber_app::home::auto_keep_command(false),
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
    for part in [
        "skeleton/detail",
        "skeleton/status",
        "skeleton/coverage",
        "skeleton/strip",
    ] {
        assert!(rt.find(part).is_some(), "{part}");
    }
    let tree = rt.accessibility_json();
    assert!(
        !nodes(&tree).iter().any(|n| n["role"] == "progressbar"),
        "no spinner in the middle of the screen"
    );
}

#[test]
fn a_home_that_is_not_there_loads_as_a_new_install() {
    let mut s = State {
        home: "/nonexistent-cyber-home".into(),
        dirs: AgentDirs::default(),
        ..State::default()
    };
    s.load_now();
    let d = s.data.expect("loaded");
    assert_eq!(d.status.first, "Nothing learned yet");
    assert!(d.needs.is_empty());
    assert_eq!(d.days.len(), 14);
}

// ------------------------------------------------------------------------ the map and its strip

/// `n` repositories, the busiest first, each missing one session but the last.
fn repositories(n: usize) -> Coverage {
    let mut c = working();
    c.by_repository = (0..n)
        .map(|i| {
            let sessions = 40 - i;
            RepositoryRate {
                name: format!("repo-{i:02}"),
                key: None,
                rate: Rate::of(sessions, sessions.saturating_sub(usize::from(i + 1 < n))),
            }
        })
        .collect();
    c
}

fn runtime_at(data: Option<HomeData>, size: (f32, f32)) -> Runtime<State> {
    let state = State {
        data,
        home: "/nonexistent-cyber-home".into(),
        dirs: AgentDirs::default(),
        ..State::default()
    };
    let env = Env {
        system_dark: true,
        scale: 2.0,
    };
    let mut rt = Runtime::new(state, view, size, env);
    // The window's key handler, which a bare runtime does not carry.
    rt.on_key = cyber_app::spec().on_key;
    rt.frame(0.0);
    // The section's size reaches the state after the first layout; the next frame uses it.
    rt.frame(1.0 / 60.0);
    rt.frame(2.0 / 60.0);
    rt
}

fn press(rt: &mut Runtime<State>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    rt.frame(1.0 / 60.0);
}

fn press_cmd(rt: &mut Runtime<State>, c: char) {
    rt.key(KeyEvent {
        key: Key::Command(c),
        mods: Mods {
            cmd: true,
            ..Mods::default()
        },
    });
    rt.frame(1.0 / 60.0);
}

/// Time passes: the glides and the leader line run out.
fn let_time_pass(rt: &mut Runtime<State>, from: f64) {
    for i in 1..=30 {
        // The window's clock is its poll; a bare runtime has none, so the test keeps it.
        rt.state.advance_map(from + f64::from(i) * 0.05);
        rt.frame(from + f64::from(i) * 0.05);
    }
}

fn options(tree: &Value) -> Vec<&Value> {
    nodes(tree)
        .into_iter()
        .filter(|n| n["role"] == "list-box-option")
        .collect()
}

fn is_selected(n: &Value) -> bool {
    n["states"]
        .as_array()
        .is_some_and(|s| s.iter().any(|v| v == "selected"))
}

fn zoom(rt: &Runtime<State>) -> f32 {
    rt.state.camera(&rt.state.map_blocks()).zoom
}

#[test]
fn the_map_has_one_block_per_repository_and_nothing_else() {
    for n in [1, 3, 14] {
        let rt = runtime(Some(data(&repositories(n), true)), true);
        let tree = rt.accessibility_json();
        let options = options(&tree);
        assert_eq!(options.len(), n, "{n} repositories, {n} blocks");
        assert!(rt.find("map/canvas").is_some());
        assert!(
            rt.find("home/empty").is_none(),
            "no ghosts beside real blocks"
        );
        // The first is chosen, and each says what its block says.
        assert!(is_selected(options[0]));
        assert!(options.iter().skip(1).all(|o| !is_selected(o)));
        assert!(
            options[0]["name"]
                .as_str()
                .is_some_and(|name| name.starts_with("repo-00, 40 sessions in 14 days")),
            "{}",
            options[0]["name"]
        );
        assert!(named(&tree, "list-box", "Repositories").is_some());
    }
}

#[test]
fn the_empty_state_is_there_only_under_working_or_empty() {
    use cyber_app::data::Headline;
    for headline in [
        Headline::EngineTooOld,
        Headline::Error,
        Headline::NotWorking,
        Headline::Working,
        Headline::Empty,
    ] {
        let mut d = data(&working(), true);
        d.repositories.clear();
        d.status.headline = headline;
        let rt = runtime(Some(d), true);
        let shows = matches!(headline, Headline::Working | Headline::Empty);
        assert_eq!(
            rt.find("home/empty").is_some(),
            shows,
            "{headline:?}: the empty state"
        );
        assert!(
            options(&rt.accessibility_json()).is_empty(),
            "no block is made up"
        );
    }
    // A repository ends the empty state, whatever the status says.
    let mut d = data(&repositories(1), true);
    d.status.headline = Headline::Empty;
    assert!(runtime(Some(d), true).find("home/empty").is_none());
}

#[test]
fn a_press_chooses_a_block_and_the_detail_card_follows() {
    let mut rt = runtime(Some(data(&repositories(5), true)), true);
    rt.click("map/option/3");
    rt.frame(1.0 / 60.0);
    let tree = rt.accessibility_json();
    let options = options(&tree);
    assert!(is_selected(options[3]));
    assert!(!is_selected(options[0]));
    let card = named(
        &tree,
        "group",
        "Repository: repo-03, 37 sessions in 14 days, 36 got their memory",
    );
    assert!(card.is_some(), "the detail card names it");
    assert!(named(&tree, "group", "Missed: 1").is_some());
    assert!(rt.find("home/detail").is_some());
}

#[test]
fn the_arrows_walk_the_blocks_in_order_and_home_and_end_jump() {
    let mut rt = runtime(Some(data(&repositories(5), true)), true);
    let chosen = |rt: &Runtime<State>| {
        options(&rt.accessibility_json())
            .iter()
            .position(|o| is_selected(o))
    };
    rt.click("map/option/0");
    rt.frame(1.0 / 60.0);
    assert_eq!(chosen(&rt), Some(0));
    press(&mut rt, Key::Right);
    assert_eq!(chosen(&rt), Some(1));
    press(&mut rt, Key::Down);
    assert_eq!(chosen(&rt), Some(2));
    press(&mut rt, Key::Up);
    assert_eq!(chosen(&rt), Some(1));
    press(&mut rt, Key::End);
    assert_eq!(chosen(&rt), Some(4));
    press(&mut rt, Key::Right);
    assert_eq!(chosen(&rt), Some(4), "the list stops at its end");
    press(&mut rt, Key::Home);
    assert_eq!(chosen(&rt), Some(0));
}

#[test]
fn the_zoom_buttons_and_keys_zoom_and_fit_puts_it_back() {
    let mut rt = runtime(Some(data(&repositories(6), true)), true);
    let fit = zoom(&rt);
    assert!((0.6..=2.0).contains(&fit), "{fit}");
    rt.click("map/zoom-in");
    let_time_pass(&mut rt, 1.0);
    let bigger = zoom(&rt);
    assert!(
        bigger > fit || (fit - 2.0).abs() < 1e-3,
        "{bigger} vs {fit}"
    );
    rt.click("map/zoom-out");
    let_time_pass(&mut rt, 3.0);
    rt.click("map/zoom-out");
    let_time_pass(&mut rt, 5.0);
    let smaller = zoom(&rt);
    assert!(
        smaller < bigger && smaller >= 0.6 - 1e-3,
        "{fit} {bigger} {smaller}"
    );
    rt.click("map/fit");
    let_time_pass(&mut rt, 11.0);
    assert!((zoom(&rt) - fit).abs() < 1e-3);
}

#[test]
fn each_bottom_tab_opens_its_cards() {
    let mut d = data(&working(), true);
    d.start_block = Some(cyber_app::data::StartBlock {
        bytes: 1948,
        budget: 25600,
    });
    d.needs.push(Need {
        key: "waiting",
        title: "2 rules wait for you".into(),
        fix: Some(Fix {
            label: "Review".into(),
            command: "cyber lessons".into(),
        }),
    });
    let mut rt = runtime(Some(d), true);
    // Something needs the person, so Home opens on NEEDS YOU.
    assert_eq!(rt.state.home_tab(), Tab::NeedsYou);
    let tree = rt.accessibility_json();
    assert!(named(&tree, "tab", "Needs you, 1 waiting").is_some());
    assert!(rt.find("need/waiting").is_some());
    assert!(rt.find("need/waiting/copy").is_some());

    let each: [(&str, &str, &[&str]); 4] = [
        ("needs-you", "Needs you", &["need/waiting"]),
        (
            "this-week",
            "This week",
            &[
                "week/kept-by-cyber",
                "week/kept-by-you",
                "week/dismissed",
                "week/waiting",
                "week/repeats",
                "week/auto-keep",
                "auto-keep",
            ],
        ),
        ("start-block", "Start block", &["start-block/size"]),
        ("hooks", "Hooks", &[]),
    ];
    for (slug, name, keys) in each {
        rt.click(&format!("home/tab/{slug}"));
        rt.frame(1.0 / 60.0);
        let tree = rt.accessibility_json();
        assert!(named(&tree, "list", name).is_some(), "{name}: its cards");
        let tabs: Vec<_> = nodes(&tree)
            .into_iter()
            .filter(|n| {
                n["role"] == "tab"
                    && n["key"]
                        .as_str()
                        .is_some_and(|k| k.starts_with("home/tab/"))
            })
            .collect();
        assert_eq!(tabs.len(), 4);
        assert_eq!(
            tabs.iter()
                .filter(|t| t["states"].to_string().contains("\"selected\""))
                .count(),
            1,
            "{name}: one tab is chosen"
        );
        for key in keys {
            assert!(rt.find(key).is_some(), "{name}: {key}");
        }
    }
    // There is no SCORECARD tab.
    assert!(!has_name(&rt.accessibility_json(), "Scorecard"));
}

#[test]
fn this_week_has_repeats_avoided_and_the_square_auto_keep_switch() {
    let mut rt = runtime(Some(data(&working(), true)), true);
    assert_eq!(rt.state.home_tab(), Tab::ThisWeek);
    let tree = rt.accessibility_json();
    assert!(named(&tree, "group", "Repeats avoided: not measured yet").is_some());
    assert!(named(&tree, "switch", "Automatic keeping").is_some());
    // Pressing the switch copies the command, as before.
    let clipboard = rune::clipboard::memory();
    rt.use_clipboard(&clipboard);
    rt.click("auto-keep");
    rt.frame(1.0 / 60.0);
    assert_eq!(
        clipboard.text().as_deref().map(String::as_str),
        Some("cyber config set auto_keep on --yes")
    );
}

#[test]
fn the_bell_and_the_hooks_reading_open_home_on_their_tabs_and_focus_the_first_button() {
    use cyber_app::shell::Section;
    let mut d = data(&working(), true);
    d.needs.push(Need {
        key: "waiting",
        title: "2 rules wait for you".into(),
        fix: Some(Fix {
            label: "Review".into(),
            command: "cyber lessons".into(),
        }),
    });
    let mut rt = runtime(Some(d), true);
    rt.click("top-bar/tab/settings");
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.section, Section::Settings);
    rt.click("bell");
    rt.frame(1.0 / 60.0);
    rt.frame(2.0 / 60.0);
    assert_eq!(rt.state.section, Section::Home);
    assert_eq!(rt.state.home_tab(), Tab::NeedsYou);
    assert_eq!(rt.presented_focus_key(), Some("need/waiting/copy"));

    rt.click("top-bar/tab/memory");
    rt.frame(3.0 / 60.0);
    rt.click("top-bar/hooks");
    rt.frame(4.0 / 60.0);
    rt.frame(5.0 / 60.0);
    assert_eq!(rt.state.section, Section::Home);
    assert_eq!(rt.state.home_tab(), Tab::Hooks);
}

#[test]
fn coming_back_to_home_opens_its_default_tab_again() {
    let mut rt = runtime(Some(data(&working(), true)), true);
    rt.click("home/tab/hooks");
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.home_tab(), Tab::Hooks);
    rt.click("top-bar/tab/memory");
    rt.frame(2.0 / 60.0);
    rt.click("top-bar/tab/home");
    rt.frame(3.0 / 60.0);
    assert_eq!(
        rt.state.home_tab(),
        Tab::ThisWeek,
        "chosen tabs are not remembered"
    );
}

#[test]
fn below_1040_by_700_the_left_column_is_one_card_and_the_coverage_folds_to_its_lead() {
    let mut rt = runtime_at(Some(data(&repositories(4), true)), (880.0, 600.0));
    assert!(rt.find("home/left").is_some());
    assert!(
        rt.find("home/detail").is_none(),
        "the detail is a row of the one card"
    );
    assert!(rt.find("home/status").is_none());
    assert!(rt.find("home/field").is_none(), "the field is folded away");
    assert!(rt.find("home/coverage/show").is_some());
    rt.click("home/coverage/show");
    rt.frame(1.0 / 60.0);
    assert!(
        rt.find("home/field").is_some(),
        "SHOW opens the field over the map"
    );
    press(&mut rt, Key::Escape);
    assert!(rt.find("home/field").is_none(), "Escape closes it");
    // The map and its option list are the same at either size.
    assert_eq!(options(&rt.accessibility_json()).len(), 4);
    // The full layout has the two cards, and no SHOW.
    let full = runtime_at(Some(data(&repositories(4), true)), (1100.0, 720.0));
    assert!(full.find("home/detail").is_some() && full.find("home/status").is_some());
    assert!(full.find("home/coverage/show").is_none());
}

#[test]
fn the_zoom_keys_work_on_home_and_zoom_the_map() {
    let mut rt = runtime_at(Some(data(&repositories(6), true)), (1100.0, 720.0));
    let fit = zoom(&rt);
    // ⌘− zooms out; ⌘= (⌘+ with Shift) zooms back in; ⌘0 is Fit.
    press_cmd(&mut rt, '-');
    let_time_pass(&mut rt, 1.0);
    let out = zoom(&rt);
    assert!(out < fit, "{out} vs {fit}");
    press_cmd(&mut rt, '=');
    let_time_pass(&mut rt, 3.0);
    assert!(zoom(&rt) > out);
    press_cmd(&mut rt, '-');
    let_time_pass(&mut rt, 5.0);
    press_cmd(&mut rt, '-');
    let_time_pass(&mut rt, 7.0);
    assert!(zoom(&rt) < out);
    press_cmd(&mut rt, '0');
    let_time_pass(&mut rt, 9.0);
    assert!((zoom(&rt) - fit).abs() < 1e-3, "{} vs {fit}", zoom(&rt));
}
