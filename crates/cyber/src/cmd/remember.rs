use std::process::ExitCode;

use anyhow::Result;
use cyber_core::accept;
use cyber_core::config::{self, Config, Workspace};
use cyber_core::lessons::remember::{self, Done, LogLine, Outcome, Refusal, Request};
use cyber_core::lessons::Scope;
use cyber_core::scope;
use serde_json::json;
use time::OffsetDateTime;

#[derive(clap::Args)]
pub struct Args {
    #[arg(help = "The rule for future sessions, in one or two sentences")]
    #[arg(long)]
    rule: String,
    #[arg(help = "The person's own words, exactly as they typed them in this session")]
    #[arg(long)]
    quote: String,
    #[arg(help = "A short title for the rule [default: the rule itself]")]
    #[arg(long)]
    title: Option<String>,
    #[arg(
        help = "Keep the rule for every project on this machine, not only this workspace or repository"
    )]
    #[arg(long)]
    machine: bool,
    #[arg(help = "Print one JSON object")]
    #[arg(long)]
    json: bool,
}

struct Shown {
    outcome: &'static str,
    id: Option<String>,
    title: Option<String>,
    reason: Option<String>,
    undo: Option<String>,
    line: String,
}

pub fn run(args: Args) -> Result<ExitCode> {
    let now = OffsetDateTime::now_utc();
    let (shown, code, log) = match attempt(&args, now) {
        Ok((done, session)) => {
            let shown = settled(&done);
            let log = LogLine {
                at: now,
                session,
                outcome: done.outcome.logged().to_owned(),
                reason: done.reason.clone(),
                lesson: Some(done.lesson.id),
                review_ms: done.review_ms,
            };
            (shown, ExitCode::SUCCESS, Some(log))
        }
        Err((refusal, session)) => {
            let reason = refusal.to_string();
            let log = LogLine {
                at: now,
                session,
                outcome: "refused".to_owned(),
                reason: Some(reason.clone()),
                lesson: None,
                review_ms: None,
            };
            let shown = Shown {
                outcome: "refused",
                id: None,
                title: None,
                line: format!("refused: {}", super::one_line(&reason)),
                reason: Some(reason),
                undo: None,
            };
            (shown, ExitCode::FAILURE, Some(log))
        }
    };
    if let (Some(log), Ok(config)) = (log, Config::load()) {
        remember::append_log(&config.home, &log);
    }
    if args.json {
        println!(
            "{}",
            json!({
                "outcome": shown.outcome,
                "id": shown.id,
                "title": shown.title,
                "reason": shown.reason,
                "undo": shown.undo,
            })
        );
    } else {
        println!("{}", shown.line);
    }
    Ok(code)
}

fn settled(done: &Done) -> Shown {
    let id = done.lesson.id.to_string();
    let title = super::one_line(&done.lesson.title);
    match done.outcome {
        Outcome::Kept => {
            let undo = format!("cyber undo {id}");
            Shown {
                outcome: "kept",
                line: format!("kept: {title} ({undo})"),
                id: Some(id),
                title: Some(title),
                reason: None,
                undo: Some(undo),
            }
        }
        Outcome::Waiting => {
            let reason = done.reason.clone().unwrap_or_default();
            Shown {
                outcome: "waiting",
                line: format!("waiting: {title} ({})", super::one_line(&reason)),
                id: Some(id),
                title: Some(title),
                reason: Some(reason),
                undo: None,
            }
        }
        Outcome::Checking => Shown {
            outcome: "waiting",
            line: format!("waiting for its check: {title}"),
            id: Some(id),
            title: Some(title),
            reason: Some("waiting for its check".to_owned()),
            undo: None,
        },
    }
}

type Failure = (Refusal, String);

fn attempt(args: &Args, now: OffsetDateTime) -> std::result::Result<(Done, String), Failure> {
    let fail = |r: Refusal, session: &str| (r, session.to_owned());
    if accept::agent_marker(|k| std::env::var(k).ok()).is_none() {
        return Err(fail(Refusal::NoAgent, ""));
    }
    let (session, agent) =
        remember::session_of(|k| std::env::var(k).ok()).map_err(|r| fail(r, ""))?;
    if remember::sandboxed(|k| std::env::var(k).ok()) {
        return Err(fail(Refusal::Sandboxed, &session));
    }
    let config = Config::load().map_err(|e| fail(Refusal::Failed(e.to_string()), &session))?;
    let folder = std::env::current_dir().unwrap_or_default();
    let resolved = scope::resolve(
        &scope::canonical_workspaces(&config),
        &folder,
        config::user_home().as_deref(),
    );
    let workspace = config
        .workspaces
        .iter()
        .find(|e| {
            resolved.workspace.is_some()
                && std::fs::canonicalize(&e.path).ok().as_deref() == resolved.workspace.as_deref()
        })
        .or_else(|| config.workspaces.iter().find(|e| e.from_key))
        .and_then(|e| Workspace::load_entry(&config, e).ok())
        .filter(|w| w.check_can_write().is_ok());
    let served = resolved.workspace.is_some() && workspace.is_some();
    let repository = match &resolved.at {
        scope::Where::Repository(key) if resolved.workspace.is_none() => Some(key.key()),
        _ => None,
    };
    let scope = if args.machine {
        Scope::Machine
    } else if served {
        Scope::Workspace
    } else if repository.is_some() {
        Scope::Repository
    } else {
        Scope::Machine
    };
    let request = Request {
        rule: &args.rule,
        quote: &args.quote,
        title: args.title.as_deref(),
        scope,
        repository: repository.as_deref(),
        repo_root: resolved.checkout.as_deref(),
        session: &session,
        agent,
        deadline: remember::review_deadline(),
    };
    let done =
        remember::run(&config, workspace.as_ref(), &request, now).map_err(|r| fail(r, &session))?;
    Ok((done, session))
}
