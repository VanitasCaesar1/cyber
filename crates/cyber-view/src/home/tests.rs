use super::*;

use std::path::Path;

use cyber_core::adapters::Role;
use cyber_core::index::{Index, SessionSource, Turn};
use cyber_core::records::Tool;
use time::format_description::well_known::Rfc3339;
use time::macros::datetime;

fn turn(ordinal: u32, role: Role, ts: &str, text: &str) -> Turn {
    Turn {
        ordinal,
        role,
        ts: OffsetDateTime::parse(ts, &Rfc3339).unwrap(),
        tool_name: None,
        text: cyber_core::redact::redact(text),
    }
}

fn put(
    index: &mut Index,
    root: &Path,
    id: &str,
    profile: &str,
    project: &str,
    title: &str,
    turns: &[Turn],
) {
    let dir = root.join(format!(".claude{profile}/projects/-{project}"));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{id}.jsonl"));
    let head = serde_json::json!({
        "type": "user",
        "message": {"content": "start"},
        "entrypoint": "cli",
        "cwd": format!("/synthetic/{project}"),
        "sessionId": id,
    });
    let name = format!(
        r#"{{"type":"custom-title","customTitle":{},"sessionId":"{id}"}}"#,
        serde_json::Value::from(title)
    );
    std::fs::write(&path, format!("{name}\n{head}\n")).unwrap();
    index
        .replace_session(
            &SessionSource {
                id,
                tool: Tool::ClaudeCode,
                transcript_path: &path,
                file_hash: id,
            },
            turns,
        )
        .unwrap();
}

const LIMIT: &str = "You've hit your 5-hour limit · resets 2:50pm (Australia/Darwin)";
const SIGNED_OUT: &str = "Failed to authenticate: this login reached its time limit and cannot be renewed. Run `claude auth login` to sign in again.";

fn week() -> (tempfile::TempDir, Rollup) {
    use Role::{Assistant, User};
    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    let mut index = Index::open(root, true).unwrap();
    put(&mut index, root, "ledger-1", "", "widgets", "Ledger: phase 2 import + phase 3 reports", &[
        turn(0, User, "2026-03-03T18:00:00Z", "Build the ledger import, then the reports."),
        turn(1, User, "2026-03-03T20:58:00Z", "Delegated task node:delegated-task:x (Ledger: phase 3 reports) [failed]: Claude API rate limit reached. Try again later."),
        turn(2, Assistant, "2026-03-03T21:00:00Z", LIMIT),
    ]);
    put(
        &mut index,
        root,
        "ledger-2",
        "-work",
        "widgets",
        "Ledger: phase 3 reports finish",
        &[
            turn(
                0,
                User,
                "2026-03-03T22:00:00Z",
                "You are resuming ledger work that a rate limit interrupted. Finish the reports.",
            ),
            turn(
                1,
                Assistant,
                "2026-03-03T23:00:00Z",
                "**Done.** The reports render; PR #9 is merged.",
            ),
        ],
    );
    put(
        &mut index,
        root,
        "docs-1",
        "",
        "gadgets",
        "Docs site: search box",
        &[
            turn(
                0,
                User,
                "2026-03-03T23:00:00Z",
                "Add a search box to the docs site.",
            ),
            turn(1, Assistant, "2026-03-03T23:30:00Z", LIMIT),
        ],
    );
    put(
        &mut index,
        root,
        "vat-1",
        "",
        "widgets",
        "Billing: VAT rounding",
        &[
            turn(0, User, "2026-03-02T04:00:00Z", "Round VAT per line."),
            turn(1, Assistant, "2026-03-02T06:00:00Z", LIMIT),
        ],
    );
    put(
        &mut index,
        root,
        "lone-1",
        "",
        "lonely",
        "Lonely: export to CSV",
        &[
            turn(0, User, "2026-03-02T04:30:00Z", "Export the list to CSV."),
            turn(1, Assistant, "2026-03-02T05:00:00Z", LIMIT),
        ],
    );
    put(
        &mut index,
        root,
        "post-1",
        "",
        "umbrella",
        "Post the launch note",
        &[
            turn(0, User, "2026-03-03T20:30:00Z", "Post the launch note."),
            turn(1, Assistant, "2026-03-03T20:30:05Z", SIGNED_OUT),
        ],
    );
    put(
        &mut index,
        root,
        "brief-1",
        "-work",
        "umbrella",
        "Morning brief",
        &[
            turn(0, User, "2026-03-04T00:00:00Z", "Write the morning brief."),
            turn(1, Assistant, "2026-03-04T00:00:05Z", SIGNED_OUT),
        ],
    );
    put(
        &mut index,
        root,
        "fan-1",
        "",
        "umbrella",
        "Fan out the audit",
        &[
            turn(0, User, "2026-03-04T00:50:00Z", "Fan out the audit."),
            turn(
                1,
                User,
                "2026-03-04T01:00:00Z",
                "Delegated task node:delegated-task:y (Audit pass 2) [failed]: User not found.",
            ),
            turn(
                2,
                Assistant,
                "2026-03-04T01:01:00Z",
                "The delegate could not start.",
            ),
        ],
    );
    cyber_core::rollup::refresh(root, None, &index).unwrap();
    let rollup = Rollup::open(root).unwrap().unwrap();
    (home, rollup)
}

#[test]
fn a_stop_is_carried_on_by_a_continuing_thread() {
    let (_home, rollup) = week();
    let recent = rollup
        .sessions_in(
            datetime!(2026-02-28 20:00 UTC),
            datetime!(2026-03-04 20:00 UTC),
        )
        .unwrap();
    let facts = |id: &str| &recent.iter().find(|s| s.facts.id == id).unwrap().facts;
    let pulls = HashMap::new();
    let (stop, later) = (facts("ledger-1"), facts("ledger-2"));
    assert_eq!(
        continues(stop, stop.ending_at.unwrap(), later, &pulls),
        Some("a continuing title")
    );
    assert_eq!(
        continues(later, later.last_turn.unwrap(), stop, &pulls),
        None
    );
    let docs = facts("docs-1");
    assert_eq!(
        continues(docs, docs.ending_at.unwrap(), later, &pulls),
        None
    );
    assert!(!same_work(
        "Phase 6: packs and registry",
        "Phase 4 baseline + Phase 5 desktop app",
        None
    ));
    assert!(same_work(
        "Round 1: Phase 4 eval + Phase 5 design",
        "Phase 4 baseline + Phase 5 desktop app",
        None
    ));
    assert!(same_work(
        "Phases 7+9: feed and community",
        "Phases 7+9 feed + Phase 10 paid design",
        None
    ));
}
