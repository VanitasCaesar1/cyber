use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context as _, Result};
use cyber_core::config::{self, InitOptions};
use time::{Duration, OffsetDateTime};

#[derive(clap::Args)]
pub struct Args {
    #[arg(
        help = "The workspace; the current directory when it holds .cyber/ or the notes flags are given"
    )]
    #[arg(long)]
    workspace: Option<PathBuf>,
    #[arg(help = "The notes directory, relative to the workspace (needed to create .cyber/)")]
    #[arg(long)]
    notes_dir: Option<String>,
    #[arg(help = "The entry note, relative to the workspace (needed to create .cyber/)")]
    #[arg(long)]
    entry_note: Option<String>,
    #[arg(help = "Another folder of transcripts to read, absolute or under ~/ (repeatable)")]
    #[arg(long = "add-root", value_name = "PATH")]
    add_roots: Vec<String>,
    #[arg(
        help = "Re-create the files init writes under .cyber/ for this workspace; config.toml keeps its other keys and the other workspaces"
    )]
    #[arg(long)]
    force: bool,
}

pub fn run(args: Args) -> Result<ExitCode> {
    let before = config::Config::load().ok();
    let was_history_only = before
        .as_ref()
        .is_some_and(|c| c.workspace_entries().is_empty());
    let had_format = config::home().join("format.json").exists();
    let names = args.notes_dir.clone().zip(args.entry_note.clone());
    let report = config::init(InitOptions {
        workspace: args.workspace,
        notes_dir: args.notes_dir,
        entry_note: args.entry_note,
        add_roots: args.add_roots,
        force: args.force,
    })?;
    for path in &report.written {
        println!("wrote {}", path.display());
    }
    for path in &report.updated {
        println!("updated {}", path.display());
    }
    for path in &report.kept {
        println!("kept {}", path.display());
    }
    super::write_bin_path();
    announce_added(before.as_ref(), report.workspace.as_deref(), had_format);
    if report.workspace.is_some()
        && names.is_none()
        && report.written.is_empty()
        && report.updated.is_empty()
    {
        println!("the ignore rules and the merge attribute for notes are in place");
    }
    if let (Some(root), Some((notes_dir, entry_note))) = (&report.workspace, &names) {
        starter(root, notes_dir, entry_note)?;
        if was_history_only {
            records_hint(root);
        }
    }
    if report.workspace.is_none() {
        println!("no notes folder yet: cyber will read your agents' history; add one later with cyber init --workspace <dir> --notes-dir <dir> --entry-note <note>");
    }
    Ok(ExitCode::SUCCESS)
}

fn announce_added(before: Option<&config::Config>, root: Option<&Path>, had_format: bool) {
    let (Some(before), Some(root)) = (before, root) else {
        return;
    };
    let Ok(after) = config::Config::load() else {
        return;
    };
    let listed = |c: &config::Config| {
        c.workspaces
            .iter()
            .any(|e| fs::canonicalize(&e.path).is_ok_and(|p| p == root))
    };
    if listed(before) || after.workspaces.len() < 2 {
        return;
    }
    if !had_format && config::home().join("format.json").exists() {
        println!(
            "wrote {} (format 2: a hook or app of an older cyber stops with engine-too-old instead of giving one workspace's notes to another's sessions)",
            config::home().join("format.json").display()
        );
    }
    println!(
        "added {} to config.toml; this home has {} workspaces now:",
        super::visible(&root.display().to_string()),
        after.workspaces.len()
    );
    for entry in &after.workspaces {
        println!("  {}", super::visible(&entry.path.display().to_string()));
    }
}

fn starter(root: &Path, notes_dir: &str, entry_note: &str) -> Result<()> {
    let dir = root.join(notes_dir);
    if !dir.is_dir() {
        fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;
        println!("created {}/ (it did not exist)", dir.display());
    }
    let entry = root.join(entry_note);
    if !entry.exists() {
        if let Some(parent) = entry.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("cannot create {}", parent.display()))?;
        }
        fs::write(&entry, starter_note(OffsetDateTime::now_utc()))
            .with_context(|| format!("cannot write {}", entry.display()))?;
        println!(
            "wrote {} (a starter entry note: edit it to say what agents should read first)",
            entry.display()
        );
    }
    Ok(())
}

fn starter_note(now: OffsetDateTime) -> String {
    let today = now.date();
    let review = (now + Duration::days(90)).date();
    format!(
        "---\ntype: policy\nstatus: current\nupdated: {today}\nreview_after: {review}\n---\n\
         # Start here\n\n\
         The entry note: every new agent session in this workspace reads the part above the first \
         `##` heading first. Say what the project is and which notes matter most.\n\n\
         ## Reading order\n\n\
         List the notes an agent should read first, each as a double-bracket link to its name.\n"
    )
}

fn records_hint(_root: &Path) {
    let Ok(config) = config::Config::load() else {
        return;
    };
    let Ok(index) = cyber_core::index::Index::open(&config.home, false) else {
        return;
    };
    let n = index.sessions_with_turns_count().unwrap_or(0);
    if n > 0 {
        println!(
            "{n} sessions are indexed (sub-agents included): run cyber ingest --full to give the ones that belong to this workspace a session record (it refuses when that would drop sessions whose transcripts agents deleted, so on an old index these records cost that history)"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_starter_note_has_the_frontmatter_the_linter_wants() {
        let note = starter_note(time::macros::datetime!(2026-11-11 10:00 UTC));
        assert!(note.starts_with("---\ntype: policy\nstatus: current\nupdated: 2026-11-11\nreview_after: 2027-02-09\n---\n# Start here\n"));
    }
}
