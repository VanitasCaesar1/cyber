//! Editing a chip in the Loadout, and saving it through hippo's write path
//! (`docs/designs/desktop.md`, Loadout, "Saving and undoing a chip"; `docs/designs/chips.md`,
//! "Writing a chip").
//!
//! The app writes a chip in two places only, both here: `chips::write` after the save sheet's
//! confirm button, and `chips::undo` after the undo sheet's. Each takes the proof of the person
//! that only that button's handler builds, bound to this chip and these bytes (or this undo
//! record), and is the same function `hippo chip write` and `hippo chip undo` call. The plans
//! below (what a sheet shows) are built without writing anything; `app/clippy.toml` bans every
//! `std::fs` write, so a write cannot be made here any other way.

use std::path::Path;
use std::time::Instant;

use hippo_core::accept::{Action, PersonConfirmed, agent_marker};
use hippo_core::chips::{self, CAP, Editable, Expected, UndoStatus, UndoView, WriteError, Written};
use hippo_core::packs::escape_block;
use rune::TextEdit;
use time::OffsetDateTime;

use crate::State;
use crate::loadout::{self, ChipRow, grouped};

/// Seconds a toast with Undo stays, and one without (desktop.md, Components).
pub const TOAST_UNDO_SECS: f32 = 8.0;
pub const TOAST_PLAIN_SECS: f32 = 4.0;
/// At most this many toasts stack.
pub const TOAST_MAX: usize = 3;

// ------------------------------------------------------------------- the person

/// Whether a person can confirm a write here (desktop.md, "Person-only actions"): the app was
/// not started by an agent, and it has a window. Read once, when the app starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Person {
    /// The agent marker found in the environment at start, as `(variable, agent)`.
    pub agent: Option<(&'static str, &'static str)>,
    /// Running without a window: a render, a script.
    pub headless: bool,
}

/// Rune's headless tools, by the flag that starts them.
const HEADLESS_FLAGS: [&str; 9] = [
    "--snap", "--tree", "--scene", "--script", "--video", "--html", "--frames", "--plan", "--json",
];

impl Person {
    pub fn from_env() -> Person {
        Person {
            agent: agent_marker(|name| std::env::var(name).ok()),
            headless: std::env::args().any(|a| HEADLESS_FLAGS.contains(&a.as_str())),
        }
    }

    /// A person at a window.
    pub const fn present() -> Person {
        Person {
            agent: None,
            headless: false,
        }
    }

    /// Why no person-only action can run here, in one sentence; `None` when one can.
    pub fn why_not(&self) -> Option<String> {
        self.why_not_to("Saving")
    }

    /// The same, for the action named: "Saving", "Changing a skill".
    pub fn why_not_to(&self, what: &str) -> Option<String> {
        if let Some((var, agent)) = self.agent {
            return Some(format!(
                "{what} is for you, not an agent: {var} was set when the app started, so {agent} started it."
            ));
        }
        self.headless
            .then(|| format!("{what} needs a window and a person to confirm it."))
    }
}

// ------------------------------------------------------------------- the editor

/// What the file held when the editor opened it: what `chips::write` compares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Opened {
    /// A new chip: there was no file.
    New,
    Disk(Editable),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    Edit,
    /// The chip can't be edited here; why, in a sentence. The view offers Open in editor.
    ReadOnly(String),
}

/// One chip's editor: the text the person is typing, and the bytes it was opened from.
pub struct Editor {
    pub name: String,
    pub mode: Mode,
    pub opened: Opened,
    /// The text the editor showed when it opened; the text differs from it when there are changes.
    pub opened_text: String,
    pub edit: TextEdit,
    /// The file's bytes are no longer the bytes the editor opened, and the editor holds changes.
    pub changed_on_disk: bool,
    /// The last save's undo record, when it can be undone now (`chips::undo_record`).
    pub undo: Option<UndoView>,
    /// The last refusal, in a sentence, shown above the buttons.
    pub note: Option<String>,
}

fn lossy(c: &Editable) -> String {
    c.text
        .clone()
        .unwrap_or_else(|| String::from_utf8_lossy(&c.bytes).into_owned())
}

