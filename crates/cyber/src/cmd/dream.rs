use std::process::ExitCode;

use cyber_core::changes::{self, Ended, Health};
use cyber_core::config::Config;
use cyber_core::coverage::{self, Measure};
use cyber_core::dream::{self, report::FailureKind};
use cyber_core::hooks::AgentDirs;
use cyber_core::index::Index;
use time::{Duration, OffsetDateTime};

#[derive(clap::Args)]
pub struct Args {
    #[arg(help = "Run only the pass with this file stem, such as verify")]
    #[arg(long)]
    pass: Option<String>,
    #[arg(help = "Review but write nothing of dreaming except the report")]
    #[arg(long)]
    dry_run: bool,
    #[arg(help = "Skip the lessons pass that follows dreaming")]
    #[arg(long)]
    no_lessons: bool,
}

fn remember_reviews() {
    let Ok(config) = Config::load() else {
        return;
    };
    let now = OffsetDateTime::now_utc();
    for line in cyber_core::lessons::review_requested(&config, None, now) {
        println!("{line}");
    }
}

pub fn run(args: Args) -> ExitCode {
    let all_passes = !(args.dry_run || args.pass.is_some() || args.no_lessons);
    if all_passes {
        remember_reviews();
    }
    let config = match Config::load() {
        Ok(config) => config,
        Err(err) => {
            eprintln!("{err:#}");
            if all_passes {
                let _ = lessons_pass(None);
            }
            return ExitCode::FAILURE;
        }
    };
    let ran = dream::run_home(&config, args.pass.as_deref(), args.dry_run);
    let mut code = ExitCode::SUCCESS;
    let mut error: Option<String> = ran.failed().map(str::to_owned);
    if let Some(line) = &ran.ingested {
        println!("{line}");
        println!("no workspace is set up, so there are no notes to dream; cyber init adds one");
    }
    let several = ran.workspaces.len() > 1;
    for (path, outcome) in &ran.workspaces {
        let name = super::visible(&path.display().to_string());
        match outcome {
            dream::Dreamed::Done(summary) => {
                if several {
                    println!("{name}:");
                }
                println!("{summary}");
                if summary.proposals == 0 {
                    explain_nothing(&summary.report);
                }
            }
            dream::Dreamed::Skipped(why) => println!("{name}: skipped: {why}"),
            dream::Dreamed::Failed(why) => {
                eprintln!("{name}: {}", super::visible(why));
                code = ExitCode::from(2);
            }
        }
    }
    if all_passes {
        let lessons_error = lessons_pass(Some(&config));
        error = error.or(lessons_error);
        health(&config, error);
    }
    code
}

fn health(config: &Config, error: Option<String>) {
    let now = OffsetDateTime::now_utc();
    let ended = match error {
        None => Ended::Finished,
        Some(text) => {
            let offset = cyber_core::usage::local_offset_at(now);
            match dream::report::classify(&text, now, offset).kind {
                FailureKind::UsageLimit => Ended::UsageLimit,
                FailureKind::Other => Ended::Failed,
            }
        }
    };
    let index = Index::open_read_only(&config.home).ok();
    let measured = coverage::measure(
        config,
        index.as_ref(),
        &AgentDirs::from_env(),
        Duration::days(14),
        now,
    );
    let cov = match measured {
        Measure::Measured(cov) => cov,
        Measure::NotMeasured { coverage, .. } => coverage,
    };
    let stamp = Health {
        at: now,
        eligible: cov.eligible,
        covered: cov.covered,
        rate: cov.rate,
        below_target: cov.below_target(),
        ended,
    };
    if let Err(err) = changes::write_health(&config.home, &stamp) {
        eprintln!("health: {err}");
    }
}

fn lessons_pass(loaded: Option<&Config>) -> Option<String> {
    let config = match loaded {
        Some(config) => config.clone(),
        None => Config::load().ok()?,
    };
    let (workspaces, skipped) = super::loaded_workspaces(&config);
    for line in &skipped {
        println!("lessons: {line}");
    }
    for ws in workspaces.iter().filter(|w| !w.lessons) {
        println!(
            "lessons: {}: off (lessons = false in cyber.toml), so its sessions are left out",
            super::visible(&ws.root.display().to_string())
        );
    }
    let days = cyber_core::lessons::first_scan_days(&config.home);
    match cyber_core::lessons::scan(&config, &workspaces, days, false) {
        Ok(s) => {
            println!(
                "lessons: {} sessions read, {} candidates, {} confirmed into the Inbox, {} model calls",
                s.state.sessions, s.state.candidates, s.state.confirmed, s.state.model_calls
            );
            None
        }
        Err(err) => {
            eprintln!("lessons: {err}");
            let state = cyber_core::lessons::State {
                at: Some(time::OffsetDateTime::now_utc()),
                days,
                error: Some(err.to_string()),
                ..Default::default()
            };
            let _ = state.save(&config.home);
            Some(err.to_string())
        }
    }
}

fn explain_nothing(report: &std::path::Path) {
    let Ok(text) = std::fs::read_to_string(report) else {
        return;
    };
    let mut why: Vec<&str> = text
        .lines()
        .filter_map(|l| l.strip_prefix("- "))
        .filter(|l| {
            l.ends_with(": no session record has a turn here")
                || l.ends_with(": no note to work on")
                || l.contains(": skipped: ")
        })
        .collect();
    why.dedup();
    if why.is_empty() {
        return;
    }
    println!("nothing proposed:");
    for line in why.iter().take(6) {
        println!("  {}", super::visible(line));
    }
    if why.len() > 6 {
        println!("  and {} more in the report", why.len() - 6);
    }
    println!(
        "dreaming works on notes that the window's sessions touched or cited (the first run's window is the last 24 hours); \
         sessions indexed before the notes folder existed get records with cyber ingest --full (which refuses when that would drop sessions whose transcripts are gone)"
    );
}
