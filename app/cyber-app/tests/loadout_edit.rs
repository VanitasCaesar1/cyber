#![allow(clippy::disallowed_methods)]

use std::fs;
use std::path::{Path, PathBuf};

use cyber_app::loadout_edit::{self, Editor, Failure, Person, plan_save, plan_undo};
use cyber_app::shell::Section;
use cyber_app::{State, view};
use cyber_core::chips;
use cyber_core::hooks::AgentDirs;
use rune::{Env, Key, KeyEvent, Mods, Runtime};
use serde_json::Value;

fn home_with(chips: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    fs::create_dir_all(home.join("chips")).unwrap();
    for (name, text) in chips {
        fs::write(home.join("chips").join(format!("{name}.md")), text).unwrap();
    }
    (tmp, home)
}

fn state(home: &Path, person: Person) -> State {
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

fn runtime(s: State) -> Runtime<State> {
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

fn frame(rt: &mut Runtime<State>) {
    rt.state.settle_io();
    rt.invalidate();
    rt.frame(1.0 / 60.0);
}

fn click(rt: &mut Runtime<State>, key: &str) {
    rt.click(key);
    frame(rt);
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

fn tree(rt: &Runtime<State>) -> Value {
    rt.accessibility_json()
}

fn has_name(rt: &Runtime<State>, name: &str) -> bool {
    nodes(&tree(rt)).iter().any(|n| n["name"] == name)
}

fn name_starting(rt: &Runtime<State>, prefix: &str) -> Option<String> {
    nodes(&tree(rt))
        .iter()
        .filter_map(|n| n["name"].as_str())
        .find(|n| n.starts_with(prefix))
        .map(str::to_owned)
}

fn is_disabled(rt: &Runtime<State>, name: &str) -> bool {
    nodes(&tree(rt)).iter().any(|n| {
        n["name"] == name
            && n["states"]
                .as_array()
                .is_some_and(|s| s.iter().any(|v| v == "disabled"))
    })
}

fn is_focused(rt: &Runtime<State>, name: &str) -> bool {
    nodes(&tree(rt)).iter().any(|n| {
        n["name"] == name
            && n["states"]
                .as_array()
                .is_some_and(|s| s.iter().any(|v| v == "focused"))
    })
}

fn press(rt: &mut Runtime<State>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    frame(rt);
}

fn command(rt: &mut Runtime<State>, c: char) {
    rt.key(KeyEvent {
        key: Key::Command(c),
        mods: Mods {
            cmd: true,
            ..Mods::default()
        },
    });
    frame(rt);
}

fn on_disk(home: &Path, name: &str) -> String {
    fs::read_to_string(home.join("chips").join(format!("{name}.md"))).unwrap()
}

fn type_at_end(rt: &mut Runtime<State>, name: &str, more: &str) {
    rt.state.editor_mut(name).unwrap().edit.text.push_str(more);
    frame(rt);
}

fn log_lines(home: &Path) -> Vec<Value> {
    let Ok(dir) = fs::read_dir(home.join("logs")) else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    for entry in dir.flatten() {
        if entry.file_name().to_string_lossy().starts_with("person-") {
            for line in fs::read_to_string(entry.path()).unwrap().lines() {
                lines.push(serde_json::from_str(line).unwrap());
            }
        }
    }
    lines
}

const CRAFT: &str = "# Craft\nUI work: native feel.\n";

#[test]
fn the_chip_on_show_opens_in_an_editor_that_holds_its_text() {
    let (_t, home) = home_with(&[("craft", CRAFT), ("ops", "# Ops\n")]);
    let mut rt = runtime(state(&home, Person::present()));
    assert!(
        rt.find("loadout/editor/input").is_some(),
        "the text input is there"
    );
    let ed = rt.state.editor("craft").unwrap();
    assert_eq!(ed.edit.text, CRAFT);
    assert!(!ed.dirty());
    assert!(has_name(&rt, "Cap: 30 / 9 000 B"));
    assert!(is_disabled(&rt, "Save chip"));
    assert!(has_name(&rt, "craft: 30 / 9 000 B, Fits"));
    click(&mut rt, "loadout/socket/ops");
    assert!(
        rt.state.editor("ops").is_some(),
        "each chip opens its own editor"
    );
    assert!(has_name(&rt, "Cap: 6 / 9 000 B"));
}

#[test]
fn typing_changes_the_texts_own_size_but_the_socket_judges_the_file() {
    let (_t, home) = home_with(&[("craft", CRAFT)]);
    let mut rt = runtime(state(&home, Person::present()));
    rt.click("loadout/editor/input");
    rt.paste("Keep sheets short.\n");
    frame(&mut rt);
    let ed = rt.state.editor("craft").unwrap();
    assert!(
        ed.edit.text.contains("Keep sheets short."),
        "{:?}",
        ed.edit.text
    );
    assert!(ed.dirty());
    let size = ed.size();
    assert_eq!(size, 30 + 19);
    assert!(
        has_name(&rt, "Cap: 49 / 9 000 B"),
        "{:?}",
        name_starting(&rt, "Cap")
    );
    assert!(has_name(&rt, "craft: 30 / 9 000 B, Unsaved"));
    assert!(
        !is_disabled(&rt, "Save chip"),
        "a changed, fitting text can be saved"
    );
    assert_eq!(on_disk(&home, "craft"), CRAFT, "typing writes nothing");
}

#[test]
fn revert_goes_back_to_the_file_and_asks_nothing() {
    let (_t, home) = home_with(&[("craft", CRAFT)]);
    let mut rt = runtime(state(&home, Person::present()));
    type_at_end(&mut rt, "craft", "more\n");
    assert!(rt.state.editor("craft").unwrap().dirty());
    click(&mut rt, "loadout/editor/revert");
    assert!(rt.state.confirm.is_none(), "no sheet");
    assert_eq!(rt.state.editor("craft").unwrap().edit.text, CRAFT);
    assert!(!rt.state.editor("craft").unwrap().dirty());
}

#[test]
fn the_editor_keeps_the_systems_own_text_undo() {
    let (_t, home) = home_with(&[("craft", CRAFT)]);
    let mut rt = runtime(state(&home, Person::present()));
    rt.click("loadout/editor/input");
    rt.paste("abc");
    frame(&mut rt);
    assert!(rt.state.editor("craft").unwrap().edit.text.contains("abc"));
    command(&mut rt, 'z');
    assert!(
        !rt.state.editor("craft").unwrap().edit.text.contains("abc"),
        "⌘Z inside the field is the field's own undo"
    );
}

#[test]
fn save_opens_a_sheet_that_shows_the_change_and_only_its_confirm_button_writes() {
    let (_t, home) = home_with(&[("craft", CRAFT)]);
    let mut rt = runtime(state(&home, Person::present()));
    type_at_end(&mut rt, "craft", "Sheets leave in 150 ms.\n");
    click(&mut rt, "loadout/editor/save");
    assert!(rt.state.confirm.is_some(), "Save opens the sheet");
    assert_eq!(
        on_disk(&home, "craft"),
        CRAFT,
        "opening the sheet writes nothing"
    );
    assert!(has_name(&rt, "Save chip") && has_name(&rt, "Cancel"));
    let sentence = match &rt.state.confirm.as_ref().unwrap().sheet {
        loadout_edit::Sheet::Save(p) => p.sentence.clone(),
        _ => panic!("a save sheet"),
    };
    assert_eq!(
        sentence,
        "craft goes from 30 to 54 bytes of 9 000, 1 line changed."
    );
    assert!(is_focused(&rt, "Cancel"), "the sheet focuses Cancel");
    press(&mut rt, Key::Enter);
    assert_eq!(on_disk(&home, "craft"), CRAFT, "Return did not write");
    assert!(
        rt.state.confirm.is_none(),
        "Return pressed Cancel, which closes the sheet"
    );
    click(&mut rt, "loadout/editor/save");
    click(&mut rt, "chip-sheet/confirm");
    assert!(rt.state.confirm.is_none());
    assert_eq!(
        on_disk(&home, "craft"),
        format!("{CRAFT}Sheets leave in 150 ms.\n")
    );
    assert!(has_name(&rt, "Saved craft"));
    assert!(has_name(&rt, "Undo"), "the toast offers Undo");
    assert!(!rt.state.editor("craft").unwrap().dirty());
    assert!(!is_disabled(&rt, "Undo save"));
    assert!(
        chips::undo_record(&home, "craft")
            .unwrap()
            .unwrap()
            .undoable
    );
    let log = log_lines(&home);
    assert_eq!(log.len(), 1, "{log:?}");
    assert_eq!(log[0]["action"], "chip-write");
    assert_eq!(log[0]["via"], "app");
    assert_eq!(log[0]["target"], "craft");
}

#[test]
fn command_s_opens_the_save_sheet_only_with_something_to_save() {
    let (_t, home) = home_with(&[("craft", CRAFT)]);
    let mut rt = runtime(state(&home, Person::present()));
    command(&mut rt, 's');
    assert!(
        rt.state.confirm.is_none(),
        "nothing changed, nothing to save"
    );
    type_at_end(&mut rt, "craft", "more\n");
    command(&mut rt, 's');
    assert!(rt.state.confirm.is_some());
    press(&mut rt, Key::Escape);
    assert!(rt.state.confirm.is_none(), "Esc closes the sheet");
    assert_eq!(on_disk(&home, "craft"), CRAFT);
}

#[test]
fn the_sheet_shows_hidden_characters_escaped_never_raw() {
    let (_t, home) = home_with(&[("craft", "# Craft\nred \u{1b}[31m text\n")]);
    let mut rt = runtime(state(&home, Person::present()));
    rt.state.editor_mut("craft").unwrap().edit.text = "# Craft\nplain text\n".to_owned();
    frame(&mut rt);
    let plan = plan_save(rt.state.editor("craft").unwrap()).unwrap();
    assert!(plan.diff.contains("\\u{1b}"), "{}", plan.diff);
    assert!(!plan.diff.contains('\u{1b}'));
    assert_eq!(
        plan.cannot_undo,
        Some("the chip on disk has a control or direction character")
    );
    assert!(plan.sentence.contains("this save can't be undone, because"));
}

#[test]
fn escape_cancels_the_new_chip_wherever_focus_is() {
    let (_t, home) = home_with(&[("craft", CRAFT)]);
    let mut rt = runtime(state(&home, Person::present()));
    click(&mut rt, "loadout/new");
    frame(&mut rt);
    assert!(rt.state.new_chip.is_some());
    assert_eq!(
        rt.presented_focus_key(),
        Some("loadout/new/name"),
        "the name field takes focus as the form opens"
    );
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    frame(&mut rt);
    assert!(rt.state.new_chip.is_none(), "Escape leaves the form");
    click(&mut rt, "loadout/new");
    click(&mut rt, "loadout/new/name");
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    frame(&mut rt);
    assert!(
        rt.state.new_chip.is_none(),
        "and from inside the name field"
    );
}

#[test]
fn a_new_chip_is_named_checked_as_typed_and_written_only_on_save() {
    let (_t, home) = home_with(&[("craft", CRAFT)]);
    let mut rt = runtime(state(&home, Person::present()));
    click(&mut rt, "loadout/new");
    assert!(rt.state.new_chip.is_some());
    rt.state.new_chip.as_mut().unwrap().name.text = "Bad_Name".to_owned();
    frame(&mut rt);
    assert!(has_name(&rt, "Start chip"));
    assert!(is_disabled(&rt, "Start chip"));
    rt.state.new_chip.as_mut().unwrap().name.text = "craft".to_owned();
    frame(&mut rt);
    assert!(is_disabled(&rt, "Start chip"));
    rt.state.new_chip.as_mut().unwrap().name.text = "ci".to_owned();
    frame(&mut rt);
    click(&mut rt, "loadout/new/start");
    assert!(rt.state.new_chip.is_none());
    assert!(
        !home.join("chips/ci.md").exists(),
        "starting a chip writes nothing"
    );
    assert!(
        has_name(&rt, "ci: 0 / 9 000 B, Unsaved"),
        "a socket for the new chip"
    );
    type_at_end(&mut rt, "ci", "# CI\nRun the checks.\n");
    click(&mut rt, "loadout/editor/save");
    let plan = match &rt.state.confirm.as_ref().unwrap().sheet {
        loadout_edit::Sheet::Save(p) => p.clone(),
        _ => panic!(),
    };
    assert_eq!(plan.sentence, "ci is a new chip of 21 bytes of 9 000.");
    assert!(
        plan.notes.iter().any(|n| n.contains("chip menu")),
        "the sheet says the agent can't ask for it yet: {:?}",
        plan.notes
    );
    click(&mut rt, "chip-sheet/confirm");
    assert_eq!(on_disk(&home, "ci"), "# CI\nRun the checks.\n");
    assert!(has_name(&rt, "ci: 21 / 9 000 B, Fits"));
}

#[test]
fn undoing_a_new_chip_deletes_it() {
    let (_t, home) = home_with(&[("craft", CRAFT)]);
    let mut rt = runtime(state(&home, Person::present()));
    click(&mut rt, "loadout/new");
    rt.state.new_chip.as_mut().unwrap().name.text = "ci".to_owned();
    click(&mut rt, "loadout/new/start");
    type_at_end(&mut rt, "ci", "# CI\n");
    click(&mut rt, "loadout/editor/save");
    click(&mut rt, "chip-sheet/confirm");
    assert!(home.join("chips/ci.md").exists());
    click(&mut rt, "loadout/editor/undo");
    let (deletes, sentence) = match &rt.state.confirm.as_ref().unwrap().sheet {
        loadout_edit::Sheet::Undo(p) => (p.deletes, p.sentence.clone()),
        _ => panic!("an undo sheet"),
    };
    assert!(deletes);
    assert!(
        sentence.starts_with("Your save on ") && sentence.contains("deletes the chip"),
        "{sentence}"
    );
    assert!(has_name(&rt, "Delete chip"));
    click(&mut rt, "chip-sheet/confirm");
    assert!(
        !home.join("chips/ci.md").exists(),
        "the undo deleted the chip"
    );
    assert!(chips::undo_record(&home, "ci").unwrap().is_none());
    assert!(has_name(&rt, "Undid the save of ci"));
    let log = log_lines(&home);
    assert_eq!(log.iter().filter(|l| l["action"] == "chip-undo").count(), 1);
    assert!(log.iter().all(|l| l["via"] == "app"));
}

#[test]
fn undo_puts_the_chip_back_and_is_offered_only_while_the_record_can_be_undone() {
    let (_t, home) = home_with(&[("craft", CRAFT)]);
    let mut rt = runtime(state(&home, Person::present()));
    assert!(!has_name(&rt, "Undo save"), "no save yet, nothing to undo");
    type_at_end(&mut rt, "craft", "more\n");
    click(&mut rt, "loadout/editor/save");
    click(&mut rt, "chip-sheet/confirm");
    assert!(!is_disabled(&rt, "Undo save"));
    fs::write(home.join("chips/craft.md"), "# Craft\nedited elsewhere\n").unwrap();
    rt.state.reload_loadout_now();
    frame(&mut rt);
    assert!(
        !has_name(&rt, "Undo save"),
        "undoable is false after a later edit"
    );
    let (_t2, home2) = home_with(&[("craft", CRAFT)]);
    let mut rt2 = runtime(state(&home2, Person::present()));
    type_at_end(&mut rt2, "craft", "more\n");
    click(&mut rt2, "loadout/editor/save");
    click(&mut rt2, "chip-sheet/confirm");
    click(&mut rt2, "loadout/editor/undo");
    let plan = plan_undo(&home2, "craft").unwrap();
    assert!(
        plan.sentence
            .starts_with("craft goes back to what it was before your save on ")
    );
    assert!(plan.diff.contains("-more"), "{}", plan.diff);
    click(&mut rt2, "chip-sheet/confirm");
    assert_eq!(on_disk(&home2, "craft"), CRAFT);
    assert!(!has_name(&rt2, "Undo save"), "one level, no redo");
}

#[test]
fn an_undo_record_replaced_while_the_sheet_was_open_is_refused() {
    let (_t, home) = home_with(&[("craft", CRAFT)]);
    let mut rt = runtime(state(&home, Person::present()));
    type_at_end(&mut rt, "craft", "more\n");
    click(&mut rt, "loadout/editor/save");
    click(&mut rt, "chip-sheet/confirm");
    click(&mut rt, "loadout/editor/undo");
    assert!(rt.state.confirm.is_some());
    let record = home.join("chips-undo/craft.json");
    let mut json: Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
    json["at"] = "2026-12-10T15:00:00Z".into();
    fs::write(&record, serde_json::to_vec(&json).unwrap()).unwrap();
    click(&mut rt, "chip-sheet/confirm");
    assert!(
        on_disk(&home, "craft").ends_with("more\n"),
        "the undo was refused: the chip is as the save left it"
    );
    let c = rt.state.confirm.as_ref().expect("the sheet says so");
    assert!(c.refused);
    assert!(
        c.problem
            .as_deref()
            .unwrap()
            .contains("changed since you were asked")
    );
    assert!(
        has_name(&rt, "Close") && !has_name(&rt, "Delete chip") && !has_name(&rt, "Put back chip")
    );
}

#[test]
fn a_chip_over_the_cap_opens_for_editing_with_save_off_and_a_save_that_fits_cannot_be_undone() {
    let long: String = "x\n".repeat(4_560);
    let (_t, home) = home_with(&[("architect", &long)]);
    let mut rt = runtime(state(&home, Person::present()));
    let ed = rt.state.editor("architect").unwrap();
    assert!(ed.is_edit(), "read_for_edit reads up to 64 KiB");
    assert_eq!(ed.size(), 9_120);
    assert!(has_name(&rt, "Cap: 9 120 / 9 000 B, over"));
    assert!(has_name(&rt, "architect: 9 120 / 9 000 B, Over the cap"));
    type_at_end(&mut rt, "architect", "y\n");
    assert!(is_disabled(&rt, "Save chip"));
    let why = rt
        .state
        .editor("architect")
        .unwrap()
        .verdict()
        .why()
        .unwrap();
    assert_eq!(why, "Over the cap by 122 B. Cut some text to save.");
    assert!(
        plan_save(rt.state.editor("architect").unwrap()).is_err(),
        "never reaches the sheet"
    );
    rt.state.editor_mut("architect").unwrap().edit.text = "x\n".repeat(4_365);
    frame(&mut rt);
    assert!(!is_disabled(&rt, "Save chip"));
    click(&mut rt, "loadout/editor/save");
    let plan = match &rt.state.confirm.as_ref().unwrap().sheet {
        loadout_edit::Sheet::Save(p) => p.clone(),
        _ => panic!(),
    };
    assert_eq!(
        plan.sentence,
        "architect goes from 9 120 to 8 730 bytes of 9 000, 195 lines changed, and this save can't be undone, because the chip on disk is over the cap."
    );
    assert_eq!(plan.cannot_undo, Some("the chip on disk is over the cap"));
    click(&mut rt, "chip-sheet/confirm");
    assert_eq!(on_disk(&home, "architect").len(), 8_730);
    assert!(!has_name(&rt, "Undo"), "no Undo in the toast");
    assert!(!has_name(&rt, "Undo save"));
    assert!(chips::undo_record(&home, "architect").unwrap().is_none());
    assert!(has_name(&rt, "architect: 8 730 / 9 000 B, Fits"));
    assert!(has_name(
        &rt,
        "Saved architect. It can't be undone: the chip on disk is over the cap."
    ));
}

#[test]
fn a_chip_too_large_to_edit_shows_the_read_only_view_with_open_in_editor() {
    let big = "x".repeat(70_000);
    let (_t, home) = home_with(&[("huge", &big)]);
    let rt = runtime(state(&home, Person::present()));
    let ed = rt.state.editor("huge").unwrap();
    assert!(!ed.is_edit());
    assert!(rt.find("loadout/editor/input").is_none(), "no text input");
    assert!(has_name(&rt, "Open in editor"));
    assert!(!has_name(&rt, "Save"), "the Loadout writes nothing for it");
    let note = name_starting(&rt, "huge is 70 000 bytes, too large to edit here");
    assert!(note.is_some() || rt.find("loadout/readonly").is_some());
}

fn toast_titles(rt: &Runtime<State>) -> Vec<String> {
    rt.state
        .toasts
        .visible()
        .iter()
        .map(|e| e.options.title.clone())
        .collect()
}

#[test]
fn command_s_on_a_chip_changed_on_disk_says_why_and_opens_nothing() {
    let (_t, home) = home_with(&[("craft", CRAFT)]);
    let mut rt = runtime(state(&home, Person::present()));
    type_at_end(&mut rt, "craft", "mine\n");
    fs::write(home.join("chips/craft.md"), "# Craft\nsomeone else\n").unwrap();
    rt.state.reload_loadout_now();
    frame(&mut rt);
    command(&mut rt, 's');
    assert!(rt.state.confirm.is_none());
    assert!(
        toast_titles(&rt).contains(&"Can't save this chip".to_owned()),
        "{:?}",
        toast_titles(&rt)
    );
}

#[test]
fn command_s_in_an_app_an_agent_started_says_changes_are_off() {
    let (_t, home) = home_with(&[("craft", CRAFT)]);
    let agent = Person {
        agent: Some(("CLAUDECODE", "Claude Code")),
        headless: false,
    };
    let mut rt = runtime(state(&home, agent));
    command(&mut rt, 's');
    assert!(rt.state.confirm.is_none());
    assert!(!toast_titles(&rt).is_empty(), "the refusal is shown");
}

#[test]
fn a_new_chip_with_chips_off_asks_to_turn_them_on_first() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let mut rt = runtime(state(&home, Person::present()));
    assert!(!rt.state.home_data().unwrap().loadout().unwrap().on);
    press(&mut rt, Key::Text("n".into()));
    assert!(
        rt.state.new_chip.is_none(),
        "no name field that the next read wipes"
    );
    assert!(matches!(
        rt.state.confirm.as_ref().map(|c| &c.sheet),
        Some(cyber_app::loadout_edit::Sheet::TurnOn(_))
    ));
}

#[test]
fn a_file_changed_under_unsaved_text_is_flagged_and_never_merged() {
    let (_t, home) = home_with(&[("craft", CRAFT)]);
    let mut rt = runtime(state(&home, Person::present()));
    type_at_end(&mut rt, "craft", "mine\n");
    fs::write(home.join("chips/craft.md"), "# Craft\nsomeone else\n").unwrap();
    rt.state.reload_loadout_now();
    frame(&mut rt);
    let ed = rt.state.editor("craft").unwrap();
    assert!(ed.changed_on_disk);
    assert!(ed.edit.text.ends_with("mine\n"), "the person's text stays");
    assert!(has_name(&rt, "craft: 21 / 9 000 B, Changed on disk"));
    assert!(
        is_disabled(&rt, "Save chip"),
        "Save is refused until the person reloads"
    );
    assert!(has_name(&rt, "Reload") && has_name(&rt, "Copy my text"));
    click(&mut rt, "loadout/editor/reload");
    assert_eq!(
        rt.state.editor("craft").unwrap().edit.text,
        "# Craft\nsomeone else\n"
    );
    assert!(!rt.state.editor("craft").unwrap().changed_on_disk);
}

#[test]
fn a_clean_editor_reloads_when_the_file_changes_elsewhere() {
    let (_t, home) = home_with(&[("craft", CRAFT)]);
    let mut rt = runtime(state(&home, Person::present()));
    fs::write(home.join("chips/craft.md"), "# Craft\nnew words\n").unwrap();
    rt.state.reload_loadout_now();
    assert_eq!(
        rt.state.editor("craft").unwrap().edit.text,
        "# Craft\nnew words\n"
    );
}

#[test]
fn a_file_changed_after_the_sheet_opened_is_refused_not_overwritten() {
    let (_t, home) = home_with(&[("craft", CRAFT)]);
    let mut rt = runtime(state(&home, Person::present()));
    type_at_end(&mut rt, "craft", "mine\n");
    click(&mut rt, "loadout/editor/save");
    fs::write(home.join("chips/craft.md"), "# Craft\nsomeone else\n").unwrap();
    click(&mut rt, "chip-sheet/confirm");
    assert_eq!(
        on_disk(&home, "craft"),
        "# Craft\nsomeone else\n",
        "the write passed the bytes the editor opened, so it was refused"
    );
    assert!(rt.state.confirm.is_none(), "the sheet closes");
    let ed = rt.state.editor("craft").unwrap();
    assert!(ed.changed_on_disk);
    assert!(
        ed.edit.text.ends_with("mine\n"),
        "the person's text is kept"
    );
    assert!(log_lines(&home).is_empty(), "a refusal writes no line");
}

#[test]
fn under_an_agent_marker_or_headless_no_person_only_action_is_enabled() {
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
        let (_t, home) = home_with(&[("craft", CRAFT)]);
        let mut rt = runtime(state(&home, person));
        type_at_end(&mut rt, "craft", "more\n");
        assert!(is_disabled(&rt, "Save chip"), "{person:?}");
        let why = rt.state.editor("craft").unwrap();
        assert!(why.dirty());
        command(&mut rt, 's');
        click(&mut rt, "loadout/editor/save");
        assert!(rt.state.confirm.is_none(), "no sheet opens: {person:?}");
        assert_eq!(on_disk(&home, "craft"), CRAFT);
        let said = name_starting(&rt, "Saving ");
        assert!(
            said.is_some() || rt.find("loadout/editor/why").is_some(),
            "{person:?}"
        );
        let plan = plan_save(rt.state.editor("craft").unwrap()).unwrap();
        let refused = loadout_edit::confirm_save(&home, &plan, &person).unwrap_err();
        assert!(matches!(refused, Failure::Refused(_)), "{refused:?}");
        assert_eq!(
            on_disk(&home, "craft"),
            CRAFT,
            "nothing written: {person:?}"
        );
        assert!(log_lines(&home).is_empty());
    }
}

#[test]
fn an_undo_is_refused_the_same_way() {
    let (_t, home) = home_with(&[("craft", CRAFT)]);
    let mut rt = runtime(state(&home, Person::present()));
    type_at_end(&mut rt, "craft", "more\n");
    click(&mut rt, "loadout/editor/save");
    click(&mut rt, "chip-sheet/confirm");
    let plan = plan_undo(&home, "craft").unwrap();
    let agent = Person {
        agent: Some(("CODEX_THREAD_ID", "Codex")),
        headless: false,
    };
    let refused = loadout_edit::confirm_undo(&home, &plan, &agent).unwrap_err();
    assert!(matches!(refused, Failure::Refused(_)));
    assert!(
        on_disk(&home, "craft").ends_with("more\n"),
        "nothing undone"
    );
    let mut agent_rt = runtime(state(&home, agent));
    frame(&mut agent_rt);
    assert!(is_disabled(&agent_rt, "Undo save"));
}

#[test]
fn with_no_chips_folder_nothing_is_written_and_no_folder_is_made() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let rt = runtime(state(&home, Person::present()));
    assert!(rt.state.editors.is_empty());
    assert!(
        rt.find("loadout/new").is_none(),
        "no board, no New chip socket"
    );
    let mut editor = Editor::new_chip("ci");
    editor.edit.text = "# CI\n".to_owned();
    let plan = plan_save(&editor).unwrap();
    let refused = loadout_edit::confirm_save(&home, &plan, &Person::present()).unwrap_err();
    assert!(
        matches!(refused, Failure::Write(chips::WriteError::Off(_))),
        "{refused:?}"
    );
    assert!(
        !home.join("chips").exists(),
        "a write never creates the folder"
    );
}

