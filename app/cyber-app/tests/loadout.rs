#![allow(clippy::disallowed_methods)]

use cyber_app::data::HomeData;
use cyber_app::loadout::{ChipRow, LoadoutData, State as ChipState};
use cyber_app::loadout_edit::Person;
use cyber_app::shell::Section;
use cyber_app::{State, view};
use cyber_core::hooks::AgentDirs;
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
        path: PathBuf::from(format!("/nonexistent-cyber-home/chips/{name}.md")),
        defaults: Vec::new(),
        can_open: true,
    }
}

fn filled() -> LoadoutData {
    LoadoutData {
        folder: PathBuf::from("/nonexistent-cyber-home/chips"),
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
    let mut d = cyber_app::data::load(
        std::path::Path::new("/nonexistent-cyber-home"),
        &AgentDirs::default(),
        time::macros::datetime!(2026-12-09 12:00 UTC),
    )
    .unwrap();
    d.loadout = Ok(loadout);
    d
}

fn waiting<T>(
    d: Option<T>,
    f: impl Fn(T) -> HomeData,
) -> (cyber_app::ui::state::Loadable<HomeData>, bool) {
    match d {
        Some(d) => (cyber_app::ui::state::Loadable::Ready(f(d)), false),
        None => (
            cyber_app::ui::state::Loadable::Loading {
                since: std::time::Instant::now() - std::time::Duration::from_secs(1),
            },
            true,
        ),
    }
}

fn runtime(loadout: Option<LoadoutData>, dark: bool) -> Runtime<State> {
    let (data, paused) = waiting(loadout, home_data);
    let state = State {
        section: Section::Loadout,
        data,
        paused,
        skeleton: paused,
        home: "/nonexistent-cyber-home".into(),
        dirs: AgentDirs::default(),
        person: Person::present(),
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
    rt.on_key = cyber_app::spec().on_key;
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
    assert!(named(&tree, "heading", "Chips").is_some());
    assert!(named(&tree, "button", "craft: 3 412 / 9 000 B, Fits").is_some());
    assert!(named(&tree, "button", "architect: 9 001 / 9 000 B, Over the cap").is_some());
    assert!(named(&tree, "button", "notes: 0 / 9 000 B, Unreadable: empty").is_some());
}

#[test]
fn the_first_chip_is_on_show_and_a_press_chooses_another() {
    let mut rt = runtime(Some(filled()), false);
    let tree = rt.accessibility_json();
    let first = named(&tree, "button", "architect: 9 001 / 9 000 B, Over the cap").unwrap();
    assert!(is_selected(first));
    assert!(named(&tree, "heading", "architect").is_some());
    rt.click("loadout/socket/craft");
    rt.state.settle_io();
    rt.invalidate();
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
    rt.state.settle_io();
    rt.invalidate();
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
    rt.state.settle_io();
    rt.invalidate();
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
fn no_chips_folder_is_a_first_use_block_that_offers_to_turn_chips_on() {
    let data = LoadoutData {
        folder: PathBuf::from("/nonexistent-cyber-home/chips"),
        ..LoadoutData::default()
    };
    let mut rt = runtime(Some(data), false);
    assert!(rt.find("state/loadout/empty").is_some());
    let tree = rt.accessibility_json();
    assert!(
        named(&tree, "heading", "Chips").is_some(),
        "the frame stays"
    );
    assert!(has_name(
        &tree,
        "Chips are off. Turn them on to give each session the chip for its work."
    ));
    assert!(
        !has_name(&tree, "craft"),
        "the preview is a picture, not chips"
    );
    assert!(named(&tree, "button", "Turn on chips").is_some());
    assert!(named(&tree, "button", "New chip").is_none());
    rt.click("loadout/empty/action");
    rt.frame(1.0 / 60.0);
    assert!(
        rt.state.confirm.is_some(),
        "the button opens the person sheet"
    );
}

#[test]
fn an_empty_folder_offers_a_new_chip_and_nothing_is_created() {
    let data = LoadoutData {
        folder: PathBuf::from("/nonexistent-cyber-home/chips"),
        on: true,
        ..LoadoutData::default()
    };
    let rt = runtime(Some(data), true);
    let tree = rt.accessibility_json();
    assert!(rt.find("state/loadout/empty").is_some());
    assert!(
        named(&tree, "button", "New chip").is_some(),
        "desktop.md: with the folder and no chip, the action is New chip"
    );
    assert!(named(&tree, "button", "Turn on chips").is_none());
    assert!(has_name(
        &tree,
        "Make your first chip. A chip holds the instructions for one kind of work."
    ));
}

#[test]
fn before_the_first_read_the_board_is_a_frame_with_no_numbers() {
    let rt = runtime(None, true);
    assert!(rt.find("loadout/loading").is_some());
    assert!(
        rt.find("state/loadout/empty").is_none(),
        "loading is not empty"
    );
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
    let mut rt = runtime(Some(filled()), true);
    assert!(rt.find("loadout/socket/architect/selected").is_some());
    for other in ["craft", "notes", "ops"] {
        assert!(
            rt.find(&format!("loadout/socket/{other}/selected"))
                .is_none(),
            "{other}"
        );
    }
    rt.click("loadout/socket/craft");
    rt.frame(1.0 / 60.0);
    assert!(rt.find("loadout/socket/craft/selected").is_some());
    assert!(rt.find("loadout/socket/architect/selected").is_none());
}

#[test]
fn naming_a_new_chip_clears_the_sockets_bar() {
    let mut rt = runtime(Some(filled()), true);
    rt.click("loadout/new");
    rt.frame(1.0 / 60.0);
    assert!(rt.find("loadout/socket/architect/selected").is_none());
}

#[test]
fn each_socket_draws_its_size_against_the_cap_as_a_meter_with_its_number() {
    let tree = runtime(Some(filled()), true).accessibility_json();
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
fn a_chips_meter_comes_from_the_cap_with_the_past_the_cap_rule() {
    use cyber_app::loadout::CAP_BYTES;
    use cyber_app::ui::console::Meter;
    let cap = CAP_BYTES as f64;
    let part = Meter::of(3_412.0, cap);
    assert!((part.share - 3_412.0 / 9_000.0).abs() < 1e-6);
    assert!(Meter::of(8_990.0, cap).share <= Meter::most());
    assert!(Meter::of(8_990.0, cap).share < 1.0);
    assert_eq!(Meter::of(1.0, cap).share, Meter::least());
    assert_eq!(Meter::of(9_000.0, cap).share, 1.0);
    assert_eq!(Meter::of(0.0, cap).share, 0.0);
    let over = Meter::of(9_001.0, cap);
    assert_eq!((over.share, over.over), (1.0, true));
    let far = Meter::of(12_000.0, cap);
    assert_eq!((far.share, far.over, far.mark), (1.0, true, Some(0.75)));
}

fn frame(rt: &mut Runtime<State>) {
    rt.state.settle_io();
    rt.invalidate();
    rt.frame(1.0 / 60.0);
}

fn click(rt: &mut Runtime<State>, key: &str) {
    rt.click(key);
    frame(rt);
}

fn on_home(home: &std::path::Path, person: Person) -> State {
    let dirs = AgentDirs::default();
    let data =
        cyber_app::data::load(home, &dirs, time::macros::datetime!(2026-12-10 12:00 UTC)).unwrap();
    let mut s = State {
        section: Section::Loadout,
        data: cyber_app::ui::state::Loadable::Ready(data),
        home: home.to_path_buf(),
        dirs,
        person,
        ..State::default()
    };
    s.sync_editors();
    s
}

fn live(s: State) -> Runtime<State> {
    let mut rt = Runtime::new(
        s,
        view,
        (1100.0, 720.0),
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    rt.on_key = cyber_app::spec().on_key;
    rt.frame(0.0);
    rt
}

fn description(tree: &Value, name: &str) -> Option<String> {
    nodes(tree)
        .into_iter()
        .find(|n| n["role"] == "button" && n["name"] == name)
        .and_then(|n| n["description"].as_str().map(str::to_owned))
}

fn is_disabled(tree: &Value, name: &str) -> bool {
    nodes(tree).iter().any(|n| {
        n["role"] == "button"
            && n["name"] == name
            && n["states"]
                .as_array()
                .is_some_and(|s| s.iter().any(|v| v == "disabled"))
    })
}

fn is_focused(tree: &Value, name: &str) -> bool {
    nodes(tree).iter().any(|n| {
        n["name"] == name
            && n["states"]
                .as_array()
                .is_some_and(|s| s.iter().any(|v| v == "focused"))
    })
}

fn tree_of(rt: &Runtime<State>) -> Value {
    rt.accessibility_json()
}

fn listing(dir: &std::path::Path) -> Vec<(PathBuf, bool, u64)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let meta = std::fs::symlink_metadata(e.path()).unwrap();
            out.push((
                e.path(),
                meta.is_dir(),
                if meta.is_dir() { 0 } else { meta.len() },
            ));
            if meta.is_dir() {
                stack.push(e.path());
            }
        }
    }
    out.sort();
    out
}

fn wait_for_turn_on(rt: &mut Runtime<State>) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !rt.state.land_turn_on() {
        assert!(std::time::Instant::now() < until, "turning on never landed");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    frame(rt);
}

fn home_without_chips() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("config.toml"), "transcript_roots = []\n").unwrap();
    (tmp, home)
}