/// A refusal as one plain sentence, without the CLI's "hippo:" and "run the command again".
pub fn say(e: &WriteError) -> String {
    match e {
        WriteError::Changed { name } => {
            format!("{name} changed on disk since you opened it. Nothing was written.")
        }
        WriteError::Busy { name } => {
            format!("{name} is being written by another hippo. Try again.")
        }
        WriteError::TooLarge { name, bytes } => format!(
            "{name} is {} bytes, too large to edit here. Open it in your editor.",
            grouped(*bytes)
        ),
        WriteError::Off(_) => "Chips are off: there is no chips folder.".to_owned(),
        other => {
            let line = other.to_string();
            line.strip_prefix("hippo: ").unwrap_or(&line).to_owned()
        }
    }
}

impl Editor {
    /// Opens `name`'s file for editing with `chips::read_for_edit`. A chip that can't be edited
    /// here (too large, not a plain file, a bad name) opens read-only, with the reason.
    pub fn open(home: &Path, name: &str) -> Editor {
        let (mode, opened, text) = match chips::read_for_edit(home, name) {
            Ok(Some(c)) => {
                let text = lossy(&c);
                (Mode::Edit, Opened::Disk(c), text)
            }
            Ok(None) => (
                Mode::ReadOnly("There is no file for this chip.".to_owned()),
                Opened::New,
                String::new(),
            ),
            Err(e) => (Mode::ReadOnly(say(&e)), Opened::New, String::new()),
        };
        let mut editor = Editor {
            name: name.to_owned(),
            mode,
            opened,
            edit: TextEdit::new(text.clone()),
            opened_text: text,
            changed_on_disk: false,
            undo: None,
            note: None,
        };
        editor.refresh_undo(home);
        editor
    }

    /// An editor for a chip that has no file yet. Nothing is written until Save.
    pub fn new_chip(name: &str) -> Editor {
        Editor {
            name: name.to_owned(),
            mode: Mode::Edit,
            opened: Opened::New,
            opened_text: String::new(),
            edit: TextEdit::new(String::new()),
            changed_on_disk: false,
            undo: None,
            note: None,
        }
    }

    pub fn is_new(&self) -> bool {
        self.opened == Opened::New && self.mode == Mode::Edit
    }

    pub fn is_edit(&self) -> bool {
        self.mode == Mode::Edit
    }

    /// The editor holds changes: its text is not what it opened.
    pub fn dirty(&self) -> bool {
        self.is_edit() && self.edit.text != self.opened_text
    }

    /// The text's own size in bytes (the editor shows this one; a socket shows the file's).
    pub fn size(&self) -> u64 {
        self.edit.text.len() as u64
    }

    /// What `chips::write` is told the file held: no chip, or its exact bytes.
    pub fn expected(&self) -> Expected {
        match &self.opened {
            Opened::New => Expected::Absent,
            Opened::Disk(c) => Expected::Bytes(c.bytes.clone()),
        }
    }

    /// Whether the text can be saved as it stands, and if not, why.
    pub fn verdict(&self) -> Verdict {
        if !self.dirty() {
            return Verdict::Unchanged;
        }
        self.fit()
    }

    /// Whether the text passes the write's check 4 (the cap, no hidden characters, not empty),
    /// changed or not: a chip another editor left over the cap says so before the first key.
    pub fn fit(&self) -> Verdict {
        match chips::check_text(&self.name, self.edit.text.as_bytes()) {
            Ok(_) => Verdict::Ready,
            Err(WriteError::OverCap { bytes, .. }) => Verdict::Over(bytes),
            Err(WriteError::Hidden { ch, line, .. }) => Verdict::Hidden { ch, line },
            Err(_) => Verdict::Empty,
        }
    }

    /// Looks at the undo record again: offered only while it can be undone now.
    pub fn refresh_undo(&mut self, home: &Path) {
        self.undo = match chips::undo_record(home, &self.name) {
            Ok(Some(view)) if view.undoable => Some(view),
            _ => None,
        };
    }