#[test]
fn a_text_over_the_cap_never_reaches_the_write() {
    let mut editor = Editor::new_chip("ci");
    editor.edit.text = "x".repeat(9_001);
    assert_eq!(
        plan_save(&editor).unwrap_err(),
        "Over the cap by 1 B. Cut some text to save."
    );
    editor.edit.text = " \n".to_owned();
    assert_eq!(plan_save(&editor).unwrap_err(), "A chip can't be empty.");
    editor.edit.text = "a\u{1b}b".to_owned();
    assert!(plan_save(&editor).unwrap_err().contains("U+001B"));
    editor.edit.text = "x".repeat(9_000);
    assert!(plan_save(&editor).is_ok(), "exactly the cap fits");
}

#[test]
fn every_chip_shown_has_its_letter_glyph_and_an_accessible_name() {
    let (_t, home) = home_with(&[("craft", CRAFT), ("architect", "# A\n"), ("ops", "# O\n")]);
    let rt = runtime(state(&home, Person::present()));
    for name in ["craft", "architect", "ops"] {
        assert!(
            name_starting(&rt, &format!("{name}: ")).is_some(),
            "the socket is named {name}"
        );
        assert!(
            rt.find(&format!("mark/{name}")).is_some(),
            "the mark is drawn"
        );
    }
    for n in nodes(&tree(&rt)) {
        if let Some(name) = n["name"].as_str().filter(|n| n.starts_with("Cap: ")) {
            assert!(name.contains(" / 9 000 B"), "{name}");
        }
    }
}

