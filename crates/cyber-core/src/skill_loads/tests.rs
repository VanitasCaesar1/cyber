use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use time::macros::datetime;

use super::*;

const SINCE: OffsetDateTime = datetime!(2026-12-01 00:00:00 UTC);
const IN: &str = "2026-12-10T09:00:00Z";
const OLD: &str = "2026-11-01T09:00:00Z";

fn write(root: &Path, relative: &str, lines: &[Value]) -> PathBuf {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    fs::write(&path, text).unwrap();
    path
}

fn known(names: &[&str]) -> HashSet<String> {
    names.iter().map(|s| (*s).to_owned()).collect()
}

fn user(ts: &str, content: Value) -> Value {
    json!({"type": "user", "sessionId": "s1", "timestamp": ts,
           "message": {"role": "user", "content": content}})
}

fn assistant(ts: &str, content: Value) -> Value {
    json!({"type": "assistant", "sessionId": "s1", "timestamp": ts,
           "message": {"role": "assistant", "content": content}})
}

fn skill_call(ts: &str, skill: &str) -> Value {
    assistant(
        ts,
        json!([{"type": "tool_use", "id": "t1", "name": "Skill", "input": {"skill": skill}}]),
    )
}

fn slash(ts: &str, name: &str) -> Value {
    user(
        ts,
        json!(format!(
            "<command-message>{name}</command-message>\n<command-name>/{name}</command-name>"
        )),
    )
}

fn base_directory(ts: &str, name: &str) -> Value {
    user(
        ts,
        json!([{"type": "text", "text": format!("Base directory for this skill: /home/u/.claude/skills/{name}\n\n# {name}")}]),
    )
}

fn count(loads: &Loads, skill: &str) -> (u32, u32) {
    loads
        .loads
        .iter()
        .find(|l| l.skill == skill)
        .map_or((0, 0), |l| (l.agent_loads, l.person_loads))
}

#[test]
fn claude_code_agent_and_person_loads_are_told_apart() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "proj/s1.jsonl",
        &[
            user(IN, json!("please design the page")),
            skill_call(IN, "design"),
            base_directory(IN, "design"),
            skill_call(IN, "design"),
            skill_call(IN, "feel"),
            slash(IN, "feel"),
            base_directory(IN, "feel"),
            slash(IN, "clear"),
            user(IN, json!("a normal message")),
            slash(IN, "release"),
            user(IN, json!("not a base directory message")),
            base_directory(IN, "release"),
            user(
                IN,
                json!("I typed <command-name>/design</command-name> in the middle of a message"),
            ),
            assistant(
                IN,
                json!([{"type": "tool_use", "id": "t2", "name": "Bash", "input": {"command": "ls"}}]),
            ),
        ],
    );
    let got = read_in(&[dir.path().to_path_buf()], SINCE, &known(&[]));
    assert_eq!(count(&got, "design"), (2, 0));
    assert_eq!(count(&got, "feel"), (1, 1));
    assert_eq!(count(&got, "clear"), (0, 0));
    assert_eq!(count(&got, "release"), (0, 0));
    assert_eq!(got.loads.len(), 2);
    assert_eq!((got.sessions_with_loadout, got.sessions_without), (0, 1));
    assert!(got.loads.iter().all(|l| l.loadout.is_none()));
}

#[test]
fn a_claude_code_person_load_is_a_user_text_block_too() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "proj/s1.jsonl",
        &[
            user(
                IN,
                json!([{"type": "text", "text": "<command-message>ops</command-message>\n<command-name>/ops</command-name>\n<command-args>now</command-args>"}]),
            ),
            base_directory(IN, "ops"),
        ],
    );
    let got = read_in(&[dir.path().to_path_buf()], SINCE, &known(&[]));
    assert_eq!(count(&got, "ops"), (0, 1));
}

fn exec(ts: &str, command: &str) -> Value {
    json!({"timestamp": ts, "type": "response_item", "payload": {
        "type": "function_call", "name": "exec_command", "call_id": "c1",
        "arguments": json!({"cmd": command}).to_string()}})
}

