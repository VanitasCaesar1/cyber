//! `cyber chip list`, `show`, `write` and `undo`: the chips in
//! `$CYBER_HOME/chips/` (`docs/designs/chips.md`).
//!
//! `list` and `show` are read-only. `show` prints what the `cyber_chip` MCP
//! tool returns, and exits 0 on a miss too: the miss line is the answer, and
//! an agent's shell tool would otherwise report a failure instead of reading
//! it.
//!
//! `write` and `undo` are for the person: they refuse an agent's marker and
//! a missing terminal before anything is read or shown, print the whole
//! change as a diff with every hidden character escaped, ask `[y/N]` on
//! the terminal, and only after the `y` build the
//! `accept::PersonConfirmed` that `chips::write` and `chips::undo` need.
//! The text comes from a file, never stdin: stdin is the terminal the
//! question is asked on.

use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::Result;
use cyber_core::accept::{Action, PersonConfirmed};
use cyber_core::chips::{
    self, Editable, Expected, Listed, Problem, UndoStatus, Unreadable, WriteError,
};
use cyber_core::packs::{escape, escape_block};
use serde_json::{json, Value};

#[derive(clap::Subcommand)]
pub enum Command {
    /// One line per chip: its name and first `# ` heading, or what is wrong with it
    List {
        /// Print one JSON array
        #[arg(long)]
        json: bool,
    },
    /// Print a chip under its header, or the line that says why it can't be loaded (exits 0 either way)
    Show {
        /// The chip's name: its file name without `.md`
        name: String,
    },
    /// Make or replace a chip with the text of a file. For you, at a terminal: it shows the change and asks
    Write {
        /// The chip's name: its file name without `.md`
        name: String,
        /// The file holding the new text, at most 9 000 bytes (read once, never from stdin)
        #[arg(long)]
        from: PathBuf,
    },
    /// Put back what the last `cyber chip write` replaced, or delete the chip it created. For you, at a terminal: it shows the change and asks
    Undo {
        /// The chip's name
        name: String,
    },
}

pub fn run(command: Command) -> Result<ExitCode> {
    let home = cyber_core::config::home();
    let mut out = io::stdout().lock();
    match command {
        Command::List { json } => out.write_all(list(&home, json).as_bytes())?,
        Command::Show { name } => out.write_all(show(&home, &name).as_bytes())?,
        Command::Write { name, from } => {
            drop(out);
            return Ok(refuse_or(write(&home, &name, &from)));
        }
        Command::Undo { name } => {
            drop(out);
            return Ok(refuse_or(undo(&home, &name)));
        }
    }
    out.flush()?;
    Ok(ExitCode::SUCCESS)
}

/// Exit 0 when the command did what was asked; else the line on stderr and
/// exit 1: a refusal, or a `n`.
fn refuse_or(result: std::result::Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(line) => {
            eprintln!("{line}");
            ExitCode::FAILURE
        }
    }
}

/// What `cyber chip write` shows before its question, and what it asks.
#[derive(Debug)]
pub struct WritePlan {
    pub name: String,
    /// The bytes shown, and the only bytes written.
    pub bytes: Vec<u8>,
    /// What the person read from the chip, for the write to compare.
    pub expected: Expected,
    /// The diff, the summary line and any warning, escaped for a terminal.
    pub shown: String,
    pub question: String,
}

