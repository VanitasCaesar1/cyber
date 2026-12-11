pub mod install;
pub mod ordered;
pub mod server;

use std::process::ExitCode;

use anyhow::Result;

#[derive(clap::Args)]
#[command(args_conflicts_with_subcommands = true)]
pub struct Args {
    #[command(subcommand)]
    command: Option<Command>,
    #[arg(
        help = "Also offer cyber_note_correction, which queues a correction to the Inbox after a fresh-context review (never to a note)"
    )]
    #[arg(long)]
    allow_write: bool,
}

#[derive(clap::Subcommand)]
enum Command {
    #[command(
        about = "Print a client's MCP configuration for cyber; --write merges it into the client's file"
    )]
    Install(install::Args),
}

pub fn run(args: Args) -> Result<ExitCode> {
    match args.command {
        Some(Command::Install(args)) => install::run(args),
        None => server::serve(args.allow_write),
    }
}
