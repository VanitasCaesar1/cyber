//! The Loadout's editor and its writes, headless, over a scratch home: typing shows the text's
//! own size, Save opens the sheet and only the confirm button writes, Undo and an undone new
//! chip, a chip over the cap, a file changed under unsaved text, and the refusals (an agent's
//! marker, no window, no chips folder).

// A test builds a temporary home and reads back what the app wrote, which writes.
#![allow(clippy::disallowed_methods)]

use std::fs;
use std::path::{Path, PathBuf};

use hippo_app::loadout_edit::{self, Editor, Failure, Person, plan_save, plan_undo};
use hippo_app::shell::Section;
use hippo_app::{State, view};
use hippo_core::chips;
use hippo_core::hooks::AgentDirs;
use rune::{Env, Key, KeyEvent, Mods, Runtime};
use serde_json::Value;

/// A hippo home with a chips folder holding `chips`, as (name, text).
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
    let data = hippo_app::data::load(home, &dirs, time::macros::datetime!(2026-12-10 12:00 UTC));
    let mut s = State {
        section: Section::Loadout,
        data: Some(data),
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
    rt.on_key = hippo_app::spec().on_key;
    rt.frame(0.0);
    rt
}

/// One frame, rebuilding the view first: a test changes the state directly as well as by clicks.
fn frame(rt: &mut Runtime<State>) {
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

// ------------------------------------------------------------------ the editor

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
    // Save is there and says why it is off: there is nothing to save yet.
    assert!(is_disabled(&rt, "Save"));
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
    // The editor's fraction moves as the person types; the socket still says what is on disk.
    assert!(
        has_name(&rt, "Cap: 49 / 9 000 B"),
        "{:?}",
        name_starting(&rt, "Cap")
    );
    assert!(has_name(&rt, "craft: 30 / 9 000 B, Unsaved"));
    assert!(
        !is_disabled(&rt, "Save"),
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

// ------------------------------------------------------------------ saving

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
    let lead = name_starting(&rt, "Write chip craft:").unwrap_or_default();
    assert!(
        has_name(&rt, "Write chip") && has_name(&rt, "Not now"),
        "{lead}"
    );
    // The sheet's summary, as the CLI prints it.
    let summary = match &rt.state.confirm.as_ref().unwrap().sheet {
        loadout_edit::Sheet::Save(p) => p.summary.clone(),
        _ => panic!("a save sheet"),
    };
    assert_eq!(
        summary,
        "Write chip craft: 30 → 54 bytes of 9 000, 1 line changed"
    );
    // Return and Space press Not now, never the button that writes.
    assert!(is_focused(&rt, "Not now"), "the sheet focuses Not now");
    press(&mut rt, Key::Enter);
    assert_eq!(on_disk(&home, "craft"), CRAFT, "Return did not write");
    assert!(
        rt.state.confirm.is_none(),
        "Return pressed Not now, which closes the sheet"
    );
    // Open it again and confirm with a click.
    click(&mut rt, "loadout/editor/save");
    click(&mut rt, "chip-sheet/confirm");
    assert!(rt.state.confirm.is_none());
    assert_eq!(
        on_disk(&home, "craft"),
        format!("{CRAFT}Sheets leave in 150 ms.\n")
    );
    // A toast with Undo, the editor clean, the record there.
    assert!(has_name(
        &rt,
        "Saved craft. Same as `hippo chip write craft --from <file>`."
    ));
    assert!(has_name(&rt, "Undo"), "the toast offers Undo");
    assert!(!rt.state.editor("craft").unwrap().dirty());
    assert!(has_name(&rt, "Undo last save"));
    assert!(
        chips::undo_record(&home, "craft")
            .unwrap()
            .unwrap()
            .undoable
    );
    // The write log says the app made it.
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
    // Another editor left an escape in the chip on disk; the diff shows it as \u{1b}.
    let (_t, home) = home_with(&[("craft", "# Craft\nred \u{1b}[31m text\n")]);
    let mut rt = runtime(state(&home, Person::present()));
    rt.state.editor_mut("craft").unwrap().edit.text = "# Craft\nplain text\n".to_owned();
    frame(&mut rt);
    let plan = plan_save(rt.state.editor("craft").unwrap()).unwrap();
    assert!(plan.diff.contains("\\u{1b}"), "{}", plan.diff);
    assert!(!plan.diff.contains('\u{1b}'));
    // The save can't be undone, and the sheet says so.
    assert!(
        plan.notes
            .iter()
            .any(|n| n.starts_with("This save can't be undone:")),
        "{:?}",
        plan.notes
    );
}

#[test]
fn a_new_chip_is_named_checked_as_typed_and_written_only_on_save() {
    let (_t, home) = home_with(&[("craft", CRAFT)]);
    let mut rt = runtime(state(&home, Person::present()));
    click(&mut rt, "loadout/new");
    assert!(rt.state.new_chip.is_some());
    // A bad name is said so, and Start is off.
    rt.state.new_chip.as_mut().unwrap().name.text = "Bad_Name".to_owned();
    frame(&mut rt);
    assert!(has_name(&rt, "Start chip"));
    assert!(is_disabled(&rt, "Start chip"));
    // A name that exists is refused too.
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
    assert_eq!(plan.summary, "New chip ci: 21 bytes of 9 000");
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
    let (deletes, question) = match &rt.state.confirm.as_ref().unwrap().sheet {
        loadout_edit::Sheet::Undo(p) => (p.deletes, p.question.clone()),
        _ => panic!("an undo sheet"),
    };
    assert!(deletes);
    assert!(
        question.starts_with("Delete chip ci, which you created on "),
        "{question}"
    );
    assert!(has_name(&rt, "Delete chip"), "the button says what it does");
    click(&mut rt, "chip-sheet/confirm");
    assert!(
        !home.join("chips/ci.md").exists(),
        "the undo deleted the chip"
    );
    assert!(chips::undo_record(&home, "ci").unwrap().is_none());
    assert!(has_name(&rt, "Undone. Same as `hippo chip undo ci`."));
    let log = log_lines(&home);
    assert_eq!(log.iter().filter(|l| l["action"] == "chip-undo").count(), 1);
    assert!(log.iter().all(|l| l["via"] == "app"));
}

#[test]
fn undo_puts_the_chip_back_and_is_offered_only_while_the_record_can_be_undone() {
    let (_t, home) = home_with(&[("craft", CRAFT)]);
    let mut rt = runtime(state(&home, Person::present()));
    assert!(
        !has_name(&rt, "Undo last save"),
        "no save yet, nothing to undo"
    );
    type_at_end(&mut rt, "craft", "more\n");
    click(&mut rt, "loadout/editor/save");
    click(&mut rt, "chip-sheet/confirm");
    assert!(has_name(&rt, "Undo last save"));
    // Another editor changes the chip: the record no longer matches, so Undo goes.
    fs::write(home.join("chips/craft.md"), "# Craft\nedited elsewhere\n").unwrap();
    rt.state.reload_loadout();
    frame(&mut rt);
    assert!(
        !has_name(&rt, "Undo last save"),
        "undoable is false after a later edit"
    );
    // A fresh save and its undo work, and the sheet's diff goes back to the text before.
    let (_t2, home2) = home_with(&[("craft", CRAFT)]);
    let mut rt2 = runtime(state(&home2, Person::present()));
    type_at_end(&mut rt2, "craft", "more\n");
    click(&mut rt2, "loadout/editor/save");
    click(&mut rt2, "chip-sheet/confirm");
    click(&mut rt2, "loadout/editor/undo");
    let plan = plan_undo(&home2, "craft").unwrap();
    assert_eq!(plan.confirm, "Put back chip");
    assert!(
        plan.question
            .starts_with("Put back craft as it was before your save on ")
    );
    assert!(plan.diff.contains("-more"), "{}", plan.diff);
    click(&mut rt2, "chip-sheet/confirm");
    assert_eq!(on_disk(&home2, "craft"), CRAFT);
    assert!(!has_name(&rt2, "Undo last save"), "one level, no redo");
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
    // Another process replaces the record while the sheet is open.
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

// ------------------------------------------------------- over the cap, and fitting it

#[test]
fn a_chip_over_the_cap_opens_for_editing_with_save_off_and_a_save_that_fits_cannot_be_undone() {
    let long: String = "x\n".repeat(4_560); // 9 120 bytes: another editor saved it over the cap
    let (_t, home) = home_with(&[("architect", &long)]);
    let mut rt = runtime(state(&home, Person::present()));
    let ed = rt.state.editor("architect").unwrap();
    assert!(ed.is_edit(), "read_for_edit reads up to 64 KiB");
    assert_eq!(ed.size(), 9_120);
    assert!(has_name(&rt, "Cap: 9 120 / 9 000 B, over"));
    assert!(has_name(&rt, "architect: 9 120 / 9 000 B, Over the cap"));
    // Nothing to save yet; type to change, still over: Save stays off and says why.
    type_at_end(&mut rt, "architect", "y\n");
    assert!(is_disabled(&rt, "Save"));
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
    // Cut it to fit.
    rt.state.editor_mut("architect").unwrap().edit.text = "x\n".repeat(4_365); // 8 730
    frame(&mut rt);
    assert!(!is_disabled(&rt, "Save"));
    click(&mut rt, "loadout/editor/save");
    let plan = match &rt.state.confirm.as_ref().unwrap().sheet {
        loadout_edit::Sheet::Save(p) => p.clone(),
        _ => panic!(),
    };
    assert_eq!(
        plan.summary,
        "Write chip architect: 9 120 → 8 730 bytes of 9 000, 195 lines changed"
    );
    assert!(
        plan.notes
            .contains(&"This save can't be undone: the chip on disk is over the cap.".to_owned())
    );
    click(&mut rt, "chip-sheet/confirm");
    assert_eq!(on_disk(&home, "architect").len(), 8_730);
    assert!(!has_name(&rt, "Undo"), "no Undo in the toast");
    assert!(!has_name(&rt, "Undo last save"));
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

// ------------------------------------------------------------ changed on disk

#[test]
fn a_file_changed_under_unsaved_text_is_flagged_and_never_merged() {
    let (_t, home) = home_with(&[("craft", CRAFT)]);
    let mut rt = runtime(state(&home, Person::present()));
    type_at_end(&mut rt, "craft", "mine\n");
    fs::write(home.join("chips/craft.md"), "# Craft\nsomeone else\n").unwrap();
    rt.state.reload_loadout();
    frame(&mut rt);
    let ed = rt.state.editor("craft").unwrap();
    assert!(ed.changed_on_disk);
    assert!(ed.edit.text.ends_with("mine\n"), "the person's text stays");
    assert!(has_name(&rt, "craft: 21 / 9 000 B, Changed on disk"));
    assert!(
        is_disabled(&rt, "Save"),
        "Save is refused until the person reloads"
    );
    assert!(has_name(&rt, "Reload") && has_name(&rt, "Copy my text"));
    // Reload loses the edits and shows the file.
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
    rt.state.reload_loadout();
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
    // Another editor saves while the sheet is open.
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

// ------------------------------------------------------------------- refusals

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
        assert!(is_disabled(&rt, "Save"), "{person:?}");
        let why = rt.state.editor("craft").unwrap();
        assert!(why.dirty());
        command(&mut rt, 's');
        click(&mut rt, "loadout/editor/save");
        assert!(rt.state.confirm.is_none(), "no sheet opens: {person:?}");
        assert_eq!(on_disk(&home, "craft"), CRAFT);
        // The reason is a sentence on the screen.
        let said = name_starting(&rt, "Saving ");
        assert!(
            said.is_some() || rt.find("loadout/editor/why").is_some(),
            "{person:?}"
        );
        // And the confirm path refuses on its own, if a sheet were somehow open.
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
    // With the agent marker the Undo button is gone from the editor, too.
    let mut agent_rt = runtime(state(&home, agent));
    frame(&mut agent_rt);
    assert!(!has_name(&agent_rt, "Undo last save"));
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
    // Even a save built by hand is refused by the write path, and makes no folder.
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

// ------------------------------------------------------------------ the marks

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
    // Every cap fraction has both numbers.
    for n in nodes(&tree(&rt)) {
        if let Some(name) = n["name"].as_str().filter(|n| n.starts_with("Cap: ")) {
            assert!(name.contains(" / 9 000 B"), "{name}");
        }
    }
}

#[test]
fn the_app_writes_only_through_the_two_chip_functions() {
    // The app's own sources call exactly `chips::write` and `chips::undo` to change a chip, each
    // from loadout_edit.rs, the two functions `hippo chip write` and `hippo chip undo` call.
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

// ------------------------------------------------------------------- keys

#[test]
fn n_starts_a_new_chip_from_the_board_and_return_never_presses_the_confirm_button() {
    let (_t, home) = home_with(&[("craft", CRAFT)]);
    let mut rt = runtime(state(&home, Person::present()));
    press(&mut rt, Key::Text("n".to_owned()));
    assert!(rt.state.new_chip.is_some(), "N makes a new chip");
    click(&mut rt, "loadout/new/cancel");
    assert!(rt.state.new_chip.is_none());
    // With the sheet open, Tab moves off Not now onto the confirm button, and Return still
    // writes nothing: Return goes to a default button, and the sheet has none.
    type_at_end(&mut rt, "craft", "more\n");
    click(&mut rt, "loadout/editor/save");
    assert!(is_focused(&rt, "Not now"));
    press(&mut rt, Key::Tab);
    press(&mut rt, Key::Enter);
    assert_eq!(
        on_disk(&home, "craft"),
        CRAFT,
        "Return on the confirm button wrote nothing"
    );
}
