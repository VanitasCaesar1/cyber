//! What the search sheet finds: kept rules, notes and sessions for a query, read through
//! `hippo-core`, grouped and cut to five a group (desktop.md, Search).
//!
//! Sessions are `hippo recall`'s own turns (`Index::recall`), one row per session. The engine
//! has no search for rules or notes, so those two match a case-insensitive substring of the
//! rule's title and text, and of a note's title, path and text. Nothing is written: the design
//! has an empty search appended to `logs/searches.jsonl`, which no engine code writes yet and
//! which the app, a reader in this stage, does not.

use std::path::{Path, PathBuf};

use hippo_core::config::{Config, Workspace};
use hippo_core::index::{Hit, Index};
use hippo_core::lessons::{self, Status};
use hippo_core::notes::Notes;
use hippo_core::usage::local_offset_at;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::data::agent_name;

/// The most rows a group shows.
pub const PER_GROUP: usize = 5;
/// The turns asked of the index, so that grouping by session still fills a group.
const TURNS: usize = 60;

/// What ↵ does on a row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Copy this text (the first stages do not open Memory or a session sheet).
    Copy(String),
    /// Open the file in the person's editor.
    Open(PathBuf),
}

/// One result row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub key: String,
    pub title: String,
    pub detail: String,
    pub action: Action,
}

/// One group: how many matched, and the first [`PER_GROUP`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Group {
    pub total: usize,
    pub items: Vec<Item>,
}

/// The three groups of one query.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Results {
    pub query: String,
    pub memory: Group,
    pub notes: Group,
    pub sessions: Group,
    /// A part could not be read: why, in one sentence.
    pub problem: Option<String>,
}

impl Results {
    pub fn is_empty(&self) -> bool {
        self.memory.total + self.notes.total + self.sessions.total == 0
    }

    /// Every shown row in the order they are drawn, for the arrow keys.
    pub fn rows(&self) -> Vec<&Item> {
        self.memory
            .items
            .iter()
            .chain(&self.notes.items)
            .chain(&self.sessions.items)
            .collect()
    }
}

/// Searches `home` for `query`. An empty query finds nothing.
pub fn search(home: &Path, query: &str) -> Results {
    let query = query.trim();
    let mut out = Results {
        query: query.to_owned(),
        ..Results::default()
    };
    if query.is_empty() {
        return out;
    }
    let cfg = Config::load_quiet_in(home).ok();
    let lessons = lessons::list(home).unwrap_or_default();
    out.memory = group(memory_matches(
        lessons
            .iter()
            .filter(|l| l.status == Status::Kept)
            .map(|l| (l.id.to_string(), l.title.clone(), l.rule.clone())),
        query,
    ));
    let mut problems: Vec<String> = Vec::new();
    match cfg.as_ref().map(Workspace::load_optional_read_only) {
        Some(Ok(Some(ws))) => match Notes::scan(&ws.notes_root()) {
            Ok(notes) => {
                let rows = notes.notes.iter().map(|(path, note)| {
                    (
                        ws.notes_root().join(path),
                        path.clone(),
                        note.title(),
                        String::from_utf8_lossy(&note.body).into_owned(),
                    )
                });
                out.notes = group(note_matches(rows, query));
            }
            Err(e) => problems.push(format!("Notes can't be searched: {e}")),
        },
        Some(Err(e)) => problems.push(format!("Notes can't be searched: {e}")),
        Some(Ok(None)) | None => {}
    }
    // Read-only: a search must not create the index, nor change a row of it.
    match Index::open_read_only(home) {
        Ok(index) => match index.recall(query, TURNS, false) {
            Ok(hits) => out.sessions = group(session_rows(&hits)),
            Err(e) => problems.push(format!("Sessions can't be searched: {e}")),
        },
        Err(hippo_core::error::Error::MissingIndex) => {}
        Err(e) => problems.push(format!("Sessions can't be searched: {e}")),
    }
    if !problems.is_empty() {
        out.problem = Some(problems.join(" "));
    }
    out
}

fn group(items: Vec<Item>) -> Group {
    Group {
        total: items.len(),
        items: items.into_iter().take(PER_GROUP).collect(),
    }
}

fn contains(hay: &str, needle_lower: &str) -> bool {
    hay.to_lowercase().contains(needle_lower)
}

/// Kept rules whose title or text holds the query: `(id, title, rule)` in, rows out.
pub fn memory_matches(
    rules: impl Iterator<Item = (String, String, String)>,
    query: &str,
) -> Vec<Item> {
    let q = query.to_lowercase();
    rules
        .filter(|(_, title, rule)| contains(title, &q) || contains(rule, &q))
        .map(|(id, title, rule)| Item {
            key: format!("memory/{id}"),
            title,
            detail: one_line(&rule),
            action: Action::Copy(rule),
        })
        .collect()
}

