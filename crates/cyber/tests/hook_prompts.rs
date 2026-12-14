#![allow(clippy::disallowed_methods)]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{json, Value};
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};

const CYBER: &str = env!("CARGO_BIN_EXE_cyber");
const MARKERS: [&str; 12] = [
    "CLAUDECODE",
    "CLAUDE_CODE_ENTRYPOINT",
    "CODEX_SANDBOX",
    "CODEX_THREAD_ID",
    "OPENCODE",
    "OPENCODE_SESSION_ID",
    "AI_AGENT",
    "AGENT",
    "GEMINI_CLI",
    "CURSOR_AGENT",
    "COPILOT_CLI",
    "JUNIE_DATA",
];

struct World {
    _dir: tempfile::TempDir,
    user: PathBuf,
    home: PathBuf,
    ws: PathBuf,
}

fn stamp(t: OffsetDateTime) -> String {
    t.format(&Rfc3339).unwrap()
}

fn token() -> String {
    ["ghp_", "abcdefghijABCDEFGHIJ0123456789abcdef"].concat()
}

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let user = dir.path().canonicalize().unwrap().join("u");
        let ws = user.join("ws");
        fs::create_dir_all(ws.join("notes")).unwrap();
        fs::create_dir_all(user.join(".claude/projects")).unwrap();
        fs::write(
            ws.join("notes/START HERE.md"),
            "# Start here\n\nRead the protocol first.\n",
        )
        .unwrap();
        fs::write(
            ws.join("notes/Agent rules.md"),
            format!(
                "# Agent rules\n\n{}",
                "Agents read this note first.\n".repeat(4)
            ),
        )
        .unwrap();
        let w = World {
            home: user.join(".cyber"),
            user,
            ws,
            _dir: dir,
        };
        let ws = w.ws.display().to_string();
        let (ok, out) = w.run(
            &[
                "init",
                "--workspace",
                &ws,
                "--notes-dir",
                "notes",
                "--entry-note",
                "notes/START HERE.md",
            ],
            "",
            &[],
        );
        assert!(ok, "{out}");
        w
    }

    fn bare() -> World {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let user = dir.path().canonicalize().unwrap().join("u");
        fs::create_dir_all(user.join(".cyber")).unwrap();
        fs::write(user.join(".cyber/config.toml"), "").unwrap();
        World {
            home: user.join(".cyber"),
            ws: user.clone(),
            user,
            _dir: dir,
        }
    }

    fn run(&self, args: &[&str], stdin: &str, env: &[(&str, &str)]) -> (bool, String) {
        let mut cmd = Command::new(CYBER);
        cmd.env_clear();
        for marker in MARKERS {
            cmd.env_remove(marker);
        }
        let mut child = cmd
            .env("HOME", &self.user)
            .env("CYBER_HOME", &self.home)
            .env("PATH", "/usr/bin:/bin")
            .env("TZ", "UTC")
            .envs(env.iter().copied())
            .args(args)
            .current_dir(&self.user)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(stdin.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(
            !out.status.success() || out.stderr.is_empty(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        (out.status.success(), String::from_utf8(out.stdout).unwrap())
    }

    fn claude(&self, hook: &str, mut input: Value, at: Option<&Path>, env: &[(&str, &str)]) {
        input["cwd"] = at.unwrap_or(&self.ws).display().to_string().into();
        let (ok, out) = self.run(&["hook", hook], &input.to_string(), env);
        assert!(ok, "{out}");
    }

    fn say(&self, session: &str, prompt: &str) {
        self.say_at(session, prompt, None, &[]);
    }

    fn say_at(&self, session: &str, prompt: &str, at: Option<&Path>, env: &[(&str, &str)]) {
        self.claude(
            "prompt",
            json!({"session_id": session, "hook_event_name": "UserPromptSubmit", "prompt": prompt}),
            at,
            env,
        );
    }

    fn agent(&self, agent: &str, hook: &str, mut input: Value) -> String {
        if input.get("cwd").is_none() {
            input["cwd"] = self.ws.display().to_string().into();
        }
        let (ok, out) = self.run(&["hook", hook, "--agent", agent], &input.to_string(), &[]);
        assert!(ok, "{out}");
        out
    }

    fn state(&self) -> PathBuf {
        self.home.join("hook-state")
    }

    fn file(&self, id: &str) -> PathBuf {
        self.state().join(format!("{id}.prompts"))
    }

    fn entries(&self, id: &str) -> Vec<Value> {
        fs::read_to_string(self.file(id))
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    fn texts(&self, id: &str) -> Vec<String> {
        self.entries(id)
            .iter()
            .map(|e| e["text"].as_str().unwrap().to_owned())
            .collect()
    }

    fn recorded(&self) -> Vec<String> {
        let Ok(dir) = fs::read_dir(self.state()) else {
            return Vec::new();
        };
        dir.flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".prompts"))
            .collect()
    }

    fn seed_entries(&self, id: &str, entries: &[(OffsetDateTime, &str)]) {
        fs::create_dir_all(self.state()).unwrap();
        let text: String = entries
            .iter()
            .map(|(at, t)| format!("{}\n", json!({"at": stamp(*at), "text": t})))
            .collect();
        fs::write(self.file(id), text).unwrap();
    }

    fn transcript(&self, name: &str, source: &str) -> String {
        let path = self.user.join(name);
        fs::write(
            &path,
            json!({"type": "session_meta", "payload": {"cwd": self.ws.display().to_string(), "source": source}})
                .to_string()
                + "\n",
        )
        .unwrap();
        path.display().to_string()
    }
}

#[test]
fn a_typed_prompt_is_recorded_as_a_json_line() {
    let w = World::new();
    w.say("s1", "always run the linter before a commit");
    let entries = w.entries("s1");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["text"], "always run the linter before a commit");
    let at = OffsetDateTime::parse(entries[0]["at"].as_str().unwrap(), &Rfc3339).unwrap();
    assert!((OffsetDateTime::now_utc() - at).abs() < Duration::minutes(5));
    assert_eq!(entries[0].as_object().unwrap().len(), 2);
    w.say("s1", "and never push to main");
    assert_eq!(
        w.texts("s1"),
        [
            "always run the linter before a commit",
            "and never push to main"
        ]
    );
}