#[test]
fn only_the_confirm_handlers_build_person_confirmed() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut builders = Vec::new();
    for entry in std::fs::read_dir(&src).unwrap() {
        let path = entry.unwrap().path();
        if !path.extension().is_some_and(|e| e == "rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let code = text.split("#[cfg(test)]").next().unwrap_or("");
        let lines: Vec<&str> = code.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if !line.contains(concat!("PersonConfirmed::", "sheet("))
                || line.trim_start().starts_with("//")
            {
                continue;
            }
            let handler = lines[..i]
                .iter()
                .rev()
                .find_map(|l| {
                    l.trim_start()
                        .strip_prefix("pub fn ")
                        .or_else(|| l.trim_start().strip_prefix("fn "))
                })
                .map(|l| l.split('(').next().unwrap().to_owned())
                .unwrap_or_default();
            builders.push((
                path.file_name().unwrap().to_string_lossy().into_owned(),
                handler,
            ));
        }
    }
    builders.sort();
    assert_eq!(
        builders,
        [
            ("fleet_edit.rs".to_owned(), "confirm_mark".to_owned()),
            ("loadout_edit.rs".to_owned(), "confirm_save".to_owned()),
            ("loadout_edit.rs".to_owned(), "confirm_turn_on".to_owned()),
            ("loadout_edit.rs".to_owned(), "confirm_undo".to_owned()),
            ("skill_edit.rs".to_owned(), "confirm_set".to_owned()),
            ("skill_edit.rs".to_owned(), "confirm_undo".to_owned()),
        ]
    );
    let edit = std::fs::read_to_string(src.join("loadout_edit.rs")).unwrap();
    let code = edit.split("#[cfg(test)]").next().unwrap_or("");
    assert_eq!(code.matches("chips::turn_on(").count(), 1);
    assert_eq!(code.matches("confirm_turn_on(&home, &person)").count(), 1);
    for other in ["loadout_view.rs", "loadout_sheet.rs"] {
        let text = std::fs::read_to_string(src.join(other)).unwrap();
        assert!(!text.contains("PersonConfirmed"), "{other}");
        assert!(!text.contains("chips::turn_on("), "{other}");
    }
}