/// Checks 1 to 4, then reads the chip once and builds what is shown
/// (`docs/designs/chips.md`, "Writing a chip", steps 2 and 3).
pub fn plan_write(
    home: &Path,
    name: &str,
    from: &Path,
) -> std::result::Result<WritePlan, WriteError> {
    chips::check_on(home)?;
    let name = chips::check_name(name)?;
    let bytes = chips::read_source(from, &name)?;
    let new_text = chips::check_text(&name, &bytes)?.to_owned();
    let current = chips::read_for_edit(home, &name)?;
    let old_text = current.as_ref().map(lossy);
    if old_text.as_deref() == Some(new_text.as_str()) {
        return Err(WriteError::Unchanged { name });
    }
    let new_bytes = new_text.len() as u64;
    let source = escape(&from.display().to_string());
    let old_label = if current.is_some() {
        format!("{name} (on disk)")
    } else {
        format!("{name} (new)")
    };
    let diff = chips::unified_diff(
        &old_label,
        &format!("{name} (from {source})"),
        old_text.as_deref(),
        &new_text,
    );
    let summary = match &current {
        Some(c) => format!(
            "{name}: {} -> {} bytes of {}, {}.",
            chips::grouped(c.bytes.len() as u64),
            chips::grouped(new_bytes),
            chips::grouped(chips::CAP),
            lines(diff.changed()),
        ),
        None => format!(
            "new chip {name}: {} bytes of {}.",
            chips::grouped(new_bytes),
            chips::grouped(chips::CAP)
        ),
    };
    let mut shown = diff.text;
    shown.push_str(&summary);
    shown.push('\n');
    if let Some(why) = current.as_ref().and_then(|c| c.why_not_undoable(&name)) {
        shown.push_str(&format!("This save can't be undone: {why}.\n"));
    }
    Ok(WritePlan {
        question: format!("Write chip {name}? [y/N] "),
        expected: match current {
            Some(c) => Expected::Bytes(c.bytes),
            None => Expected::Absent,
        },
        shown: escape_block(&shown),
        name,
        bytes,
    })
}

fn lossy(c: &Editable) -> String {
    c.text
        .clone()
        .unwrap_or_else(|| String::from_utf8_lossy(&c.bytes).into_owned())
}

fn lines(n: usize) -> String {
    format!("{n} line{} changed", if n == 1 { "" } else { "s" })
}

/// `cyber chip write <name> --from <file>`.
fn write(home: &Path, name: &str, from: &Path) -> std::result::Result<(), String> {
    // 1. The person check, before anything is read or shown.
    if let Some(why) = cyber_core::accept::person_refusal("cyber chip write") {
        return Err(why);
    }
    // 2 and 3. One read of the file and of the chip; the diff and the line.
    let plan = plan_write(home, name, from).map_err(|e| e.to_string())?;
    print!("{}{}", plan.shown, plan.question);
    // 4. Only `y` goes on; it writes the bytes it showed.
    if !said_yes() {
        return Err("nothing written".to_owned());
    }
    let proof = PersonConfirmed::terminal_yes(Action::ChipWrite {
        name: plan.name.clone(),
        after_sha256: chips::digest(&plan.bytes),
    })?;
    let done = chips::write(home, &plan.name, &plan.bytes, &plan.expected, proof)
        .map_err(|e| e.to_string())?;
    println!(
        "wrote chip {}: {} bytes.",
        done.name,
        chips::grouped(done.after.bytes)
    );
    match done.undo {
        UndoStatus::Recorded => {}
        UndoStatus::Unavailable(why) => println!("It can't be undone: {why}."),
        UndoStatus::Failed(why) => println!("written, but it can't be undone: {why}"),
    }
    if let Some(why) = done.log_error {
        eprintln!("cyber: written, but the write log could not be updated: {why}");
    }
    Ok(())
}

/// What `cyber chip undo` shows before its question, and what it asks.
#[derive(Debug)]
pub struct UndoPlan {
    pub name: String,
    /// The SHA-256 of the record whose diff is shown: what the yes binds to.
    pub record_sha256: String,
    pub shown: String,
    pub question: String,
}

/// Reads the undo record once and builds what is shown.
pub fn plan_undo(home: &Path, name: &str) -> std::result::Result<UndoPlan, WriteError> {
    chips::check_on(home)?;
    let name = chips::check_name(name)?;
    let view = chips::undo_record(home, &name)?
        .ok_or_else(|| WriteError::NothingToUndo { name: name.clone() })?;
    if !view.undoable {
        return Err(WriteError::ChangedAfterWrite { name });
    }
    let on_disk = &view.record.after;
    let diff = chips::unified_diff(
        &format!("{name} (on disk)"),
        &match &view.record.before {
            Some(_) => format!("{name} (before cyber chip write)"),
            None => format!("{name} (deleted)"),
        },
        Some(on_disk),
        view.record.before.as_deref().unwrap_or(""),
    );
    let when = when(&view.record.at);
    let question = match &view.record.before {
        Some(_) => {
            format!("Put back chip {name} as it was before cyber chip write on {when}? [y/N] ")
        }
        None => format!("Delete chip {name}, which cyber chip write created on {when}? [y/N] "),
    };
    Ok(UndoPlan {
        shown: escape_block(&diff.text),
        record_sha256: view.record_sha256,
        question,
        name,
    })
}

