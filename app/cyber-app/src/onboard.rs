use std::collections::BTreeMap;

use serde_json::Value;
use time::format_description::well_known::Rfc3339;
use time::{Month, OffsetDateTime};

use crate::data::agent_name;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    NotStarted,
    InProgress,
    Skipped,
    Done,
}

pub const ONBOARD_CONTRACT: u32 = 9;

pub const INSTALL_LINE: &str =
    "curl -fsSL https://raw.githubusercontent.com/VanitasCaesar1/cyber/main/install.sh | sh";
pub const BREW_LINE: &str = "brew upgrade cyber";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Face {
    pub version: Option<String>,
    pub contract: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub phase: Phase,
    pub step: Option<String>,
    pub resume_at: Option<String>,
    pub set_up: bool,
    pub engine: Option<Face>,
}

impl Status {
    pub fn parse(line: &str) -> Option<Status> {
        let v: Value = serde_json::from_str(line).ok()?;
        if v["event"] != "status" {
            return None;
        }
        let phase = match v["state"].as_str()? {
            "not_started" => Phase::NotStarted,
            "in_progress" => Phase::InProgress,
            "skipped" => Phase::Skipped,
            "done" => Phase::Done,
            _ => return None,
        };
        let text = |key: &str| v[key].as_str().map(str::to_owned);
        let engine = v["engine"].is_object().then(|| Face {
            version: v["engine"]["version"].as_str().map(str::to_owned),
            contract: v["engine"]["contract"]
                .as_u64()
                .map_or(1, |n| u32::try_from(n).unwrap_or(u32::MAX)),
        });
        Some(Status {
            phase,
            step: text("step"),
            resume_at: text("resume_at"),
            set_up: v["set_up"].as_bool().unwrap_or(false),
            engine,
        })
    }

    pub fn contract(&self) -> u32 {
        self.engine.as_ref().map_or(1, |e| e.contract)
    }

    pub fn too_old(&self) -> bool {
        self.contract() < ONBOARD_CONTRACT
    }

    pub fn engine_version(&self) -> Option<String> {
        self.engine.as_ref().and_then(|e| e.version.clone())
    }

