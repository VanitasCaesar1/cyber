use std::path::{Path, PathBuf};

use cyber_core::config::{Config, Workspace};
use std::collections::HashMap;

use cyber_core::index::{Hit, Index};
use cyber_core::lessons::{self, Status};
use cyber_core::notes::Notes;
use cyber_core::scope::StoredScope;
use cyber_core::usage::local_offset_at;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::data::agent_name;
use crate::settings_view::Pane;
use crate::ui::error::{AppError, ErrorCode};
use crate::ui::icons::Icon;
use crate::ui::state::{EmptyKind, Loadable};

pub const PER_GROUP: usize = 5;
pub const MOST: usize = 50;
pub const SNIPPET_CHARS: usize = 120;
const LEAD_CHARS: usize = 40;
const TURNS: usize = 60;
const OPENING_CHARS: usize = 80;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Copy(String),
    Open(PathBuf),
    Go(Place),
    OpenRule(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Home,
    Memory,
    Loadout,
    Activity,
    Settings,
    Pane(Pane),
    NewChip,
    ReadAgain,
    ToggleSidebar,
}

impl Place {
    pub fn all() -> Vec<Place> {
        let mut out = vec![
            Place::Home,
            Place::Memory,
            Place::Loadout,
            Place::Activity,
            Place::Settings,
        ];
        out.extend(Pane::ALL.into_iter().map(Place::Pane));
        out.extend([Place::NewChip, Place::ReadAgain, Place::ToggleSidebar]);
        out
    }

    pub fn title(self) -> &'static str {
        match self {
            Place::Home => "Home",
            Place::Memory => "Memory",
            Place::Loadout => "Chips",
            Place::Activity => "Activity",
            Place::Settings => "Settings",
            Place::Pane(p) => p.label(),
            Place::NewChip => "New chip",
            Place::ReadAgain => "Read again",
            Place::ToggleSidebar => "Toggle sidebar",
        }
    }

    pub fn within(self) -> &'static str {
        match self {
            Place::Home | Place::Memory | Place::Loadout | Place::Activity | Place::Settings => {
                "Page"
            }
            Place::Pane(_) => "Settings",
            Place::NewChip => "Chips",
            Place::ReadAgain | Place::ToggleSidebar => "View",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Place::Home => Icon::Home,
            Place::Memory => Icon::Memory,
            Place::Loadout => Icon::Loadout,
            Place::Activity => Icon::Activity,
            Place::Settings => Icon::Settings,
            Place::Pane(p) => p.icon(),
            Place::NewChip => Icon::Plus,
            Place::ReadAgain => Icon::Refresh,
            Place::ToggleSidebar => Icon::Sidebar,
        }
    }

    pub fn keys(self) -> Option<&'static str> {
        match self {
            Place::Home => Some("⌘1"),
            Place::Memory => Some("⌘2"),
            Place::Loadout => Some("⌘3"),
            Place::Activity => Some("⌘5"),
            Place::Settings => Some("⌘,"),
            Place::Pane(_) => None,
            Place::NewChip => Some("⌘N"),
            Place::ReadAgain => Some("⌘R"),
            Place::ToggleSidebar => Some("⌃⌘S"),
        }
    }

    fn matches(self, query: &str) -> bool {
        let asked: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        if asked.is_empty() {
            return false;
        }
        let words = |text: &str| -> Vec<String> {
            text.split(|c: char| !c.is_alphanumeric())
                .filter(|w| !w.is_empty())
                .map(str::to_lowercase)
                .collect()
        };
        let mut have = words(self.title());
        if asked.len() > 1 {
            have.extend(words(self.within()));
        }
        asked
            .iter()
            .all(|a| have.iter().any(|w| w.starts_with(a.as_str())))
    }
}