#[test]
fn turn_on_chips_opens_a_sheet_that_writes_nothing_and_only_its_confirm_makes_the_folder() {
    let (tmp, home) = home_without_chips();
    let mut rt = live(on_home(&home, Person::present()));
    let before = listing(tmp.path());
    click(&mut rt, "loadout/empty/action");
    assert!(rt.state.confirm.is_some());
    let tree = tree_of(&rt);
    assert!(named(&tree, "dialog", "Turn on chips").is_some() || has_name(&tree, "Turn on chips"));
    assert!(has_name(
        &tree,
        "New sessions can start with a chip you make here, and agents can ask for one by name."
    ));
    assert!(named(&tree, "button", "Cancel").is_some());
    assert!(named(&tree, "button", "Turn on chips").is_some());
    assert_eq!(
        listing(tmp.path()),
        before,
        "opening the sheet writes nothing"
    );

    click(&mut rt, "chip-sheet/confirm");
    wait_for_turn_on(&mut rt);
    let after = listing(tmp.path());
    let added: Vec<_> = after.iter().filter(|e| !before.contains(e)).collect();
    assert_eq!(
        added,
        [&(home.join("chips"), true, 0)],
        "the folder, and nothing else"
    );
    assert!(
        before.iter().all(|e| after.contains(e)),
        "nothing was changed or removed"
    );
    assert!(rt.state.confirm.is_none(), "the sheet closes");
    assert!(has_name(&tree_of(&rt), "Chips are on"));
    assert!(
        named(&tree_of(&rt), "button", "New chip").is_some(),
        "chips are on and none is made"
    );
}

