//! `cyber stats repeats`: how often the person repeats a rule they already
//! gave, per 100 person-typed sessions per week, and why each recent
//! repeat happened (`docs/designs/remember.md`, "The metric").
//!
//! Definitions, the same on anyone's history:
//! - a person-typed session is a top-level session a person started with
//!   at least one turn they typed ([`super::detect::person_sessions`]);
//! - a correction is a group member from a transcript;
//! - a repeat is a session in which the person corrected a group that
//!   already had a correction in an earlier, different session, or a
//!   memory line cyber read before; one per (group, session).
//!
//! Every week is computed from the current group store, so a better
//! grouping changes past weeks too.
//!
//! [`sample`] draws the audit's sample of repeats for a person to label
//! (`docs/eval/repeats-2026-12-10.md`). Unlike the report, whose output
//! carries counts only, a sample holds the person's own redacted quotes, so
//! it is written only where the person points `--out`, never into the home
//! or the workspace.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use time::{Date, Duration, OffsetDateTime};
use ulid::Ulid;

use super::groups::{Group, Source, Store};
use super::{Lesson, Status};

pub mod sample;

/// Why a repeat happened, from its group's rule when it happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Cause {
    /// No rule had been drafted, or it was declined, rejected or dismissed.
    NotLearned,
    /// A rule was drafted and waiting for the person.
    Pending,
    /// The rule was kept and the session was not given it.
    NotDelivered,
    /// The rule was in what the session was given.
    DeliveredIgnored,
    HeldByGuard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RepeatRoute {
    Guard,
    Prose,
    Unrouted,
}

impl RepeatRoute {
    pub const ALL: [RepeatRoute; 3] = [
        RepeatRoute::Prose,
        RepeatRoute::Guard,
        RepeatRoute::Unrouted,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            RepeatRoute::Guard => "guard",
            RepeatRoute::Prose => "prose",
            RepeatRoute::Unrouted => "unrouted",
        }
    }
}

impl Cause {
    pub fn as_str(self) -> &'static str {
        match self {
            Cause::NotLearned => "not learned",
            Cause::Pending => "pending",
            Cause::NotDelivered => "learned, not delivered",
            Cause::DeliveredIgnored => "delivered and ignored",
            Cause::HeldByGuard => "held by guard",
        }
    }
}

/// One repeat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Repeat {
    pub group: Ulid,
    pub session: String,
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    pub cause: Cause,
    pub route: RepeatRoute,
}

/// One ISO week (UTC).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Week {
    /// `2026-W47`.
    pub week: String,
    /// Its Monday.
    pub start: Date,
    pub sessions: usize,
    pub corrections: usize,
    pub repeats: usize,
    pub corrections_per_100: Option<f64>,
    pub repeats_per_100: Option<f64>,
    pub by_route: Vec<RouteWeek>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RouteWeek {
    pub route: RepeatRoute,
    pub repeats: usize,
    pub repeats_per_100: Option<f64>,
}

/// What `cyber stats repeats` prints.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    /// Oldest first; weeks before [`Report::covered_from`] are left out.
    pub weeks: Vec<Week>,
    /// The repeats of the last 30 days by cause, every cause listed.
    pub breakdown: Vec<(Cause, usize)>,
    /// Groups are complete from this time; `None` after a whole backfill.
    #[serde(with = "time::serde::rfc3339::option")]
    pub covered_from: Option<OffsetDateTime>,
    pub backfilled: bool,
}

impl Report {
    /// This week's repeats per 100 sessions and those of the week 4 weeks
    /// before, when both weeks are covered.
    pub fn headline(&self) -> (Option<f64>, Option<f64>) {
        let n = self.weeks.len();
        let this = self.weeks.last().and_then(|w| w.repeats_per_100);
        let before = (n >= 5)
            .then(|| self.weeks[n - 5].repeats_per_100)
            .flatten();
        (this, before)
    }
}

