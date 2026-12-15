use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result};
use cyber_core::packs::install::{self, Flags, UpdateOptions, UpdatePlan};
use cyber_core::packs::source::GitOptions;
use cyber_core::packs::{escape, escape_block, files, testing, validate};

use super::{load_recovered_in, print_schedule_warning};

#[derive(clap::Subcommand)]
pub enum Command {
    #[command(about = "Validate a pack directory; exits 1 on any error")]
    Check {
        #[arg(help = "The pack directory")]
        dir: PathBuf,
    },
    #[command(about = "Run a pack's fixture tests against a stub model; exits 1 on any failure")]
    Test {
        #[arg(help = "The pack directory")]
        dir: PathBuf,
        #[arg(help = "Run only this case")]
        #[arg(long)]
        case: Option<String>,
    },
    #[command(about = "The stub model of `packs test`: replies with a file's text")]
    #[command(hide = true)]
    StubModel {
        #[arg(help = "The file whose text is the reply")]
        #[arg(long)]
        reply: PathBuf,
        #[arg(help = "The file the prompt is appended to, as one JSON line")]
        #[arg(long)]
        log: PathBuf,
        #[arg(help = "The system prompt the caller passed")]
        #[arg(long, default_value = "")]
        system_prompt: String,
    },
    #[command(about = "List the installed packs: name, version, state and source")]
    List {
        #[command(flatten)]
        pick: super::WorkspacePick,
    },
    #[command(about = "Print what an update of a pack would change; writes nothing")]
    Diff {
        #[arg(help = "The pack's name")]
        name: String,
        #[arg(help = "Read this branch, tag or commit of a git source")]
        #[arg(long = "ref")]
        git_ref: Option<String>,
        #[arg(help = "The index.json file of a registry pack, in place of the recorded one")]
        #[arg(long)]
        registry: Option<PathBuf>,
        #[command(flatten)]
        pick: super::WorkspacePick,
    },
    #[command(about = "Update a pack from its source, after a review")]
    Update {
        #[arg(help = "The pack's name")]
        name: String,
        #[arg(help = "Read this branch, tag or commit of a git source")]
        #[arg(long = "ref")]
        git_ref: Option<String>,
        #[arg(help = "The index.json file of a registry pack, in place of the recorded one")]
        #[arg(long)]
        registry: Option<PathBuf>,
        #[arg(help = "Keep this workspace's version of files changed on both sides")]
        #[arg(long)]
        keep_local: bool,
        #[arg(help = "Accept an update that widens what a pass reads or works on")]
        #[arg(long)]
        accept_reads: bool,
        #[arg(help = "Accept a registry entry that now names another repository or owner")]
        #[arg(long)]
        accept_origin: bool,
        #[command(flatten)]
        pick: super::WorkspacePick,
    },
    #[command(about = "Delete an installed pack")]
    Remove {
        #[arg(help = "The pack's name")]
        name: String,
        #[arg(help = "Remove a pack that has no origin.json")]
        #[arg(long)]
        force: bool,
        #[command(flatten)]
        pick: super::WorkspacePick,
    },
}

pub fn run(command: Command) -> Result<ExitCode> {
    match command {
        Command::Check { dir } => check(&dir),
        Command::Test { dir, case } => test(&dir, case.as_deref()),
        Command::StubModel {
            reply,
            log,
            system_prompt,
        } => stub_model(&reply, &log, &system_prompt),
        Command::List { pick } => list(&pick),
        Command::Diff {
            name,
            git_ref,
            registry,
            pick,
        } => diff(&name, git_ref, registry, &pick),
        Command::Update {
            name,
            git_ref,
            registry,
            keep_local,
            accept_reads,
            accept_origin,
            pick,
        } => update(
            &name,
            UpdateOptions { git_ref, registry },
            Flags {
                keep_local,
                accept_reads,
                accept_origin,
            },
            &pick,
        ),
        Command::Remove { name, force, pick } => remove(&name, force, &pick),
    }
}

fn check(dir: &std::path::Path) -> Result<ExitCode> {
    let (pack, skipped) = match files::read_dir(dir) {
        Ok(read) => read,
        Err(err) => {
            println!("error {}", escape(&err.to_string()));
            return Ok(ExitCode::FAILURE);
        }
    };
    for path in &skipped {
        println!("skipped {}", escape(path));
    }
    let result = validate::validate(&pack);
    for error in &result.errors {
        println!("error {}", escape(error));
    }
    for warning in &result.warnings {
        println!("warning {}", escape(warning));
    }
    if !result.is_ok() {
        return Ok(ExitCode::FAILURE);
    }
    if let Some(manifest) = &result.manifest {
        println!("ok {} {}", manifest.name, manifest.version);
    }
    Ok(ExitCode::SUCCESS)
}