#[test]
fn the_app_writes_only_through_the_two_chip_functions() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut writers = Vec::new();
    for entry in fs::read_dir(&src).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "rs") {
            let text = fs::read_to_string(&path).unwrap();
            for call in ["chips::write(", "chips::undo("] {
                for _ in 0..text.matches(call).count() {
                    writers.push((
                        path.file_name().unwrap().to_string_lossy().into_owned(),
                        call,
                    ));
                }
            }
        }
    }
    writers.sort();
    assert_eq!(
        writers,
        [
            ("loadout_edit.rs".to_owned(), "chips::undo("),
            ("loadout_edit.rs".to_owned(), "chips::write(")
        ]
    );
}

#[test]
fn n_starts_a_new_chip_from_the_board_and_return_never_presses_the_confirm_button() {
    let (_t, home) = home_with(&[("craft", CRAFT)]);
    let mut rt = runtime(state(&home, Person::present()));
    press(&mut rt, Key::Text("n".to_owned()));
    assert!(rt.state.new_chip.is_some(), "N makes a new chip");
    click(&mut rt, "loadout/new/cancel");
    assert!(rt.state.new_chip.is_none());
    type_at_end(&mut rt, "craft", "more\n");
    click(&mut rt, "loadout/editor/save");
    assert!(is_focused(&rt, "Cancel"));
    press(&mut rt, Key::Tab);
    press(&mut rt, Key::Enter);
    assert_eq!(
        on_disk(&home, "craft"),
        CRAFT,
        "Return on the confirm button wrote nothing"
    );
}

