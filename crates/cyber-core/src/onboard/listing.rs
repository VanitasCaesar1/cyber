use std::path::{Path, PathBuf};

use serde::Serialize;
use time::OffsetDateTime;

use crate::config::Config;
use crate::detect::{self, Detected, Dir};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Agent {
    pub tool: &'static str,
    pub sessions: u64,
    pub bytes: u64,
    #[serde(with = "time::serde::rfc3339::option")]
    pub newest: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub oldest: Option<OffsetDateTime>,
    pub dirs: Vec<Dir>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Listing {
    pub agents: Vec<Agent>,
    pub sessions: u64,
    pub bytes: u64,
    pub looked_in: Vec<String>,
    #[serde(skip)]
    pub(crate) detected: Detected,
}

impl Listing {
    pub fn dirs(&self) -> impl Iterator<Item = &Dir> {
        self.agents.iter().flat_map(|a| a.dirs.iter())
    }

    pub fn all(&self) -> Vec<PathBuf> {
        self.dirs().map(|d| d.path.clone()).collect()
    }

    pub fn sessions_in(&self, included: &[PathBuf]) -> u64 {
        self.dirs()
            .filter(|d| included.contains(&d.path))
            .map(|d| d.files)
            .sum()
    }

    pub fn span(&self) -> Option<(OffsetDateTime, OffsetDateTime)> {
        let oldest = self.agents.iter().filter_map(|a| a.oldest).min()?;
        let newest = self.agents.iter().filter_map(|a| a.newest).max()?;
        Some((oldest, newest))
    }

    pub(crate) fn readable(&self) -> impl Iterator<Item = &Dir> {
        self.detected.dirs().filter(|d| !d.excluded && d.files > 0)
    }
}

pub fn detect(cfg: &Config, user_home: Option<&Path>) -> Listing {
    let mut detected = detect::detect(&cfg.transcript_roots, &cfg.home, user_home);
    detected.mark_excluded(&cfg.exclude_roots);
    let looked_in = detected.roots.iter().map(|r| r.pattern.clone()).collect();
    let mut agents: Vec<Agent> = Vec::new();
    for dir in detected.dirs().filter(|d| !d.excluded && d.files > 0) {
        let at = match agents.iter().position(|a| a.tool == dir.tool) {
            Some(at) => at,
            None => {
                agents.push(Agent {
                    tool: dir.tool,
                    sessions: 0,
                    bytes: 0,
                    newest: None,
                    oldest: None,
                    dirs: Vec::new(),
                });
                agents.len() - 1
            }
        };
        let agent = &mut agents[at];
        agent.sessions += dir.files;
        agent.bytes += dir.bytes;
        agent.newest = agent.newest.max(dir.newest);
        agent.oldest = match (agent.oldest, dir.oldest) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        agent.dirs.push(dir.clone());
    }
    let sessions = agents.iter().map(|a| a.sessions).sum();
    let bytes = agents.iter().map(|a| a.bytes).sum();
    Listing {
        agents,
        sessions,
        bytes,
        looked_in,
        detected,
    }
}