pub fn places(query: &str) -> Group {
    group(
        Place::all()
            .into_iter()
            .filter(|p| p.matches(query))
            .map(|p| Item {
                key: format!("go/{}", p.title().to_lowercase().replace([' ', ','], "-")),
                title: p.title().to_owned(),
                detail: p.within().to_owned(),
                marks: Vec::new(),
                action: Action::Go(p),
            })
            .collect(),
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub key: String,
    pub title: String,
    pub detail: String,
    pub marks: Vec<(usize, usize)>,
    pub action: Action,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Group {
    pub total: usize,
    pub items: Vec<Item>,
}

impl Group {
    pub fn shown(&self, expanded: bool) -> &[Item] {
        if expanded {
            &self.items
        } else {
            &self.items[..self.items.len().min(PER_GROUP)]
        }
    }

    pub fn more(&self, expanded: bool) -> usize {
        self.total - self.shown(expanded).len().min(self.total)
    }
}

pub type Expanded = [bool; 3];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Results {
    pub query: String,
    pub go: Group,
    pub memory: Group,
    pub notes: Group,
    pub sessions: Group,
    pub problem: Option<AppError>,
}

impl Results {
    pub fn is_empty(&self) -> bool {
        self.go.total + self.memory.total + self.notes.total + self.sessions.total == 0
    }

    pub fn rows(&self, expanded: Expanded) -> Vec<&Item> {
        self.go
            .items
            .iter()
            .chain(self.memory.shown(expanded[0]))
            .chain(self.notes.shown(expanded[1]))
            .chain(self.sessions.shown(expanded[2]))
            .collect()
    }
}

pub fn landed(r: Results) -> Loadable<Results> {
    match (r.problem.clone(), r.is_empty()) {
        (Some(e), true) => Loadable::Failed(e),
        (Some(e), false) => Loadable::Stale(r, e),
        (None, true) if !r.query.is_empty() => Loadable::Empty(EmptyKind::NoResults),
        (None, _) => Loadable::Ready(r),
    }
}

pub fn search(home: &Path, query: &str) -> Results {
    let query = query.trim();
    let mut out = Results {
        query: query.to_owned(),
        ..Results::default()
    };
    if query.is_empty() {
        return out;
    }
    out.go = places(query);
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
    let mut notes_found: Vec<Item> = Vec::new();
    for entry in cfg
        .iter()
        .flat_map(|c| c.workspaces.iter().map(move |e| (c, e)))
    {
        let (cfg, entry) = entry;
        match Workspace::load_entry_read_only(cfg, entry) {
            Ok(ws) => match Notes::scan(&ws.notes_root()) {
                Ok(notes) => {
                    let rows = notes.notes.iter().map(|(path, note)| {
                        (
                            ws.notes_root().join(path),
                            path.clone(),
                            note.title(),
                            String::from_utf8_lossy(&note.body).into_owned(),
                        )
                    });
                    notes_found.extend(note_matches(rows, query));
                }
                Err(e) => problems.push(format!("Notes can't be searched: {e}")),
            },
            Err(e) => problems.push(format!("Notes can't be searched: {e}")),
        }
    }
    out.notes = group(notes_found);
    match Index::open_read_only(home) {
        Ok(index) => match index.recall(query, TURNS, false) {
            Ok(hits) => {
                let scopes = index.scopes().unwrap_or_default();
                let openings = index.openings(1, OPENING_CHARS).unwrap_or_default();
                out.sessions = group(session_rows(&hits, &scopes, &openings, query));
            }
            Err(e) => problems.push(format!("Sessions can't be searched: {e}")),
        },
        Err(cyber_core::error::Error::MissingIndex) => {}
        Err(e) => problems.push(format!("Sessions can't be searched: {e}")),
    }
    if !problems.is_empty() {
        out.problem = Some(AppError::new(ErrorCode::SearchFailed, problems.join(" ")));
    }
    out
}

fn group(items: Vec<Item>) -> Group {
    Group {
        total: items.len(),
        items: items.into_iter().take(MOST).collect(),
    }
}

fn contains(hay: &str, needle_lower: &str) -> bool {
    hay.to_lowercase().contains(needle_lower)
}

pub fn memory_matches(
    rules: impl Iterator<Item = (String, String, String)>,
    query: &str,
) -> Vec<Item> {
    let q = query.to_lowercase();
    rules
        .filter(|(_, title, rule)| contains(title, &q) || contains(rule, &q))
        .map(|(id, title, rule)| {
            let (detail, marks) = snippet(&rule, query);
            Item {
                key: format!("memory/{id}"),
                title,
                detail,
                marks,
                action: Action::OpenRule(id),
            }
        })
        .collect()
}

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
            key: format!("note/{}", full.display()),
            title,
            detail: rel
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .map_or_else(|| "Notes".to_owned(), |p| p.display().to_string()),
            marks: Vec::new(),
            action: Action::Open(full),
        })
        .collect()
}

