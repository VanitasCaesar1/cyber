//! `cyber stats repeats [--weeks N] [--json]`: corrections and repeats per
//! 100 person-typed sessions, by week, and why each repeat of the last 30
//! days happened (`docs/designs/remember.md`, "The metric"). Read-only;
//! `--json` carries counts only, never a quote.
//!
//! `cyber stats repeats --sample N --out PATH [--seed S]` draws the repeats
//! audit's sample instead (`docs/eval/repeats-2026-12-10.md`) and prints no
//! report. The sample file holds the person's redacted quotes, so it, and
//! the key beside it, go only to `--out`: a new file, never inside a git
//! work tree or the workspace, in a folder that already exists. The
//! checks run before anything is read.
//!
//! `cyber stats chips [--days N] [--json]`: the chips sessions had and how
//! they came (`docs/designs/chips.md`). The counting is
//! `cyber_core::chips::stats`; this file turns `--days` into a window and
//! prints.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use cyber_core::chips;
use cyber_core::config::{Config, Workspace};
use cyber_core::index::Index;
use cyber_core::lessons::repeats;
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
        /// Draw this many repeats (1 to 1000) for you to label by hand, instead of the report
        #[arg(long, value_name = "N", requires = "out", value_parser = clap::value_parser!(u32).range(1..=1000))]
        sample: Option<u32>,
        /// Seed of the draw; the same seed and groups give the same sample [default: 20261210]
        #[arg(long, requires = "sample")]
        seed: Option<u64>,
        /// Where to write the sample; the key goes beside it as <name>.key.json
        #[arg(long, value_name = "PATH", requires = "sample")]
        out: Option<PathBuf>,
        #[arg(
            long,
            conflicts_with = "sample",
            help = "Print each rule you added with `cyber guard add`: its fires, asks and refusals since, from the guard's log, instead of the report"
        )]
        rules: bool,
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
        Command::Repeats {
            weeks,
            json,
            sample: Some(n),
            seed,
            out: Some(out),
            ..
        } => sample_command(weeks, json, n, seed.unwrap_or(DEFAULT_SEED), &out),
        Command::Repeats {
            json, rules: true, ..
        } => rules_command(json),
        Command::Repeats { weeks, json, .. } => repeats_command(weeks, json),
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

/// The seed in `docs/eval/repeats-2026-12-10.md`.
const DEFAULT_SEED: u64 = 20_261_210;

/// The key's path: `repeats.json` gives `repeats.key.json`.
fn key_path(out: &Path) -> PathBuf {
    let stem = out
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    out.with_file_name(format!("{stem}.key.json"))
}

/// Whether `dir` or a folder above it holds `.git` (a folder, or a file in a
/// worktree or submodule).
fn in_git_work_tree(dir: &Path) -> bool {
    dir.ancestors()
        .any(|d| std::fs::symlink_metadata(d.join(".git")).is_ok())
}

/// Checks where the sample may go before anything is read, and returns the
/// sample's and the key's paths under the folder's real name.
fn destination(out: &Path, workspace: Option<&Path>) -> Result<(PathBuf, PathBuf)> {
    let Some(name) = out.file_name() else {
        bail!(
            "--out {} names no file; give a path like ~/cyber-audit/repeats.json",
            out.display()
        );
    };
    let parent = match out.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let parent = std::fs::canonicalize(parent).with_context(|| {
        format!(
            "the folder {} does not exist; cyber creates no folders for a sample, so make it first",
            parent.display()
        )
    })?;
    if !parent.is_dir() {
        bail!(
            "{} is not a folder; give --out a file in an existing folder",
            parent.display()
        );
    }
    if in_git_work_tree(&parent) {
        bail!(
            "{} is inside a git work tree. A sample holds your own words and must not be committed by accident; pick a folder outside every repository, such as ~/cyber-audit",
            parent.display()
        );
    }
    if let Some(ws) = workspace {
        let ws = std::fs::canonicalize(ws).unwrap_or_else(|_| ws.to_path_buf());
        if parent.starts_with(&ws) {
            bail!(
                "{} is inside your workspace ({}), whose notes are read and shared. A sample holds your own words; pick a folder outside it, such as ~/cyber-audit",
                parent.display(),
                ws.display()
            );
        }
    }
    let out = parent.join(name);
    let key = key_path(&out);
    for p in [&out, &key] {
        if std::fs::symlink_metadata(p).is_ok() {
            bail!(
                "{} already exists and cyber never replaces it; choose another --out, or move that file yourself if it is a sample you no longer need",
                p.display()
            );
        }
    }
    Ok((out, key))
}

fn sample_command(weeks: u32, json: bool, n: u32, seed: u64, out: &Path) -> Result<ExitCode> {
    let cfg = Config::load()?;
    let (out, key) = destination(out, cfg.workspace.as_deref())?;
    let ws = match cfg.workspace {
        Some(_) => Workspace::load(&cfg).ok(),
        None => None,
    };
    let drawn = repeats::sample_from_home(
        &cfg,
        ws.as_ref(),
        weeks as usize,
        OffsetDateTime::now_utc(),
        seed,
        n as usize,
    )?;
    repeats::sample::write_files(&drawn, &out, &key)?;
    let header = &drawn.sample.header;
    if json {
        let summary = serde_json::json!({
            "total_in_window": header.total_in_window,
            "n": header.n,
            "seed": seed,
            "sample": out,
            "key": key,
        });
        println!("{}", serde_json::to_string_pretty(&summary)?);
        return Ok(ExitCode::SUCCESS);
    }
    println!("repeats in the window: {}", header.total_in_window);
    println!("sampled:               {}", header.n);
    println!("seed:                  {seed}");
    println!("sample:                {}", out.display());
    println!("key:                   {}", key.display());
    println!();
    println!("Do not open the key until you have labelled every item.");
    Ok(ExitCode::SUCCESS)
}

fn rules_command(json: bool) -> Result<ExitCode> {
    let cfg = Config::load()?;
    let lessons = cyber_core::lessons::list(&cfg.home)?;
    let rules = repeats::rule_fires(&cfg.home, &lessons);
    if json {
        println!("{}", serde_json::to_string_pretty(&rules)?);
        return Ok(ExitCode::SUCCESS);
    }
    if rules.is_empty() {
        println!("no guard rule has been added from a lesson (cyber guard add --lesson <id>)");
        return Ok(ExitCode::SUCCESS);
    }
    for r in &rules {
        println!(
            "{}  since {}: {} fires, {} asked, {} refused",
            r.name,
            r.since.date(),
            r.fires,
            r.asked,
            r.refused
        );
    }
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
    println!(
        "week       {:>8}  {:>8}  {:>8}   repeats/100 by route",
        "prose", "guard", "unrouted"
    );
    for w in &report.weeks {
        let cell = |route: repeats::RepeatRoute| {
            w.by_route
                .iter()
                .find(|b| b.route == route)
                .map_or_else(|| "–".to_owned(), |b| fmt(b.repeats_per_100))
        };
        println!(
            "{:<10} {:>8}  {:>8}  {:>8}",
            w.week,
            cell(repeats::RepeatRoute::Prose),
            cell(repeats::RepeatRoute::Guard),
            cell(repeats::RepeatRoute::Unrouted)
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
            "Groups reach back to {} only: run `cyber lessons backfill` to place your whole history, and earlier weeks appear.",
            report
                .covered_from
                .map(|c| c.date().to_string())
                .unwrap_or_else(|| "the first scan".to_owned())
        );
    }
    Ok(ExitCode::SUCCESS)
}
