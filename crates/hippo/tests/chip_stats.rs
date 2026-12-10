//! `hippo stats chips` and the chip line of `hippo xray`
//! (`docs/designs/chips.md`, PR 6), over a synthetic hook log and index in
//! a temporary home. The real `~/.hippo` is never read or written.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use hippo_core::adapters::Role;
use hippo_core::hook_log::{self, ChipVia, Event, HookRun};
use hippo_core::index::{Index, SessionSource, Turn};
use hippo_core::records::Tool;
use hippo_core::redact::redact;
use serde_json::{json, Value};
use time::{Duration, OffsetDateTime};

/// A hippo home with a history-only configuration, and a `HOME` of its own.
struct Fixture {
    home: tempfile::TempDir,
    user_home: tempfile::TempDir,
    /// The moment every fixture time is counted back from.
    now: OffsetDateTime,
}

impl Fixture {
    fn new() -> Fixture {
        let home = tempfile::tempdir().unwrap();
        fs::write(home.path().join("config.toml"), "exclude_roots = []\n").unwrap();
        Fixture {
            home,
            user_home: tempfile::tempdir().unwrap(),
            now: OffsetDateTime::now_utc(),
        }
    }

    fn ago(&self, hours: i64) -> OffsetDateTime {
        self.now - Duration::hours(hours)
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_hippo"))
            .args(args)
            .env("HIPPO_HOME", self.home.path())
            .env("HOME", self.user_home.path())
            .env_remove("CODEX_HOME")
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("RUST_LOG")
            .output()
            .unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }

    fn log(
        &self,
        session: &str,
        hours_ago: i64,
        event: Event,
        chip: Option<(&str, &str)>,
        source: Option<&str>,
    ) {
        let mut run = HookRun::new(self.ago(hours_ago), "claude-code", session, event);
        run.source = source.map(str::to_owned);
        if let Some((name, via)) = chip {
            run.chip = Some(name.to_owned());
            run.chip_via = Some(ChipVia::from(via));
        }
        hook_log::append(self.home.path(), &run, true);
    }

    /// A transcript of `session` from `hours_ago`: `(tool, input, result)`
    /// calls, a minute apart.
    fn transcript(&self, session: &str, hours_ago: i64, calls: &[(&str, Value, &str)]) {
        let mut turns = vec![Turn {
            ordinal: 0,
            role: Role::User,
            ts: self.ago(hours_ago),
            tool_name: None,
            text: redact("start"),
        }];
        for (tool, input, result) in calls {
            for text in [format!("{tool} {input}"), (*result).to_owned()] {
                let n = turns.len() as u32;
                turns.push(Turn {
                    ordinal: n,
                    role: Role::Tool,
                    ts: self.ago(hours_ago) + Duration::minutes(i64::from(n)),
                    tool_name: Some((*tool).to_owned()),
                    text: redact(&text),
                });
            }
        }
        let mut index = Index::open(self.home.path(), true).unwrap();
        let path = PathBuf::from(format!("/synthetic/{session}.jsonl"));
        index
            .replace_session(
                &SessionSource {
                    id: session,
                    tool: Tool::ClaudeCode,
                    transcript_path: &path,
                    file_hash: "0",
                },
                &turns,
            )
            .unwrap();
    }
}

const CRAFT: &str = "hippo chip: craft\n\n# UI work\n\nNo slop.\n";
const OPS: &str = "hippo chip: ops\n\nOperations.\n";
const MISS: &str = "hippo: no chip named crafts. Chips: craft, ops (hippo chip list).\n";

fn mcp(name: &str) -> Value {
    json!({ "name": name })
}

fn bash(command: &str) -> Value {
    json!({ "command": command })
}

