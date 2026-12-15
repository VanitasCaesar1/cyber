use std::process::ExitCode;

use anyhow::{bail, Result};
use cyber_core::dream::seen;
use time::OffsetDateTime;

#[derive(clap::Args)]
pub struct Args {
    #[arg(help = "Confirm receipts of applied changes")]
    #[arg(required = true)]
    receipts: Vec<String>,
    #[arg(help = "The change looks right (the only mark there is)")]
    #[arg(long)]
    ok: bool,
    #[command(flatten)]
    pick: super::WorkspacePick,
}

pub fn run(args: Args) -> Result<ExitCode> {
    let ids = args
        .receipts
        .iter()
        .map(|text| super::parse_id(text, "receipt", super::RECEIPTS_LISTED))
        .collect::<Result<Vec<_>>>()?;
    if let Some(why) = cyber_core::accept::person_refusal("cyber review --ok") {
        bail!(why);
    }
    if !args.ok {
        bail!(
            "say what you found: --ok marks the change as right; cyber revert <receipt> undoes it"
        );
    }
    let (_, workspace) = super::load_for_write_in(&args.pick)?;
    let now = OffsetDateTime::now_utc();
    for id in ids {
        let path = seen::mark(&workspace, id, now)?;
        println!("{id}: looks right ({})", path.display());
    }
    Ok(ExitCode::SUCCESS)
}
