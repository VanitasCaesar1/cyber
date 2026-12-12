mod coverage;

use std::process::ExitCode;

use anyhow::Result;
use cyber_core::config::{self, Config};
use cyber_core::doctor;

#[derive(clap::Args)]
pub struct Args {
    #[arg(
        help = "Also send one word through model_command to check it answers (a nightly check should pass this)"
    )]
    #[arg(long)]
    model: bool,
    #[arg(help = "First make every file under $CYBER_HOME 0600 and every folder 0700")]
    #[arg(long)]
    fix_permissions: bool,
    #[arg(
        help = "With --model: plant two canary files and check each runner reads neither (one model call per runner)"
    )]
    #[arg(long, requires = "model")]
    canary: bool,
    #[arg(help = "With --model: check only this runner")]
    #[arg(long, requires = "model")]
    runner: Option<String>,
    #[arg(
        help = "Print only the coverage report: the share of sessions that got their memory, and why the others didn't (exits 1 below 99% over 20 or more sessions)"
    )]
    #[arg(long, conflicts_with_all = ["model", "canary", "runner", "fix_permissions"])]
    coverage: bool,
    #[arg(help = "With --coverage: how many days to look back, 1 to 91 (14 if not given)")]
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(i64).range(1..=91), requires = "coverage")]
    days: Option<i64>,
    #[arg(help = "With --coverage: print the report as JSON")]
    #[arg(long, requires = "coverage")]
    json: bool,
}

const DEFAULT_DAYS: i64 = 14;

pub fn run(args: Args) -> Result<ExitCode> {
    let home = config::home();
    if args.coverage {
        let cfg = match Config::load_in(&home) {
            Ok(cfg) => cfg,
            Err(cyber_core::error::Error::NotSetUp(_)) => Config::defaults_in(&home),
            Err(e) => return Err(e.into()),
        };
        let below = coverage::print(&cfg, args.days.unwrap_or(DEFAULT_DAYS), args.json)?;
        return Ok(if below {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        });
    }
    if let Some(name) = &args.runner {
        if let Ok(plan) = Config::load_in(&home)
            .map_err(anyhow::Error::from)
            .and_then(|cfg| cyber_core::runners::plan(&cfg).map_err(anyhow::Error::from))
        {
            if !plan.runners.contains_key(name) {
                anyhow::bail!("no runner named {name}; cyber runners lists them");
            }
        }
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
