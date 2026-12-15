use std::path::{Path, PathBuf};

use serde::Serialize;
use time::OffsetDateTime;

use super::listing::{Agent, Listing};
use super::state::{self, Hooked, Step};
use crate::config::Config;
use crate::error::{Error, Result};
use crate::hooks::{self, AgentDirs, AllOptions, AllReport, RowAgent};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    Write,
    Replace,
    Unchanged,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HookFile {
    pub profile: Option<String>,
    pub file: PathBuf,
    pub change: Change,
    pub lines: Option<String>,
    pub removes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AgentHooks {
    pub agent: RowAgent,
    pub sessions: u64,
    pub default: bool,
    pub files: Vec<HookFile>,
    pub removes: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HookPlan {
    pub agents: Vec<AgentHooks>,
}

impl HookPlan {
    pub fn offers(&self, agent: RowAgent) -> bool {
        self.agents.iter().any(|a| a.agent == agent)
    }

    pub fn default_agent(&self) -> Option<RowAgent> {
        self.agents.iter().find(|a| a.default).map(|a| a.agent)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Delivered {
    pub chosen: Vec<RowAgent>,
    pub declined: Vec<RowAgent>,
    pub written: Vec<PathBuf>,
    pub replaced: Vec<PathBuf>,
    pub unchanged: Vec<PathBuf>,
    pub removed: Vec<PathBuf>,
}

fn row_agent(tool: &str) -> Option<RowAgent> {
    RowAgent::ALL
        .into_iter()
        .find(|a| a.as_str() == tool && !a.file_agents().is_empty())
}

fn offered(listing: &Listing) -> Vec<(RowAgent, &Agent)> {
    let mut found: Vec<(RowAgent, &Agent)> = listing
        .agents
        .iter()
        .filter_map(|a| row_agent(a.tool).map(|r| (r, a)))
        .collect();
    found.sort_by(|(ra, a), (rb, b)| {
        b.sessions
            .cmp(&a.sessions)
            .then_with(|| b.newest.cmp(&a.newest))
            .then_with(|| ra.cmp(rb))
    });
    found
}

fn options(agents: &[RowAgent], dry_run: bool) -> AllOptions {
    AllOptions {
        agents: agents.to_vec(),
        yes: false,
        dry_run,
    }
}

fn dry_run(cfg: &Config, dirs: &AgentDirs, agent: RowAgent) -> Result<AllReport> {
    hooks::install_all(&cfg.home, dirs, cfg, None, None, &options(&[agent], true))
}

fn excluded_file(cfg: &Config, dirs: &AgentDirs, agent: RowAgent, file: &Path) -> bool {
    let dir = match agent {
        RowAgent::ClaudeCode | RowAgent::Codex => file.parent(),
        _ => None,
    };
    hooks::is_excluded(cfg, dirs, agent, dir)
}

fn files_of(
    cfg: &Config,
    dirs: &AgentDirs,
    agent: RowAgent,
    report: &AllReport,
) -> Result<Vec<HookFile>> {
    let mut files: Vec<HookFile> = Vec::new();
    for (list, change) in [
        (&report.written, Change::Write),
        (&report.replaced, Change::Replace),
        (&report.unchanged, Change::Unchanged),
    ] {
        for file in list {
            if excluded_file(cfg, dirs, agent, file) {
                return Err(Error::Refused(format!(
                    "{} is in a profile Detect left out; nothing was written",
                    file.display()
                )));
            }
            let entries = report.entries.iter().find(|e| &e.file == file);
            files.push(HookFile {
                profile: (agent == RowAgent::ClaudeCode)
                    .then(|| file.parent().map(hooks::profile_name))
                    .flatten(),
                file: file.clone(),
                change,
                lines: entries.and_then(|e| e.lines.clone()),
                removes: entries.and_then(|e| e.removes.clone()),
            });
        }
    }
    files.sort_by(|a, b| a.file.cmp(&b.file));
    Ok(files)
}

pub fn hook_plan(cfg: &Config, dirs: &AgentDirs, listing: &Listing) -> Result<HookPlan> {
    let mut agents = Vec::new();
    for (n, (agent, found)) in offered(listing).into_iter().enumerate() {
        let report = dry_run(cfg, dirs, agent)?;
        agents.push(AgentHooks {
            agent,
            sessions: found.sessions,
            default: n == 0,
            files: files_of(cfg, dirs, agent, &report)?,
            removes: report.removed,
        });
    }
    Ok(HookPlan { agents })
}

pub fn deliverable() -> Vec<RowAgent> {
    RowAgent::ALL
        .into_iter()
        .filter(|a| !a.file_agents().is_empty())
        .collect()
}

pub fn deliver(
    cfg: &Config,
    dirs: &AgentDirs,
    listing: &Listing,
    chosen: &[RowAgent],
) -> Result<Delivered> {
    deliver_at(cfg, dirs, listing, chosen, OffsetDateTime::now_utc())
}

fn floored(at: OffsetDateTime) -> OffsetDateTime {
    at.replace_nanosecond(at.nanosecond() / 1_000_000 * 1_000_000)
        .unwrap_or(at)
}

fn hooked_by(
    plan: &HookPlan,
    picked: &[RowAgent],
    before: &[Hooked],
    now: OffsetDateTime,
) -> Vec<Hooked> {
    let mut out: Vec<Hooked> = Vec::new();
    for agent in plan.agents.iter().filter(|a| picked.contains(&a.agent)) {
        for file in &agent.files {
            let profile = file
                .profile
                .clone()
                .unwrap_or_else(|| agent.agent.as_str().to_owned());
            let earlier = before
                .iter()
                .find(|h| h.agent == agent.agent && h.profile == profile)
                .filter(|_| file.change == Change::Unchanged)
                .map(|h| h.at);
            if out
                .iter()
                .any(|h| h.agent == agent.agent && h.profile == profile)
            {
                continue;
            }
            out.push(Hooked {
                agent: agent.agent,
                profile,
                at: earlier.unwrap_or(now),
            });
        }
    }
    out
}

pub(super) fn deliver_at(
    cfg: &Config,
    dirs: &AgentDirs,
    listing: &Listing,
    chosen: &[RowAgent],
    now: OffsetDateTime,
) -> Result<Delivered> {
    if let Some(agent) = chosen.iter().find(|a| a.file_agents().is_empty()) {
        return Err(Error::Refused(format!(
            "onboard does not install hooks for {}; it delivers to {}",
            agent.as_str(),
            deliverable()
                .iter()
                .map(|a| a.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }
    let plan = hook_plan(cfg, dirs, listing)?;
    let mut picked: Vec<RowAgent> = Vec::new();
    for agent in chosen {
        if !plan.offers(*agent) {
            return Err(Error::Refused(format!(
                "{} has no sessions Detect kept, so Deliver does not offer it",
                agent.as_str()
            )));
        }
        if !picked.contains(agent) {
            picked.push(*agent);
        }
    }
    let declined: Vec<RowAgent> = plan
        .agents
        .iter()
        .map(|a| a.agent)
        .filter(|a| !picked.contains(a))
        .collect();
    let mut delivered = Delivered {
        chosen: picked.clone(),
        declined: declined.clone(),
        written: Vec::new(),
        replaced: Vec::new(),
        unchanged: Vec::new(),
        removed: Vec::new(),
    };
    if !picked.is_empty() {
        let report =
            hooks::install_all(&cfg.home, dirs, cfg, None, None, &options(&picked, false))?;
        delivered.written = report.written;
        delivered.replaced = report.replaced;
        delivered.unchanged = report.unchanged;
        delivered.removed = report.removed;
    }
    let hooked = hooked_by(&plan, &picked, &state::hooked(&cfg.home), floored(now));
    state::reach_hooking(&cfg.home, Step::Schedule, &declined, hooked)?;
    Ok(delivered)
}
