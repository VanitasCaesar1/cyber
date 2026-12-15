use std::path::PathBuf;

use std::process::ExitCode;

use anyhow::{bail, Result};
use cyber_core::config;
use cyber_core::home_merge;

#[derive(clap::Subcommand)]
pub enum Command {
    #[command(
        about = "Fold a second home into this one: with --dry-run, list every change and write nothing (the merge itself is not built yet)"
    )]
    Merge(MergeArgs),
}

#[derive(clap::Args)]
pub struct MergeArgs {
    #[arg(help = "The other home to read, a folder with a config.toml; it is never written")]
    pub source: PathBuf,
    #[arg(
        help = "List every change the merge would make, and what still points at the source; write nothing"
    )]
    #[arg(long)]
    pub dry_run: bool,
    #[arg(help = "With --dry-run: print the plan as JSON")]
    #[arg(long, requires = "dry_run")]
    pub json: bool,
}

pub fn run(command: Command) -> Result<ExitCode> {
    match command {
        Command::Merge(args) => merge(args),
    }
}

fn merge(args: MergeArgs) -> Result<ExitCode> {
    if !args.dry_run {
        bail!(
            "cyber home merge only plans for now: the merge itself comes in a later release. \
             Run it with --dry-run to see what it would change; nothing is written either way"
        );
    }
    let plan = home_merge::plan(&args.source, &config::home())?;
    if args.json {
        println!("{}", plan.json());
    } else {
        print!("{}", plan.text());
    }
    Ok(ExitCode::SUCCESS)
}
