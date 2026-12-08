//! Where hippo's hooks are and what they leave open
//! (`docs/designs/coverage.md`, item 24): one load of the engine's own
//! `hooks::status_all` and `hooks::project_copies`, which `brief` reads its
//! reach from and the CLI's `hooks status --all --json` prints the same
//! rows of. Read only: it opens the rollup and the index without writing
//! and never touches an agent's file.

use std::path::{Path, PathBuf};

use hippo_core::config::Config;
use hippo_core::hooks::{self, AgentDirs, KeptCopy, RowAgent, RowNote, RowState};
use hippo_core::index::Index;
use hippo_core::rollup::Rollup;
use serde::Serialize;
use time::OffsetDateTime;

/// What `load` reads: the rows, the project copies, and the gaps that need
/// no session.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Delivery {
    /// `hooks::status_all`'s rows, Cursor's included.
    pub rows: Vec<Row>,
    /// The project copies with their `why`, and the removable ones
    /// (`removable: true`, `why` `None`, or `other-binary` when one names
    /// another binary).
    pub copies: Vec<KeptCopy>,
    /// `hooks::fallback_gaps` on `rows`.
    pub fallback: Vec<Gap>,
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
    pub state: RowState,
    pub notes: Vec<RowNote>,
    /// The transcript folder whose read switch the row carries:
    /// `<profile folder>/projects` for Claude Code, `<dir>/sessions` for
    /// Codex, and the adapter's default root for the others.
    pub reader_dir: Option<PathBuf>,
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
    /// The hippo arguments that fix it, without the leading `hippo`.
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

impl Delivery {
    /// The hook gaps. Only the gaps that need no session exist yet, so this
    /// is `fallback`; it keeps no logic of its own, so the coverage report's
    /// gaps can take its place.
    pub fn gaps(&self) -> Vec<Gap> {
        self.fallback.clone()
    }
}

/// Reads the rows and the gaps for the agents' folders in `dirs`, without
/// the project copies: for a caller that reads no copy, such as `brief`'s
/// reach. Writes nothing.
pub fn load_rows(home: &Path, dirs: &AgentDirs, cfg: &Config) -> Delivery {
    let status = hooks::status_all(home, dirs, cfg);
    of_rows(status, Vec::new(), dirs, cfg)
}

/// Reads the rows, the project copies and the gaps for the agents' folders
/// in `dirs`. `cli_bin` is the hippo the caller runs, the binary each
/// project copy is compared with (`hooks::chosen_binary`'s path in the
/// CLI): `hippo-view` never asks which binary is running. Blocks while it
/// lists the folders sessions ran in and scans them, up to the copies
/// scan's limit; writes nothing.
///
/// `now` is for the coverage report, which looks back from it; nothing
/// here reads it yet.
pub fn load(
    home: &Path,
    dirs: &AgentDirs,
    cfg: &Config,
    cli_bin: &Path,
    _now: OffsetDateTime,
) -> Delivery {
    let status = hooks::status_all(home, dirs, cfg);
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
    of_rows(status, copies.listed(), dirs, cfg)
}

fn of_rows(
    status: Vec<hooks::StatusRow>,
    copies: Vec<KeptCopy>,
    dirs: &AgentDirs,
    cfg: &Config,
) -> Delivery {
    let fallback = hooks::fallback_gaps(&status, cfg, dirs)
        .into_iter()
        .map(Gap::from)
        .collect();
    let rows = status
        .into_iter()
        .map(|r| Row {
            // As found, so it matches the folder the agent's reader names.
            reader_dir: hooks::transcript_folder(r.agent, hooks::found_dir(&r), dirs),
            agent: r.agent,
            profile: r.profile,
            dir: r.dir,
            file: r.file,
            state: r.state,
            notes: r.notes,
        })
        .collect();
    Delivery {
        rows,
        copies,
        fallback,
    }
}
