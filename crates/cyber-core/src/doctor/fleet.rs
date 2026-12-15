use std::path::Path;

use super::{clip, row, Check, Status};
use crate::fleet::managed::{self, AccountsByUid, PlistReader};
use crate::fleet::status::{self as fleet_status, CopyStatus, UnguardedToday};
use crate::fleet::unguarded::Unguarded;
use crate::hooks::{self, GuardAgent, ManagedRow};
use crate::index::Index;
use crate::packs::files::is_denied;

fn plain(text: &str) -> String {
    clip(
        &text
            .chars()
            .map(|c| if is_denied(c) { '?' } else { c })
            .collect::<String>(),
    )
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn copy_text(name: &str, copy: &CopyStatus) -> String {
    if let Some(why) = &copy.error {
        return format!("{name} copy cannot be read: {}", plain(why));
    }
    match (copy.copy_seq, copy.records) {
        (Some(seq), Some(records)) => format!(
            "{name} copy seq {seq} ({})",
            plural(records, "record", "records")
        ),
        _ => format!("{name} copy none"),
    }
}

fn biggest_reason(rows: &[Unguarded]) -> &'static str {
    let sum = |f: fn(&Unguarded) -> u64| rows.iter().map(f).sum::<u64>();
    [
        ("no_hook", sum(|u| u.no_hook)),
        ("policy", sum(|u| u.policy)),
        ("failed_ran", sum(|u| u.failed_ran)),
        ("unknown", sum(|u| u.unknown)),
    ]
    .into_iter()
    .rev()
    .max_by_key(|(_, n)| *n)
    .map_or("unknown", |(name, _)| name)
}

fn managed_text(row: &ManagedRow) -> String {
    let state = match (row.installed, row.allowed) {
        (false, _) => "not installed",
        (true, true) => "installed",
        (true, false) => "installed, off",
    };
    let mut text = format!("{} {state}, {}", row.agent, row.why);
    if row.unpinned {
        text.push_str(", unpinned");
    }
    if row.user_off {
        text.push_str(", the user's config turns hooks off");
    }
    text
}

fn unknown_under_allowed_policy(today: &UnguardedToday, managed: &[ManagedRow]) -> bool {
    let claude = GuardAgent::ClaudeCode.name();
    managed
        .iter()
        .any(|m| m.agent == claude && m.installed && m.allowed)
        && today
            .rows
            .iter()
            .any(|r| r.agent == claude && r.unguarded.unknown > 0)
}

fn unguarded_check(today: &UnguardedToday, managed: &[ManagedRow]) -> Check {
    let rows: Vec<Unguarded> = today.rows.iter().map(|r| r.unguarded).collect();
    let total: u64 = rows.iter().map(Unguarded::total).sum();
    let checked: u64 = today.rows.iter().map(|r| r.checked).sum();
    if total == 0 {
        return row(
            "fleet unguarded",
            Status::Ok,
            format!("{}: none of {checked} calls ran unguarded", today.day),
        );
    }
    let mut detail = format!(
        "{}: {total} of {checked} calls ran unguarded, mostly {}; cyber fleet status lists them",
        today.day,
        biggest_reason(&rows)
    );
    if unknown_under_allowed_policy(today, managed) {
        detail.push_str(
            "; Claude Code calls with reason unknown while the managed hooks are installed \
             and allowed: a server-managed Claude Code policy can hide Cyber's managed file; \
             check with the organisation's administrator",
        );
    }
    row("fleet unguarded", Status::Warn, detail)
}

fn summary(status: &fleet_status::Status) -> Check {
    let mut parts = Vec::new();
    let mut warn = false;
    match (&status.node, &status.node_error) {
        (_, Some(why)) => {
            warn = true;
            parts.push(format!("fleet/node.toml cannot be read: {}", plain(why)));
        }
        (Some(pins), None) => parts.push(format!(
            "node {}, {}",
            plain(&pins.node_id),
            if pins.attended {
                "attended"
            } else {
                "unattended"
            }
        )),
        (None, None) => {}
    }
    if let Some(p) = &status.primary {
        match (&p.fleet_id, &p.error) {
            (Some(id), _) => parts.push(format!("primary, fleet {}", plain(id))),
            (None, why) => {
                warn = true;
                parts.push(format!(
                    "fleet/marks.json cannot be read: {}",
                    plain(why.as_deref().unwrap_or("unknown error"))
                ));
            }
        }
    }
    if status.node.is_some() {
        warn |= status.local.error.is_some() || status.hub.error.is_some();
        parts.push(copy_text("local", &status.local));
        if status.hub.present || status.hub.error.is_some() {
            parts.push(copy_text("hub", &status.hub));
        }
    }
    row(
        "fleet",
        if warn { Status::Warn } else { Status::Ok },
        parts.join("; "),
    )
}

