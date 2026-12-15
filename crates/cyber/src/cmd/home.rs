use std::io::{self, BufRead as _, Write as _};
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{anyhow, bail, Context as _, Result};
use cyber_core::accept::{self, Action, PersonConfirmed};
use cyber_core::config;
use cyber_core::home_merge::{self, Plan};

use super::visible;

#[derive(clap::Subcommand)]
pub enum Command {
    #[command(
        about = "Fold a second home into this one; with --dry-run, list every change and write nothing"
    )]
    Merge(MergeArgs),
}

#[derive(clap::Args)]
pub struct MergeArgs {
    #[arg(
        help = "The other home to read, a folder with a config.toml; it is never written",
        required_unless_present = "undo"
    )]
    pub source: Option<PathBuf>,
    #[arg(
        help = "List every change the merge would make, and what still points at the source; write nothing"
    )]
    #[arg(long)]
    pub dry_run: bool,
    #[arg(help = "With --dry-run: print the plan as JSON")]
    #[arg(long, requires = "dry_run")]
    pub json: bool,
    #[arg(help = "Go on without asking, from a terminal")]
    #[arg(long, conflicts_with = "dry_run")]
    pub yes: bool,
    #[arg(
        help = "The JSON of an earlier --dry-run --json: the summary then says what changed since it"
    )]
    #[arg(long, value_name = "FILE", conflicts_with = "dry_run")]
    pub against: Option<PathBuf>,
    #[arg(
        help = "Put the target back as it was before the latest merge not yet undone; name its id to check it is that one"
    )]
    #[arg(
        long,
        num_args = 0..=1,
        value_name = "MERGE_ID",
        conflicts_with_all = ["dry_run", "against", "source"]
    )]
    pub undo: Option<Option<String>>,
    #[arg(help = "With --undo: undo even when a decision changed since the merge")]
    #[arg(long, requires = "undo")]
    pub force: bool,
}

pub fn run(command: Command) -> Result<ExitCode> {
    match command {
        Command::Merge(args) => merge(args),
    }
}

fn merge(args: MergeArgs) -> Result<ExitCode> {
    if let Some(id) = &args.undo {
        return undo(id.as_deref(), args.force, args.yes);
    }
    let Some(source) = args.source else {
        bail!("name the other home to merge in");
    };
    let target = config::home();
    if args.dry_run {
        let plan = home_merge::plan(&source, &target)?;
        if args.json {
            println!("{}", plan.json());
        } else {
            print!("{}", plan.text());
        }
        return Ok(ExitCode::SUCCESS);
    }
    if let Some(why) = accept::person_refusal("cyber home merge") {
        bail!("{why}");
    }
    let earlier = match &args.against {
        Some(file) => Some(read_plan(file)?),
        None => None,
    };
    let plan = home_merge::plan(&source, &target)?;
    if plan.is_empty() {
        println!(
            "Nothing to merge: {} already has everything {} has. Nothing was changed.",
            visible(&plan.target),
            visible(&plan.source)
        );
        return Ok(ExitCode::SUCCESS);
    }
    print!("{}", plan.summary());
    if let Some(earlier) = earlier {
        print_differences(&plan, &earlier);
    }
    println!();
    println!(
        "Copy this home ({}) to another disk first. The merge saves only the files it changes, \
         in home-merge/, and Cyber makes no other copy until backup is set up.",
        visible(&plan.target)
    );
    if !args.yes {
        print!("Merge now? [y/N] ");
        if !said_yes() {
            bail!("nothing was merged");
        }
    }
    let proof = PersonConfirmed::terminal_yes(Action::HomeMerge {
        source: source.clone(),
        plan_sha256: plan.id(),
    })
    .map_err(|why| anyhow!("{why}"))?;
    let outcome = home_merge::merge(&source, &target, &plan, &proof)?;
    print_outcome(&outcome);
    Ok(ExitCode::SUCCESS)
}

