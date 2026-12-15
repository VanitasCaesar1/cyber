#![allow(clippy::disallowed_methods)]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use cyber_core::changes::Changes;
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

struct Seed {
    n: u32,
    status: &'static str,
    sessions: u32,
    kept: Option<(OffsetDateTime, &'static str)>,
    extra: Value,
}

fn seed(n: u32, status: &'static str) -> Seed {
    Seed {
        n,
        status,
        sessions: 2,
        kept: None,
        extra: json!({}),
    }
}

impl Seed {
    fn sessions(mut self, n: u32) -> Seed {
        self.sessions = n;
        self
    }

    fn kept(mut self, at: OffsetDateTime, by: &'static str) -> Seed {
        self.kept = Some((at, by));
        self
    }

    fn with(mut self, key: &str, value: Value) -> Seed {
        self.extra[key] = value;
        self
    }
}

fn id(n: u32) -> String {
    format!("01JF{n:022}")
}

fn stamp(t: OffsetDateTime) -> String {
    t.format(&Rfc3339).unwrap()
}

fn rule(n: u32) -> String {
    format!("Rule number {n}.")
}

fn text_of(out: &str) -> String {
    match serde_json::from_str::<Value>(out) {
        Ok(v) => v
            .pointer("/hookSpecificOutput/additionalContext")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        Err(_) => out.to_owned(),
    }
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

    fn seed(&self, s: Seed) {
        let mut record = json!({
            "protocol": "CYBER_V1",
            "id": id(s.n),
            "kind": "correction",
            "key": format!("k{}", s.n),
            "terms": ["alpha", "beta"],
            "title": format!("Title {}", s.n),
            "rule": rule(s.n),
            "target": {"note": "notes/Agent rules.md", "section": null, "new": false},
            "evidence": [],
            "seen": {
                "sessions": s.sessions,
                "profiles": [],
                "first": "2026-11-01T00:00:00Z",
                "last": "2026-11-02T00:00:00Z",
            },
            "status": s.status,
            "created": "2026-11-01T00:00:00Z",
            "updated": stamp(OffsetDateTime::now_utc()),
            "scope": "workspace",
        });
        if let Some((at, by)) = s.kept {
            record["kept"] = json!({
                "receipt": "01JF0000000000000000009999",
                "at": stamp(at),
                "edited": false,
                "by": by,
            });
        }
        for (key, value) in s.extra.as_object().unwrap() {
            record[key] = value.clone();
        }
        let dir = self.home.join("lessons");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(format!("{}.json", id(s.n))), record.to_string()).unwrap();
    }

    fn pending(&self, n: u32, sessions: u32) {
        self.seed(seed(n, "pending").sessions(sessions));
    }

    fn kept(&self, n: u32, by: &'static str, ago: Duration) {
        let at = OffsetDateTime::now_utc() - ago;
        let mut s = seed(n, "kept").kept(at, by);
        s.extra["updated"] = json!(stamp(at));
        self.seed(s);
    }

    fn claude(
        &self,
        hook: &str,
        mut input: Value,
        at: Option<&Path>,
        env: &[(&str, &str)],
    ) -> String {
        input["cwd"] = at.unwrap_or(&self.ws).display().to_string().into();
        let (ok, out) = self.run(&["hook", hook], &input.to_string(), env);
        assert!(ok, "{out}");
        out
    }

    fn start(&self, session: &str) -> String {
        self.claude(
            "session-start",
            json!({"session_id": session, "hook_event_name": "SessionStart", "source": "startup"}),
            None,
            &[],
        )
    }

    fn prompt(&self, session: &str) -> String {
        self.prompt_with(session, None, &[])
    }

    fn prompt_with(&self, session: &str, at: Option<&Path>, env: &[(&str, &str)]) -> String {
        self.claude(
            "prompt",
            json!({"session_id": session, "hook_event_name": "UserPromptSubmit", "prompt": "fix the retry"}),
            at,
            env,
        )
    }

    fn agent(&self, agent: &str, hook: &str, mut input: Value) -> String {
        if input.get("cwd").is_none() {
            input["cwd"] = self.ws.display().to_string().into();
        }
        let (ok, out) = self.run(&["hook", hook, "--agent", agent], &input.to_string(), &[]);
        assert!(ok, "{out}");
        text_of(&out)
    }

