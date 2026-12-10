//! The Loadout, headless: the socket board, the chosen chip's limits, the arrows, Open in
//! editor, and the empty state, over chips made by hand and over a scratch home's own folder.

use hippo_app::data::HomeData;
use hippo_app::loadout::{ChipRow, LoadoutData, State as ChipState};
use hippo_app::shell::Section;
use hippo_app::{State, view};
use hippo_core::hooks::AgentDirs;
use rune::{Env, Key, KeyEvent, Mods, Runtime};
use serde_json::Value;
use std::path::PathBuf;

fn chip(name: &str, letter: char, heading: &str, bytes: u64, state: ChipState) -> ChipRow {
    ChipRow {
        name: name.into(),
        letter,
        heading: Some(heading.into()),
        bytes,
        state,
        path: PathBuf::from(format!("/nonexistent-hippo-home/chips/{name}.md")),
        can_open: true,
    }
}

fn filled() -> LoadoutData {
    LoadoutData {
        folder: PathBuf::from("/nonexistent-hippo-home/chips"),
        on: true,
        chips: vec![
            chip("architect", 'A', "Architect", 9_001, ChipState::OverCap),
            chip("craft", 'C', "Craft", 3_412, ChipState::Fits),
            chip("notes", 'N', "", 0, ChipState::Empty),
            chip("ops", 'O', "Ops", 8_990, ChipState::Fits),
        ],
        create: None,
    }
}

fn home_data(loadout: LoadoutData) -> HomeData {
    let mut d = hippo_app::data::load(
        std::path::Path::new("/nonexistent-hippo-home"),
        &AgentDirs::default(),
        time::macros::datetime!(2026-12-09 12:00 UTC),
    );
    d.loadout = loadout;
    d
}