fn undo(id: Option<&str>, force: bool, yes: bool) -> Result<ExitCode> {
    if let Some(why) = accept::person_refusal("cyber home merge") {
        bail!("{why}");
    }
    let target = config::home();
    let plan = home_merge::undo_plan(&target, id)?;
    for line in plan.summary() {
        println!("{}", visible(&line));
    }
    if !plan.changed.is_empty() {
        println!();
        println!("Changed since the merge:");
        for line in plan.changed_lines() {
            println!("{}", visible(&line));
        }
        if !force {
            println!();
            bail!("{}", plan.force_hint());
        }
        println!();
        println!(
            "With --force these are deleted (copied lessons and files) or overwritten with the \
             saved copy; what changed in them is lost."
        );
    }
    if !yes {
        println!();
        print!("Undo now? [y/N] ");
        if !said_yes() {
            bail!("nothing was undone");
        }
    }
    let proof = PersonConfirmed::terminal_yes(Action::HomeMergeUndo {
        merge_id: plan.id().to_owned(),
    })
    .map_err(|why| anyhow!("{why}"))?;
    let outcome = home_merge::undo(&target, Some(plan.id()), force, &proof)?;
    print_undone(&outcome);
    Ok(ExitCode::SUCCESS)
}

fn print_undone(outcome: &home_merge::UndoOutcome) {
    println!();
    println!("Undid {}.", visible(&outcome.id));
    println!(
        "  {} file(s) put back, {} file(s) deleted, {} session(s) removed from the index.",
        outcome.restored.len(),
        outcome.deleted.len(),
        outcome.sessions_deleted
    );
    if outcome.sessions_kept > 0 {
        println!(
            "  {} session(s) stay in the index: the target has read their transcripts since, so \
             the rows are its own.",
            outcome.sessions_kept
        );
    }
    if outcome.groups_cleaned > 0 {
        println!(
            "  {} group(s) lost their link to a deleted lesson; the next lessons pass drafts them again.",
            outcome.groups_cleaned
        );
    }
    println!(
        "  The saved copy stays in {}; delete it when you are sure. The source home was not touched.",
        visible(&outcome.dir.display().to_string())
    );
}

fn read_plan(file: &std::path::Path) -> Result<Plan> {
    let text = std::fs::read_to_string(file)
        .with_context(|| format!("cannot read {}", visible(&file.display().to_string())))?;
    serde_json::from_str(&text).with_context(|| {
        format!(
            "{} is not the JSON of cyber home merge --dry-run --json",
            visible(&file.display().to_string())
        )
    })
}

fn print_differences(plan: &Plan, earlier: &Plan) {
    println!();
    let differences = plan.differences_from(earlier);
    if differences.is_empty() {
        println!("The same as that dry run.");
        return;
    }
    println!("Changed since that dry run (the source's schedules may have run):");
    for d in differences {
        println!("  {}", visible(&d));
    }
}

fn said_yes() -> bool {
    let _ = io::stdout().flush();
    let mut answer = String::new();
    if io::stdin().lock().read_line(&mut answer).is_err() {
        return false;
    }
    matches!(answer.trim(), "y" | "Y" | "yes")
}

fn print_outcome(outcome: &home_merge::Outcome) {
    let m = &outcome.manifest;
    let plan = &m.plan;
    println!();
    println!("Merged {} into {}.", visible(&m.source), visible(&m.target));
    println!(
        "  {} lessons, {} kept log lines, {} guard rules, {} sessions copied; {} settings added.",
        plan.lessons_copied.len(),
        plan.kept_log_lines.len(),
        plan.guard_rules.len(),
        plan.sessions_copied.len(),
        plan.settings.iter().filter(|s| s.action == "add").count()
    );
    if !m.skipped.is_empty() {
        println!("  Left alone because they changed while the merge ran:");
        for s in &m.skipped {
            println!("    {}: {}", visible(&s.item), visible(&s.reason));
        }
    }
    for line in plan.widened_lines("Rules that now reach every session") {
        println!("{}", visible(&line));
    }
    println!();
    println!(
        "The files it changed are saved in {}. To put the target back: cyber home merge --undo",
        visible(&outcome.dir.display().to_string())
    );
    for line in plan.still_pointing_lines("Still pointing at the source:") {
        println!("{}", visible(&line));
    }
    if let Some(why) = &outcome.log_error {
        eprintln!(
            "warning: the merge is done but the write log could not be updated: {}",
            visible(why)
        );
    }
}
