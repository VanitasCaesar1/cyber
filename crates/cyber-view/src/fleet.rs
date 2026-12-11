use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use cyber_core::adapters::{dsh, opencode};
use cyber_core::index::Index;
use cyber_core::resume::{self, Target};
use cyber_core::rollup::{self, Ending, Rollup, SessionFacts};
use cyber_core::session_meta::{self, Origin};
use cyber_core::usage::{self, Headroom, Snapshot};
use serde::Serialize;
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime, UtcOffset};

use crate::home;

pub mod tail;

pub const LIVE_FOR: Duration = Duration::minutes(2);

const TAIL_BYTES: u64 = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum State {
    Live,
    Stopped {
        reset: Option<String>,
        #[serde(with = "time::serde::rfc3339")]
        at: OffsetDateTime,
        carried_on: bool,
    },
    Interrupted {
        detail: Option<String>,
        #[serde(with = "time::serde::rfc3339")]
        at: OffsetDateTime,
    },
    Finished {
        #[serde(with = "time::serde::rfc3339")]
        at: OffsetDateTime,
    },
    Quiet {
        #[serde(with = "time::serde::rfc3339::option")]
        since: Option<OffsetDateTime>,
    },
    Waiting {
        #[serde(with = "time::serde::rfc3339")]
        at: OffsetDateTime,
        asked: Option<String>,
        plan: bool,
    },
}

impl State {
    pub fn is_live(&self) -> bool {
        matches!(self, State::Live)
    }