fn kept_out(status: &fleet_status::Status) -> Option<Check> {
    if let Some(why) = &status.rejected_error {
        return Some(row(
            "fleet kept out",
            Status::Warn,
            format!(
                "the last apply's kept-out list cannot be read: {}",
                plain(why)
            ),
        ));
    }
    if status.rejected.is_empty() {
        return None;
    }
    let list: Vec<String> = status
        .rejected
        .iter()
        .take(3)
        .map(|r| format!("seq {}: {}", r.seq, plain(&r.reason)))
        .collect();
    let more = match status.rejected.len() {
        n if n > 3 => format!(" and {} more", n - 3),
        _ => String::new(),
    };
    Some(row(
        "fleet kept out",
        Status::Warn,
        format!(
            "{} kept out of the last apply: {}{more}; cyber fleet status lists them",
            plural(status.rejected.len(), "record", "records"),
            list.join("; ")
        ),
    ))
}

pub fn checks(status: &fleet_status::Status, managed_rows: &[ManagedRow]) -> Vec<Check> {
    if status.node.is_none() && status.node_error.is_none() && status.primary.is_none() {
        return Vec::new();
    }
    let mut out = vec![summary(status)];
    out.extend(kept_out(status));
    if status.pending_marks > 0 {
        out.push(row(
            "fleet undecided",
            Status::Ok,
            format!(
                "{} waiting for an answer: cyber fleet rules pending",
                plural(status.pending_marks, "mark", "marks")
            ),
        ));
    }
    match (&status.unguarded, &status.unguarded_error) {
        (_, Some(why)) => out.push(row(
            "fleet unguarded",
            Status::Warn,
            format!("not counted: {}", plain(why)),
        )),
        (None, None) if status.node.is_some() => out.push(row(
            "fleet unguarded",
            Status::Ok,
            "not counted (no index yet; run cyber ingest)",
        )),
        (None, None) => {}
        (Some(today), None) => {
            out.push(unguarded_check(today, managed_rows));
            for m in &today.does_not_add_up {
                out.push(row(
                    "fleet count",
                    Status::Warn,
                    format!(
                        "a count that does not add up: {} ({}): {} in the transcript, {} answered",
                        plain(&m.session),
                        plain(&m.agent),
                        m.transcript_calls,
                        m.answered_calls
                    ),
                ));
            }
            if !today.unread.is_empty() {
                out.push(row(
                    "fleet unread",
                    Status::Warn,
                    format!(
                        "not read, so not counted as zero: {}",
                        plain(&today.unread.join(", "))
                    ),
                ));
            }
        }
    }
    if status.node.as_ref().is_some_and(|n| !n.attended) && !managed_rows.is_empty() {
        let bad = managed_rows
            .iter()
            .any(|r| !r.installed || !r.allowed || r.user_off);
        out.push(row(
            "fleet managed hooks",
            if bad { Status::Warn } else { Status::Ok },
            managed_rows
                .iter()
                .map(managed_text)
                .collect::<Vec<_>>()
                .join("; "),
        ));
    }
    out
}

