//! `hippo stats repeats [--weeks N] [--json]`: corrections and repeats per
//! 100 person-typed sessions, by week, and why each repeat of the last 30
//! days happened (`docs/designs/remember.md`, "The metric"). Read-only;
//! `--json` carries counts only, never a quote.
//!
//! `hippo stats chips [--days N] [--json]`: the chips sessions had and how
//! they came (`docs/designs/chips.md`). The counting is
//! `hippo_core::chips::stats`; this file turns `--days` into a window and
//! prints.

use std::process::ExitCode;

use anyhow::Result;
use hippo_core::chips;
use hippo_core::config::{Config, Workspace};
use hippo_core::index::Index;
use hippo_core::lessons::repeats;
use time::{Duration, OffsetDateTime};

#[derive(clap::Subcommand)]
pub enum Command {
    /// Repeats of a rule you already gave, per 100 sessions you typed in, by week
    Repeats {
        /// Weeks to show, ending with this one
        #[arg(long, default_value_t = 12, value_parser = clap::value_parser!(u32).range(1..=104))]
        weeks: u32,
        /// Print one JSON object
        #[arg(long)]
        json: bool,
    },
    /// Chips sessions had, and how they came: named, default, asked, restored
    Chips {
        /// Days to count, ending now
        #[arg(long, default_value_t = 7, value_parser = clap::value_parser!(u32).range(1..=91))]
        days: u32,
        /// Print one JSON object
        #[arg(long)]
        json: bool,
    },
}

pub fn run(command: Command) -> Result<ExitCode> {
    match command {
        Command::Repeats { weeks, json } => repeats_command(weeks, json),
        Command::Chips { days, json } => chips_command(days, json),
    }
}

fn chips_command(days: u32, json: bool) -> Result<ExitCode> {
    let cfg = Config::load()?;
    let until = OffsetDateTime::now_utc();
    let since = until - Duration::days(i64::from(days));
    let index = Index::open_read_only(&cfg.home)?;
    let stats = chips::stats(&cfg.home, &index, since, until)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&stats)?);
        return Ok(ExitCode::SUCCESS);
    }
    println!(
        "chips over the last {days} days ({} to {})",
        stats.since.date(),
        stats.until.date()
    );
    println!("sessions with a chip  {}", stats.sessions_total);
    let mut each: Vec<(&String, &u32)> = stats.sessions.iter().collect();
    each.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    for (name, n) in each {
        println!("  {name:<30} {n}");
    }
    println!("loaded by asking      {}", stats.asked);
    println!("stacked               {}", stats.stacked);
    println!("re-asked              {}", stats.re_asked);
    println!("refused sessions      {}", stats.refused_sessions);
    println!("refused               {}", stats.refused);
    println!("over the cap          {}", stats.over_cap);
    println!("unreadable            {}", stats.unreadable);
    println!("no such chip          {}", stats.no_such_chip);
    Ok(ExitCode::SUCCESS)
}

fn repeats_command(weeks: u32, json: bool) -> Result<ExitCode> {
    let cfg = Config::load()?;
    let ws = match cfg.workspace {
        Some(_) => Workspace::load(&cfg).ok(),
        None => None,
    };
    let report = repeats::from_home(&cfg, ws.as_ref(), weeks as usize, OffsetDateTime::now_utc())?;
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(ExitCode::SUCCESS);
    }
    let fmt = |v: Option<f64>| v.map_or_else(|| "–".to_owned(), |x| format!("{x:.1}"));
    let (this, before) = report.headline();
    println!(
        "{} repeats per 100 sessions this week; {} four weeks ago",
        fmt(this),
        fmt(before)
    );
    println!();
    println!("week       sessions  corrections  repeats  corrections/100  repeats/100");
    for w in &report.weeks {
        println!(
            "{:<10} {:>8}  {:>11}  {:>7}  {:>15}  {:>11}",
            w.week,
            w.sessions,
            w.corrections,
            w.repeats,
            fmt(w.corrections_per_100),
            fmt(w.repeats_per_100)
        );
    }
    println!();
    let total: usize = report.breakdown.iter().map(|(_, n)| n).sum();
    println!("repeats in the last 30 days: {total}");
    for (cause, n) in &report.breakdown {
        println!("  {:<24} {n}", cause.as_str());
    }
    if !report.backfilled {
        println!();
        println!(
            "Groups reach back to {} only: run `hippo lessons backfill` to place your whole history, and earlier weeks appear.",
            report
                .covered_from
                .map(|c| c.date().to_string())
                .unwrap_or_else(|| "the first scan".to_owned())
        );
    }
    Ok(ExitCode::SUCCESS)
}
