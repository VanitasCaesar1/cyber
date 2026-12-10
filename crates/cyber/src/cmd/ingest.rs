//! `cyber ingest [--full [--drop-missing]] [--progress]`: prints `indexed <n> files, skipped
//! <m>, derived <k> sessions`, or `ingest already running` and exits 0.
//! With `--progress`, one JSON object per file goes to stderr as it is read
//! (`cyber_core::ingest::Progress`).

use std::io::Write as _;
use std::process::ExitCode;

use anyhow::Result;
use cyber_core::ingest;

#[derive(clap::Args)]
pub struct Args {
    /// Build a new index from every transcript and swap it in
    #[arg(long)]
    full: bool,
    /// With --full, drop the indexed sessions whose transcript no longer exists
    #[arg(long, requires = "full")]
    drop_missing: bool,
    /// Write one JSON line per file to stderr as it is read
    #[arg(long)]
    progress: bool,
}

pub fn run(args: Args) -> Result<ExitCode> {
    let (config, workspace) = super::load_history()?;
    let mut report = |p: &ingest::Progress| {
        if let Ok(line) = serde_json::to_string(p) {
            let _ = writeln!(std::io::stderr().lock(), "{line}");
        }
    };
    let ws = workspace.as_ref();
    let summary = match (args.progress, args.drop_missing) {
        (true, true) => ingest::ingest_full_dropping_missing(&config, ws, Some(&mut report))?,
        (false, true) => ingest::ingest_full_dropping_missing(&config, ws, None)?,
        (true, false) => ingest::ingest_with_progress(&config, ws, args.full, &mut report)?,
        (false, false) => ingest::ingest(&config, ws, args.full)?,
    };
    println!("{summary}");
    if let ingest::IngestSummary::Done {
        indexed: 0,
        skipped: 0,
        ..
    } = summary
    {
        // Nothing found is not silent.
        println!(
            "no transcript found under the transcript roots; cyber detect shows where cyber looks"
        );
    }
    Ok(ExitCode::SUCCESS)
}