/// Notes whose title, path or text holds the query: `(full path, path in the notes folder,
/// title, text)` in, rows out.
pub fn note_matches(
    notes: impl Iterator<Item = (PathBuf, PathBuf, String, String)>,
    query: &str,
) -> Vec<Item> {
    let q = query.to_lowercase();
    notes
        .filter(|(_, rel, title, body)| {
            contains(title, &q) || contains(&rel.to_string_lossy(), &q) || contains(body, &q)
        })
        .map(|(full, rel, title, _)| Item {
            key: format!("note/{}", rel.display()),
            title,
            detail: rel
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .map_or_else(|| "Notes".to_owned(), |p| p.display().to_string()),
            action: Action::Open(full),
        })
        .collect()
}

/// One row per session, in the order the index ranked its best turn.
pub fn session_rows(hits: &[Hit]) -> Vec<Item> {
    let mut seen: Vec<&str> = Vec::new();
    let mut out = Vec::new();
    for hit in hits {
        if seen.contains(&hit.session.as_str()) {
            continue;
        }
        seen.push(&hit.session);
        out.push(Item {
            key: format!("session/{}", hit.session),
            title: format!("{}, {}", agent_name(&hit.tool), day_label(&hit.ts)),
            detail: one_line(&hit.snippet),
            action: Action::Copy(format!("hippo show session {}", hit.session)),
        });
    }
    out
}

/// "9 Dec": an RFC 3339 time as the local day, or the text itself when it does not parse.
pub fn day_label(ts: &str) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    match OffsetDateTime::parse(ts, &Rfc3339) {
        Ok(t) => {
            let d = t.to_offset(local_offset_at(t)).date();
            format!("{} {}", d.day(), MONTHS[u8::from(d.month()) as usize - 1])
        }
        Err(_) => ts.to_owned(),
    }
}

/// A snippet on one line: whitespace runs become one space.
pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(session: &str, tool: &str, snippet: &str) -> Hit {
        Hit {
            session: session.to_owned(),
            tool: tool.to_owned(),
            ordinal: 1,
            role: "user".to_owned(),
            ts: "2026-12-09T18:55:36Z".to_owned(),
            tool_name: None,
            snippet: snippet.to_owned(),
            score: -1.0,
        }
    }

    #[test]
    fn an_empty_query_finds_nothing_and_reads_nothing() {
        let r = search(Path::new("/nonexistent-hippo-home"), "   ");
        assert!(r.is_empty() && r.problem.is_none() && r.query.is_empty());
    }

    #[test]
    fn a_home_that_is_not_there_finds_nothing_without_a_problem() {
        let r = search(Path::new("/nonexistent-hippo-home"), "migrations");
        assert!(r.is_empty());
        assert_eq!(r.problem, None);
    }

    #[test]
    fn rules_match_their_title_or_text_in_any_case() {
        let rules = vec![
            (
                "1".to_owned(),
                "Run migrations before tests".to_owned(),
                "Always.".to_owned(),
            ),
            (
                "2".to_owned(),
                "Deploys".to_owned(),
                "Tag a release; run MIGRATIONS first.".to_owned(),
            ),
            (
                "3".to_owned(),
                "Style".to_owned(),
                "Prefer small diffs.".to_owned(),
            ),
        ];
        let rows = memory_matches(rules.into_iter(), "Migrations");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].key, "memory/1");
        assert_eq!(
            rows[1].action,
            Action::Copy("Tag a release; run MIGRATIONS first.".to_owned())
        );
    }

    #[test]
    fn notes_match_title_path_or_text_and_open_by_their_full_path() {
        let notes = vec![(
            PathBuf::from("/ws/notes/db/Schema.md"),
            PathBuf::from("db/Schema.md"),
            "Schema".to_owned(),
            "How migrations run".to_owned(),
        )];
        let rows = note_matches(notes.clone().into_iter(), "migrations");
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0].action,
            Action::Open(PathBuf::from("/ws/notes/db/Schema.md"))
        );
        assert_eq!(note_matches(notes.clone().into_iter(), "db/").len(), 1);
        assert!(note_matches(notes.into_iter(), "zebra").is_empty());
    }

    #[test]
    fn sessions_are_one_row_each_in_ranked_order() {
        let hits = vec![
            hit("a", "claude-code", "ran\nthe migrations"),
            hit("b", "codex", "migrations again"),
            hit("a", "claude-code", "a second turn of a"),
        ];
        let rows = session_rows(&hits);
        assert_eq!(rows.len(), 2);
        assert_eq!(
            rows[0].detail, "ran the migrations",
            "a snippet is one line"
        );
        assert!(rows[0].title.starts_with("Claude Code, "));
        assert_eq!(
            rows[1].action,
            Action::Copy("hippo show session b".to_owned())
        );
    }

    #[test]
    fn a_group_counts_all_and_shows_five() {
        let items: Vec<Item> = (0..8)
            .map(|i| Item {
                key: i.to_string(),
                title: String::new(),
                detail: String::new(),
                action: Action::Copy(String::new()),
            })
            .collect();
        let g = group(items);
        assert_eq!((g.total, g.items.len()), (8, PER_GROUP));
    }

    #[test]
    fn a_day_is_shown_short_and_a_bad_time_as_it_is() {
        assert_eq!(day_label("not a time"), "not a time");
        assert!(day_label("2026-12-09T12:00:00Z").ends_with("Dec"));
    }
}