/// Every case the design lists, in one home.
fn seeded() -> Fixture {
    let f = Fixture::new();
    // An absolute-path `hippo` call after `cd … &&`.
    f.transcript(
        "shell",
        30,
        &[(
            "Bash",
            bash("cd /work/example && /Users/me/.local/bin/hippo chip show craft"),
            CRAFT,
        )],
    );
    // An `mcp__hippo__hippo_chip` turn.
    f.transcript("mcp", 29, &[("mcp__hippo__hippo_chip", mcp("ops"), OPS)]);
    // A Codex session: its id starts `codex-`, which the hook log shares.
    f.transcript(
        "codex-0190-aaaa",
        28,
        &[("mcp__hippo__hippo_chip", mcp("craft"), CRAFT)],
    );
    // A `show` that printed a miss, and an MCP call that missed.
    f.transcript(
        "miss",
        27,
        &[
            ("Bash", bash("hippo chip show crafts"), MISS),
            ("mcp__hippo__hippo_chip", mcp("crafts"), MISS),
        ],
    );
    // Stacked: the agent asked for ops, a prompt then named craft.
    f.transcript("stacked", 26, &[("hippo_chip", mcp("ops"), OPS)]);
    f.log("stacked", 25, Event::Prompt, Some(("craft", "named")), None);
    // Asked twice (a compaction logged before both: not a re-ask here;
    // that case has its own test).
    f.transcript(
        "reask",
        24,
        &[
            ("mcp__hippo__hippo_chip", mcp("craft"), CRAFT),
            ("mcp__hippo__hippo_chip", mcp("craft"), CRAFT),
        ],
    );
    f.log("reask", 24, Event::Start, None, Some("compact"));
    // Two refusals in one session, which was named a chip first.
    f.log("refused", 23, Event::Prompt, Some(("craft", "named")), None);
    f.log(
        "refused",
        22,
        Event::Prompt,
        Some(("craft", "refused")),
        None,
    );
    f.log(
        "refused",
        21,
        Event::Prompt,
        Some(("craft", "refused")),
        None,
    );
    f.log("big", 20, Event::Prompt, Some(("huge", "over-cap")), None);
    // A session older than the default window of 7 days.
    f.log("old", 24 * 10, Event::Prompt, Some(("ops", "named")), None);
    f
}

#[test]
fn stats_chips_counts_each_case_in_json_and_text() {
    let f = seeded();
    let json: Value = serde_json::from_str(&f.ok(&["stats", "chips", "--json"])).unwrap();
    assert_eq!(json["sessions"], json!({ "craft": 4, "ops": 2 }));
    assert_eq!(json["sessions_total"], 6);
    // shell, mcp, codex, stacked, reask x2.
    assert_eq!(json["asked"], 6);
    assert_eq!(json["stacked"], 1);
    assert_eq!(json["refused"], 2);
    assert_eq!(json["refused_sessions"], 1);
    assert_eq!(json["over_cap"], 1);
    assert_eq!(json["unreadable"], 0);
    assert_eq!(json["no_such_chip"], 0);
    for key in ["since", "until"] {
        assert!(json[key].as_str().unwrap().ends_with('Z'), "{json}");
    }

    let wide: Value =
        serde_json::from_str(&f.ok(&["stats", "chips", "--days", "30", "--json"])).unwrap();
    assert_eq!(wide["sessions"], json!({ "craft": 4, "ops": 3 }));

    let text = f.ok(&["stats", "chips"]);
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines[0].starts_with("chips over the last 7 days"), "{text}");
    assert_eq!(lines[1], "sessions with a chip  6");
    // Sorted by sessions.
    assert!(
        lines[2].starts_with("  craft") && lines[2].ends_with(" 4"),
        "{text}"
    );
    assert!(
        lines[3].starts_with("  ops") && lines[3].ends_with(" 2"),
        "{text}"
    );
    assert!(text.contains("loaded by asking      6"), "{text}");
    assert!(text.contains("refused sessions      1"), "{text}");
    assert!(text.contains("refused               2"), "{text}");
}

