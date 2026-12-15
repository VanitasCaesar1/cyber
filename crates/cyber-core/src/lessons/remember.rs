use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use ulid::Ulid;

use crate::config::{Config, Workspace};
use crate::error::Error;
use crate::hook_log::{logs_dir, LOG_KEEP};
use crate::hooks::RowAgent;
use crate::model::REMEMBER_REVIEW_SECS;
use crate::prompts::{self, Entry};

use super::draft::{self, RememberRef, Reported};
use super::{deny, Lesson, Scope, Settled};

pub const MIN_QUOTE_CHARS: usize = 12;
pub const KEEPS_PER_DAY: usize = 3;
pub const LESSONS_PER_DAY: usize = 10;
pub const DEADLINE_ENV: &str = "CYBER_REMEMBER_REVIEW_SECS";
pub const LOG_FILE: &str = "remember.jsonl";
pub const STATS_DAYS: i64 = 14;
pub const KEEP_OFF: &str = "remember_keep is off, so a person keeps it";

pub fn review_deadline() -> Duration {
    let secs = std::env::var(DEADLINE_ENV)
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|s| (1..=120).contains(s))
        .unwrap_or(REMEMBER_REVIEW_SECS);
    Duration::from_secs(secs)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agent {
    ClaudeCode,
    Codex,
}

impl Agent {
    pub fn row(self) -> RowAgent {
        match self {
            Agent::ClaudeCode => RowAgent::ClaudeCode,
            Agent::Codex => RowAgent::Codex,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    NoAgent,
    NoSession,
    BadSession,
    Sandboxed,
    NoPrompts { agent: Agent, hook_installed: bool },
    NotTyped,
    TooShort,
    Failed(String),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::NoAgent => f.write_str(
                "this is for an agent the person asked to remember something; a person keeps a rule with cyber keep",
            ),
            Refusal::NoSession => f.write_str(
                "no session id: neither CLAUDE_CODE_SESSION_ID nor CODEX_THREAD_ID is set for this command",
            ),
            Refusal::BadSession => f.write_str(
                "the session id holds characters other than letters, digits, _ and -",
            ),
            Refusal::Sandboxed => f.write_str(
                "Codex's sandbox keeps cyber remember from writing to Cyber's home and from reaching the model that reviews the rule; run the same command again with escalated permissions, outside the sandbox",
            ),
            Refusal::NoPrompts {
                hook_installed: false,
                ..
            } => f.write_str(
                "Cyber's prompt hook isn't installed for this agent; run cyber hooks install",
            ),
            Refusal::NoPrompts { .. } => f.write_str(
                "no prompt typed in this session in the last 24 hours is recorded",
            ),
            Refusal::NotTyped => {
                f.write_str("those words aren't in anything you typed in this session")
            }
            Refusal::TooShort => write!(
                f,
                "the quote is shorter than {MIN_QUOTE_CHARS} characters; quote the person's own words"
            ),
            Refusal::Failed(why) => f.write_str(why),
        }
    }
}

pub fn session_of(get: impl Fn(&str) -> Option<String>) -> Result<(String, Agent), Refusal> {
    let set = |name: &str| get(name).filter(|v| !v.is_empty());
    let (raw, agent) = match (set("CLAUDE_CODE_SESSION_ID"), set("CODEX_THREAD_ID")) {
        (Some(id), _) => (id, Agent::ClaudeCode),
        (None, Some(id)) => (id, Agent::Codex),
        (None, None) => return Err(Refusal::NoSession),
    };
    if !raw
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(Refusal::BadSession);
    }
    let id = match agent {
        Agent::ClaudeCode => raw,
        Agent::Codex => format!("codex-{raw}"),
    };
    Ok((id, agent))
}

pub fn sandboxed(get: impl Fn(&str) -> Option<String>) -> bool {
    get("CODEX_SANDBOX").is_some_and(|v| !v.is_empty())
}

struct Folded {
    text: Vec<char>,
    at: Vec<usize>,
}

fn fold_char(c: char) -> char {
    match c {
        '\u{2018}' | '\u{2019}' => '\'',
        '\u{201C}' | '\u{201D}' => '"',
        other => other,
    }
}

fn fold(text: &str) -> Folded {
    let mut out = Folded {
        text: Vec::new(),
        at: Vec::new(),
    };
    let mut gap: Option<usize> = None;
    for (i, c) in text.chars().enumerate() {
        if c.is_whitespace() {
            if gap.is_none() && !out.text.is_empty() {
                gap = Some(i);
            }
            continue;
        }
        if let Some(g) = gap.take() {
            out.text.push(' ');
            out.at.push(g);
        }
        for lower in fold_char(c).to_lowercase() {
            out.text.push(lower);
            out.at.push(i);
        }
    }
    out
}

