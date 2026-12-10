//! The detectors under both names, from `fixtures/rename/`
//! (`docs/designs/rename.md`, Transcript matching and Counts across the
//! rename). Every session here is synthetic.
//!
//! `counts/hippo.json` is a session with each kind of call hippo's
//! detectors count, and `counts/expected.json` holds what they counted
//! before the rename was written. `counts/cyber.json` is its twin under the
//! new name and must count the same.

use std::fs;
use std::path::{Path, PathBuf};

use hippo_core::adapters::Role;
use hippo_core::ask::hippo_output;
use hippo_core::index::{Index, SessionSource, SessionTurn, StoredTurn, Turn};
use hippo_core::names;
use hippo_core::records::Tool;
use hippo_core::redact::redact;
use hippo_core::xray::claims::{self, Inputs};
use hippo_core::xray::searches;
use serde_json::{json, Value};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/rename");

fn read(path: &str) -> String {
    fs::read_to_string(Path::new(FIXTURES).join(path)).unwrap()
}

fn json_file(path: &str) -> Value {
    serde_json::from_str(&read(path)).unwrap()
}

/// A counts session's turns: `(role, tool, text)`.
fn session(name: &str) -> Vec<(String, Option<String>, String)> {
    json_file(&format!("counts/{name}.json"))
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            (
                t["role"].as_str().unwrap().to_owned(),
                t["tool"].as_str().map(str::to_owned),
                t["text"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn ts(ordinal: usize) -> String {
    format!("2026-11-10T10:{:02}:{:02}Z", ordinal / 60, ordinal % 60)
}

fn stored(turns: &[(String, Option<String>, String)]) -> Vec<StoredTurn> {
    turns
        .iter()
        .enumerate()
        .map(|(i, (role, tool, text))| StoredTurn {
            ordinal: i as u32,
            role: role.clone(),
            ts: ts(i),
            tool_name: tool.clone(),
            text: text.clone(),
        })
        .collect()
}

/// What the detectors count in the session `name`: its searches, the tool
/// turns that are hippo's own output (what `ask` leaves out of its sources),
/// and the claims it makes with their verdicts.
fn counts(name: &str) -> Value {
    let turns = session(name);
    let stored = stored(&turns);

    let found = searches::find(&stored, &[PathBuf::from("/work/brain")], None);
    let searches: Vec<Value> = found
        .iter()
        .map(|s| json!({"ordinal": s.ordinal, "tool": s.tool, "query": s.query, "hits": s.hits}))
        .collect();

    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let transcript = tmp.path().join("s1.jsonl");
    fs::write(&transcript, "{\"synthetic\":true}\n").unwrap();
    let mut index = Index::open(&home, true).unwrap();
    let indexed: Vec<Turn> = turns
        .iter()
        .enumerate()
        .map(|(i, (role, tool, text))| Turn {
            ordinal: i as u32,
            role: match role.as_str() {
                "user" => Role::User,
                "assistant" => Role::Assistant,
                _ => Role::Tool,
            },
            ts: OffsetDateTime::parse(&ts(i), &Rfc3339).unwrap(),
            tool_name: tool.clone(),
            text: redact(text),
        })
        .collect();
    index
        .replace_session(
            &SessionSource {
                id: "s1",
                tool: Tool::ClaudeCode,
                transcript_path: &transcript,
                file_hash: "h1",
            },
            &indexed,
        )
        .unwrap();
    let mut context = Vec::new();
    for (i, (role, tool, text)) in turns.iter().enumerate() {
        let turn = SessionTurn {
            session: "s1".to_owned(),
            ordinal: i as u32,
            role: role.clone(),
            ts: ts(i),
            tool_name: tool.clone(),
            text: text.clone(),
        };
        if hippo_output(&index, &turn).unwrap() {
            context.push(i);
        }
    }

    let claims: Vec<Value> = claims::check(&Inputs {
        turns: &stored,
        subs: &[],
        dir: Some(Path::new("/work/app")),
        notes_roots: &[PathBuf::from("/work/brain")],
    })
    .into_iter()
    .map(|c| json!({"kind": c.kind, "status": c.status.as_str(), "ordinal": c.ordinal}))
    .collect();

    json!({"searches": searches, "context": context, "claims": claims})
}

#[test]
fn a_past_session_counts_as_it_did_before_the_rename() {
    assert_eq!(
        counts("hippo"),
        json_file("counts/expected.json"),
        "the counts of a session written under the old name changed"
    );
}

#[test]
fn the_new_name_counts_what_the_old_one_does() {
    assert_eq!(counts("cyber"), counts("hippo"));
}

#[test]
fn an_mcp_call_is_counted_under_neither_name() {
    // The session's `mcp__<name>__<name>_ask` call and its result, after an
    // assistant turn so that no earlier call of its own reaches them: no
    // search and no context turn is theirs, under either name.
    for name in ["hippo", "cyber"] {
        let mcp: Vec<u64> = session(name)
            .iter()
            .enumerate()
            .filter(|(_, (_, tool, _))| tool.as_deref().is_some_and(|t| t.starts_with("mcp__")))
            .map(|(i, _)| i as u64)
            .collect();
        assert_eq!(mcp.len(), 2, "{name}: the call and its result");
        let c = counts(name);
        let ordinals = |key: &str| -> Vec<u64> {
            c[key]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.get("ordinal").unwrap_or(v).as_u64().unwrap())
                .collect()
        };
        for key in ["searches", "context"] {
            for o in &mcp {
                assert!(!ordinals(key).contains(o), "{name}: {key} holds {o}: {c}");
            }
        }
    }
}

#[test]
fn the_twins_differ_only_in_the_name() {
    let swap = |s: &str| s.replace("hippo", "cyber");
    assert_eq!(read("counts/cyber.json"), swap(&read("counts/hippo.json")));
    assert_eq!(
        read("start-block/cyber.jsonl"),
        swap(&read("start-block/hippo.jsonl"))
    );
}

#[test]
fn a_start_block_is_read_under_either_name() {
    let expected = json_file("start-block/expected.json");
    for name in ["hippo", "cyber"] {
        let path = Path::new(FIXTURES).join(format!("start-block/{name}.jsonl"));
        let block = hippo_core::xray::block(None, "claude-code", &path);
        assert_eq!(
            block.start.as_deref(),
            expected["start"].as_str(),
            "{name}: start block"
        );
        assert_eq!(
            block.prompt.as_deref(),
            expected["prompt"].as_str(),
            "{name}: prompt block"
        );
    }
}

#[test]
fn printed_lines_are_read_back_under_either_name() {
    let lines = json_file("printed-lines.json");
    for line in lines["own"].as_array().unwrap() {
        assert!(names::is_own_line(line.as_str().unwrap()), "{line}");
    }
    for line in lines["not"].as_array().unwrap() {
        assert!(!names::is_own_line(line.as_str().unwrap()), "{line}");
    }
}