    /// Reads the file again. A file that is not the bytes the editor opened replaces the text
    /// when the editor holds no changes, and is flagged when it does: the editor never merges.
    pub fn refresh(&mut self, home: &Path) {
        if !self.is_edit() {
            return;
        }
        let now = chips::read_for_edit(home, &self.name);
        let differs = match (&self.opened, &now) {
            (Opened::New, Ok(None)) => false,
            (Opened::Disk(was), Ok(Some(c))) => was.bytes != c.bytes,
            _ => true,
        };
        if differs {
            if self.dirty() {
                self.changed_on_disk = true;
            } else if let Ok(c) = now {
                self.reopen(c);
            }
        }
        self.refresh_undo(home);
    }

    /// Takes the file as it is now: the text, and the bytes the next write compares.
    pub fn reopen(&mut self, file: Option<Editable>) {
        let text = file.as_ref().map(lossy).unwrap_or_default();
        self.opened = file.map_or(Opened::New, Opened::Disk);
        self.edit = TextEdit::new(text.clone());
        self.opened_text = text;
        self.changed_on_disk = false;
        self.note = None;
    }
}

/// Whether the text can be saved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Ready,
    Unchanged,
    Empty,
    /// The text's size in bytes, over the cap.
    Over(u64),
    Hidden {
        ch: char,
        line: usize,
    },
}

impl Verdict {
    /// Why Save is disabled, in a sentence; `None` when it is ready.
    pub fn why(&self) -> Option<String> {
        match self {
            Verdict::Ready => None,
            Verdict::Unchanged => Some("No changes to save.".to_owned()),
            Verdict::Empty => Some("A chip can't be empty.".to_owned()),
            Verdict::Over(bytes) => Some(format!(
                "Over the cap by {} B. Cut some text to save.",
                grouped(bytes.saturating_sub(CAP))
            )),
            Verdict::Hidden { ch, line } => Some(format!(
                "Line {line} has {} (U+{:04X}). Remove it to save.",
                if ch.is_control() {
                    "a control character"
                } else {
                    "a hidden or direction character"
                },
                u32::from(*ch)
            )),
        }
    }
}

// ------------------------------------------------------------------- the plans

/// What the save sheet shows, and what its confirm button writes: the bytes shown, frozen when
/// the sheet opened, and the bytes the editor opened, which the write compares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavePlan {
    pub name: String,
    pub bytes: Vec<u8>,
    pub expected: Expected,
    pub new_chip: bool,
    /// The diff of the chip on disk against the text, with hidden characters escaped
    /// (`packs::escape_block`), as the CLI shows it.
    pub diff: String,
    /// "Write chip craft: 3 412 → 3 590 bytes of 9 000, 6 lines changed".
    pub summary: String,
    /// What else the person should read before the button.
    pub notes: Vec<String>,
}

fn lines(n: usize) -> String {
    format!("{n} line{} changed", if n == 1 { "" } else { "s" })
}

/// Builds the save sheet's content from the editor; refuses a text that would not pass the
/// write's checks, so a text over the cap never reaches the sheet.
pub fn plan_save(editor: &Editor) -> Result<SavePlan, String> {
    if !editor.is_edit() {
        return Err("This chip can't be edited here.".to_owned());
    }
    if let Some(why) = editor.verdict().why() {
        return Err(why);
    }
    let name = editor.name.clone();
    let text = editor.edit.text.clone();
    let bytes = text.clone().into_bytes();
    let disk = match &editor.opened {
        Opened::Disk(c) => Some(c),
        Opened::New => None,
    };
    let old = disk.map(lossy);
    let diff = chips::unified_diff(
        &format!("{name} (on disk)"),
        &format!("{name} (your text)"),
        old.as_deref(),
        &text,
    );
    let size = bytes.len() as u64;
    let summary = match disk {
        Some(c) => format!(
            "Write chip {name}: {} → {} bytes of {}, {}",
            grouped(c.bytes.len() as u64),
            grouped(size),
            grouped(CAP),
            lines(diff.changed())
        ),
        None => format!(
            "New chip {name}: {} bytes of {}",
            grouped(size),
            grouped(CAP)
        ),
    };
    let mut notes = Vec::new();
    if disk.is_none() {
        notes.push(
            "A new chip is not in the base's chip menu. The agent can't ask for it until you add it there."
                .to_owned(),
        );
    }
    if let Some(why) = disk.and_then(|c| c.why_not_undoable(&name)) {
        notes.push(format!("This save can't be undone: {why}."));
    }
    Ok(SavePlan {
        expected: editor.expected(),
        new_chip: disk.is_none(),
        diff: escape_block(&diff.text),
        name,
        bytes,
        summary,
        notes,
    })
}