fn prompt(ts: &str, text: &str) -> Value {
    json!({"timestamp": ts, "type": "response_item", "payload": {
        "type": "message", "role": "user",
        "content": [{"type": "input_text", "text": text}]}})
}

#[test]
fn codex_agent_and_person_loads_are_told_apart() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "2026/12/10/rollout-a.jsonl",
        &[
            json!({"timestamp": IN, "type": "session_meta", "payload": {"id": "a", "timestamp": IN}}),
            prompt(
                IN,
                "use $design and then $design again, not $other or ${design} or $design_x",
            ),
            prompt(IN, "<skill>\n<name>design</name>\n$design\n</skill>"),
            prompt(IN, "# AGENTS.md instructions\nuse $design"),
            exec(IN, "cat /home/u/.agents/skills/feel/SKILL.md"),
            exec(
                IN,
                "sed -n 1,40p ~/.agents/skills/ops/SKILL.md /home/u/.agents/skills/ops/SKILL.md",
            ),
            exec(IN, "ls /home/u/.agents/skills/*/SKILL.md"),
            json!({"timestamp": IN, "type": "response_item", "payload": {
                "type": "local_shell_call", "call_id": "c2",
                "action": {"type": "exec", "command": ["bash", "-lc", "cat /x/.system/sys/SKILL.md"]}}}),
            json!({"timestamp": IN, "type": "response_item", "payload": {
                "type": "function_call", "name": "exec_command", "call_id": "c3",
                "arguments": "{\"cmd\":\"cat README.md\"}"}}),
        ],
    );
    let got = read_in(
        &[dir.path().to_path_buf()],
        SINCE,
        &known(&["design", "feel"]),
    );
    assert_eq!(count(&got, "design"), (0, 1));
    assert_eq!(count(&got, "feel"), (1, 0));
    assert_eq!(count(&got, "ops"), (1, 0));
    assert_eq!(count(&got, "sys"), (1, 0));
    assert_eq!(count(&got, "other"), (0, 0));
    assert_eq!(got.loads.len(), 4);
    assert_eq!(got.sessions_without, 1);
}

#[test]
fn only_the_window_is_counted() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "proj/old.jsonl",
        &[
            skill_call(OLD, "design"),
            slash(OLD, "feel"),
            base_directory(OLD, "feel"),
        ],
    );
    write(
        dir.path(),
        "proj/mixed.jsonl",
        &[skill_call(OLD, "design"), skill_call(IN, "release")],
    );
    let got = read_in(&[dir.path().to_path_buf()], SINCE, &known(&[]));
    assert_eq!(count(&got, "design"), (0, 0));
    assert_eq!(count(&got, "feel"), (0, 0));
    assert_eq!(count(&got, "release"), (1, 0));
    assert_eq!(got.sessions_without, 1);
}

#[test]
fn a_file_that_is_not_a_claude_code_or_codex_transcript_is_skipped() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "proj/notes.md", &[skill_call(IN, "design")]);
    write(
        dir.path(),
        "dsh/--home-x--/11111111-1111-4111-8111-111111111111/session.v4.jsonl",
        &[skill_call(IN, "design")],
    );
    fs::write(dir.path().join("proj/broken.jsonl"), "not json\n{\n").unwrap();
    let got = read_in(&[dir.path().to_path_buf()], SINCE, &known(&[]));
    assert_eq!(got, Loads::default());
}

#[test]
fn the_result_holds_skill_names_and_counts_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let secret = "sk-ant-SECRET-0123456789abcdef";
    write(
        dir.path(),
        "proj/s1.jsonl",
        &[
            user(IN, json!(format!("my key is {secret}"))),
            skill_call(IN, "design"),
        ],
    );
    let got = read_in(&[dir.path().to_path_buf()], SINCE, &known(&[]));
    assert!(!format!("{got:?}").contains(secret));
    assert_eq!(count(&got, "design"), (1, 0));
    let still: Vec<_> = fs::read_dir(dir.path().join("proj"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(still.len(), 1);
}

#[test]
fn loads_from_several_sessions_add_up_and_are_sorted() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "p/a.jsonl",
        &[skill_call(IN, "zed"), skill_call(IN, "alpha")],
    );
    write(
        dir.path(),
        "p/b.jsonl",
        &[
            skill_call(IN, "alpha"),
            slash(IN, "alpha"),
            base_directory(IN, "alpha"),
        ],
    );
    let got = read_in(&[dir.path().to_path_buf()], SINCE, &known(&[]));
    let order: Vec<&str> = got.loads.iter().map(|l| l.skill.as_str()).collect();
    assert_eq!(order, ["alpha", "zed"]);
    assert_eq!(count(&got, "alpha"), (2, 1));
    assert_eq!(got.sessions_without, 2);
}