fn read_of(home: &Path, name: &str) -> loadout_edit::EditorRead {
    loadout_edit::read_editor(home, name)
}

#[test]
fn applying_a_read_replaces_a_clean_editors_text_and_flags_a_dirty_one() {
    let (_t, home) = home_with(&[("craft", CRAFT)]);
    let mut clean = Editor::open(&home, "craft");
    let mut dirty = Editor::open(&home, "craft");
    dirty.edit.text.push_str("mine\n");
    fs::write(home.join("chips/craft.md"), "# Craft\nelsewhere\n").unwrap();
    let read = read_of(&home, "craft");

    clean.apply_read(read.clone());
    assert_eq!(clean.edit.text, "# Craft\nelsewhere\n");
    assert!(!clean.changed_on_disk);

    dirty.apply_read(read);
    assert!(
        dirty.changed_on_disk,
        "unsaved text is flagged, never merged"
    );
    assert!(dirty.edit.text.ends_with("mine\n"));
}

#[test]
fn picking_a_chip_opens_its_editor_when_the_background_read_lands() {
    let (_t, home) = home_with(&[("craft", CRAFT), ("ops", "# Ops\n")]);
    let mut s = state(&home, Person::present());
    s.select_chip("ops");
    assert!(s.editor("ops").is_none(), "nothing is read on this thread");
    s.settle_io();
    assert_eq!(s.editor("ops").unwrap().edit.text, "# Ops\n");
}

#[test]
fn a_reload_keeps_the_old_board_until_the_new_one_lands() {
    let (_t, home) = home_with(&[("craft", CRAFT)]);
    let mut s = state(&home, Person::present());
    fs::write(home.join("chips/ops.md"), "# Ops\n").unwrap();
    s.reload_loadout();
    assert_eq!(s.board().len(), 1, "the board still shows what it had");
    s.settle_io();
    assert_eq!(s.board().len(), 2);
}

#[test]
fn a_read_that_started_before_a_write_does_not_undo_the_write_in_the_editor() {
    let (_t, home) = home_with(&[("craft", CRAFT)]);
    let mut s = state(&home, Person::present());
    let stale = vec![read_of(&home, "craft")];
    let before = s.writes;
    s.reload_loadout();
    s.settle_io();
    fs::write(home.join("chips/craft.md"), "# Craft\nsaved\n").unwrap();
    s.reload_loadout_now();
    let saved = s.editor("craft").unwrap().edit.text.clone();
    s.sync_editors_with(stale, before);
    assert_eq!(s.editor("craft").unwrap().edit.text, saved);
}
