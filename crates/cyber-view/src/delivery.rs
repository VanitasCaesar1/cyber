use std::path::{Path, PathBuf};

use cyber_core::config::Config;
use cyber_core::coverage::{self, Measure};
use cyber_core::hook_log::{self, HookRun};
use cyber_core::hooks::{self, AgentDirs, KeptCopy, RowAgent, RowNote, RowState};
use cyber_core::index::Index;
use cyber_core::rollup::{Found, Rollup};
use serde::Serialize;
use time::{Duration, OffsetDateTime};

pub const WINDOW_DAYS: i64 = 14;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Delivery {
    pub rows: Vec<Row>,
    pub copies: Vec<KeptCopy>,
    pub fallback: Vec<Gap>,
    pub measured: Option<Measured>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Measured {
    pub rate: Rate,
    pub gaps: Vec<Gap>,
    pub misses: Vec<coverage::Miss>,
    pub days: Vec<coverage::Day>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Rate {
    NotOpen,
    NotMeasured,
    Measuring(usize),
    Share { covered: usize, eligible: usize },
}

impl Rate {
    fn of(cov: &coverage::Coverage) -> Rate {
        match cov.window_start {
            None => Rate::NotOpen,
            Some(_) if !cov.measured() => Rate::Measuring(cov.eligible),
            Some(_) => Rate::Share {
                covered: cov.covered,
                eligible: cov.eligible,
            },
        }
    }

    pub fn percent(&self) -> Option<usize> {
        match *self {
            Rate::Share { covered, eligible } => coverage::Rate::of(eligible, covered).percent(),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Row {
    pub agent: RowAgent,
    pub profile: Option<String>,
    pub dir: Option<PathBuf>,
    pub file: Option<PathBuf>,
    pub state: Option<RowState>,
    pub notes: Vec<RowNote>,
    pub reader_dir: Option<PathBuf>,
    pub eligible: Option<usize>,
    pub missed: Option<usize>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_covered: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Gap {
    pub row: String,
    pub sentence: String,
    pub menu: String,
    pub fix: String,
    pub command: Option<Vec<String>>,
}

impl From<hooks::HookGap> for Gap {
    fn from(g: hooks::HookGap) -> Gap {
        Gap {
            row: g.row,
            sentence: g.sentence,
            menu: g.menu,
            fix: g.fix,
            command: g.command,
        }
    }
}

impl From<&coverage::Open> for Gap {
    fn from(o: &coverage::Open) -> Gap {
        Gap {
            row: o.row.clone(),
            sentence: o.sentence.clone(),
            menu: o.menu.clone(),
            fix: o.fix.clone(),
            command: o.command.clone(),
        }
    }
}

impl Delivery {
    pub fn gaps(&self) -> Vec<Gap> {
        match &self.measured {
            Some(m) => m.gaps.clone(),
            None => self.fallback.clone(),
        }
    }

    pub fn rate(&self) -> Rate {
        self.measured.as_ref().map_or(Rate::NotMeasured, |m| m.rate)
    }
}

pub fn load_rows(home: &Path, dirs: &AgentDirs, cfg: &Config, now: OffsetDateTime) -> Delivery {
    let status = hooks::status_all(home, dirs, cfg);
    let installed = hooks::read_installed(home);
    let index = Index::open(home, false).ok();
    of_status(
        status,
        &installed,
        Vec::new(),
        index.as_ref(),
        dirs,
        cfg,
        now,
    )
}

pub fn load(
    home: &Path,
    dirs: &AgentDirs,
    cfg: &Config,
    cli_bin: &Path,
    now: OffsetDateTime,
) -> Delivery {
    let status = hooks::status_all(home, dirs, cfg);
    let installed = hooks::read_installed(home);
    let rollup = Rollup::open(home).ok().flatten();
    let index = Index::open(home, false).ok();
    let copies = hooks::project_copies(
        home,
        dirs,
        cfg,
        rollup.as_ref(),
        index.as_ref(),
        &status,
        cli_bin,
    );
    of_status(
        status,
        &installed,
        copies.listed(),
        index.as_ref(),
        dirs,
        cfg,
        now,
    )
}

fn of_status(
    status: Vec<hooks::StatusRow>,
    installed: &hooks::HookRecord,
    copies: Vec<KeptCopy>,
    index: Option<&Index>,
    dirs: &AgentDirs,
    cfg: &Config,
    now: OffsetDateTime,
) -> Delivery {
    let fallback = hooks::fallback_gaps(&status, cfg, dirs)
        .into_iter()
        .map(Gap::from)
        .collect();
    let window = Duration::days(WINDOW_DAYS);
    match coverage::measure_with(cfg, index, dirs, &status, installed, window, now) {
        Measure::Measured(cov) => Delivery {
            rows: cov.rows.iter().map(|r| Row::of_report(r, dirs)).collect(),
            copies,
            fallback,
            measured: Some(Measured {
                rate: Rate::of(&cov),
                gaps: cov.open.iter().map(Gap::from).collect(),
                misses: cov.misses,
                days: cov.days,
            }),
        },
        Measure::NotMeasured { .. } => Delivery {
            rows: status.iter().map(|r| Row::of_status(r, dirs)).collect(),
            copies,
            fallback,
            measured: None,
        },
    }
}

impl Row {
    fn of_status(r: &hooks::StatusRow, dirs: &AgentDirs) -> Row {
        Row {
            reader_dir: hooks::transcript_folder(r.agent, hooks::found_dir(r), dirs),
            agent: r.agent,
            profile: r.profile.clone(),
            dir: r.dir.clone(),
            file: r.file.clone(),
            state: Some(r.state),
            notes: r.notes.clone(),
            eligible: None,
            missed: None,
            last_covered: None,
        }
    }

    fn of_report(r: &coverage::Row, dirs: &AgentDirs) -> Row {
        Row {
            reader_dir: hooks::transcript_folder(r.agent, r.found_dir(), dirs),
            agent: r.agent,
            profile: r.profile.clone(),
            dir: r.dir.clone(),
            file: r.file.clone(),
            state: r.state,
            notes: r.notes.clone().unwrap_or_default(),
            eligible: r.eligible,
            missed: r
                .eligible
                .zip(r.covered)
                .map(|(eligible, covered)| eligible.saturating_sub(covered)),
            last_covered: r.last_covered,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StartLine {
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    pub source: Option<String>,
    pub outcome: hook_log::Outcome,
    pub why: Option<hook_log::Why>,
    pub rules: usize,
    pub notes: usize,
    pub ms: u64,
}

impl From<&HookRun> for StartLine {
    fn from(l: &HookRun) -> StartLine {
        StartLine {
            at: l.at,
            source: l.source.clone(),
            outcome: l.outcome.clone(),
            why: l.why.clone(),
            rules: l.rules.len(),
            notes: l.notes.len(),
            ms: l.ms,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionDelivery {
    pub lines: Vec<StartLine>,
    pub reason: Option<coverage::Reason>,
    pub fix: Option<(String, Option<Vec<String>>)>,
}

pub fn of_session(
    home: &Path,
    dirs: &AgentDirs,
    cfg: &Config,
    id: &str,
    now: OffsetDateTime,
) -> Option<SessionDelivery> {
    let Ok(Found::Ready(rollup)) = Rollup::find_read_only(home) else {
        return None;
    };
    let index = Index::open(home, false).ok()?;
    let status = hooks::status_all(home, dirs, cfg);
    let installed = hooks::read_installed(home);
    let window = Duration::days(WINDOW_DAYS);
    let ctx = coverage::context(
        &rollup, &index, home, dirs, &status, &installed, cfg, window, now,
    );
    let session = ctx.sessions.iter().find(|s| s.id == id)?;
    if session.parent.is_some() {
        return None;
    }
    let done = coverage::classify(&ctx, session);
    let lines = done.lines.iter().map(StartLine::from).collect();
    let (reason, fix) = match done.outcome {
        coverage::Outcome::BeforeWindow => return None,
        coverage::Outcome::Miss(miss) => {
            let fix = ctx
                .row_of(session)
                .map(|row| miss.reason.fix(&ctx, row, miss.why.as_deref()));
            (Some(miss.reason), fix)
        }
        _ => (None, None),
    };
    Some(SessionDelivery { lines, reason, fix })
}