/// What the undo sheet shows, and the record its confirm button is bound to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UndoPlan {
    pub name: String,
    /// The SHA-256 of the undo record whose diff is shown.
    pub record_sha256: String,
    /// The save being undone created the chip, so the undo deletes it.
    pub deletes: bool,
    /// The diff from the chip on disk back to the text before the save, escaped.
    pub diff: String,
    /// "Put back craft as it was before your save on 10 Dec at 14:02 UTC?"
    pub question: String,
    /// The confirm button's words.
    pub confirm: &'static str,
}

/// `10 Dec at 14:02 UTC`: hippo's records are in UTC, so the sheet says so.
pub fn when(at: &OffsetDateTime) -> String {
    const FORMAT: &[time::format_description::BorrowedFormatItem<'static>] = time::macros::format_description!(
        "[day padding:none] [month repr:short] at [hour]:[minute] UTC"
    );
    at.to_offset(time::UtcOffset::UTC)
        .format(FORMAT)
        .unwrap_or_else(|_| at.to_string())
}

/// Reads the undo record once and builds the undo sheet's content. Only an undoable record
/// reaches a sheet: the chip is exactly what the last save wrote.
pub fn plan_undo(home: &Path, name: &str) -> Result<UndoPlan, String> {
    let view = match chips::undo_record(home, name) {
        Ok(Some(v)) => v,
        Ok(None) => return Err(format!("There is nothing to undo for {name}.")),
        Err(e) => return Err(say(&e)),
    };
    if !view.undoable {
        return Err(format!(
            "{name} changed after your save, so the save can't be undone."
        ));
    }
    let diff = chips::unified_diff(
        &format!("{name} (on disk)"),
        &match &view.record.before {
            Some(_) => format!("{name} (before your save)"),
            None => format!("{name} (deleted)"),
        },
        Some(&view.record.after),
        view.record.before.as_deref().unwrap_or(""),
    );
    let at = when(&view.record.at);
    let (question, confirm, deletes) = match &view.record.before {
        Some(_) => (
            format!("Put back {name} as it was before your save on {at}?"),
            "Put back chip",
            false,
        ),
        None => (
            format!("Delete chip {name}, which you created on {at}?"),
            "Delete chip",
            true,
        ),
    };
    Ok(UndoPlan {
        record_sha256: view.record_sha256,
        diff: escape_block(&diff.text),
        name: name.to_owned(),
        deletes,
        question,
        confirm,
    })
}

// ------------------------------------------------------------------- the writes

/// Why a confirmed save or undo did nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// No proof of the person: an agent started the app, or it has no window.
    Refused(String),
    /// A write's own refusal: the file changed, the record changed, the chip is busy.
    Write(WriteError),
}

impl Failure {
    pub fn sentence(&self) -> String {
        match self {
            Failure::Refused(why) => why.clone(),
            Failure::Write(e) => say(e),
        }
    }
}

/// The save sheet's confirm button: builds the proof for this chip and these bytes, then writes
/// them with `chips::write`, passing the bytes the editor opened, so a file changed since then
/// is refused and never overwritten.
pub fn confirm_save(home: &Path, plan: &SavePlan, person: &Person) -> Result<Written, Failure> {
    let action = Action::ChipWrite {
        name: plan.name.clone(),
        after_sha256: chips::digest(&plan.bytes),
    };
    let proof =
        PersonConfirmed::sheet(action, person.agent, person.headless).map_err(Failure::Refused)?;
    chips::write(home, &plan.name, &plan.bytes, &plan.expected, proof).map_err(Failure::Write)
}

/// The undo sheet's confirm button: the proof carries the hash of the record whose diff the
/// sheet showed, so a record another save replaced meanwhile is refused.
pub fn confirm_undo(
    home: &Path,
    plan: &UndoPlan,
    person: &Person,
) -> Result<chips::Undone, Failure> {
    let action = Action::ChipUndo {
        name: plan.name.clone(),
        record_sha256: plan.record_sha256.clone(),
    };
    let proof =
        PersonConfirmed::sheet(action, person.agent, person.headless).map_err(Failure::Refused)?;
    chips::undo(home, &plan.name, proof).map_err(Failure::Write)
}

