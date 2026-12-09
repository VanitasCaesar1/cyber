//! What `hippo doctor` and `hippo doctor --coverage` read, by one path so
//! the row and the command can't disagree: the report when there is a
//! rollup and an index to measure from, else the gaps that need no session.

use time::{Duration, OffsetDateTime};

use super::{report, Coverage};
use crate::config::Config;
use crate::hooks::{self, AgentDirs};
use crate::index::Index;
use crate::rollup::{Found, Rollup};

/// Why there is nothing to measure from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Absent {
    /// No rollup or no index (or a rollup that can't be read).
    Missing,
    /// The rollup is of another format.
    OtherFormat,
}

impl Absent {
    /// What to say, as the text form's first line and the row's detail.
    pub fn text(self) -> &'static str {
        match self {
            Absent::Missing => "not measured yet (run hippo ingest)",
            Absent::OtherFormat => {
                "not measured yet (the rollup is from another version; run hippo ingest)"
            }
        }
    }
}

/// The coverage of a home.
#[derive(Debug, Clone, PartialEq)]
pub enum Measure {
    Measured(Coverage),
    /// Nothing to measure from: `coverage` is empty but for the rows
    /// `status_all` gave and the gaps that need no session
    /// ([`hooks::fallback_gaps`]).
    NotMeasured {
        why: Absent,
        coverage: Coverage,
    },
}

/// The report over the last `window` before `now`, or, with no rollup or
/// index, what can be said without one. Opens the rollup read-only and
/// writes nothing.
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

/// [`measure`] over the rows and the installed record the caller already
/// read, so a caller that has them reads them once.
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

/// While chips are on, the Claude Code profiles that run only hippo's
/// plugin or its `--rules-only` hook: a named chip does nothing there, and
/// asking still works.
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