const EDGE_QUOTES: [char; 3] = ['"', '\'', '`'];
const TRAILING: [char; 8] = ['.', ',', ';', ':', '!', '?', '\u{2026}', ' '];

pub fn normalise_quote(raw: &str) -> String {
    let redacted = crate::redact::redact(raw);
    let mut chars = fold(redacted.as_str()).text;
    loop {
        let before = chars.len();
        while chars
            .first()
            .is_some_and(|c| EDGE_QUOTES.contains(c) || *c == ' ')
        {
            chars.remove(0);
        }
        while chars
            .last()
            .is_some_and(|c| EDGE_QUOTES.contains(c) || TRAILING.contains(c))
        {
            chars.pop();
        }
        if chars.len() == before {
            break;
        }
    }
    chars.into_iter().collect()
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub entry: Entry,
    pub start: usize,
    pub end: usize,
}

pub fn find_quote(entries: &[Entry], quote: &str) -> Option<Found> {
    let wanted: Vec<char> = normalise_quote(quote).chars().collect();
    if wanted.len() < MIN_QUOTE_CHARS {
        return None;
    }
    for entry in entries.iter().rev() {
        let folded = fold(&entry.text);
        if folded.text.len() < wanted.len() {
            continue;
        }
        for from in 0..=(folded.text.len() - wanted.len()) {
            let to = from + wanted.len();
            if folded.text[from..to] != wanted[..] {
                continue;
            }
            let before_ok = from == 0 || !(is_word(folded.text[from - 1]) && is_word(wanted[0]));
            let after_ok = to == folded.text.len()
                || !(is_word(folded.text[to]) && is_word(wanted[wanted.len() - 1]));
            if before_ok && after_ok {
                return Some(Found {
                    entry: entry.clone(),
                    start: folded.at[from],
                    end: folded.at[to - 1] + 1,
                });
            }
        }
    }
    None
}

