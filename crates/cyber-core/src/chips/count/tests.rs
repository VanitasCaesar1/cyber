//! The chip counts, on synthetic logs and transcripts only.

use std::fs;
use std::path::PathBuf;

use serde_json::{json, Value};
use time::macros::datetime;

use super::*;
use crate::adapters::Role;
use crate::hook_log::ChipVia;
use crate::index::{SessionSource, Turn};
use crate::records::Tool;
use crate::redact::redact;

const SINCE: OffsetDateTime = datetime!(2026-12-01 00:00:00 UTC);
const UNTIL: OffsetDateTime = datetime!(2026-12-08 00:00:00 UTC);

fn at(day: u8, hour: u8) -> OffsetDateTime {
    datetime!(2026-12-01 00:00:00 UTC)
        .replace_day(day)
        .unwrap()
        .replace_hour(hour)
        .unwrap()
}

fn home() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

/// A hook-log line of `event` for `session`.
fn log(
    home: &Path,
    session: &str,
    when: OffsetDateTime,
    event: Event,
    chip: Option<(&str, &str)>,
    source: Option<&str>,
) {
    let mut run = HookRun::new(when, "claude-code", session, event);
    run.source = source.map(str::to_owned);
    if let Some((name, via)) = chip {
        run.chip = Some(name.to_owned());
        run.chip_via = Some(ChipVia::from(via));
    }
    hook_log::append(home, &run, true);
}

/// A transcript: calls with results, one minute apart from `from`.
struct Transcript {
    turns: Vec<Turn>,
    from: OffsetDateTime,
}

impl Transcript {
    fn new(from: OffsetDateTime) -> Transcript {
        Transcript {
            turns: Vec::new(),
            from,
        }
    }

    fn push(&mut self, role: Role, tool: Option<&str>, text: &str) {
        let n = self.turns.len() as u32;
        self.turns.push(Turn {
            ordinal: n,
            role,
            ts: self.from + time::Duration::minutes(i64::from(n)),
            tool_name: tool.map(str::to_owned),
            text: redact(text),
        });
    }

    fn user(mut self, text: &str) -> Transcript {
        self.push(Role::User, None, text);
        self
    }

    fn call(mut self, tool: &str, input: Value, result: &str) -> Transcript {
        self.push(Role::Tool, Some(tool), &format!("{tool} {input}"));
        self.push(Role::Tool, Some(tool), result);
        self
    }

    fn mcp(self, tool: &str, name: &str, result: &str) -> Transcript {
        self.call(tool, json!({ "name": name }), result)
    }

    fn bash(self, command: &str, result: &str) -> Transcript {
        self.call("Bash", json!({ "command": command }), result)
    }

    fn store(self, home: &Path, id: &str) {
        let mut index = Index::open(home, true).unwrap();
        let path = PathBuf::from(format!("/synthetic/{id}.jsonl"));
        index
            .replace_session(
                &SessionSource {
                    id,
                    tool: Tool::ClaudeCode,
                    transcript_path: &path,
                    file_hash: "0",
                },
                &self.turns,
            )
            .unwrap();
    }
}

const CRAFT: &str = "cyber chip: craft\n\n# UI work\n\nNo slop.\n";
const OPS: &str = "cyber chip: ops\n\nOperations.\n";
const MISS: &str = "cyber: no chip named crafts. Chips: craft, ops (cyber chip list).\n";

fn count(home: &Path) -> Stats {
    let index = Index::open_read_only(home).unwrap();
    stats(home, &index, SINCE, UNTIL).unwrap()
}

#[test]
fn a_session_has_the_first_chip_it_received_by_any_way() {
    let h = home();
    // Named at the first prompt, then restored: one session, `craft`.
    log(
        h.path(),
        "named",
        at(2, 9),
        Event::Prompt,
        Some(("craft", "named")),
        None,
    );
    log(
        h.path(),
        "named",
        at(2, 10),
        Event::Start,
        Some(("craft", "restored")),
        Some("compact"),
    );
    // A default.
    log(
        h.path(),
        "dflt",
        at(3, 9),
        Event::Prompt,
        Some(("ops", "default")),
        None,
    );
    // Asked only: the index, no log line.
    Transcript::new(at(3, 12))
        .user("do the thing")
        .mcp("mcp__cyber__cyber_chip", "craft", CRAFT)
        .store(h.path(), "asked");
    // The agent asked first, then a prompt named another: the ask was first.
    Transcript::new(at(4, 8))
        .user("go")
        .mcp("cyber_chip", "ops", OPS)
        .store(h.path(), "ask-first");
    log(
        h.path(),
        "ask-first",
        at(4, 9),
        Event::Prompt,
        Some(("craft", "named")),
        None,
    );

    let s = count(h.path());
    assert_eq!(
        s.sessions,
        BTreeMap::from([("craft".into(), 2), ("ops".into(), 2)])
    );
    assert_eq!(s.sessions_total, 4);
    assert_eq!(s.asked, 2);
    assert_eq!(s.stacked, 1, "ask-first asked ops and was named craft");
    assert_eq!((s.refused, s.refused_sessions, s.re_asked), (0, 0, 0));
}

