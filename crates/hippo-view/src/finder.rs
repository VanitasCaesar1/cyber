//! The finder's rows: every note and every session.

use std::path::PathBuf;

use crate::brain::Brain;
use crate::sessions::Sessions;
use crate::text::visible;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinderKind {
    Note,
    Session,
}

/// What a row opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FinderKey {
    /// A note's workspace path.
    Note(PathBuf),
    /// A session's id.
    Session(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinderRow {
    pub kind: FinderKind,
    /// What the query is matched against and what is drawn.
    pub text: String,
    /// Where the title ends in `text`; the path, or the date and id, follow
    /// it after a space, and the app draws them apart.
    pub title_len: usize,
    /// What the app draws after the title, whole: a note's folder
    /// (`notes/Runbooks`), a session's day (`3 Nov`, with the year when it
    /// is not this one). The id is matched, not shown.
    pub meta: String,
    pub key: FinderKey,
}

/// Notes first, then sessions. A note's text is `<title> <workspace path>`;
/// a session's `<title> <YYYY-MM-DD> <id>` (its UTC start date), where the
/// title is what `title` gives for the id, else the task. What a person
/// types is a title, so it leads: a path or an id first costs the match its
/// skipped characters. A session record that does not load has no id and
/// no row. Text from files goes through [`visible`], and line breaks become
/// spaces so a row is one line.
pub fn rows(
    brain: &Brain,
    sessions: &Sessions,
    title: impl Fn(&str) -> Option<String>,
) -> Vec<FinderRow> {
    let this_year = time::OffsetDateTime::now_utc().year();
    let notes = brain.rows.iter().map(|row| FinderRow {
        kind: FinderKind::Note,
        text: visible(&format!("{} {}", row.title, row.path.display())),
        title_len: visible(&row.title).len(),
        meta: visible(
            &row.path
                .parent()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
        ),
        key: FinderKey::Note(row.path.clone()),
    });
    let sessions = sessions
        .rows
        .iter()
        .filter_map(|listed| listed.record.as_ref().ok())
        .map(|row| {
            let name = title(&row.id).unwrap_or_else(|| row.task.clone());
            let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
            let date = row.started.to_offset(time::UtcOffset::UTC).date();
            FinderRow {
                kind: FinderKind::Session,
                text: visible(&format!("{name} {date} {}", row.id)),
                title_len: visible(&name).len(),
                meta: day(date, this_year),
                key: FinderKey::Session(row.id.clone()),
            }
        });
    notes.chain(sessions).collect()
}

/// `3 Nov`, or `3 Nov 2025` in another year.
pub fn day(date: time::Date, this_year: i32) -> String {
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ][usize::from(u8::from(date.month())) - 1];
    if date.year() == this_year {
        format!("{} {month}", date.day())
    } else {
        format!("{} {month} {}", date.day(), date.year())
    }
}