fn monday(d: Date) -> Date {
    d - Duration::days(i64::from(d.weekday().number_days_from_monday()))
}

fn week_name(d: Date) -> String {
    let (year, week, _) = d.to_iso_week_date();
    format!("{year}-W{week:02}")
}

/// What a session was given: kept rules by id, from the delivery log, and,
/// for sessions before it, the text of its recorded start block; and the
/// kept rules the guard held for it instead.
pub struct Delivered<'a> {
    pub log: &'a BTreeMap<String, BTreeSet<Ulid>>,
    pub held: &'a BTreeMap<String, BTreeSet<Ulid>>,
    pub text: &'a dyn Fn(&str) -> Option<String>,
}

fn given(l: &Lesson, session: &str, d: &Delivered) -> bool {
    let logged = d.log.get(session).is_some_and(|ids| ids.contains(&l.id));
    logged
        || (d.text)(session).is_some_and(|t| {
            let rule = l.rule.split_whitespace().collect::<Vec<_>>().join(" ");
            !rule.is_empty()
                && t.split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .contains(&rule)
        })
}

fn held(l: &Lesson, session: &str, d: &Delivered) -> bool {
    d.held.get(session).is_some_and(|ids| ids.contains(&l.id))
}

pub fn route(
    lesson: Option<&Lesson>,
    session: &str,
    at: OffsetDateTime,
    d: &Delivered,
) -> RepeatRoute {
    let Some(l) = lesson.filter(|l| l.created <= at) else {
        return RepeatRoute::Unrouted;
    };
    if given(l, session, d) {
        RepeatRoute::Prose
    } else if held(l, session, d) {
        RepeatRoute::Guard
    } else if l.route.is_some() {
        RepeatRoute::Prose
    } else {
        RepeatRoute::Unrouted
    }
}

/// The cause of a repeat in `session` at `at`, by the state of `lesson`
/// then.
pub fn cause(lesson: Option<&Lesson>, session: &str, at: OffsetDateTime, d: &Delivered) -> Cause {
    let Some(l) = lesson.filter(|l| l.created <= at) else {
        return Cause::NotLearned;
    };
    if let Some(k) = l.kept.as_ref().filter(|k| k.at <= at) {
        let _ = k;
        let undone = l.status != Status::Kept && l.updated <= at;
        if undone {
            return Cause::NotLearned;
        }
        return if given(l, session, d) {
            Cause::DeliveredIgnored
        } else if held(l, session, d) {
            Cause::HeldByGuard
        } else {
            Cause::NotDelivered
        };
    }
    let confirmed = l
        .review
        .as_ref()
        .is_some_and(|r| r.verdict == crate::records::Verdict::Confirm);
    let closed_before = matches!(
        l.status,
        Status::Dismissed | Status::Declined | Status::Rejected
    ) && l.updated <= at;
    if confirmed && !closed_before {
        Cause::Pending
    } else {
        Cause::NotLearned
    }
}

/// The repeats in `store`: for each group, each session after the first
/// that corrected it (or after a memory line read earlier), once.
pub fn repeats(store: &Store, lessons: &[Lesson], d: &Delivered) -> Vec<Repeat> {
    let mut out = Vec::new();
    for g in &store.groups {
        out.extend(group_repeats(g, lessons, d));
    }
    out.sort_by_key(|r| r.at);
    out
}

fn root(id: &str) -> &str {
    id.split_once("-agent-").map_or(id, |(p, _)| p)
}