// ------------------------------------------------------------------- new chip

/// The name being typed for a new chip.
#[derive(Default)]
pub struct NewChip {
    pub name: TextEdit,
}

/// Whether `typed` is a chip name chips.md allows, and if not, why, as the person types:
/// lower case letters, digits and hyphens, starting with a letter, at most 32. `taken` are the
/// names that exist.
pub fn name_problem(typed: &str, taken: &[String]) -> Option<String> {
    if typed.is_empty() {
        return Some("Name the chip.".to_owned());
    }
    if typed != typed.to_ascii_lowercase() || chips::name(typed).is_none() {
        return Some(
            "Lower case letters, digits and hyphens, starting with a letter, at most 32."
                .to_owned(),
        );
    }
    taken
        .iter()
        .any(|n| n == typed)
        .then(|| format!("A chip named {typed} already exists."))
}

// ------------------------------------------------------------------- the sheets

/// The confirmation sheet on show.
pub enum Sheet {
    Save(SavePlan),
    Undo(UndoPlan),
    /// A Claude Code personal skill turned on or off (`skill_edit.rs`).
    SkillSet(hippo_core::skills::SetPlan),
    /// The last switch of a skill put back (`skill_edit.rs`).
    SkillUndo(hippo_core::skills::UndoPlan),
}

/// A sheet and what it says about its last attempt.
pub struct Confirm {
    pub sheet: Sheet,
    /// Why the confirm button did nothing, in a sentence. The sheet stays, for another try.
    pub problem: Option<String>,
    /// The sheet cannot go on (the record changed): it says so and only closes.
    pub refused: bool,
}

/// One toast: what changed, and an Undo when the change can be undone.
pub struct Toast {
    pub id: u64,
    pub title: String,
    pub detail: Option<String>,
    /// The chip an Undo would undo.
    pub undo: Option<String>,
    /// The Claude Code profile whose last skill switch an Undo would put back.
    pub undo_skill: Option<String>,
    pub at: Instant,
    pub secs: f32,
}

// ------------------------------------------------------------------- state

impl State {
    /// The rows the board shows: the chips folder's, and the new chips being written, by name.
    pub fn board(&self) -> Vec<ChipRow> {
        let Some(data) = self.data.as_ref().map(|d| &d.loadout) else {
            return Vec::new();
        };
        loadout::board(data, &self.editors)
    }

    pub fn editor(&self, name: &str) -> Option<&Editor> {
        self.editors.iter().find(|e| e.name == name)
    }

    pub fn editor_mut(&mut self, name: &str) -> Option<&mut Editor> {
        self.editors.iter_mut().find(|e| e.name == name)
    }

    /// The name of the chip on show: the one the person chose, else the first.
    pub fn shown_chip(&self) -> Option<String> {
        let rows = self.board();
        let at = crate::loadout_view::selected(self, &rows);
        rows.get(at).map(|r| r.name.clone())
    }

    /// Chooses a chip, and opens its editor when it has none.
    pub fn select_chip(&mut self, name: &str) {
        self.chip = Some(name.to_owned());
        self.new_chip = None;
        self.ensure_editor();
    }

    /// Makes sure the chip on show has an editor (read from disk, up to 64 KiB).
    pub fn ensure_editor(&mut self) {
        let Some(name) = self.shown_chip() else {
            return;
        };
        if self.new_chip.is_some() || self.editor(&name).is_some() {
            return;
        }
        if !self.board().iter().any(|r| r.name == name) {
            return;
        }
        let editor = Editor::open(&self.home, &name);
        self.editors.push(editor);
    }