    fn day() -> String {
        let now = OffsetDateTime::now_utc();
        format!(
            "summary-{:04}-{:02}-{:02}",
            now.year(),
            u8::from(now.month()),
            now.day()
        )
    }

    fn claims(&self) -> PathBuf {
        self.home.join("hook-state/claims")
    }

    fn claim(&self) -> PathBuf {
        self.claims().join(World::day())
    }

    fn asked(&self) -> bool {
        fs::read_to_string(self.home.join("lessons-asked.json"))
            .is_ok_and(|t| t.contains(&id(1)) || t.contains(&id(2)) || t.contains(&id(3)))
    }

    fn summary_state(&self) -> Option<Value> {
        serde_json::from_str(&fs::read_to_string(self.home.join("state/summary.json")).ok()?).ok()
    }

    fn lesson(&self, n: u32) -> Value {
        serde_json::from_str(
            &fs::read_to_string(self.home.join(format!("lessons/{}.json", id(n)))).unwrap(),
        )
        .unwrap()
    }
}

fn drafted(out: &str) -> bool {
    out.contains("cyber drafted")
}

#[test]
fn one_summary_a_day_across_sessions_however_far_apart() {
    let w = World::new();
    w.pending(1, 4);
    let first = w.prompt("s1");
    assert!(drafted(&first), "{first}");
    assert!(w.claim().exists(), "{:?}", w.claims());
    assert!(w.summary_state().is_some());

    for (age_ms, session) in [(11_000u128, "s2"), (60_000, "s3")] {
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis();
        fs::write(w.claim(), (now_ms - age_ms).to_string()).unwrap();
        w.pending(2, 3);
        let later = w.prompt(session);
        assert_eq!(later, "", "{session}: {later}");
        fs::remove_file(w.home.join("lessons-asked.json")).ok();
    }

    fs::remove_file(w.claim()).unwrap();
    let next = w.prompt("s4");
    assert!(drafted(&next), "{next}");
}

#[test]
fn a_summary_is_counted_from_the_last_one() {
    let w = World::new();
    w.kept(10, "person", Duration::days(2));
    w.kept(11, "person", Duration::days(5));
    fs::create_dir_all(w.home.join("state")).unwrap();
    fs::write(
        w.home.join("state/summary.json"),
        json!({"summarised_at": stamp(OffsetDateTime::now_utc() - Duration::days(3))}).to_string(),
    )
    .unwrap();
    let out = w.prompt("s1");
    assert!(out.contains("1 rule kept (1 by you)"), "{out}");
    let again = w.prompt("s2");
    assert_eq!(again, "");
}

#[test]
fn no_summary_for_automated_sessions_or_subagents_and_no_claim_is_taken() {
    let w = World::new();
    w.pending(1, 4);
    let out = w.prompt_with("p1", None, &[("CLAUDE_CODE_ENTRYPOINT", "sdk-cli")]);
    assert_eq!(out, "");
    let out = w.prompt_with("p2", None, &[("CLAUDE_CODE_ENTRYPOINT", "sdk-ts")]);
    assert_eq!(out, "");

    let temporary = Path::new("/private/var/folders/zz/T/job");
    let out = w.prompt_with("p3", Some(temporary), &[]);
    assert_eq!(out, "");

    let sub = w.claude(
        "prompt",
        json!({"session_id": "p4", "agent_id": "sub", "prompt": "hello"}),
        None,
        &[],
    );
    assert_eq!(sub, "");

    let exec = w.user.join("exec.jsonl");
    fs::write(
        &exec,
        json!({"type": "session_meta", "payload": {"cwd": w.ws.display().to_string(), "source": "exec"}})
            .to_string()
            + "\n",
    )
    .unwrap();
    let out = w.agent(
        "codex",
        "prompt",
        json!({"session_id": "x1", "prompt": "hello", "transcript_path": exec.display().to_string()}),
    );
    assert_eq!(out, "");

    assert!(!w.claim().exists(), "{:?}", w.claims());
    assert!(!w.asked());
    assert!(w.summary_state().is_none());

    let out = w.prompt_with("p5", None, &[("CLAUDE_CODE_ENTRYPOINT", "cli")]);
    assert!(drafted(&out), "{out}");
}

