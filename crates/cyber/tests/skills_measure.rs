#![allow(clippy::disallowed_methods)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::{json, Value};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

const CYBER: &str = env!("CARGO_BIN_EXE_cyber");

struct World {
    _dir: tempfile::TempDir,
    home: PathBuf,
    user: PathBuf,
    project: PathBuf,
}

fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let base = dir.path().canonicalize().unwrap();
        let user = base.join("user");
        let home = base.join("cyber");
        let project = base.join("project");
        fs::create_dir_all(&home).unwrap();
        fs::write(home.join("config.toml"), "exclude_roots = []\n").unwrap();
        fs::create_dir_all(&project).unwrap();
        let long = "x".repeat(1500);
        put(
            &user.join(".claude/skills/design/SKILL.md"),
            "---\nname: design\ndescription: Visual design\n---\n",
        );
        put(
            &user.join(".claude/skills/longer/SKILL.md"),
            &format!("---\nname: longer\ndescription: {long}\n---\n"),
        );
        let plugin = user.join("plugin-cache/kit");
        put(
            &plugin.join("skills/review/SKILL.md"),
            "---\ndescription: Review\n---\n",
        );
        put(
            &user.join(".claude/plugins/installed_plugins.json"),
            &format!(
                r#"{{"version": 2, "plugins": {{"kit@market": [{{"scope": "user", "installPath": "{}"}}]}}}}"#,
                plugin.display()
            ),
        );
        put(
            &user.join(".claude/settings.json"),
            "{\"enabledPlugins\": {\"kit@market\": true}}\n",
        );
        put(
            &project.join(".claude/skills/local/SKILL.md"),
            "---\ndescription: Here\n---\n",
        );
        put(
            &user.join(".agents/skills/cx/SKILL.md"),
            "---\nname: cx\ndescription: Codex one\n---\n",
        );
        World {
            _dir: dir,
            home,
            user,
            project,
        }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(CYBER)
            .args(args)
            .current_dir(&self.project)
            .env("CYBER_HOME", &self.home)
            .env("HOME", &self.user)
            .env("CODEX_HOME", self.user.join(".codex"))
            .env_remove("CLAUDE_CONFIG_DIR")
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn loadout_files(&self) {
        put(
            &self.home.join("instincts/design.toml"),
            "protocol = \"CYBER_V1\"\nskills = [\"design\", \"cx\"]\n",
        );
        put(
            &self.home.join("loadouts/web.toml"),
            "protocol = \"CYBER_V1\"\ninstincts = [\"design\"]\n",
        );
    }
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

const DESIGN: u64 = 6 + 13;
const LONGER: u64 = 6 + 1500;
const REVIEW: u64 = 6 + 6;
const LOCAL: u64 = 5 + 4;
const CX: u64 = 2 + 9;