#[test]
fn an_ask_is_found_through_an_absolute_path_after_cd_and_the_codex_name() {
    let h = home();
    Transcript::new(at(2, 9))
        .user("go")
        .bash(
            "cd /work/example && /Users/me/.local/bin/cyber chip show Craft",
            CRAFT,
        )
        .store(h.path(), "shell");
    // Codex names an MCP tool `mcp__<server>__<tool>` in a function call.
    let mut codex = Transcript::new(at(2, 10)).user("go");
    codex.push(
        Role::Tool,
        Some("mcp__cyber__cyber_chip"),
        "mcp__cyber__cyber_chip {\"name\":\"ops\"}",
    );
    codex.push(
        Role::Tool,
        Some("mcp__cyber__cyber_chip"),
        "cyber chip: ops\n\nOperations.\n",
    );
    codex.store(h.path(), "codex-0190-aaaa");

    let s = count(h.path());
    assert_eq!(s.asked, 2);
    assert_eq!(
        s.sessions,
        BTreeMap::from([("craft".into(), 1), ("ops".into(), 1)])
    );
}

#[test]
fn a_miss_a_lookalike_and_a_call_without_a_result_are_not_asks() {
    let h = home();
    Transcript::new(at(2, 9))
        .user("go")
        // printed a miss
        .bash("cyber chip show crafts", MISS)
        // not the command
        .bash("echo cyber chip show craft", "cyber chip show craft\n")
        .bash("cyber chip list", "craft\tUI work\nops\n")
        // an MCP call that missed
        .mcp("mcp__cyber__cyber_chip", "crafts", MISS)
        // some other tool that ends in a similar name
        .mcp("mcp__x__not_cyber_chip", "craft", CRAFT)
        .store(h.path(), "misses");
    let mut orphan = Transcript::new(at(2, 20)).user("go");
    orphan.push(
        Role::Tool,
        Some("cyber_chip"),
        "cyber_chip {\"name\":\"craft\"}",
    );
    orphan.store(h.path(), "orphan");

    let s = count(h.path());
    assert_eq!((s.asked, s.sessions_total), (0, 0));
}

#[test]
fn a_re_ask_after_compaction_counts_once_per_session() {
    let h = home();
    Transcript::new(at(2, 9))
        .user("go")
        .mcp("mcp__cyber__cyber_chip", "craft", CRAFT) // 09:01
        .user("more")
        .mcp("mcp__cyber__cyber_chip", "craft", CRAFT) // 09:04, after the compact below
        .mcp("mcp__cyber__cyber_chip", "craft", CRAFT)
        .store(h.path(), "re");
    log(
        h.path(),
        "re",
        at(2, 9) + time::Duration::minutes(3),
        Event::Start,
        None,
        Some("compact"),
    );
    // Asked twice with no compaction between: not a re-ask.
    Transcript::new(at(3, 9))
        .user("go")
        .mcp("mcp__cyber__cyber_chip", "ops", OPS)
        .mcp("mcp__cyber__cyber_chip", "ops", OPS)
        .store(h.path(), "twice");
    log(
        h.path(),
        "twice",
        at(3, 8),
        Event::Start,
        None,
        Some("compact"),
    );
    // A resume after the chip, asking a different chip: not the same chip.
    Transcript::new(at(4, 9))
        .user("go")
        .mcp("mcp__cyber__cyber_chip", "ops", OPS)
        .mcp("mcp__cyber__cyber_chip", "craft", CRAFT)
        .store(h.path(), "other");
    log(
        h.path(),
        "other",
        at(4, 9) + time::Duration::minutes(2),
        Event::Start,
        None,
        Some("resume"),
    );

    let s = count(h.path());
    assert_eq!(s.re_asked, 1);
    assert_eq!(s.asked, 7);
}