#[cfg(unix)]
#[test]
fn the_prompts_file_is_private() {
    use std::os::unix::fs::PermissionsExt as _;
    let w = World::new();
    w.say("s1", "always run the linter before a commit");
    let mode = fs::metadata(w.file("s1")).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn what_the_person_did_not_type_is_stripped() {
    let w = World::new();
    w.say(
        "s1",
        "use tabs here\n[Attached image \"shot.png\" is saved at: /x/y.png]",
    );
    w.say(
        "s1",
        "[Assistant quote](t3-citation://v1/a/b?text=I+will+use+spaces.&start=1&comment=remember+to+use+tabs)",
    );
    w.say(
        "s1",
        "Act as the implementation sub-agent for this task.\nfix the retry loop",
    );
    assert_eq!(
        w.texts("s1"),
        [
            "use tabs here",
            "remember to use tabs",
            "fix the retry loop"
        ]
    );
    let raw = fs::read_to_string(w.file("s1")).unwrap();
    assert!(!raw.contains("Attached image"), "{raw}");
    assert!(!raw.contains("I will use spaces"), "{raw}");
}

#[test]
fn a_relayed_prompt_is_not_recorded() {
    let w = World::new();
    for relayed in [
        "Stop hook feedback: keep going",
        "Delegated task node: build the thing",
        "Advisor: stop editing the lockfile",
        "<system-reminder>remember this</system-reminder>",
    ] {
        w.say("s1", relayed);
    }
    assert!(w.recorded().is_empty(), "{:?}", w.recorded());
    w.say("s1", "remember to use tabs");
    assert_eq!(w.texts("s1"), ["remember to use tabs"]);
}

#[test]
fn backticks_and_long_prompts_are_recorded() {
    let w = World::new();
    w.say("s1", "always run `cargo fmt` before a commit");
    let long = format!("remember this: {}", "word ".repeat(300));
    w.say("s1", &long);
    let texts = w.texts("s1");
    assert_eq!(texts[0], "always run `cargo fmt` before a commit");
    assert_eq!(texts[1], long.trim());
    let huge = "x".repeat(5_000);
    w.say("s1", &huge);
    assert_eq!(w.texts("s1")[2].chars().count(), 4_000);
}

#[test]
fn a_token_is_redacted_before_it_is_written() {
    let w = World::new();
    let t = token();
    w.say("s1", &format!("deploy with {t} and remember the order"));
    let raw = fs::read_to_string(w.file("s1")).unwrap();
    assert!(!raw.contains(&t), "{raw}");
    assert!(!raw.contains("ghp_"), "{raw}");
    assert!(raw.contains("remember the order"), "{raw}");
}

#[test]
fn the_21st_prompt_drops_the_first() {
    let w = World::new();
    for n in 0..21 {
        w.say("s1", &format!("prompt number {n}"));
    }
    let texts = w.texts("s1");
    assert_eq!(texts.len(), 20);
    assert_eq!(texts[0], "prompt number 1");
    assert_eq!(texts[19], "prompt number 20");
}

#[test]
fn an_entry_older_than_24_hours_is_dropped_on_the_next_write() {
    let w = World::new();
    let now = OffsetDateTime::now_utc();
    w.seed_entries(
        "s1",
        &[
            (now - Duration::hours(30), "from yesterday and then some"),
            (now - Duration::hours(23), "from late yesterday"),
        ],
    );
    w.say("s1", "from now");
    assert_eq!(w.texts("s1"), ["from late yesterday", "from now"]);
}

#[test]
fn automated_subagent_and_generated_id_sessions_record_nothing() {
    let w = World::new();
    w.say_at(
        "a1",
        "hello there",
        None,
        &[("CLAUDE_CODE_ENTRYPOINT", "sdk-cli")],
    );
    w.say_at(
        "a2",
        "hello there",
        None,
        &[("CLAUDE_CODE_ENTRYPOINT", "sdk-ts")],
    );
    let temporary = Path::new("/private/var/folders/zz/T/job");
    w.say_at("a3", "hello there", Some(temporary), &[]);
    w.claude(
        "prompt",
        json!({"session_id": "a4", "agent_id": "sub", "prompt": "hello there"}),
        None,
        &[],
    );
    w.claude(
        "prompt",
        json!({"hook_event_name": "UserPromptSubmit", "prompt": "hello there"}),
        None,
        &[],
    );
    let exec = w.transcript("exec.jsonl", "exec");
    w.agent(
        "codex",
        "prompt",
        json!({"session_id": "x1", "prompt": "hello there", "transcript_path": exec}),
    );
    w.agent(
        "codex",
        "prompt",
        json!({"prompt": "hello there", "transcript_path": w.transcript("cli.jsonl", "cli")}),
    );
    assert!(w.recorded().is_empty(), "{:?}", w.recorded());

    w.say_at(
        "a5",
        "hello there",
        None,
        &[("CLAUDE_CODE_ENTRYPOINT", "cli")],
    );
    assert_eq!(w.recorded(), ["a5.prompts"]);
}

#[test]
fn an_interactive_codex_session_records_under_its_codex_id() {
    let w = World::new();
    let cli = w.transcript("cli.jsonl", "cli");
    w.agent(
        "codex",
        "prompt",
        json!({"session_id": "x1", "prompt": "please remember to use tabs", "transcript_path": cli}),
    );
    assert_eq!(w.texts("codex-x1"), ["please remember to use tabs"]);
    assert_eq!(w.recorded(), ["codex-x1.prompts"]);
}

#[test]
fn gemini_records_nothing() {
    let w = World::new();
    w.agent(
        "gemini",
        "prompt",
        json!({"session_id": "g1", "prompt": "please remember to use tabs"}),
    );
    assert!(w.recorded().is_empty(), "{:?}", w.recorded());
}

#[test]
fn recorded_outside_the_workspace_and_with_no_workspace() {
    let w = World::new();
    let elsewhere = w.user.join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    w.say_at("e1", "use tabs from now on", Some(&elsewhere), &[]);
    assert_eq!(w.texts("e1"), ["use tabs from now on"]);

    let none = World::bare();
    none.say_at("n1", "use tabs from now on", Some(&none.user), &[]);
    assert_eq!(none.texts("n1"), ["use tabs from now on"]);
}

#[test]
fn an_unusual_session_id_is_made_file_safe() {
    let w = World::new();
    w.say("../../escape", "use tabs from now on");
    let names = w.recorded();
    assert_eq!(names.len(), 1, "{names:?}");
    assert!(!names[0].contains(".."), "{names:?}");
    assert!(!names[0].contains('/'), "{names:?}");
    assert!(!w.user.join("escape.prompts").exists());
}

#[test]
fn recording_changes_nothing_the_hook_prints() {
    let w = World::new();
    let before = w.run(
        &["hook", "prompt"],
        &json!({"session_id": "p1", "prompt": "fix the retry", "cwd": w.ws.display().to_string()})
            .to_string(),
        &[],
    );
    let w2 = World::new();
    fs::create_dir_all(w2.state()).unwrap();
    fs::create_dir(w2.file("p1")).unwrap();
    let blocked = w2.run(
        &["hook", "prompt"],
        &json!({"session_id": "p1", "prompt": "fix the retry", "cwd": w2.ws.display().to_string()})
            .to_string(),
        &[],
    );
    assert_eq!(before, blocked);
}

#[test]
fn the_sweep_removes_a_prompts_file_left_for_over_a_day() {
    let w = World::new();
    let now = OffsetDateTime::now_utc();
    w.seed_entries("old", &[(now - Duration::hours(30), "an old prompt")]);
    w.seed_entries("young", &[(now - Duration::hours(2), "a young prompt")]);
    let set = |id: &str, hours: u64| {
        let t = std::time::SystemTime::now() - std::time::Duration::from_secs(hours * 3_600);
        fs::File::options()
            .write(true)
            .open(w.file(id))
            .unwrap()
            .set_modified(t)
            .unwrap();
    };
    set("old", 30);
    set("young", 2);
    w.claude(
        "session-start",
        json!({"session_id": "s9", "hook_event_name": "SessionStart", "source": "startup"}),
        None,
        &[],
    );
    assert!(!w.file("old").exists());
    assert!(w.file("young").exists());
}
