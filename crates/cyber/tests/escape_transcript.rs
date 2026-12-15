use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::json;
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};

const HOSTILE: &str = "\u{1b}]0;PWNED\u{7}\u{1b}[2J\u{200b}\u{202e}";
const RAW: [char; 4] = ['\u{1b}', '\u{7}', '\u{202e}', '\u{200b}'];

fn cyber(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cyber"))
        .args(args)
        .current_dir(home)
        .env("HOME", home)
        .env("CYBER_HOME", home.join(".cyber"))
        .env_remove("RUST_LOG")
        .env_remove("CLAUDE_CONFIG_DIR")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn base() -> OffsetDateTime {
    static BASE: std::sync::LazyLock<OffsetDateTime> = std::sync::LazyLock::new(|| {
        (OffsetDateTime::now_utc() - Duration::days(1)).replace_time(time::macros::time!(12:00))
    });
    *BASE
}

fn day() -> String {
    base().date().to_string()
}

fn stamp(minutes: i64) -> String {
    (base() + Duration::minutes(minutes))
        .format(&Rfc3339)
        .unwrap()
}

fn user(n: u32, minutes: i64, text: &str) -> serde_json::Value {
    json!({
        "type": "user", "cwd": "/work/example", "sessionId": "hostile-1",
        "uuid": format!("00000000-0000-4000-8000-0000000000{n:02}"),
        "timestamp": stamp(minutes),
        "message": {"role": "user", "content": text},
    })
}

fn assistant(n: u32, minutes: i64, content: serde_json::Value) -> serde_json::Value {
    json!({
        "type": "assistant", "cwd": "/work/example", "sessionId": "hostile-1",
        "uuid": format!("00000000-0000-4000-8000-0000000000{n:02}"),
        "timestamp": stamp(minutes),
        "message": {"role": "assistant", "model": "synthetic-model", "content": content},
    })
}

fn home_with_hostile_transcript() -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    let project = home.path().join(".claude/projects/-work-example");
    fs::create_dir_all(&project).unwrap();
    let lines = [
        json!({"type": "summary", "summary": format!("Preview runner {HOSTILE}"), "leafUuid": "00000000-0000-4000-8000-000000000900"}),
        user(1, 0, &format!("get the preview running {HOSTILE}")),
        assistant(
            2,
            1,
            json!([{"type": "tool_use", "id": "toolu_1", "name": "Bash", "input": {
                "command": format!("runner new --keep {HOSTILE}"),
                "description": format!("Start the runner again {HOSTILE}"),
            }}]),
        ),
        assistant(
            3,
            8,
            json!([{"type": "text", "text": format!("The preview is up. {HOSTILE}")}]),
        ),
        user(
            4,
            30,
            &format!("no, stop starting the runner again and again, reuse it {HOSTILE}"),
        ),
    ];
    let body: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    fs::write(project.join("hostile-1.jsonl"), body.join("\n") + "\n").unwrap();
    let out = cyber(home.path(), &["start", "--yes"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    home
}

fn shown(home: &Path, args: &[&str]) -> String {
    let out = cyber(home, args);
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn assert_escaped(args: &[&str], text: &str) {
    assert!(
        text.contains("PWNED"),
        "{args:?} showed nothing hostile: {text}"
    );
    for c in RAW {
        assert!(
            !text.contains(c),
            "{args:?} printed U+{:04X} raw: {text:?}",
            u32::from(c)
        );
    }
}

#[test]
fn transcript_text_reaches_the_terminal_escaped() {
    let home = home_with_hostile_transcript();
    let day = day();
    for args in [
        &["recall", "preview"][..],
        &["ask", "--sources-only", "preview runner"],
        &["show", "session", "hostile-1"],
        &["xray", "hostile-1"],
        &["incidents", "--days", "14"],
        &["show", "day", &day, "--offset", "+00:00"],
        &[],
    ] {
        assert_escaped(args, &shown(home.path(), args));
    }
}

#[test]
fn json_output_carries_no_raw_control_characters() {
    let home = home_with_hostile_transcript();
    let day = day();
    for args in [
        &["recall", "--json", "preview"][..],
        &["show", "session", "hostile-1", "--json"],
        &["incidents", "--days", "14", "--json"],
        &["show", "day", &day, "--offset", "+00:00", "--json"],
    ] {
        let text = shown(home.path(), args);
        assert!(text.contains("PWNED"), "{args:?}: {text}");
        for c in ['\u{1b}', '\u{7}'] {
            assert!(!text.contains(c), "{args:?} printed U+{:04X}", u32::from(c));
        }
    }
}