pub fn session_rows(
    hits: &[Hit],
    scopes: &HashMap<String, StoredScope>,
    openings: &HashMap<String, Vec<String>>,
    query: &str,
) -> Vec<Item> {
    let mut seen: Vec<&str> = Vec::new();
    let mut out = Vec::new();
    for hit in hits {
        if seen.contains(&hit.session.as_str()) {
            continue;
        }
        seen.push(&hit.session);
        let day = day_label(&hit.ts);
        let place = scopes
            .get(&hit.session)
            .and_then(repository)
            .unwrap_or_else(|| format!("{}, {day}", agent_name(&hit.tool)));
        let prompt = openings
            .get(&hit.session)
            .and_then(|turns| turns.first())
            .map(|p| one_line(&strip_marks(p)))
            .filter(|p| !p.is_empty());
        let (mut detail, mut marks) = snippet(&hit.snippet, query);
        if prompt.as_deref().is_some_and(|p| said_by(&detail, p)) {
            detail = format!("{} · {}", agent_name(&hit.tool), stamp_label(&hit.ts));
            marks = Vec::new();
        }
        let title = match prompt {
            Some(p) => format!("{place} · {p}"),
            None => place,
        };
        out.push(Item {
            key: format!("session/{}", hit.session),
            title,
            detail,
            marks,
            action: Action::Copy(format!("cyber show session {}", hit.session)),
        });
    }
    out
}

fn plain(text: &str) -> String {
    one_line(&text.to_lowercase())
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_owned()
}

fn said_by(snippet: &str, prompt: &str) -> bool {
    let snippet = plain(snippet);
    !snippet.is_empty() && plain(prompt).contains(&snippet)
}

pub fn repository(scope: &StoredScope) -> Option<String> {
    let key = scope.key.as_deref().filter(|k| !k.is_empty())?;
    if scope.kind == "repository-remote" {
        let rest = key.split_once("://").map_or(key, |(_, rest)| rest);
        let rest = rest.rsplit_once('@').map_or(rest, |(_, rest)| rest);
        let rest = rest.trim_end_matches('/');
        let rest = rest.strip_suffix(".git").unwrap_or(rest);
        let mut parts: Vec<&str> = rest.split(['/', ':']).filter(|p| !p.is_empty()).collect();
        if parts.len() > 1 {
            parts.remove(0);
        }
        let from = parts.len().saturating_sub(2);
        return Some(parts[from..].join("/")).filter(|r| !r.is_empty());
    }
    let name = key.trim_end_matches('/').rsplit('/').next()?;
    (!name.is_empty()).then(|| name.to_owned())
}

pub fn stamp_label(ts: &str) -> String {
    match OffsetDateTime::parse(ts, &Rfc3339) {
        Ok(t) => {
            let t = t.to_offset(local_offset_at(t));
            format!("{}, {:02}:{:02}", day_label(ts), t.hour(), t.minute())
        }
        Err(_) => ts.to_owned(),
    }
}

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

pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn strip_marks(text: &str) -> String {
    let text = text
        .replace("\\r\\n", "\n")
        .replace("\\n", "\n")
        .replace("\\r", "\n")
        .replace("\\t", " ");
    let mut lines: Vec<String> = Vec::new();
    for raw in text.lines() {
        let mut line = raw.trim();
        if let Some(rest) = line.strip_prefix("```") {
            if !rest.trim().contains(' ') {
                continue;
            }
            line = rest.trim();
        }
        line = line.trim_start_matches('#').trim_start();
        line = line.trim_start_matches('>').trim_start();
        for bullet in ["- ", "* ", "+ "] {
            if let Some(rest) = line.strip_prefix(bullet) {
                line = rest;
            }
        }
        lines.push(
            unlink(line)
                .replace(['`'], "")
                .replace("**", "")
                .replace("__", "")
                .replace("~~", ""),
        );
    }
    lines.join(" ")
}