/// `10 Dec 2026 at 14:02 UTC`.
fn when(at: &time::OffsetDateTime) -> String {
    const FORMAT: &[time::format_description::BorrowedFormatItem<'static>] = time::macros::format_description!(
        "[day padding:none] [month repr:short] [year] at [hour]:[minute] UTC"
    );
    at.to_offset(time::UtcOffset::UTC)
        .format(FORMAT)
        .unwrap_or_else(|_| at.to_string())
}

/// `cyber chip undo <name>`.
fn undo(home: &Path, name: &str) -> std::result::Result<(), String> {
    if let Some(why) = cyber_core::accept::person_refusal("cyber chip undo") {
        return Err(why);
    }
    let plan = plan_undo(home, name).map_err(|e| e.to_string())?;
    print!("{}{}", plan.shown, plan.question);
    if !said_yes() {
        return Err("nothing undone".to_owned());
    }
    let proof = PersonConfirmed::terminal_yes(Action::ChipUndo {
        name: plan.name.clone(),
        record_sha256: plan.record_sha256.clone(),
    })?;
    let done = chips::undo(home, &plan.name, proof).map_err(|e| e.to_string())?;
    if done.deleted {
        println!("deleted chip {}.", done.name);
    } else {
        println!("put back chip {}.", done.name);
    }
    if let Some(why) = done.log_error {
        eprintln!("cyber: undone, but the write log could not be updated: {why}");
    }
    Ok(())
}

/// Reads the person's answer from the terminal: `y`, `Y` or `yes`, as
/// `cyber accept` takes it. Anything else, and the end of input, is no.
fn said_yes() -> bool {
    let _ = io::stdout().flush();
    let mut answer = String::new();
    if io::stdin().lock().read_line(&mut answer).is_err() {
        return false;
    }
    matches!(answer.trim(), "y" | "Y" | "yes")
}

