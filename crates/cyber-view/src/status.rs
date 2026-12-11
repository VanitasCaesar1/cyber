use std::path::Path;

use cyber_core::config::{Config, Workspace};
use cyber_core::context;
use cyber_core::dream::report::{self, ReportStatus};
use cyber_core::error::Error;
use cyber_core::index::Index;
use cyber_core::records::IngestState;
use time::OffsetDateTime;

#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    pub report: Option<ReportStatus>,
    pub warnings: Vec<String>,
    pub last_ingest: Option<OffsetDateTime>,
    pub ingest_stale: bool,
    pub index_format: Option<i64>,
    pub errors: Vec<String>,
}

pub fn load(cfg: &Config, ws: &Workspace, now: OffsetDateTime) -> Status {
    let mut errors = Vec::new();
    let mut fail = |what: &str, e: &dyn std::fmt::Display| {
        let line = format!("{what}: {e}");
        if !errors.contains(&line) {
            errors.push(line);
        }
    };

    let report = match report::newest(ws) {
        Ok(report) => report,
        Err(e) => {
            fail("dreaming report", &e);
            None
        }
    };
    let warnings = match context::warnings(ws, now) {
        Ok(lines) => lines,
        Err(e) => {
            fail("dreaming report", &e);
            Vec::new()
        }
    };

    let state_path = cfg.home.join("ingest-state.json");
    let (last_ingest, ingest_stale) = match IngestState::load(&state_path) {
        Ok(state) => (
            Some(state.last_ingest),
            state.is_stale(cfg.ingest_interval_minutes, now),
        ),
        Err(Error::Io(io)) if io.kind() == std::io::ErrorKind::NotFound => (None, false),
        Err(e) => {
            fail("ingest state", &e);
            (None, false)
        }
    };

    let index_format = index_format(&cfg.home, &mut fail);
    Status {
        report,
        warnings,
        last_ingest,
        ingest_stale,
        index_format,
        errors,
    }
}

pub fn load_history(cfg: &Config, now: OffsetDateTime) -> Status {
    let mut errors = Vec::new();
    let mut fail = |what: &str, e: &dyn std::fmt::Display| errors.push(format!("{what}: {e}"));
    let state_path = cfg.home.join("ingest-state.json");
    let (last_ingest, ingest_stale) = match IngestState::load(&state_path) {
        Ok(state) => (
            Some(state.last_ingest),
            state.is_stale(cfg.ingest_interval_minutes, now),
        ),
        Err(Error::Io(io)) if io.kind() == std::io::ErrorKind::NotFound => (None, false),
        Err(e) => {
            fail("ingest state", &e);
            (None, false)
        }
    };
    let index_format = index_format(&cfg.home, &mut fail);
    Status {
        report: None,
        warnings: Vec::new(),
        last_ingest,
        ingest_stale,
        index_format,
        errors,
    }
}

fn index_format(home: &Path, fail: &mut impl FnMut(&str, &dyn std::fmt::Display)) -> Option<i64> {
    match Index::open(home, false) {
        Ok(index) => Some(index.format()),
        Err(Error::MissingIndex) => None,
        Err(e) => {
            fail("index", &e);
            None
        }
    }
}