#[test]
fn an_interactive_codex_session_gets_the_summary() {
    let w = World::new();
    w.pending(1, 4);
    let cli = w.user.join("cli.jsonl");
    fs::write(
        &cli,
        json!({"type": "session_meta", "payload": {"cwd": w.ws.display().to_string(), "source": "cli"}})
            .to_string()
            + "\n",
    )
    .unwrap();
    let out = w.agent(
        "codex",
        "prompt",
        json!({"session_id": "x1", "prompt": "hello", "transcript_path": cli.display().to_string()}),
    );
    assert!(drafted(&out), "{out}");
    let again = w.agent(
        "codex",
        "prompt",
        json!({"session_id": "x2", "prompt": "hello", "transcript_path": cli.display().to_string()}),
    );
    assert_eq!(again, "");
}

#[test]
fn nothing_to_say_takes_no_claim_and_a_later_prompt_says_it() {
    let w = World::new();
    let quiet = w.prompt("q1");
    assert_eq!(quiet, "");
    assert!(!w.claim().exists());
    assert!(w.summary_state().is_none());
    let quiet = w.prompt("q2");
    assert_eq!(quiet, "");
    assert!(!w.claim().exists());

    w.pending(1, 4);
    let out = w.prompt("q3");
    assert!(drafted(&out), "{out}");
    assert!(w.claim().exists());
}

#[test]
fn delivered_outside_the_workspace_and_with_no_workspace() {
    let w = World::new();
    let person = |n: u32| {
        let mut s = seed(n, "pending").sessions(4);
        s.extra["scope"] = json!("machine");
        s.extra["target"] = Value::Null;
        s
    };
    w.pending(1, 4);
    let elsewhere = w.user.join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    let out = w.prompt_with("e0", Some(&elsewhere), &[]);
    assert_eq!(out, "", "a note lesson is not asked outside its workspace");
    assert!(!w.claim().exists());
    w.seed(person(2));
    let out = w.prompt_with("e1", Some(&elsewhere), &[]);
    assert!(drafted(&out), "{out}");
    assert!(out.contains(&rule(2)) && !out.contains(&rule(1)), "{out}");
    assert!(w.claim().exists());

    let none = World::bare();
    none.seed(person(1));
    let out = none.prompt_with("n1", Some(&none.user), &[]);
    assert!(drafted(&out), "{out}");
    assert!(none.claim().exists());
    assert_eq!(none.prompt_with("n2", Some(&none.user), &[]), "");
}

#[test]
fn the_ask_carries_ids_and_an_agent_may_record_the_answer_afterwards() {
    let w = World::new();
    w.pending(1, 4);
    w.pending(2, 3);
    let claude = [("CLAUDECODE", "1")];
    let (ok, _) = w.run(&["lessons", "keep", &id(1)], "", &claude);
    assert!(!ok, "an agent may not keep a rule nobody asked about");

    let out = w.prompt("a1");
    assert!(
        out.contains(&format!("ids: 1 = {}, 2 = {}", id(1), id(2))),
        "{out}"
    );
    assert!(
        out.contains("Record each answer: `cyber keep <id>`"),
        "{out}"
    );
    assert!(w.asked());

    let (ok, out) = w.run(&["lessons", "keep", &id(1)], "", &claude);
    assert!(ok, "{out}");
    let record = w.lesson(1);
    assert_eq!(record["status"], "kept");
    assert_eq!(record["kept"]["by"], "agent");
}

#[test]
fn a_remember_rule_ranks_first_then_sessions() {
    let w = World::new();
    w.pending(1, 9);
    w.pending(2, 8);
    w.pending(3, 7);
    w.seed(
        seed(4, "pending")
            .sessions(1)
            .with("origin", json!("remember"))
            .with("wait_reason", json!("it names a command")),
    );
    let out = w.prompt("r1");
    assert!(out.contains(&format!("1. {}", rule(4))), "{out}");
    assert!(out.contains(&format!("2. {}", rule(1))), "{out}");
    assert!(out.contains(&format!("3. {}", rule(2))), "{out}");
    assert!(!out.contains(&rule(3)), "{out}");
    assert!(
        out.contains(&format!("ids: 1 = {}, 2 = {}, 3 = {}", id(4), id(1), id(2))),
        "{out}"
    );
}

