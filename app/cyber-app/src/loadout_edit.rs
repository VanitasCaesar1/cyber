use std::path::{Path, PathBuf};

use cyber_core::accept::{Action, PersonConfirmed, agent_marker};
use cyber_core::chips::{self, CAP, Editable, Expected, UndoStatus, UndoView, WriteError, Written};
use cyber_core::packs::escape_block;
use rune::TextEdit;
use time::OffsetDateTime;

use crate::State;
use crate::loadout::{self, ChipRow, grouped};
use crate::ui::toast::{Toast, Undo};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Person {
    pub agent: Option<(&'static str, &'static str)>,
    pub headless: bool,
}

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

    pub const fn present() -> Person {
        Person {
            agent: None,
            headless: false,
        }
    }

    pub fn why_not(&self) -> Option<String> {
        self.why_not_to("Saving")
    }

    pub fn notice(&self) -> Option<String> {
        self.agent.map(|(_, agent)| {
            format!(
                "Opened by {agent}, so changes are off. Quit Cyber and open it from the Dock or Finder."
            )
        })
    }

    pub fn why_not_to(&self, what: &str) -> Option<String> {
        if let Some(notice) = self.notice() {
            return Some(notice);
        }
        self.headless
            .then(|| format!("{what} needs a window and a person to confirm it."))
    }

    pub fn refusal(&self) -> Option<(String, String)> {
        if let Some((_, agent)) = self.agent {
            return Some((
                "Changes are off".to_owned(),
                format!("{agent} opened Cyber. Quit it and open it from the Dock or Finder."),
            ));
        }
        self.headless.then(|| {
            (
                "Needs a window".to_owned(),
                "Open Cyber from the Dock or Finder to do this.".to_owned(),
            )
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Opened {
    New,
    Disk(Editable),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    Edit,
    ReadOnly(String),
}

pub struct Editor {
    pub name: String,
    pub mode: Mode,
    pub opened: Opened,
    pub opened_text: String,
    pub edit: TextEdit,
    pub changed_on_disk: bool,
    pub undo: Option<UndoView>,
    pub note: Option<String>,
}

fn lossy(c: &Editable) -> String {
    c.text
        .clone()
        .unwrap_or_else(|| String::from_utf8_lossy(&c.bytes).into_owned())
}

pub fn say(e: &WriteError) -> String {
    match e {
        WriteError::Changed { name } => {
            format!("{name} changed on disk since you opened it. Nothing was written.")
        }
        WriteError::Busy { name } => {
            format!("{name} is being written by another Cyber. Try again.")
        }
        WriteError::TooLarge { name, bytes } => format!(
            "{name} is {} bytes, too large to edit here. Open it in your editor.",
            grouped(*bytes)
        ),
        WriteError::Off(_) => "Chips are off: there is no chips folder.".to_owned(),
        other => crate::words::plain(&other.to_string()),
    }
}

#[derive(Clone, Debug)]
pub struct EditorRead {
    pub name: String,
    pub file: Result<Option<Editable>, WriteError>,
    pub undo: Option<UndoView>,
}

fn undoable(home: &Path, name: &str) -> Option<UndoView> {
    match chips::undo_record(home, name) {
        Ok(Some(view)) if view.undoable => Some(view),
        _ => None,
    }
}

pub fn read_editor(home: &Path, name: &str) -> EditorRead {
    EditorRead {
        name: name.to_owned(),
        file: chips::read_for_edit(home, name),
        undo: undoable(home, name),
    }
}

pub fn read_editors(
    home: &Path,
    open: &[String],
    chosen: Option<&str>,
    data: &loadout::LoadoutData,
) -> Vec<EditorRead> {
    let mut names: Vec<&str> = open.iter().map(String::as_str).collect();
    let first = data.chips.iter().map(|c| c.name.as_str()).min();
    let shown = chosen
        .filter(|n| data.chips.iter().any(|c| c.name == *n))
        .into_iter()
        .chain(first);
    for name in shown {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names.into_iter().map(|n| read_editor(home, n)).collect()
}

impl Editor {
    pub fn open(home: &Path, name: &str) -> Editor {
        Editor::from_read(read_editor(home, name))
    }

    pub fn from_read(read: EditorRead) -> Editor {
        let (mode, opened, text) = match read.file {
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
        Editor {
            name: read.name,
            mode,
            opened,
            edit: TextEdit::new(text.clone()),
            opened_text: text,
            changed_on_disk: false,
            undo: read.undo,
            note: None,
        }
    }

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

    pub fn dirty(&self) -> bool {
        self.is_edit() && self.edit.text != self.opened_text
    }

    pub fn size(&self) -> u64 {
        self.edit.text.len() as u64
    }

    pub fn expected(&self) -> Expected {
        match &self.opened {
            Opened::New => Expected::Absent,
            Opened::Disk(c) => Expected::Bytes(c.bytes.clone()),
        }
    }

    pub fn verdict(&self) -> Verdict {
        if !self.dirty() {
            return Verdict::Unchanged;
        }
        self.fit()
    }

    pub fn fit(&self) -> Verdict {
        match chips::check_text(&self.name, self.edit.text.as_bytes()) {
            Ok(_) => Verdict::Ready,
            Err(WriteError::OverCap { bytes, .. }) => Verdict::Over(bytes),
            Err(WriteError::Hidden { ch, line, .. }) => Verdict::Hidden { ch, line },
            Err(_) => Verdict::Empty,
        }
    }

    pub fn refresh_undo(&mut self, home: &Path) {
        self.undo = undoable(home, &self.name);
    }

    pub fn refresh(&mut self, home: &Path) {
        self.apply_read(read_editor(home, &self.name));
    }

    pub fn apply_read(&mut self, read: EditorRead) {
        if !self.is_edit() {
            return;
        }
        let differs = match (&self.opened, &read.file) {
            (Opened::New, Ok(None)) => false,
            (Opened::Disk(was), Ok(Some(c))) => was.bytes != c.bytes,
            _ => true,
        };
        if differs {
            if self.dirty() {
                self.changed_on_disk = true;
            } else if let Ok(c) = read.file {
                self.reopen(c);
            }
        }
        self.undo = read.undo;
    }

    pub fn reopen(&mut self, file: Option<Editable>) {
        let text = file.as_ref().map(lossy).unwrap_or_default();
        self.opened = file.map_or(Opened::New, Opened::Disk);
        self.edit = TextEdit::new(text.clone());
        self.opened_text = text;
        self.changed_on_disk = false;
        self.note = None;
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Ready,
    Unchanged,
    Empty,
    Over(u64),
    Hidden { ch: char, line: usize },
}

impl Verdict {
    pub fn why(&self) -> Option<String> {
        match self {
            Verdict::Ready => None,
            Verdict::Unchanged => Some("Nothing changed".to_owned()),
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavePlan {
    pub name: String,
    pub bytes: Vec<u8>,
    pub expected: Expected,
    pub new_chip: bool,
    pub diff: String,
    pub sentence: String,
    pub notes: Vec<String>,
    pub cannot_undo: Option<&'static str>,
}

fn lines(n: usize) -> String {
    format!("{n} line{} changed", if n == 1 { "" } else { "s" })
}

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
    let cannot_undo = disk.and_then(|c| c.why_not_undoable(&name));
    let sentence = match disk {
        Some(c) => {
            let mut said = format!(
                "{name} goes from {} to {} bytes of {}, {}",
                grouped(c.bytes.len() as u64),
                grouped(size),
                grouped(CAP),
                lines(diff.changed())
            );
            if let Some(why) = cannot_undo {
                said.push_str(&format!(", and this save can't be undone, because {why}"));
            }
            said.push('.');
            said
        }
        None => format!(
            "{name} is a new chip of {} bytes of {}.",
            grouped(size),
            grouped(CAP)
        ),
    };
    let mut notes = Vec::new();
    if disk.is_none() {
        notes.push(
            "Agents can't ask for it by name until you add it to the chip menu in your instructions."
                .to_owned(),
        );
    }
    Ok(SavePlan {
        expected: editor.expected(),
        new_chip: disk.is_none(),
        diff: escape_block(&diff.text),
        name,
        bytes,
        sentence,
        notes,
        cannot_undo,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UndoPlan {
    pub name: String,
    pub record_sha256: String,
    pub deletes: bool,
    pub diff: String,
    pub sentence: String,
}

pub fn when(at: &OffsetDateTime) -> String {
    const FORMAT: &[time::format_description::BorrowedFormatItem<'static>] = time::macros::format_description!(
        "[day padding:none] [month repr:short] at [hour]:[minute]"
    );
    at.to_offset(cyber_core::usage::local_offset_at(*at))
        .format(FORMAT)
        .unwrap_or_else(|_| at.to_string())
}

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
    let (sentence, deletes) = match &view.record.before {
        Some(_) => (
            format!("{name} goes back to what it was before your save on {at}."),
            false,
        ),
        None => (
            format!(
                "Your save on {at} made {name}, so undoing it deletes the chip, and that can't be undone."
            ),
            true,
        ),
    };
    Ok(UndoPlan {
        record_sha256: view.record_sha256,
        diff: escape_block(&diff.text),
        name: name.to_owned(),
        deletes,
        sentence,
    })
}

pub struct EditorWants {
    pub home: PathBuf,
    pub open: Vec<String>,
    pub chosen: Option<String>,
    pub writes: u64,
}

pub struct LoadoutRead {
    pub data: loadout::LoadoutData,
    pub editors: Vec<EditorRead>,
    pub writes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Refused(String),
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

pub fn confirm_save(home: &Path, plan: &SavePlan, person: &Person) -> Result<Written, Failure> {
    let action = Action::ChipWrite {
        name: plan.name.clone(),
        after_sha256: chips::digest(&plan.bytes),
    };
    let proof =
        PersonConfirmed::sheet(action, person.agent, person.headless).map_err(Failure::Refused)?;
    chips::write(home, &plan.name, &plan.bytes, &plan.expected, proof).map_err(Failure::Write)
}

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

pub fn confirm_turn_on(home: &Path, person: &Person) -> Result<PathBuf, Failure> {
    let proof = PersonConfirmed::sheet(Action::ChipsOn, person.agent, person.headless)
        .map_err(Failure::Refused)?;
    chips::turn_on(home, proof).map_err(Failure::Write)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurnOnPlan {
    pub folder: PathBuf,
}

pub fn plan_turn_on(home: &Path) -> TurnOnPlan {
    TurnOnPlan {
        folder: chips::dir(home),
    }
}

#[derive(Default)]
pub struct NewChip {
    pub name: TextEdit,
}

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

pub enum Sheet {
    TurnOn(TurnOnPlan),
    Save(SavePlan),
    Undo(UndoPlan),
    SkillSet(cyber_core::skills::SetPlan),
    SkillUndo(cyber_core::skills::UndoPlan),
}

pub struct Confirm {
    pub sheet: Sheet,
    pub problem: Option<String>,
    pub refused: bool,
    pub details: bool,
}

impl State {
    pub fn board(&self) -> Vec<ChipRow> {
        let Some(data) = self.home_data().and_then(|d| d.loadout()) else {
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

    pub fn shown_chip(&self) -> Option<String> {
        let rows = self.board();
        let at = crate::loadout_view::selected(self, &rows);
        rows.get(at).map(|r| r.name.clone())
    }

    pub fn select_chip(&mut self, name: &str) {
        self.chip = Some(name.to_owned());
        self.new_chip = None;
        self.ensure_editor();
    }

    pub fn ensure_editor(&mut self) {
        self.ensure_editor_with(&mut Vec::new());
    }

    fn ensure_editor_with(&mut self, reads: &mut Vec<EditorRead>) {
        let Some(name) = self.editor_wanted() else {
            return;
        };
        if let Some(at) = reads.iter().position(|r| r.name == name) {
            self.editors.push(Editor::from_read(reads.swap_remove(at)));
            return;
        }
        if self.opening.as_deref() == Some(name.as_str()) && self.open_loader.is_pending() {
            return;
        }
        let home = self.home.clone();
        self.opening = Some(name.clone());
        self.open_loader
            .request((home, name), |(home, name)| read_editor(&home, &name));
    }

    fn editor_wanted(&self) -> Option<String> {
        let name = self.shown_chip()?;
        if self.new_chip.is_some() || self.editor(&name).is_some() {
            return None;
        }
        self.board().iter().any(|r| r.name == name).then_some(name)
    }

    pub fn ensure_editor_now(&mut self) {
        if let Some(name) = self.editor_wanted() {
            self.editors.push(Editor::open(&self.home, &name));
        }
    }

    pub fn land_editor(&mut self) -> bool {
        let Some(read) = self.open_loader.take() else {
            return false;
        };
        self.opening = None;
        if self.editor(&read.name).is_some() || !self.board().iter().any(|r| r.name == read.name) {
            return false;
        }
        self.editors.push(Editor::from_read(read));
        true
    }

    pub fn editor_wants(&self) -> EditorWants {
        EditorWants {
            home: self.home.clone(),
            open: self
                .editors
                .iter()
                .filter(|e| !e.is_new())
                .map(|e| e.name.clone())
                .collect(),
            chosen: self.chip.clone(),
            writes: self.writes,
        }
    }

    pub fn sync_editors_with(&mut self, mut reads: Vec<EditorRead>, writes: u64) {
        let Some(data) = self.home_data().and_then(|d| d.loadout()) else {
            return;
        };
        if !data.on {
            self.editors.clear();
            return;
        }
        if writes != self.writes {
            reads.clear();
        }
        let present: Vec<String> = data.chips.iter().map(|c| c.name.clone()).collect();
        self.editors.retain_mut(|e| {
            if e.is_new() || present.contains(&e.name) {
                return true;
            }
            if e.dirty() {
                e.changed_on_disk = true;
                true
            } else {
                false
            }
        });
        for e in &mut self.editors {
            if let Some(at) = reads.iter().position(|r| r.name == e.name) {
                e.apply_read(reads.swap_remove(at));
            }
        }
        self.ensure_editor_with(&mut reads);
    }

    pub fn sync_editors(&mut self) {
        let Some(data) = self.home_data().and_then(|d| d.loadout()) else {
            return;
        };
        let wants = self.editor_wants();
        let reads = read_editors(&wants.home, &wants.open, wants.chosen.as_deref(), data);
        self.sync_editors_with(reads, wants.writes);
    }

    pub fn reload_loadout(&mut self) {
        self.writes += 1;
        let wants = self.editor_wants();
        self.loadout_loader.request(wants, |wants| {
            let data = loadout::load(&wants.home);
            let editors = read_editors(&wants.home, &wants.open, wants.chosen.as_deref(), &data);
            LoadoutRead {
                data,
                editors,
                writes: wants.writes,
            }
        });
    }

    pub fn reload_loadout_now(&mut self) {
        self.writes += 1;
        let fresh = loadout::load(&self.home);
        if let Some(d) = self.home_data_mut() {
            d.loadout = Ok(fresh);
        }
        self.sync_editors();
    }

    pub fn land_loadout(&mut self) -> bool {
        let Some(read) = self.loadout_loader.take() else {
            return false;
        };
        let Some(d) = self.home_data_mut() else {
            return false;
        };
        d.loadout = Ok(read.data);
        self.sync_editors_with(read.editors, read.writes);
        true
    }

    pub fn open_turn_on_sheet(&mut self) {
        if self.confirm.is_some() || self.person.why_not_to("Turning on chips").is_some() {
            return;
        }
        self.confirm = Some(Confirm {
            sheet: Sheet::TurnOn(plan_turn_on(&self.home)),
            problem: None,
            refused: false,
            details: false,
        });
    }

    pub fn confirm_turn_on(&mut self) {
        let Some(Confirm {
            sheet: Sheet::TurnOn(_),
            ..
        }) = &self.confirm
        else {
            return;
        };
        if self.chips_loader.is_pending() {
            return;
        }
        let (home, person) = (self.home.clone(), self.person);
        self.chips_loader.request((home, person), |(home, person)| {
            confirm_turn_on(&home, &person)
        });
    }

    pub fn land_turn_on(&mut self) -> bool {
        let Some(done) = self.chips_loader.take() else {
            return false;
        };
        match done {
            Ok(_) | Err(Failure::Write(WriteError::AlreadyOn(_))) => {
                if matches!(
                    self.confirm,
                    Some(Confirm {
                        sheet: Sheet::TurnOn(_),
                        ..
                    })
                ) {
                    self.confirm = None;
                }
                self.reload_loadout();
                self.toast(Toast::done("Chips are on"));
            }
            Err(f) => self.fail(f),
        }
        true
    }

    pub fn open_save_sheet(&mut self) {
        if self.confirm.is_some() || self.refuse() {
            return;
        }
        let Some(name) = self.shown_chip() else {
            return;
        };
        let Some(editor) = self.editor(&name) else {
            return;
        };
        let why = match &editor.mode {
            Mode::ReadOnly(why) => Some(why.clone()),
            Mode::Edit if editor.verdict() == Verdict::Unchanged && !editor.changed_on_disk => {
                return;
            }
            Mode::Edit => crate::loadout_view::save_why(None, editor),
        };
        if let Some(why) = why {
            self.toast(Toast::refused("Can't save this chip").detail(why));
            return;
        }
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
                    details: false,
                });
            }
            Err(why) => editor.note = Some(why),
        }
    }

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
                    details: false,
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

    pub fn toggle_sheet_details(&mut self) {
        if let Some(c) = &mut self.confirm {
            c.details = !c.details;
        }
    }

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
                    e.reopen_from_write(&plan);
                }
                self.reload_loadout();
                let detail = match &done.undo {
                    UndoStatus::Unavailable(why) => Some(format!("It can't be undone: {why}.")),
                    UndoStatus::Failed(why) => {
                        Some(format!("Written, but it can't be undone: {why}."))
                    }
                    _ => None,
                };
                self.push_toast(
                    format!("Saved {}", plan.name),
                    detail,
                    undoable.then(|| plan.name.clone()),
                );
            }
            Err(Failure::Write(WriteError::Changed { .. })) => {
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
                    self.editors.retain(|e| e.name != plan.name);
                    if self.chip.as_deref() == Some(plan.name.as_str()) {
                        self.chip = None;
                    }
                } else if let Some(e) = self.editor_mut(&plan.name) {
                    let file = chips::read_for_edit(&home, &plan.name).ok().flatten();
                    e.reopen(file);
                    e.refresh_undo(&home);
                }
                self.push_toast(format!("Undid the save of {}", plan.name), None, None);
            }
            Err(f) => {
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

    fn fail(&mut self, f: Failure) {
        if let Some(c) = self.confirm.as_mut() {
            c.problem = Some(f.sentence());
        }
    }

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

    pub fn reload_editor(&mut self) {
        self.revert();
    }

    pub fn start_new_chip(&mut self) {
        if self
            .home_data()
            .and_then(|d| d.loadout())
            .is_some_and(|l| !l.on)
        {
            self.open_turn_on_sheet();
            return;
        }
        if self.new_chip.is_none() {
            let mut name = TextEdit::default();
            name.focused = true;
            self.new_chip = Some(NewChip { name });
        }
    }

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

    pub fn push_toast(&mut self, title: String, detail: Option<String>, undo: Option<String>) {
        let mut toast = match undo {
            Some(name) => Toast::undo(title, chip_undo(name)),
            None => Toast::done(title),
        };
        if let Some(d) = detail {
            toast = toast.detail(d);
        }
        self.toast(toast);
    }
}

fn chip_undo(name: String) -> Undo {
    Undo::sheet(move |s: &mut State| s.open_undo_sheet(&name))
}

impl Editor {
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
