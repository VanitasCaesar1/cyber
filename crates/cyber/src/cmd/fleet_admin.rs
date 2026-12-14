use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{anyhow, bail, Result};
use cyber_core::accept::{self, Action, PersonConfirmed};
use cyber_core::config;
use cyber_core::fleet::local_apply::{self, Caller, Request};
use cyber_core::fleet::managed;
use cyber_core::fleet::marks::{self, FleetAnswer};
use cyber_core::fleet::pending::{self, PendingRule};
use cyber_core::fleet::status::{self, CopyStatus};
use cyber_core::fleet::Node;
use cyber_core::fleet::{bundle, unguarded};
use cyber_core::index::Index;
use serde_json::json;
use time::OffsetDateTime;

use super::fleet_hooks;
use super::visible;

const SHORT_HASH: usize = 12;

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

pub fn bundle(out: &Path) -> Result<ExitCode> {
    let home = config::home();
    if !marks::is_primary(&home) {
        bail!(
            "this machine is not a primary: nothing is marked for a fleet. Run cyber fleet mark <id> --fleet on the rule or lesson you want to share, then bundle again."
        );
    }
    let summary = bundle::write(&home, out)?;
    println!(
        "Wrote {} and {} to {} (fleet {}).",
        plural(summary.rules, "rule", "rules"),
        plural(summary.lessons, "lesson", "lessons"),
        visible(&summary.out.display().to_string()),
        visible(&summary.fleet_id)
    );
    if !summary.at_warn.is_empty() {
        println!("Set to warn, because fewer than 200 calls measured:");
        for label in &summary.at_warn {
            println!("  {}", visible(label));
        }
    }
    if !summary.skipped.is_empty() {
        println!("Left out:");
        for (what, why) in &summary.skipped {
            println!("  {}: {}", visible(what), visible(why));
        }
    }
    if !summary.removed.is_empty() {
        println!("Removed from the fleet:");
        for key in &summary.removed {
            println!("  {}", visible(&marks::short_id(key)));
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub fn mark(id: &str, fleet: bool) -> Result<ExitCode> {
    if let Some(why) = accept::person_refusal("cyber fleet mark") {
        bail!("{why}");
    }
    let home = config::home();
    let key = marks::resolve(&home, id)?;
    let answer = if fleet {
        FleetAnswer::Fleet
    } else {
        FleetAnswer::ThisMachine
    };
    if fleet {
        let target = marks::find(&home, &key)?;
        if let Some(why) = target.refusal() {
            bail!(
                "{} cannot go to the fleet: {why}. Use --this-machine to keep it here.",
                visible(&target.label())
            );
        }
    }
    let proof = PersonConfirmed::terminal_yes(Action::FleetMark {
        content_key: key,
        answer,
    })
    .map_err(|why| anyhow!("{why}"))?;
    let outcome = marks::mark(&home, &proof, OffsetDateTime::now_utc())?;
    println!(
        "{}: {}",
        visible(&outcome.label),
        if fleet {
            "goes to the fleet at the next cyber fleet bundle --out <file>"
        } else {
            "stays on this machine"
        }
    );
    if outcome.minted_fleet {
        println!(
            "This machine is now the primary of fleet {}.",
            visible(outcome.fleet_id.as_str())
        );
    }
    if let Some(why) = outcome.log_error {
        eprintln!(
            "warning: the choice was saved but not logged: {}",
            visible(&why)
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn waiting_line(p: &PendingRule) -> String {
    let waited = match p.days_waited {
        0 => "kept today".to_owned(),
        1 => "waiting 1 day".to_owned(),
        n => format!("waiting {n} days"),
    };
    match p.unattended_matches {
        Some(n) => format!("{waited}; {n} automated or sub-agent calls matched in 30 days"),
        None => waited,
    }
}

pub fn pending(json: bool) -> Result<ExitCode> {
    let home = config::home();
    let waiting = if marks::is_primary(&home) {
        let index = Index::open_read_only(&home)
            .map_err(|_| anyhow!("no index yet; run cyber ingest, then ask again"))?;
        pending::pending(&home, &index)?
    } else {
        Vec::new()
    };
    if json {
        let rows: Vec<_> = waiting
            .iter()
            .map(|p| {
                let id = marks::short_id(&p.content_key);
                json!({
                    "id": id,
                    "key": p.content_key,
                    "label": p.label,
                    "kept_at": p
                        .kept_at
                        .format(&time::format_description::well_known::Rfc3339)
                        .ok(),
                    "days_waited": p.days_waited,
                    "automated_or_subagent_matches": p.unattended_matches,
                    "mark_fleet": format!("cyber fleet mark {id} --fleet"),
                    "mark_this_machine": format!("cyber fleet mark {id} --this-machine"),
                })
            })
            .collect();
        println!("{}", json!({ "pending": rows }));
        return Ok(ExitCode::SUCCESS);
    }
    if waiting.is_empty() {
        println!("Nothing is waiting for a fleet decision.");
        return Ok(ExitCode::SUCCESS);
    }
    for p in &waiting {
        let id = marks::short_id(&p.content_key);
        println!("{}  {}", visible(&id), visible(&p.label));
        println!("    {}", waiting_line(p));
        println!(
            "    cyber fleet mark {} --fleet   or   cyber fleet mark {} --this-machine",
            visible(&id),
            visible(&id)
        );
    }
    println!("These stay on this machine until you decide.");
    Ok(ExitCode::SUCCESS)
}

fn caller(replace: bool) -> Caller {
    use std::io::IsTerminal as _;
    Caller {
        root: local_apply::is_root(),
        agent: accept::agent_marker(|name| std::env::var(name).ok())
            .map(|(var, agent)| format!("{var} is set, so {agent}")),
        terminal: std::io::stdin().is_terminal() && std::io::stdout().is_terminal(),
        person_refusal: replace
            .then(|| accept::person_refusal("cyber fleet apply --replace"))
            .flatten(),
        interactive_history: false,
    }
}

pub fn apply_remove() -> Result<ExitCode> {
    if local_apply::is_root() {
        bail!("{}", local_apply::ROOT_REFUSAL);
    }
    if let Some(why) = accept::person_refusal("cyber fleet apply --remove") {
        bail!("{why}");
    }
    let home = config::home();
    if local_apply::remove_local(&home)? {
        println!(
            "Removed the local copy ({}). fleet/node.toml and the hooks stay.",
            visible(&cyber_core::fleet::paths(&home).local.display().to_string())
        );
    } else {
        println!("There is no local copy to remove. fleet/node.toml and the hooks stay.");
    }
    let map = &managed::Paths::system().node_map;
    if let Some(note) = fleet_hooks::root_step_note(map, local_apply::current_uid()) {
        println!("{note}");
    }
    Ok(ExitCode::SUCCESS)
}

pub fn apply(file: &Path, attended: Option<bool>, replace: bool) -> Result<ExitCode> {
    let home = config::home();
    let mut who = caller(replace);
    local_apply::early_refusal(&who).map_err(|why| anyhow!("{why}"))?;
    if let Some(why) = local_apply::attended_refusal(
        &managed::Paths::system().node_map,
        local_apply::current_uid(),
        attended,
    ) {
        bail!("{why}");
    }
    let records = local_apply::read_bundle(file)?;
    let node = Node::read(&home)?;
    who.interactive_history = node.is_none() && local_apply::has_interactive_sessions(&home);
    let bundle_org = records[0].org_id.clone();
    let plan = local_apply::decide(
        node.as_ref(),
        &bundle_org,
        Request { attended, replace },
        &who,
    )
    .map_err(|why| anyhow!("{why}"))?;
    let outcome = local_apply::run(&home, &plan, node.as_ref(), records)?;
    let hash = outcome.applied.copy_hash.as_str();
    println!(
        "Applied {} as the local copy: seq {}, hash {}.",
        plural(outcome.records, "record", "records"),
        outcome.applied.copy_seq.get(),
        hash.get(..SHORT_HASH).unwrap_or(hash)
    );
    println!(
        "This node is {}{}.",
        if outcome.node.attended {
            "attended"
        } else {
            "unattended"
        },
        if outcome.first {
            format!(" (node {})", outcome.node.node_id.as_str())
        } else {
            String::new()
        }
    );
    let kept = !outcome.rejected.is_empty();
    if kept {
        println!("Kept out of this apply:");
        for row in &outcome.rejected {
            println!("  seq {}: {}", row.seq, visible(&row.reason));
        }
        println!(
            "A person can take them: cyber fleet apply {} --replace, at a terminal.",
            visible(&file.display().to_string())
        );
    }
    let mut failed = false;
    match install_hooks() {
        Ok(said) => println!("{said}"),
        Err(why) => {
            failed = true;
            eprintln!(
                "The copy is applied, but the hooks were not installed: {}",
                visible(&format!("{why:#}"))
            );
            eprintln!("Run cyber hooks install, then cyber guard install, to finish.");
        }
    }
    Ok(if failed || kept {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn install_hooks() -> Result<String> {
    let report = super::hooks::install_user_level()?;
    let guards = super::guard::install_present()?;
    let wrote = report.written.len() + report.replaced.len();
    let closed = if cyber_core::fleet::unattended(&config::home()) {
        ", failing closed"
    } else {
        ""
    };
    Ok(format!(
        "Hooks: {} written or updated, {} already in place; the guard is installed for {}{closed}.",
        wrote,
        report.unchanged.len(),
        if guards.is_empty() {
            "no agent (none found)".to_owned()
        } else {
            guards.join(", ")
        }
    ))
}

pub fn flush(out: Option<&Path>) -> Result<ExitCode> {
    let home = config::home();
    let summary = unguarded::flush(&home, out)?;
    match &summary.written {
        Some(path) => eprintln!(
            "Wrote {} for {} to {}.",
            plural(summary.rows.len(), "row", "rows"),
            plural(summary.days.len(), "day", "days"),
            visible(&path.display().to_string())
        ),
        None => {
            let mut stdout = std::io::stdout().lock();
            stdout.write_all(summary.report.as_bytes())?;
            stdout.flush()?;
        }
    }
    if !summary.mismatched.is_empty() {
        eprintln!(
            "{} have a count that does not add up: the guard answered more calls than the transcript shows. They are in the report as they are.",
            plural(summary.mismatched.len(), "session", "sessions")
        );
        for m in &summary.mismatched {
            eprintln!(
                "  {} ({}): {} in the transcript, {} answered",
                visible(&m.session),
                visible(&m.agent),
                m.transcript,
                m.answered
            );
        }
    }
    if !summary.unread.is_empty() {
        eprintln!(
            "Not read, so not counted as zero: {}.",
            visible(&summary.unread.join(", "))
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn copy_line(name: &str, copy: &CopyStatus) -> String {
    if let Some(why) = &copy.error {
        return format!("{name} copy: cannot be read: {}", visible(why));
    }
    match (copy.copy_seq, &copy.copy_hash, copy.records) {
        (Some(seq), Some(hash), Some(records)) => format!(
            "{name} copy: seq {seq}, hash {}, {}",
            hash.get(..SHORT_HASH).unwrap_or(hash),
            plural(records, "record", "records")
        ),
        _ => format!("{name} copy: none"),
    }
}

pub fn status(json: bool) -> Result<ExitCode> {
    let home = config::home();
    let index = Index::open_read_only(&home).ok();
    let report = status::read(&home, index.as_ref());
    if json {
        println!("{}", serde_json::to_string(&report)?);
        return Ok(ExitCode::SUCCESS);
    }
    match (&report.node, &report.node_error) {
        (_, Some(why)) => println!("Node: fleet/node.toml cannot be read: {}", visible(why)),
        (None, None) => println!("Node: not a node (no fleet/node.toml)"),
        (Some(pins), None) => {
            println!(
                "Node: {}, {}",
                visible(&pins.node_id),
                if pins.attended {
                    "attended"
                } else {
                    "unattended"
                }
            );
            if let Some(org) = &pins.org_id {
                println!("  fleet {}", visible(org));
            }
            if let Some(hub) = &pins.hub {
                println!("  hub {}", visible(hub));
            }
        }
    }
    match &report.primary {
        Some(primary) => match (&primary.fleet_id, &primary.error) {
            (Some(id), _) => println!("Primary: yes, fleet {}", visible(id)),
            (None, why) => println!(
                "Primary: fleet/marks.json cannot be read: {}",
                visible(why.as_deref().unwrap_or("unknown error"))
            ),
        },
        None => println!("Primary: no"),
    }
    println!("{}", copy_line("Local", &report.local));
    println!("{}", copy_line("Hub", &report.hub));
    if report.pending_marks > 0 {
        println!(
            "Undecided: {} (cyber fleet rules pending)",
            plural(report.pending_marks, "mark", "marks")
        );
    }
    if let Some(why) = &report.rejected_error {
        println!(
            "Kept out of the last apply: cannot be read: {}",
            visible(why)
        );
    } else if !report.rejected.is_empty() {
        println!("Kept out of the last apply:");
        for row in &report.rejected {
            println!("  seq {}: {}", row.seq, visible(&row.reason));
        }
    }
    match (&report.unguarded, &report.unguarded_error) {
        (_, Some(why)) => println!("Unguarded calls: not counted: {}", visible(why)),
        (None, None) => println!("Unguarded calls: not counted (no index yet; run cyber ingest)"),
        (Some(today), None) => {
            println!("Unguarded calls today ({}):", today.day);
            if today.rows.is_empty() {
                println!("  none counted");
            }
            for row in &today.rows {
                let u = &row.unguarded;
                println!(
                    "  {}: checked {}, unguarded {} (no_hook {}, policy {}, failed_ran {}, unknown {})",
                    visible(&row.agent),
                    row.checked,
                    u.total(),
                    u.no_hook,
                    u.policy,
                    u.failed_ran,
                    u.unknown
                );
            }
            for m in &today.does_not_add_up {
                println!(
                    "  a count that does not add up: {} ({}): {} in the transcript, {} answered",
                    visible(&m.session),
                    visible(&m.agent),
                    m.transcript_calls,
                    m.answered_calls
                );
            }
            if !today.unread.is_empty() {
                println!(
                    "  not read, so not counted as zero: {}",
                    visible(&today.unread.join(", "))
                );
            }
        }
    }
    for line in fleet_hooks::summary_lines() {
        println!("{}", visible(&line));
    }
    Ok(ExitCode::SUCCESS)
}