#[test]
fn start_blocks_of_claude_code_codex_and_gemini_carry_no_ask() {
    let w = World::new();
    w.pending(1, 4);
    let out = w.start("c1");
    assert!(!drafted(&out) && !out.contains("Keep? y / n"), "{out}");
    let out = w.agent(
        "codex",
        "session-start",
        json!({"session_id": "x1", "hook_event_name": "SessionStart", "source": "startup"}),
    );
    assert!(!drafted(&out), "{out}");
    let out = w.agent(
        "gemini",
        "session-start",
        json!({"session_id": "g1", "hook_event_name": "SessionStart", "source": "startup"}),
    );
    assert!(!drafted(&out), "{out}");
    assert!(!w.asked());
    assert!(!w.claim().exists());
    let out = w.prompt("c2");
    assert!(drafted(&out), "{out}");
}

#[test]
fn a_short_budget_leaves_the_ask_out_and_marks_nothing() {
    let w = World::new();
    w.pending(1, 4);
    let (ok, out) = w.run(&["config", "set", "budget_bytes", "120", "--yes"], "", &[]);
    assert!(ok, "{out}");
    let out = w.prompt("b1");
    assert!(!drafted(&out), "{out}");
    assert!(!w.asked());
}

#[test]
fn the_summary_says_who_kept_how_many_and_agrees_with_the_changes() {
    let w = World::new();
    let hours = Duration::hours;
    w.kept(1, "person", hours(2));
    w.kept(2, "person", hours(3));
    w.seed(
        seed(3, "kept")
            .kept(OffsetDateTime::now_utc() - hours(4), "agent")
            .with("origin", json!("remember")),
    );
    w.kept(4, "agent", hours(5));
    w.kept(5, "auto", hours(6));
    w.kept(6, "person", hours(30));
    let out = w.prompt("k1");
    let line = out.lines().next().unwrap();
    assert_eq!(
        line,
        "Cyber since your last summary: 5 rules kept (2 by you, 1 by an agent from your words, \
         1 by an agent from your answer, 1 automatically). `cyber digest` lists each with its undo."
    );
    assert!(line.len() <= 400);

    let now = OffsetDateTime::now_utc();
    let changes = Changes::load(&w.home, Some(now - Duration::hours(24)), None, now).unwrap();
    assert_eq!(changes.kept.len(), 5);
    let counted: usize = line
        .split("rules kept")
        .next()
        .unwrap()
        .rsplit(' ')
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(counted, changes.kept.len());
}

#[test]
fn the_health_line_comes_last_and_only_when_the_nightly_pass_is_off() {
    let w = World::new();
    w.pending(1, 4);
    let health = |at: OffsetDateTime, below: bool| {
        fs::create_dir_all(w.home.join("state")).unwrap();
        fs::write(
            w.home.join("state/health.json"),
            json!({
                "at": stamp(at),
                "eligible": 10,
                "covered": if below { 5 } else { 10 },
                "rate": if below { 0.5 } else { 1.0 },
                "below_target": below,
                "ended": "finished",
            })
            .to_string(),
        )
        .unwrap();
    };
    health(OffsetDateTime::now_utc() - Duration::hours(1), false);
    let out = w.prompt("h1");
    assert!(drafted(&out) && !out.contains("nightly pass"), "{out}");
    assert!(!out.contains("coverage"), "{out}");

    fs::remove_file(w.claim()).unwrap();
    health(OffsetDateTime::now_utc() - Duration::hours(1), true);
    let out = w.prompt("h2");
    assert!(
        out.trim_end()
            .ends_with("Cyber's coverage is 50%, below 99%; `cyber doctor --coverage` says why."),
        "{out}"
    );

    fs::remove_file(w.claim()).unwrap();
    health(OffsetDateTime::now_utc() - Duration::hours(40), false);
    let out = w.prompt("h3");
    assert!(
        out.contains("Cyber's nightly pass hasn't run since"),
        "{out}"
    );
}