#[test]
fn return_does_not_turn_chips_on() {
    let (tmp, home) = home_without_chips();
    let mut rt = live(on_home(&home, Person::present()));
    click(&mut rt, "loadout/empty/action");
    let tree = tree_of(&rt);
    assert!(is_focused(&tree, "Cancel"), "the sheet focuses Cancel");
    let before = listing(tmp.path());
    rt.key(KeyEvent {
        key: Key::Enter,
        mods: Mods::default(),
    });
    frame(&mut rt);
    assert!(rt.state.confirm.is_none(), "Return pressed Cancel");
    assert!(!rt.state.chips_loader.is_pending());
    assert_eq!(listing(tmp.path()), before);
    assert!(!home.join("chips").exists());
}

#[test]
fn turning_chips_on_needs_a_person() {
    for person in [
        Person {
            agent: Some(("CLAUDECODE", "Claude Code")),
            headless: false,
        },
        Person {
            agent: None,
            headless: true,
        },
    ] {
        let (_tmp, home) = home_without_chips();
        let mut rt = live(on_home(&home, person));
        let tree = tree_of(&rt);
        assert!(is_disabled(&tree, "Turn on chips"), "{person:?}");
        let why = description(&tree, "Turn on chips").unwrap();
        assert_eq!(Some(why), person.why_not_to("Turning on chips"));
        click(&mut rt, "loadout/empty/action");
        assert!(rt.state.confirm.is_none(), "no sheet opens: {person:?}");
        rt.state.confirm = Some(cyber_app::loadout_edit::Confirm {
            sheet: cyber_app::loadout_edit::Sheet::TurnOn(cyber_app::loadout_edit::plan_turn_on(
                &home,
            )),
            problem: None,
            refused: false,
            details: false,
        });
        rt.state.confirm_turn_on();
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(
            !home.join("chips").exists(),
            "no proof, no folder: {person:?}"
        );
    }
}

