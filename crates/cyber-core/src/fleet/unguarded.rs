use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;
use serde::Serialize;
use time::{Duration, OffsetDateTime};

use super::managed::{AccountsByUid, Paths, PlistReader, PlutilReader, SystemAccounts};
use crate::config::Config;
use crate::error::{Error, Result};
use crate::guard;
use crate::hooks::{self, AgentDirs, GuardAgent};
use crate::index::{CallName, Index};

pub const WINDOW_DAYS: i64 = 14;

pub const KIND: &str = "unguarded_count";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Unguarded {
    pub no_hook: u64,
    pub policy: u64,
    pub failed_ran: u64,
    pub unknown: u64,
}

impl Unguarded {
    pub fn total(&self) -> u64 {
        self.no_hook + self.policy + self.failed_ran + self.unknown
    }

    fn add(&mut self, standing: Standing, failed: bool, n: u64) {
        match (standing, failed) {
            (Standing::NoHook, _) => self.no_hook += n,
            (Standing::Policy, _) => self.policy += n,
            (Standing::Hooked, true) => self.failed_ran += n,
            (Standing::Hooked, false) => self.unknown += n,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnguardedRow {
    pub day: String,
    pub agent: String,
    pub checked: u64,
    pub unguarded: Unguarded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mismatch {
    pub session: String,
    pub agent: String,
    pub transcript: u64,
    pub answered: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Counted {
    pub rows: Vec<UnguardedRow>,
    pub unread: Vec<String>,
    pub mismatched: Vec<Mismatch>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Hooked,
    NoHook,
    Policy,
}

pub type Standings = BTreeMap<&'static str, Standing>;

pub fn standings(
    dirs: &AgentDirs,
    paths: &Paths,
    accounts: &dyn AccountsByUid,
    plist: &dyn PlistReader,
) -> Standings {
    let rows = hooks::managed_rows(paths, accounts, plist);
    let targets = guard::install::targets(dirs, &GuardAgent::ALL);
    GuardAgent::ALL
        .iter()
        .map(|&agent| {
            let user = targets.iter().any(|(a, path)| {
                *a == agent && matches!(hooks::guard_installed(path, agent), Ok(Some(_)))
            });
            let managed = matches!(hooks::guard_installed_managed(paths, agent), Ok(Some(_)));
            let allowed = rows
                .iter()
                .find(|r| r.agent == agent.name())
                .is_none_or(|r| r.allowed);
            let standing = match (user, managed, allowed) {
                (true, _, _) | (false, true, true) => Standing::Hooked,
                (false, true, false) => Standing::Policy,
                (false, false, _) => Standing::NoHook,
            };
            (agent.name(), standing)
        })
        .collect()
}

pub fn production_standings() -> Standings {
    standings(
        &AgentDirs::from_env(),
        &Paths::system(),
        &SystemAccounts,
        &PlutilReader,
    )
}

fn joins(agent: GuardAgent) -> bool {
    agent != GuardAgent::Cursor
}

fn hook_name(agent: GuardAgent, name: &str) -> &str {
    match (agent, name) {
        (
            GuardAgent::Codex,
            "shell" | "local_shell" | "container.exec" | "exec_command" | "shell_command",
        ) => "Bash",
        _ => name,
    }
}

fn base_session(id: &str) -> &str {
    id.split("-agent-").next().unwrap_or(id)
}

fn day_bounds(day: &str) -> Option<(OffsetDateTime, OffsetDateTime)> {
    let format = time::macros::format_description!("[year]-[month]-[day]");
    let date = time::Date::parse(day, format).ok()?;
    let start = date.midnight().assume_utc();
    Some((start, start + Duration::days(1)))
}

fn answered(home: &Path, day: &str, session: &str) -> u64 {
    let file = guard::sessions_path(home, day).join(crate::adapters::dsh::id_part(session));
    fs::metadata(file).map_or(0, |m| m.len())
}

fn failed_sessions(home: &Path, day: &str) -> BTreeSet<String> {
    let Ok(text) = fs::read_to_string(guard::failures_path(home)) else {
        return BTreeSet::new();
    };
    text.lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(|v| {
            v.get("at")
                .and_then(|a| a.as_str())
                .is_some_and(|a| a.starts_with(day))
                && v.get("call")
                    .and_then(|c| c.as_str())
                    .is_some_and(|c| c.starts_with("proceeded"))
        })
        .filter_map(|v| {
            v.get("session")?
                .as_str()
                .map(|s| base_session(s).to_owned())
        })
        .collect()
}

pub fn count_calls(home: &Path, day: &str, calls: &[CallName], standings: &Standings) -> Counted {
    let failed = failed_sessions(home, day);
    let mut per: BTreeMap<(&'static str, String), u64> = BTreeMap::new();
    for agent in GuardAgent::ALL.into_iter().filter(|a| joins(*a)) {
        let Ok(matcher) = Regex::new(&format!("^(?:{})$", agent.matcher())) else {
            continue;
        };
        for call in calls
            .iter()
            .filter(|c| c.day == day && c.agent == agent.name())
        {
            if matcher.is_match(hook_name(agent, &call.name)) {
                *per.entry((agent.name(), base_session(&call.session).to_owned()))
                    .or_default() += 1;
            }
        }
    }
    let mut rows: BTreeMap<&'static str, UnguardedRow> = BTreeMap::new();
    let mut mismatched = Vec::new();
    for ((agent, session), transcript) in per {
        let checked = answered(home, day, &session);
        let standing = standings.get(agent).copied().unwrap_or(Standing::Hooked);
        let row = rows.entry(agent).or_insert_with(|| UnguardedRow {
            day: day.to_owned(),
            agent: agent.to_owned(),
            checked: 0,
            unguarded: Unguarded::default(),
        });
        row.checked += checked;
        row.unguarded.add(
            standing,
            failed.contains(&session),
            transcript.saturating_sub(checked),
        );
        if checked > transcript {
            mismatched.push(Mismatch {
                session,
                agent: agent.to_owned(),
                transcript,
                answered: checked,
            });
        }
    }
    Counted {
        rows: rows.into_values().collect(),
        unread: GuardAgent::ALL
            .into_iter()
            .filter(|a| !joins(*a))
            .map(|a| a.name().to_owned())
            .collect(),
        mismatched,
    }
}

pub fn count(home: &Path, index: &Index, day: &str) -> Result<Counted> {
    count_with(home, index, day, &production_standings())
}

pub fn count_with(home: &Path, index: &Index, day: &str, standings: &Standings) -> Result<Counted> {
    let (start, end) = day_bounds(day).ok_or_else(|| {
        Error::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("{day} is not a day (YYYY-MM-DD)"),
        ))
    })?;
    let calls = index.call_names_between(start, end)?;
    Ok(count_calls(home, day, &calls, standings))
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FlushSummary {
    pub days: Vec<String>,
    pub rows: Vec<UnguardedRow>,
    pub unread: Vec<String>,
    pub mismatched: Vec<Mismatch>,
    pub report: String,
    pub written: Option<PathBuf>,
}

fn guard_days(home: &Path, from: &str) -> BTreeSet<String> {
    let Ok(entries) = fs::read_dir(home.join("guard").join("calls")) else {
        return BTreeSet::new();
    };
    entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let day = name.get(..10)?;
            (day >= from && day_bounds(day).is_some()).then(|| day.to_owned())
        })
        .collect()
}

pub fn report_lines(rows: &[UnguardedRow]) -> String {
    rows.iter()
        .map(|row| {
            let line = serde_json::json!({
                "kind": KIND,
                "day": row.day,
                "agent": row.agent,
                "checked": row.checked,
                "unguarded": row.unguarded,
            });
            format!("{line}\n")
        })
        .collect()
}

pub fn flush(home: &Path, out: Option<&Path>) -> Result<FlushSummary> {
    let cfg = Config::load_quiet_in(home)?;
    crate::ingest::ingest(&cfg, None, false)?;
    let index = Index::open(home, false)?;
    flush_with(home, &index, &production_standings(), out)
}

pub fn flush_with(
    home: &Path,
    index: &Index,
    standings: &Standings,
    out: Option<&Path>,
) -> Result<FlushSummary> {
    let now = OffsetDateTime::now_utc();
    let first = guard::day_of(now - Duration::days(WINDOW_DAYS));
    let (start, _) = day_bounds(&first)
        .ok_or_else(|| Error::Io(std::io::Error::other("the window start is not a day")))?;
    let end = now + Duration::days(1);
    let calls = index.call_names_between(start, end)?;
    let mut days = guard_days(home, &first);
    days.extend(
        calls
            .iter()
            .filter(|c| c.day >= first)
            .map(|c| c.day.clone()),
    );
    let mut summary = FlushSummary::default();
    for day in &days {
        let counted = count_calls(home, day, &calls, standings);
        summary.rows.extend(counted.rows);
        summary.mismatched.extend(counted.mismatched);
        summary.unread = counted.unread;
    }
    summary.days = days.into_iter().collect();
    summary.report = report_lines(&summary.rows);
    if let Some(path) = out {
        crate::util::write_atomic(path, summary.report.as_bytes())?;
        summary.written = Some(path.to_path_buf());
    }
    Ok(summary)
}

#[cfg(test)]
mod tests;
