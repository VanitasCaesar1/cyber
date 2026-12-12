use std::io::{self, Write};
use std::process::ExitCode;

use anyhow::Result;
use cyber_core::accept::{person_refusal, PersonConfirmed};
use cyber_core::config::Config;
use cyber_core::loadouts::first_party::{embedded, Rules};
use cyber_core::loadouts::install::{self, Outcome, Run};

pub fn run(name: &str) -> Result<ExitCode> {
    let config = Config::load()?;
    let rules = Rules::new(install::licenses());
    let request = Run {
        cfg: &config,
        files: embedded(),
        rules: &rules,
        precheck: person_refusal("cyber add"),
    };
    let stdin = io::stdin();
    let mut out = io::stdout().lock();
    let outcome = install::run(&request, name, &mut stdin.lock(), &mut out, &|action| {
        PersonConfirmed::terminal_yes(action)
    })?;
    out.flush()?;
    Ok(match outcome {
        Outcome::Refused => ExitCode::FAILURE,
        Outcome::Installed(_) | Outcome::Updated(_) | Outcome::UpToDate => ExitCode::SUCCESS,
    })
}
