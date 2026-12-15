use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime, UtcOffset};
use ulid::Ulid;

use crate::error::Result;
use crate::lessons::{self, Keeper, Lesson, Scope, Status};
use crate::util::write_atomic;

pub const VERSION: u32 = 1;
pub const DEFAULT_DAYS: i64 = 7;
pub const STALE_HOURS: i64 = 36;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub id: Ulid,
    pub title: String,
    pub rule: String,
    pub scope: String,
    pub by: Option<Keeper>,
    pub origin: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    pub reverse: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Waiting {
    pub id: Ulid,
    pub title: String,
    pub rule: String,
    pub sessions: usize,
    pub origin: Option<String>,
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Ended {
    Finished,
    Failed,
    UsageLimit,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Health {
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    pub eligible: usize,
    pub covered: usize,
    pub rate: Option<f64>,
    pub below_target: bool,
    pub ended: Ended,
}

impl Health {
    pub fn stale(&self, now: OffsetDateTime) -> bool {
        now - self.at > Duration::hours(STALE_HOURS)
    }

    pub fn off(&self, now: OffsetDateTime) -> bool {
        self.stale(now) || self.ended != Ended::Finished || self.below_target
    }

    pub fn line(&self, now: OffsetDateTime, offset: UtcOffset) -> Option<String> {
        if self.stale(now) {
            let day = self.at.to_offset(offset).date();
            return Some(format!(
                "Cyber's nightly pass hasn't run since {} {} {}.",
                day.day(),
                day.month(),
                day.year()
            ));
        }
        let day = self.at.to_offset(offset).date();
        let on = format!("{} {} {}", day.day(), day.month(), day.year());
        match self.ended {
            Ended::Failed => {
                return Some(format!(
                    "Cyber's nightly pass failed on {on}; `cyber dream` shows why."
                ))
            }
            Ended::UsageLimit => {
                return Some(format!(
                    "Cyber's nightly pass stopped at the model's usage limit on {on}."
                ))
            }
            Ended::Finished => {}
        }
        if self.below_target {
            let percent = (self.covered * 100).checked_div(self.eligible).unwrap_or(0);
            return Some(format!(
                "Cyber's coverage is {percent}%, below {}%; `cyber doctor --coverage` says why.",
                crate::coverage::TARGET_PERCENT
            ));
        }
        None
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Changes {
    pub version: u32,
    #[serde(with = "time::serde::rfc3339")]
    pub since: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub until: OffsetDateTime,
    pub kept: Vec<Change>,
    pub undone: Vec<Change>,
    pub replaced: Vec<Change>,
    pub dismissed: Vec<Change>,
    pub retired: Vec<Change>,
    pub declined: Vec<Change>,
    pub waiting: Vec<Waiting>,
    pub from_sources: usize,
    pub health: Option<Health>,
}

pub fn state_dir(home: &Path) -> PathBuf {
    home.join("state")
}

pub fn health_path(home: &Path) -> PathBuf {
    state_dir(home).join("health.json")
}

pub fn digest_path(home: &Path) -> PathBuf {
    state_dir(home).join("digest.json")
}

pub fn summary_path(home: &Path) -> PathBuf {
    state_dir(home).join("summary.json")
}

pub fn write_health(home: &Path, health: &Health) -> Result<()> {
    write_state(
        home,
        &health_path(home),
        &serde_json::to_vec_pretty(health)?,
    )
}

pub fn read_health(home: &Path) -> Option<Health> {
    serde_json::from_slice(&fs::read(health_path(home)).ok()?).ok()
}

#[derive(Serialize, Deserialize)]
struct Seen {
    #[serde(with = "time::serde::rfc3339")]
    seen_at: OffsetDateTime,
}

pub fn seen(home: &Path, now: OffsetDateTime) -> Result<()> {
    let bytes = serde_json::to_vec(&Seen { seen_at: now })?;
    write_state(home, &digest_path(home), &bytes)
}

pub fn last_seen(home: &Path) -> Option<OffsetDateTime> {
    let seen: Seen = serde_json::from_slice(&fs::read(digest_path(home)).ok()?).ok()?;
    Some(seen.seen_at)
}

#[derive(Serialize, Deserialize)]
struct Summarised {
    #[serde(with = "time::serde::rfc3339")]
    summarised_at: OffsetDateTime,
}

pub fn summarised(home: &Path, now: OffsetDateTime) -> Result<()> {
    let bytes = serde_json::to_vec(&Summarised { summarised_at: now })?;
    write_state(home, &summary_path(home), &bytes)
}

pub fn last_summary(home: &Path) -> Option<OffsetDateTime> {
    let at: Summarised = serde_json::from_slice(&fs::read(summary_path(home)).ok()?).ok()?;
    Some(at.summarised_at)
}

pub const SUMMARY_DEFAULT_HOURS: i64 = 24;
pub const KEPT_LINE_MAX: usize = 400;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub text: String,
    pub asked: Vec<Ulid>,
}

pub fn summary(
    home: &Path,
    view: &lessons::RulesView,
    session: &lessons::SessionScope,
    health: Option<&Health>,
    last: Option<OffsetDateTime>,
    now: OffsetDateTime,
) -> Option<Summary> {
    let since = last.unwrap_or_else(|| now - Duration::hours(SUMMARY_DEFAULT_HOURS));
    let mut lines: Vec<String> = Vec::new();
    if let Some(line) = kept_line(&view.kept_since(since)) {
        lines.push(line);
    }
    let mut asked = Vec::new();
    if let Some((text, ids)) = view.ask(home, now, session) {
        lines.push(text);
        asked = ids;
    }
    if let Some(line) = health
        .filter(|h| h.off(now))
        .and_then(|h| h.line(now, crate::usage::local_offset_at(now)))
    {
        lines.push(line);
    }
    if lines.is_empty() {
        return None;
    }
    Some(Summary {
        text: lines.join("\n"),
        asked,
    })
}

fn kept_line(kept: &[(Keeper, Option<String>)]) -> Option<String> {
    if kept.is_empty() {
        return None;
    }
    let count = |keeper: Keeper, remembered: Option<bool>| {
        kept.iter()
            .filter(|(k, o)| {
                *k == keeper
                    && remembered
                        .is_none_or(|r| (o.as_deref() == Some(lessons::ORIGIN_REMEMBER)) == r)
            })
            .count()
    };
    let by: Vec<String> = [
        (count(Keeper::Person, None), "by you"),
        (
            count(Keeper::Agent, Some(true)),
            "by an agent from your words",
        ),
        (
            count(Keeper::Agent, Some(false)),
            "by an agent from your answer",
        ),
        (count(Keeper::Auto, None), "automatically"),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, who)| format!("{n} {who}"))
    .collect();
    let n = kept.len();
    let mut line = format!(
        "Cyber since your last summary: {n} rule{} kept ({}). `cyber digest` lists each with its undo.",
        if n == 1 { "" } else { "s" },
        by.join(", ")
    );
    while line.len() > KEPT_LINE_MAX {
        line.pop();
    }
    Some(line)
}

fn write_state(home: &Path, path: &Path, bytes: &[u8]) -> Result<()> {
    crate::perms::create_private_dir(&state_dir(home))?;
    write_atomic(path, bytes)
}

impl Changes {
    pub fn load(
        home: &Path,
        since: Option<OffsetDateTime>,
        until: Option<OffsetDateTime>,
        now: OffsetDateTime,
    ) -> Result<Changes> {
        let until = until.unwrap_or(now);
        let since = since.unwrap_or_else(|| {
            last_seen(home).unwrap_or_else(|| now - Duration::days(DEFAULT_DAYS))
        });
        let all = lessons::list(home)?;
        Ok(Changes::build(&all, read_health(home), since, until, now))
    }

    pub fn build(
        lessons: &[Lesson],
        health: Option<Health>,
        since: OffsetDateTime,
        until: OffsetDateTime,
        now: OffsetDateTime,
    ) -> Changes {
        let within = |t: OffsetDateTime| t >= since && t < until;
        let mut changes = Changes {
            version: VERSION,
            since,
            until,
            kept: Vec::new(),
            undone: Vec::new(),
            replaced: Vec::new(),
            dismissed: Vec::new(),
            retired: Vec::new(),
            declined: Vec::new(),
            waiting: Vec::new(),
            from_sources: 0,
            health: health.filter(|h| h.off(now)),
        };
        let mut waiting: Vec<&Lesson> = Vec::new();
        for l in lessons {
            if l.status == Status::Pending {
                if l.links.source.is_some() {
                    changes.from_sources += 1;
                } else if !l.rule.trim().is_empty() {
                    waiting.push(l);
                }
                continue;
            }
            let (bucket, at, reverse) = match (&l.status, &l.kept, l.links.superseded_by) {
                (_, _, Some(newer)) => (
                    &mut changes.replaced,
                    l.updated,
                    Some(format!("cyber undo {newer}, then {}", keep_again(l.id))),
                ),
                (Status::Kept, Some(k), None) => (
                    &mut changes.kept,
                    k.at,
                    Some(format!("cyber undo {}", l.id)),
                ),
                (Status::Dismissed, Some(_), None) => {
                    (&mut changes.undone, l.updated, Some(keep_again(l.id)))
                }
                (Status::Dismissed, None, None) => {
                    (&mut changes.dismissed, l.updated, Some(keep_again(l.id)))
                }
                (Status::Retired, _, None) => (&mut changes.retired, l.updated, None),
                (Status::Rejected, _, None) => (&mut changes.declined, l.updated, None),
                _ => continue,
            };
            if within(at) {
                bucket.push(change_of(l, at, reverse));
            }
        }
        for bucket in [
            &mut changes.kept,
            &mut changes.undone,
            &mut changes.replaced,
            &mut changes.dismissed,
            &mut changes.retired,
            &mut changes.declined,
        ] {
            bucket.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| b.id.cmp(&a.id)));
        }
        waiting.sort_by(|a, b| b.seen.last.cmp(&a.seen.last).then_with(|| b.id.cmp(&a.id)));
        lessons::ask_order(&mut waiting, |l| l.seen.sessions, |l| l.from_remember());
        changes.waiting = waiting.into_iter().map(waiting_of).collect();
        changes
    }

    pub fn is_empty(&self) -> bool {
        self.change_count() == 0
            && self.waiting.is_empty()
            && self.from_sources == 0
            && self.health.is_none()
    }

    pub fn change_count(&self) -> usize {
        self.kept.len()
            + self.undone.len()
            + self.replaced.len()
            + self.dismissed.len()
            + self.retired.len()
            + self.declined.len()
    }
}

