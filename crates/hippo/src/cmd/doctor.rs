//! `hippo doctor [--model [--canary] [--runner <name>]] [--fix-permissions]`: prints the `check | status | detail` table and
//! exits 1 on any problem. Nothing leaves the machine unless `--model` asks
//! for the one-word model check.
//!
//! `hippo doctor --coverage [--days N] [--json]` prints the coverage report
//! alone instead ([`coverage`]) and exits 1 below the 99% target.

mod coverage;

use std::process::ExitCode;

use anyhow::Result;
use hippo_core::config::{self, Config};
use hippo_core::doctor;

#[derive(clap::Args)]
pub struct Args {
    /// Also send one word through model_command to check it answers (a nightly check should pass this)
    #[arg(long)]
    model: bool,
    /// First make every file under $HIPPO_HOME 0600 and every folder 0700
    #[arg(long)]
    fix_permissions: bool,
    /// With --model: plant two canary files and check each runner reads neither (one model call per runner)
    #[arg(long)]
    canary: bool,
    /// With --model: check only this runner
    #[arg(long)]
    runner: Option<String>,
    /// Print only the coverage report: the share of sessions that got their memory, and why the others didn't (exits 1 below 99% over 20 or more sessions)
    #[arg(long, conflicts_with_all = ["model", "canary", "runner", "fix_permissions"])]
    coverage: bool,
    /// With --coverage: how many days to look back, 1 to 91 (14 if not given)
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(i64).range(1..=91), requires = "coverage")]
    days: Option<i64>,
    /// With --coverage: print the report as JSON
    #[arg(long, requires = "coverage")]
    json: bool,
}

/// How many days `--coverage` looks back unless `--days` says otherwise.
const DEFAULT_DAYS: i64 = 14;

pub fn run(args: Args) -> Result<ExitCode> {
    let home = config::home();
    if args.coverage {
        let cfg = match Config::load_in(&home) {
            Ok(cfg) => cfg,
            Err(hippo_core::error::Error::NotSetUp(_)) => Config::defaults_in(&home),
            Err(e) => return Err(e.into()),
        };
        let below = coverage::print(&cfg, args.days.unwrap_or(DEFAULT_DAYS), args.json)?;
        return Ok(if below {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        });
    }
    if args.fix_permissions {
        let fixed = doctor::fix_permissions(&home)?;
        println!(
            "{}: {fixed} files and folders made private (0600 files, 0700 folders)",
            home.display()
        );
    }
    let report = doctor::run_with_options(
        &home,
        &doctor::ModelOptions {
            model: args.model,
            canary: args.canary,
            runner: args.runner,
        },
    );
    print!("{report}");
    Ok(if report.has_problem() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}