#[test]
fn a_save_over_a_chip_over_the_cap_keeps_cancel_then_confirm() {
    let long: String = "x\n".repeat(4_560);
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    std::fs::create_dir_all(home.join("chips")).unwrap();
    std::fs::write(home.join("chips/architect.md"), &long).unwrap();
    std::fs::write(home.join("chips/craft.md"), "# Craft\n").unwrap();
    let mut rt = live(on_home(&home, Person::present()));

    rt.state.editor_mut("architect").unwrap().edit.text = "x\n".repeat(4_365);
    rt.state.chip = Some("architect".to_owned());
    frame(&mut rt);
    click(&mut rt, "loadout/editor/save");
    let tree = tree_of(&rt);
    assert!(has_name(
        &tree,
        "architect goes from 9 120 to 8 730 bytes of 9 000, 195 lines changed, and this save can't be undone, because the chip on disk is over the cap."
    ));
    let (confirm, cancel) = (
        rt.find("chip-sheet/confirm").unwrap(),
        rt.find("chip-sheet/cancel").unwrap(),
    );
    assert!(cancel.0 < confirm.0, "the confirm stays trailing");
    assert!(is_focused(&tree, "Cancel"));
    click(&mut rt, "chip-sheet/cancel");

    rt.state.chip = Some("craft".to_owned());
    rt.state.ensure_editor_now();
    rt.state
        .editor_mut("craft")
        .unwrap()
        .edit
        .text
        .push_str("more\n");
    frame(&mut rt);
    click(&mut rt, "loadout/editor/save");
    let (confirm, cancel) = (
        rt.find("chip-sheet/confirm").unwrap(),
        rt.find("chip-sheet/cancel").unwrap(),
    );
    assert!(
        cancel.0 < confirm.0,
        "an undoable save keeps the usual order"
    );
}

#[test]
fn the_over_cap_save_plan_is_the_one_that_cannot_be_undone() {
    let long: String = "x\n".repeat(4_560);
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    std::fs::create_dir_all(home.join("chips")).unwrap();
    std::fs::write(home.join("chips/architect.md"), &long).unwrap();
    std::fs::write(home.join("chips/craft.md"), "# Craft\n").unwrap();
    let mut s = on_home(&home, Person::present());
    s.editor_mut("architect").unwrap().edit.text = "x\n".repeat(4_365);
    let over = cyber_app::loadout_edit::plan_save(s.editor("architect").unwrap()).unwrap();
    assert!(over.cannot_undo.is_some());
    s.chip = Some("craft".to_owned());
    s.ensure_editor_now();
    s.editor_mut("craft").unwrap().edit.text.push_str("more\n");
    let fine = cyber_app::loadout_edit::plan_save(s.editor("craft").unwrap()).unwrap();
    assert_eq!(fine.cannot_undo, None);
}

#[test]
fn a_diff_marks_added_and_removed_lines_and_the_undo_diff_marks_restored_text_as_restored() {
    use cyber_app::loadout_sheet::{Mark, marked};
    let diff = "--- craft (on disk)\n+++ craft (your text)\n@@ -1,2 +1,2 @@\n # Craft\n-old line\n+new line\n";
    let lines = marked(diff, Mark::Added);
    assert_eq!(
        lines,
        [
            (Mark::Hunk, "Line 1".to_owned()),
            (Mark::Context, "# Craft".to_owned()),
            (Mark::Removed, "old line".to_owned()),
            (Mark::Added, "new line".to_owned()),
        ]
    );
    let undone = marked(diff, Mark::Restored);
    assert!(!undone.iter().any(|(m, _)| *m == Mark::Added));
    assert_eq!(
        undone.last(),
        Some(&(Mark::Restored, "new line".to_owned()))
    );
    let tricky = marked("+++ not a header\n-x\n", Mark::Added);
    assert_eq!(tricky[0], (Mark::Added, "++ not a header".to_owned()));

    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    std::fs::create_dir_all(home.join("chips")).unwrap();
    std::fs::write(home.join("chips/craft.md"), "# Craft\nold line\n").unwrap();
    let mut rt = live(on_home(&home, Person::present()));
    rt.state.editor_mut("craft").unwrap().edit.text = "# Craft\nnew line\n".to_owned();
    frame(&mut rt);
    click(&mut rt, "loadout/editor/save");
    let tree = tree_of(&rt);
    assert!(has_name(&tree, "Added: new line"));
    assert!(has_name(&tree, "Removed: old line"));
    click(&mut rt, "chip-sheet/confirm");
    click(&mut rt, "loadout/editor/undo");
    let tree = tree_of(&rt);
    assert!(
        has_name(&tree, "Restored: old line"),
        "the text that comes back"
    );
    assert!(has_name(&tree, "Removed: new line"), "the text that goes");
    assert!(
        !nodes(&tree)
            .iter()
            .any(|n| n["name"].as_str().is_some_and(|s| s.starts_with("Added: "))),
        "no restored line is marked as added"
    );
}