fn count_in(loads: &Loads, skill: &str, loadout: Option<&str>) -> (u32, u32) {
    loads
        .loads
        .iter()
        .find(|l| l.skill == skill && l.loadout.as_deref() == loadout)
        .map_or((0, 0), |l| (l.agent_loads, l.person_loads))
}

#[test]
fn loads_are_grouped_by_the_loadout_the_hook_log_names_for_the_session() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "proj/s1.jsonl",
        &[skill_call(IN, "design"), skill_call(IN, "feel")],
    );
    write(
        dir.path(),
        "proj/s2.jsonl",
        &[
            json!({"type": "assistant", "sessionId": "s2", "timestamp": IN,
                   "message": {"role": "assistant", "content": [
                       {"type": "tool_use", "id": "t", "name": "Skill", "input": {"skill": "design"}}]}}),
        ],
    );
    write(
        dir.path(),
        "2026/12/10/rollout-a.jsonl",
        &[
            json!({"timestamp": IN, "type": "session_meta", "payload": {"id": "a", "timestamp": IN}}),
            exec(IN, "cat /home/u/.agents/skills/ops/SKILL.md"),
        ],
    );
    write(
        dir.path(),
        "2026/12/10/rollout-b.jsonl",
        &[
            json!({"timestamp": IN, "type": "session_meta", "payload": {"id": "b", "timestamp": IN}}),
            exec(IN, "cat /home/u/.agents/skills/ops/SKILL.md"),
        ],
    );
    let loadouts: HashMap<String, String> = [
        ("s1".to_owned(), "web".to_owned()),
        ("codex-a".to_owned(), "ops".to_owned()),
    ]
    .into_iter()
    .collect();
    let got = read_in_with(&[dir.path().to_path_buf()], SINCE, &known(&[]), &loadouts);
    assert_eq!(count_in(&got, "design", Some("web")), (1, 0));
    assert_eq!(count_in(&got, "feel", Some("web")), (1, 0));
    assert_eq!(count_in(&got, "design", None), (1, 0));
    assert_eq!(count_in(&got, "ops", Some("ops")), (1, 0));
    assert_eq!(count_in(&got, "ops", None), (1, 0));
    assert_eq!(got.sessions_with_loadout, 2);
    assert_eq!(got.sessions_without, 2);
}

#[test]
fn without_a_hook_log_entry_every_load_has_no_loadout() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "proj/s1.jsonl", &[skill_call(IN, "design")]);
    let got = read_in(&[dir.path().to_path_buf()], SINCE, &known(&[]));
    assert_eq!(count_in(&got, "design", None), (1, 0));
    assert_eq!(got.sessions_with_loadout, 0);
    assert_eq!(got.sessions_without, 1);
}

#[test]
fn an_installed_skill_counts_as_the_skill_without_its_loadout_prefix() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "proj/s1.jsonl",
        &[
            skill_call(IN, "loadout-web:feel"),
            skill_call(IN, "feel"),
            skill_call(IN, "cyber:status"),
            slash(IN, "loadout-web:frontend"),
            base_directory(IN, "frontend"),
        ],
    );
    let got = read_in(&[dir.path().to_path_buf()], SINCE, &known(&[]));
    assert_eq!(count(&got, "feel"), (2, 0));
    assert_eq!(count(&got, "frontend"), (0, 1));
    assert_eq!(count(&got, "cyber:status"), (1, 0));
    assert_eq!(count(&got, "loadout-web:feel"), (0, 0));
}
