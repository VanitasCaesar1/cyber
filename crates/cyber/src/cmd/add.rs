use std::process::ExitCode;

use anyhow::Result;
use cyber_core::config;
use cyber_core::packs::install::{self, AddOutcome};
use cyber_core::packs::source;

use super::print_schedule_warning;

#[derive(clap::Args)]
pub struct Args {
    #[arg(
        help = "A first-party loadout's name, a path (./dir, ../dir, /dir, ~/dir), an https git URL (https://host/repo[//dir][@ref]) or a pack name listed in the index given with --registry"
    )]
    source: String,
    #[arg(help = "The index.json file to look a registry name up in")]
    #[arg(long)]
    registry: Option<std::path::PathBuf>,
    #[arg(
        help = "Packs only: validate and print the summary; write nothing and make no model call"
    )]
    #[arg(long)]
    dry_run: bool,
    #[command(flatten)]
    pick: super::WorkspacePick,
}

pub fn run(args: Args) -> Result<ExitCode> {
    if args.registry.is_none() && cyber_core::loadouts::valid_name(&args.source) {
        if args.dry_run {
            eprintln!("cyber: --dry-run is for packs");
            return Ok(ExitCode::FAILURE);
        }
        return super::add_loadout::run(&args.source);
    }
    let (config, workspace) = super::load_recovered_for_write_in(&args.pick)?;
    print_schedule_warning();
    let cwd = std::env::current_dir()?;
    let source = source::parse(&args.source, &cwd, config::user_home().as_deref())?;
    let incoming = install::fetch(
        &workspace,
        &source,
        args.registry.as_deref(),
        &source::GitOptions::HTTPS,
    )?;
    let report = install::add(&config, &workspace, incoming, args.dry_run)?;
    for line in &report.lines {
        println!("{}", super::visible(line));
    }
    Ok(match report.outcome {
        AddOutcome::Refused => ExitCode::FAILURE,
        AddOutcome::Written(_) | AddOutcome::DryRun => ExitCode::SUCCESS,
    })
}
