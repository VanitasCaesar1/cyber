//! `cyber config show|set|unset|add|remove`: one setting in `config.toml`
//! or the workspace's `cyber.toml` (`cyber_core::settings`). Without `--yes` a change is only printed: the file, the
//! line before and the line after.

use std::process::ExitCode;

use anyhow::Result;
use cyber_core::config;
use cyber_core::settings::{self, Op};

#[derive(clap::Subcommand)]
pub enum Command {
    /// Print the settings cyber reads, and the files they come from
    Show {
        /// Print one JSON object
        #[arg(long)]
        json: bool,
    },
    /// Set a key: ingest_interval_minutes, dream_at, budget_bytes, lessons (on|off), snapshot_keep_days, model_command (a JSON array or words), role.<role> <runner>, fallback.<role> 'a,b', and the security settings guard.fail, guard.timeout_ms, guard_note, team.inbox, min_cyber_version
    Set {
        key: String,
        value: String,
        /// Write the change; without it, only print it
        #[arg(long)]
        yes: bool,
    },
    /// Remove a key's line, so its default applies
    Unset {
        key: String,
        #[arg(long)]
        yes: bool,
    },
    /// Add a value to a list: transcript_roots, exclude_roots, required_notes, passes_off, chip_defaults (profile:<profile>=<chip> or project:<folder>=<chip>)
    Add {
        key: String,
        value: String,
        #[arg(long)]
        yes: bool,
    },
    /// Remove a value from a list
    Remove {
        key: String,
        value: String,
        #[arg(long)]
        yes: bool,
    },
}

pub fn run(command: Command) -> Result<ExitCode> {
    let home = config::home();
    let (key, op, yes) = match command {
        Command::Show { json } => {
            let shown = settings::show(&home)?;
            if json {
                println!("{}", serde_json::to_string(&shown)?);
            } else {
                print_shown(&shown);
            }
            return Ok(ExitCode::SUCCESS);
        }
        Command::Set { key, value, yes } => (key, Op::Set(value), yes),
        Command::Unset { key, yes } => (key, Op::Unset, yes),
        Command::Add { key, value, yes } => (key, Op::Add(value), yes),
        Command::Remove { key, value, yes } => (key, Op::Remove(value), yes),
    };
    // role.<role> and fallback.<role> live in [roles] and [fallback].
    if let Some((table @ ("role" | "fallback"), role)) = key.split_once('.') {
        use cyber_core::runners::edit::Change;
        let change = match (table, &op) {
            ("role", Op::Set(runner)) => Change::SetRole(role.to_owned(), runner.trim().to_owned()),
            ("role", Op::Unset) => Change::UnsetRole(role.to_owned()),
            ("fallback", Op::Set(list)) => Change::SetFallback(
                role.to_owned(),
                list.split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect(),
            ),
            ("fallback", Op::Unset) => Change::UnsetFallback(role.to_owned()),
            _ => anyhow::bail!("{key}: use cyber config set or unset"),
        };
        return super::runners::write(&home, &change, yes);
    }
    // share_lessons is the person's own consent: never an agent's, never
    // without a terminal.
    if key == "share_lessons" && matches!(&op, Op::Set(v) if v.trim() != "off") && yes {
        if let Some(why) = cyber_core::accept::person_refusal("cyber config set share_lessons") {
            anyhow::bail!(why);
        }
    }
    // chip_defaults picks which of the person's chips a session starts
    // with, and scorecard_holdout withholds chips from half of those
    // picks: the person's choice, in both directions. An agent that turned
    // the holdout on would withhold chips; one that turned it off, or
    // changed a default, would end or change the window.
    if matches!(key.as_str(), "chip_defaults" | "scorecard_holdout") && yes {
        let what = match &op {
            Op::Set(_) => "set",
            Op::Unset => "unset",
            Op::Add(_) => "add",
            Op::Remove(_) => "remove",
        };
        if let Some(why) = cyber_core::accept::person_refusal(&format!("cyber config {what} {key}"))
        {
            anyhow::bail!(why);
        }
    }
    let plan = settings::plan(&home, &key, &op)?;
    print!("{}", plan.diff());
    if !plan.changed {
        return Ok(ExitCode::SUCCESS);
    }
    if yes {
        settings::apply(&plan)?;
        println!("written");
        if matches!(key.as_str(), "ingest_interval_minutes" | "dream_at") {
            println!("run cyber schedule install for the launchd jobs to use it");
        }
        if settings::SECURITY_KEYS.contains(&key.as_str()) {
            let cfg = config::Config::load_in(&home)?;
            let ws = config::Workspace::load(&cfg)?;
            for waiting in &ws.waiting {
                println!(
                    "loosening waiting: {waiting}; each machine keeps the value in force until its person runs cyber accept"
                );
            }
        }
    } else {
        println!("nothing written; add --yes to write it");
    }
    Ok(ExitCode::SUCCESS)
}

fn print_shown(s: &settings::Shown) {
    println!("config.toml: {}", s.config.display());
    match &s.workspace {
        Some(w) => println!("workspace = {}", w.display()),
        None => println!("workspace = none"),
    }
    println!("transcript_roots = {:?}", s.transcript_roots);
    println!("exclude_roots = {:?}", s.exclude_roots);
    println!("ingest_interval_minutes = {}", s.ingest_interval_minutes);
    println!("dream_at = {}", s.dream_at);
    if s.workspace.is_some() {
        println!("required_notes = {:?}", s.required_notes);
        if let Some(b) = s.budget_bytes {
            println!("budget_bytes = {b}");
        }
        println!("passes_off = {:?}", s.passes_off);
        println!("lessons = {}", s.lessons.unwrap_or(true));
        match s.snapshot_keep_days {
            Some(d) => println!("snapshot_keep_days = {d}"),
            None => println!("snapshot_keep_days = keep all"),
        }
    }
}
