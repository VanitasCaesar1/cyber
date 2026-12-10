//! The reports of dreaming's runs, each with the changes it names.
//!
//! cyber records no run id. A run is a report and the proposals it names.

use cyber_core::config::Workspace;
use cyber_core::dream::report::{self, ReportRun};
use cyber_core::dream::{Change, History};
use cyber_core::error::Result;
use cyber_core::records::Listed;

use crate::digest::{self, Digest};

/// The reports, with the changes each names.
#[derive(Debug, Clone, PartialEq)]
pub struct Dreaming {
    /// One per report, newest first.
    pub runs: Vec<Run>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub report: Listed<ReportRun>,
    /// What the report says the run did; `None` when it cannot be read.
    pub digest: Option<Digest>,
    /// When the report was written, at the end of the run.
    pub written: Option<std::time::SystemTime>,
    /// The changes the report's Proposals list names, in its order.
    pub changes: Vec<Change>,
}

/// Reads the reports and finds `history`'s changes each one names.
pub fn load(ws: &Workspace, history: &History) -> Result<Dreaming> {
    let mut runs = Vec::new();
    for report in report::list(ws)? {
        let mut changes = Vec::new();
        if let Ok(run) = &report.record {
            for id in &run.proposals {
                if let Some(change) = history.changes.iter().find(|c| c.proposal_id == *id) {
                    changes.push(change.clone());
                }
            }
        }
        let digest = std::fs::read_to_string(&report.path)
            .ok()
            .map(|text| digest::parse(&text));
        let written = std::fs::metadata(&report.path)
            .and_then(|m| m.modified())
            .ok();
        runs.push(Run {
            report,
            digest,
            written,
            changes,
        });
    }
    Ok(Dreaming { runs })
}
