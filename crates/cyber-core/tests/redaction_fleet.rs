use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use cyber_core::adapters::Role;
use cyber_core::fleet::bundle;
use cyber_core::fleet::marks::{self, Answer, Mark, Marks};
use cyber_core::fleet::unguarded::{self, Standing, Standings};
use cyber_core::guard;
use cyber_core::hooks::GuardAgent;
use cyber_core::index::{Index, SessionSource, Turn};
use cyber_core::org::common::{Time, Ulid};
use cyber_core::records::Tool;
use cyber_core::redact::redact;
use serde_json::{json, Value};
use time::macros::datetime;
use time::{Duration, OffsetDateTime};

const NOW: OffsetDateTime = datetime!(2026-12-13 09:00 UTC);

fn leaks() -> Vec<String> {
    let text = fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/redaction/leaks.txt"
    ))
    .unwrap();
    text.lines()
        .filter(|l| !l.is_empty())
        .map(|l| l.split_once(' ').map_or(l, |(_, v)| v).to_owned())
        .collect()
}

fn add_rule(home: &Path, spec: Value) {
    let table: toml::Table = toml::from_str(&toml::to_string(&spec).unwrap()).unwrap();
    guard::append_machine_rule(home, &table).unwrap();
}

fn mark_fleet(home: &Path, key: String, n: u32) {
    let mut held = Marks::load(home).unwrap().unwrap_or_else(Marks::minted);
    held.marks.insert(
        key,
        Mark {
            rule_id: Ulid::try_from(format!("01J00000000000000000000R{n:02}")).unwrap(),
            answer: Answer::Fleet,
            kept_at: Time::try_from(NOW - Duration::days(2)).unwrap(),
            version: 1,
            bundled: None,
        },
    );
    held.save(home).unwrap();
}

fn keep_lesson(home: &Path, text: &str) -> String {
    let id = ulid::Ulid::generate();
    let lesson: cyber_core::lessons::Lesson = serde_json::from_value(json!({
        "id": id.to_string(),
        "kind": "correction",
        "key": "k",
        "title": "Use pnpm",
        "rule": text,
        "target": null,
        "evidence": [],
        "seen": {"sessions": 3, "profiles": [], "first": "2026-11-10T10:00:00Z", "last": "2026-11-10T10:00:00Z"},
        "status": "kept",
        "closed_sessions": 0,
        "created": "2026-11-10T10:00:00Z",
        "updated": "2026-11-10T10:00:00Z",
        "scope": "machine"
    }))
    .unwrap();
    lesson.save(home).unwrap();
    marks::lesson_key(id)
}

fn keys(v: &Value) -> BTreeSet<&str> {
    v.as_object().unwrap().keys().map(String::as_str).collect()
}

fn set(names: &[&'static str]) -> BTreeSet<&'static str> {
    names.iter().copied().collect()
}

#[test]
fn the_bundle_leaves_out_every_fixture_secret_and_carries_only_listed_fields() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let values = leaks();
    assert!(values.len() >= 10);

    add_rule(
        home,
        json!({"command": ["git"], "args": "push.*--force", "action": "block", "reason": "No force pushes."}),
    );
    let clean = marks::machine_rules(home).remove(0);
    mark_fleet(home, marks::rule_key(&clean), 1);
    let clean_lesson = keep_lesson(home, "Use pnpm, never npm.");
    mark_fleet(home, clean_lesson, 2);

    for (n, value) in values.iter().enumerate() {
        add_rule(
            home,
            json!({
                "command": ["git"],
                "args": format!("push-{n}"),
                "action": "block",
                "reason": format!("Never {value}"),
            }),
        );
        let reason = format!("Never {value}");
        let rule = marks::machine_rules(home)
            .into_iter()
            .find(|r| r.reason.as_deref() == Some(reason.as_str()))
            .unwrap();
        mark_fleet(home, marks::rule_key(&rule), 10 + n as u32);
        let lesson = keep_lesson(home, &format!("Remember {value}"));
        mark_fleet(home, lesson, 40 + n as u32);
    }

    let out = home.join("fleet.jsonl");
    let summary = bundle::write_at(home, &out, NOW).unwrap();
    assert_eq!((summary.rules, summary.lessons), (1, 1), "{summary:?}");
    assert_eq!(summary.skipped.len(), values.len() * 2, "{summary:?}");
    for (_, why) in &summary.skipped {
        assert!(why.contains("redaction pattern"), "{why}");
    }

    let written = fs::read_to_string(&out).unwrap();
    for value in &values {
        assert!(!written.contains(value), "the bundle holds {value:?}");
    }
    let records: Vec<Value> = written
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(records.len(), 2);
    let envelope = set(&[
        "protocol",
        "id",
        "org_id",
        "kind",
        "seq",
        "version",
        "base_version",
        "written_at",
        "cyber_version",
        "min_cyber_version",
        "author",
        "deleted",
        "body",
    ]);
    let rule_fields = set(&[
        "rule_id", "action", "match", "command", "args", "unless", "repo", "reason", "measured",
    ]);
    let lesson_fields = set(&["lesson_id", "text"]);
    for record in &records {
        assert!(keys(record).is_subset(&envelope), "{}", record);
        let allowed = match record["kind"].as_str().unwrap() {
            "fleet-rule" => &rule_fields,
            "fleet-lesson" => &lesson_fields,
            other => panic!("unexpected record kind {other}"),
        };
        assert!(
            keys(&record["body"]).is_subset(allowed),
            "{}",
            record["body"]
        );
        assert!(!record.to_string().contains(home.to_str().unwrap()));
    }
}

#[test]
fn the_unguarded_report_carries_only_counts_whatever_the_transcripts_hold() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let mut index = Index::open(home, true).unwrap();
    let values = leaks();
    let now = OffsetDateTime::now_utc();
    let mut turns = vec![Turn {
        ordinal: 0,
        role: Role::User,
        ts: now,
        tool_name: None,
        text: redact(&values.join(" ")),
    }];
    for name in ["Bash", "Read"] {
        for text in [
            format!("{name} {}", json!({"command": values.join(" ")})),
            values.join(" "),
        ] {
            turns.push(Turn {
                ordinal: turns.len() as u32,
                role: Role::Tool,
                ts: now,
                tool_name: Some(name.to_owned()),
                text: redact(&text),
            });
        }
    }
    let path = "/t/s1.jsonl";
    index
        .replace_session(
            &SessionSource {
                id: "s1",
                tool: Tool::ClaudeCode,
                transcript_path: Path::new(path),
                file_hash: "h",
            },
            &turns,
        )
        .unwrap();
    let standings: Standings = GuardAgent::ALL
        .iter()
        .map(|a| (a.name(), Standing::Hooked))
        .collect();

    let out = home.join("report.jsonl");
    let summary = unguarded::flush_with(home, &index, &standings, Some(&out)).unwrap();
    let report = fs::read_to_string(&out).unwrap();
    assert_eq!(report, summary.report);
    assert!(!report.is_empty());
    for value in &values {
        assert!(!report.contains(value), "the report holds {value:?}");
    }
    for line in report.lines() {
        let row: Value = serde_json::from_str(line).unwrap();
        assert_eq!(
            keys(&row),
            set(&["kind", "day", "agent", "checked", "unguarded"])
        );
        assert_eq!(
            keys(&row["unguarded"]),
            set(&["no_hook", "policy", "failed_ran", "unknown"])
        );
        assert_eq!(row["kind"], "unguarded_count");
    }
}
