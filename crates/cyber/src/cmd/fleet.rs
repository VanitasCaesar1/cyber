use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{anyhow, Result};
use cyber_core::adapters::transcript_roots;
use cyber_core::index::Index;
use cyber_core::rollup::Rollup;
use cyber_core::usage::{self, Snapshot};
use cyber_view::fleet::{self, Fleet, State};
use serde_json::json;
use time::{OffsetDateTime, UtcOffset};

use super::fleet_admin as admin;
use super::fleet_hooks;
use super::{load_history, visible};

#[derive(clap::Args)]
#[command(args_conflicts_with_subcommands = true)]
pub struct Args {
    #[command(subcommand)]
    command: Option<Command>,
    #[arg(help = "Print one JSON object")]
    #[arg(long)]
    json: bool,
}

#[derive(clap::Subcommand)]
pub enum Command {
    #[command(
        about = "Write the rules and lessons you marked for the fleet to a bundle file (JSON Lines)"
    )]
    Bundle {
        #[arg(help = "The bundle file to write")]
        #[arg(long)]
        out: PathBuf,
    },
    #[command(
        about = "Decide whether a kept rule or lesson goes to the fleet or stays on this machine (needs a terminal)"
    )]
    #[command(group(clap::ArgGroup::new("answer").required(true).args(["fleet", "this_machine"])))]
    Mark {
        #[arg(
            help = "The rule or lesson: the id `cyber fleet rules pending` or `cyber lessons` shows, or enough of it to be unique"
        )]
        id: String,
        #[arg(help = "Send it to every node in the fleet")]
        #[arg(long)]
        fleet: bool,
        #[arg(help = "Keep it on this machine only")]
        #[arg(long)]
        this_machine: bool,
    },
    #[command(
        about = "Apply a bundle file as this node's local copy and install the guard and start hooks; never run as root"
    )]
    Apply {
        #[arg(help = "The bundle file (JSON Lines) that `cyber fleet bundle` wrote")]
        #[arg(required_unless_present = "remove")]
        #[arg(conflicts_with = "remove")]
        file: Option<PathBuf>,
        #[arg(
            help = "On a first apply: this node runs without a person (a sandbox, a VM, a build)"
        )]
        #[arg(long, conflicts_with_all = ["attended", "remove"])]
        unattended: bool,
        #[arg(
            help = "On a first apply: a person works on this node. Moving an unattended node to attended needs --replace"
        )]
        #[arg(long, conflicts_with = "remove")]
        attended: bool,
        #[arg(
            help = "Take loosenings and lesson changes, the other fleet's id or a changed attended pin (needs a terminal; refuses under an agent)"
        )]
        #[arg(long, conflicts_with = "remove")]
        replace: bool,
        #[arg(
            help = "Delete the local copy (fleet/local/) and nothing else (needs a terminal; refuses under an agent)"
        )]
        #[arg(long)]
        remove: bool,
    },
    #[command(
        about = "The root step for unattended nodes: install, remove and check Cyber's managed hooks"
    )]
    Hooks {
        #[command(subcommand)]
        command: fleet_hooks::Command,
    },
    #[command(about = "Rules you kept that the fleet question has not been answered for")]
    Rules {
        #[command(subcommand)]
        command: RulesCommand,
    },
    #[command(
        about = "Count the calls that ran without the guard and write the report, to a file or to stdout"
    )]
    Flush {
        #[arg(help = "Write the report to this file instead of stdout")]
        #[arg(long)]
        out: Option<PathBuf>,
    },
    #[command(
        about = "This machine's fleet standing: its pins, copies, undecided marks and unguarded calls today"
    )]
    Status {
        #[arg(help = "Print one JSON object")]
        #[arg(long)]
        json: bool,
    },
}

#[derive(clap::Subcommand)]
pub enum RulesCommand {
    #[command(about = "List the rules waiting for a fleet decision, oldest first")]
    Pending {
        #[arg(help = "Print one JSON object")]
        #[arg(long)]
        json: bool,
    },
}

#[derive(clap::Args)]
pub struct ResumeArgs {
    #[arg(
        help = "The session id or a unique prefix of it (from `cyber fleet`, `cyber ask` or `cyber show day`)"
    )]
    id: String,
    #[arg(
        help = "Resume on this Claude profile instead (`default`, `work`, …); the command copies the transcript there first, never over a file"
    )]
    #[arg(long)]
    on: Option<String>,
    #[arg(help = "Print one JSON object")]
    #[arg(long)]
    json: bool,
}