fn group_repeats(g: &Group, lessons: &[Lesson], d: &Delivered) -> Vec<Repeat> {
    let lesson = g.lesson.and_then(|id| lessons.iter().find(|l| l.id == id));
    let memory_first = g
        .members
        .iter()
        .filter(|m| m.source == Source::Memory)
        .map(|m| m.at)
        .min();
    // Each session's first correction of the group, oldest first.
    let mut first: BTreeMap<&str, OffsetDateTime> = BTreeMap::new();
    for m in g.members.iter().filter(|m| m.source == Source::Correction) {
        // A member is a turn the person typed by construction.
        let Some(s) = m.session.as_deref().map(root) else {
            continue;
        };
        let e = first.entry(s).or_insert(m.at);
        if m.at < *e {
            *e = m.at;
        }
    }
    let mut by_time: Vec<(&str, OffsetDateTime)> = first.into_iter().collect();
    by_time.sort_by_key(|(_, at)| *at);
    let mut out = Vec::new();
    for (k, (session, at)) in by_time.iter().enumerate() {
        let earlier = k > 0 || memory_first.is_some_and(|m| m < *at);
        if earlier {
            out.push(Repeat {
                group: g.id,
                session: (*session).to_owned(),
                at: *at,
                cause: cause(lesson, session, *at, d),
                route: route(lesson, session, *at, d),
            });
        }
    }
    out
}

/// The Mondays of the weeks a report of `weeks` weeks up to `now` shows,
/// oldest first, and the time the store's groups are complete from. A week
/// only part covered by the store is left out.
fn window(store: &Store, weeks: usize, now: OffsetDateTime) -> (Vec<Date>, Option<OffsetDateTime>) {
    let this = monday(now.date());
    let covered_from = if store.backfilled.is_some() {
        None
    } else {
        store.covered_from
    };
    let first_week = covered_from.map(|c| monday(c.date()));
    let starts = (0..weeks.max(1))
        .rev()
        .map(|k| this - Duration::weeks(k as i64))
        .filter(|start| {
            !first_week
                .is_some_and(|f| *start <= f && covered_from.is_some_and(|c| c.date() > *start))
        })
        .collect();
    (starts, covered_from)
}

/// The report for the `weeks` ISO weeks up to the one holding `now`.
pub fn report(
    store: &Store,
    lessons: &[Lesson],
    people: &BTreeMap<String, OffsetDateTime>,
    d: &Delivered,
    weeks: usize,
    now: OffsetDateTime,
) -> Report {
    let all = repeats(store, lessons, d);
    let (starts, covered_from) = window(store, weeks, now);
    let mut out = Vec::new();
    for start in starts {
        let end = start + Duration::weeks(1);
        let in_week = |t: OffsetDateTime| t.date() >= start && t.date() < end;
        let sessions = people.values().filter(|t| in_week(**t)).count();
        let corrections = store
            .groups
            .iter()
            .flat_map(|g| &g.members)
            .filter(|m| m.source == Source::Correction && in_week(m.at))
            .count();
        let repeats = all.iter().filter(|r| in_week(r.at)).count();
        let per = |n: usize| (sessions > 0).then(|| (n as f64) * 100.0 / sessions as f64);
        let by_route = RepeatRoute::ALL
            .into_iter()
            .map(|route| {
                let n = all
                    .iter()
                    .filter(|r| r.route == route && in_week(r.at))
                    .count();
                RouteWeek {
                    route,
                    repeats: n,
                    repeats_per_100: per(n),
                }
            })
            .collect();
        out.push(Week {
            week: week_name(start),
            start,
            sessions,
            corrections,
            repeats,
            corrections_per_100: per(corrections),
            repeats_per_100: per(repeats),
            by_route,
        });
    }
    let since = now - Duration::days(30);
    let mut breakdown: BTreeMap<Cause, usize> = [
        Cause::NotLearned,
        Cause::Pending,
        Cause::NotDelivered,
        Cause::DeliveredIgnored,
        Cause::HeldByGuard,
    ]
    .into_iter()
    .map(|c| (c, 0))
    .collect();
    for r in all.iter().filter(|r| r.at >= since) {
        *breakdown.entry(r.cause).or_default() += 1;
    }
    Report {
        weeks: out,
        breakdown: breakdown.into_iter().collect(),
        covered_from,
        backfilled: store.backfilled.is_some(),
    }
}

