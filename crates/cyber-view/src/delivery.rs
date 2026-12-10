//! Where cyber's hooks are and what they leave open
//! (`docs/designs/coverage.md`, item 24): one load of the engine's own
//! `hooks::status_all`, `hooks::project_copies` and `coverage::measure`,
//! which `brief` reads its reach from and the CLI's `hooks status --all
//! --json` and `doctor --coverage --json` print the same rows of. Read
//! only: it opens the rollup and the index without writing and never
//! touches an agent's file.

use std::path::{Path, PathBuf};

use cyber_core::config::Config;
use cyber_core::coverage::{self, Measure};
use cyber_core::hook_log::{self, HookRun};
use cyber_core::hooks::{self, AgentDirs, KeptCopy, RowAgent, RowNote, RowState};
use cyber_core::index::Index;
use cyber_core::rollup::{Found, Rollup};
use serde::Serialize;
use time::{Duration, OffsetDateTime};

/// How many days back the report looks: what `cyber doctor --coverage`
/// reads unless `--days` says otherwise.
pub const WINDOW_DAYS: i64 = 14;

/// What `load` reads: the rows, the project copies, the gaps that need no
/// session and, when there is a rollup to measure from, the coverage report.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Delivery {
    /// With the report read, exactly its rows in its order (the folders
    /// sessions name, the unknown-profile row and the OpenCode and dsh rows
    /// among them); otherwise `hooks::status_all`'s rows. Cursor's are in
    /// either.
    pub rows: Vec<Row>,
    /// The project copies with their `why`, and the removable ones
    /// (`removable: true`, `why` `None`, or `other-binary` when one names
    /// another binary).
    pub copies: Vec<KeptCopy>,
    /// `hooks::fallback_gaps` on `status_all`'s rows.
    pub fallback: Vec<Gap>,
    /// The report over the last [`WINDOW_DAYS`] days; none when it can't be
    /// read: no rollup or index yet, or a rollup of another format.
    pub measured: Option<Measured>,
}

/// What the coverage report gives a screen.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Measured {
    pub rate: Rate,
    /// The report's open gaps, one per row at most.
    pub gaps: Vec<Gap>,
    /// The latest misses the report lists, newest first.
    pub misses: Vec<coverage::Miss>,
    /// Every local day of the window, a day with no session as zeros.
    pub days: Vec<coverage::Day>,
}

/// The share of sessions that got their memory, as a screen draws it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Rate {
    /// The window has not opened (no hook run or install is recorded):
    /// drawn as nothing.
    NotOpen,
    /// The report couldn't be read: no rollup yet, or one of another
    /// format.
    NotMeasured,
    /// Under [`coverage::MEASURED_FROM`] eligible sessions, so far this
    /// many: the share doesn't count yet.
    Measuring(usize),
    Share {
        covered: usize,
        eligible: usize,
    },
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

    /// The share as shown: a whole percent, floored, as the doctor shows
    /// it; only for [`Rate::Share`].
    pub fn percent(&self) -> Option<usize> {
        match *self {
            Rate::Share { covered, eligible } => coverage::Rate::of(eligible, covered).percent(),
            _ => None,
        }
    }
}

/// One profile's or agent's row.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Row {
    pub agent: RowAgent,
    /// A Claude Code profile's name; none for the other agents.
    pub profile: Option<String>,
    /// The canonical folder of the row's file (`StatusRow::dir`), which the
    /// row's key is built from.
    pub dir: Option<PathBuf>,
    pub file: Option<PathBuf>,
    /// None for a row sessions name that no hook state can be read for: the
    /// unknown profile and a Codex row with no folder.
    pub state: Option<RowState>,
    pub notes: Vec<RowNote>,
    /// The transcript folder whose read switch the row carries:
    /// `<profile folder>/projects` for Claude Code, `<dir>/sessions` for
    /// Codex, and the adapter's default root for the others.
    pub reader_dir: Option<PathBuf>,
    /// The sessions of the row in the window that count; none until the
    /// report is read, and for Cursor, which is outside the target.
    pub eligible: Option<usize>,
    /// `eligible` less the covered ones.
    pub missed: Option<usize>,
    /// The last time a hook run covered one of the row's sessions.
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_covered: Option<OffsetDateTime>,
}

/// One open hook gap.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Gap {
    /// The row's key: `<agent>`, `claude-code:<canonical profile folder>`
    /// or `codex:<canonical Codex home>`.
    pub row: String,
    pub sentence: String,
    pub menu: String,
    pub fix: String,
    /// The cyber arguments that fix it, without the leading `cyber`.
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
    /// The hook gaps: the report's when it was read, else `fallback`
    /// (no rollup, or one of another format), which is the report's
    /// session-independent part. It keeps no logic of its own.
    pub fn gaps(&self) -> Vec<Gap> {
        match &self.measured {
            Some(m) => m.gaps.clone(),
            None => self.fallback.clone(),
        }
    }

    /// The rate: [`Rate::NotMeasured`] when the report wasn't read.
    pub fn rate(&self) -> Rate {
        self.measured.as_ref().map_or(Rate::NotMeasured, |m| m.rate)
    }
}

/// Reads the rows and the gaps for the agents' folders in `dirs`, without
/// the project copies: for a caller that reads no copy, such as `brief`'s
/// reach. Writes nothing.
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

/// Reads the rows, the project copies and the gaps for the agents' folders
/// in `dirs`, and the coverage report over the last [`WINDOW_DAYS`] days
/// before `now`. `cli_bin` is the cyber the caller runs, the binary each
/// project copy is compared with (`hooks::chosen_binary`'s path in the
/// CLI): `cyber-view` never asks which binary is running. Blocks while it
/// lists the folders sessions ran in and scans them, up to the copies
/// scan's limit; writes nothing.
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

/// The delivery of `status`'s rows: the report's rows when it can be read
/// (`coverage::measure_with`, the doctor's own path), else `status`'s.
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
    /// A `status_all` row, with no counts: the report wasn't read.
    fn of_status(r: &hooks::StatusRow, dirs: &AgentDirs) -> Row {
        Row {
            // As found, so it matches the folder the agent's reader names.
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

    /// A report row, one to one.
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

/// One start line of a session's hook log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StartLine {
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    pub source: Option<String>,
    pub outcome: hook_log::Outcome,
    pub why: Option<hook_log::Why>,
    /// How many rules it gave.
    pub rules: usize,
    /// How many notes it gave.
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

/// What one session's start came to, for the screen that shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionDelivery {
    /// Its `start` and `rules-only` lines, oldest first.
    pub lines: Vec<StartLine>,
    /// Why it missed; none for a session that was covered, or that no
    /// verdict applies to (every line excluded, an agent outside the
    /// target).
    pub reason: Option<coverage::Reason>,
    /// What to do about the miss, and the cyber arguments that do it
    /// (without the leading `cyber`; none when the fix is a thing to
    /// check). None when `reason` is, and for a miss no row holds (an
    /// automated session's).
    pub fix: Option<(String, Option<Vec<String>>)>,
}

/// One session's lines and verdict, decided by the engine's own
/// `coverage::classify` over the last [`WINDOW_DAYS`] days. `None` for a
/// session the rollup doesn't hold, one that began before the window or
/// before it opened, and a sub-agent's, which no hook starts. Reads
/// everything and writes nothing; for the one session a screen shows.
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
