use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use cyber_bench::gen::{self, Scale};
use cyber_bench::hooks;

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
    #[command(about = "Writes a synthetic transcript history into an empty directory")]
    Gen {
        #[arg(help = "S (CI), M (local) or L (a bench home shaped like a long history)")]
        #[arg(long, value_parser = parse_scale)]
        scale: Scale,
        #[arg(help = "The same scale and seed always give the same bytes")]
        #[arg(long, default_value_t = 7)]
        seed: u64,
        #[arg(help = "An empty or missing directory")]
        dir: PathBuf,
    },
    #[command(about = "Prints the SHA-256 of a generated tree: its paths and bytes")]
    Digest { dir: PathBuf },
    #[command(
        about = "Times cyber guard check and cyber hook, each a new process, in a scratch home: p50 and p99"
    )]
    Hooks {
        #[arg(help = "The cyber binary to time, usually a release build")]
        #[arg(long)]
        cyber: PathBuf,
        #[arg(
            help = "An older cyber binary to time in the same loop, one call each in turn, and print the difference"
        )]
        #[arg(long)]
        against: Option<PathBuf>,
        #[arg(help = "Timed runs per case")]
        #[arg(long, default_value_t = 200)]
        runs: usize,
        #[arg(
            help = "Untimed runs per case first, so the guard's rules are compiled and the files cached"
        )]
        #[arg(long, default_value_t = 10)]
        warmup: usize,
        #[arg(help = "Print one JSON object, times in microseconds")]
        #[arg(long)]
        json: bool,
    },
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
        Command::Hooks {
            cyber,
            against,
            runs,
            warmup,
            json,
        } => {
            let options = hooks::Options { runs, warmup };
            match against {
                None => {
                    let report = hooks::run(&cyber, options)?;
                    if json {
                        println!("{}", report.json());
                    } else {
                        print!("{}", report.table());
                    }
                }
                Some(old) => {
                    let reports = hooks::run_side_by_side(&[&cyber, &old], options)?;
                    let (new, old) = (&reports[0], &reports[1]);
                    if json {
                        println!(
                            "{}",
                            serde_json::json!({"new": new.json(), "old": old.json()})
                        );
                    } else {
                        print!(
                            "new\n{}\nold\n{}\n{}",
                            new.table(),
                            old.table(),
                            hooks::difference(new, old)
                        );
                    }
                }
            }
        }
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
