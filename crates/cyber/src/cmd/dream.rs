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
    let workspace = cyber_core::config::Workspace::load_optional(&config)
        .ok()
        .flatten()
        .filter(|w| w.check_can_write().is_ok());
    let now = OffsetDateTime::now_utc();
    for line in cyber_core::lessons::review_requested(&config, workspace.as_ref(), now) {
        println!("{line}");
    }
}

pub fn run(args: Args) -> ExitCode {
    if !(args.dry_run || args.pass.is_some() || args.no_lessons) {
        remember_reviews();
    }
    let mut stamp: Option<(Config, Option<String>)> = None;
    let code = match super::load_for_write() {
        Err(err) => {
            eprintln!("{err:#}");
            ExitCode::FAILURE
        }
        Ok((config, workspace)) => {
            let ran = dream::run(&config, &workspace, args.pass.as_deref(), args.dry_run);
            let error = ran.as_ref().err().map(|e| format!("{e:#}"));
            stamp = Some((config, error));
            match ran {
                Ok(summary) => {
                    println!("{summary}");
                    if summary.proposals == 0 {
                        explain_nothing(&summary.report);
                    }
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("{err:#}");
                    ExitCode::from(2)
                }
            }
        }
    };
    if !(args.dry_run || args.pass.is_some() || args.no_lessons) {
        let lessons_error = lessons();
        if let Some((config, error)) = stamp {
            health(&config, error.or(lessons_error));
        }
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

fn lessons() -> Option<String> {
    let Ok((config, workspace)) = super::load_for_write() else {
        return None;
    };
    if !workspace.lessons {
        println!("lessons: off (lessons = false in cyber.toml)");
        return None;
    }
    let days = cyber_core::lessons::first_scan_days(&config.home);
    match cyber_core::lessons::scan(&config, &workspace, days, false) {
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