fn runtime(loadout: Option<LoadoutData>, dark: bool) -> Runtime<State> {
    let state = State {
        section: Section::Loadout,
        data: loadout.map(home_data),
        home: "/nonexistent-hippo-home".into(),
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
    rt.on_key = hippo_app::spec().on_key;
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

fn is_selected(n: &Value) -> bool {
    n["states"]
        .as_array()
        .is_some_and(|s| s.iter().any(|v| v == "selected"))
}

fn press(rt: &mut Runtime<State>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    rt.frame(1.0 / 60.0);
}

#[test]
fn each_chip_is_a_socket_that_reads_its_size_and_state_in_words() {
    let tree = runtime(Some(filled()), true).accessibility_json();
    assert!(named(&tree, "heading", "4 chips").is_some());
    assert!(named(&tree, "button", "craft: 3 412 / 9 000 B, Fits").is_some());
    assert!(named(&tree, "button", "architect: 9 001 / 9 000 B, Over the cap").is_some());
    assert!(named(&tree, "button", "notes: 0 / 9 000 B, Empty").is_some());
}

#[test]
fn the_first_chip_is_on_show_and_a_press_chooses_another() {
    let mut rt = runtime(Some(filled()), false);
    let tree = rt.accessibility_json();
    let first = named(&tree, "button", "architect: 9 001 / 9 000 B, Over the cap").unwrap();
    assert!(is_selected(first));
    assert!(named(&tree, "heading", "architect").is_some());
    rt.click("loadout/socket/craft");
    rt.frame(1.0 / 60.0);
    let tree = rt.accessibility_json();
    assert!(is_selected(
        named(&tree, "button", "craft: 3 412 / 9 000 B, Fits").unwrap()
    ));
    assert!(named(&tree, "heading", "craft").is_some());
}

#[test]
fn the_detail_shows_the_cap_as_its_one_limit() {
    let mut rt = runtime(Some(filled()), true);
    rt.click("loadout/socket/craft");
    rt.frame(1.0 / 60.0);
    let tree = rt.accessibility_json();
    assert!(has_name(&tree, "Cap: 3 412 / 9 000 B"));
    assert!(
        !nodes(&tree).iter().any(|n| {
            n["name"]
                .as_str()
                .is_some_and(|s| s.starts_with("Claude Code"))
        }),
        "desktop.md: the cap is the one limit the Loadout shows"
    );
    rt.click("loadout/socket/ops");
    rt.frame(1.0 / 60.0);
    let tree = rt.accessibility_json();
    assert!(
        has_name(&tree, "Cap: 8 990 / 9 000 B, near"),
        "above 90% of a limit it says so in words"
    );
}

#[test]
fn a_chip_over_the_cap_says_what_to_fix() {
    let tree = runtime(Some(filled()), true).accessibility_json();
    assert!(has_name(&tree, "Cap: 9 001 / 9 000 B, over"));
    assert!(named(&tree, "status", "Over the cap").is_some());
}

#[test]
fn the_arrows_move_between_chips_and_stop_at_the_ends() {
    let mut rt = runtime(Some(filled()), true);
    press(&mut rt, Key::Right);
    assert_eq!(rt.state.chip.as_deref(), Some("craft"));
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Down);
    assert_eq!(rt.state.chip.as_deref(), Some("ops"), "stops at the last");
    press(&mut rt, Key::Left);
    assert_eq!(rt.state.chip.as_deref(), Some("notes"));
    for _ in 0..5 {
        press(&mut rt, Key::Up);
    }
    assert_eq!(rt.state.chip.as_deref(), Some("architect"));
}

#[test]
fn no_chips_folder_keeps_the_frame_and_offers_the_command_that_makes_it() {
    let mut data = LoadoutData::default();
    data.folder = PathBuf::from("/nonexistent-hippo-home/chips");
    data.create = Some(hippo_app::data::Fix {
        label: "Create the chips folder".into(),
        command: "mkdir /nonexistent-hippo-home/chips".into(),
    });
    let mut rt = runtime(Some(data), false);
    assert!(rt.find("loadout/empty").is_some());
    let tree = rt.accessibility_json();
    assert!(
        named(&tree, "heading", "0 chips").is_some(),
        "the frame stays"
    );
    assert!(named(&tree, "heading", "Split your instructions by work").is_some());
    assert!(
        !has_name(&tree, "craft"),
        "the sample sockets are a picture, not chips"
    );
    assert!(named(&tree, "button", "Copy command: Create the chips folder").is_some());
    rt.click("loadout/empty/copy");
    rt.frame(1.0 / 60.0);
    assert_eq!(
        rt.state.copied.as_ref().map(|c| c.0.as_str()),
        Some("loadout/empty/copy")
    );
}

#[test]
fn an_empty_folder_offers_a_new_chip_and_nothing_is_created() {
    let data = LoadoutData {
        folder: PathBuf::from("/nonexistent-hippo-home/chips"),
        on: true,
        ..LoadoutData::default()
    };
    let rt = runtime(Some(data), true);
    let tree = rt.accessibility_json();
    assert!(
        named(&tree, "button", "New chip").is_some(),
        "desktop.md: with the folder and no chip, the action is New chip"
    );
    assert!(named(&tree, "heading", "Split your instructions by work").is_some());
    assert!(!has_name(&tree, "Copy command: Create the chips folder"));
}

#[test]
fn before_the_first_read_the_board_is_a_frame_with_no_numbers() {
    let rt = runtime(None, true);
    assert!(rt.find("loadout/loading").is_some());
    assert!(rt.find("loadout/empty").is_none(), "loading is not empty");
}

#[test]
fn every_control_has_a_name_in_both_appearances() {
    for data in [Some(filled()), Some(LoadoutData::default()), None] {
        for dark in [true, false] {
            let tree = runtime(data.clone(), dark).accessibility_json();
            for n in nodes(&tree) {
                let role = n["role"].as_str().unwrap_or("");
                if ["button", "switch", "radio-button", "link"].contains(&role) {
                    assert!(!n["name"].as_str().unwrap_or("").is_empty(), "{n}");
                }
            }
        }
    }
}

#[test]
fn the_chosen_socket_has_the_bar_on_its_leading_edge_and_the_others_have_none() {
    // Selection is never a fill alone (app-console.md, Colour).
    let mut rt = runtime(Some(filled()), true);
    assert!(rt.find("loadout/socket/architect/selected-bar").is_some());
    for other in ["craft", "notes", "ops"] {
        assert!(
            rt.find(&format!("loadout/socket/{other}/selected-bar"))
                .is_none(),
            "{other}"
        );
    }
    rt.click("loadout/socket/craft");
    rt.frame(1.0 / 60.0);
    assert!(rt.find("loadout/socket/craft/selected-bar").is_some());
    assert!(rt.find("loadout/socket/architect/selected-bar").is_none());
}

#[test]
fn naming_a_new_chip_clears_the_sockets_bar() {
    let mut rt = runtime(Some(filled()), true);
    rt.click("loadout/new");
    rt.frame(1.0 / 60.0);
    assert!(rt.find("loadout/socket/architect/selected-bar").is_none());
}

#[test]
fn each_socket_draws_its_size_against_the_cap_as_a_tick_meter_with_its_number() {
    let tree = runtime(Some(filled()), true).accessibility_json();
    // The meter and its number are one named group; the drawing has no value of its own.
    for (name, group) in [
        ("craft", "Size, 3 412 / 9 000 B"),
        ("ops", "Size, 8 990 / 9 000 B"),
        ("architect", "Size, 9 001 / 9 000 B"),
        ("notes", "Size, 0 / 9 000 B"),
    ] {
        assert!(named(&tree, "group", group).is_some(), "{name}: {group}");
    }
}

#[test]
fn a_chips_ticks_come_from_the_cap_with_the_past_the_cap_rule() {
    use hippo_app::loadout::CAP_BYTES;
    use hippo_app::ui::console::Ticks;
    let cap = CAP_BYTES as f64;
    // 3 412 of 9 000: 12.1 ticks. 8 990 of 9 000 is 31.96, held at 31 until the cap is reached.
    assert_eq!(Ticks::of(3_412.0, cap).lit, 12);
    assert_eq!(Ticks::of(8_990.0, cap).lit, 31);
    assert_eq!(Ticks::of(0.0, cap).lit, 0);
    // Past the cap the scale becomes the size: all 32 lit, the cursor where the cap falls, and a
    // warn dot after the number.
    let over = Ticks::of(9_001.0, cap);
    assert_eq!((over.lit, over.over, over.cursor), (32, true, Some(32)));
    let far = Ticks::of(12_000.0, cap);
    assert_eq!((far.lit, far.over, far.cursor), (32, true, Some(24)));
}
