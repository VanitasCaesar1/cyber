//! The Brain panel: the notes' rows, and one note's tab.

use std::path::{Path, PathBuf};

use cyber_core::config::Workspace;
use cyber_core::dream::History;
use cyber_core::notes::{self, LintFinding, Notes};

use crate::text::visible;

/// Every note, scanned, with one row each.
#[derive(Debug, Clone)]
pub struct Brain {
    /// The scan; empty when the notes directory could not be scanned.
    pub notes: Notes,
    /// Sorted by path in byte order.
    pub rows: Vec<NoteRow>,
    /// Every lint finding, with its note's workspace path, in the linter's
    /// order.
    pub findings: Vec<(PathBuf, LintFinding)>,
}

/// One note's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteRow {
    /// Relative to the workspace, as proposals and sessions give notes: the
    /// notes directory joined with the note's path below it, through
    /// [`notes::normalise`], so `./brain` and `brain` give the same paths.
    pub path: PathBuf,
    /// The note's title, through [`visible`].
    pub title: String,
    /// How many lint findings the note has.
    pub lint: usize,
    /// The kind of each finding (`LintFinding::kind`), in the linter's order.
    pub lint_kinds: Vec<&'static str>,
}

fn workspace_path(ws: &Workspace, key: &Path) -> PathBuf {
    notes::normalise(&ws.notes_dir.join(key))
}

/// note's receipts are read in [`view`].
pub fn load(ws: &Workspace, _history: &History) -> Brain {
    let scanned = match Notes::scan(&ws.notes_root()) {
        Ok(notes) => notes,
        Err(_) => {
            return Brain {
                notes: Notes {
                    root: ws.notes_root(),
                    notes: Default::default(),
                },
                rows: Vec::new(),
                findings: Vec::new(),
            }
        }
    };
    let mut kinds: std::collections::HashMap<PathBuf, Vec<&'static str>> =
        std::collections::HashMap::new();
    let findings: Vec<(PathBuf, LintFinding)> = scanned
        .lint()
        .into_iter()
        .map(|f| (workspace_path(ws, f.note()), f))
        .collect();
    for (path, finding) in &findings {
        kinds.entry(path.clone()).or_default().push(finding.kind());
    }
    let mut rows: Vec<NoteRow> = scanned
        .notes
        .iter()
        .map(|(key, note)| {
            let path = workspace_path(ws, key);
            let lint_kinds = kinds.get(&path).cloned().unwrap_or_default();
            NoteRow {
                lint: lint_kinds.len(),
                lint_kinds,
                title: visible(&note.title()),
                path,
            }
        })
        .collect();
    rows.sort_by(|a, b| {
        a.path
            .as_os_str()
            .as_encoded_bytes()
            .cmp(b.path.as_os_str().as_encoded_bytes())
    });
    Brain {
        notes: scanned,
        rows,
        findings,
    }
}