pub fn cap_reason(home: &Path, now: OffsetDateTime) -> Option<String> {
    let offset = crate::usage::local_offset_at(now);
    let today = now.to_offset(offset).date();
    let mut kept = 0;
    let mut created = 0;
    let Ok(all) = super::list(home) else {
        return Some(
            "today's rules through cyber remember couldn't be counted, so a person keeps it"
                .to_owned(),
        );
    };
    for l in all.iter().filter(|l| l.from_remember()) {
        if l.created.to_offset(offset).date() == today {
            created += 1;
        }
        if l.kept
            .as_ref()
            .is_some_and(|k| k.at.to_offset(offset).date() == today)
        {
            kept += 1;
        }
    }
    if kept >= KEEPS_PER_DAY {
        return Some(format!(
            "today's limit of {KEEPS_PER_DAY} rules kept through cyber remember is used"
        ));
    }
    if created >= LESSONS_PER_DAY {
        return Some(format!(
            "today's limit of {LESSONS_PER_DAY} rules through cyber remember is used"
        ));
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Kept,
    Waiting,
    Checking,
}

impl Outcome {
    pub fn logged(self) -> &'static str {
        match self {
            Outcome::Kept => "kept",
            Outcome::Waiting | Outcome::Checking => "waiting",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done {
    pub outcome: Outcome,
    pub lesson: Lesson,
    pub reason: Option<String>,
    pub review_ms: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct Request<'a> {
    pub rule: &'a str,
    pub quote: &'a str,
    pub title: Option<&'a str>,
    pub scope: Scope,
    pub repository: Option<&'a str>,
    pub repo_root: Option<&'a Path>,
    pub session: &'a str,
    pub agent: Agent,
    pub deadline: Duration,
}

pub fn run(
    cfg: &Config,
    ws: Option<&Workspace>,
    request: &Request,
    now: OffsetDateTime,
) -> Result<Done, Refusal> {
    let entries = prompts::load(&cfg.home, request.session, now);
    if entries.is_empty() {
        let installed = crate::hooks::read_installed(&cfg.home);
        return Err(Refusal::NoPrompts {
            agent: request.agent,
            hook_installed: installed.is_on(request.agent.row()),
        });
    }
    if normalise_quote(request.quote).chars().count() < MIN_QUOTE_CHARS {
        return Err(Refusal::TooShort);
    }
    let found = find_quote(&entries, request.quote).ok_or(Refusal::NotTyped)?;
    let wait = if !cfg.remember.remember_keep {
        Some(KEEP_OFF.to_owned())
    } else if let Some(denied) = deny::check(request.rule, &request.scope, request.repo_root) {
        Some(denied.to_string())
    } else {
        cap_reason(&cfg.home, now)
    };
    let reference = RememberRef {
        session: request.session.to_owned(),
        prompt_at: found.entry.at,
        prompt: found.entry.text.clone(),
        quote_start: found.start,
        quote_end: found.end,
    };
    let lesson = draft::propose_reported(
        cfg,
        ws,
        &Reported {
            said: request.quote,
            rule: request.rule,
            title: request.title,
            scope: Some(request.scope.clone()),
            repository: request.repository,
            origin: Some(super::ORIGIN_REMEMBER),
            remember: Some(&reference),
            wait_reason: wait.as_deref(),
            ..Default::default()
        },
    )
    .map_err(|e| match e {
        Error::InvalidProposal(why) => Refusal::Failed(why),
        other => Refusal::Failed(other.to_string()),
    })?;
    if let Some(reason) = wait {
        return Ok(Done {
            outcome: Outcome::Waiting,
            lesson,
            reason: Some(reason),
            review_ms: None,
        });
    }
    let started = std::time::Instant::now();
    let reviewed = draft::review_remembered(cfg, &lesson, Some(request.deadline));
    let review_ms = Some(started.elapsed().as_millis() as u64);
    let review = match reviewed {
        Ok(review) => review,
        Err(err) => {
            return Ok(Done {
                outcome: Outcome::Checking,
                lesson,
                reason: Some(format!("the check did not finish: {err}")),
                review_ms,
            })
        }
    };
    let settled = super::settle_remembered(cfg, ws, lesson.id, review, now)
        .map_err(|e| Refusal::Failed(e.to_string()))?;
    let lesson = super::get(&cfg.home, lesson.id).map_err(|e| Refusal::Failed(e.to_string()))?;
    Ok(match settled {
        Settled::Kept(_) => Done {
            outcome: Outcome::Kept,
            lesson,
            reason: None,
            review_ms,
        },
        Settled::Waiting(reason) => Done {
            outcome: Outcome::Waiting,
            lesson,
            reason: Some(reason),
            review_ms,
        },
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogLine {
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    pub session: String,
    pub outcome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lesson: Option<Ulid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_ms: Option<u64>,
}

pub fn log_path(home: &Path) -> PathBuf {
    logs_dir(home).join(LOG_FILE)
}

pub fn append_log(home: &Path, line: &LogLine) {
    let mut line = line.clone();
    line.reason = line
        .reason
        .map(|r| super::detect::one_line(crate::redact::redact(&r).as_str(), 300));
    let Ok(mut text) = serde_json::to_vec(&line) else {
        return;
    };
    text.push(b'\n');
    if fs::create_dir_all(logs_dir(home)).is_err() {
        return;
    }
    let Ok(mut f) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path(home))
    else {
        return;
    };
    let _ = f.write_all(&text);
}

pub fn read_log(home: &Path, since: OffsetDateTime) -> Vec<LogLine> {
    fs::read_to_string(log_path(home))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<LogLine>(l).ok())
        .filter(|l| l.at >= since)
        .collect()
}

pub fn sweep_log(home: &Path, now: OffsetDateTime) {
    let path = log_path(home);
    let Ok(text) = fs::read_to_string(&path) else {
        return;
    };
    let keep = time::Duration::try_from(LOG_KEEP).unwrap_or(time::Duration::DAY);
    let mut dropped = false;
    let mut kept = String::new();
    for l in text.lines() {
        match serde_json::from_str::<LogLine>(l) {
            Ok(line) if now - line.at > keep => dropped = true,
            _ => {
                kept.push_str(l);
                kept.push('\n');
            }
        }
    }
    if dropped {
        let _ = crate::util::write_atomic_relaxed(&path, kept.as_bytes());
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Counts {
    pub kept: usize,
    pub waiting: usize,
    pub refused: usize,
}

pub fn counts(home: &Path, now: OffsetDateTime) -> Counts {
    let mut counts = Counts::default();
    for line in read_log(home, now - time::Duration::days(STATS_DAYS)) {
        match line.outcome.as_str() {
            "kept" => counts.kept += 1,
            "waiting" => counts.waiting += 1,
            "refused" => counts.refused += 1,
            _ => {}
        }
    }
    counts
}