fn load() -> Result<(Fleet, UtcOffset, cyber_core::config::Config)> {
    let (config, _) = load_history()?;
    let now = OffsetDateTime::now_utc();
    let offset = usage::local_offset_at(now);
    let roots = transcript_roots(&config);
    let snap = Snapshot::read(&config.home, &roots, now, offset)?;
    let rollup = Rollup::open(&config.home).ok().flatten();
    let mut fleet = fleet::build(&fleet::Inputs {
        now,
        offset,
        roots: &roots,
        rollup: rollup.as_ref(),
        usage: &snap,
    });
    if let Some(r) = rollup.as_ref() {
        let lessons = cyber_core::lessons::list(&config.home).unwrap_or_default();
        fleet::serve_rules(&mut fleet.rows, r, &lessons);
    }
    Ok((fleet, offset, config))
}

fn hm(t: Option<OffsetDateTime>, offset: UtcOffset) -> String {
    t.map(|t| {
        let t = t.to_offset(offset);
        format!("{:02}:{:02}", t.hour(), t.minute())
    })
    .unwrap_or_else(|| "--:--".into())
}

fn state_text(s: &State, offset: UtcOffset) -> String {
    match s {
        State::Live => "live".into(),
        State::Stopped {
            reset,
            at,
            carried_on,
        } => {
            let mut t = format!("usage limit {}", hm(Some(*at), offset));
            if let Some(r) = reset {
                t.push_str(&format!(", {r}"));
            }
            if *carried_on {
                t.push_str(", carried on");
            }
            t
        }
        State::Interrupted { detail, at } => format!(
            "interrupted {}{}",
            hm(Some(*at), offset),
            detail
                .as_deref()
                .map(|d| format!(", {d}"))
                .unwrap_or_default()
        ),
        State::Finished { at } => format!("done {}", hm(Some(*at), offset)),
        State::Quiet { since } => format!("quiet since {}", hm(*since, offset)),
        State::Waiting { at, plan, .. } => format!(
            "{} {}",
            if *plan {
                "plan to approve"
            } else {
                "waiting on you"
            },
            hm(Some(*at), offset)
        ),
    }
}

pub fn run(args: Args) -> Result<ExitCode> {
    match args.command {
        None => sessions(args.json),
        Some(Command::Bundle { out }) => admin::bundle(&out),
        Some(Command::Mark {
            id,
            fleet,
            this_machine: _,
        }) => admin::mark(&id, fleet),
        Some(Command::Rules {
            command: RulesCommand::Pending { json },
        }) => admin::pending(json),
        Some(Command::Apply {
            file,
            unattended,
            attended,
            replace,
            remove,
        }) => {
            if remove {
                admin::apply_remove()
            } else {
                let attended = match (attended, unattended) {
                    (true, _) => Some(true),
                    (_, true) => Some(false),
                    _ => None,
                };
                admin::apply(
                    &file.expect("clap requires a file unless --remove"),
                    attended,
                    replace,
                )
            }
        }
        Some(Command::Hooks { command }) => fleet_hooks::run(command),
        Some(Command::Flush { out }) => admin::flush(out.as_deref()),
        Some(Command::Status { json }) => admin::status(json),
    }
}

