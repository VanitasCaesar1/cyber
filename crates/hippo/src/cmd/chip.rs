//! `hippo chip list` and `hippo chip show <name>`: the chips in
//! `$HIPPO_HOME/chips/` (`docs/designs/chips.md`). Read-only. `show` prints
//! what the `hippo_chip` MCP tool returns, and exits 0 on a miss too: the
//! miss line is the answer, and an agent's shell tool would otherwise
//! report a failure instead of reading it.

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use anyhow::Result;
use hippo_core::chips::{self, Listed, Problem, Unreadable};
use serde_json::{json, Value};

#[derive(clap::Subcommand)]
pub enum Command {
    /// One line per chip: its name and first `# ` heading, or what is wrong with it
    List {
        /// Print one JSON array
        #[arg(long)]
        json: bool,
    },
    /// Print a chip under its header, or the line that says why it can't be loaded (exits 0 either way)
    Show {
        /// The chip's name: its file name without `.md`
        name: String,
    },
}

pub fn run(command: Command) -> Result<ExitCode> {
    let home = hippo_core::config::home();
    let mut out = io::stdout().lock();
    match command {
        Command::List { json } => out.write_all(list(&home, json).as_bytes())?,
        Command::Show { name } => out.write_all(show(&home, &name).as_bytes())?,
    }
    out.flush()?;
    Ok(ExitCode::SUCCESS)
}

/// What `hippo chip show <name>` prints and `hippo_chip` returns: the chip
/// under its header, or one line saying why not, ending in a line feed.
pub fn show(home: &Path, name: &str) -> String {
    if !chips::on(home) {
        return off(home);
    }
    let mut text = match chips::read(home, name) {
        Ok(chip) => chip.delivered(),
        Err(miss) => chips::miss_line(name, miss, &chips::deliverable(home)),
    };
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

/// What `hippo chip list` prints.
fn list(home: &Path, json: bool) -> String {
    let Some(listed) = chips::list(home) else {
        return if json { "[]\n".to_owned() } else { off(home) };
    };
    if json {
        let rows: Vec<Value> = listed.iter().map(row_json).collect();
        return format!("{}\n", Value::Array(rows));
    }
    listed.iter().map(row_text).collect()
}

fn off(home: &Path) -> String {
    format!(
        "hippo: chips are off; create {} to turn them on.\n",
        chips::dir(home).display()
    )
}

fn row_text(l: &Listed) -> String {
    let after = match (l.problem, &l.heading) {
        (None, Some(h)) => h.clone(),
        (None, None) => return format!("{}\n", l.name),
        (Some(Problem::OverCap), _) => format!("over cap ({} bytes)", l.bytes),
        (Some(Problem::Unreadable(u)), _) => format!("unreadable ({})", reason(u)),
        (Some(Problem::BadName), _) => "bad name".to_owned(),
    };
    format!("{}\t{after}\n", l.name)
}

fn row_json(l: &Listed) -> Value {
    let problem = l.problem.map(|p| match p {
        Problem::OverCap => "over-cap",
        Problem::Unreadable(_) => "unreadable",
        Problem::BadName => "bad-name",
    });
    json!({ "name": l.name, "heading": l.heading, "bytes": l.bytes, "problem": problem })
}

fn reason(u: Unreadable) -> &'static str {
    match u {
        Unreadable::NotRegular => "not a regular file",
        Unreadable::Empty => "empty",
        Unreadable::NotUtf8 => "not UTF-8 text",
        Unreadable::Failed => "could not be read",
    }
}
