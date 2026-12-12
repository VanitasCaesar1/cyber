use std::io::{self, Write};
use std::process::ExitCode;

use anyhow::Result;
use cyber_core::config::Config;
use cyber_core::index::{Index, MAX_LIMIT};
use serde_json::json;

use super::{one_line, visible};

#[derive(clap::Args)]
pub struct Args {
    #[arg(help = "What to search for, as a phrase (or FTS5 syntax with --raw)")]
    query: String,
    #[arg(help = "The most turns to print, at most 200")]
    #[arg(long, default_value_t = 20, value_parser = clap::value_parser!(u32).range(1..))]
    limit: u32,
    #[arg(help = "Print one JSON object per line")]
    #[arg(long)]
    json: bool,
    #[arg(help = "Pass the query to the index as written")]
    #[arg(long)]
    raw: bool,
}

pub fn run(args: Args) -> Result<ExitCode> {
    let config = Config::load()?;
    let limit = args.limit as usize;
    let mut out = io::stdout().lock();
    if args.json {
        let index = Index::open(&config.home, false)?;
        for hit in index.recall(&args.query, limit.min(MAX_LIMIT), args.raw)? {
            let line = json!({
                "session": hit.session,
                "tool": hit.tool,
                "ordinal": hit.ordinal,
                "ts": hit.ts,
                "role": hit.role,
                "tool_name": hit.tool_name,
                "snippet": one_line(&hit.snippet),
                "score": hit.score,
            });
            writeln!(out, "{line}")?;
        }
        return Ok(ExitCode::SUCCESS);
    }
    write_text(&config, &args.query, limit, args.raw, &mut out)?;
    Ok(ExitCode::SUCCESS)
}

pub fn write_text(
    config: &Config,
    query: &str,
    limit: usize,
    raw: bool,
    out: &mut dyn Write,
) -> Result<()> {
    let index = Index::open(&config.home, false)?;
    let hits = index.recall(query, limit.min(MAX_LIMIT), raw)?;
    if hits.is_empty() {
        writeln!(out, "no turn matches \"{}\"", one_line(query))?;
        writeln!(
            out,
            "try fewer or other words, or rank whole sessions:  cyber ask --sources-only \"<question>\""
        )?;
        return Ok(());
    }
    for hit in hits {
        let snippet = one_line(&hit.snippet);
        let tool_name = hit
            .tool_name
            .map(|name| format!(" {}", visible(&name)))
            .unwrap_or_default();
        writeln!(
            out,
            "{} {} {} {}{tool_name} {snippet}",
            visible(&hit.session),
            hit.tool,
            hit.ts,
            hit.role
        )?;
    }
    Ok(())
}