    pub fn opens_on_launch(&self) -> bool {
        match self.phase {
            Phase::NotStarted => !self.set_up,
            Phase::InProgress => true,
            Phase::Skipped | Phase::Done => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Ready(Status),
    TooOld { version: Option<String> },
    Broken(String),
}

pub const USAGE_EXIT: i32 = 2;

pub fn judge(
    status: Option<Status>,
    error: Option<String>,
    code: Option<i32>,
    stderr: &str,
) -> Answer {
    if code == Some(0)
        && let Some(status) = status
    {
        return if status.too_old() {
            Answer::TooOld {
                version: status.engine_version(),
            }
        } else {
            Answer::Ready(status)
        };
    }
    if code == Some(USAGE_EXIT) && error.is_none() && status.is_none() {
        return Answer::TooOld { version: None };
    }
    let said = error
        .filter(|why| !why.trim().is_empty())
        .or_else(|| Some(stderr.trim().to_owned()).filter(|why| !why.is_empty()));
    Answer::Broken(said.unwrap_or_else(|| match code {
        Some(0) => "Cyber answered, but not in a form the app can read.".to_owned(),
        Some(n) => format!("Cyber stopped with exit code {n} and said nothing."),
        None => "Cyber stopped before it answered.".to_owned(),
    }))
}

pub fn bare_version(line: &str) -> String {
    let line = line.trim();
    line.strip_prefix("cyber ").unwrap_or(line).to_owned()
}

pub fn is_homebrew(engine: &std::path::Path) -> bool {
    engine.parent().is_some_and(|dir| {
        crate::run::HOMEBREW_BINS
            .iter()
            .any(|b| dir == std::path::Path::new(b))
    })
}

pub fn update_line(engine: &std::path::Path) -> &'static str {
    if is_homebrew(engine) {
        BREW_LINE
    } else {
        INSTALL_LINE
    }
}

pub fn home_status(home: &std::path::Path) -> Status {
    let phase = match cyber_core::onboard::status(home) {
        Ok(cyber_core::onboard::Status::NotStarted) | Err(_) => Phase::NotStarted,
        Ok(cyber_core::onboard::Status::InProgress(_)) => Phase::InProgress,
        Ok(cyber_core::onboard::Status::Skipped(_)) => Phase::Skipped,
        Ok(cyber_core::onboard::Status::Done) => Phase::Done,
    };
    Status {
        phase,
        step: None,
        resume_at: None,
        set_up: home.join("config.toml").exists(),
        engine: None,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub path: String,
    pub display: String,
    pub profile: String,
    pub files: u64,
    pub protected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agent {
    pub tool: String,
    pub sessions: u64,
    pub oldest: Option<OffsetDateTime>,
    pub newest: Option<OffsetDateTime>,
    pub folders: Vec<Folder>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Detected {
    pub agents: Vec<Agent>,
    pub looked_in: Vec<String>,
}

fn stamp(v: &Value) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(v.as_str()?, &Rfc3339).ok()
}

impl Detected {
    pub fn parse(line: &str) -> Option<Detected> {
        let v: Value = serde_json::from_str(line).ok()?;
        if v["event"] != "detect" {
            return None;
        }
        let text = |v: &Value, key: &str| v[key].as_str().unwrap_or_default().to_owned();
        let agents = v["agents"]
            .as_array()?
            .iter()
            .map(|a| Agent {
                tool: text(a, "tool"),
                sessions: a["sessions"].as_u64().unwrap_or(0),
                oldest: stamp(&a["oldest"]),
                newest: stamp(&a["newest"]),
                folders: a["dirs"]
                    .as_array()
                    .map(|dirs| {
                        dirs.iter()
                            .map(|d| Folder {
                                path: text(d, "path"),
                                display: text(d, "display"),
                                profile: text(d, "profile"),
                                files: d["files"].as_u64().unwrap_or(0),
                                protected: d["protected"].as_bool().unwrap_or(false),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            })
            .collect();
        let looked_in = v["looked_in"]
            .as_array()
            .map(|l| {
                l.iter()
                    .filter_map(|s| s.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        Some(Detected { agents, looked_in })
    }

    pub fn folders(&self) -> Vec<(&Agent, &Folder)> {
        self.agents
            .iter()
            .flat_map(|a| a.folders.iter().map(move |f| (a, f)))
            .collect()
    }

    pub fn sessions(&self, ticks: &[bool]) -> u64 {
        self.folders()
            .iter()
            .zip(ticks)
            .filter(|(_, on)| **on)
            .map(|((_, f), _)| f.files)
            .sum()
    }

    pub fn agents_ticked(&self, ticks: &[bool]) -> usize {
        let mut at = 0;
        let mut n = 0;
        for a in &self.agents {
            let ticked = ticks.iter().skip(at).take(a.folders.len()).any(|t| *t);
            n += usize::from(ticked);
            at += a.folders.len();
        }
        n
    }

    pub fn chosen(&self, ticks: &[bool]) -> Vec<String> {
        self.folders()
            .iter()
            .zip(ticks)
            .filter(|(_, on)| **on)
            .map(|((_, f), _)| f.path.clone())
            .collect()
    }

    pub fn span(&self) -> Option<(OffsetDateTime, OffsetDateTime)> {
        let oldest = self.agents.iter().filter_map(|a| a.oldest).min()?;
        let newest = self.agents.iter().filter_map(|a| a.newest).max()?;
        Some((oldest, newest))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turn {
    pub action: String,
    pub quote: String,
    pub profile: Option<String>,
    pub project: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteRef {
    pub path: String,
    pub headings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Sent {
    pub turns: Vec<Turn>,
    pub notes: Vec<NoteRef>,
    pub reverses: Option<String>,
}

impl Sent {
    fn parse(v: &Value) -> Sent {
        let text = |v: &Value| {
            v.as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        Sent {
            turns: v["evidence"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|e| {
                            Some(Turn {
                                action: text(&e["action"])
                                    .map(|a| a.trim_start_matches("agent: ").to_owned())
                                    .unwrap_or_default(),
                                quote: text(&e["quote"])?,
                                profile: text(&e["profile"]),
                                project: text(&e["project"]),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default(),
            notes: v["notes"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|n| {
                            Some(NoteRef {
                                path: text(&n["path"])?,
                                headings: n["headings"]
                                    .as_array()
                                    .map(|h| h.iter().filter_map(text).collect())
                                    .unwrap_or_default(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default(),
            reverses: text(&v["reverses"]),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.turns.is_empty() && self.notes.is_empty() && self.reverses.is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub id: usize,
    pub quote: String,
    pub sessions: u64,
    pub sent: Sent,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Commands {
    pub draft: Vec<String>,
    pub review: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Estimate {
    pub calls: usize,
    pub command: String,
    pub commands: Commands,
    pub model_found: bool,
    pub looked_for: Vec<String>,
    pub groups: Vec<Group>,
}

fn words_of(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

impl Estimate {
    pub fn parse(line: &str) -> Option<Estimate> {
        let v: Value = serde_json::from_str(line).ok()?;
        if v["event"] != "estimate" {
            return None;
        }
        let mut commands = Commands {
            draft: words_of(&v["commands"]["draft"]),
            review: words_of(&v["commands"]["review"]),
        };
        if commands.draft.is_empty() {
            commands.draft = words_of(&v["command"]);
        }
        Some(Estimate {
            calls: v["calls"].as_u64()? as usize,
            command: commands
                .draft
                .iter()
                .take(2)
                .cloned()
                .collect::<Vec<_>>()
                .join(" "),
            commands,
            model_found: v["model"]["found"].as_bool().unwrap_or(false),
            looked_for: words_of(&v["model"]["looked_for"]),
            groups: v["groups"]
                .as_array()
                .map(|g| {
                    g.iter()
                        .filter_map(|g| {
                            Some(Group {
                                id: g["id"].as_u64()? as usize,
                                quote: g["quote"].as_str()?.to_owned(),
                                sessions: g["sessions"].as_u64().unwrap_or(0),
                                sent: Sent::parse(&g["evidence"]),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default(),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quote {
    pub id: u64,
    pub quote: String,
    pub count: u64,
    pub last: Option<OffsetDateTime>,
    pub agents: Vec<String>,
}

impl Quote {
    fn parse(v: &Value) -> Option<Quote> {
        Some(Quote {
            id: v["id"].as_u64()?,
            quote: v["quote"].as_str()?.to_owned(),
            count: v["count"].as_u64().unwrap_or(0),
            last: stamp(&v["last"]),
            agents: v["agents"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|s| s.as_str().map(agent_name))
                        .collect()
                })
                .unwrap_or_default(),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thirty {
    pub corrections: u64,
    pub by_agent: BTreeMap<String, u64>,
    pub top: Vec<Quote>,
}

fn by_agent(v: &Value) -> BTreeMap<String, u64> {
    v.as_object()
        .map(|m| {
            m.iter()
                .filter_map(|(k, n)| Some((k.clone(), n.as_u64()?)))
                .collect()
        })
        .unwrap_or_default()
}

pub const QUOTES_SHOWN: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Reading {
    pub files_done: u64,
    pub files_total: u64,
    pub sessions: u64,
    pub corrections: u64,
    pub by_agent: BTreeMap<String, u64>,
    pub removed: BTreeMap<String, u64>,
    pub repositories: Option<u64>,
    pub quotes: Vec<Quote>,
    pub thirty: Option<Thirty>,
    pub confirmed: bool,
    pub rebuild: bool,
    pub ended: bool,
    pub failed: Option<String>,
}

pub enum Change {
    None,
    Counted,
    Quote,
    Ranked,
}

impl Reading {
    pub fn apply(&mut self, line: &str) -> Change {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return Change::None;
        };
        let num = |key: &str| v[key].as_u64();
        match v["event"].as_str() {
            Some("count") => {
                self.files_done = num("files_done").unwrap_or(self.files_done);
                self.files_total = num("files_total").unwrap_or(self.files_total);
                self.sessions = num("sessions").unwrap_or(self.sessions);
                self.corrections = num("corrections").unwrap_or(self.corrections);
                self.by_agent = by_agent(&v["by_agent"]);
                self.removed = by_agent(&v["removed"]);
                self.repositories = num("repositories").or(self.repositories);
                Change::Counted
            }
            Some("repeated") => {
                let Some(q) = Quote::parse(&v) else {
                    return Change::None;
                };
                if std::mem::take(&mut self.rebuild) {
                    self.quotes.clear();
                }
                match self.quotes.iter_mut().find(|k| k.id == q.id) {
                    Some(k) => {
                        *k = q;
                        Change::Counted
                    }
                    None => {
                        self.quotes.push(q);
                        Change::Quote
                    }
                }
            }
            Some("thirty_days") => {
                let top = v["top"]
                    .as_array()
                    .map(|t| t.iter().filter_map(Quote::parse).collect())
                    .unwrap_or_default();
                self.thirty = Some(Thirty {
                    corrections: num("corrections").unwrap_or(0),
                    by_agent: by_agent(&v["by_agent"]),
                    top,
                });
                self.rebuild = false;
                if self.confirmed {
                    Change::Ranked
                } else {
                    Change::Counted
                }
            }
            Some("confirmed") => {
                self.confirmed = true;
                self.rebuild = true;
                self.thirty = None;
                Change::Counted
            }
            Some("end") => {
                self.ended = true;
                self.files_done = num("files_done").unwrap_or(self.files_done);
                self.sessions = num("sessions").unwrap_or(self.sessions);
                self.corrections = num("corrections").unwrap_or(self.corrections);
                Change::Counted
            }
            Some("error") => {
                self.failed = Some(
                    v["message"]
                        .as_str()
                        .unwrap_or("The read stopped.")
                        .to_owned(),
                );
                Change::Counted
            }
            _ => Change::None,
        }
    }

    pub fn removed_line(&self) -> Option<String> {
        let mut ranked: Vec<(&String, &u64)> =
            self.removed.iter().filter(|(_, n)| **n > 0).collect();
        ranked.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
        let parts: Vec<String> = ranked
            .into_iter()
            .map(|(kind, n)| {
                let (one, many) = match kind.as_str() {
                    "pem" => ("private key", "private keys"),
                    "aws" => ("AWS key", "AWS keys"),
                    "github" => ("GitHub token", "GitHub tokens"),
                    "provider" => ("API key", "API keys"),
                    "jwt" => ("login token", "login tokens"),
                    "auth" => ("auth header", "auth headers"),
                    "kv" => ("password or secret", "passwords or secrets"),
                    "email" => ("email", "emails"),
                    "aadhaar" => ("Aadhaar number", "Aadhaar numbers"),
                    "phone" => ("phone number", "phone numbers"),
                    _ => ("other item", "other items"),
                };
                plural(*n, one, many)
            })
            .collect();
        (!parts.is_empty()).then(|| format!("Removed before indexing: {}.", parts.join(", ")))
    }

    pub fn ranked(&self) -> Option<&Thirty> {
        self.thirty.as_ref().filter(|_| self.confirmed)
    }

    pub fn agent_corrections(&self) -> Vec<(String, u64)> {
        let from = self.ranked().map_or(&self.by_agent, |t| &t.by_agent);
        let mut rows: Vec<(String, u64)> = from
            .iter()
            .filter(|(_, n)| **n > 0)
            .map(|(k, n)| (agent_name(k), *n))
            .collect();
        rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        rows
    }

    pub fn shown_quotes(&self) -> &[Quote] {
        &self.quotes[..self.quotes.len().min(QUOTES_SHOWN)]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verdict {
    pub confirmed: bool,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drafted {
    pub epoch: usize,
    pub group: usize,
    pub quote: Option<String>,
    pub title: String,
    pub rule: String,
    pub verdict: Option<Verdict>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraftEnd {
    pub confirmed: u64,
    pub rejected: u64,
    pub no_rule: u64,
    pub waiting: u64,
    pub calls: u64,
    pub failed: bool,
    pub stopped: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Drafting {
    pub epoch: usize,
    pub drafts: Vec<Drafted>,
    pub no_rule: Vec<usize>,
    pub failed: Option<String>,
    pub end: Option<DraftEnd>,
}

pub enum DraftChange {
    None,
    Drafted,
    Verdict,
    Ended,
}

impl Drafting {
    pub fn begin(&mut self) {
        self.failed = None;
        self.end = None;
    }

    pub fn retry(&mut self) {
        self.begin();
        self.epoch += 1;
    }

    pub fn calls_done(&self) -> usize {
        let now = self.drafts.iter().filter(|d| d.epoch == self.epoch);
        let reviewed = now.clone().filter(|d| d.verdict.is_some()).count();
        now.count() + reviewed + self.no_rule.len()
    }

    pub fn fail(&mut self, why: String) {
        self.failed = Some(why);
    }

    pub fn apply(&mut self, line: &str, groups: &[Group]) -> DraftChange {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return DraftChange::None;
        };
        let text = |key: &str| v[key].as_str().unwrap_or_default().to_owned();
        let group = v["group"].as_u64().map(|g| g as usize);
        match v["event"].as_str() {
            Some("drafted") => {
                let Some(group) = group else {
                    return DraftChange::None;
                };
                self.drafts.push(Drafted {
                    epoch: self.epoch,
                    quote: groups
                        .iter()
                        .find(|g| g.id == group)
                        .map(|g| g.quote.clone()),
                    group,
                    title: text("title"),
                    rule: text("rule"),
                    verdict: None,
                });
                DraftChange::Drafted
            }
            Some("verdict") => {
                let Some(group) = group else {
                    return DraftChange::None;
                };
                let epoch = self.epoch;
                if let Some(d) = self
                    .drafts
                    .iter_mut()
                    .find(|d| d.epoch == epoch && d.group == group)
                {
                    d.verdict = Some(Verdict {
                        confirmed: v["confirmed"].as_bool().unwrap_or(false),
                        reason: text("reason"),
                    });
                }
                DraftChange::Verdict
            }
            Some("no_rule") => {
                if let Some(group) = group {
                    self.no_rule.push(group);
                }
                DraftChange::Verdict
            }
            Some("failed") => {
                self.failed = Some(text("error"));
                DraftChange::Ended
            }
            Some("error") => {
                self.failed = Some(
                    v["message"]
                        .as_str()
                        .unwrap_or("Drafting stopped.")
                        .to_owned(),
                );
                DraftChange::Ended
            }
            Some("end") => {
                let n = |key: &str| v[key].as_u64().unwrap_or(0);
                let end = DraftEnd {
                    confirmed: n("confirmed"),
                    rejected: n("rejected"),
                    no_rule: n("no_rule"),
                    waiting: n("waiting"),
                    calls: n("calls"),
                    failed: v["failed"].as_bool().unwrap_or(false),
                    stopped: v["stopped"].as_bool().unwrap_or(false),
                };
                if end.failed && self.failed.is_none() {
                    self.failed = Some("A model call failed.".to_owned());
                }
                self.end = Some(end);
                DraftChange::Ended
            }
            _ => DraftChange::None,
        }
    }

    pub fn ended(&self) -> bool {
        self.end.is_some() || self.failed.is_some()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Evidence {
    pub quote: String,
    pub at: Option<OffsetDateTime>,
    pub place: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waiting {
    pub id: String,
    pub title: String,
    pub rule: String,
    pub sessions: u64,
    pub evidence: Vec<Evidence>,
    pub reviewer: Option<String>,
    pub already_in: Vec<String>,
}

impl Waiting {
    pub fn already_in_files(&self) -> Option<String> {
        let mut names: Vec<&str> = Vec::new();
        for file in &self.already_in {
            let name = file.rsplit('/').next().unwrap_or(file);
            if !name.is_empty() && !names.contains(&name) {
                names.push(name);
            }
        }
        match names.as_slice() {
            [] => None,
            [one] => Some((*one).to_owned()),
            [init @ .., last] => Some(format!("{} and {last}", init.join(", "))),
        }
    }
}

pub fn queue(line: &str) -> Option<Vec<Waiting>> {
    let v: Value = serde_json::from_str(line).ok()?;
    if v["event"] != "queue" {
        return None;
    }
    let text = |v: &Value, key: &str| v[key].as_str().unwrap_or_default().to_owned();
    Some(
        v["waiting"]
            .as_array()?
            .iter()
            .filter_map(|w| {
                Some(Waiting {
                    id: w["id"].as_str()?.to_owned(),
                    title: text(w, "title"),
                    rule: text(w, "rule"),
                    sessions: w["sessions"].as_u64().unwrap_or(0),
                    evidence: w["evidence"]
                        .as_array()
                        .map(|e| {
                            e.iter()
                                .map(|e| Evidence {
                                    quote: text(e, "quote"),
                                    at: stamp(&e["at"]),
                                    place: e["project"]
                                        .as_str()
                                        .map(str::to_owned)
                                        .or_else(|| e["profile"].as_str().map(str::to_owned)),
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                    reviewer: w["reviewer"].as_str().map(str::to_owned),
                    already_in: w["already_in"]
                        .as_array()
                        .map(|found| {
                            found
                                .iter()
                                .filter_map(|f| f["file"].as_str().map(str::to_owned))
                                .collect()
                        })
                        .unwrap_or_default(),
                })
            })
            .collect(),
    )
}

pub fn preview(line: &str) -> Option<String> {
    let v: Value = serde_json::from_str(line).ok()?;
    (v["event"] == "preview")
        .then(|| v["text"].as_str().map(str::to_owned))
        .flatten()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sized {
    pub text: String,
    pub bytes: u64,
    pub budget: u64,
}

pub fn sized(line: &str) -> Option<Sized> {
    let v: Value = serde_json::from_str(line).ok()?;
    if v["event"] != "preview" {
        return None;
    }
    Some(Sized {
        text: v["text"].as_str()?.to_owned(),
        bytes: v["bytes"].as_u64()?,
        budget: v["budget"].as_u64()?,
    })
}

pub fn decided(line: &str) -> Option<usize> {
    let v: Value = serde_json::from_str(line).ok()?;
    (v["event"] == "decided").then(|| v["waiting"].as_u64().unwrap_or(0) as usize)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HookFile {
    pub path: String,
    pub profile: Option<String>,
    pub change: String,
    pub lines: Option<String>,
    pub removes: Option<String>,
}

impl HookFile {
    pub fn added(&self) -> usize {
        entry_count(self.lines.as_deref())
    }

    pub fn taken(&self) -> usize {
        entry_count(self.removes.as_deref())
    }
}

pub fn entry_count(text: Option<&str>) -> usize {
    let Some(v) = text.and_then(|t| serde_json::from_str::<Value>(t).ok()) else {
        return 0;
    };
    v["hooks"]
        .as_object()
        .map(|events| {
            events
                .values()
                .map(|e| e.as_array().map_or(0, Vec::len))
                .sum()
        })
        .unwrap_or(0)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentPlan {
    pub agent: String,
    pub name: String,
    pub sessions: u64,
    pub default: bool,
    pub files: Vec<HookFile>,
    pub removes: Vec<String>,
}

impl AgentPlan {
    pub fn entries(&self) -> usize {
        self.files.iter().map(|f| f.added() + f.taken()).sum()
    }
}

pub fn plan(line: &str) -> Option<Vec<AgentPlan>> {
    let v: Value = serde_json::from_str(line).ok()?;
    if v["event"] != "plan" {
        return None;
    }
    let text = |v: &Value, key: &str| v[key].as_str().unwrap_or_default().to_owned();
    Some(
        v["agents"]
            .as_array()?
            .iter()
            .map(|a| AgentPlan {
                agent: text(a, "agent"),
                name: agent_name(&text(a, "agent")),
                sessions: a["sessions"].as_u64().unwrap_or(0),
                default: a["default"].as_bool().unwrap_or(false),
                files: a["files"]
                    .as_array()
                    .map(|f| {
                        f.iter()
                            .map(|f| HookFile {
                                path: text(f, "file"),
                                profile: f["profile"]
                                    .as_str()
                                    .filter(|p| !p.is_empty() && *p != "default")
                                    .map(str::to_owned),
                                change: text(f, "change"),
                                lines: f["lines"].as_str().map(str::to_owned),
                                removes: f["removes"].as_str().map(str::to_owned),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                removes: a["removes"]
                    .as_array()
                    .map(|r| {
                        r.iter()
                            .filter_map(|s| s.as_str().map(str::to_owned))
                            .collect()
                    })
                    .unwrap_or_default(),
            })
            .collect(),
    )
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Delivered {
    pub agents: Vec<String>,
    pub chosen: Vec<String>,
    pub written: Vec<String>,
    pub removed: Vec<String>,
}

pub fn delivered(line: &str) -> Option<Delivered> {
    let v: Value = serde_json::from_str(line).ok()?;
    if v["event"] != "delivered" {
        return None;
    }
    let list = |key: &str| -> Vec<String> {
        v[key]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|s| s.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut written = list("written");
    written.extend(list("replaced"));
    Some(Delivered {
        agents: list("chosen"),
        chosen: list("chosen").iter().map(|a| agent_name(a)).collect(),
        written,
        removed: list("removed"),
    })
}

pub fn plural(n: u64, one: &str, many: &str) -> String {
    format!("{} {}", number(n), if n == 1 { one } else { many })
}

pub fn number(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('\u{202f}');
        }
        out.push(c);
    }
    out
}

fn month(m: Month) -> &'static str {
    match m {
        Month::January => "Jan",
        Month::February => "Feb",
        Month::March => "Mar",
        Month::April => "Apr",
        Month::May => "May",
        Month::June => "Jun",
        Month::July => "Jul",
        Month::August => "Aug",
        Month::September => "Sep",
        Month::October => "Oct",
        Month::November => "Nov",
        Month::December => "Dec",
    }
}

fn local(t: OffsetDateTime) -> OffsetDateTime {
    t.to_offset(cyber_core::usage::local_offset_at(t))
}

pub fn day(t: OffsetDateTime) -> String {
    let t = local(t);
    format!("{} {}", t.day(), month(t.month()))
}

pub fn span(from: OffsetDateTime, to: OffsetDateTime) -> String {
    let (a, b) = (local(from), local(to));
    if a.year() == b.year() {
        format!("{} to {}", day(from), day(to))
    } else {
        format!("{} {} to {} {}", day(from), a.year(), day(to), b.year())
    }
}

pub fn list(words: &[String]) -> String {
    match words {
        [] => String::new(),
        [one] => one.clone(),
        [first, last] => format!("{first} and {last}"),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    pub agent: String,
    pub profile: Option<String>,
    pub at: OffsetDateTime,
    pub rules: u64,
}

pub fn hooks_seen(line: &str) -> Option<Vec<Seen>> {
    let v: Value = serde_json::from_str(line).ok()?;
    if v["event"] != "status" {
        return None;
    }
    Some(
        v["hooks_seen"]
            .as_array()
            .map(|all| {
                all.iter()
                    .filter_map(|e| {
                        Some(Seen {
                            agent: e["agent"].as_str()?.to_owned(),
                            profile: e["profile"].as_str().map(str::to_owned),
                            at: stamp(&e["at"])?,
                            rules: e["rules"].as_u64().unwrap_or(0),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default(),
    )
}

pub fn latest_seen(seen: &[Seen]) -> Option<&Seen> {
    seen.iter().max_by_key(|s| s.at)
}

pub fn waiting_for_session(agents: &[String]) -> String {
    let mut names: Vec<&str> = Vec::new();
    for a in agents {
        if !names.contains(&a.as_str()) {
            names.push(a);
        }
    }
    match names.as_slice() {
        [one] => format!("Open a new {one} session to see it work."),
        [a, b] => format!("Open a new {a} or {b} session to see it work."),
        _ => "Open a new session in one of your agents to see it work.".to_owned(),
    }
}

pub fn session_started(rules: u64) -> String {
    if rules == 0 {
        return "A new session started.".to_owned();
    }
    format!(
        "A new session started with your {}.",
        plural(rules, "rule", "rules")
    )
}

pub fn ago(now: OffsetDateTime, at: OffsetDateTime) -> String {
    let secs = (now - at).whole_seconds();
    if secs < 60 {
        return "just now".to_owned();
    }
    let (n, one, many) = if secs < 3600 {
        (secs / 60, "minute", "minutes")
    } else if secs < 86_400 {
        (secs / 3600, "hour", "hours")
    } else {
        (secs / 86_400, "day", "days")
    };
    format!("{} ago", plural(n as u64, one, many))
}

pub fn ago_changes_in(now: OffsetDateTime, at: OffsetDateTime) -> std::time::Duration {
    let secs = (now - at).whole_seconds().max(0);
    let step = if secs < 3600 {
        60
    } else if secs < 86_400 {
        3600
    } else {
        86_400
    };
    std::time::Duration::from_secs((step - secs % step) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DETECT: &str = r#"{"event":"detect","agents":[{"bytes":10,"dirs":[{"bytes":9,"display":"~/.claude/projects","excluded":false,"files":50,"newest":"2026-12-10T18:01:40Z","oldest":"2026-11-15T18:01:40Z","path":"/u/.claude/projects","profile":"default","protected":false,"tool":"claude-code"},{"bytes":1,"display":"~/Documents/.claude/projects","excluded":false,"files":5,"newest":"2026-12-10T18:01:40Z","oldest":"2026-05-26T18:01:40Z","path":"/u/Documents/.claude/projects","profile":"docs","protected":true,"tool":"claude-code"}],"newest":"2026-12-10T18:01:40Z","oldest":"2026-05-26T18:01:40Z","sessions":55,"tool":"claude-code"}],"bytes":10,"looked_in":["~/.claude*/projects","~/.codex/sessions"],"sessions":55}"#;

    #[test]
    fn the_time_label_changes_at_the_next_minute_hour_or_day() {
        let at = time::macros::datetime!(2026-12-15 12:00:00 UTC);
        let secs = |s: i64| at + time::Duration::seconds(s);
        let due = |s: i64| ago_changes_in(secs(s), at).as_secs();
        assert_eq!(due(0), 60);
        assert_eq!(due(59), 1);
        assert_eq!(due(61), 59);
        assert_eq!(due(3599), 1);
        assert_eq!(due(3600), 3600);
        assert_eq!(due(86_400 + 5), 86_395);
        assert_eq!(ago(secs(59), at), "just now");
        assert_eq!(ago(secs(60), at), "1 minute ago");
    }

    #[test]
    fn status_opens_welcome_when_not_started_or_in_progress_and_not_when_set_up_skipped_or_done() {
        let of = |state: &str, set_up: bool| {
            Status::parse(&format!(
                r#"{{"event":"status","state":"{state}","step":"index","resume_at":"index","set_up":{set_up}}}"#
            ))
            .unwrap()
            .opens_on_launch()
        };
        assert!(of("not_started", false));
        assert!(of("in_progress", true));
        assert!(!of("not_started", true));
        assert!(!of("skipped", false));
        assert!(!of("done", true));
        assert!(Status::parse("{\"event\":\"end\"}").is_none());
        assert!(Status::parse("not json").is_none());
    }

    fn status_with(engine: &str) -> String {
        format!(
            r#"{{"event":"status","state":"not_started","resume_at":"install","set_up":false{engine}}}"#
        )
    }

    #[test]
    fn status_reads_the_engine_and_its_contract() {
        let with = Status::parse(&status_with(&format!(
            r#","engine":{{"version":"1.1.0","contract":{ONBOARD_CONTRACT}}}"#
        )))
        .unwrap();
        assert_eq!(
            with.engine,
            Some(Face {
                version: Some("1.1.0".to_owned()),
                contract: ONBOARD_CONTRACT
            })
        );
        assert_eq!(with.contract(), ONBOARD_CONTRACT);
        assert!(!with.too_old());
        assert_eq!(with.engine_version().as_deref(), Some("1.1.0"));
    }

    #[test]
    fn a_status_with_no_engine_is_contract_one_and_too_old() {
        let bare = Status::parse(&status_with("")).unwrap();
        assert_eq!(bare.engine, None);
        assert_eq!(bare.contract(), 1);
        assert!(bare.too_old());
        assert_eq!(bare.engine_version(), None);
    }

    #[test]
    fn the_contract_number_decides_too_old_equal_and_newer() {
        let of = |n: &str| {
            Status::parse(&status_with(&format!(
                r#","engine":{{"version":"9.9.9","contract":{n}}}"#
            )))
            .unwrap()
        };
        assert!(of("1").too_old());
        assert!(of("2").too_old());
        assert!(of("5").too_old());
        assert!(of("6").too_old());
        assert!(of("8").too_old());
        assert!(!of("9").too_old());
        assert!(!of("10").too_old());
        assert_eq!(of("9").contract(), 9);
        assert_eq!(of("99999999999").contract(), u32::MAX);
        assert_eq!(ONBOARD_CONTRACT, 9);
    }

    #[test]
    fn an_engine_without_a_readable_contract_counts_as_contract_one() {
        for engine in [
            r#","engine":{"version":"1.1.0"}"#,
            r#","engine":{"version":"1.1.0","contract":"two"}"#,
            r#","engine":{}"#,
        ] {
            let s = Status::parse(&status_with(engine)).unwrap();
            assert!(s.engine.is_some(), "{engine}");
            assert!(s.too_old(), "{engine}");
        }
        let odd = Status::parse(&status_with(r#","engine":"1.1.0""#)).unwrap();
        assert_eq!(odd.engine, None);
    }

    fn ready() -> Option<Status> {
        Status::parse(&status_with(&format!(
            r#","engine":{{"version":"1.1.0","contract":{ONBOARD_CONTRACT}}}"#
        )))
    }

    #[test]
    fn a_usage_error_with_no_output_is_an_engine_with_no_onboard() {
        assert_eq!(
            judge(
                None,
                None,
                Some(2),
                "error: unrecognized subcommand 'onboard'"
            ),
            Answer::TooOld { version: None }
        );
        assert_eq!(
            judge(None, None, Some(2), ""),
            Answer::TooOld { version: None }
        );
    }

    #[test]
    fn a_status_line_below_the_contract_is_too_old_and_keeps_its_version() {
        let old = Status::parse(&status_with(
            r#","engine":{"version":"1.0.1","contract":1}"#,
        ));
        assert_eq!(
            judge(old, None, Some(0), ""),
            Answer::TooOld {
                version: Some("1.0.1".to_owned())
            }
        );
        let bare = Status::parse(&status_with(""));
        assert_eq!(
            judge(bare, None, Some(0), ""),
            Answer::TooOld { version: None }
        );
    }

    #[test]
    fn a_status_at_or_above_the_contract_is_ready() {
        assert!(matches!(
            judge(ready(), None, Some(0), ""),
            Answer::Ready(_)
        ));
        let newer = Status::parse(&status_with(
            r#","engine":{"version":"2.0.0","contract":99}"#,
        ));
        assert!(matches!(judge(newer, None, Some(0), ""), Answer::Ready(_)));
    }

    #[test]
    fn any_other_failure_is_broken_and_says_what_it_can() {
        let broken = |status, error: Option<&str>, code, stderr: &str| match judge(
            status,
            error.map(str::to_owned),
            code,
            stderr,
        ) {
            Answer::Broken(why) => why,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            broken(None, Some("the record is unreadable"), Some(1), "noise"),
            "the record is unreadable"
        );
        assert_eq!(
            broken(None, Some("a usage problem"), Some(2), ""),
            "a usage problem"
        );
        assert_eq!(
            broken(None, None, Some(101), "panicked\nat x"),
            "panicked\nat x"
        );
        assert_eq!(
            broken(None, None, Some(1), "  \n"),
            "Cyber stopped with exit code 1 and said nothing."
        );
        assert_eq!(
            broken(None, None, None, ""),
            "Cyber stopped before it answered."
        );
        assert_eq!(
            broken(None, None, Some(0), ""),
            "Cyber answered, but not in a form the app can read."
        );
        assert!(broken(ready(), None, Some(1), "").contains("exit code 1"));
    }

    #[test]
    fn the_update_line_is_brew_for_a_homebrew_path_and_the_script_otherwise() {
        use std::path::Path;
        assert_eq!(update_line(Path::new("/opt/homebrew/bin/cyber")), BREW_LINE);
        assert_eq!(update_line(Path::new("/usr/local/bin/cyber")), BREW_LINE);
        assert_eq!(
            update_line(Path::new("/Users/a/.local/bin/cyber")),
            INSTALL_LINE
        );
        assert_eq!(
            update_line(Path::new("/Users/a/.cargo/bin/cyber")),
            INSTALL_LINE
        );
        assert!(INSTALL_LINE.ends_with("/install.sh | sh"));
        assert_eq!(BREW_LINE, "brew upgrade cyber");
    }

    #[test]
    fn a_bare_version_drops_the_name_the_version_flag_prints() {
        assert_eq!(bare_version("cyber 1.0.0\n"), "1.0.0");
        assert_eq!(bare_version("1.0.0"), "1.0.0");
    }

    #[test]
    #[allow(clippy::disallowed_methods)]
    fn the_home_status_follows_the_record_and_config_toml() {
        let home = tempfile::tempdir().unwrap();
        let fresh = home_status(home.path());
        assert_eq!(fresh.phase, Phase::NotStarted);
        assert!(fresh.opens_on_launch());
        std::fs::write(home.path().join("config.toml"), "").unwrap();
        let set_up = home_status(home.path());
        assert!(set_up.set_up);
        assert!(!set_up.opens_on_launch());
    }

    #[test]
    fn detect_lists_one_row_per_folder_and_totals_only_the_ticked() {
        let d = Detected::parse(DETECT).unwrap();
        assert_eq!(d.folders().len(), 2);
        assert_eq!(d.sessions(&[true, true]), 55);
        assert_eq!(d.sessions(&[true, false]), 50);
        assert_eq!(d.sessions(&[false, false]), 0);
        assert_eq!(d.agents_ticked(&[false, true]), 1);
        assert_eq!(d.agents_ticked(&[false, false]), 0);
        assert_eq!(d.chosen(&[false, true]), ["/u/Documents/.claude/projects"]);
        assert!(d.folders()[1].1.protected);
        assert_eq!(d.looked_in.len(), 2);
    }

    fn quote(id: u64, count: u64) -> String {
        format!(
            r#"{{"event":"repeated","id":{id},"quote":"q{id}","count":{count},"last":"2026-12-10T18:00:00Z","agents":["claude-code"]}}"#
        )
    }

    #[test]
    fn quotes_are_only_added_and_a_known_one_changes_its_count_in_place() {
        let mut r = Reading::default();
        assert!(matches!(r.apply(&quote(0, 2)), Change::Quote));
        assert!(matches!(r.apply(&quote(1, 2)), Change::Quote));
        assert!(matches!(r.apply(&quote(0, 3)), Change::Counted));
        assert_eq!(r.quotes.len(), 2);
        assert_eq!(r.quotes[0].count, 3);
        assert_eq!(r.quotes[0].agents, ["Claude Code"]);
        for id in 2..9 {
            r.apply(&quote(id, 2));
        }
        assert_eq!(r.shown_quotes().len(), QUOTES_SHOWN);
        assert_eq!(r.shown_quotes()[0].id, 0);
    }

    #[test]
    fn the_ranked_three_show_only_once_confirmed_and_replace_the_quotes_once() {
        let mut r = Reading::default();
        r.apply(&quote(0, 2));
        let top = r#"{"event":"thirty_days","corrections":51,"top":[{"id":0,"quote":"a","count":19,"last":"2026-12-10T18:00:00Z","agents":["codex"]}]}"#;
        assert!(matches!(r.apply(top), Change::Counted));
        assert!(
            r.ranked().is_none(),
            "before the commit the 30 days are not final"
        );
        r.apply(r#"{"event":"confirmed","excluded":[],"sessions":50,"corrections":50}"#);
        assert!(r.thirty.is_none());
        assert!(matches!(r.apply(top), Change::Ranked));
        assert_eq!(r.ranked().unwrap().top[0].agents, ["Codex"]);
        assert_eq!(r.ranked().unwrap().corrections, 51);
    }

    #[test]
    fn a_rebuild_after_the_commit_replaces_the_quotes_without_a_gap() {
        let mut r = Reading::default();
        r.apply(&quote(0, 5));
        r.apply(&quote(1, 4));
        r.apply(r#"{"event":"confirmed","excluded":[],"sessions":1,"corrections":1}"#);
        assert_eq!(r.quotes.len(), 2, "the rows stay until the new ones come");
        r.apply(&quote(0, 3));
        assert_eq!(r.quotes.len(), 1);
        assert_eq!(r.quotes[0].count, 3);
    }

    #[test]
    fn counts_end_and_errors_land() {
        let mut r = Reading::default();
        r.apply(r#"{"event":"count","files_done":3,"files_total":9,"sessions":3,"corrections":2,"reached":null}"#);
        assert_eq!((r.files_done, r.files_total, r.corrections), (3, 9, 2));
        r.apply(r#"{"event":"end","files_done":9,"sessions":8,"corrections":7,"committed":true}"#);
        assert!(r.ended);
        assert_eq!(r.sessions, 8);
        r.apply(r#"{"event":"error","message":"no agent history found"}"#);
        assert_eq!(r.failed.as_deref(), Some("no agent history found"));
    }

    #[test]
    fn corrections_per_agent_come_from_the_running_count_then_from_the_ranked_thirty_days() {
        let mut r = Reading::default();
        r.apply(r#"{"event":"count","files_done":1,"files_total":9,"sessions":4,"corrections":9,"by_agent":{"claude-code":6,"codex":3,"cursor":0},"reached":null}"#);
        assert_eq!(
            r.agent_corrections(),
            [("Claude Code".to_owned(), 6), ("Codex".to_owned(), 3)]
        );
        r.apply(r#"{"event":"confirmed","excluded":[],"sessions":1,"corrections":1}"#);
        r.apply(r#"{"event":"thirty_days","corrections":4,"by_agent":{"claude-code":1,"codex":3},"top":[]}"#);
        assert_eq!(
            r.agent_corrections(),
            [("Codex".to_owned(), 3), ("Claude Code".to_owned(), 1)]
        );
    }

    #[test]
    fn drafts_take_their_verdicts_and_a_retry_keeps_the_earlier_ones_apart() {
        let groups = [Group {
            id: 0,
            quote: "q".to_owned(),
            sessions: 2,
            sent: Sent::default(),
        }];
        let mut d = Drafting::default();
        d.apply(
            r#"{"event":"drafted","group":0,"title":"T","rule":"R","scope":"machine"}"#,
            &groups,
        );
        d.apply(r#"{"event":"verdict","group":0,"lesson":"01A","confirmed":false,"reason":"too narrow"}"#, &groups);
        assert_eq!(d.drafts[0].quote.as_deref(), Some("q"));
        assert_eq!(d.drafts[0].verdict.as_ref().unwrap().reason, "too narrow");
        d.apply(
            r#"{"event":"failed","stage":"draft","group":null,"error":"timed out"}"#,
            &groups,
        );
        assert!(d.ended());
        assert_eq!(d.failed.as_deref(), Some("timed out"));
        d.retry();
        assert!(!d.ended());
        d.apply(
            r#"{"event":"drafted","group":0,"title":"U","rule":"S","scope":null}"#,
            &groups,
        );
        d.apply(
            r#"{"event":"verdict","group":0,"lesson":"01B","confirmed":true,"reason":"ok"}"#,
            &groups,
        );
        assert_eq!(d.drafts.len(), 2);
        assert!(!d.drafts[0].verdict.as_ref().unwrap().confirmed);
        assert!(d.drafts[1].verdict.as_ref().unwrap().confirmed);
        d.apply(r#"{"event":"end","confirmed":1,"rejected":0,"no_rule":0,"waiting":0,"calls":2,"failed":false,"stopped":true}"#, &groups);
        assert!(d.end.as_ref().unwrap().stopped);
    }

    #[test]
    fn the_queue_plan_and_delivery_lines_parse() {
        let q = queue(r#"{"event":"queue","waiting":[{"id":"R1","title":"T","rule":"R","sessions":2,"reviewer":"ok","evidence":[{"quote":"q","at":"2026-12-08T10:00:00Z","profile":"work","project":null}]}]}"#).unwrap();
        assert_eq!(q[0].evidence[0].place.as_deref(), Some("work"));
        let p = plan(r#"{"event":"plan","agents":[{"agent":"claude-code","default":true,"sessions":3,"removes":["/x"],"files":[{"change":"write","file":"/a","profile":null}]}]}"#).unwrap();
        assert!(p[0].default && p[0].name == "Claude Code" && p[0].removes == ["/x"]);
        let d = delivered(r#"{"event":"delivered","chosen":["codex"],"declined":[],"removed":["/r"],"replaced":["/p"],"unchanged":[],"written":["/w"]}"#).unwrap();
        assert_eq!(
            (d.chosen, d.written, d.removed),
            (
                vec!["Codex".to_owned()],
                vec!["/w".to_owned(), "/p".to_owned()],
                vec!["/r".to_owned()]
            )
        );
        assert_eq!(
            preview(r#"{"event":"preview","rules":[],"text":"x\n"}"#).as_deref(),
            Some("x\n")
        );
    }

    #[test]
    fn already_in_names_each_file_once_and_reads_missing_or_odd_as_empty() {
        let q = queue(r#"{"event":"queue","waiting":[
            {"id":"A","already_in":[{"file":"CLAUDE.md","line":7},{"file":"CLAUDE.md","line":9}]},
            {"id":"B","already_in":[{"file":"CLAUDE.md","line":7},{"file":"rules/x.mdc","line":1},{"file":"AGENTS.md","line":2}]},
            {"id":"C"},
            {"id":"D","already_in":"CLAUDE.md"},
            {"id":"E","already_in":[{"line":3},7,{"file":null}]}
        ]}"#)
        .unwrap();
        assert_eq!(q[0].already_in_files().as_deref(), Some("CLAUDE.md"));
        assert_eq!(
            q[1].already_in_files().as_deref(),
            Some("CLAUDE.md, x.mdc and AGENTS.md")
        );
        for empty in &q[2..] {
            assert_eq!(empty.already_in_files(), None);
            assert!(empty.already_in.is_empty());
        }
    }

    #[test]
    fn the_estimate_names_the_command_and_how_many_calls() {
        let e = Estimate::parse(r#"{"event":"estimate","calls":4,"command":["claude","-p","--no-session-persistence"],"groups":[],"model":{"found":true,"looked_for":["claude"]},"unmatched":0}"#).unwrap();
        assert_eq!(
            (e.calls, e.command.as_str(), e.model_found),
            (4, "claude -p", true)
        );
        assert!(Estimate::parse("{\"event\":\"end\",\"calls\":4}").is_none());
    }

    #[test]
    fn the_estimate_carries_both_commands_and_what_each_group_sends() {
        let e = Estimate::parse(r#"{"event":"estimate","calls":2,"command":["claude","-p"],"commands":{"draft":["claude","-p","--x"],"review":["other","--y"]},"groups":[{"id":0,"quote":"q","sessions":3,"evidence":{"n":1,"evidence":[{"action":"agent: ran npm","quote":"use pnpm","profile":"work","project":null}],"notes":[{"path":"~/CLAUDE.md","headings":["Tooling"]}],"reverses":"old rule"}}],"model":{"found":true,"looked_for":["claude"]}}"#).unwrap();
        assert_eq!(e.commands.draft, ["claude", "-p", "--x"]);
        assert_eq!(e.commands.review, ["other", "--y"]);
        assert_eq!(e.command, "claude -p");
        let sent = &e.groups[0].sent;
        assert_eq!(sent.turns[0].action, "ran npm");
        assert_eq!(sent.turns[0].quote, "use pnpm");
        assert_eq!(sent.turns[0].profile.as_deref(), Some("work"));
        assert_eq!(sent.turns[0].project, None);
        assert_eq!(sent.notes[0].headings, ["Tooling"]);
        assert_eq!(sent.reverses.as_deref(), Some("old rule"));
    }

    #[test]
    fn an_estimate_without_the_new_fields_still_parses_with_them_empty() {
        let e = Estimate::parse(r#"{"event":"estimate","calls":2,"command":["claude","-p"],"groups":[{"id":0,"quote":"q","sessions":3}],"model":{"found":true,"looked_for":[]}}"#).unwrap();
        assert_eq!(e.commands.draft, ["claude", "-p"]);
        assert!(e.commands.review.is_empty());
        assert!(e.groups[0].sent.is_empty());
    }

    #[test]
    fn the_removed_line_counts_each_kind_with_its_own_noun() {
        let mut r = Reading::default();
        assert_eq!(r.removed_line(), None);
        r.apply(r#"{"event":"count","files_done":1,"files_total":2,"sessions":1,"corrections":0,"removed":{"email":1,"provider":3,"kv":0}}"#);
        assert_eq!(
            r.removed_line().as_deref(),
            Some("Removed before indexing: 3 API keys, 1 email.")
        );
        r.apply(r#"{"event":"count","files_done":2,"files_total":2,"sessions":2,"corrections":0}"#);
        assert_eq!(r.removed_line(), None);
    }

    #[test]
    fn a_count_carries_the_repositories_when_the_engine_sends_them() {
        let mut r = Reading::default();
        assert_eq!(r.repositories, None);
        r.apply(r#"{"event":"count","files_done":1,"files_total":2,"sessions":1,"corrections":0}"#);
        assert_eq!(r.repositories, None);
        r.apply(r#"{"event":"count","files_done":1,"files_total":2,"sessions":1,"corrections":0,"repositories":4}"#);
        assert_eq!(r.repositories, Some(4));
        r.apply(r#"{"event":"count","files_done":2,"files_total":2,"sessions":2,"corrections":0,"repositories":0}"#);
        assert_eq!(r.repositories, Some(0));
    }

    #[test]
    fn a_status_carries_the_sessions_the_hooks_were_seen_in() {
        let line = r#"{"event":"status","state":"done","hooks_seen":[{"agent":"claude-code","profile":"default","at":"2026-12-14T10:00:00Z","rules":2},{"agent":"codex","profile":"codex","at":"2026-12-14T11:30:00Z","rules":1},{"agent":"codex","profile":"x","at":"not a time","rules":9}]}"#;
        let seen = hooks_seen(line).unwrap();
        assert_eq!(seen.len(), 2);
        assert_eq!(latest_seen(&seen).unwrap().agent, "codex");
        assert_eq!(latest_seen(&seen).unwrap().rules, 1);
        assert_eq!(
            hooks_seen(r#"{"event":"status","state":"done"}"#),
            Some(Vec::new())
        );
        assert_eq!(hooks_seen(r#"{"event":"end"}"#), None);
        assert_eq!(latest_seen(&[]), None);
    }

    #[test]
    fn the_waiting_line_names_one_or_two_agents_and_otherwise_none() {
        let of = |names: &[&str]| {
            waiting_for_session(&names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>())
        };
        assert_eq!(
            of(&["Claude Code"]),
            "Open a new Claude Code session to see it work."
        );
        assert_eq!(
            of(&["Claude Code", "Codex"]),
            "Open a new Claude Code or Codex session to see it work."
        );
        assert_eq!(
            of(&["Claude Code", "Claude Code"]),
            "Open a new Claude Code session to see it work."
        );
        let many = "Open a new session in one of your agents to see it work.";
        assert_eq!(of(&["Claude Code", "Codex", "Cursor"]), many);
        assert_eq!(of(&[]), many);
    }

    #[test]
    fn the_seen_line_counts_the_rules_and_the_time_is_relative() {
        assert_eq!(
            session_started(2),
            "A new session started with your 2 rules."
        );
        assert_eq!(
            session_started(1),
            "A new session started with your 1 rule."
        );
        assert_eq!(session_started(0), "A new session started.");
        let now = OffsetDateTime::parse("2026-12-14T12:00:00Z", &Rfc3339).unwrap();
        let ago_of = |secs: i64| ago(now, now - time::Duration::seconds(secs));
        assert_eq!(ago_of(-30), "just now");
        assert_eq!(ago_of(0), "just now");
        assert_eq!(ago_of(59), "just now");
        assert_eq!(ago_of(60), "1 minute ago");
        assert_eq!(ago_of(7 * 60 + 5), "7 minutes ago");
        assert_eq!(ago_of(3600), "1 hour ago");
        assert_eq!(ago_of(5 * 3600), "5 hours ago");
        assert_eq!(ago_of(86_400 * 2), "2 days ago");
    }

    #[test]
    fn numbers_group_with_a_narrow_space_and_words_agree_with_their_count() {
        assert_eq!(number(1240), "1\u{202f}240");
        assert_eq!(number(212), "212");
        assert_eq!(plural(1, "agent", "agents"), "1 agent");
        assert_eq!(plural(3, "agent", "agents"), "3 agents");
        assert_eq!(list(&["a".into(), "b".into(), "c".into()]), "a, b, and c");
    }

    #[test]
    fn a_preview_of_rules_carries_its_bytes_and_the_cap_and_a_plain_one_does_not() {
        let line = r#"{"event":"preview","budget":2000,"bytes":94,"rules":["01A"],"text":"rules:\n- x\n"}"#;
        assert_eq!(
            sized(line),
            Some(Sized {
                text: "rules:\n- x\n".to_owned(),
                bytes: 94,
                budget: 2000
            })
        );
        assert_eq!(sized(r#"{"event":"preview","rules":[],"text":"x"}"#), None);
        assert_eq!(sized(r#"{"event":"error","message":"no rule"}"#), None);
        assert_eq!(sized("not json"), None);
    }

    #[test]
    fn a_hook_files_entries_are_counted_from_its_json_text_and_none_is_zero() {
        let two =
            r#"{"hooks":{"SessionStart":[{"hooks":[]}],"SessionEnd":[{"hooks":[]},{"hooks":[]}]}}"#;
        assert_eq!(entry_count(Some(two)), 3);
        assert_eq!(entry_count(Some("{}")), 0);
        assert_eq!(entry_count(Some("not json")), 0);
        assert_eq!(entry_count(None), 0);
    }

    #[test]
    fn a_plan_reads_each_files_lines_and_removes_and_null_is_none() {
        let line = r#"{"event":"plan","agents":[{"agent":"claude-code","default":true,"sessions":6,"removes":[],"files":[
            {"change":"replace","file":"/a/settings.json","profile":"work","lines":"{\"hooks\":{\"SessionStart\":[{}]}}","removes":"{\"hooks\":{\"SessionStart\":[{},{}]}}"},
            {"change":"unchanged","file":"/b/settings.json","profile":null,"lines":null,"removes":null}]}]}"#;
        let agents = plan(line).unwrap();
        let files = &agents[0].files;
        assert_eq!((files[0].added(), files[0].taken()), (1, 2));
        assert_eq!(files[1].lines, None);
        assert_eq!(files[1].removes, None);
        assert_eq!((files[1].added(), files[1].taken()), (0, 0));
        assert_eq!(agents[0].entries(), 3);
    }
}
