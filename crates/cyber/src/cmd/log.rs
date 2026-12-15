use std::process::ExitCode;

use anyhow::Result;
use cyber_core::error::Error;
use cyber_core::index::Index;
use cyber_core::sessions;

#[derive(clap::Args)]
pub struct Args {
    #[arg(help = "Print the log instead of writing it")]
    #[arg(long)]
    stdout: bool,
    #[command(flatten)]
    pick: super::WorkspacePick,
}

pub fn run(args: Args) -> Result<ExitCode> {
    let (config, workspace) = super::load_in(&args.pick)?;
    let index = match Index::open(&config.home, false) {
        Ok(index) => Some(index),
        Err(Error::MissingIndex) => None,
        Err(err) => return Err(err.into()),
    };
    if args.stdout {
        print!(
            "{}",
            super::visible(&sessions::render_log(&workspace, index.as_ref())?)
        );
    } else {
        let path = sessions::write_log(&workspace, index.as_ref())?;
        println!("{}", path.display());
    }
    Ok(ExitCode::SUCCESS)
}
