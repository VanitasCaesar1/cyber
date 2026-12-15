use std::process::ExitCode;

use anyhow::{anyhow, Result};
use cyber_core::dream::{self, validate};
use cyber_core::error::Error;
use cyber_core::records::Proposal;

#[derive(clap::Args)]
pub struct Args {
    #[arg(help = "The id of the confirm receipt whose change to undo")]
    receipt: String,
    #[arg(help = "Restore the snapshot even if the note was edited after the change")]
    #[arg(long)]
    force: bool,
    #[command(flatten)]
    pick: super::WorkspacePick,
}

pub fn run(args: Args) -> Result<ExitCode> {
    let id = super::parse_id(&args.receipt, "receipt", super::RECEIPTS_LISTED)?;
    let (_config, workspace) = super::load_for_write_in(&args.pick)?;
    let receipt = match dream::revert(&workspace, id, args.force) {
        Ok(receipt) => receipt,
        Err(err @ Error::NoteChanged { .. }) => {
            return Err(anyhow!(
                "the note was edited after the change, so it is left as it is; \
                 --force restores the snapshot anyway ({err})"
            ))
        }
        Err(err) => return Err(err.into()),
    };
    let proposal = Proposal::load(&validate::path(&workspace, receipt.proposal))?;
    println!(
        "restored {} from {}; revert receipt {}",
        super::visible(&proposal.note.display().to_string()),
        receipt
            .snapshot
            .as_deref()
            .map(|path| path.display().to_string())
            .unwrap_or_default(),
        receipt.id
    );
    Ok(ExitCode::SUCCESS)
}