fn unlink(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        match after
            .find("](")
            .and_then(|mid| after[mid + 2..].find(')').map(|end| (mid, mid + 2 + end)))
        {
            Some((mid, end)) => {
                out.push_str(&rest[..open]);
                out.push_str(&after[..mid]);
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[..=open]);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

pub fn snippet(text: &str, query: &str) -> (String, Vec<(usize, usize)>) {
    let clean = one_line(&strip_marks(text));
    let words = words_of(query);
    let total = clean.chars().count();
    if total <= SNIPPET_CHARS {
        let marks = find_marks(&clean, &words);
        return (clean, marks);
    }
    let first = find_marks(&clean, &words)
        .first()
        .map_or(0, |(at, _)| clean[..*at].chars().count());
    let mut from = first.saturating_sub(LEAD_CHARS);
    let chars: Vec<char> = clean.chars().collect();
    if from > 0
        && let Some(space) = chars[from..first].iter().position(|c| *c == ' ')
    {
        from += space + 1;
    }
    let to = (from + SNIPPET_CHARS).min(total);
    let mut cut: String = chars[from..to].iter().collect();
    if let Some(space) = cut.rfind(' ').filter(|_| to < total) {
        cut.truncate(space);
    }
    let cut = cut.trim_end().to_owned();
    let mut out = String::new();
    if from > 0 {
        out.push('…');
    }
    out.push_str(&cut);
    if to < total {
        out.push('…');
    }
    let marks = find_marks(&out, &words);
    (out, marks)
}

fn words_of(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        })
        .filter(|w| !w.is_empty() && !["and", "or", "not", "near"].contains(&w.as_str()))
        .collect()
}

fn find_marks(text: &str, words: &[String]) -> Vec<(usize, usize)> {
    let lower = text.to_lowercase();
    if lower.len() != text.len() {
        return Vec::new();
    }
    let mut marks: Vec<(usize, usize)> = Vec::new();
    for word in words {
        let mut found = occurrences(&lower, word, false);
        if found.is_empty() && word.chars().count() > 4 {
            let keep = word.chars().count().saturating_sub(3).max(4);
            let stem: String = word.chars().take(keep).collect();
            found = occurrences(&lower, &stem, true);
        }
        marks.extend(found);
    }
    marks.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (start, end) in marks {
        match merged.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    merged
}

fn occurrences(lower: &str, needle: &str, whole_word: bool) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = lower[from..].find(needle) {
        let start = from + at;
        let mut end = start + needle.len();
        if whole_word {
            end += lower[end..]
                .find(|c: char| !c.is_alphanumeric())
                .unwrap_or(lower.len() - end);
        }
        out.push((start, end));
        from = end;
    }
    out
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
        let r = search(Path::new("/nonexistent-cyber-home"), "   ");
        assert!(r.is_empty() && r.problem.is_none() && r.query.is_empty());
    }

    #[test]
    fn a_home_that_is_not_there_finds_nothing_without_a_problem() {
        let r = search(Path::new("/nonexistent-cyber-home"), "migrations");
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
        assert_eq!(rows[1].action, Action::OpenRule("2".to_owned()));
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
        let rows = session_rows(&hits, &HashMap::new(), &HashMap::new(), "migrations");
        assert_eq!(rows.len(), 2);
        assert_eq!(
            rows[0].detail, "ran the migrations",
            "a snippet is one line"
        );
        assert!(rows[0].title.starts_with("Claude Code, "));
        assert_eq!(
            rows[1].action,
            Action::Copy("cyber show session b".to_owned())
        );
    }

    #[test]
    fn a_group_counts_all_and_shows_five_until_it_is_expanded() {
        let items: Vec<Item> = (0..8)
            .map(|i| Item {
                key: i.to_string(),
                title: String::new(),
                detail: String::new(),
                marks: Vec::new(),
                action: Action::Copy(String::new()),
            })
            .collect();
        let g = group(items);
        assert_eq!(
            (g.total, g.items.len(), g.shown(false).len()),
            (8, 8, PER_GROUP)
        );
        assert_eq!((g.more(false), g.more(true)), (3, 0));
    }

    #[test]
    fn a_day_is_shown_short_and_a_bad_time_as_it_is() {
        assert_eq!(day_label("not a time"), "not a time");
        assert!(day_label("2026-12-09T12:00:00Z").ends_with("Dec"));
    }
}
