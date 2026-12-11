//! The start block leaves out a kept lesson only while the guard holds its
//! rule (`docs/designs/routes.md`, "The start block"), in scratch homes with
//! no agent running.

use std::fs;
use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use cyber_core::config::{Config, Workspace};
use cyber_core::guard::{self, Action, Measure, Measured};
use serde_json::{json, Value};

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

const LESSON: &str = "01JF0000000000000000000031";
const RULE_TEXT: &str = "Run only the go tests you touched.";

struct Setup {
    _dir: tempfile::TempDir,
    base: PathBuf,
    ws: PathBuf,
}

impl Setup {
    fn new() -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let base = fs::canonicalize(dir.path()).unwrap();
        let ws = base.join("ws");
        fs::create_dir_all(ws.join("notes")).unwrap();
        fs::write(ws.join("notes/START HERE.md"), "# Start here\n").unwrap();
        fs::create_dir_all(base.join("home/.claude/projects")).unwrap();
        fs::write(base.join("home/.claude/settings.json"), "{}\n").unwrap();
        let s = Setup {
            _dir: dir,
            base,
            ws,
        };
        let ws = s.ws.display().to_string();
        let out = s.run(
            &[
                "init",
                "--workspace",
                &ws,
                "--notes-dir",
                "notes",
                "--entry-note",
                "notes/START HERE.md",
            ],
            None,
        );
        assert!(out.status.success(), "{}", text(&out.stderr));
        s
    }

    fn home(&self) -> PathBuf {
        self.base.join("home")
    }

    fn cyber_home(&self) -> PathBuf {
        self.base.join("cyber")
    }

    fn run(&self, args: &[&str], stdin: Option<&str>) -> Output {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_cyber"));
        cmd.args(args)
            .current_dir(&self.ws)
            .env("HOME", self.home())
            .env("CYBER_HOME", self.cyber_home())
            .env("CODEX_HOME", self.base.join("codex"))
            .env("XDG_CONFIG_HOME", self.base.join("xdg/config"))
            .env("XDG_DATA_HOME", self.base.join("xdg/data"))
            .env("PATH", "/usr/bin:/bin")
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("RUST_LOG");
        for m in MARKERS {
            cmd.env_remove(m);
        }
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = child.stdin.take().unwrap();
        if let Some(t) = stdin {
            input.write_all(t.as_bytes()).unwrap();
        }
        drop(input);
        child.wait_with_output().unwrap()
    }

    fn machine(&self) -> PathBuf {
        self.cyber_home().join("guard/machine.toml")
    }

    fn write_rule(&self, name: &str, action: &str) {
        let machine = self.machine();
        fs::create_dir_all(machine.parent().unwrap()).unwrap();
        fs::write(
            machine,
            format!(
                "[[rule]]\nname = \"{name}\"\ncommand = [\"go\"]\nargs = '^test\\b'\naction = \"{action}\"\n"
            ),
        )
        .unwrap();
    }

    fn compile(&self) {
        let payload = json!({"session_id": "g", "transcript_path": "/t", "cwd": self.ws,
            "permission_mode": "default", "hook_event_name": "PreToolUse",
            "tool_name": "Bash", "tool_input": {"command": "true"}});
        let out = self.run(
            &["guard", "check", "--agent", "claude-code"],
            Some(&payload.to_string()),
        );
        assert!(out.status.success(), "{}", text(&out.stderr));
    }

    fn key_of(&self, name: &str) -> String {
        let compiled = guard::read_compiled(&self.cyber_home()).unwrap();
        let rule = compiled
            .candidate
            .rules
            .iter()
            .find(|r| r.name.as_deref() == Some(name))
            .unwrap();
        guard::measure_key(rule)
    }

    fn acting(&self, name: &str) -> Action {
        guard::read_compiled(&self.cyber_home())
            .unwrap()
            .in_force
            .rules
            .iter()
            .find(|r| r.name.as_deref() == Some(name))
            .unwrap()
            .action
    }

    fn measure(&self, key: &str) {
        let mut measured = Measured::default();
        measured.rules.insert(
            key.to_owned(),
            Measure {
                days: 30,
                calls: 1000,
                fires: 0,
                share: 0.0,
                at: time::OffsetDateTime::now_utc(),
            },
        );
        measured.save(&self.cyber_home()).unwrap();
    }

    fn install_guard(&self) {
        let out = self.run(&["guard", "install", "--yes"], None);
        assert!(out.status.success(), "{}", text(&out.stderr));
    }

    fn lesson(&self, applied_rule: Option<&str>) {
        let name = format!("Run only targeted go tests [L-{LESSON}]");
        let mut record = json!({
            "protocol": "CYBER_V1",
            "id": LESSON,
            "kind": "correction",
            "key": "k",
            "terms": ["deploy", "stagin", "docker"],
            "title": "Run only targeted go tests",
            "rule": RULE_TEXT,
            "evidence": [],
            "seen": {"sessions": 2, "profiles": [], "first": "2026-11-01T00:00:00Z", "last": "2026-11-02T00:00:00Z"},
            "status": "kept",
            "created": "2026-11-01T00:00:00Z",
            "updated": "2026-11-02T00:00:00Z",
            "scope": "machine",
            "route": "guard",
        });
        if let Some(rule) = applied_rule {
            record["applied"] = json!({
                "at": "2026-11-03T00:00:00Z", "by": "person",
                "receipt": "01JF0000000000000000000032",
                "where": "machine", "rule": rule, "name": name,
            });
        }
        let dir = self.cyber_home().join("lessons");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(format!("{LESSON}.json")), record.to_string()).unwrap();
    }

    fn start(&self, session: &str) -> (String, Value) {
        let input = json!({"session_id": session, "cwd": self.ws,
            "hook_event_name": "SessionStart", "source": "startup"});
        let out = self.run(&["hook", "session-start"], Some(&input.to_string()));
        assert!(out.status.success(), "{}", text(&out.stderr));
        (text(&out.stdout), self.last_line())
    }

    fn prompt(&self, session: &str, prompt: &str) -> (String, Value) {
        let input = json!({"session_id": session, "cwd": self.ws,
            "hook_event_name": "UserPromptSubmit", "prompt": prompt});
        let out = self.run(&["hook", "prompt"], Some(&input.to_string()));
        assert!(out.status.success(), "{}", text(&out.stderr));
        (text(&out.stdout), self.last_line())
    }

    fn topic_change(&self, session: &str, then: impl FnOnce()) -> (String, Value) {
        self.start(session);
        then();
        self.prompt(session, "start the parser refactor now");
        for n in 0..12 {
            self.prompt(session, &format!("keep refactoring the parser module {n}"));
        }
        self.prompt(session, "deploy the staging docker image")
    }

    fn last_line(&self) -> Value {
        let logs = self.cyber_home().join("logs");
        let mut files: Vec<PathBuf> = fs::read_dir(&logs)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
            .collect();
        files.sort();
        let body = fs::read_to_string(files.last().unwrap()).unwrap();
        serde_json::from_str(body.lines().last().unwrap()).unwrap()
    }

    fn held_setup(&self, action: &str, measured: bool) -> String {
        let name = format!("Run only targeted go tests [L-{LESSON}]");
        self.write_rule(&name, action);
        self.compile();
        let key = self.key_of(&name);
        if measured {
            self.measure(&key);
            self.compile();
        }
        self.install_guard();
        self.lesson(Some(&key));
        key
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn unstamped(block: &str) -> String {
    block
        .lines()
        .filter(|l| !l.starts_with("session:"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn ids(line: &Value, key: &str) -> Vec<String> {
    line[key]
        .as_array()
        .map(|a| a.iter().map(|v| v.as_str().unwrap().to_owned()).collect())
        .unwrap_or_default()
}

#[test]
fn a_line_the_guard_holds_leaves_the_start_block_and_is_logged_as_held() {
    for action in ["block", "ask"] {
        let s = Setup::new();
        s.held_setup(action, true);
        let name = format!("Run only targeted go tests [L-{LESSON}]");
        assert_eq!(s.acting(&name).to_string(), action);
        let (out, line) = s.start("s1");
        assert!(!out.contains(RULE_TEXT), "{action}: {out}");
        assert_eq!(ids(&line, "held"), [LESSON], "{line}");
        assert!(ids(&line, "rules").is_empty(), "{line}");
    }
}

#[test]
fn the_line_stays_for_a_warn_rule() {
    let s = Setup::new();
    s.held_setup("warn", true);
    let (out, line) = s.start("s1");
    assert!(out.contains(RULE_TEXT), "{out}");
    assert!(line.get("held").is_none(), "{line}");
    assert_eq!(ids(&line, "rules"), [LESSON]);
}

#[test]
fn the_line_stays_while_the_rule_is_unmeasured_and_so_only_warns() {
    let s = Setup::new();
    s.held_setup("block", false);
    let name = format!("Run only targeted go tests [L-{LESSON}]");
    assert_eq!(s.acting(&name), Action::Warn);
    let (out, line) = s.start("s1");
    assert!(out.contains(RULE_TEXT), "{out}");
    assert!(line.get("held").is_none(), "{line}");
}

#[test]
fn the_line_stays_for_an_agent_without_the_guard() {
    let s = Setup::new();
    let name = format!("Run only targeted go tests [L-{LESSON}]");
    s.write_rule(&name, "block");
    s.compile();
    let key = s.key_of(&name);
    s.measure(&key);
    s.compile();
    s.lesson(Some(&key));
    assert_eq!(s.acting(&name), Action::Block);
    let (out, line) = s.start("s1");
    assert!(out.contains(RULE_TEXT), "{out}");
    assert!(line.get("held").is_none(), "{line}");
}

#[test]
fn a_rule_a_note_added_with_the_right_suffix_never_holds_a_lesson() {
    let s = Setup::new();
    s.held_setup("block", true);
    s.lesson(None);
    let (out, line) = s.start("s1");
    assert!(out.contains(RULE_TEXT), "{out}");
    assert!(line.get("held").is_none(), "{line}");

    s.lesson(Some(
        "0000000000000000000000000000000000000000000000000000000000000000",
    ));
    let (out, line) = s.start("s2");
    assert!(out.contains(RULE_TEXT), "{out}");
    assert!(line.get("held").is_none(), "{line}");
}

#[test]
fn a_stale_compiled_set_holds_a_line_only_when_the_accepted_hash_vouches_for_it() {
    let path = |s: &Setup| guard::compiled_path(&s.cyber_home());
    let rewrite = |s: &Setup, change: &dyn Fn(&mut Value)| {
        let mut compiled: Value = serde_json::from_slice(&fs::read(path(s)).unwrap()).unwrap();
        compiled["cyber_version"] = json!("0.0.0");
        change(&mut compiled);
        fs::write(path(s), compiled.to_string()).unwrap();
    };

    let s = Setup::new();
    s.held_setup("block", true);
    rewrite(&s, &|_| {});
    let (out, line) = s.start("s1");
    assert!(!out.contains(RULE_TEXT), "{out}");
    assert_eq!(ids(&line, "held"), [LESSON], "{line}");

    let s = Setup::new();
    s.held_setup("warn", true);
    rewrite(&s, &|c| {
        for rule in c["in_force"]["rules"].as_array_mut().unwrap() {
            rule["action"] = json!("block");
        }
    });
    let (out, line) = s.start("s1");
    assert!(out.contains(RULE_TEXT), "{out}");
    assert!(line.get("held").is_none(), "{line}");
}

#[test]
fn the_line_returns_once_the_rule_is_removed_by_hand_and_accepted() {
    let s = Setup::new();
    s.held_setup("block", true);
    let (out, _) = s.start("s1");
    assert!(!out.contains(RULE_TEXT), "{out}");

    fs::write(s.machine(), "").unwrap();
    let (out, _) = s.start("s2");
    assert!(
        !out.contains(RULE_TEXT),
        "a removal waits for accept, so the rule still holds: {out}"
    );

    let cfg = Config::load_in(&s.cyber_home()).unwrap();
    let ws = Workspace::load_optional(&cfg).unwrap();
    guard::accept(&cfg, ws.as_ref()).unwrap();
    let (out, line) = s.start("s3");
    assert!(out.contains(RULE_TEXT), "{out}");
    assert!(line.get("held").is_none(), "{line}");
}

#[test]
fn a_home_with_no_applied_lessons_gets_the_start_block_it_always_did() {
    let s = Setup::new();
    s.lesson(None);
    let (without, line_without) = s.start("s1");
    assert!(without.contains(RULE_TEXT), "{without}");
    s.install_guard();
    let (with, line_with) = s.start("s2");
    assert_eq!(unstamped(&without), unstamped(&with));
    for line in [&line_without, &line_with] {
        assert!(line.get("held").is_none(), "{line}");
        assert_eq!(ids(line, "rules"), [LESSON]);
    }
}

#[test]
fn a_new_topic_does_not_give_a_held_line_but_gives_it_once_the_guard_lets_go() {
    let s = Setup::new();
    let (out, line) = s.topic_change("s1", || {
        s.held_setup("block", true);
    });
    assert!(out.is_empty(), "{out}");
    assert_eq!(line["event"], "prompt", "{line}");
    assert!(ids(&line, "rules").is_empty(), "{line}");

    let free = Setup::new();
    let (out, line) = free.topic_change("s1", || free.lesson(None));
    assert!(out.contains(RULE_TEXT), "{out}");
    assert_eq!(ids(&line, "rules"), [LESSON], "{line}");
    assert!(line.get("held").is_none(), "{line}");
}