#[test]
fn every_disabled_button_says_why_in_one_sentence() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    std::fs::create_dir_all(home.join("chips")).unwrap();
    std::fs::write(home.join("chips/craft.md"), "# Craft\n").unwrap();
    let mut rt = live(on_home(&home, Person::present()));
    let tree = tree_of(&rt);
    assert_eq!(
        description(&tree, "Save chip").as_deref(),
        Some("Nothing changed")
    );
    assert!(
        description(&tree, "Undo save").is_none(),
        "no record, no Undo save"
    );

    rt.state
        .editor_mut("craft")
        .unwrap()
        .edit
        .text
        .push_str("more\n");
    frame(&mut rt);
    click(&mut rt, "loadout/editor/save");
    click(&mut rt, "chip-sheet/confirm");
    rt.state
        .editor_mut("craft")
        .unwrap()
        .edit
        .text
        .push_str("again\n");
    frame(&mut rt);
    let tree = tree_of(&rt);
    assert_eq!(
        description(&tree, "Undo save").as_deref(),
        Some("Edited since the last save; undo would lose that edit")
    );

    rt.state.editor_mut("craft").unwrap().edit.text = "x".repeat(9_001);
    frame(&mut rt);
    let tree = tree_of(&rt);
    assert_eq!(
        description(&tree, "Save chip").as_deref(),
        Some("Over the cap by 1 B. Cut some text to save.")
    );

    rt.state.editor_mut("craft").unwrap().edit.text = " \n".to_owned();
    frame(&mut rt);
    assert_eq!(
        description(&tree_of(&rt), "Save chip").as_deref(),
        Some("A chip can't be empty.")
    );

    click(&mut rt, "loadout/new");
    rt.state.new_chip.as_mut().unwrap().name.text = "Bad_Name".to_owned();
    frame(&mut rt);
    let why = description(&tree_of(&rt), "Start chip").unwrap();
    assert!(why.starts_with("Lower case letters"), "{why}");

    for button in nodes(&tree_of(&rt)).into_iter().filter(|n| {
        n["role"] == "button"
            && n["states"]
                .as_array()
                .is_some_and(|s| s.iter().any(|v| v == "disabled"))
    }) {
        let said = button["description"].as_str().unwrap_or_default();
        assert!(!said.is_empty(), "a disabled button says why: {button}");
        assert!(said.matches(". ").count() == 0, "one sentence: {said}");
    }
}

