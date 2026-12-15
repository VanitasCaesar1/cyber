use std::process::ExitCode;

use anyhow::Result;
use cyber_core::config;
use cyber_core::settings::{self, Op};

#[derive(clap::Subcommand)]
pub enum Command {
    #[command(about = "Print the settings cyber reads, and the files they come from")]
    Show {
        #[arg(help = "Print one JSON object")]
        #[arg(long)]
        json: bool,
    },
    #[command(
        about = "Set a key: ingest_interval_minutes, dream_at, budget_bytes, lessons (on|off), snapshot_keep_days, model_command (a JSON array or words), role.<role> <runner>, fallback.<role> 'a,b', and the security settings guard.fail, guard.timeout_ms, guard_note, team.inbox, min_cyber_version"
    )]
    Set {
        key: String,
        value: String,
        #[arg(help = "Write the change; without it, only print it")]
        #[arg(long)]
        yes: bool,
    },
    #[command(about = "Remove a key's line, so its default applies")]
    Unset {
        key: String,
        #[arg(long)]
        yes: bool,
    },
    #[command(
        about = "Add a value to a list: transcript_roots, exclude_roots, required_notes, passes_off, chip_defaults (profile:<profile>=<chip> or project:<folder>=<chip>), loadout_defaults (the same, naming a loadout)"
    )]
    Add {
        key: String,
        value: String,
        #[arg(long)]
        yes: bool,
    },
    #[command(about = "Remove a value from a list")]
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
    if key == "share_lessons" && matches!(&op, Op::Set(v) if v.trim() != "off") && yes {
        if let Some(why) = cyber_core::accept::person_refusal("cyber config set share_lessons") {
            anyhow::bail!(why);
        }
    }
    if matches!(
        key.as_str(),
        "chip_defaults" | "loadout_defaults" | "scorecard_holdout" | "remember_keep"
    ) && yes
    {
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
    match (&s.workspace, &s.workspace_file) {
        (Some(_), Some(file)) => println!(".cyber/cyber.toml: {}", file.display()),
        _ => println!("workspace: none (history only, so the workspace settings do not apply)"),
    }
    if s.workspaces.len() > 1 {
        println!("workspaces in this home (the workspace settings below are the first's):");
        for path in &s.workspaces {
            println!("  {}", super::visible(&path.display().to_string()));
        }
    }
    println!();
    let width = s.settings.iter().map(|x| x.key.len()).max().unwrap_or(0);
    for setting in &s.settings {
        println!(
            "{:width$}  {}  ({})",
            setting.key,
            super::one_line(&setting.value),
            setting.from.label()
        );
    }
    for waiting in &s.waiting {
        println!("loosening waiting: {waiting}; cyber accept puts it in force");
    }
}