pub fn run(
    home: &Path,
    index: Option<&Index>,
    paths: &managed::Paths,
    accounts: &dyn AccountsByUid,
    plist: &dyn PlistReader,
) -> Vec<Check> {
    let fleet = crate::fleet::paths(home);
    if !fleet.node.exists() && !fleet.marks.exists() {
        return Vec::new();
    }
    let status = fleet_status::read(home, index);
    let rows = if status.node.as_ref().is_some_and(|n| !n.attended) {
        hooks::managed_rows(paths, accounts, plist)
    } else {
        Vec::new()
    };
    checks(&status, &rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::local_apply::Rejected;
    use crate::fleet::status::{Doubtful, Pins, Primary, Status as FleetStatus};
    use crate::fleet::unguarded::UnguardedRow;

    fn blank() -> FleetStatus {
        FleetStatus {
            node: None,
            node_error: None,
            primary: None,
            local: CopyStatus::default(),
            hub: CopyStatus::default(),
            pending_marks: 0,
            rejected: Vec::new(),
            rejected_error: None,
            unguarded: None,
            unguarded_error: None,
        }
    }

    fn node(attended: bool) -> FleetStatus {
        FleetStatus {
            node: Some(Pins {
                node_id: "01J000000000000000000000N1".to_owned(),
                attended,
                org_id: None,
                hub: None,
            }),
            local: CopyStatus {
                present: true,
                copy_seq: Some(3),
                copy_hash: Some("abc".to_owned()),
                records: Some(2),
                error: None,
            },
            ..blank()
        }
    }

    fn today(agent: &str, checked: u64, unguarded: Unguarded) -> UnguardedToday {
        UnguardedToday {
            day: "2026-12-13".to_owned(),
            rows: vec![UnguardedRow {
                day: "2026-12-13".to_owned(),
                agent: agent.to_owned(),
                checked,
                unguarded,
            }],
            does_not_add_up: Vec::new(),
            unread: Vec::new(),
        }
    }

    fn named<'a>(checks: &'a [Check], name: &str) -> &'a Check {
        checks
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("{name} is missing in {checks:?}"))
    }

    fn managed(installed: bool, allowed: bool) -> ManagedRow {
        ManagedRow {
            agent: "claude-code",
            installed,
            allowed,
            why: "none",
            unpinned: false,
            user_off: false,
        }
    }

    #[test]
    fn a_plain_machine_gets_no_fleet_rows() {
        assert!(checks(&blank(), &[]).is_empty());
    }

    #[test]
    fn a_node_with_a_copy_kept_out_records_and_unguarded_calls_warns_and_names_the_commands() {
        let mut status = node(true);
        status.rejected = vec![Rejected {
            seq: 2,
            reason: "loosens a rule".to_owned(),
        }];
        status.unguarded = Some(today(
            "claude-code",
            10,
            Unguarded {
                no_hook: 1,
                policy: 4,
                failed_ran: 0,
                unknown: 0,
            },
        ));
        let rows = checks(&status, &[]);
        let head = named(&rows, "fleet");
        assert_eq!(head.status, Status::Ok);
        assert!(head.detail.contains("attended"), "{}", head.detail);
        assert!(
            head.detail.contains("local copy seq 3 (2 records)"),
            "{}",
            head.detail
        );
        let kept = named(&rows, "fleet kept out");
        assert_eq!(kept.status, Status::Warn);
        assert!(kept.detail.contains("seq 2: loosens a rule"));
        let unguarded = named(&rows, "fleet unguarded");
        assert_eq!(unguarded.status, Status::Warn);
        assert!(unguarded.detail.contains("5 of 10"), "{}", unguarded.detail);
        assert!(unguarded.detail.contains("mostly policy"));
        assert!(unguarded.detail.contains("cyber fleet status"));
        assert!(rows.iter().all(|c| c.name != "fleet managed hooks"));
    }

    #[test]
    fn a_count_that_does_not_add_up_and_unread_agents_are_warnings() {
        let mut status = node(true);
        let mut counted = today("codex", 3, Unguarded::default());
        counted.does_not_add_up = vec![Doubtful {
            session: "s1".to_owned(),
            agent: "codex".to_owned(),
            transcript_calls: 5,
            answered_calls: 3,
        }];
        counted.unread = vec!["cursor".to_owned()];
        status.unguarded = Some(counted);
        let rows = checks(&status, &[]);
        assert_eq!(named(&rows, "fleet unguarded").status, Status::Ok);
        assert_eq!(named(&rows, "fleet count").status, Status::Warn);
        assert!(named(&rows, "fleet unread").detail.contains("cursor"));
    }

    #[test]
    fn a_primary_with_undecided_marks_gets_a_note_naming_the_command() {
        let mut status = blank();
        status.primary = Some(Primary {
            fleet_id: Some("01J000000000000000000000F1".to_owned()),
            error: None,
        });
        status.pending_marks = 2;
        let rows = checks(&status, &[]);
        assert!(named(&rows, "fleet").detail.contains("primary"));
        let note = named(&rows, "fleet undecided");
        assert_eq!(note.status, Status::Ok);
        assert!(note.detail.contains("2 marks"));
        assert!(note.detail.contains("cyber fleet rules pending"));
        assert!(rows.iter().all(|c| c.name != "fleet unguarded"));
    }

    #[test]
    fn an_unattended_node_shows_the_managed_rows_and_names_a_server_policy_for_unknown_calls() {
        let mut status = node(false);
        status.unguarded = Some(today(
            "claude-code",
            4,
            Unguarded {
                unknown: 2,
                ..Unguarded::default()
            },
        ));
        let rows = checks(&status, &[managed(true, true)]);
        assert_eq!(named(&rows, "fleet managed hooks").status, Status::Ok);
        let unguarded = named(&rows, "fleet unguarded");
        assert!(
            unguarded
                .detail
                .contains("a server-managed Claude Code policy can hide Cyber's managed file"),
            "{}",
            unguarded.detail
        );
        let off = checks(&status, &[managed(true, false)]);
        assert_eq!(named(&off, "fleet managed hooks").status, Status::Warn);
        assert!(!named(&off, "fleet unguarded")
            .detail
            .contains("server-managed Claude Code policy"));
    }
}