#[test]
fn one_mark_per_chip_by_its_state_and_a_default_says_where() {
    use cyber_app::loadout::{default_scopes, default_words};
    let entries = [
        "profile:work=craft".to_owned(),
        "project:~/code/acme/api=craft".to_owned(),
        "project:/Users/x/a/b/c=ops".to_owned(),
        "bogus".to_owned(),
    ];
    assert_eq!(
        default_scopes(&entries, "craft"),
        ["the work profile", "acme/api"]
    );
    assert_eq!(default_scopes(&entries, "ops"), ["b/c"]);
    assert_eq!(
        default_words(&["acme/api".to_owned()]).as_deref(),
        Some("Default for acme/api")
    );
    assert_eq!(default_words(&[]), None);

    use cyber_app::data::Tone;
    use cyber_app::loadout_view::{mark_of, words_of};
    let mut craft = chip("craft", 'C', "Craft", 3_412, ChipState::Fits);
    assert_eq!(mark_of(&craft.state), None);
    assert_eq!(
        words_of(&craft, &craft.state),
        "",
        "a heading that repeats the name is not shown twice"
    );
    craft.defaults = vec!["acme/api".to_owned()];
    assert_eq!(mark_of(&craft.state), None);
    assert_eq!(words_of(&craft, &craft.state), "Default for acme/api");
    let over = chip("architect", 'A', "Architect", 9_001, ChipState::OverCap);
    assert_eq!(mark_of(&over.state), Some(Tone::Bad));
    assert_eq!(
        words_of(&over, &over.state),
        "Over the 9 000-byte cap; sessions get none of it"
    );
    let bad = chip("ci_2", 'C', "CI", 10, ChipState::BadName);
    assert_eq!(mark_of(&bad.state), Some(Tone::Bad));
    assert_eq!(words_of(&bad, &bad.state), "Bad name");
    let unreadable = chip("x", 'X', "", 4, ChipState::Unreadable("not UTF-8 text"));
    assert_eq!(mark_of(&unreadable.state), Some(Tone::Bad));
    assert_eq!(
        words_of(&unreadable, &unreadable.state),
        "Unreadable: not UTF-8 text"
    );
    assert_eq!(mark_of(&ChipState::ChangedOnDisk), Some(Tone::Warn));
    assert_eq!(mark_of(&ChipState::Unsaved), None);
}

fn bounds_of(tree: &Value, key: &str) -> [f64; 4] {
    let n = nodes(tree)
        .into_iter()
        .find(|n| n["key"] == key)
        .unwrap_or_else(|| panic!("no element keyed {key}"));
    let b = n["bounds"].as_array().unwrap();
    [0, 1, 2, 3].map(|i| b[i].as_f64().unwrap())
}

fn overlap(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

#[test]
fn the_toast_sits_above_save_chip_and_undo_save() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    std::fs::create_dir_all(home.join("chips")).unwrap();
    std::fs::write(home.join("chips/craft.md"), "# Craft\nUI work.\n").unwrap();
    let build = cyber_app::spec()
        .scenes
        .iter()
        .find(|(name, _)| *name == "loadout-toast")
        .map(|(_, build)| *build)
        .unwrap();
    let mut state = State {
        home: home.clone(),
        dirs: AgentDirs::default(),
        ..State::default()
    };
    build(&mut state);
    let mut rt = live(state);
    rt.settle_all();
    frame(&mut rt);
    let tree = tree_of(&rt);
    let toast = bounds_of(&tree, "toast/1/live");
    for key in ["loadout/editor/save", "loadout/editor/undo"] {
        if !nodes(&tree).into_iter().any(|n| n["key"] == key) {
            continue;
        }
        let button = bounds_of(&tree, key);
        assert!(!overlap(toast, button), "{key}: {button:?} under {toast:?}");
        assert!(toast[1] + toast[3] <= button[1], "{key} is below the toast");
    }
}

#[test]
fn a_right_click_on_a_chip_offers_its_file_and_a_new_chip() {
    let mut rt = runtime(Some(filled()), true);
    frame(&mut rt);
    let ([x, y, w, h], _) = rt.presented("loadout/socket/craft").expect("the socket");
    rt.secondary_down(x + w / 2.0, y + h / 2.0);
    rt.secondary_up(x + w / 2.0, y + h / 2.0);
    frame(&mut rt);
    let menu = rt.popup_menu().expect("a menu opens");
    let titles: Vec<&str> = menu
        .entries()
        .iter()
        .filter_map(|e| match e {
            rune::PopupEntry::Item(i) => Some(i.title()),
            _ => None,
        })
        .collect();
    assert_eq!(titles, ["Open in Editor", "Show in Finder", "New Chip"]);
    rt.resolve_popup(Some("new")).unwrap();
    frame(&mut rt);
    assert!(rt.state.new_chip.is_some());
}