#[test]
fn cost_counts_each_profile_and_codex_by_reason_before_any_cut() {
    let w = World::new();
    let o = w.run(&["skills", "cost", "--json"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let got: Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(
        got,
        json!({
            "v": 1,
            "profiles": [
                {
                    "agent": "claude-code",
                    "profile": "default",
                    "skills": 4,
                    "bytes": DESIGN + LONGER + REVIEW + LOCAL,
                    "hideable_bytes": DESIGN + LONGER,
                    "visible": [
                        {"why": "plugin", "skills": 1, "bytes": REVIEW},
                        {"why": "project", "skills": 1, "bytes": LOCAL},
                    ],
                    "loadout": null,
                },
                {
                    "agent": "codex",
                    "profile": "codex",
                    "skills": 1,
                    "bytes": CX,
                    "hideable_bytes": CX,
                    "visible": [],
                    "loadout": null,
                },
            ],
            "not_counted": ["Claude Code's built-in skills, which have no SKILL.md on disk"],
        })
    );
}

#[test]
fn the_text_says_bytes_are_counted_before_the_hosts_cut() {
    let w = World::new();
    let o = w.run(&["skills", "cost"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let text = out(&o);
    assert!(text.contains(&format!(
        "Claude Code (default): 4 skills, {} bytes",
        DESIGN + LONGER + REVIEW + LOCAL
    )));
    assert!(text.contains(&format!("  Cyber can hide: {} bytes", DESIGN + LONGER)));
    assert!(text.contains(&format!("  Cyber can't hide: {} bytes", REVIEW + LOCAL)));
    assert!(text.contains(&format!("    plugin: 1 skills, {REVIEW} bytes")));
    assert!(text.contains(&format!("    project: 1 skills, {LOCAL} bytes")));
    assert!(text.contains(&format!("Codex: 1 skills, {CX} bytes")));
    assert!(text.contains("before any cut the host makes"), "{text}");
    assert!(
        text.contains("Not counted: Claude Code's built-in skills"),
        "{text}"
    );
}

#[test]
fn a_loadout_adds_the_bytes_it_would_leave() {
    let w = World::new();
    w.loadout_files();
    let o = w.run(&["skills", "cost", "--loadout", "web", "--json"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let got: Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(
        got["profiles"][0]["loadout"],
        json!({"name": "web", "bytes_after": DESIGN + REVIEW + LOCAL})
    );
    assert_eq!(
        got["profiles"][1]["loadout"],
        json!({"name": "web", "bytes_after": CX})
    );
    let text = out(&w.run(&["skills", "cost", "--loadout", "web"]));
    assert!(
        text.contains(&format!(
            "  with loadout web: {} bytes, {LONGER} fewer",
            DESIGN + REVIEW + LOCAL
        )),
        "{text}"
    );
}

#[test]
fn loadout_none_is_no_loadout_and_a_bad_one_stops_with_a_line() {
    let w = World::new();
    w.loadout_files();
    let o = w.run(&["skills", "cost", "--loadout", "none", "--json"]);
    let got: Value = serde_json::from_str(&out(&o)).unwrap();
    assert!(got["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .all(|p| p["loadout"].is_null()));

    let o = w.run(&["skills", "cost", "--loadout", "absent"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(err(&o), "cyber: loadout \"absent\" not found\n");
    assert_eq!(out(&o), "");

    put(
        &w.home.join("loadouts/odd.toml"),
        "protocol = \"CYBER_V1\"\ninstincts = []\nextra = 1\n",
    );
    let o = w.run(&["skills", "cost", "--loadout", "odd"]);
    assert_eq!(o.status.code(), Some(1));
    let line = err(&o);
    assert!(
        line.starts_with(&format!(
            "cyber: {}: ",
            w.home.join("loadouts/odd.toml").display()
        )) && line.contains("unknown field `extra`"),
        "{line}"
    );
    assert!(!w.home.join("logs").exists());
}

fn now() -> String {
    OffsetDateTime::now_utc().format(&Rfc3339).unwrap()
}

fn lines(path: &Path, records: &[Value]) {
    let text: String = records.iter().map(|r| format!("{r}\n")).collect();
    put(path, &text);
}

fn transcripts(w: &World) {
    let at = now();
    let user = |content: Value| {
        json!({"type": "user", "sessionId": "s1", "timestamp": at,
               "message": {"role": "user", "content": content}})
    };
    lines(
        &w.user.join(".claude/projects/p/s1.jsonl"),
        &[
            user(json!("go")),
            json!({"type": "assistant", "sessionId": "s1", "timestamp": at,
                   "message": {"role": "assistant", "content": [
                       {"type": "tool_use", "id": "t", "name": "Skill", "input": {"skill": "design"}}]}}),
            user(json!(
                "<command-message>design</command-message>\n<command-name>/design</command-name>"
            )),
            user(json!([{"type": "text", "text": "Base directory for this skill: /x/design"}])),
        ],
    );
    lines(
        &w.user.join(".codex/sessions/2026/12/10/rollout-a.jsonl"),
        &[
            json!({"timestamp": at, "type": "session_meta", "payload": {"id": "a", "timestamp": at}}),
            json!({"timestamp": at, "type": "response_item", "payload": {
                "type": "message", "role": "user",
                "content": [{"type": "input_text", "text": "run $cx please"}]}}),
            json!({"timestamp": at, "type": "response_item", "payload": {
                "type": "function_call", "name": "exec_command", "call_id": "c",
                "arguments": "{\"cmd\":\"cat ~/.agents/skills/cx/SKILL.md\"}"}}),
        ],
    );
}

#[test]
fn stats_skills_counts_agent_and_person_loads_for_both_agents() {
    let w = World::new();
    transcripts(&w);
    let o = w.run(&["stats", "skills", "--json"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let got: Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(
        got,
        json!({
            "v": 1,
            "days": 30,
            "loads": [
                {"skill": "cx", "loadout": null, "agent_loads": 1, "person_loads": 1},
                {"skill": "design", "loadout": null, "agent_loads": 1, "person_loads": 1},
            ],
            "sessions_with_loadout": 0,
            "sessions_without": 2,
        })
    );
    let text = out(&w.run(&["stats", "skills", "--days", "7"]));
    assert!(
        text.contains("skills loaded over the last 7 days"),
        "{text}"
    );
    assert!(text.contains("design"), "{text}");
    assert!(text.contains("no loadout"), "{text}");
    assert!(!w.home.join("index.sqlite").exists());
}

#[test]
fn stats_skills_days_is_one_to_365() {
    let w = World::new();
    for bad in ["0", "366", "x"] {
        let o = w.run(&["stats", "skills", "--days", bad]);
        assert_eq!(o.status.code(), Some(2), "{bad}");
        assert!(err(&o).contains("--days"), "{}", err(&o));
    }
    for good in ["1", "365"] {
        let o = w.run(&["stats", "skills", "--days", good, "--json"]);
        assert_eq!(o.status.code(), Some(0), "{good}: {}", err(&o));
    }
}