#[test]
fn misses_count_per_log_line_and_refusals_per_session_too() {
    let h = home();
    log(
        h.path(),
        "a",
        at(2, 9),
        Event::Prompt,
        Some(("craft", "named")),
        None,
    );
    log(
        h.path(),
        "a",
        at(2, 10),
        Event::Prompt,
        Some(("craft", "refused")),
        None,
    );
    log(
        h.path(),
        "a",
        at(2, 11),
        Event::Prompt,
        Some(("craft", "refused")),
        None,
    );
    log(
        h.path(),
        "b",
        at(2, 9),
        Event::Prompt,
        Some(("big", "over-cap")),
        None,
    );
    log(
        h.path(),
        "c",
        at(2, 9),
        Event::Prompt,
        Some(("empty", "unreadable")),
        None,
    );
    log(h.path(), "d", at(2, 9), Event::Prompt, None, None);
    let mut none = HookRun::new(at(2, 9), "claude-code", "d", Event::Prompt);
    none.chip_via = Some(ChipVia::NoSuchChip);
    hook_log::append(h.path(), &none, true);
    // Outside the window.
    log(
        h.path(),
        "z",
        at(1, 0) - time::Duration::hours(1),
        Event::Prompt,
        Some(("craft", "named")),
        None,
    );
    log(
        h.path(),
        "z",
        UNTIL + time::Duration::hours(1),
        Event::Prompt,
        Some(("craft", "refused")),
        None,
    );
    // Not a chip event.
    let mut other = HookRun::new(at(2, 9), "claude-code", "e", Event::SessionEnd);
    other.chip = Some("craft".into());
    other.chip_via = Some(ChipVia::Named);
    hook_log::append(h.path(), &other, true);
    Transcript::new(at(7, 0)).user("x").store(h.path(), "x");

    let s = count(h.path());
    assert_eq!(
        (
            s.refused,
            s.refused_sessions,
            s.over_cap,
            s.unreadable,
            s.no_such_chip
        ),
        (2, 1, 1, 1, 1)
    );
    assert_eq!(s.sessions, BTreeMap::from([("craft".into(), 1)]));
}

#[test]
fn a_held_out_line_is_not_a_chip_the_session_received() {
    let h = home();
    log(
        h.path(),
        "h",
        at(2, 9),
        Event::Prompt,
        Some(("craft", "held-out")),
        None,
    );
    Transcript::new(at(7, 0)).user("x").store(h.path(), "x");
    assert_eq!(count(h.path()).sessions_total, 0);
}

#[test]
fn the_json_is_the_stats_and_the_window_is_whole_seconds_in_utc() {
    let h = home();
    log(
        h.path(),
        "a",
        at(2, 9),
        Event::Prompt,
        Some(("craft", "named")),
        None,
    );
    Transcript::new(at(7, 0)).user("x").store(h.path(), "x");
    let index = Index::open_read_only(h.path()).unwrap();
    let s = stats(
        h.path(),
        &index,
        SINCE + time::Duration::milliseconds(250),
        UNTIL,
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(&s).unwrap(),
        json!({
            "since": "2026-12-01T00:00:00Z",
            "until": "2026-12-08T00:00:00Z",
            "sessions": { "craft": 1 },
            "sessions_total": 1,
            "asked": 0,
            "stacked": 0,
            "re_asked": 0,
            "refused_sessions": 0,
            "refused": 0,
            "over_cap": 0,
            "unreadable": 0,
            "no_such_chip": 0,
        })
    );
}

fn turns_of(t: Transcript) -> Vec<StoredTurn> {
    t.turns
        .iter()
        .map(|t| StoredTurn {
            ordinal: t.ordinal,
            role: match t.role {
                Role::User => "user",
                Role::Assistant => "assistant",
                Role::Tool => "tool",
            }
            .to_owned(),
            ts: t.ts.format(&Rfc3339).unwrap(),
            tool_name: t.tool_name.clone(),
            text: t.text.as_str().to_owned(),
        })
        .collect()
}