fn sessions(json: bool) -> Result<ExitCode> {
    let (fleet, offset, config) = load()?;
    let mut out = io::stdout().lock();
    if json {
        let rooms: Vec<_> = fleet
            .headroom
            .iter()
            .map(|h| {
                json!({
                    "profile": h.profile,
                    "tool": if h.codex { "codex" } else { "claude-code" },
                    "left": h.left(),
                    "resets": h.resets(),
                    "limit": h.limit,
                    "limit_from": h.limit_from,
                    "weekly_until": h.weekly_until,
                    "window_open": !matches!(h.window, usage::WindowState::None),
                    "usable": h.usable(),
                    "last_seen": h.last_seen,
                    "five_hour": h.five.map(|l| window_json(&l)),
                    "seven_day": h.seven.map(|l| window_json(&l)),
                    "meter_stale_since": h.meter_stale,
                    "summary": fleet::room_line(h, offset),
                })
            })
            .collect();
        let v = json!({
            "headroom_note": "the client's cached usage meter where a profile has one (source \"meter\"); else an estimate from your own transcripts (source \"estimate\")",
            "use_next": fleet.use_next,
            "usage_cached": fleet.usage_cached,
            "headroom": rooms,
            "sessions": fleet.rows,
            "recent": cyber_view::night::recent::recent(&fleet, OffsetDateTime::now_utc(), offset),
        });
        writeln!(out, "{v}")?;
        return Ok(ExitCode::SUCCESS);
    }
    writeln!(
        out,
        "headroom (the client's usage meter; est. = an estimate from your own transcripts):"
    )?;
    for h in &fleet.headroom {
        let next = if fleet.use_next.as_deref() == Some(h.profile.as_str()) {
            "  ← use next"
        } else {
            ""
        };
        writeln!(
            out,
            "  {:<16} {}{next}",
            visible(&h.profile),
            visible(&fleet::room_line(h, offset))
        )?;
    }
    writeln!(out)?;
    if fleet.rows.is_empty() {
        writeln!(out, "No session today.")?;
        if let Some(day) = last_active_day(&config, offset) {
            writeln!(
                out, "{}", format_args!("The last day with one was {day}:  cyber show day {day}  (or just cyber, for its overview)"))?;
        }
    }
    for r in &fleet.rows {
        let state = if r.needs_check() {
            "check".to_owned()
        } else {
            state_text(&r.state, offset)
        };
        writeln!(
            out,
            "{:<28} {:<14} {:<12} {}  {}",
            visible(&state),
            visible(r.profile.as_deref().unwrap_or("-")),
            visible(r.project.as_deref().unwrap_or("-")),
            visible(&r.id),
            visible(&r.title)
        )?;
        if let State::Waiting { asked: Some(q), .. } = &r.state {
            writeln!(out, "{:<28} asked: {}", "", visible(q))?;
        }
        if let Some(a) = &r.activity {
            writeln!(out, "{:<28} {}", "", visible(a))?;
        }
        if let Some(line) = r.claims.line() {
            writeln!(out, "{:<28} {line}", "")?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn last_active_day(config: &cyber_core::config::Config, offset: UtcOffset) -> Option<time::Date> {
    let rollup = Rollup::open(&config.home).ok().flatten()?;
    let days = rollup.days(offset).ok()?;
    days.iter().filter(|d| d.sessions > 0).find_map(|d| d.date)
}

fn window_json(l: &usage::Left) -> serde_json::Value {
    json!({
        "left": l.frac,
        "source": match l.source {
            usage::Source::Meter => "meter",
            usage::Source::Estimate => "estimate",
        },
        "resets": l.resets_at,
        "reset_passed": l.reset_passed,
    })
}

pub fn resume(args: ResumeArgs) -> Result<ExitCode> {
    let (fleet, _, config) = load()?;
    let index = Index::open(&config.home, false).ok();
    let id = match (fleet.row(&args.id), &index) {
        (Some(_), _) => args.id.clone(),
        (None, Some(index)) => super::resolve_session(index, &args.id)?,
        (None, None) => return Err(anyhow!("no index yet; run cyber ingest")),
    };
    let other = match &args.on {
        Some(p) => Some(
            fleet
                .room(p)
                .filter(|h| !h.codex)
                .ok_or_else(|| anyhow!("no Claude profile named {p}"))?,
        ),
        None => None,
    };
    let r = match (fleet.row(&id), &index) {
        (Some(row), _) => fleet::resume(row, index.as_ref(), other),
        (None, Some(index)) => resume_indexed(&config, index, &id, other)?,
        (None, None) => None,
    }
    .ok_or_else(|| anyhow!("{id} cannot be resumed from here (a sub-agent, or an unknown tool)"))?;
    let mut out = io::stdout().lock();
    if args.json {
        writeln!(out, "{}", serde_json::to_string(&r)?)?;
    } else {
        writeln!(out, "{}", visible(&r.clipboard()))?;
    }
    Ok(ExitCode::SUCCESS)
}

fn resume_indexed(
    config: &cyber_core::config::Config,
    index: &Index,
    id: &str,
    other: Option<&usage::Headroom>,
) -> Result<Option<fleet::Resume>> {
    use cyber_core::resume::{self as r, Target};
    let Some((tool, transcript)) = index.source(id)? else {
        return Ok(None);
    };
    let origin = cyber_core::session_meta::origin(id, &tool, &transcript);
    let target = Target {
        id,
        tool: &tool,
        transcript: &transcript,
        cwd: origin.cwd.as_deref(),
    };
    let facts = Rollup::open(&config.home)
        .ok()
        .flatten()
        .and_then(|rollup| rollup.session(id).ok().flatten());
    let own = facts.as_ref().and_then(|f| f.profile());
    let (command, on) = match other.and_then(|h| h.dir.as_deref().map(|d| (h, d))) {
        Some((h, dir)) if own.as_deref() != Some(h.profile.as_str()) => {
            (r::command_on(&target, dir), Some(h.profile.clone()))
        }
        _ => (r::command(&target), own),
    };
    let Some(command) = command else {
        return Ok(None);
    };
    let title = facts
        .as_ref()
        .and_then(|f| f.title.clone())
        .or(origin.named.clone())
        .unwrap_or_else(|| id.chars().take(8).collect());
    let open = index
        .turns_for_session(id)
        .map(|t| r::open_items(&t))
        .unwrap_or_default();
    Ok(Some(fleet::Resume {
        on,
        command,
        handoff: r::handoff(
            &title,
            facts.as_ref().and_then(|f| f.asked.as_deref()),
            facts.as_ref().and_then(|f| f.outcome.as_deref()),
            &open,
        ),
    }))
}