type BySession = BTreeMap<String, BTreeSet<Ulid>>;

/// The rules each session was given and the rules the guard held for it,
/// from the hook log's runs that carry rules (`start`, `rules-only` and
/// `topic`; a `prompt` line holds notes only) and that delivered.
fn delivered(home: &std::path::Path, since: OffsetDateTime) -> (BySession, BySession) {
    use crate::hook_log::{self, Event, Outcome};
    let mut log: BySession = BTreeMap::new();
    let mut held: BySession = BTreeMap::new();
    let carrying = [Event::Start, Event::RulesOnly, Event::Topic];
    for r in hook_log::read(home, since, &carrying) {
        if r.outcome != Outcome::Delivered {
            continue;
        }
        let ids = r.rules.iter().filter_map(|id| id.parse::<Ulid>().ok());
        held.entry(r.session.clone())
            .or_default()
            .extend(r.held.iter().filter_map(|id| id.parse::<Ulid>().ok()));
        log.entry(r.session).or_default().extend(ids);
    }
    (log, held)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RuleFires {
    pub lesson: Ulid,
    pub name: String,
    #[serde(with = "time::serde::rfc3339")]
    pub since: OffsetDateTime,
    pub fires: usize,
    pub asked: usize,
    pub refused: usize,
}

pub fn rule_fires(home: &std::path::Path, lessons: &[Lesson]) -> Vec<RuleFires> {
    let mut out: Vec<RuleFires> = lessons
        .iter()
        .filter_map(|l| {
            let a = l.applied.as_ref()?;
            let f = crate::guard::fires(home, &a.name, a.at);
            Some(RuleFires {
                lesson: l.id,
                name: a.name.clone(),
                since: a.at,
                fires: f.total,
                asked: f.asked,
                refused: f.blocked,
            })
        })
        .collect();
    out.sort_by_key(|r| r.since);
    out
}

/// Reads what the report and the sample both need from disk and hands it
/// to `f`: the store, the lessons, the index's person-typed sessions, the
/// delivery log and, with a workspace, the session records.
fn with_home<T>(
    cfg: &crate::config::Config,
    ws: Option<&crate::config::Workspace>,
    weeks: usize,
    now: OffsetDateTime,
    f: impl FnOnce(&Store, &[Lesson], &BTreeMap<String, OffsetDateTime>, &Delivered) -> T,
) -> crate::error::Result<T> {
    let index = crate::index::Index::open(&cfg.home, false)?;
    let rollup =
        crate::rollup::Rollup::open(&cfg.home)?.ok_or(crate::error::Error::MissingIndex)?;
    let since = now - Duration::weeks(weeks.max(1) as i64 + 1);
    let people = super::detect::person_sessions(&index, &rollup, since)?;
    let store = Store::load(&cfg.home)?;
    let lessons = super::list(&cfg.home)?;
    let (log, held) = delivered(&cfg.home, since);
    let text = |session: &str| -> Option<String> {
        let ws = ws?;
        let s = crate::sessions::get(ws, session).ok()??;
        Some(format!(
            "{}\n{}",
            s.context_start.unwrap_or_default(),
            s.context_prompt.unwrap_or_default()
        ))
    };
    let d = Delivered {
        log: &log,
        held: &held,
        text: &text,
    };
    Ok(f(&store, &lessons, &people, &d))
}

/// The report from what is on disk.
pub fn from_home(
    cfg: &crate::config::Config,
    ws: Option<&crate::config::Workspace>,
    weeks: usize,
    now: OffsetDateTime,
) -> crate::error::Result<Report> {
    with_home(cfg, ws, weeks, now, |store, lessons, people, d| {
        report(store, lessons, people, d, weeks, now)
    })
}

/// The audit sample from what is on disk: the same inputs as
/// [`from_home`].
pub fn sample_from_home(
    cfg: &crate::config::Config,
    ws: Option<&crate::config::Workspace>,
    weeks: usize,
    now: OffsetDateTime,
    seed: u64,
    n: usize,
) -> crate::error::Result<sample::Drawn> {
    with_home(cfg, ws, weeks, now, |store, lessons, _, d| {
        sample::draw(store, lessons, d, weeks, now, seed, n)
    })
}

#[cfg(test)]
mod tests {
    use super::super::groups::{Matched, Member};
    use super::*;

    #[test]
    fn deliveries_come_from_the_hook_log_topic_lines_included() {
        use crate::hook_log::{append, Event, HookRun, Outcome};
        let home = tempfile::tempdir().unwrap();
        let rule = |n: u128| Ulid::from(n);
        let line = |session: &str, event: Event, outcome: Outcome, r: u128| {
            let mut run = HookRun::new(at(0), "codex", session, event);
            run.outcome = outcome;
            run.rules = vec![rule(r).to_string()];
            run
        };
        append(
            home.path(),
            &line("s1", Event::Start, Outcome::Delivered, 1),
            true,
        );
        append(
            home.path(),
            &line("s1", Event::Topic, Outcome::Delivered, 2),
            true,
        );
        append(
            home.path(),
            &line("s2", Event::RulesOnly, Outcome::Delivered, 3),
            true,
        );
        append(
            home.path(),
            &line("s3", Event::Start, Outcome::Skipped, 4),
            true,
        );
        append(
            home.path(),
            &line("s4", Event::Prompt, Outcome::Delivered, 5),
            true,
        );
        let (log, _) = delivered(home.path(), at(-7));
        assert_eq!(log["s1"], BTreeSet::from([rule(1), rule(2)]));
        assert_eq!(log["s2"], BTreeSet::from([rule(3)]));
        assert!(!log.contains_key("s3") && !log.contains_key("s4"));
    }

    fn at(day: i64) -> OffsetDateTime {
        // A Monday.
        OffsetDateTime::parse(
            "2026-11-02T10:00:00Z",
            &time::format_description::well_known::Rfc3339,
        )
        .unwrap()
            + Duration::days(day)
    }

    fn member(session: &str, day: i64) -> Member {
        Member {
            session: Some(session.to_owned()),
            ordinal: Some(1),
            at: at(day),
            profile: None,
            project: None,
            quote: "use pnpm".into(),
            action: None,
            terms: vec!["pnpm".into()],
            source: Source::Correction,
            memory: None,
            matched: Matched::New,
        }
    }

    #[test]
    fn repeats_count_sessions_after_the_first_once_each_by_week() {
        let mut store = Store {
            covered_from: Some(OffsetDateTime::UNIX_EPOCH),
            ..Store::default()
        };
        let g = Group {
            id: Ulid::nil(),
            reverses: None,
            lesson: None,
            members: vec![
                member("s1", 0),
                member("s2", 1),
                member("s2", 1),
                member("s3", 8),
            ],
            created: at(0),
        };
        store.groups.push(g);
        let people: BTreeMap<String, OffsetDateTime> = (1..=10)
            .map(|k| (format!("s{k}"), at(if k <= 5 { 0 } else { 8 })))
            .collect();
        let log = BTreeMap::new();
        let none = |_: &str| None;
        let d = Delivered {
            log: &log,
            held: &log,
            text: &none,
        };
        let r = report(&store, &[], &people, &d, 2, at(9));
        assert_eq!(r.weeks.len(), 2);
        // Week 1: 5 sessions, 3 corrections, 1 repeat (s2 once).
        assert_eq!(
            (
                r.weeks[0].sessions,
                r.weeks[0].corrections,
                r.weeks[0].repeats
            ),
            (5, 3, 1)
        );
        assert_eq!(r.weeks[0].repeats_per_100, Some(20.0));
        assert_eq!((r.weeks[1].sessions, r.weeks[1].repeats), (5, 1));
        assert_eq!(r.breakdown[0], (Cause::NotLearned, 2));
    }

    #[test]
    fn a_repeat_after_a_kept_rule_is_delivered_or_not_by_the_log() {
        let lesson: Lesson = serde_json::from_value(serde_json::json!({
            "id": Ulid::nil().to_string(), "kind": "correction", "key": "k", "title": "t",
            "rule": "Use pnpm, never npm.", "target": null, "evidence": [],
            "seen": {"sessions": 2, "profiles": [], "first": "2026-11-01T00:00:00Z", "last": "2026-11-01T00:00:00Z"},
            "status": "kept", "created": "2026-11-01T00:00:00Z", "updated": "2026-11-01T00:00:00Z",
            "kept": {"receipt": Ulid::nil().to_string(), "at": "2026-11-01T00:00:00Z", "edited": false},
            "review": {"reviewer": "r", "invocation": "i", "verdict": "confirm", "notes": "", "at": "2026-11-01T00:00:00Z"}
        }))
        .unwrap();
        let mut log = BTreeMap::new();
        log.insert("s9".to_owned(), BTreeSet::from([Ulid::nil()]));
        let text = |s: &str| (s == "s8").then(|| "rules:\n- Use pnpm, never   npm.".to_owned());
        let held = BTreeMap::from([("s6".to_owned(), BTreeSet::from([Ulid::nil()]))]);
        let d = Delivered {
            log: &log,
            held: &held,
            text: &text,
        };
        assert_eq!(cause(Some(&lesson), "s6", at(5), &d), Cause::HeldByGuard);
        assert_eq!(
            cause(Some(&lesson), "s9", at(5), &d),
            Cause::DeliveredIgnored
        );
        assert_eq!(
            cause(Some(&lesson), "s8", at(5), &d),
            Cause::DeliveredIgnored
        );
        assert_eq!(cause(Some(&lesson), "s7", at(5), &d), Cause::NotDelivered);
        assert_eq!(cause(Some(&lesson), "s7", at(-5), &d), Cause::NotLearned);
        assert_eq!(cause(None, "s7", at(5), &d), Cause::NotLearned);
    }

    fn kept_lesson(id: u128, route: Option<&str>, applied: bool) -> Lesson {
        let id = Ulid::from(id);
        let mut v = serde_json::json!({
            "id": id.to_string(), "kind": "correction", "key": "k", "title": "t",
            "rule": "Use pnpm, never npm.", "target": null, "evidence": [],
            "seen": {"sessions": 2, "profiles": [], "first": "2026-11-01T00:00:00Z", "last": "2026-11-01T00:00:00Z"},
            "status": "kept", "created": "2026-11-01T00:00:00Z", "updated": "2026-11-01T00:00:00Z",
            "kept": {"receipt": Ulid::nil().to_string(), "at": "2026-11-01T00:00:00Z", "edited": false},
            "review": {"reviewer": "r", "invocation": "i", "verdict": "confirm", "notes": "", "at": "2026-11-01T00:00:00Z"}
        });
        if let Some(r) = route {
            v["route"] = serde_json::json!(r);
        }
        if applied {
            v["applied"] = serde_json::json!({
                "at": "2026-11-05T00:00:00Z", "by": "person", "receipt": Ulid::nil().to_string(),
                "where": "machine.toml", "rule": "go test", "name": format!("t [L-{id}]")
            });
        }
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn a_repeat_is_guard_prose_or_unrouted_by_what_the_session_was_given() {
        let guard = kept_lesson(1, Some("guard"), true);
        let plain = kept_lesson(2, Some("prose"), false);
        let bare = kept_lesson(3, None, false);
        let log = BTreeMap::from([(
            "given".to_owned(),
            BTreeSet::from([guard.id, plain.id, bare.id]),
        )]);
        let held = BTreeMap::from([("held".to_owned(), BTreeSet::from([guard.id]))]);
        let none = |_: &str| None;
        let d = Delivered {
            log: &log,
            held: &held,
            text: &none,
        };
        let t = at(5);
        assert_eq!(route(Some(&guard), "held", t, &d), RepeatRoute::Guard);
        assert_eq!(cause(Some(&guard), "held", t, &d), Cause::HeldByGuard);
        assert_eq!(route(Some(&guard), "given", t, &d), RepeatRoute::Prose);
        assert_eq!(cause(Some(&guard), "given", t, &d), Cause::DeliveredIgnored);
        assert_eq!(route(Some(&bare), "given", t, &d), RepeatRoute::Prose);
        assert_eq!(route(Some(&bare), "other", t, &d), RepeatRoute::Unrouted);
        assert_eq!(route(Some(&plain), "other", t, &d), RepeatRoute::Prose);
        assert_eq!(cause(Some(&plain), "other", t, &d), Cause::NotDelivered);
        assert_eq!(route(None, "other", t, &d), RepeatRoute::Unrouted);
        assert_eq!(cause(Some(&guard), "other", at(-5), &d), Cause::NotLearned);
    }

    #[test]
    fn the_weekly_table_splits_repeats_by_route() {
        let guard = kept_lesson(1, Some("guard"), true);
        let bare = kept_lesson(2, None, false);
        let mut store = Store {
            covered_from: Some(OffsetDateTime::UNIX_EPOCH),
            ..Store::default()
        };
        for (n, l) in [(1u128, &guard), (2, &bare)] {
            store.groups.push(Group {
                id: Ulid::from(n),
                reverses: None,
                lesson: Some(l.id),
                members: vec![member("a", 0), member("b", 1), member("c", 2)],
                created: at(0),
            });
        }
        let people: BTreeMap<String, OffsetDateTime> =
            (1..=4).map(|k| (format!("s{k}"), at(0))).collect();
        let log = BTreeMap::new();
        let held = BTreeMap::from([
            ("b".to_owned(), BTreeSet::from([guard.id])),
            ("c".to_owned(), BTreeSet::from([guard.id])),
        ]);
        let none = |_: &str| None;
        let d = Delivered {
            log: &log,
            held: &held,
            text: &none,
        };
        let r = report(&store, &[guard, bare], &people, &d, 1, at(3));
        let by: Vec<(RepeatRoute, usize, Option<f64>)> = r.weeks[0]
            .by_route
            .iter()
            .map(|b| (b.route, b.repeats, b.repeats_per_100))
            .collect();
        assert_eq!(
            by,
            vec![
                (RepeatRoute::Prose, 0, Some(0.0)),
                (RepeatRoute::Guard, 2, Some(50.0)),
                (RepeatRoute::Unrouted, 2, Some(50.0)),
            ]
        );
        assert!(r.breakdown.contains(&(Cause::HeldByGuard, 2)));
    }

    #[test]
    fn rule_fires_count_by_name_since_the_rule_was_applied() {
        let home = tempfile::tempdir().unwrap();
        let guard = kept_lesson(1, Some("guard"), true);
        let name = guard.applied.as_ref().unwrap().name.clone();
        let line = |at: &str, rule: &str, decision: &str| {
            serde_json::json!({"at": at, "rules": [rule], "decision": decision}).to_string()
        };
        let text = [
            line("2026-11-04T23:00:00Z", &name, "block"),
            line("2026-11-05T01:00:00Z", &name, "block"),
            line("2026-11-06T01:00:00Z", &name, "ask"),
            line("2026-11-07T01:00:00Z", &name, "warn"),
            line("2026-11-07T02:00:00Z", "another rule", "block"),
            "not json".to_owned(),
        ]
        .join("\n");
        let path = crate::guard::log_path(home.path());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        let other = kept_lesson(2, Some("guard"), false);
        let got = rule_fires(home.path(), &[guard, other]);
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].fires, got[0].asked, got[0].refused), (3, 1, 1));
    }
}
