//! `cyber-bench`: see the crate's README.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use cyber_bench::gen::{self, Scale};

#[derive(Parser)]
#[command(
    name = "cyber-bench",
    version,
    about = "Synthetic history for cyber's benchmarks"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Writes a synthetic transcript history into an empty directory.
    Gen {
        /// S (CI), M (local) or L (a bench home shaped like a long history).
        #[arg(long, value_parser = parse_scale)]
        scale: Scale,
        /// The same scale and seed always give the same bytes.
        #[arg(long, default_value_t = 7)]
        seed: u64,
        /// An empty or missing directory.
        dir: PathBuf,
    },
    /// Prints the SHA-256 of a generated tree: its paths and bytes.
    Digest { dir: PathBuf },
}

fn parse_scale(text: &str) -> Result<Scale, String> {
    text.parse()
}

fn run() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Gen { scale, seed, dir } => {
            let s = gen::generate(scale, seed, &dir)?;
            println!(
                "generator {} scale {} seed {seed}: {} files, {} sessions, {} turns, {} bytes in {}",
                gen::GENERATOR_VERSION,
                scale.name(),
                s.files,
                s.sessions,
                s.turns,
                s.bytes,
                dir.display()
            );
            println!("digest {}", gen::tree_digest(&dir)?);
        }
        Command::Digest { dir } => println!("{}", gen::tree_digest(&dir)?),
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("cyber-bench: {e:#}");
            ExitCode::FAILURE
        }
    }
}