fn keep_again(id: Ulid) -> String {
    format!("cyber keep {id}")
}

fn text_field(l: &Lesson, key: &str) -> Option<String> {
    l.other
        .get(key)
        .and_then(|v| v.as_str())
        .map(str::to_owned)
        .filter(|s| !s.trim().is_empty())
}

fn scope_of(l: &Lesson) -> String {
    match &l.links.scope {
        Some(Scope::Unknown(raw)) => raw.clone(),
        Some(Scope::Machine) => "machine".to_owned(),
        Some(Scope::Repository) => "repository".to_owned(),
        _ if l.target.is_none() => "machine".to_owned(),
        _ => "workspace".to_owned(),
    }
}

fn change_of(l: &Lesson, at: OffsetDateTime, reverse: Option<String>) -> Change {
    let reason = match l.status {
        Status::Rejected => l
            .review
            .as_ref()
            .map(|r| r.notes.clone())
            .filter(|n| !n.trim().is_empty())
            .or_else(|| l.why.clone()),
        Status::Retired => l.retired_reason.clone(),
        _ => None,
    };
    Change {
        id: l.id,
        title: l.title.clone(),
        rule: l.rule.clone(),
        scope: scope_of(l),
        by: l.kept.as_ref().and_then(|k| k.by),
        origin: l.origin().map(str::to_owned),
        at,
        reverse,
        reason,
    }
}

fn waiting_of(l: &Lesson) -> Waiting {
    Waiting {
        id: l.id,
        title: l.title.clone(),
        rule: l.rule.clone(),
        sessions: l.seen.sessions,
        origin: l.origin().map(str::to_owned),
        reason: text_field(l, "wait_reason"),
        repository: l
            .rule_scope()
            .and_then(|s| s.repository().map(str::to_owned)),
    }
}