#[test]
fn a_session_chip_comes_from_the_log_then_the_ask_then_the_state() {
    let h = home();
    let plain = || Transcript::new(at(2, 8)).user("go");

    assert_eq!(session_chip(h.path(), "none", &turns_of(plain())), None);

    log(
        h.path(),
        "log",
        at(2, 9),
        Event::Prompt,
        Some(("craft", "default")),
        None,
    );
    assert_eq!(
        session_chip(h.path(), "log", &turns_of(plain())),
        Some(SessionChip {
            name: "craft".into(),
            via: How::Default
        })
    );

    let asked = turns_of(plain().mcp("cyber_chip", "ops", OPS));
    assert_eq!(
        session_chip(h.path(), "ask", &asked),
        Some(SessionChip {
            name: "ops".into(),
            via: How::Asked
        })
    );
    // Asked first (08:01), then named (09:00): the first one.
    log(
        h.path(),
        "ask",
        at(2, 9),
        Event::Prompt,
        Some(("craft", "named")),
        None,
    );
    assert_eq!(
        session_chip(h.path(), "ask", &asked).unwrap().via,
        How::Asked
    );

    // Only the chip state, kept longer than the log: named.
    let state = crate::chips::State {
        chip: Some("craft".into()),
        at: at(2, 9),
        via: None,
        from: None,
        held_out: None,
        arm: None,
    };
    state
        .save(h.path(), "stateful", &crate::hook_log::IdSource::Input)
        .unwrap();
    assert_eq!(
        session_chip(h.path(), "stateful", &turns_of(plain())),
        Some(SessionChip {
            name: "craft".into(),
            via: How::Named
        })
    );

    // A state the default wrote says `default`; a settled state names none.
    let state = crate::chips::State {
        chip: Some("ops".into()),
        at: at(2, 9),
        via: Some(crate::chips::Via::Default),
        from: None,
        held_out: None,
        arm: None,
    };
    state
        .save(h.path(), "defaulted", &crate::hook_log::IdSource::Input)
        .unwrap();
    assert_eq!(
        session_chip(h.path(), "defaulted", &turns_of(plain())),
        Some(SessionChip {
            name: "ops".into(),
            via: How::Default
        })
    );
    let settled = crate::chips::State {
        chip: None,
        at: at(2, 9),
        via: Some(crate::chips::Via::Resumed),
        from: None,
        held_out: None,
        arm: None,
    };
    settled
        .save(h.path(), "settled", &crate::hook_log::IdSource::Input)
        .unwrap();
    assert_eq!(session_chip(h.path(), "settled", &turns_of(plain())), None);
    // A state the holdout wrote, with no chip received: the withheld name.
    let held = crate::chips::State {
        chip: None,
        at: at(2, 9),
        via: Some(crate::chips::Via::HeldOut),
        from: None,
        held_out: Some("craft".into()),
        arm: Some(crate::scorecard::Arm::Holdout),
    };
    held.save(h.path(), "withheld", &crate::hook_log::IdSource::Input)
        .unwrap();
    assert_eq!(
        session_chip(h.path(), "withheld", &turns_of(plain())),
        Some(SessionChip {
            name: "craft".into(),
            via: How::HeldOut
        })
    );

    // The holdout withheld it: the withheld name, not a received chip.
    log(
        h.path(),
        "held",
        at(2, 9),
        Event::Prompt,
        Some(("craft", "held-out")),
        None,
    );
    assert_eq!(
        session_chip(h.path(), "held", &turns_of(plain())),
        Some(SessionChip {
            name: "craft".into(),
            via: How::HeldOut
        })
    );
}

/// SQLite's own scratch beside a WAL database, which any reader may make.
fn scratch(p: &Path) -> bool {
    let name = p.to_string_lossy();
    name.ends_with("-shm") || name.ends_with("-wal")
}

#[test]
fn counting_writes_nothing() {
    let h = home();
    log(
        h.path(),
        "a",
        at(2, 9),
        Event::Prompt,
        Some(("craft", "named")),
        None,
    );
    Transcript::new(at(2, 9)).user("x").store(h.path(), "x");
    let snapshot = |p: &Path| -> Vec<(PathBuf, u64)> {
        let mut out = Vec::new();
        let mut stack = vec![p.to_owned()];
        while let Some(d) = stack.pop() {
            for e in fs::read_dir(d).unwrap().flatten() {
                let m = e.metadata().unwrap();
                if m.is_dir() {
                    stack.push(e.path());
                } else {
                    out.push((e.path(), m.len()));
                }
            }
        }
        out.sort();
        out
    };
    let before = snapshot(h.path());
    count(h.path());
    let after: Vec<_> = snapshot(h.path())
        .into_iter()
        .filter(|(p, _)| !scratch(p))
        .collect();
    let before: Vec<_> = before.into_iter().filter(|(p, _)| !scratch(p)).collect();
    assert_eq!(before, after);
}
