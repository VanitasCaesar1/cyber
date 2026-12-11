use std::path::{Path, PathBuf};

use cyber_core::config::Workspace;
use cyber_core::dream::History;
use cyber_core::notes::{self, LintFinding, Notes};

use crate::text::visible;

#[derive(Debug, Clone)]
pub struct Brain {
    pub notes: Notes,
    pub rows: Vec<NoteRow>,
    pub findings: Vec<(PathBuf, LintFinding)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteRow {
    pub path: PathBuf,
    pub title: String,
    pub lint: usize,
    pub lint_kinds: Vec<&'static str>,
}

fn workspace_path(ws: &Workspace, key: &Path) -> PathBuf {
    notes::normalise(&ws.notes_dir.join(key))
}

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
