use std::process::ExitCode;

use anyhow::{anyhow, Result};
use cyber_core::context::{self, PartSelection};
use cyber_core::sessions;

#[derive(clap::Args)]
pub struct Args {
    #[arg(help = "The task, for the relevant notes")]
    #[arg(long)]
    task: Option<String>,
    #[arg(help = "A session id, for the session line")]
    #[arg(long)]
    session: Option<String>,
    #[arg(help = "The budget in bytes; the workspace's budget_bytes when not given")]
    #[arg(long)]
    budget: Option<usize>,
    #[arg(help = "Which parts to compile")]
    #[arg(long, value_enum, default_value_t = Parts::All)]
    parts: Parts,
    #[arg(help = "Print one JSON line instead of the block")]
    #[arg(long)]
    json: bool,
    #[command(flatten)]
    pick: super::WorkspacePick,
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum Parts {
    Required,
    Optional,
    All,
}

pub fn run(args: Args) -> Result<ExitCode> {
    let (config, workspace) = super::load_in(&args.pick)?;
    let session = match &args.session {
        Some(id) => Some(sessions::get(&workspace, id)?.ok_or_else(|| anyhow!("no session {id}"))?),
        None => None,
    };
    let selection = match args.parts {
        Parts::Required => PartSelection::Required,
        Parts::Optional => PartSelection::Optional,
        Parts::All => PartSelection::All,
    };
    let budget = args.budget.unwrap_or(workspace.budget_bytes);
    let repo = std::env::current_dir()
        .ok()
        .and_then(|dir| context::rank::repo_name(&dir, &workspace.root));
    let mut compiled = context::compile(
        &workspace,
        None,
        args.task.as_deref(),
        repo.as_deref(),
        session.as_ref(),
        budget,
        selection,
    )?;
    if selection != PartSelection::Optional {
        let reach = match std::env::current_dir() {
            Ok(dir) => {
                cyber_core::lessons::SessionScope::in_folder(&config, Some(&workspace), &dir)
            }
            Err(_) => cyber_core::lessons::SessionScope::new(&config, Some(&workspace), None),
        };
        let rules = cyber_core::lessons::kept_rules(&config.home, Some(&workspace), &reach);
        let fleet = cyber_core::context::fleet_lessons(&config.home);
        compiled.add_rules_with(&rules, &fleet, config.remember.rules_budget(), budget);
    }
    if args.json {
        let paths = |paths: &[std::path::PathBuf]| -> Vec<String> {
            paths.iter().map(|p| p.display().to_string()).collect()
        };
        let omitted: Vec<_> = compiled
            .omitted
            .iter()
            .map(|(part, bytes)| serde_json::json!({"part": part.as_str(), "bytes": bytes}))
            .collect();
        println!(
            "{}",
            serde_json::json!({
                "text": compiled.text(),
                "bytes": compiled.bytes,
                "budget": budget,
                "omitted": omitted,
                "required": paths(&compiled.required),
                "relevant": paths(&compiled.relevant),
            })
        );
        return Ok(ExitCode::SUCCESS);
    }
    print!("{}", super::visible(&compiled.text()));
    for line in compiled.omitted_lines() {
        eprintln!("{line}");
    }
    Ok(ExitCode::SUCCESS)
}
