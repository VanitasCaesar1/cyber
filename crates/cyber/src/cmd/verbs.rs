use std::process::ExitCode;

use anyhow::{bail, Result};
use cyber_core::config::{Config, Workspace};
use cyber_core::dream::validate;
use cyber_core::lessons::{self, Lesson, Status};
use time::OffsetDateTime;
use ulid::Ulid;

use super::lessons::{agent_may_decide, print_dismissed, print_kept, print_restored, undo_kept};
use super::{load_for_write, visible};

#[derive(clap::Args)]
pub struct KeepArgs {
    #[arg(help = "The lesson to keep, as the digest or `cyber lessons` lists it")]
    id: String,
    #[arg(help = "The rule's text, edited")]
    #[arg(long)]
    text: Option<String>,
    #[arg(help = "The rule's title, edited")]
    #[arg(long)]
    title: Option<String>,
    #[arg(help = "Write a machine rule into its target note too, as a workspace rule")]
    #[arg(long)]
    note: bool,
}

#[derive(clap::Args)]
pub struct DismissArgs {
    #[arg(help = "The waiting lesson to dismiss, as the digest or `cyber lessons` lists it")]
    id: String,
}

#[derive(clap::Args)]
pub struct UndoArgs {
    #[arg(help = "The lesson to take back or put back to waiting, as the digest lists it")]
    id: String,
}

enum Where {
    Waiting,
    Kept,
    Dismissed,
    Replaced(Ulid),
    Closed(String),
}

fn lesson_for(cfg: &Config, text: &str) -> Result<Lesson> {
    if text.starts_with("L-") {
        bail!(
            "{}: a teammate's shared lesson is decided with cyber lessons keep {text} or cyber lessons dismiss {text}, not with this command",
            visible(text)
        );
    }
    let id = super::parse_id(
        text,
        "lesson",
        "cyber lessons --all lists the lessons (a shared one is L- and its id)",
    )?;
    if let Ok(lesson) = lessons::get(&cfg.home, id) {
        return Ok(lesson);
    }
    if let Ok(Some(ws)) = Workspace::load_optional(cfg) {
        if validate::path(&ws, id).exists() {
            bail!(
                "{id}: this is a proposal for a note, not a lesson; cyber review marks the change it became as right (by its receipt)"
            );
        }
        if ws
            .cyber_dir()
            .join("receipts")
            .join(format!("{id}.json"))
            .exists()
        {
            bail!(
                "{id}: this is the receipt of a change to a note, not a lesson; cyber revert {id} undoes it"
            );
        }
    }
    Ok(lessons::get(&cfg.home, id)?)
}

fn locate(cfg: &Config, lesson: &Lesson) -> Where {
    if matches!(lesson.status, Status::Dismissed | Status::Kept) {
        if let Some(newer) = lesson.links.superseded_by {
            let still_kept = lessons::get(&cfg.home, newer)
                .map(|n| n.status == Status::Kept)
                .unwrap_or(true);
            if still_kept {
                return Where::Replaced(newer);
            }
        }
    }
    match &lesson.status {
        Status::Pending => Where::Waiting,
        Status::Kept => Where::Kept,
        Status::Dismissed => Where::Dismissed,
        Status::Retired => Where::Closed(match lesson.retired_reason.as_deref() {
            Some(reason) => format!("retired: {}", visible(reason)),
            None => "retired".to_owned(),
        }),
        Status::Declined | Status::Rejected => {
            let notes = lesson
                .review
                .as_ref()
                .map(|r| r.notes.trim().to_owned())
                .filter(|n| !n.is_empty());
            Where::Closed(match notes {
                Some(notes) => format!("{}: {}", lesson.status.as_str(), visible(&notes)),
                None => lesson.status.as_str().to_owned(),
            })
        }
        Status::Unknown(raw) => Where::Closed(format!(
            "in a state this cyber doesn't know: {}",
            visible(raw)
        )),
    }
}

fn workspace_to_write(cfg: &Config) -> Result<Option<Workspace>> {
    Ok(match cfg.workspace {
        Some(_) => Some(load_for_write()?.1),
        None => None,
    })
}

pub fn keep(args: KeepArgs) -> Result<ExitCode> {
    let cfg = Config::load()?;
    let lesson = lesson_for(&cfg, &args.id)?;
    let id = lesson.id;
    let shown = lesson.id.to_string();
    let state = locate(&cfg, &lesson);
    match state {
        Where::Kept => bail!("{shown}: already kept; cyber undo {shown} takes it back"),
        Where::Replaced(newer) => bail!(
            "{shown}: replaced by the rule {newer}; cyber undo {newer} takes that rule back, and then cyber keep {shown} keeps this one again"
        ),
        Where::Closed(reason) => bail!("{shown}: {reason}, so there is nothing to keep"),
        Where::Waiting | Where::Dismissed => {}
    }
    agent_may_decide(&cfg, &shown)?;
    let ws = workspace_to_write(&cfg)?;
    let now = OffsetDateTime::now_utc();
    let restored = matches!(state, Where::Dismissed);
    if restored {
        lessons::restore(&cfg, id, now)?;
    }
    let kept = lessons::keep_rule(
        &cfg,
        ws.as_ref(),
        id,
        args.title.as_deref(),
        args.text.as_deref(),
        args.note,
        now,
    );
    match kept {
        Ok(kept) => {
            print_kept(&cfg, &shown, &kept);
            Ok(ExitCode::SUCCESS)
        }
        Err(err) => {
            if restored {
                lesson.save(&cfg.home)?;
            }
            Err(err.into())
        }
    }
}

pub fn dismiss(args: DismissArgs) -> Result<ExitCode> {
    let cfg = Config::load()?;
    let lesson = lesson_for(&cfg, &args.id)?;
    let shown = lesson.id.to_string();
    match locate(&cfg, &lesson) {
        Where::Kept => bail!("{shown}: kept; cyber undo {shown} takes it back"),
        Where::Dismissed => bail!("{shown}: already dismissed"),
        Where::Replaced(newer) => {
            bail!("{shown}: already dismissed, replaced by the rule {newer}")
        }
        Where::Closed(reason) => bail!("{shown}: {reason}, so there is nothing to dismiss"),
        Where::Waiting => {}
    }
    agent_may_decide(&cfg, &shown)?;
    lessons::dismiss(&cfg, lesson.id, OffsetDateTime::now_utc())?;
    print_dismissed(lesson.id);
    Ok(ExitCode::SUCCESS)
}

pub fn undo(args: UndoArgs) -> Result<ExitCode> {
    let cfg = Config::load()?;
    let lesson = lesson_for(&cfg, &args.id)?;
    let shown = lesson.id.to_string();
    match locate(&cfg, &lesson) {
        Where::Waiting => bail!("{shown}: waiting, so there is nothing to undo"),
        Where::Replaced(newer) => bail!(
            "{shown}: replaced by the rule {newer}; cyber undo {newer} takes that rule back first"
        ),
        Where::Closed(reason) => bail!("{shown}: {reason}, so there is nothing to undo"),
        Where::Kept => {
            let line = undo_kept(&cfg, lesson.id, "cyber undo")?;
            println!("{}", visible(&line));
        }
        Where::Dismissed => {
            agent_may_decide(&cfg, &shown)?;
            lessons::restore(&cfg, lesson.id, OffsetDateTime::now_utc())?;
            print_restored(lesson.id);
        }
    }
    Ok(ExitCode::SUCCESS)
}