    pub fn is_waiting(&self) -> bool {
        matches!(self, State::Waiting { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Row {
    pub id: String,
    pub title: String,
    pub tool: String,
    pub profile: Option<String>,
    pub project: Option<String>,
    pub client: Option<&'static str>,
    pub cwd: Option<PathBuf>,
    pub transcript: PathBuf,
    #[serde(with = "time::serde::rfc3339::option")]
    pub started: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub last: Option<OffsetDateTime>,
    pub turns: Option<u64>,
    pub agents: Option<u64>,
    pub edits: u64,
    #[serde(flatten)]
    pub state: State,
    pub pulls: Vec<(String, &'static str)>,
    pub claims: Claims,
    pub activity: Option<String>,
    pub activity_last: bool,
    #[serde(skip)]
    pub call: Option<tail::Activity>,
    #[serde(skip)]
    pub turn: Option<tail::Turn>,
    #[serde(skip)]
    pub changed: Vec<rollup::Changed>,
    pub branch: Option<String>,
    pub lines: Option<LineTotals>,
    pub tasks: Vec<SubTask>,
    pub merged_elsewhere: Vec<String>,
    pub sub: SubWork,
    pub live_subs: Vec<LiveSub>,
    pub delegated_by: Option<String>,
    #[serde(skip)]
    pub asked: Option<String>,
    #[serde(skip)]
    pub outcome: Option<String>,
    pub rules: Vec<ServedRule>,
    #[serde(skip)]
    pub plan: Option<Plan>,
}

pub const PLAN_STEPS: usize = 12;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub steps: Vec<String>,
    pub more: usize,
    pub text: Option<String>,
}

pub fn plan_steps(text: &str) -> Plan {
    fn numbered(l: &str) -> Option<&str> {
        let digits = l.find(|c: char| !c.is_ascii_digit())?;
        if digits == 0 || digits > 3 {
            return None;
        }
        let rest = l[digits..].strip_prefix(['.', ')'])?;
        rest.starts_with(' ').then(|| rest.trim())
    }
    fn bulleted(l: &str) -> Option<&str> {
        let rest = l.strip_prefix(['-', '*', '+'])?;
        rest.starts_with(' ').then(|| rest.trim())
    }
    fn clean(s: &str) -> String {
        let s = s
            .trim_start_matches("[ ] ")
            .trim_start_matches("[x] ")
            .trim_start_matches("[X] ")
            .replace("**", "")
            .replace("__", "");
        let s = s.trim().trim_end_matches(':').trim();
        cyber_core::redact::redact(s).as_str().to_owned()
    }
    let lines: Vec<(usize, &str)> = text
        .lines()
        .map(|l| (l.len() - l.trim_start().len(), l.trim()))
        .collect();
    let mut steps: Vec<String> = lines
        .iter()
        .filter(|(indent, _)| *indent < 2)
        .filter_map(|(_, l)| numbered(l))
        .map(clean)
        .filter(|s| !s.is_empty())
        .collect();
    if steps.is_empty() {
        let least = lines
            .iter()
            .filter(|(_, l)| bulleted(l).is_some())
            .map(|(indent, _)| *indent)
            .min();
        steps = lines
            .iter()
            .filter(|(indent, _)| Some(*indent) == least)
            .filter_map(|(_, l)| bulleted(l))
            .map(clean)
            .filter(|s| !s.is_empty())
            .collect();
    }
    if steps.is_empty() {
        let text = text.trim();
        return Plan {
            steps,
            more: 0,
            text: (!text.is_empty()).then(|| cyber_core::redact::redact(text).as_str().to_owned()),
        };
    }
    let more = steps.len().saturating_sub(PLAN_STEPS);
    steps.truncate(PLAN_STEPS);
    Plan {
        steps,
        more,
        text: None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ServedRule {
    pub title: String,
    pub note: String,
}

pub fn serve_rules(rows: &mut [Row], rollup: &Rollup, lessons: &[cyber_core::lessons::Lesson]) {
    if !lessons
        .iter()
        .any(|l| l.status == cyber_core::lessons::Status::Kept)
    {
        return;
    }
    for row in rows.iter_mut() {
        let Ok(parts) = rollup.context_of(&row.id) else {
            continue;
        };
        let notes: HashSet<String> = parts
            .iter()
            .filter_map(|p| p.note.as_ref())
            .map(|n| n.to_string_lossy().into_owned())
            .collect();
        row.rules = rules_served(&notes, row.started, lessons);
    }
}

pub fn rules_served(
    notes: &HashSet<String>,
    began: Option<OffsetDateTime>,
    lessons: &[cyber_core::lessons::Lesson],
) -> Vec<ServedRule> {
    let began = began.unwrap_or(OffsetDateTime::UNIX_EPOCH);
    lessons
        .iter()
        .filter(|l| l.status == cyber_core::lessons::Status::Kept)
        .filter_map(|l| {
            let at = l.kept.as_ref()?.at;
            let note = l.target.as_ref()?.note.to_string_lossy().into_owned();
            (at <= began && notes.contains(&note)).then(|| ServedRule {
                title: l.title.clone(),
                note,
            })
        })
        .collect()
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SubWork {
    pub sessions: usize,
    pub editing: usize,
    pub lines: Option<LineTotals>,
    pub tokens: Option<u64>,
    #[serde(skip)]
    pub changed: Vec<(String, rollup::Changed)>,
}

pub fn settle_all(tasks: &mut [SubTask], rollup: &Rollup) {
    let now = OffsetDateTime::now_utc();
    for t in tasks.iter_mut().filter(|t| t.ended.is_none()) {
        let Some(c) = t.child.as_deref() else {
            continue;
        };
        let Some(f) = rollup.session(c).ok().flatten() else {
            continue;
        };
        if t.kind == "delegate" {
            let quiet = last_turn_at(&f.transcript_path)
                .or(f.last_turn)
                .is_some_and(|l| now - l > LIVE_FOR);
            let status = match f.ending(now) {
                Ending::Completed => Some("completed"),
                Ending::Interrupted | Ending::RateLimited | Ending::UsageLimit => Some("stopped"),
                Ending::Open => None,
            };
            if let (true, Some(s)) = (quiet, status) {
                t.ended = f.ending_at.or(f.last_turn);
                t.status = Some(s.to_owned());
            }
        } else {
            t.settle(&f.transcript_path);
        }
    }
}

impl SubWork {
    pub fn of(rollup: &Rollup, id: &str, own_tasks: &[SubTask]) -> SubWork {
        let below = rollup.descendants_of(id).unwrap_or_default();
        let mut out = SubWork {
            sessions: below.len(),
            ..SubWork::default()
        };
        let mut tokens: Option<u64> = own_tasks
            .iter()
            .filter_map(|t| t.tokens)
            .reduce(|a, b| a + b);
        for d in &below {
            let changed = rollup.changes_of(d).unwrap_or_default();
            out.editing += usize::from(!changed.is_empty());
            out.changed
                .extend(changed.into_iter().map(|c| (d.clone(), c)));
            for t in rollup.tasks_of(d).unwrap_or_default() {
                if let Some(n) = t.tokens {
                    tokens = Some(tokens.unwrap_or(0) + n);
                }
            }
        }
        out.tokens = tokens;
        out.lines = lines_once(out.changed.iter().map(|(_, c)| c), &[]);
        out
    }
}

pub fn lines_once<'a>(
    changes: impl IntoIterator<Item = &'a rollup::Changed>,
    more: &'a [rollup::Changed],
) -> Option<LineTotals> {
    let mut t = LineTotals::default();
    let mut paths: HashSet<&str> = HashSet::new();
    let mut any = false;
    for c in changes.into_iter().chain(more.iter()) {
        any = true;
        t.added += c.lines.added;
        t.removed += c.lines.removed;
        t.uncounted += c.uncounted;
        paths.insert(c.path.as_str());
    }
    t.files = paths.len() as u64;
    any.then_some(t)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LiveSub {
    pub title: Option<String>,
    pub step: String,
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct LineTotals {
    pub added: u64,
    pub removed: u64,
    pub files: u64,
    pub uncounted: u64,
}

impl LineTotals {
    fn of(changes: &[rollup::Changed]) -> Option<LineTotals> {
        if changes.is_empty() {
            return None;
        }
        let mut t = LineTotals {
            files: changes.len() as u64,
            ..LineTotals::default()
        };
        for c in changes {
            t.added += c.lines.added;
            t.removed += c.lines.removed;
            t.uncounted += c.uncounted;
        }
        Some(t)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SubTask {
    pub kind: &'static str,
    pub title: String,
    #[serde(with = "time::serde::rfc3339::option")]
    pub started: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub ended: Option<OffsetDateTime>,
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub child: Option<String>,
    #[serde(skip)]
    pub input: Option<String>,
    #[serde(skip)]
    pub report: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit: Option<i64>,
}

impl SubTask {
    pub fn of(t: &rollup::Task) -> SubTask {
        let ts = |s: &str| OffsetDateTime::parse(s, &Rfc3339).ok();
        SubTask {
            kind: t.kind.as_str(),
            title: t.title.clone(),
            started: ts(&t.started),
            ended: t.ended.as_deref().and_then(ts),
            status: t.status.clone(),
            child: t.child.clone(),
            input: t.input.clone(),
            report: t.report.clone(),
            tokens: t.tokens,
            tools: t.tools,
            exit: t.exit,
        }
    }

    pub fn settle(&mut self, child: &Path) {
        if self.ended.is_some() || self.kind != "agent" {
            return;
        }
        if session_meta::sub_agent_meta(child).finished == Some(true) {
            self.ended = last_turn_at(child).or(self.started);
            self.status = Some("completed".to_owned());
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Claims {
    pub verified: u32,
    pub unverified: u32,
    pub unclear: u32,
    pub first_unverified: Option<(String, String)>,
}

impl Claims {
    pub fn of(claims: &[cyber_core::xray::Claim]) -> Claims {
        use cyber_core::xray::Status;
        let mut out = Claims::default();
        for c in claims {
            match c.status {
                Status::Verified => out.verified += 1,
                Status::Unclear => out.unclear += 1,
                Status::Unverified => {
                    out.unverified += 1;
                    if out.first_unverified.is_none() {
                        out.first_unverified = Some((c.claim.clone(), c.evidence.clone()));
                    }
                }
            }
        }
        out
    }

    pub fn line(&self) -> Option<String> {
        if let Some((claim, why)) = &self.first_unverified {
            let n = self.unverified;
            return Some(format!(
                "{n} claim{} unverified: \"{}\" · {}",
                if n == 1 { "" } else { "s" },
                short(claim, 60),
                short(why.split(';').next().unwrap_or(why), 60)
            ));
        }
        (self.verified > 0).then(|| {
            format!(
                "{} claim{} verified",
                self.verified,
                if self.verified == 1 { "" } else { "s" }
            )
        })
    }
}

fn short(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut s: String = text.chars().take(max - 1).collect();
    s.push('…');
    s
}

impl Row {
    pub fn needs_check(&self) -> bool {
        self.claims.unverified > 0 && !self.state.is_live()
    }
}

pub fn is_slash_command(asked: &str) -> bool {
    asked.starts_with('/') && !asked.trim().contains(char::is_whitespace)
}

pub fn command_only(f: &SessionFacts) -> bool {
    f.tool_calls == 0 && f.outcome.is_none() && f.asked.as_deref().is_some_and(is_slash_command)
}

#[derive(Debug, Clone, Serialize)]
pub struct Fleet {
    pub rows: Vec<Row>,
    #[serde(skip)]
    pub headroom: Vec<Headroom>,
    pub use_next: Option<String>,
    pub signed_out: Vec<String>,
    pub usage_cached: bool,
}

impl Fleet {
    pub fn waiting(&self) -> impl Iterator<Item = &Row> {
        self.rows.iter().filter(|r| r.state.is_waiting())
    }

    pub fn row(&self, id: &str) -> Option<&Row> {
        self.rows.iter().find(|r| r.id == id)
    }

    pub fn room(&self, profile: &str) -> Option<&Headroom> {
        self.headroom.iter().find(|h| h.profile == profile)
    }
}

pub struct Inputs<'a> {
    pub now: OffsetDateTime,
    pub offset: UtcOffset,
    pub roots: &'a [PathBuf],
    pub rollup: Option<&'a Rollup>,
    pub usage: &'a Snapshot,
}

fn session_of(path: &Path) -> Option<(String, &'static str, bool)> {
    if opencode::split(path).is_some() {
        let (id, parent) = opencode::ids(path)?;
        return Some(match parent {
            Some(parent) => (parent, "opencode", false),
            None => (id, "opencode", true),
        });
    }
    if dsh::is_log(path) {
        let h = dsh::header(path)?;
        return Some(match dsh::parent_id(path, &h) {
            Some(parent) => (parent, "dsh", false),
            None => (dsh::session_id(path, &h), "dsh", true),
        });
    }
    let stem = path.file_stem()?.to_str()?;
    if stem.starts_with("rollout-") {
        let uuid = stem.get(stem.len().checked_sub(36)?..)?;
        return Some((format!("codex-{uuid}"), "codex", true));
    }
    let parent = path.parent()?;
    if parent.file_name()?.to_str()? == "subagents" {
        let root = parent.parent()?.file_name()?.to_str()?;
        return Some((root.to_owned(), "claude-code", false));
    }
    if parent.parent()?.file_name()?.to_str()? == "projects" {
        return Some((stem.to_owned(), "claude-code", true));
    }
    None
}

pub fn last_turn_at(path: &Path) -> Option<OffsetDateTime> {
    if dsh::is_log(path) {
        return dsh::last_turn_at(path);
    }
    if opencode::split(path).is_some() {
        return opencode::last_turn_at(path);
    }
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let from = len.saturating_sub(TAIL_BYTES);
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf);
    let mut lines: Vec<&str> = text.lines().collect();
    if from > 0 && !lines.is_empty() {
        lines.remove(0);
    }
    for line in lines.iter().rev() {
        let turn = line.contains("\"type\":\"user\"")
            || line.contains("\"type\":\"assistant\"")
            || line.contains("\"type\":\"response_item\"");
        if !turn {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let kind = v.get("type").and_then(|t| t.as_str()).unwrap_or("");
        if !matches!(kind, "user" | "assistant" | "response_item") {
            continue;
        }
        if let Some(ts) = v
            .get("timestamp")
            .and_then(|t| t.as_str())
            .and_then(|t| OffsetDateTime::parse(t, &Rfc3339).ok())
        {
            return Some(ts);
        }
    }
    None
}

struct Found {
    tool: &'static str,
    path: Option<PathBuf>,
    files: Vec<PathBuf>,
}

pub fn build(inp: &Inputs<'_>) -> Fleet {
    let today = inp.now.to_offset(inp.offset).date();
    let (start, end) = rollup::day_range(today, inp.offset);
    let end = end.max(inp.now + Duration::minutes(1));

    let mut found: BTreeMap<String, Found> = BTreeMap::new();
    let today_files = usage::transcripts(inp.roots, start.unix_timestamp())
        .into_iter()
        .map(|t| t.path)
        .chain(dsh::logs_since(inp.roots, start.unix_timestamp()))
        .chain(opencode::sessions_since(inp.roots, start.unix_timestamp()));
    for path in today_files {
        let Some((id, tool, own)) = session_of(&path) else {
            continue;
        };
        let f = found.entry(id).or_insert(Found {
            tool,
            path: None,
            files: Vec::new(),
        });
        if own {
            f.path = Some(path.clone());
        }
        f.files.push(path);
    }

    let rolled: Vec<rollup::InRange> = inp
        .rollup
        .and_then(|r| r.sessions_in(start, end).ok())
        .unwrap_or_default();
    let recent: Vec<rollup::InRange> = inp
        .rollup
        .and_then(|r| r.sessions_in(inp.now - Duration::days(7), end).ok())
        .unwrap_or_default();
    let pulls_recent = inp
        .rollup
        .map(|r| home::pulls_by_session(r, &recent))
        .unwrap_or_default();

    let mut facts: HashMap<String, SessionFacts> = HashMap::new();
    let mut skip: Vec<String> = Vec::new();
    for s in &rolled {
        if s.facts.parent.is_none() && !s.facts.automated {
            if command_only(&s.facts) {
                skip.push(s.facts.id.clone());
                continue;
            }
            facts.insert(s.facts.id.clone(), s.facts.clone());
        }
    }
    for id in found.keys() {
        if !facts.contains_key(id) {
            if let Some(f) = inp.rollup.and_then(|r| r.session(id).ok().flatten()) {
                if command_only(&f) {
                    skip.push(id.clone());
                    continue;
                }
                if f.parent.is_none() && !f.automated {
                    facts.insert(id.clone(), f);
                }
            }
        }
    }

    let mut ids: Vec<String> = facts.keys().cloned().collect();
    for id in found.keys() {
        if !facts.contains_key(id) && !skip.contains(id) {
            ids.push(id.clone());
        }
    }

    let delegations: HashMap<String, String> = inp
        .rollup
        .and_then(|r| r.delegations().ok())
        .unwrap_or_default();
    let mut rows = Vec::new();
    for id in ids {
        let f = facts.get(&id);
        let fd = found.get(&id);
        let tool = f.map_or_else(
            || fd.map_or("claude-code", |d| d.tool).to_owned(),
            |f| f.tool.clone(),
        );
        let Some(path) = f
            .map(|f| f.transcript_path.clone())
            .or_else(|| fd.and_then(|d| d.path.clone()))
        else {
            continue;
        };
        let origin: Origin = session_meta::origin(&id, &tool, &path);
        if f.is_none() && (origin.automated || origin.parent.is_some()) {
            continue;
        }
        let own = tail::read(&path);
        let mut last_file: Option<OffsetDateTime> = own.last;
        let mut newest_sub: Option<OffsetDateTime> = None;
        let mut subs_live = 0usize;
        let files: Vec<PathBuf> = match fd {
            Some(d) => d.files.clone(),
            None => vec![path.clone()],
        };
        let mut live_subs: Vec<LiveSub> = Vec::new();
        for p in files.iter().filter(|p| **p != path) {
            if let Some(t) = last_turn_at(p) {
                last_file = Some(last_file.map_or(t, |l: OffsetDateTime| l.max(t)));
                newest_sub = Some(newest_sub.map_or(t, |l: OffsetDateTime| l.max(t)));
                let live = inp.now - t <= LIVE_FOR;
                subs_live += usize::from(live);
                if live {
                    let sub = tail::read(p);
                    if let Some(a) = sub.activity {
                        live_subs.push(LiveSub {
                            title: session_meta::sub_agent_meta(p).description,
                            step: a.label,
                            at: a.at,
                        });
                    }
                }
            }
        }
        live_subs.sort_by_key(|l| std::cmp::Reverse(l.at));
        let last = match (f.and_then(|f| f.last_turn), last_file) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
        let live = last_file.is_some_and(|t| inp.now - t <= LIVE_FOR);
        let stale = match (f.and_then(|f| f.last_turn), last_file) {
            (Some(a), Some(b)) => b - a > Duration::seconds(90),
            (None, _) => true,
            _ => false,
        };
        let limited = f.is_some_and(|f| f.ending(inp.now) == Ending::UsageLimit) && !stale;
        let waiting = own
            .waiting
            .clone()
            .filter(|w| newest_sub.is_none_or(|t| t <= w.at) && !limited);
        let plan = waiting
            .as_ref()
            .and_then(|w| w.plan_text.as_deref())
            .map(plan_steps);
        let state = if let Some(w) = waiting {
            State::Waiting {
                at: w.at,
                asked: w.asked,
                plan: w.plan,
            }
        } else if live {
            State::Live
        } else if stale || f.is_none() {
            State::Quiet { since: last }
        } else {
            let f = f.expect("checked");
            let at = f.ending_at.or(f.last_turn).unwrap_or(inp.now);
            match f.ending(inp.now) {
                Ending::UsageLimit => State::Stopped {
                    reset: f.ending_detail.as_deref().map(crate::text::twenty_four),
                    at,
                    carried_on: home::carried_on(f, at, &recent, &pulls_recent, inp.now),
                },
                Ending::RateLimited => State::Interrupted {
                    detail: Some("rate-limited".into()),
                    at,
                },
                Ending::Interrupted => State::Interrupted {
                    detail: f.ending_detail.clone(),
                    at,
                },
                Ending::Completed => State::Finished { at },
                Ending::Open => State::Quiet { since: f.last_turn },
            }
        };
        let title = match f {
            Some(f) => home::title(f),
            None => origin
                .named
                .clone()
                .unwrap_or_else(|| id.chars().take(8).collect()),
        };
        let pulls: Vec<(String, &'static str)> = inp
            .rollup
            .and_then(|r| r.pulls_of(&id).ok())
            .unwrap_or_default()
            .into_iter()
            .map(|p| (p.url, p.done.as_str()))
            .collect();
        let merged_elsewhere: Vec<String> = pulls
            .iter()
            .filter(|(u, d)| {
                *d == "opened"
                    && !pulls.iter().any(|(v, e)| v == u && *e == "merged")
                    && inp
                        .rollup
                        .is_some_and(|r| r.merged_by_any(u).unwrap_or(false))
            })
            .map(|(u, _)| u.clone())
            .collect();
        let rolled_here = inp.rollup.filter(|_| f.is_some());
        let changed = rolled_here
            .and_then(|r| r.changes_of(&id).ok())
            .unwrap_or_default();
        let lines = LineTotals::of(&changed);
        let mut tasks: Vec<SubTask> = rolled_here
            .and_then(|r| r.tasks_of(&id).ok())
            .unwrap_or_default()
            .iter()
            .map(SubTask::of)
            .collect();
        if let Some(r) = rolled_here {
            settle_all(&mut tasks, r);
        }
        let sub = rolled_here
            .map(|r| SubWork::of(r, &id, &tasks))
            .unwrap_or_default();
        let mid_call = matches!(state, State::Quiet { .. })
            && own.activity.as_ref().is_some_and(|a| a.running);
        let (activity, activity_last) = if state.is_live() || mid_call {
            match activity_line(&own, subs_live, inp.now) {
                Some((line, last)) => (Some(line), last),
                None => (None, false),
            }
        } else {
            (None, false)
        };
        let call = (state.is_live() || mid_call)
            .then(|| own.activity.clone())
            .flatten();
        let turn = (state.is_live() || mid_call).then(|| tail::read_turn(&path));
        rows.push(Row {
            activity,
            activity_last,
            call,
            turn,
            changed,
            branch: f
                .and_then(|f| f.branch.clone())
                .or_else(|| origin.branch.clone()),
            lines,
            tasks,
            merged_elsewhere,
            sub,
            live_subs,
            delegated_by: delegations.get(&id).cloned(),
            title,
            profile: rollup::profile_of(&tool, &path),
            project: f
                .and_then(|f| f.project.clone())
                .or_else(|| origin.project()),
            client: origin.client(),
            cwd: origin.cwd.clone(),
            started: f.and_then(|f| f.first_turn),
            last,
            turns: f.map(|f| f.turns),
            agents: f.map(|f| f.agents),
            edits: f.map_or(0, |f| f.edits),
            state,
            pulls,
            claims: inp
                .rollup
                .filter(|_| f.is_some())
                .and_then(|r| r.claims_of(&id).ok())
                .map(|c| Claims::of(&c))
                .unwrap_or_default(),
            asked: f.and_then(|f| f.asked.clone()),
            outcome: f.and_then(|f| f.outcome.clone()),
            rules: Vec::new(),
            plan,
            transcript: path,
            tool,
            id,
        });
    }
    let live_children: Vec<(String, LiveSub)> = rows
        .iter()
        .filter(|r| r.state.is_live())
        .filter_map(|r| {
            let parent = r.delegated_by.clone()?;
            let a = r.call.as_ref()?;
            Some((
                parent,
                LiveSub {
                    title: Some(r.title.clone()),
                    step: a.label.clone(),
                    at: a.at,
                },
            ))
        })
        .collect();
    for (parent, live) in live_children {
        if let Some(p) = rows.iter_mut().find(|r| r.id == parent) {
            p.live_subs.push(live);
            p.live_subs.sort_by_key(|l| std::cmp::Reverse(l.at));
        }
    }
    rows.sort_by(|a, b| {
        let rank = |r: &Row| match r.state {
            State::Waiting { .. } => 0,
            State::Live => 1,
            State::Stopped {
                carried_on: false, ..
            } => 2,
            _ => 3,
        };
        rank(a)
            .cmp(&rank(b))
            .then_with(|| b.last.cmp(&a.last))
            .then_with(|| a.id.cmp(&b.id))
    });

    let headroom = usage::headroom(inp.usage, inp.now);
    let signed_out = inp
        .rollup
        .map(|r| signed_out(r, inp.now))
        .unwrap_or_default();
    let use_next =
        use_next(&headroom, &signed_out, inp.now.unix_timestamp()).map(|h| h.profile.clone());
    Fleet {
        rows,
        headroom,
        use_next,
        signed_out,
        usage_cached: inp.usage.cached,
    }
}

pub fn activity_line(
    own: &tail::Tail,
    subs_live: usize,
    now: OffsetDateTime,
) -> Option<(String, bool)> {
    let age = |at: OffsetDateTime| {
        let d = now - at;
        if d < Duration::minutes(1) {
            "now".to_owned()
        } else {
            span(d.whole_seconds())
        }
    };
    if subs_live > 0 && own.activity.as_ref().is_none_or(|a| a.delegates) {
        let mut line = format!(
            "{subs_live} sub-agent{} working",
            if subs_live == 1 { "" } else { "s" }
        );
        if let Some(a) = &own.activity {
            line.push_str(&format!(" · {}", age(a.at)));
        }
        return Some((line, false));
    }
    let a = own.activity.as_ref()?;
    let quiet = own.last.is_none_or(|l| now - l >= LIVE_FOR);
    if !a.running && quiet {
        return Some((format!("last: {} · {}", a.label, age(a.at)), true));
    }
    Some((format!("{} · {}", a.label, age(a.at)), false))
}

pub fn span(secs: i64) -> String {
    let secs = secs.max(0);
    let m = secs / 60;
    if m < 1 {
        format!("{secs}s")
    } else if m < 60 {
        format!("{m}m")
    } else if m < 48 * 60 {
        match m % 60 {
            0 => format!("{}h", m / 60),
            r => format!("{}h {r}m", m / 60),
        }
    } else {
        match (m / 60) % 24 {
            0 => format!("{}d", m / 1440),
            h => format!("{}d {h}h", m / 1440),
        }
    }
}

pub const METER_OLD: Duration = Duration::hours(24);

pub fn inferred(l: &usage::Left) -> bool {
    l.reset_passed.is_some()
}

pub fn meter_old(h: &Headroom, now: i64) -> Option<i64> {
    let m = h.meter?;
    let age = now - m.fetched_at;
    (age > METER_OLD.whole_seconds()).then_some(age)
}

pub fn current(h: &Headroom, now: i64) -> bool {
    h.metered()
        && meter_old(h, now).is_none()
        && [h.five, h.seven].iter().flatten().all(|l| !inferred(l))
}

pub const CONFIDENT: f64 = 0.40;

pub fn use_next<'a>(rooms: &'a [Headroom], skip: &[String], now: i64) -> Option<&'a Headroom> {
    rooms
        .iter()
        .filter(|h| !h.codex && h.usable() && !skip.contains(&h.profile))
        .filter_map(|h| h.left().map(|l| (h, l)))
        .filter(|(h, l)| current(h, now) && *l >= CONFIDENT)
        .max_by(|(a, la), (b, lb)| {
            la.total_cmp(lb)
                .then_with(|| a.last_seen.unwrap_or(0).cmp(&b.last_seen.unwrap_or(0)))
        })
        .map(|(h, _)| h)
        .or_else(|| usage::use_next_except(rooms, skip))
}

pub fn signed_out(rollup: &Rollup, now: OffsetDateTime) -> Vec<String> {
    let Ok(recent) = rollup.sessions_in(now - Duration::days(3), now + Duration::minutes(1)) else {
        return Vec::new();
    };
    let mut newest: BTreeMap<String, (OffsetDateTime, bool)> = BTreeMap::new();
    for r in recent {
        let f = &r.facts;
        let (Some(profile), Some(last)) = (f.profile(), f.last_turn) else {
            continue;
        };
        let failed = f.ending_detail.as_deref() == Some(rollup::SIGNED_OUT);
        match newest.get(&profile) {
            Some((at, _)) if *at >= last => {}
            _ => {
                newest.insert(profile, (last, failed));
            }
        }
    }
    newest
        .into_iter()
        .filter(|(_, (_, failed))| *failed)
        .map(|(p, _)| p)
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Resume {
    pub on: Option<String>,
    pub command: String,
    pub handoff: String,
}

impl Resume {
    pub fn clipboard(&self) -> String {
        format!("{}\n\n{}", self.command, self.handoff)
    }
}

pub fn resume(row: &Row, index: Option<&Index>, other: Option<&Headroom>) -> Option<Resume> {
    let target = Target {
        id: &row.id,
        tool: &row.tool,
        transcript: &row.transcript,
        cwd: row.cwd.as_deref(),
    };
    let (command, on) = match other.and_then(|h| h.dir.as_deref().map(|d| (h, d))) {
        Some((h, dir)) if row.profile.as_deref() != Some(h.profile.as_str()) => {
            (resume::command_on(&target, dir)?, Some(h.profile.clone()))
        }
        _ => (resume::command(&target)?, row.profile.clone()),
    };
    let open = index
        .and_then(|i| i.turns_for_session(&row.id).ok())
        .map(|t| resume::open_items(&t))
        .unwrap_or_default();
    Some(Resume {
        on,
        command,
        handoff: resume::handoff(
            &row.title,
            row.asked.as_deref(),
            row.outcome.as_deref(),
            &open,
        ),
    })
}

pub fn room_line(h: &Headroom, offset: UtcOffset) -> String {
    let now = OffsetDateTime::now_utc();
    let hm = |t: i64| when(t, now, offset);
    if !h.codex && h.metered() {
        let mut facts = Vec::new();
        if let Some(f) = h.five {
            let mut t = format!("5h {}% left", pct(f.frac));
            if f.source == usage::Source::Estimate {
                t.push_str(" (est.)");
            }
            match (f.resets_at, f.reset_passed) {
                (Some(r), _) => t.push_str(&format!(", resets {}", hm(r))),
                (None, Some(r)) => t.push_str(&format!(", reset {}", hm(r))),
                (None, None) => t.push_str(", no window"),
            }
            facts.push(t);
        }
        if let Some(sv) = h.seven {
            let mut t = format!("7d {}% left", pct(sv.frac));
            match (sv.resets_at, sv.reset_passed) {
                (Some(r), _) => t.push_str(&format!(", resets {}", hm(r))),
                (None, Some(r)) => t.push_str(&format!(", reset {} · not refreshed", hm(r))),
                (None, None) => {}
            }
            facts.push(t);
        }
        if let Some(at) = h.meter_stale {
            facts.push(format!("meter {} old", age(now.unix_timestamp() - at)));
        }
        if let Some(w) = h.weekly_until {
            facts.push(format!("weekly limit until {}", hm(w)));
        }
        if let usage::WindowState::Limited { reset } = h.window {
            facts.push(format!("limit hit, resets {}", hm(reset)));
        }
        return facts.join(" · ");
    }
    let left = match h.left() {
        Some(l) => format!("{}% left", pct(l)),
        None => "no estimate".to_owned(),
    };
    let mut facts = vec![left];
    if let Some(w) = h.weekly_until {
        facts.push(format!("weekly limit until {}", hm(w)));
    }
    match h.window {
        usage::WindowState::Limited { reset } => {
            facts.push(format!("limit hit, resets {}", hm(reset)))
        }
        usage::WindowState::Open { end, used, .. } if !h.codex => {
            facts.push(format!("resets {}", hm(end)));
            if h.left().is_none() {
                facts.push(format!("used {}", compact(used)));
            }
        }
        usage::WindowState::Open { end, .. } => facts.push(format!("resets {}", hm(end))),
        usage::WindowState::None => facts.push("no window open".into()),
    }
    if h.limit_from > 0 {
        facts.push(format!(
            "from {} limit {}",
            h.limit_from,
            if h.limit_from == 1 { "hit" } else { "hits" }
        ));
    } else if h.from_meter {
        facts.push("Codex's own figure".into());
    }
    if !h.codex {
        facts.push("est.".into());
    }
    facts.join(" · ")
}

pub fn pct(frac: f64) -> i64 {
    (frac * 100.0).round() as i64
}

pub fn when(t: i64, now: OffsetDateTime, offset: UtcOffset) -> String {
    let t = (t + 30).div_euclid(60) * 60;
    let Ok(at) = OffsetDateTime::from_unix_timestamp(t) else {
        return String::new();
    };
    let at = at.to_offset(offset);
    let hm = format!("{:02}:{:02}", at.hour(), at.minute());
    let today = now.to_offset(offset).date();
    if at.date() == today {
        hm
    } else if (at.date() - today).whole_days().abs() < 7 {
        let day = at.weekday().to_string();
        format!("{} {hm}", &day[..3])
    } else {
        let month = at.month().to_string();
        format!("{} {} {hm}", at.day(), &month[..3])
    }
}

pub fn age(secs: i64) -> String {
    let m = secs.max(0) / 60;
    if m < 60 {
        format!("{m}m")
    } else if m < 48 * 60 {
        format!("{}h", m / 60)
    } else {
        format!("{}d", m / 1440)
    }
}

pub fn compact(n: f64) -> String {
    if n >= 1e6 {
        format!("{:.1}M", n / 1e6)
    } else if n >= 1e3 {
        format!("{:.0}k", n / 1e3)
    } else {
        format!("{n:.0}")
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod tests;