/// What `cyber chip show <name>` prints and `cyber_chip` returns: the chip
/// under its header, or one line saying why not, ending in a line feed.
pub fn show(home: &Path, name: &str) -> String {
    if !chips::on(home) {
        return off(home);
    }
    let mut text = match chips::read(home, name) {
        Ok(chip) => chip.delivered(),
        Err(miss) => chips::miss_line(name, miss, &chips::deliverable(home)),
    };
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

/// What `cyber chip list` prints.
fn list(home: &Path, json: bool) -> String {
    let Some(listed) = chips::list(home) else {
        return if json { "[]\n".to_owned() } else { off(home) };
    };
    if json {
        let rows: Vec<Value> = listed.iter().map(row_json).collect();
        return format!("{}\n", Value::Array(rows));
    }
    listed.iter().map(row_text).collect()
}

fn off(home: &Path) -> String {
    format!(
        "cyber: chips are off; create {} to turn them on.\n",
        chips::dir(home).display()
    )
}

fn row_text(l: &Listed) -> String {
    let after = match (l.problem, &l.heading) {
        (None, Some(h)) => h.clone(),
        (None, None) => return format!("{}\n", l.name),
        (Some(Problem::OverCap), _) => format!("over cap ({} bytes)", l.bytes),
        (Some(Problem::Unreadable(u)), _) => format!("unreadable ({})", reason(u)),
        (Some(Problem::BadName), _) => "bad name".to_owned(),
    };
    format!("{}\t{after}\n", l.name)
}

fn row_json(l: &Listed) -> Value {
    let problem = l.problem.map(|p| match p {
        Problem::OverCap => "over-cap",
        Problem::Unreadable(_) => "unreadable",
        Problem::BadName => "bad-name",
    });
    json!({ "name": l.name, "heading": l.heading, "bytes": l.bytes, "problem": problem })
}

fn reason(u: Unreadable) -> &'static str {
    match u {
        Unreadable::NotRegular => "not a regular file",
        Unreadable::Empty => "empty",
        Unreadable::NotUtf8 => "not UTF-8 text",
        Unreadable::Failed => "could not be read",
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn home() -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir_all(chips::dir(home.path())).unwrap();
        home
    }

    fn file(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let p = dir.join(name);
        fs::write(&p, bytes).unwrap();
        p
    }

    #[test]
    fn a_new_chip_shows_a_diff_against_nothing_and_one_summary_line() {
        let h = home();
        let from = file(h.path(), "in.md", b"# Craft\nrun the linter\n");
        let plan = plan_write(h.path(), "Craft", &from).unwrap();
        assert_eq!(plan.name, "craft");
        assert_eq!(plan.expected, Expected::Absent);
        assert_eq!(plan.bytes, b"# Craft\nrun the linter\n");
        assert!(plan.shown.starts_with("--- craft (new)\n+++ craft (from "));
        assert!(plan
            .shown
            .contains("@@ -0,0 +1,2 @@\n+# Craft\n+run the linter\n"));
        assert!(plan.shown.ends_with("new chip craft: 23 bytes of 9 000.\n"));
        assert_eq!(plan.question, "Write chip craft? [y/N] ");
    }

    #[test]
    fn a_replace_shows_the_diff_the_sizes_and_the_lines_changed() {
        let h = home();
        fs::write(chips::dir(h.path()).join("craft.md"), "# Craft\none\ntwo\n").unwrap();
        let from = file(h.path(), "in.md", b"# Craft\nONE\ntwo\nthree\n");
        let plan = plan_write(h.path(), "craft", &from).unwrap();
        assert_eq!(
            plan.expected,
            Expected::Bytes(b"# Craft\none\ntwo\n".to_vec())
        );
        assert!(plan
            .shown
            .starts_with("--- craft (on disk)\n+++ craft (from "));
        assert!(plan
            .shown
            .contains("\n # Craft\n-one\n+ONE\n two\n+three\n"));
        assert!(
            plan.shown
                .ends_with("craft: 16 -> 22 bytes of 9 000, 2 lines changed.\n"),
            "{}",
            plan.shown
        );
        assert!(!plan.shown.contains("can't be undone"));
    }

    #[test]
    fn what_is_already_on_disk_is_escaped_never_sent_to_the_terminal_raw() {
        let h = home();
        // Another editor left control and direction characters in the chip.
        fs::write(
            chips::dir(h.path()).join("craft.md"),
            "# Craft\n\u{1b}[31mred\u{1b}[0m\nab\u{202e}cd\n",
        )
        .unwrap();
        let from = file(h.path(), "in.md", b"# Craft\nclean\n");
        let plan = plan_write(h.path(), "craft", &from).unwrap();
        assert!(!plan.shown.contains('\u{1b}'));
        assert!(!plan.shown.contains('\u{202e}'));
        assert!(
            plan.shown.contains("-\\u{1b}[31mred\\u{1b}[0m\n"),
            "{}",
            plan.shown
        );
        assert!(plan.shown.contains("-ab\\u{202e}cd\n"));
        // The save can't be undone, and the question says so.
        assert!(plan.shown.contains(
            "This save can't be undone: the chip on disk has a control or direction character.\n"
        ));
    }

    #[test]
    fn a_path_with_a_line_feed_or_escape_cannot_start_a_line_of_its_own() {
        let h = home();
        let from = file(h.path(), "in\n+++ forged\u{1b}[2J.md", b"# Craft\n");
        let plan = plan_write(h.path(), "craft", &from).unwrap();
        assert!(!plan.shown.contains('\u{1b}'));
        assert!(!plan.shown.contains("\n+++ forged"), "{}", plan.shown);
        assert_eq!(plan.shown.matches("\n+++ ").count(), 1);
    }

    #[test]
    fn a_chip_over_the_cap_on_disk_says_the_save_cannot_be_undone() {
        let h = home();
        fs::write(chips::dir(h.path()).join("craft.md"), "x\n".repeat(4_560)).unwrap();
        let from = file(h.path(), "in.md", b"# short\n");
        let plan = plan_write(h.path(), "craft", &from).unwrap();
        assert!(plan
            .shown
            .contains("craft: 9 120 -> 8 bytes of 9 000, 4560 lines changed.\n"));
        assert!(plan
            .shown
            .ends_with("This save can't be undone: the chip on disk is over the cap.\n"));
    }

    #[test]
    fn a_write_that_would_not_pass_is_refused_before_the_question() {
        let h = home();
        let bad = |bytes: &[u8]| {
            let from = file(h.path(), "bad.md", bytes);
            plan_write(h.path(), "craft", &from)
                .unwrap_err()
                .to_string()
        };
        assert!(
            bad(&vec![b'a'; 9_412]).contains("craft would be 9 412 bytes, over the 9 000-byte cap")
        );
        assert!(bad(b"a\n\x1b[2Jb\n").contains("control character (U+001B) on line 2"));
        assert!(bad(b"  \n").contains("would be empty"));
        assert!(bad(&[0xff, 0xfe]).contains("not UTF-8"));
        let same = file(h.path(), "same.md", b"# same\n");
        fs::write(chips::dir(h.path()).join("craft.md"), "# same\n").unwrap();
        assert_eq!(
            plan_write(h.path(), "craft", &same)
                .unwrap_err()
                .to_string(),
            "cyber: craft already holds that text; nothing written."
        );
        // A symlink as --from, a missing file, a bad name, no folder.
        let target = file(h.path(), "target.md", b"# t\n");
        let link = h.path().join("link.md");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(plan_write(h.path(), "ops", &link)
            .unwrap_err()
            .to_string()
            .contains("is not a regular file"));
        assert!(plan_write(h.path(), "ops", &h.path().join("missing.md")).is_err());
        assert!(plan_write(h.path(), "../x", &target)
            .unwrap_err()
            .to_string()
            .contains("is not a chip name"));
        let bare = tempfile::tempdir().unwrap();
        let err = plan_write(bare.path(), "ops", &target)
            .unwrap_err()
            .to_string();
        assert!(err.starts_with("cyber: chips are off; create "), "{err}");
        assert!(!chips::dir(bare.path()).exists());
    }

    fn record(h: &Path, name: &str, before: Option<&str>, after: &str) {
        fs::create_dir_all(chips::undo_dir(h)).unwrap();
        let body = json!({"at": "2026-12-10T14:02:30Z", "before": before, "after": after});
        fs::write(
            chips::undo_dir(h).join(format!("{name}.json")),
            body.to_string(),
        )
        .unwrap();
    }

    #[test]
    fn undo_shows_the_diff_back_and_asks_with_the_date() {
        let h = home();
        fs::write(chips::dir(h.path()).join("craft.md"), "# two\n").unwrap();
        record(h.path(), "craft", Some("# one\n"), "# two\n");
        let plan = plan_undo(h.path(), "craft").unwrap();
        assert!(plan
            .shown
            .contains("--- craft (on disk)\n+++ craft (before cyber chip write)\n"));
        assert!(plan.shown.contains("-# two\n+# one\n"));
        assert_eq!(
            plan.question,
            "Put back chip craft as it was before cyber chip write on 10 Dec 2026 at 14:02 UTC? [y/N] "
        );
        assert_eq!(plan.record_sha256.len(), 64);
    }

    #[test]
    fn undo_of_a_new_chip_asks_to_delete_it() {
        let h = home();
        fs::write(chips::dir(h.path()).join("ops.md"), "# Ops\n").unwrap();
        record(h.path(), "ops", None, "# Ops\n");
        let plan = plan_undo(h.path(), "ops").unwrap();
        assert_eq!(
            plan.question,
            "Delete chip ops, which cyber chip write created on 10 Dec 2026 at 14:02 UTC? [y/N] "
        );
        assert!(plan.shown.contains("+++ ops (deleted)\n"));
        assert!(plan.shown.contains("-# Ops\n"));
    }

    #[test]
    fn undo_refuses_with_nothing_to_undo_a_later_edit_or_a_bad_record() {
        let h = home();
        assert_eq!(
            plan_undo(h.path(), "craft").unwrap_err().to_string(),
            "cyber: nothing to undo for craft."
        );
        fs::write(chips::dir(h.path()).join("craft.md"), "# edited\n").unwrap();
        record(h.path(), "craft", Some("# one\n"), "# two\n");
        assert_eq!(
            plan_undo(h.path(), "craft").unwrap_err().to_string(),
            "cyber: craft changed after cyber chip write; nothing undone."
        );
        fs::write(chips::undo_dir(h.path()).join("craft.json"), "{}").unwrap();
        assert!(plan_undo(h.path(), "craft")
            .unwrap_err()
            .to_string()
            .contains("is not one cyber chip write made"));
    }

    #[test]
    fn a_record_with_a_hidden_character_in_its_text_is_refused_not_shown() {
        let h = home();
        fs::write(chips::dir(h.path()).join("craft.md"), "# two\n").unwrap();
        record(h.path(), "craft", Some("# one\u{1b}[2J\n"), "# two\n");
        assert!(plan_undo(h.path(), "craft").is_err());
    }
}