#[test]
fn a_re_ask_after_compaction_is_counted_and_an_early_compaction_is_not() {
    let f = Fixture::new();
    // Asked at -3h (turn 1), compacted at -3h + 2 min, asked again at +3 min.
    f.transcript(
        "reask",
        3,
        &[
            ("mcp__hippo__hippo_chip", mcp("craft"), CRAFT),
            ("mcp__hippo__hippo_chip", mcp("craft"), CRAFT),
        ],
    );
    let mut run = HookRun::new(
        f.ago(3) + Duration::minutes(2),
        "claude-code",
        "reask",
        Event::Start,
    );
    run.source = Some("compact".into());
    hook_log::append(f.home.path(), &run, true);
    // Compacted before it ever had a chip: not a re-ask.
    f.transcript("early", 2, &[("hippo_chip", mcp("ops"), OPS)]);
    f.log("early", 3, Event::Start, None, Some("resume"));

    let json: Value = serde_json::from_str(&f.ok(&["stats", "chips", "--json"])).unwrap();
    assert_eq!(json["re_asked"], 1);
    assert_eq!(json["asked"], 3);
}

#[test]
fn stats_chips_rejects_days_outside_1_to_91_and_writes_nothing() {
    let f = seeded();
    for days in ["0", "92"] {
        assert!(!f.run(&["stats", "chips", "--days", days]).status.success());
    }
    assert!(f.run(&["stats", "chips", "--days", "91"]).status.success());
    let before = listing(f.home.path());
    f.ok(&["stats", "chips", "--json"]);
    assert_eq!(listing(f.home.path()), before);
}

/// Each file under `dir` with its size, without SQLite's scratch files.
fn listing(dir: &Path) -> Vec<(PathBuf, u64)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_owned()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(d).unwrap().flatten() {
            let m = e.metadata().unwrap();
            let name = e.path().to_string_lossy().into_owned();
            if m.is_dir() {
                stack.push(e.path());
            } else if !name.ends_with("-shm") && !name.ends_with("-wal") {
                out.push((e.path(), m.len()));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn stats_chips_with_no_index_says_to_ingest() {
    let f = Fixture::new();
    let out = f.run(&["stats", "chips"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("ingest"));
}

#[test]
fn xray_prints_a_sessions_chip_and_how_it_came() {
    let f = Fixture::new();
    f.transcript("plain", 5, &[]);
    f.transcript("named", 5, &[]);
    f.log("named", 5, Event::Prompt, Some(("craft", "named")), None);
    f.transcript("asked", 5, &[("mcp__hippo__hippo_chip", mcp("ops"), OPS)]);
    f.transcript("stateful", 5, &[]);
    let state = hippo_core::chips::State {
        chip: Some("craft".into()),
        at: f.ago(5),
        via: None,
        from: None,
        held_out: None,
        arm: None,
    };
    state
        .save(f.home.path(), "stateful", &hook_log::IdSource::Input)
        .unwrap();

    for (id, line) in [
        ("plain", "chip: not recorded"),
        ("named", "chip: craft (named)"),
        ("asked", "chip: ops (asked)"),
        ("stateful", "chip: craft (named)"),
    ] {
        let text = f.ok(&["xray", id]);
        assert!(
            text.lines().any(|l| l == line),
            "{id}: wanted `{line}` in\n{text}"
        );
        // After the session's summary line, before the sections.
        let at = text.lines().position(|l| l == line).unwrap();
        assert_eq!(at, 1, "{text}");

        let json: Value = serde_json::from_str(&f.ok(&["xray", id, "--json"])).unwrap();
        match line.strip_prefix("chip: ").unwrap() {
            "not recorded" => assert!(json.get("chip").is_none(), "{json}"),
            said => {
                let (name, via) = said.split_once(" (").unwrap();
                assert_eq!(
                    json["chip"],
                    json!({ "name": name, "via": via.trim_end_matches(')') })
                );
            }
        }
    }
}
