use std::path::{Path, PathBuf};

use super::set::Set;
use crate::config::Workspace;
use crate::context::{self, Part, PartSelection};
use crate::error::Result;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextRow {
    pub task: String,
    pub expected: Vec<PathBuf>,
    pub listed: Vec<PathBuf>,
    pub found: usize,
    pub omitted: bool,
}

impl ContextRow {
    pub fn new(task: &str, expected: &[PathBuf], listed: Vec<PathBuf>, omitted: bool) -> Self {
        let found = expected.iter().filter(|path| listed.contains(path)).count();
        ContextRow {
            task: task.to_owned(),
            expected: expected.to_vec(),
            listed,
            found,
            omitted,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ContextResult {
    pub rows: Vec<ContextRow>,
}

impl ContextResult {
    pub fn found(&self) -> usize {
        self.rows.iter().map(|row| row.found).sum()
    }

    pub fn expected(&self) -> usize {
        self.rows.iter().map(|row| row.expected.len()).sum()
    }

    pub fn listed(&self) -> usize {
        self.rows.iter().map(|row| row.listed.len()).sum()
    }

    pub fn complete(&self) -> (usize, usize) {
        let asked = self.rows.iter().filter(|row| !row.expected.is_empty());
        let done = asked.clone().filter(|row| row.found == row.expected.len());
        (done.count(), asked.count())
    }

    pub fn quiet(&self) -> (usize, usize) {
        let asked = self.rows.iter().filter(|row| row.expected.is_empty());
        let quiet = asked.clone().filter(|row| row.listed.is_empty());
        (quiet.count(), asked.count())
    }

    pub fn summary(&self) -> String {
        let (complete, with_notes) = self.complete();
        let (quiet, without_notes) = self.quiet();
        format!(
            "context: found {found}/{expected}, precision {found}/{listed}, \
             complete {complete}/{with_notes}, quiet {quiet}/{without_notes}",
            found = self.found(),
            expected = self.expected(),
            listed = self.listed(),
        )
    }
}

pub fn run(ws: &Workspace, set: &Set) -> Result<ContextResult> {
    let mut rows = Vec::new();
    for question in &set.context {
        let compiled = context::compile(
            ws,
            None,
            Some(&question.task),
            None,
            None,
            ws.budget_bytes,
            PartSelection::All,
        )?;
        let omitted = compiled
            .omitted
            .iter()
            .any(|(part, _)| *part == Part::Relevant);
        rows.push(ContextRow::new(
            &question.task,
            &question.expected,
            compiled.relevant,
            omitted,
        ));
    }
    Ok(ContextResult { rows })
}

pub(super) fn stem(path: &Path) -> String {
    path.file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(names: &[&str]) -> Vec<PathBuf> {
        names
            .iter()
            .map(|n| PathBuf::from(format!("notes/{n}.md")))
            .collect()
    }

    fn row(expected: &[&str], listed: &[&str], omitted: bool) -> ContextRow {
        ContextRow::new("task", &paths(expected), paths(listed), omitted)
    }

    #[test]
    fn totals_for_hand_made_rows() {
        let result = ContextResult {
            rows: vec![
                row(&["A"], &["A", "B"], false),
                row(&["A", "B"], &["B", "C", "D"], false),
                row(&[], &["E"], false),
                row(&[], &[], false),
                row(&["F"], &[], true),
            ],
        };
        assert_eq!(result.rows[0].found, 1);
        assert_eq!(result.rows[1].found, 1);
        assert_eq!(
            (result.found(), result.expected(), result.listed()),
            (2, 4, 6)
        );
        assert_eq!(result.complete(), (1, 3));
        assert_eq!(result.quiet(), (1, 2));
        assert_eq!(
            result.summary(),
            "context: found 2/4, precision 2/6, complete 1/3, quiet 1/2"
        );
    }

    #[test]
    fn an_omitted_part_lists_nothing() {
        let row = row(&["A"], &[], true);
        assert!(row.omitted);
        assert_eq!((row.found, row.listed.len()), (0, 0));
    }

    #[test]
    fn stems_drop_the_directory_and_extension() {
        assert_eq!(
            stem(Path::new("notes/Decisions/Use Postgres 17.md")),
            "Use Postgres 17"
        );
    }
}