    /// After a read of the home lands: forget editors of chips that are gone, look at each
    /// open editor's file again, and open the chip on show.
    pub fn sync_editors(&mut self) {
        let Some(data) = self.data.as_ref().map(|d| &d.loadout) else {
            return;
        };
        if !data.on {
            self.editors.clear();
            return;
        }
        let present: Vec<String> = data.chips.iter().map(|c| c.name.clone()).collect();
        let home = self.home.clone();
        self.editors.retain_mut(|e| {
            if e.is_new() || present.contains(&e.name) {
                return true;
            }
            // The file went away outside the app: keep unsaved text, drop a clean editor.
            if e.dirty() {
                e.changed_on_disk = true;
                true
            } else {
                false
            }
        });
        for e in &mut self.editors {
            e.refresh(&home);
        }
        self.ensure_editor();
    }

    /// Reads just the chips folder again, now: after a write, so the sockets show what landed.
    pub fn reload_loadout(&mut self) {
        if let Some(d) = self.data.as_mut() {
            d.loadout = loadout::load(&self.home);
        }
        self.sync_editors();
    }

    /// Save: opens the confirmation sheet for the text in the editor. Nothing is written yet.
    pub fn open_save_sheet(&mut self) {
        if self.confirm.is_some() || self.person.why_not().is_some() {
            return;
        }
        let Some(name) = self.shown_chip() else {
            return;
        };
        let Some(editor) = self.editor_mut(&name) else {
            return;
        };
        match plan_save(editor) {
            Ok(plan) => {
                editor.note = None;
                self.confirm = Some(Confirm {
                    sheet: Sheet::Save(plan),
                    problem: None,
                    refused: false,
                });
            }
            Err(why) => editor.note = Some(why),
        }
    }

    /// Undo last save: opens the undo sheet, with the diff back to the text before the save.
    pub fn open_undo_sheet(&mut self, name: &str) {
        if self.confirm.is_some() || self.person.why_not().is_some() {
            return;
        }
        match plan_undo(&self.home, name) {
            Ok(plan) => {
                self.confirm = Some(Confirm {
                    sheet: Sheet::Undo(plan),
                    problem: None,
                    refused: false,
                });
            }
            Err(why) => {
                if let Some(e) = self.editor_mut(name) {
                    e.note = Some(why);
                    e.undo = None;
                }
            }
        }
    }

    pub fn close_sheet(&mut self) {
        self.confirm = None;
    }

    /// The save sheet's confirm button.
    pub fn confirm_save(&mut self) {
        let Some(Confirm {
            sheet: Sheet::Save(plan),
            ..
        }) = &self.confirm
        else {
            return;
        };
        let plan = plan.clone();
        match confirm_save(&self.home, &plan, &self.person) {
            Ok(done) => {
                self.confirm = None;
                let undoable = matches!(done.undo, UndoStatus::Recorded);
                if let Some(e) = self.editor_mut(&plan.name) {
                    // What landed is what the editor holds now: the bytes the next save compares.
                    e.reopen_from_write(&plan);
                }
                self.reload_loadout();
                let mut detail = format!("Same as `hippo chip write {} --from <file>`.", plan.name);
                if let UndoStatus::Unavailable(why) = &done.undo {
                    detail = format!("It can't be undone: {why}.");
                } else if let UndoStatus::Failed(why) = &done.undo {
                    detail = format!("Written, but it can't be undone: {why}.");
                }
                self.push_toast(
                    format!("Saved {}", plan.name),
                    Some(detail),
                    undoable.then(|| plan.name.clone()),
                );
            }
            Err(Failure::Write(WriteError::Changed { .. })) => {
                // The file is not what the editor opened: say so on the chip, where Reload and
                // Copy my text are, and close the sheet.
                self.confirm = None;
                if let Some(e) = self.editor_mut(&plan.name) {
                    e.changed_on_disk = true;
                    e.note = Some(say(&WriteError::Changed {
                        name: plan.name.clone(),
                    }));
                }
            }
            Err(f) => self.fail(f),
        }
    }

