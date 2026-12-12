use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{bail, Context};
use cyber_core::config::default_model_command;
use cyber_core::loadouts::first_party::{installed_form, Rules};
use cyber_core::packs::files::read_dir;
use cyber_core::packs::registry::Entry;
use cyber_core::packs::review::{
    review, review_loadout, LoadoutReviewRequest, ReviewRequest, LOADOUT_REVIEWER,
};
use cyber_core::packs::validate;
use cyber_core::records::Verdict;

use crate::check::{fetch_pin, load_settings};
use cyber_core::packs::escape;

#[derive(clap::Args)]
pub struct Args {
    #[arg(help = "The entry's name in registry/packs/")]
    #[arg(required_unless_present_any = ["entry", "loadout"])]
    #[arg(conflicts_with_all = ["entry", "loadout"])]
    pub name: Option<String>,
    #[arg(help = "An entry file, in place of a name")]
    #[arg(long, conflicts_with = "loadout")]
    pub entry: Option<PathBuf>,
    #[arg(help = "A first-party loadout's folder, such as loadouts/web, in place of a name")]
    #[arg(long)]
    pub loadout: Option<PathBuf>,
    #[arg(help = "The reviewer's command as a JSON array of strings")]
    #[arg(long)]
    pub model_command: Option<String>,
}

pub fn run(root: &Path, args: &Args) -> anyhow::Result<ExitCode> {
    let settings = load_settings(root)?;
    if let Some(folder) = &args.loadout {
        return run_loadout(root, folder, &settings.licenses, args);
    }
    let path = match (&args.entry, &args.name) {
        (Some(file), _) => file.clone(),
        (None, Some(name)) => root.join("registry/packs").join(format!("{name}.toml")),
        (None, None) => bail!("give an entry name or --entry <file>"),
    };
    let stem = path
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_suffix(".toml"))
        .with_context(|| format!("{}: not a <name>.toml file", path.display()))?;
    let text = fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    let entry =
        Entry::parse(stem, &text).map_err(|why| anyhow::anyhow!("{}: {why}", path.display()))?;
    let command: Vec<String> = match &args.model_command {
        Some(json) => {
            serde_json::from_str(json).context("--model-command must be a JSON array of strings")?
        }
        None => default_model_command(),
    };

    let fetched = fetch_pin(root, &settings, &entry, false)
        .map_err(|why| anyhow::anyhow!("{}: {why}", entry.name))?
        .context("the pin was not fetched")?;
    let validation = validate::validate(&fetched.files);
    if !validation.is_ok() {
        for why in &validation.errors {
            println!("error {}: {}", escape(&entry.name), escape(why));
        }
        println!(
            "{}: not reviewed, since the pack has errors",
            escape(&entry.name)
        );
        return Ok(ExitCode::FAILURE);
    }
    let source = if entry.path.is_empty() {
        entry.repo.clone()
    } else {
        format!("{}//{}", entry.repo, entry.path)
    };
    let request = ReviewRequest {
        files: &fetched.files,
        validation: &validation,
        source: &source,
        commit: Some(&entry.commit),
        repo_id: Some(entry.repo_id),
        update: None,
    };
    let home = tempfile::tempdir().context("creating a temporary cyber home")?;
    let mut cfg = cyber_core::config::Config::defaults_in(home.path());
    cfg.reviewer_command_override = Some(command.clone());
    let record = review(&cfg, &request)?;
    let saved = root
        .join("registry/reviews")
        .join(format!("{}.json", record.id));
    record.save_new(&saved)?;
    let word = match record.verdict {
        Verdict::Confirm => "confirm",
        _ => "reject",
    };
    println!("{}", saved.display());
    println!("{} {word}: {}", escape(&entry.name), escape(&record.notes));
    Ok(if record.verdict == Verdict::Confirm {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn run_loadout(
    root: &Path,
    folder: &Path,
    licenses: &[String],
    args: &Args,
) -> anyhow::Result<ExitCode> {
    let name = folder
        .file_name()
        .and_then(|n| n.to_str())
        .with_context(|| format!("{}: not a loadout folder", folder.display()))?
        .to_owned();
    let command: Vec<String> = match &args.model_command {
        Some(json) => {
            serde_json::from_str(json).context("--model-command must be a JSON array of strings")?
        }
        None => default_model_command(),
    };
    let (tree, skipped) = read_dir(folder)?;
    if !skipped.is_empty() {
        bail!(
            "{}: dot-files and origin.json are not allowed in a loadout: {}",
            folder.display(),
            skipped.join(", ")
        );
    }
    let installed = match installed_form(&name, &tree, &Rules::new(licenses)) {
        Ok(installed) => installed,
        Err(errors) => {
            for why in &errors {
                println!("error {}: {}", escape(&name), escape(why));
            }
            println!(
                "{}: not reviewed, since the loadout has errors",
                escape(&name)
            );
            return Ok(ExitCode::FAILURE);
        }
    };
    let findings = validate::scan_lines(&installed.files);
    let request = LoadoutReviewRequest {
        name: &name,
        files: &installed.files,
        findings: &findings,
        diff: None,
    };
    let home = tempfile::tempdir().context("creating a temporary cyber home")?;
    let mut cfg = cyber_core::config::Config::defaults_in(home.path());
    cfg.reviewer_command_override = Some(command);
    let record = review_loadout(&cfg, &request, LOADOUT_REVIEWER)?;
    let saved = root
        .join("loadouts/reviews")
        .join(format!("{name}-{}.json", record.pack_hash));
    record.save_new(&saved)?;
    let word = match record.verdict {
        Verdict::Confirm => "confirm",
        _ => "reject",
    };
    println!("{}", saved.display());
    println!("{} {word}: {}", escape(&name), escape(&record.notes));
    Ok(if record.verdict == Verdict::Confirm {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
