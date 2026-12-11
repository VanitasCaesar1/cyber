use cyber_core::config::Workspace;
use cyber_core::dream::report::{self, ReportRun};
use cyber_core::dream::{Change, History};
use cyber_core::error::Result;
use cyber_core::records::Listed;

use crate::digest::{self, Digest};

#[derive(Debug, Clone, PartialEq)]
pub struct Dreaming {
    pub runs: Vec<Run>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub report: Listed<ReportRun>,
    pub digest: Option<Digest>,
    pub written: Option<std::time::SystemTime>,
    pub changes: Vec<Change>,
}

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
