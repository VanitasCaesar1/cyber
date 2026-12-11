use time::{Duration, OffsetDateTime};

use super::{report, Coverage};
use crate::config::Config;
use crate::hooks::{self, AgentDirs};
use crate::index::Index;
use crate::rollup::{Found, Rollup};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Absent {
    Missing,
    OtherFormat,
}

impl Absent {
    pub fn text(self) -> &'static str {
        match self {
            Absent::Missing => "not measured yet (run cyber ingest)",
            Absent::OtherFormat => {
                "not measured yet (the rollup is from another version; run cyber ingest)"
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Measure {
    Measured(Coverage),
    NotMeasured { why: Absent, coverage: Coverage },
}

pub fn measure(
    cfg: &Config,
    index: Option<&Index>,
    dirs: &AgentDirs,
    window: Duration,
    now: OffsetDateTime,
) -> Measure {
    let rows = hooks::status_all(&cfg.home, dirs, cfg);
    let installed = hooks::read_installed(&cfg.home);
    measure_with(cfg, index, dirs, &rows, &installed, window, now)
}

pub fn measure_with(
    cfg: &Config,
    index: Option<&Index>,
    dirs: &AgentDirs,
    rows: &[hooks::StatusRow],
    installed: &hooks::HookRecord,
    window: Duration,
    now: OffsetDateTime,
) -> Measure {
    let why = match (Rollup::find_read_only(&cfg.home), index) {
        (Ok(Found::Ready(rollup)), Some(index)) => {
            let mut cov = report(
                &rollup, index, &cfg.home, dirs, rows, installed, cfg, window, now,
            );
            cov.chips_ask_only = chips_ask_only(cfg, rows);
            return Measure::Measured(cov);
        }
        (Ok(Found::OtherFormat), _) => Absent::OtherFormat,
        _ => Absent::Missing,
    };
    let gaps = hooks::fallback_gaps(rows, cfg, dirs);
    let mut coverage = Coverage::unmeasured(window, rows, &gaps);
    coverage.chips_ask_only = chips_ask_only(cfg, rows);
    Measure::NotMeasured { why, coverage }
}

fn chips_ask_only(cfg: &Config, rows: &[hooks::StatusRow]) -> Vec<String> {
    if !crate::chips::on(&cfg.home) {
        return Vec::new();
    }
    let mut names: Vec<String> = rows
        .iter()
        .filter(|r| r.agent == hooks::RowAgent::ClaudeCode)
        .filter(|r| {
            matches!(
                r.state,
                hooks::RowState::RulesOnly | hooks::RowState::Plugin
            )
        })
        .filter_map(|r| r.profile.clone())
        .collect();
    names.sort();
    names.dedup();
    names
}