    /// The undo sheet's confirm button.
    pub fn confirm_undo(&mut self) {
        let Some(Confirm {
            sheet: Sheet::Undo(plan),
            ..
        }) = &self.confirm
        else {
            return;
        };
        let plan = plan.clone();
        match confirm_undo(&self.home, &plan, &self.person) {
            Ok(done) => {
                self.confirm = None;
                self.reload_loadout();
                let home = self.home.clone();
                if done.deleted {
                    // The chip is gone: close its editor and show another chip.
                    self.editors.retain(|e| e.name != plan.name);
                    if self.chip.as_deref() == Some(plan.name.as_str()) {
                        self.chip = None;
                    }
                    self.ensure_editor();
                } else if let Some(e) = self.editor_mut(&plan.name) {
                    let file = chips::read_for_edit(&home, &plan.name).ok().flatten();
                    e.reopen(file);
                    e.refresh_undo(&home);
                }
                self.push_toast(
                    "Undone".to_owned(),
                    Some(format!("Same as `hippo chip undo {}`.", plan.name)),
                    None,
                );
            }
            Err(f) => {
                // The record changed, or the chip did: the sheet says so and only closes.
                let refused = matches!(f, Failure::Write(_));
                self.fail(f);
                if let Some(c) = self.confirm.as_mut() {
                    c.refused = refused;
                }
                if refused && let Some(e) = self.editor_mut(&plan.name) {
                    e.undo = None;
                }
            }
        }
    }

    /// A confirmed action that did nothing: the sheet stays and says why.
    fn fail(&mut self, f: Failure) {
        if let Some(c) = self.confirm.as_mut() {
            c.problem = Some(f.sentence());
        }
    }

    /// Revert: back to what is on disk. Asks nothing, since it only drops the person's own
    /// unsaved text, which the editor's own undo would also bring back.
    pub fn revert(&mut self) {
        let Some(name) = self.shown_chip() else {
            return;
        };
        let home = self.home.clone();
        let Some(e) = self.editor_mut(&name) else {
            return;
        };
        if e.is_new() {
            e.edit = TextEdit::new(String::new());
            e.opened_text.clear();
            e.note = None;
            return;
        }
        let file = chips::read_for_edit(&home, &name).ok().flatten();
        e.reopen(file);
        e.refresh_undo(&home);
    }

    /// Reload, after the file changed under unsaved text: loses the edits.
    pub fn reload_editor(&mut self) {
        self.revert();
    }

    /// Opens the name field of a new chip.
    pub fn start_new_chip(&mut self) {
        if self.new_chip.is_none() {
            self.new_chip = Some(NewChip::default());
        }
    }

    /// Return in the name field, or its button: opens an empty editor for a valid, unused name.
    /// Nothing is written until Save.
    pub fn submit_new_chip(&mut self) {
        let Some(new) = &self.new_chip else {
            return;
        };
        let typed = new.name.text.trim().to_owned();
        let taken: Vec<String> = self.board().iter().map(|r| r.name.clone()).collect();
        if name_problem(&typed, &taken).is_some() {
            return;
        }
        self.new_chip = None;
        self.editors.push(Editor::new_chip(&typed));
        self.chip = Some(typed);
    }

    pub fn cancel_new_chip(&mut self) {
        self.new_chip = None;
    }

    /// Adds a toast, at most three at once; the oldest goes first.
    pub fn push_toast(&mut self, title: String, detail: Option<String>, undo: Option<String>) {
        self.toast_id += 1;
        let secs = if undo.is_some() {
            TOAST_UNDO_SECS
        } else {
            TOAST_PLAIN_SECS
        };
        self.toasts.push(Toast {
            id: self.toast_id,
            title,
            detail,
            undo,
            undo_skill: None,
            at: Instant::now(),
            secs,
        });
        while self.toasts.len() > TOAST_MAX {
            self.toasts.remove(0);
        }
    }

    /// Drops toasts whose time is up. Whether any went.
    pub fn expire_toasts(&mut self) -> bool {
        let before = self.toasts.len();
        self.toasts
            .retain(|t| t.at.elapsed().as_secs_f32() < t.secs);
        self.toasts.len() != before
    }

    pub fn dismiss_toast(&mut self, id: u64) {
        self.toasts.retain(|t| t.id != id);
    }
}

impl Editor {
    /// After a save: the editor holds what it wrote, and the next write compares those bytes.
    fn reopen_from_write(&mut self, plan: &SavePlan) {
        let text = String::from_utf8_lossy(&plan.bytes).into_owned();
        self.opened = Opened::Disk(Editable {
            bytes: plan.bytes.clone(),
            text: Some(text.clone()),
            fits: true,
        });
        self.opened_text = text;
        self.changed_on_disk = false;
        self.note = None;
    }
}