fn stub_model(
    reply: &std::path::Path,
    log: &std::path::Path,
    system_prompt: &str,
) -> Result<ExitCode> {
    let mut stdin = String::new();
    std::io::stdin()
        .read_to_string(&mut stdin)
        .context("reading stdin")?;
    println!(
        "{}",
        testing::stub_model(reply, log, system_prompt, &stdin)?
    );
    Ok(ExitCode::SUCCESS)
}

fn test(dir: &std::path::Path, only: Option<&str>) -> Result<ExitCode> {
    let pack = match files::read_dir(dir) {
        Ok((pack, _skipped)) => pack,
        Err(err) => {
            println!("error {}", escape(&err.to_string()));
            return Ok(ExitCode::FAILURE);
        }
    };
    let result = validate::validate(&pack);
    for error in &result.errors {
        println!("error {}", escape(error));
    }
    let Some(manifest) = result.manifest.as_ref().filter(|_| result.is_ok()) else {
        return Ok(ExitCode::FAILURE);
    };
    if let Some(only) = only {
        if !result.cases.iter().any(|(name, _)| name == only) {
            println!("error no case named {}", escape(only));
            return Ok(ExitCode::FAILURE);
        }
    }
    let exe = std::env::current_exe().context("finding the cyber executable")?;
    let stub = [
        exe.to_string_lossy().into_owned(),
        "packs".to_owned(),
        "stub-model".to_owned(),
    ];
    let mut failed = false;
    for (name, case) in &result.cases {
        if only.is_some_and(|only| only != name) {
            continue;
        }
        let label = format!("{}/{name}", manifest.name);
        let failures = match testing::run_case(&pack, name, case, &stub) {
            Ok(outcome) => outcome.failures,
            Err(err) => vec![err.to_string()],
        };
        if failures.is_empty() {
            println!("ok {}", escape(&label));
        }
        for failure in &failures {
            println!("FAIL {}: {}", escape(&label), escape(failure));
        }
        failed |= !failures.is_empty();
    }
    Ok(if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn list(pick: &super::WorkspacePick) -> Result<ExitCode> {
    let (_, workspace) = load_recovered_in(pick)?;
    for pack in install::list(&workspace)? {
        println!(
            "{} {} {} {}",
            escape(&pack.name),
            pack.version
                .as_deref()
                .map_or_else(|| "-".to_owned(), escape),
            pack.state,
            pack.source
                .as_deref()
                .map_or_else(|| "-".to_owned(), escape)
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn print_plan(plan: &UpdatePlan) {
    for line in plan.lines() {
        println!("{line}");
    }
    print!("{}", escape_block(&plan.diff));
}

fn diff(
    name: &str,
    git_ref: Option<String>,
    registry: Option<PathBuf>,
    pick: &super::WorkspacePick,
) -> Result<ExitCode> {
    let (_, workspace) = load_recovered_in(pick)?;
    let options = UpdateOptions { git_ref, registry };
    let plan = install::plan_update(&workspace, name, &options, &GitOptions::HTTPS)?;
    if plan.up_to_date {
        println!("{name} is up to date");
    } else {
        print_plan(&plan);
    }
    Ok(ExitCode::SUCCESS)
}

fn update(
    name: &str,
    options: UpdateOptions,
    flags: Flags,
    pick: &super::WorkspacePick,
) -> Result<ExitCode> {
    let (config, workspace) = super::load_recovered_for_write_in(pick)?;
    print_schedule_warning();
    let plan = install::plan_update(&workspace, name, &options, &GitOptions::HTTPS)?;
    let up_to_date = plan.up_to_date;
    if !up_to_date {
        print_plan(&plan);
    }
    let report = install::apply_update(&config, &workspace, plan, flags)?;
    for line in &report.lines {
        println!("{line}");
    }
    Ok(if report.updated || up_to_date {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn remove(name: &str, force: bool, pick: &super::WorkspacePick) -> Result<ExitCode> {
    let (_, workspace) = super::load_recovered_for_write_in(pick)?;
    install::remove(&workspace, name, force)?;
    println!("removed .cyber/packs/{name}/");
    Ok(ExitCode::SUCCESS)
}
