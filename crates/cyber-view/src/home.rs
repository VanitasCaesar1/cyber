//! When a stopped session's work carried on: the one rule the editions,
//! `brief` and `start` share ([`carried_on`], [`continues`]), with the
//! session titles and pull requests it reads. It writes nothing.

use std::collections::{BTreeSet, HashMap};

use cyber_core::rollup::{self, Rollup, SessionFacts};
use time::{Duration, OffsetDateTime};

use crate::text::visible;

/// A stop older than this leaves Resume once anything later worked in its
/// project.
const STALE_HOURS: i64 = 24;

// ---------------------------------------------------------------------------
// Stops and failures, kept only while they are true

/// A session's title: the rollup's, else its request's first line.
pub(crate) fn title(f: &SessionFacts) -> String {
    // A slash command (`/compact`) names no work: the last reply does.
    let asked = f
        .asked
        .as_deref()
        .filter(|a| !crate::fleet::is_slash_command(a) || f.outcome.is_none());
    f.title
        .clone()
        .or_else(|| asked.map(cyber_core::session_meta::headline))
        .or_else(|| f.outcome.as_deref().map(cyber_core::session_meta::headline))
        .filter(|t| !t.trim().is_empty())
        .map(|t| visible(&t))
        .unwrap_or_else(|| f.id.chars().take(8).collect())
}

/// Words too common in titles to say two are about the same work.
const COMMON: &[&str] = &[
    "a", "an", "the", "and", "or", "of", "to", "for", "in", "on", "at", "with", "by", "from",
    "into", "is", "it", "its", "this", "that", "do", "make", "fix", "fixes", "fixed", "add",
    "update", "new", "work", "task", "finish", "continue", "resume", "review",
];

/// A title's words that say what the work is: lower case, plural `s`
/// dropped, common words and the project's own name left out.
fn title_words(title: &str, project: Option<&str>) -> BTreeSet<String> {
    let project: Vec<String> = project
        .map(|p| {
            p.split(|c: char| !c.is_alphanumeric())
                .map(str::to_lowercase)
                .collect()
        })
        .unwrap_or_default();
    title
        .split(|c: char| !c.is_alphanumeric())
        .map(str::to_lowercase)
        .filter(|w| !w.is_empty() && !COMMON.contains(&w.as_str()))
        .map(|w| match w.strip_suffix('s') {
            Some(stem) if stem.chars().count() >= 3 && !stem.ends_with('s') => stem.to_owned(),
            _ => w,
        })
        .filter(|w| !COMMON.contains(&w.as_str()) && !project.contains(w))
        .collect()
}

/// Whether two titles name the same work: at least two telling words in
/// common, and at least half of the shorter title's.
fn same_work(a: &str, b: &str, project: Option<&str>) -> bool {
    let (a, b) = (title_words(a, project), title_words(b, project));
    let shared = a.intersection(&b).count();
    let shorter = a.len().min(b.len());
    shorter >= 2 && shared >= 2 && shared * 2 >= shorter
}

/// A request that says it carries on stopped work.
fn says_it_resumes(asked: &str) -> bool {
    let lower = asked.to_lowercase();
    [
        "resum",
        "continue",
        "carry on",
        "pick up",
        "picking up",
        "left off",
        "interrupted",
        "previous agent",
        "rate limit",
        "usage limit",
    ]
    .iter()
    .any(|w| lower.contains(w))
}

/// Why `later` carries on the work of `stop`, which stopped at `at`; `None`
/// when nothing says it does. `pulls` are each session's pull requests.
pub(crate) fn continues(
    stop: &SessionFacts,
    at: OffsetDateTime,
    later: &SessionFacts,
    pulls: &HashMap<&str, Vec<String>>,
) -> Option<&'static str> {
    if later.id == stop.id
        || later.parent.as_deref() == Some(stop.id.as_str())
        || later.automated
        || later.last_turn.is_none_or(|t| t <= at)
        || later.first_turn < stop.first_turn
    {
        return None;
    }
    let (stop_title, later_title) = (title(stop), title(later));
    if stop_title.eq_ignore_ascii_case(&later_title) {
        return Some("the same title");
    }
    // The same request: a fork of the thread, or the same ask again.
    let words_of = |t: &str| {
        t.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    if let (Some(a), Some(b)) = (stop.asked.as_deref(), later.asked.as_deref()) {
        let a = words_of(a);
        if a.chars().count() >= 12 && a == words_of(b) {
            return Some("the same request");
        }
    }
    if let Some(asked) = later.asked.as_deref() {
        let lower = asked.to_lowercase();
        let short: String = stop.id.chars().take(8).collect();
        if lower.contains(&short.to_lowercase())
            || (stop_title.chars().count() >= 12 && lower.contains(&stop_title.to_lowercase()))
        {
            return Some("its request names the stopped thread");
        }
    }
    let project = match (&stop.project, &later.project) {
        (Some(a), Some(b)) if a == b => Some(a.as_str()),
        _ => return None,
    };
    if let (Some(a), Some(b)) = (pulls.get(stop.id.as_str()), pulls.get(later.id.as_str())) {
        if a.iter().any(|u| b.contains(u)) {
            return Some("the same pull request");
        }
    }
    if same_work(&stop_title, &later_title, project) {
        return Some("a continuing title");
    }
    // A request that says it resumes stopped work, with a title near this
    // one's: one telling word in common in place of two.
    if later.asked.as_deref().is_some_and(says_it_resumes) {
        let (a, b) = (
            title_words(&stop_title, project),
            title_words(&later_title, project),
        );
        if a.intersection(&b).count() * 3 >= a.len().min(b.len()).max(1) {
            return Some("a request that resumes it");
        }
    }
    None
}

/// Each session's pull requests, by id.
pub(crate) fn pulls_by_session<'a>(
    rollup: &Rollup,
    sessions: &'a [rollup::InRange],
) -> HashMap<&'a str, Vec<String>> {
    sessions
        .iter()
        .map(|s| {
            let urls = rollup
                .pulls_of(&s.facts.id)
                .map(|v| v.into_iter().map(|p| p.url).collect())
                .unwrap_or_default();
            (s.facts.id.as_str(), urls)
        })
        .collect()
}

/// Whether the work of `stop`, stopped at `at` by a limit, carried on.
///
/// A stop is carried on by a later session, a sub-agent's included, that
/// has its title or a continuing one in the same project, names it in its
/// request, or shares a pull request with it ([`continues`]). A stop more
/// than [`STALE_HOURS`] old also counts once any later session worked in
/// its project. `sessions` must hold every session active since the stop's
/// first turn; Home and the editions use this one rule, so they agree.
pub(crate) fn carried_on(
    stop: &SessionFacts,
    at: OffsetDateTime,
    sessions: &[rollup::InRange],
    pulls: &HashMap<&str, Vec<String>>,
    now: OffsetDateTime,
) -> bool {
    if sessions
        .iter()
        .any(|l| continues(stop, at, &l.facts, pulls).is_some())
    {
        return true;
    }
    now - at > Duration::hours(STALE_HOURS)
        && sessions.iter().any(|l| {
            l.facts.id != stop.id
                && !l.facts.automated
                && l.facts.project.is_some()
                && l.facts.project == stop.project
                && l.facts.first_turn > Some(at)
        })
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)] // the tests build a synthetic home
mod tests;
