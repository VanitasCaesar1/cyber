use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::Value;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures");

const ENTRY: &str = "---\ntype: policy\n---\n# Start here\n\nRead the protocol first.\n\n\
                     ## Later\n\nNot part of the entry section.\n";

struct Cyber {
    home: tempfile::TempDir,
    _dir: tempfile::TempDir,
    user_home: tempfile::TempDir,
    workspace: PathBuf,
}

impl Cyber {
    fn init() -> Cyber {
        let home = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let workspace = fs::canonicalize(dir.path()).unwrap();
        fs::create_dir(workspace.join("notes")).unwrap();
        fs::write(workspace.join("notes/START HERE.md"), ENTRY).unwrap();
        let user_home = tempfile::tempdir().unwrap();
        let agents = user_home.path().join("Library/LaunchAgents");
        fs::create_dir_all(&agents).unwrap();
        for label in ["dev.cyber.ingest", "dev.cyber.dream"] {
            fs::write(
                agents.join(format!("{label}.plist")),
                "<plist><key>ProcessType</key></plist>",
            )
            .unwrap();
        }
        let cyber = Cyber {
            home,
            _dir: dir,
            user_home,
            workspace,
        };
        let workspace = cyber.workspace.display().to_string();
        let out = cyber.run(
            &[
                "init",
                "--workspace",
                &workspace,
                "--notes-dir",
                "notes",
                "--entry-note",
                "notes/START HERE.md",
            ],
            None,
        );
        assert!(out.status.success(), "{}", stderr(&out));
        let written = stdout(&out);
        for file in [
            "config.toml",
            ".cyber/cyber.toml",
            ".cyber/packs/core/passes/verify.toml",
        ] {
            assert!(written.contains(file), "{written}");
        }
        cyber
    }

    fn run(&self, args: &[&str], stdin: Option<&str>) -> Output {
        self.run_env(args, stdin, &[])
    }

    fn run_env(&self, args: &[&str], stdin: Option<&str>, env: &[(&str, &str)]) -> Output {
        self.spawn(args, stdin, env).wait_with_output().unwrap()
    }

    fn spawn(
        &self,
        args: &[&str],
        stdin: Option<&str>,
        env: &[(&str, &str)],
    ) -> std::process::Child {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_cyber"));
        for (marker, _) in cyber_core::accept::AGENT_MARKERS {
            cmd.env_remove(marker);
        }
        cmd.envs(env.iter().copied());
        let mut child = cmd
            .args(args)
            .env("CYBER_HOME", self.home.path())
            .env("HOME", self.user_home.path())
            .env_remove("CODEX_HOME")
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("RUST_LOG")
            .env_remove("CLAUDE_PROJECT_DIR")
            .current_dir(&self.workspace)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = child.stdin.take().unwrap();
        if let Some(text) = stdin {
            input.write_all(text.as_bytes()).unwrap();
        }
        drop(input);
        child
    }

    fn session(&self, id: &str) -> Value {
        let path = self.workspace.join(format!(".cyber/sessions/{id}.json"));
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
    }
}

fn stdout(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).unwrap()
}

fn stderr(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).unwrap()
}

fn hook_lines(home: &Path) -> Vec<Value> {
    let Ok(entries) = fs::read_dir(home.join("logs")) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("hooks-") && n.ends_with(".jsonl"))
        })
        .collect();
    files.sort();
    files
        .iter()
        .flat_map(|f| {
            fs::read_to_string(f)
                .unwrap()
                .lines()
                .map(|l| serde_json::from_str(l).unwrap())
                .collect::<Vec<Value>>()
        })
        .collect()
}

fn last_line(home: &Path) -> Value {
    hook_lines(home).pop().expect("a hook-log line")
}

#[test]
fn init_then_session_start_then_context_prints_the_parts() {
    let cyber = Cyber::init();
    let start = [
        "session",
        "start",
        "--tool",
        "claude-code",
        "--session",
        "s1",
    ];
    let out = cyber.run(&[&start[..], &["--task", "fix the retry"]].concat(), None);
    assert!(out.status.success(), "{}", stderr(&out));
    let started = cyber.session("s1")["started"].as_str().unwrap().to_owned();

    let out = cyber.run(&["context", "--session", "s1"], None);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        format!(
            "# Start here\n\nRead the protocol first.\n\n\
             session: s1 claude-code {started}\n\nlinter: overdue=0 dangling=0\n"
        )
    );

    let out = cyber.run(&["context", "--budget", "10"], None);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).starts_with("context over budget: "),
        "{}",
        stderr(&out)
    );
    assert!(stderr(&out).ends_with(" > 10\n"), "{}", stderr(&out));
    fs::write(
        cyber.workspace.join("notes/Retry policy.md"),
        "# Retry policy\n\nRetries back off.\n",
    )
    .unwrap();
    let optional = [
        "context",
        "--parts",
        "optional",
        "--task",
        "retry policy",
        "--budget",
        "5",
    ];
    let out = cyber.run(&optional, None);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), "");
    let omitted = stderr(&out);
    assert!(omitted.contains("omitted: relevant (") && omitted.contains("omitted: linter ("));

    assert_eq!(
        cyber
            .run(&["context", "--session", "nobody"], None)
            .status
            .code(),
        Some(1)
    );
    let bad = ["session", "start", "--tool", "codex", "--session", "../x"];
    assert_eq!(cyber.run(&bad, None).status.code(), Some(1));

    let end = [
        "session",
        "end",
        "--session",
        "s1",
        "--note",
        "notes/START HERE.md",
    ];
    let out = cyber.run(
        &[&end[..], &["--handoff", "-"]].concat(),
        Some("Done; see [[START HERE]].\n"),
    );
    assert!(out.status.success(), "{}", stderr(&out));
    let record = cyber.session("s1");
    assert_eq!(record["handoff"], "Done; see [[START HERE]].\n");
    assert_eq!(record["notes_touched"][0], "notes/START HERE.md");
    assert!(record["no_change_reason"].is_null());
}

#[test]
fn hooks_print_context_and_never_fail_the_session() {
    let cyber = Cyber::init();
    let start = r#"{"session_id":"h1","hook_event_name":"SessionStart","source":"startup"}"#;
    let out = cyber.run(&["hook", "session-start"], Some(start));
    assert!(out.status.success(), "{}", stderr(&out));
    let record = cyber.session("h1");
    let started = record["started"].as_str().unwrap();
    let printed = stdout(&out);
    assert_eq!(
        printed,
        format!(
            "# Start here\n\nRead the protocol first.\n\nsession: h1 claude-code {started}\n\n{}\n",
            cyber_core::context::REMEMBER_LINE
        )
    );
    assert_eq!(record["context_bytes_at_start"], printed.len());
    assert_eq!(record["derived"], false);

    fs::write(
        cyber.workspace.join("notes/Retry policy.md"),
        "# Retry policy\n\nRetries back off.\n",
    )
    .unwrap();
    let prompt = r#"{"session_id":"h1","hook_event_name":"UserPromptSubmit","prompt":"the retry policy, please"}"#;
    let out = cyber.run(&["hook", "prompt"], Some(prompt));
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "relevant:\n- Retry policy: Retries back off.\n\nlinter: overdue=0 dangling=0\n"
    );
    let record = cyber.session("h1");
    assert_eq!(record["task"], "the retry policy, please");
    assert_eq!(record["task_seen"], true);
    let out = cyber.run(&["hook", "prompt"], Some(prompt));
    assert!(out.status.success());
    assert_eq!(stdout(&out), "");

    let end = r#"{"session_id":"h1","hook_event_name":"SessionEnd"}"#;
    assert!(cyber
        .run(&["hook", "session-end"], Some(end))
        .status
        .success());
    let record = cyber.session("h1");
    assert!(record["ended"].is_string());
    assert_eq!(record["no_change_reason"], "unspecified");

    let out = cyber.run(
        &["hook", "prompt"],
        Some(r#"{"session_id":"nobody","prompt":"hi"}"#),
    );
    assert!(out.status.success());
    assert_eq!((stdout(&out), stderr(&out)), (String::new(), String::new()));
    let line = last_line(cyber.home.path());
    assert_eq!(
        (&line["event"], &line["outcome"], &line["session"]),
        (
            &Value::from("prompt"),
            &Value::from("empty"),
            &Value::from("nobody")
        )
    );

    let out = cyber.run(
        &["hook", "session-end"],
        Some(r#"{"hook_event_name":"SessionEnd"}"#),
    );
    assert!(out.status.success());
    assert_eq!((stdout(&out), stderr(&out)), (String::new(), String::new()));
    let line = last_line(cyber.home.path());
    assert_eq!(line["event"], "session-end");
    assert_eq!(line["outcome"], "empty");
    assert_eq!(line["id_source"], "generated");

    for (hook, input) in [
        ("session-start", "not json"),
        ("session-start", r#"{"session_id":"../escape"}"#),
    ] {
        let out = cyber.run(&["hook", hook], Some(input));
        assert!(out.status.success(), "{hook} {input}");
        assert_eq!((stdout(&out), stderr(&out)), (String::new(), String::new()));
        let line = last_line(cyber.home.path());
        assert_eq!(
            (&line["outcome"], &line["why"]),
            (&Value::from("error"), &Value::from("input")),
            "{input}"
        );
    }
}

#[test]
fn a_session_start_whose_compile_fails_still_leaves_the_started_record() {
    let cyber = Cyber::init();
    let out = cyber.run(&["config", "set", "budget_bytes", "10", "--yes"], None);
    assert!(out.status.success(), "{}", stderr(&out));
    let app = cyber.workspace.join("app");
    fs::create_dir(&app).unwrap();
    let cwd = Value::from(app.display().to_string());

    let start = r#"{"session_id":"f1","hook_event_name":"SessionStart","source":"startup"}"#;
    let out = cyber.run(&["hook", "session-start"], Some(start));
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!((stdout(&out), stderr(&out)), (String::new(), String::new()));
    assert_eq!(last_line(cyber.home.path())["why"], "budget");
    let record = cyber.session("f1");
    assert_eq!(record["derived"], false);
    assert_eq!(record["ended"], Value::Null);
    assert_eq!(record["context_bytes_at_start"], 0);
    assert!(record.get("context_start").is_none_or(Value::is_null));

    let start = format!(
        r#"{{"session_id":"f2","cwd":{cwd},"hook_event_name":"SessionStart","source":"startup"}}"#
    );
    let out = cyber.run(&["hook", "session-start", "--agent", "codex"], Some(&start));
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!((stdout(&out), stderr(&out)), (String::new(), String::new()));
    let line = last_line(cyber.home.path());
    assert_eq!(
        (&line["agent"], &line["why"]),
        (&Value::from("codex"), &Value::from("budget"))
    );
    let record = cyber.session("codex-f2");
    assert_eq!(record["tool"], "codex");
    assert_eq!(record["derived"], false);
    assert_eq!(record["context_bytes_at_start"], 0);
    assert!(record.get("context_start").is_none_or(Value::is_null));
}

#[test]
fn codex_hooks_act_only_in_the_workspace_and_answer_in_json() {
    let cyber = Cyber::init();
    fs::write(
        cyber.workspace.join("notes/Retry policy.md"),
        "# Retry policy\n\nRetries back off.\n",
    )
    .unwrap();
    let app = cyber.workspace.join("app");
    fs::create_dir(&app).unwrap();
    let cwd = Value::from(app.display().to_string());
    let codex = ["--agent", "codex"];
    let run = |hook: &str, input: &str| {
        let out = cyber.run(&[&["hook", hook][..], &codex[..]].concat(), Some(input));
        assert!(out.status.success(), "{hook} {input}");
        out
    };

    let out = cyber.run(&["hooks", "install", "--agent", "codex"], None);
    assert!(
        stdout(&out).contains("installed   ~/.codex/hooks.json\n"),
        "{}",
        stdout(&out)
    );
    let file = cyber.user_home.path().join(".codex/hooks.json");
    let hooks: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    let command = hooks["hooks"]["SessionStart"][0]["hooks"][0]["command"]
        .as_str()
        .unwrap();
    assert!(command.starts_with('/'), "{command}");
    assert!(
        command.ends_with("/cyber hook session-start --agent codex"),
        "{command}"
    );
    assert_eq!(hooks["hooks"]["SessionEnd"][0]["hooks"][0]["timeout"], 3);
    let out = cyber.run(&["hooks", "install", "--agent", "codex"], None);
    assert!(
        stdout(&out).contains("unchanged   ~/.codex/hooks.json\n"),
        "{}",
        stdout(&out)
    );
    let out = cyber.run(&["hooks", "status", "--agent", "codex"], None);
    assert_eq!(
        stdout(&out)
            .lines()
            .filter(|l| l.contains("installed"))
            .count(),
        1,
        "{}",
        stdout(&out)
    );
    let out = cyber.run(
        &["hooks", "install", "--agent", "codex", "--workspace", "/x"],
        None,
    );
    assert!(!out.status.success());

    let start = format!(
        r#"{{"session_id":"019a","cwd":{cwd},"hook_event_name":"SessionStart","source":"startup","transcript_path":null}}"#
    );
    let out = run("session-start", &start);
    let printed: Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(
        printed["hookSpecificOutput"]["hookEventName"],
        "SessionStart"
    );
    let block = printed["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(
        block.starts_with("# Start here\n\nRead the protocol first."),
        "{block}"
    );
    let record = cyber.session("codex-019a");
    assert_eq!(record["tool"], "codex");
    assert_eq!(record["derived"], false);
    assert_eq!(record["context_start"], block);

    let prompt = |extra: &str| {
        format!(r#"{{"session_id":"019a","cwd":{cwd},"prompt":"the retry policy, please"{extra}}}"#)
    };
    assert_eq!(stdout(&run("prompt", &prompt(r#","agent_id":"a1""#))), "");
    let out = run("prompt", &prompt(""));
    let printed: Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(
        printed["hookSpecificOutput"]["hookEventName"],
        "UserPromptSubmit"
    );
    assert!(printed["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap()
        .contains("- Retry policy: Retries back off."));
    assert_eq!(
        cyber.session("codex-019a")["task"],
        "the retry policy, please"
    );
    assert_eq!(stdout(&run("prompt", &prompt(""))), "");

    let transcript = cyber.user_home.path().join("rollout-x.jsonl");
    fs::write(
        &transcript,
        concat!(
            r#"{"timestamp":"2026-11-02T10:00:00Z","type":"session_meta","payload":{"id":"019a","timestamp":"2026-11-02T10:00:00Z"}}"#, "\n",
            r#"{"timestamp":"2026-11-02T10:00:01Z","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"first"}]}}"#, "\n",
            r#"{"timestamp":"2026-11-02T10:00:02Z","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Done; key sk-ant-api03-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA kept out."}]}}"#, "\n",
        ),
    )
    .unwrap();
    let end = format!(
        r#"{{"session_id":"019a","cwd":{cwd},"transcript_path":{}}}"#,
        Value::from(transcript.display().to_string())
    );
    run("session-end", &end);
    let record = cyber.session("codex-019a");
    let handoff = record["handoff"].as_str().unwrap();
    assert!(
        handoff.starts_with("Done; key ") && !handoff.contains("sk-ant-"),
        "{handoff}"
    );
    assert_eq!(record["handoff_derived"], true);
    assert!(record["no_change_reason"].is_null());
    assert!(record["ended"].is_string());

    let start2 = start.replace("019a", "019b");
    run("session-start", &start2);
    run(
        "session-end",
        &format!(r#"{{"session_id":"019b","cwd":{cwd},"transcript_path":"/nonexistent"}}"#),
    );
    assert_eq!(
        cyber.session("codex-019b")["no_change_reason"],
        "unspecified"
    );

    let outside = cyber.user_home.path().display().to_string();
    for hook in ["session-start", "prompt", "session-end"] {
        let out = run(
            hook,
            &format!(
                r#"{{"session_id":"019c","cwd":{},"prompt":"hi"}}"#,
                Value::from(outside.as_str())
            ),
        );
        assert_eq!(stdout(&out), "", "{hook}");
        assert_eq!(stderr(&out), "", "{hook}");
    }
    assert!(!cyber
        .workspace
        .join(".cyber/sessions/codex-019c.json")
        .exists());

    let out = cyber.run(&["hooks", "uninstall", "--agent", "codex"], None);
    assert!(
        stdout(&out).contains("removed     ~/.codex/hooks.json\n"),
        "{}",
        stdout(&out)
    );
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "{\n  \"hooks\": {}\n}\n"
    );
}

#[test]
fn gemini_hooks_act_only_in_the_workspace_and_answer_in_json() {
    let cyber = Cyber::init();
    fs::write(
        cyber.workspace.join("notes/Retry policy.md"),
        "# Retry policy\n\nRetries back off.\n",
    )
    .unwrap();
    let app = cyber.workspace.join("app");
    fs::create_dir(&app).unwrap();
    let cwd = Value::from(app.display().to_string());
    let run = |hook: &str, input: &str| {
        let out = cyber.run(&["hook", hook, "--agent", "gemini"], Some(input));
        assert!(out.status.success(), "{hook} {input}");
        out
    };

    let file = cyber.user_home.path().join(".gemini/settings.json");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, r#"{"mcpServers": {"x": {"command": "x"}}}"#).unwrap();
    let out = cyber.run(&["hooks", "install", "--agent", "gemini"], None);
    assert!(
        stdout(&out).contains("installed   ~/.gemini/settings.json\n"),
        "{}",
        stdout(&out)
    );
    let settings: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(settings["mcpServers"]["x"]["command"], "x");
    let command = settings["hooks"]["BeforeAgent"][0]["hooks"][0]["command"]
        .as_str()
        .unwrap();
    assert!(
        command.starts_with('/') && command.ends_with("/cyber hook prompt --agent gemini"),
        "{command}"
    );

    let start = format!(
        r#"{{"session_id":"g1","cwd":{cwd},"hook_event_name":"SessionStart","source":"startup","transcript_path":null,"timestamp":"2026-11-02T10:00:00Z"}}"#
    );
    let printed: Value = serde_json::from_str(&stdout(&run("session-start", &start))).unwrap();
    assert_eq!(
        printed["hookSpecificOutput"]["hookEventName"],
        "SessionStart"
    );
    assert!(printed["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap()
        .starts_with("# Start here"));
    assert_eq!(cyber.session("gemini-g1")["tool"], "gemini");

    let prompt = format!(
        r#"{{"session_id":"g1","cwd":{cwd},"hook_event_name":"BeforeAgent","prompt":"the retry policy, please"}}"#
    );
    let printed: Value = serde_json::from_str(&stdout(&run("prompt", &prompt))).unwrap();
    assert_eq!(
        printed["hookSpecificOutput"]["hookEventName"],
        "BeforeAgent"
    );
    assert!(printed["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap()
        .contains("- Retry policy: Retries back off."));
    assert_eq!(stdout(&run("prompt", &prompt)), "");

    let transcript = cyber
        .user_home
        .path()
        .join(".gemini/tmp/p/chats/session-x.jsonl");
    fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    fs::write(
        &transcript,
        concat!(
            r#"{"sessionId":"g1","startTime":"2026-11-02T10:00:00Z"}"#, "\n",
            r#"{"id":"a","timestamp":"2026-11-02T10:00:01Z","type":"gemini","content":"done, see retry.ts"}"#, "\n",
        ),
    )
    .unwrap();
    let end = format!(
        r#"{{"session_id":"g1","cwd":{cwd},"hook_event_name":"SessionEnd","transcript_path":{}}}"#,
        Value::from(transcript.display().to_string())
    );
    run("session-end", &end);
    let record = cyber.session("gemini-g1");
    assert_eq!(record["handoff"], "done, see retry.ts");

    let elsewhere = r#"{"session_id":"g2","cwd":"/","hook_event_name":"SessionStart"}"#;
    assert_eq!(stdout(&run("session-start", elsewhere)), "");
}

#[test]
fn codex_hooks_without_a_set_up_cyber_say_nothing() {
    let home = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_cyber"))
        .args(["hook", "session-start", "--agent", "codex"])
        .env("CYBER_HOME", home.path().join("none"))
        .env("HOME", home.path())
        .env_remove("CODEX_HOME")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(br#"{"session_id":"s","cwd":"/tmp"}"#)
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    assert_eq!(stdout(&out), "");
    assert_eq!(stderr(&out), "");
}

#[test]
fn ingest_recall_log_and_doctor() {
    let cyber = Cyber::init();
    let copies = cyber.home.path().join("transcripts");
    fixtures_in(&copies, &cyber.workspace);
    let config = format!(
        "workspace = \"{}\"\ntranscript_roots = [\"{}/claude-code\", \"{}/codex\"]\n\
         model_command = []\n",
        cyber.workspace.display(),
        copies.display(),
        copies.display(),
    );
    fs::write(cyber.home.path().join("config.toml"), config).unwrap();

    let out = cyber.run(&["ingest"], None);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "indexed 3 files, skipped 0, derived 3 sessions\n"
    );
    let out = cyber.run(&["ingest"], None);
    assert_eq!(
        stdout(&out),
        "indexed 0 files, skipped 3, derived 0 sessions\n"
    );

    let codex = "codex-01900000-c0de-7000-8000-000000000001";
    let out = cyber.run(&["recall", "retry backoff"], None);
    assert!(out.status.success(), "{}", stderr(&out));
    let lines = stdout(&out);
    assert!(
        lines
            .lines()
            .any(|line| line.starts_with(&format!("{codex} codex "))),
        "{lines}"
    );
    let out = cyber.run(
        &["recall", "--json", "--limit", "500", "retry backoff"],
        None,
    );
    assert!(out.status.success(), "{}", stderr(&out));
    for line in stdout(&out).lines() {
        let hit: Value = serde_json::from_str(line).unwrap();
        for key in [
            "session",
            "tool",
            "ordinal",
            "ts",
            "role",
            "tool_name",
            "snippet",
            "score",
        ] {
            assert!(hit.get(key).is_some(), "{line} lacks {key}");
        }
        assert!(hit["ordinal"].is_u64(), "{line}");
        assert!(!hit["snippet"].as_str().unwrap().contains('\n'));
    }
    let out = cyber.run(&["recall", "AKIAFAKEFAKEFAKE0000"], None);
    assert!(
        stdout(&out).starts_with("no turn matches \"AKIAFAKEFAKEFAKE0000\"\n"),
        "{}",
        stdout(&out)
    );
    let out = cyber.run(&["recall", "AKIAFAKEFAKEFAKE0000", "--json"], None);
    assert_eq!(stdout(&out), "");
    let out = cyber.run(&["recall", "--raw", "AND AND"], None);
    assert_eq!(out.status.code(), Some(1));
    assert!(!stderr(&out).is_empty());

    let out = cyber.run(&["log"], None);
    assert!(out.status.success(), "{}", stderr(&out));
    let path = PathBuf::from(stdout(&out).trim_end());
    assert_eq!(path, cyber.workspace.join("notes/Session log.md"));
    assert!(fs::read_to_string(&path)
        .unwrap()
        .starts_with("# Session log\n"));
    let out = cyber.run(&["log", "--stdout"], None);
    assert!(stdout(&out).contains(&format!("codex {codex} — (no task)")));

    let out = cyber.run(&["doctor"], None);
    assert!(out.status.success(), "{}", stdout(&out));
    assert!(stdout(&out).starts_with("check | status | detail\n"));
    let snapshot = cyber
        .workspace
        .join(".cyber/snapshots/01JC9X4Q3A8M2K7N5P6R8S9T0V");
    fs::create_dir_all(&snapshot).unwrap();
    let out = cyber.run(&["doctor"], None);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stdout(&out).contains("snapshots | problem"),
        "{}",
        stdout(&out)
    );
}

use cyber_core::adapters::Role;
use cyber_core::index::{Index, SessionSource, Turn};
use cyber_core::records::{
    Evidence, Proposal, ProposalKind, Receipt, Session, Tool as RecordTool, Verdict,
};
use cyber_core::redact::redact;
use time::macros::datetime;

const PROPOSAL: &str = "01JC9X4Q3A8M2K7N5P6R8S9T0V";
const CONFIRM: &str = "01JC9X4Q3A8M2K7N5P6R8S9T1A";
const REJECT: &str = "01JC9X4Q3A8M2K7N5P6R8S9T1B";
const OTHER: &str = "01JC9X4Q3A8M2K7N5P6R8S9T0W";

impl Cyber {
    fn index_turns(&self, id: &str) {
        let mut index = Index::open(self.home.path(), true).unwrap();
        let ts = datetime!(2026-11-08 03:00:00 UTC);
        let turns = [
            Turn {
                ordinal: 0,
                role: Role::User,
                ts,
                tool_name: None,
                text: redact("fix the\nretry backoff"),
            },
            Turn {
                ordinal: 1,
                role: Role::Tool,
                ts,
                tool_name: Some("Bash".into()),
                text: redact("cargo test"),
            },
        ];
        let path = PathBuf::from(format!("/synthetic/{id}.jsonl"));
        index
            .replace_session(
                &SessionSource {
                    id,
                    tool: RecordTool::ClaudeCode,
                    transcript_path: &path,
                    file_hash: "0",
                },
                &turns,
            )
            .unwrap();
    }

    fn write_session(&self, id: &str) {
        let session = Session {
            id: id.to_owned(),
            tool: RecordTool::ClaudeCode,
            task: "retry".into(),
            task_seen: true,
            context_bytes_at_start: 0,
            started: datetime!(2026-11-08 03:00:00 UTC),
            ended: Some(datetime!(2026-11-08 03:30:00 UTC)),
            notes_touched: vec![],
            handoff: None,
            handoff_derived: false,
            no_change_reason: None,
            context_start: None,
            context_prompt: None,
            derived: false,
        };
        session
            .save(&self.workspace.join(format!(".cyber/sessions/{id}.json")))
            .unwrap();
    }

    fn write_proposal(&self, id: &str, note: &str, evidence: &[(&str, u32)]) {
        let proposal = Proposal {
            id: id.parse().unwrap(),
            pass: "verify".into(),
            note: note.into(),
            kind: ProposalKind::Replace,
            before_hash: "a".repeat(64),
            after_hash: "b".repeat(64),
            old: "Read the\nprotocol".into(),
            new: "Read the protocol twice".into(),
            evidence: evidence
                .iter()
                .map(|(session, ordinal)| Evidence {
                    session: (*session).into(),
                    ordinal: *ordinal,
                })
                .collect(),
            reason: "the log says so".into(),
        };
        proposal
            .save(&self.workspace.join(format!(".cyber/proposals/{id}.json")))
            .unwrap();
    }

    fn write_receipt(&self, id: &str, proposal: &str, verdict: Verdict, applied: bool) {
        let receipt = Receipt {
            id: id.parse().unwrap(),
            proposal: proposal.parse().unwrap(),
            proposal_hash: "c".repeat(64),
            before_hash: "a".repeat(64),
            after_hash: "b".repeat(64),
            reviewer: "verify-reviewer".into(),
            invocation: "claude".into(),
            verdict,
            notes: "looks\nright".into(),
            at: datetime!(2026-11-08 04:00:00 UTC),
            applied: applied.then_some(datetime!(2026-11-08 04:00:01 UTC)),
            snapshot: None,
            runner: None,
        };
        receipt
            .save(&self.workspace.join(format!(".cyber/receipts/{id}.json")))
            .unwrap();
    }

    fn fail(&self, args: &[&str]) -> String {
        let out = self.run(args, None);
        assert_eq!(
            out.status.code(),
            Some(1),
            "{}{}",
            stdout(&out),
            stderr(&out)
        );
        assert_eq!(stdout(&out), "");
        stderr(&out)
    }

    fn ok(&self, args: &[&str]) -> String {
        let out = self.run(args, None);
        assert!(out.status.success(), "{}", stderr(&out));
        stdout(&out)
    }
}

fn json_lines(text: &str) -> Vec<Value> {
    text.lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

#[test]
fn show_day_prints_the_rollup_of_a_day() {
    let cyber = Cyber::init();
    assert_eq!(
        cyber.fail(&["show", "day", "2026-11-08"]),
        format!(
            "no rollup in {}: run cyber ingest, which writes it\n",
            cyber.home.path().display()
        )
    );
    cyber.index_turns("s1");
    let index = Index::open(cyber.home.path(), false).unwrap();
    cyber_core::rollup::refresh(cyber.home.path(), None, &index).unwrap();

    let text = cyber.ok(&["show", "day", "2026-11-08", "--offset", "+00:00"]);
    assert_eq!(
        text,
        "2026-11-08: 1 sessions, 0 sub-agents, 2 turns, 0 edits, 0 pull requests opened, 0 merged\n\
         fix the · - · 2 turns · 0 edits · interrupted · s1\n"
    );
    let text = cyber.ok(&["show", "day", "2026-11-08", "--offset", "-05:00"]);
    assert!(text.starts_with("2026-11-08: 0 sessions"), "{text}");
    for (tz, sessions) in [("UTC0", "1 sessions"), ("EST5", "0 sessions")] {
        let out = cyber.run_env(&["show", "day", "2026-11-08"], None, &[("TZ", tz)]);
        let text = stdout(&out);
        assert!(
            text.starts_with(&format!("2026-11-08: {sessions}")),
            "TZ={tz}: {text}"
        );
    }
    let value: Value =
        serde_json::from_str(&cyber.ok(&["show", "day", "2026-11-08", "--json"])).unwrap();
    assert_eq!(value["rows"][0]["id"], "s1");
    assert_eq!(value["rows"][0]["ending"], "interrupted");
    assert!(cyber.fail(&["show", "day", "8 Nov"]).contains("YYYY-MM-DD"));
}

#[test]
fn show_session_prints_the_log_line_and_the_turns() {
    let cyber = Cyber::init();
    cyber.write_session("s1");
    assert_eq!(
        cyber.fail(&["show", "session", "s1"]),
        "no index; run cyber ingest\n"
    );
    cyber.index_turns("s1");
    cyber.index_turns("orphan");

    let log = cyber.ok(&["log", "--stdout"]);
    let line = log.lines().find(|l| l.starts_with("- ")).unwrap();
    let text = cyber.ok(&["show", "session", "s1"]);
    assert_eq!(
        text,
        format!("{line}\ntitle: fix the\n0 user fix the retry backoff\n1 tool Bash cargo test\n")
    );
    assert!(line.contains("turns 2"));

    let lines = json_lines(&cyber.ok(&["show", "session", "s1", "--json"]));
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0], cyber.session("s1"));
    assert_eq!(lines[1]["ordinal"], 0);
    assert_eq!(lines[1]["text"], "fix the\nretry backoff");
    assert_eq!(lines[1]["tool_name"], Value::Null);
    assert_eq!(lines[1]["ts"], "2026-11-08T03:00:00.000000Z");
    assert_eq!(lines[2]["tool_name"], "Bash");
    assert!(cyber
        .ok(&["show", "session", "s1", "--json"])
        .lines()
        .all(|l| !l.contains('\n')));

    let text = cyber.ok(&["show", "session", "orphan"]);
    assert!(text.starts_with("(no session record)\ntitle: "), "{text}");
    let lines = json_lines(&cyber.ok(&["show", "session", "orphan", "--json"]));
    assert_eq!(lines[0], Value::Null);
    assert_eq!(lines.len(), 3);

    cyber.write_session("quiet");
    let text = cyber.ok(&["show", "session", "quiet"]);
    assert!(text.ends_with("\nno indexed turns\n"), "{text}");
    assert!(text.starts_with("- 03:00 claude-code quiet"), "{text}");
    assert_eq!(
        json_lines(&cyber.ok(&["show", "session", "quiet", "--json"])).len(),
        1
    );

    assert_eq!(
        cyber.fail(&["show", "session", "nope"]),
        "no indexed session nope (cyber fleet lists today's sessions, cyber show day <date> a day's)\n"
    );
    assert_eq!(
        cyber.fail(&["show", "session", "bad/id"]),
        "invalid session id \"bad/id\"\n"
    );
}

#[test]
fn show_proposal_prints_receipts_and_evidence() {
    let cyber = Cyber::init();
    cyber.index_turns("s1");
    cyber.write_proposal(PROPOSAL, "notes/START HERE.md", &[("s1", 1), ("s2", 7)]);
    cyber.write_receipt(REJECT, PROPOSAL, Verdict::Reject, false);
    cyber.write_receipt(CONFIRM, PROPOSAL, Verdict::Confirm, true);
    cyber.write_receipt("01JC9X4Q3A8M2K7N5P6R8S9T1C", OTHER, Verdict::Confirm, true);

    let text = cyber.ok(&["show", "proposal", PROPOSAL]);
    assert_eq!(
        text,
        format!(
            "proposal {PROPOSAL} verify notes/START HERE.md replace\n\
             old: Read the protocol\nnew: Read the protocol twice\nreason: the log says so\n\
             receipt {CONFIRM} confirm verify-reviewer applied 2026-11-08T04:00:01Z looks right\n\
             receipt {REJECT} reject verify-reviewer applied no looks right\n\
             evidence s1 1 tool cargo test\n\
             evidence s2 7 (not in the index)\n"
        )
    );
    let value = json_lines(&cyber.ok(&["show", "proposal", PROPOSAL, "--json"]));
    assert_eq!(value.len(), 1);
    let value = &value[0];
    let on_disk: Value = serde_json::from_str(
        &fs::read_to_string(
            cyber
                .workspace
                .join(format!(".cyber/proposals/{PROPOSAL}.json")),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(value["proposal"], on_disk);
    assert_eq!(value["receipts"].as_array().unwrap().len(), 2);
    assert_eq!(value["receipts"][0]["id"], CONFIRM);
    assert_eq!(value["evidence"][0]["session"], "s1");
    assert_eq!(value["evidence"][0]["ordinal"], 1);
    assert_eq!(value["evidence"][0]["tool_name"], "Bash");
    assert_eq!(
        value["evidence"][1],
        serde_json::json!({"session": "s2", "ordinal": 7, "missing": true})
    );

    assert_eq!(
        cyber.fail(&["show", "proposal", OTHER]),
        format!("no proposal {OTHER}\n")
    );
    let err = cyber.fail(&["show", "proposal", "nope"]);
    assert!(err.starts_with("not a proposal id: nope"), "{err}");
}

#[test]
fn show_note_prints_lint_findings_and_receipts() {
    let cyber = Cyber::init();
    fs::write(
        cyber.workspace.join("notes/Topic.md"),
        "---\ntype: policy\n---\n# Topic\n\nSee [[Missing note]].\n",
    )
    .unwrap();
    cyber.write_proposal(PROPOSAL, "./notes/Topic.md", &[]);
    cyber.write_receipt(CONFIRM, PROPOSAL, Verdict::Confirm, true);
    cyber.write_proposal(OTHER, "notes/START HERE.md", &[]);
    cyber.write_receipt(REJECT, OTHER, Verdict::Reject, false);

    let text = cyber.ok(&["show", "note", "notes/Topic.md"]);
    assert_eq!(
        text,
        format!(
            "lint dangling-link [[Missing note]]\n\
             receipt {CONFIRM} confirm {PROPOSAL} 2026-11-08T04:00:01Z\n"
        )
    );
    let same = cyber.ok(&["show", "note", "./notes/Topic.md"]);
    assert_eq!(same, text);
    let value = json_lines(&cyber.ok(&["show", "note", "notes/Topic.md", "--json"]));
    assert_eq!(value.len(), 1);
    assert_eq!(value[0]["note"], "notes/Topic.md");
    assert_eq!(
        value[0]["lint"],
        serde_json::json!([{"kind": "dangling-link", "detail": "[[Missing note]]"}])
    );
    assert_eq!(value[0]["receipts"].as_array().unwrap().len(), 1);
    assert_eq!(value[0]["receipts"][0]["id"], CONFIRM);

    assert_eq!(
        cyber.ok(&["show", "note", "notes/START HERE.md"]),
        format!("receipt {REJECT} reject {OTHER} no\n")
    );

    assert_eq!(
        cyber.fail(&["show", "note", "notes/Gone.md"]),
        "no note notes/Gone.md\n"
    );
    for outside in ["../x.md", ".cyber/cyber.toml", "README.md"] {
        let err = cyber.fail(&["show", "note", outside]);
        assert!(err.starts_with("not a note inside notes_dir"), "{err}");
    }
}

#[test]
fn context_json_matches_the_text_and_the_omitted_lines() {
    let cyber = Cyber::init();
    let settings = cyber.workspace.join(".cyber/cyber.toml");
    let toml = fs::read_to_string(&settings).unwrap();
    let toml = toml.replace(
        "required_notes = []",
        "required_notes = [\"notes/START HERE.md\"]",
    );
    assert!(toml.contains("START HERE"), "{toml}");
    fs::write(&settings, toml).unwrap();
    let text = cyber.ok(&["context", "--task", "protocol"]);
    let out = cyber.run(&["context", "--task", "protocol", "--json"], None);
    assert!(out.status.success(), "{}", stderr(&out));
    let lines = json_lines(&stdout(&out));
    assert_eq!(lines.len(), 1);
    let value = &lines[0];
    assert_eq!(value["text"], text);
    assert_eq!(value["bytes"], text.len());
    assert_eq!(
        value["required"],
        serde_json::json!(["notes/START HERE.md"])
    );
    assert!(value["relevant"].is_array());
    assert!(value["budget"].as_u64().unwrap() > 0);
    assert_eq!(value["omitted"], serde_json::json!([]));

    let plain = cyber.run(&["context", "--task", "protocol", "--budget", "100"], None);
    let json = cyber.run(
        &["context", "--task", "protocol", "--budget", "100", "--json"],
        None,
    );
    assert!(plain.status.success() && json.status.success());
    let value = &json_lines(&stdout(&json))[0];
    assert_eq!(value["budget"], 100);
    let omitted: Vec<String> = value["omitted"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| format!("omitted: {} ({})", o["part"].as_str().unwrap(), o["bytes"]))
        .collect();
    assert_eq!(omitted.join("\n"), stderr(&plain).trim_end());
    assert_eq!(value["text"], stdout(&plain));

    let err = cyber.fail(&["context", "--budget", "10", "--json"]);
    assert!(err.starts_with("context over budget: "), "{err}");
    assert_eq!(
        cyber.fail(&["context", "--session", "nope", "--json"]),
        "no session nope\n"
    );
}

fn plugin_hook(
    home: &std::path::Path,
    user_home: &std::path::Path,
    claude_dir: &std::path::Path,
    cwd: &std::path::Path,
    input: &str,
) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_cyber"))
        .args(["hook", "session-start", "--plugin"])
        .current_dir(cwd)
        .env("CYBER_HOME", home)
        .env("HOME", user_home)
        .env("CLAUDE_CONFIG_DIR", claude_dir)
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("RUST_LOG")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(input.as_bytes()).unwrap();
    drop(stdin);
    child.wait_with_output().unwrap()
}

#[test]
fn the_plugin_hook_is_silent_unless_it_has_notes_to_give_and_nobody_gave_them() {
    let claude = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let elsewhere = fs::canonicalize(elsewhere.path()).unwrap();
    let n = std::cell::Cell::new(0);
    let with_id = |id: &str, cwd: &std::path::Path| {
        format!(
            r#"{{"session_id":"{id}","hook_event_name":"SessionStart","source":"startup","cwd":{}}}"#,
            Value::from(cwd.display().to_string())
        )
    };
    let input = |cwd: &std::path::Path| {
        n.set(n.get() + 1);
        with_id(&format!("p{}", n.get()), cwd)
    };
    let silent = |out: &Output, what: &str| {
        assert!(out.status.success(), "{what}");
        assert_eq!(stdout(out), "", "{what}");
        assert_eq!(stderr(out), "", "{what}");
    };

    let empty = tempfile::tempdir().unwrap();
    let out = plugin_hook(
        empty.path(),
        empty.path(),
        claude.path(),
        &elsewhere,
        &input(&elsewhere),
    );
    silent(&out, "not set up");

    let history = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_cyber"))
        .arg("init")
        .current_dir(&elsewhere)
        .env("CYBER_HOME", history.path())
        .env("HOME", history.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let out = plugin_hook(
        history.path(),
        history.path(),
        claude.path(),
        &elsewhere,
        &input(&elsewhere),
    );
    silent(&out, "history only");

    let cyber = Cyber::init();
    let run = |cwd: &std::path::Path, stdin: &str| {
        plugin_hook(
            cyber.home.path(),
            cyber.user_home.path(),
            claude.path(),
            cwd,
            stdin,
        )
    };
    silent(
        &run(&elsewhere, &input(&elsewhere)),
        "outside the workspace",
    );
    let block = format!(
        "# Start here\n\nRead the protocol first.\n\n{}\n",
        cyber_core::context::REMEMBER_LINE
    );
    let ws = cyber.workspace.clone();
    let sub = ws.join("app/src");
    fs::create_dir_all(&sub).unwrap();
    for cwd in [&ws, &sub] {
        let out = run(&elsewhere, &input(cwd));
        assert!(out.status.success());
        assert_eq!(
            stdout(&out).trim_end(),
            block.trim_end(),
            "{}",
            cwd.display()
        );
        assert_eq!(stderr(&out), "");
    }
    assert!(
        !ws.join(".cyber/sessions").exists()
            || fs::read_dir(ws.join(".cyber/sessions"))
                .unwrap()
                .next()
                .is_none()
    );
    let line = last_line(cyber.home.path());
    assert_eq!(
        (&line["agent"], &line["event"], &line["outcome"]),
        (
            &Value::from("claude-code"),
            &Value::from("start"),
            &Value::from("delivered")
        )
    );
    let again = format!("p{}", n.get());
    silent(
        &run(&elsewhere, &with_id(&again, &sub)),
        "the same start again",
    );
    assert_eq!(last_line(cyber.home.path())["why"], "claimed");
    let out = run(&ws, r#"{"session_id":"p-no-cwd"}"#);
    assert_eq!(stdout(&out).trim_end(), block.trim_end());
    silent(&run(&elsewhere, "not json"), "not json, outside");
    assert_eq!(last_line(cyber.home.path())["why"], "input");

    let hook = r#"{"hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": "cyber hook session-start"}]}]}}"#;
    for file in [
        ws.join(".claude/settings.json"),
        ws.join(".claude/settings.local.json"),
        sub.join(".claude/settings.json"),
        claude.path().join("settings.json"),
    ] {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, hook).unwrap();
        silent(&run(&elsewhere, &input(&sub)), &file.display().to_string());
        fs::write(&file, "not json").unwrap();
        let out = run(&elsewhere, &input(&sub));
        assert_eq!(
            stdout(&out).trim_end(),
            block.trim_end(),
            "{}",
            file.display()
        );
        fs::remove_file(&file).unwrap();
    }
    let out = cyber.run(
        &["hooks", "install", "--workspace", &ws.display().to_string()],
        None,
    );
    assert!(out.status.success(), "{}", stderr(&out));
    silent(&run(&elsewhere, &input(&ws)), "after hooks install");
}

fn fixtures_in(to: &Path, cwd: &Path) {
    fn copy(from: &Path, to: &Path, cwd: &str) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy(&entry.path(), &target, cwd);
            } else {
                let text = fs::read_to_string(entry.path()).unwrap();
                fs::write(target, text.replace("/work/example", cwd)).unwrap();
            }
        }
    }
    let cwd = cwd.display().to_string();
    for tool in ["claude-code", "codex"] {
        copy(&Path::new(FIXTURES).join(tool), &to.join(tool), &cwd);
    }
}

fn kept_rule(
    cyber: &Cyber,
    id: &str,
    rule: &str,
    terms: &[&str],
    sessions: usize,
    scope: &str,
    note: Option<&str>,
) {
    let record = serde_json::json!({
        "protocol": "CYBER_V1",
        "id": id,
        "kind": "correction",
        "key": terms.join(" "),
        "terms": terms,
        "title": rule,
        "rule": rule,
        "target": note.map(|n| serde_json::json!({"note": n, "section": null, "new": false})),
        "evidence": [],
        "seen": {"sessions": sessions, "profiles": [], "first": "2026-11-01T00:00:00Z", "last": "2026-11-02T00:00:00Z"},
        "status": "kept",
        "created": "2026-11-01T00:00:00Z",
        "updated": "2026-11-02T00:00:00Z",
        "kept": {"receipt": "01JE0000000000000000000000", "at": "2026-11-02T00:00:00Z", "edited": false},
        "scope": scope,
    });
    let dir = cyber.home.path().join("lessons");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(format!("{id}.json")), record.to_string()).unwrap();
}

#[test]
fn a_start_with_no_room_for_its_rules_cache_still_prints_the_rules() {
    let cyber = Cyber::init();
    kept_rule(
        &cyber,
        "01JE0000000000000000000001",
        "Use pnpm in every repository, never npm.",
        &["pnpm", "npm"],
        3,
        "machine",
        None,
    );
    fs::write(cyber.home.path().join("cache"), "not a folder").unwrap();
    let start = r#"{"session_id":"r1","hook_event_name":"SessionStart","source":"startup"}"#;
    let out = cyber.run(&["hook", "session-start"], Some(start));
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("- Use pnpm in every repository, never npm."));
}

fn fleet_copy(cyber: &Cyber, source: &str, lessons: &[(u32, &str)]) {
    let entries: Vec<Value> = lessons
        .iter()
        .map(|(n, text)| {
            let id = format!("01J{n:023}");
            serde_json::json!({
                "kind": "fleet-lesson",
                "record": {
                    "author": {"id": "01J00000000000000000000001", "kind": "person"},
                    "base_version": null,
                    "body": {"lesson_id": id, "text": text},
                    "cyber_version": "1.0.0",
                    "deleted": false,
                    "id": id,
                    "kind": "fleet-lesson",
                    "min_cyber_version": "1.0.0",
                    "org_id": "01J000000000000000000000A1",
                    "protocol": "CYBER_V1",
                    "seq": n,
                    "version": 1,
                    "written_at": "2026-12-12T09:00:00.000Z"
                },
                "remote": false
            })
        })
        .collect();
    let manifest = serde_json::json!({
        "protocol": "CYBER_V1",
        "api": 1,
        "stream": "fleet:01J000000000000000000000A1",
        "seq": 1,
        "synced_at": "2026-12-13T05:00:00.000Z",
        "entries": entries,
    });
    let dir = cyber.home.path().join("fleet").join(source);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
}

#[test]
fn a_local_fleet_lesson_reaches_the_start_block_and_a_hub_one_does_not() {
    let cyber = Cyber::init();
    kept_rule(
        &cyber,
        "01JE0000000000000000000001",
        "Use pnpm in every repository, never npm.",
        &["pnpm", "npm"],
        3,
        "machine",
        None,
    );
    fleet_copy(&cyber, "local", &[(1, "Never deploy on a Friday.")]);
    fleet_copy(&cyber, "hub", &[(2, "Hub only lesson.")]);
    let start = r#"{"session_id":"f1","hook_event_name":"SessionStart","source":"startup"}"#;
    let out = cyber.run(&["hook", "session-start"], Some(start));
    assert!(out.status.success(), "{}", stderr(&out));
    let printed = stdout(&out);
    assert!(
        printed.contains(
            "rules (kept from your corrections; follow them):\n- Use pnpm in every repository, never npm.\n- Never deploy on a Friday."
        ),
        "{printed}"
    );
    assert!(!printed.contains("Hub only lesson."), "{printed}");

    let elsewhere = tempfile::tempdir().unwrap();
    let input = serde_json::json!({"session_id": "f2", "cwd": elsewhere.path(), "hook_event_name": "SessionStart"}).to_string();
    let out = cyber.run(&["hook", "session-start", "--agent", "codex"], Some(&input));
    let v: Value = serde_json::from_str(stdout(&out).trim()).unwrap();
    let text = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(text.contains("- Never deploy on a Friday."), "{text}");
    assert!(!text.contains("Hub only lesson."), "{text}");

    let out = cyber.run(&["context"], None);
    assert!(out.status.success(), "{}", stderr(&out));
    let printed = stdout(&out);
    assert!(printed.contains("- Never deploy on a Friday."), "{printed}");
    assert!(!printed.contains("Hub only lesson."), "{printed}");
}

#[test]
fn kept_rules_reach_every_start_block_outside_the_workspace_and_on_a_new_topic() {
    let cyber = Cyber::init();
    fs::write(
        cyber.workspace.join("notes/Agent rules.md"),
        "# Agent rules\n\n- **Lint.** Run the linter before every commit. <!-- cyber:lesson L-01JE0000000000000000000003 -->\n",
    )
    .unwrap();
    kept_rule(
        &cyber,
        "01JE0000000000000000000001",
        "Use pnpm in every repository, never npm.",
        &["pnpm", "npm"],
        3,
        "machine",
        None,
    );
    kept_rule(
        &cyber,
        "01JE0000000000000000000002",
        "Build the Android app with the gradle wrapper, never a global gradle.",
        &["androi", "gradle", "wrappe"],
        2,
        "machine",
        None,
    );
    kept_rule(
        &cyber,
        "01JE0000000000000000000003",
        "Run the linter before every commit.",
        &["linter", "commit"],
        2,
        "workspace",
        Some("notes/Agent rules.md"),
    );
    kept_rule(
        &cyber,
        "01JE0000000000000000000004",
        "Deploy only on Tuesdays.",
        &["deploy", "tuesda"],
        9,
        "workspace",
        Some("notes/Agent rules.md"),
    );

    let start = r#"{"session_id":"r1","hook_event_name":"SessionStart","source":"startup"}"#;
    let out = cyber.run(&["hook", "session-start"], Some(start));
    assert!(out.status.success(), "{}", stderr(&out));
    let printed = stdout(&out);
    assert!(
        printed.contains("rules (kept from your corrections; follow them):\n- Use pnpm in every repository, never npm.\n- Build the Android app"),
        "{printed}"
    );
    assert!(
        printed.contains("- Run the linter before every commit."),
        "{printed}"
    );
    assert!(!printed.contains("Tuesdays"), "{printed}");
    assert!(printed.ends_with("\n"));
    assert!(cyber.home.path().join("cache/rules.json").is_file());
    let again = r#"{"session_id":"r1b","hook_event_name":"SessionStart","source":"startup"}"#;
    let second = stdout(&cyber.run(&["hook", "session-start"], Some(again)));
    let rules = |text: &str| text[text.find("rules (kept").unwrap()..].to_owned();
    assert_eq!(rules(&second), rules(&printed));

    let elsewhere = tempfile::tempdir().unwrap();
    let input = serde_json::json!({"session_id": "c9", "cwd": elsewhere.path(), "hook_event_name": "SessionStart"}).to_string();
    let out = cyber.run(&["hook", "session-start", "--agent", "codex"], Some(&input));
    let printed = stdout(&out);
    let v: Value = serde_json::from_str(printed.trim()).unwrap();
    let text = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(
        text.contains("Use pnpm") && text.contains("gradle"),
        "{text}"
    );
    assert!(!text.contains("linter"), "{text}");

    let u = std::cell::Cell::new(0);
    let at = |dir: &Path| {
        u.set(u.get() + 1);
        serde_json::json!({"session_id": format!("u{}", u.get()), "cwd": dir}).to_string()
    };
    let out = cyber.run(
        &["hook", "session-start", "--rules-only"],
        Some(&at(elsewhere.path())),
    );
    let printed = stdout(&out);
    assert!(
        printed.contains("Use pnpm") && !printed.contains("linter"),
        "{printed}"
    );
    let out = cyber.run(
        &["hook", "session-start", "--rules-only"],
        Some(&at(&cyber.workspace)),
    );
    assert!(stdout(&out).contains("linter"), "{}", stdout(&out));

    let out = cyber.run(&["hooks", "install", "--user"], None);
    assert!(out.status.success(), "{}", stderr(&out));
    let settings =
        fs::read_to_string(cyber.user_home.path().join(".claude/settings.json")).unwrap();
    assert!(settings.contains("hook session-start\""), "{settings}");
    assert!(settings.contains("hook prompt\""), "{settings}");
    assert!(!settings.contains("--rules-only"), "{settings}");
    for dir in [elsewhere.path(), cyber.workspace.as_path()] {
        let out = cyber.run(&["hook", "session-start", "--rules-only"], Some(&at(dir)));
        assert_eq!(stdout(&out), "", "{}", dir.display());
        let line = last_line(cyber.home.path());
        assert_eq!(line["outcome"], "skipped", "{line}");
        assert_eq!(line["why"], "hooked-elsewhere", "{line}");
    }

    let budget = (140 + cyber_core::context::REMEMBER_LINE.len() + 1).to_string();
    let out = cyber.run(
        &["config", "set", "rules_budget_bytes", &budget, "--yes"],
        None,
    );
    assert!(out.status.success(), "{}", stderr(&out));
    let start = r#"{"session_id":"r2","hook_event_name":"SessionStart","source":"startup"}"#;
    let printed = stdout(&cyber.run(&["hook", "session-start"], Some(start)));
    assert!(
        printed.contains("Use pnpm") && !printed.contains("gradle"),
        "{printed}"
    );
    assert!(printed.contains("more: cyber lessons --all"), "{printed}");
    let prompt = |text: &str| {
        let input = serde_json::json!({"session_id": "r2", "prompt": text}).to_string();
        stdout(&cyber.run(&["hook", "prompt"], Some(&input)))
    };
    prompt("fix the checkout page totals");
    for i in 0..5 {
        assert_eq!(
            prompt(&format!("the checkout page totals are still wrong {i}")),
            ""
        );
    }
    let topic = prompt("now set up the android release build with gradle signing");
    assert!(
        topic.starts_with("For the new topic:\n- Build the Android app with the gradle wrapper"),
        "{topic}"
    );
    let logs = cyber.home.path().join("logs");
    let log: String = fs::read_dir(&logs)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("hooks-") && n.ends_with(".jsonl"))
        })
        .map(|p| fs::read_to_string(p).unwrap())
        .collect();
    let topic_line = log
        .lines()
        .find(|l| l.contains("\"event\":\"topic\""))
        .unwrap_or_else(|| panic!("no topic line in {log}"));
    assert!(
        topic_line.contains("01JE0000000000000000000002"),
        "{topic_line}"
    );
    assert!(
        topic_line.contains("\"outcome\":\"delivered\""),
        "{topic_line}"
    );
    assert!(
        !log.contains("signing") && !log.contains("checkout"),
        "{log}"
    );
    assert!(!logs.join("injections.jsonl").exists());
}

fn pending_rule(cyber: &Cyber, id: &str, rule: &str, sessions: usize) {
    pending_rule_in(cyber, id, rule, sessions, false);
}

fn pending_person_rule(cyber: &Cyber, id: &str, rule: &str, sessions: usize) {
    pending_rule_in(cyber, id, rule, sessions, true);
}

fn pending_rule_in(cyber: &Cyber, id: &str, rule: &str, sessions: usize, person: bool) {
    let record = serde_json::json!({
        "protocol": "CYBER_V1",
        "id": id,
        "kind": "correction",
        "key": "k",
        "terms": ["k"],
        "title": rule,
        "rule": rule,
        "target": if person { Value::Null } else { serde_json::json!({"note": "notes/Agent rules.md", "section": null, "new": false}) },
        "evidence": [],
        "seen": {"sessions": sessions, "profiles": [], "first": "2026-11-01T00:00:00Z", "last": "2026-11-02T00:00:00Z"},
        "status": "pending",
        "created": "2026-11-01T00:00:00Z",
        "updated": "2026-11-02T00:00:00Z",
        "scope": if person { "machine" } else { "workspace" },
    });
    let dir = cyber.home.path().join("lessons");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(format!("{id}.json")), record.to_string()).unwrap();
}

#[test]
fn the_first_typed_prompt_of_the_day_asks_once_and_an_agent_records_only_that_answer() {
    let cyber = Cyber::init();
    fs::write(
        cyber.workspace.join("notes/Agent rules.md"),
        format!(
            "# Agent rules\n\n{}",
            "Agents read this note first.\n".repeat(8)
        ),
    )
    .unwrap();
    let (a, b, c, d) = (
        "01JF0000000000000000000001",
        "01JF0000000000000000000002",
        "01JF0000000000000000000003",
        "01JF0000000000000000000004",
    );
    pending_person_rule(&cyber, a, "Run the linter before every commit.", 4);
    pending_person_rule(&cyber, b, "Use pnpm, never npm.", 3);
    pending_person_rule(&cyber, c, "Write commit messages in the imperative.", 2);
    pending_person_rule(&cyber, d, "Keep pull requests under 400 lines.", 1);
    let start = |id: &str| {
        let input =
            serde_json::json!({"session_id": id, "hook_event_name": "SessionStart"}).to_string();
        stdout(&cyber.run(&["hook", "session-start"], Some(&input)))
    };
    assert!(!start("k0").contains("cyber drafted"));
    let next_day = || {
        let claims = cyber.home.path().join("hook-state/claims");
        for entry in fs::read_dir(claims).unwrap() {
            let path = entry.unwrap().path();
            if path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("summary-"))
            {
                fs::remove_file(path).unwrap();
            }
        }
    };
    let typed = |id: &str| {
        let input = serde_json::json!({
            "session_id": id,
            "hook_event_name": "UserPromptSubmit",
            "prompt": "fix the retry",
            "cwd": "/tmp",
        })
        .to_string();
        stdout(&cyber.run(&["hook", "prompt"], Some(&input)))
    };
    let first = typed("k1");
    assert!(
        first.contains("cyber drafted 3 rules from the person's corrections."),
        "{first}"
    );
    assert!(
        first.contains("1. Run the linter before every commit.   (seen in 4 sessions)"),
        "{first}"
    );
    assert!(
        first.contains(&format!("ids: 1 = {a}, 2 = {b}, 3 = {c}")),
        "{first}"
    );
    assert!(!first.contains("400 lines"));
    assert!(!typed("k1b").contains("cyber drafted"));
    next_day();
    let second = typed("k2");
    assert!(
        second.contains("cyber drafted 1 rule from") && second.contains(d),
        "{second}"
    );
    next_day();
    assert!(!typed("k3").contains("cyber drafted"));

    let claude = [("CLAUDECODE", "1")];
    let out = cyber.run_env(&["lessons", "keep", a], None, &claude);
    assert!(out.status.success(), "{}", stderr(&out));
    let record: Value = serde_json::from_str(
        &fs::read_to_string(cyber.home.path().join(format!("lessons/{a}.json"))).unwrap(),
    )
    .unwrap();
    assert_eq!(record["status"], "kept");
    assert_eq!(record["kept"]["by"], "agent");
    assert!(record["target"].is_null());
    assert_eq!(record["scope"], "machine");
    let out = cyber.run_env(&["lessons", "dismiss", b], None, &claude);
    assert!(out.status.success(), "{}", stderr(&out));

    pending_person_rule(&cyber, "01JF0000000000000000000005", "Never force-push.", 2);
    let out = cyber.run_env(
        &["lessons", "keep", "01JF0000000000000000000005"],
        None,
        &claude,
    );
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("an agent may only record their answer"),
        "{}",
        stderr(&out)
    );
    let out = cyber.run(&["lessons", "keep", "01JF0000000000000000000005"], None);
    assert!(out.status.success(), "{}", stderr(&out));

    let out = cyber.run(&["lessons", "undo", a], None);
    assert!(out.status.success(), "{}", stderr(&out));
    let record: Value = serde_json::from_str(
        &fs::read_to_string(cyber.home.path().join(format!("lessons/{a}.json"))).unwrap(),
    )
    .unwrap();
    assert_eq!(record["status"], "dismissed");
}

#[test]
fn memory_lines_show_as_support_and_pending_memory_lessons_retire() {
    let cyber = Cyber::init();
    let (rule, memory) = ("01JF0000000000000000000011", "01JF0000000000000000000012");
    let group = "01JF0000000000000000000013";
    pending_rule(&cyber, rule, "Use pnpm, never npm.", 2);
    let path = cyber.home.path().join(format!("lessons/{rule}.json"));
    let mut record: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    record["group"] = Value::from(group);
    fs::write(&path, record.to_string()).unwrap();
    pending_rule(&cyber, memory, "Always run the formatter.", 0);
    let path = cyber.home.path().join(format!("lessons/{memory}.json"));
    let mut record: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    record["source"] = Value::from("claude-code");
    record["scope"] = Value::from("machine");
    fs::write(&path, record.to_string()).unwrap();
    let store = serde_json::json!({
        "protocol": "CYBER_V1",
        "groups": [{
            "id": group,
            "lesson": rule,
            "created": "2026-11-01T00:00:00Z",
            "members": [{
                "at": "2026-11-01T00:00:00Z",
                "quote": "Use pnpm here.",
                "source": "memory",
                "memory": {"source": "claude-code", "file": "CLAUDE.md", "line": 3},
                "matched": "new",
            }],
        }],
    });
    fs::write(cyber.home.path().join("groups.json"), store.to_string()).unwrap();

    let listed = stdout(&cyber.run(&["lessons"], None));
    assert!(
        listed.contains("1 pending lesson came from agents' memory files"),
        "{listed}"
    );
    assert!(
        listed.contains("also in agents' memory: claude-code"),
        "{listed}"
    );

    let out = cyber.run(&["lessons", "retire-sources"], None);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains(memory), "{}", stdout(&out));
    let status = |id: &str| {
        let record: Value = serde_json::from_str(
            &fs::read_to_string(cyber.home.path().join(format!("lessons/{id}.json"))).unwrap(),
        )
        .unwrap();
        record["status"].as_str().unwrap().to_owned()
    };
    assert_eq!(status(memory), "pending");

    let out = cyber.run_env(
        &["lessons", "retire-sources", "--yes"],
        None,
        &[("CLAUDECODE", "1")],
    );
    assert!(!out.status.success());
    assert_eq!(status(memory), "pending");

    let out = cyber.run(&["lessons", "retire-sources", "--yes"], None);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("needs a terminal"),
        "{}",
        stderr(&out)
    );
    assert_eq!(status(memory), "pending");
    assert_eq!(status(rule), "pending");
}

#[test]
fn lessons_scan_days_is_one_to_thirty() {
    let cyber = Cyber::init();
    for days in ["0", "31"] {
        let out = cyber.run(&["lessons", "scan", "--candidates", "--days", days], None);
        assert_eq!(
            out.status.code(),
            Some(2),
            "--days {days}: {}",
            stdout(&out)
        );
        assert!(stderr(&out).contains("1..=30"), "{}", stderr(&out));
    }
    for days in ["1", "30"] {
        let out = cyber.run(&["lessons", "scan", "--candidates", "--days", days], None);
        assert_ne!(
            out.status.code(),
            Some(2),
            "--days {days}: {}",
            stderr(&out)
        );
    }
}

#[test]
fn the_lessons_help_states_what_the_code_does() {
    let cyber = Cyber::init();
    let dismiss = stdout(&cyber.run(&["lessons", "dismiss", "--help"], None));
    let want = format!(
        "recurs in {} more sessions, at least {} days later",
        cyber_core::lessons::DISMISSED_SESSIONS,
        cyber_core::lessons::DISMISSED_DAYS
    );
    assert!(dismiss.contains(&want), "{dismiss}");
    for args in [
        ["lessons", "keep", "--help"],
        ["lessons", "dismiss", "--help"],
        ["lessons", "retire-sources", "--help"],
        ["lessons", "markers", "--help"],
    ] {
        let help = stdout(&cyber.run(&args, None));
        let described = help
            .lines()
            .skip_while(|l| !l.starts_with("Arguments:") && !l.starts_with("Options:"))
            .filter(|l| l.trim_start().starts_with('<') || l.trim_start().starts_with("--yes"))
            .all(|l| l.split_whitespace().count() > 1 && l.trim().len() > 12);
        assert!(described, "{args:?}: {help}");
        assert!(
            !help
                .lines()
                .any(|l| l.trim() == "--yes" || l.trim() == "<ID>"),
            "{args:?}: {help}"
        );
    }
}

#[test]
fn incidents_help_lists_every_kind_the_error_lists() {
    let cyber = Cyber::init();
    let help = stdout(&cyber.run(&["incidents", "--help"], None));
    let bad = cyber.run(&["incidents", "--kind", "nonsense"], None);
    let error = stderr(&bad);
    for kind in cyber_core::incidents::Kind::ALL {
        let name = kind.as_str();
        assert!(help.contains(name), "{name} missing from the help:\n{help}");
        assert!(
            error.contains(name),
            "{name} missing from the error:\n{error}"
        );
    }
    assert!(help.contains("secret-to-model"), "{help}");
}

#[test]
fn the_lessons_footer_prints_the_last_scan_in_local_time() {
    let cyber = Cyber::init();
    cyber_core::lessons::State {
        at: Some(time::macros::datetime!(2026-06-15 12:30:41.428928 UTC)),
        sessions: 3,
        model_calls: 1,
        ..Default::default()
    }
    .save(cyber.home.path())
    .unwrap();
    let out = cyber.run_env(&["lessons"], None, &[("TZ", "Asia/Kolkata")]);
    let printed = stdout(&out);
    assert!(
        printed.contains("last scan: 2026-06-15 18:00 · 3 sessions read · 1 model call"),
        "{printed}"
    );
    assert!(!printed.contains("+00:00"), "{printed}");
}

#[test]
fn the_list_shows_each_lessons_route_and_scan_routes_prints_its_estimate_first() {
    let cyber = Cyber::init();
    let (guard, check, prose) = (
        "01JF0000000000000000000021",
        "01JF0000000000000000000022",
        "01JF0000000000000000000023",
    );
    for (id, rule) in [
        (guard, "Run only the tests you touched."),
        (check, "Never import the retired chat SDK."),
        (prose, "Ask before you run git."),
    ] {
        pending_rule(&cyber, id, rule, 2);
    }
    let edit = |id: &str, extra: Value| {
        let path = cyber.home.path().join(format!("lessons/{id}.json"));
        let mut record: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        for (k, v) in extra.as_object().unwrap() {
            record[k] = v.clone();
        }
        fs::write(&path, record.to_string()).unwrap();
    };
    edit(
        guard,
        serde_json::json!({"route": "guard", "proposal": {
            "guard": {"command": ["go"], "args": "^test\\b", "action": "block", "repo": ["github.com/acme/shop"]},
            "replay": {"days": 30, "evidence_sessions": 2, "caught": 2, "other_calls": 41210,
                "other_fires": 4, "noise": 0.0001, "at": "2026-12-20T03:31:00Z"}}}),
    );
    edit(
        check,
        serde_json::json!({"route": "check", "proposal": {"check": {
            "kind": "ban-import", "ecosystem": "typescript", "params": {"module": "@acme/chat-sdk"}}}}),
    );
    edit(
        prose,
        serde_json::json!({"route": "prose", "why": "a guard rule would fire on 11% of your calls; kept as a line"}),
    );

    let listed = stdout(&cyber.run(&["lessons"], None));
    assert!(
        listed.contains(
            "route: guard · caught 2 of 2 corrected calls · fires on 0.01% of other calls"
        ),
        "{listed}"
    );
    assert!(
        listed.contains("guard rule: command = [\"go\"]"),
        "{listed}"
    );
    assert!(
        listed.contains("route: check · ban-import (typescript) → eslint.config.js"),
        "{listed}"
    );
    assert!(listed.contains("no-restricted-imports"), "{listed}");
    assert!(
        listed.contains(
            "see https://github.com/VanitasCaesar1/cyber/blob/main/docs/checks/ban-import.md"
        ),
        "{listed}"
    );
    assert!(listed.contains("route: prose"), "{listed}");
    assert!(
        listed.contains("why: a guard rule would fire on 11% of your calls; kept as a line"),
        "{listed}"
    );

    let json: Value =
        serde_json::from_str(&stdout(&cyber.run(&["lessons", "--json"], None))).unwrap();
    let by = |id: &str| {
        json["lessons"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["id"] == id)
            .unwrap()
            .clone()
    };
    assert_eq!(by(guard)["route"], "guard");
    assert_eq!(by(guard)["proposal"]["replay"]["caught"], 2);
    assert_eq!(by(check)["built_check"]["file"], "eslint.config.js");
    assert!(by(check)["built_check"]["page"]
        .as_str()
        .unwrap()
        .ends_with("/docs/checks/ban-import.md"));
    assert_eq!(
        by(prose)["why"],
        "a guard rule would fire on 11% of your calls; kept as a line"
    );

    let kept = "01JF0000000000000000000024";
    pending_rule(&cyber, kept, "Use pnpm, never npm.", 2);
    edit(kept, serde_json::json!({"status": "kept"}));
    let out = cyber.run(&["lessons", "scan", "--routes"], None);
    assert!(out.status.success(), "{}", stderr(&out));
    let printed = stdout(&out);
    assert!(
        printed.contains("1 kept lesson has no route yet"),
        "{printed}"
    );
    for wrong in ["1 drafting calls", "1 reviews", "1 model calls"] {
        assert!(!printed.contains(wrong), "{wrong}: {printed}");
    }
    assert!(printed.contains("scan --routes --yes"), "{printed}");
    let record: Value = serde_json::from_str(
        &fs::read_to_string(cyber.home.path().join(format!("lessons/{kept}.json"))).unwrap(),
    )
    .unwrap();
    assert!(record.get("route").is_none());
}

const FULL_HOOK: &str = r#"{"hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": "cyber hook session-start"}]}]}}"#;
const BLOCK: &str = "# Start here\n\nRead the protocol first.\n";
const PNPM: &str = "Use pnpm in every repository, never npm.";

impl Cyber {
    fn lines(&self) -> Vec<Value> {
        hook_lines(self.home.path())
    }

    fn last(&self) -> Value {
        last_line(self.home.path())
    }

    fn hook(&self, args: &[&str], input: &Value, env: &[(&str, &str)]) -> String {
        let mut all = vec!["hook"];
        all.extend_from_slice(args);
        let out = self.run_env(&all, Some(&input.to_string()), env);
        assert!(out.status.success(), "{args:?}");
        assert_eq!(stderr(&out), "", "{args:?} {input}");
        stdout(&out)
    }

    fn machine_rule(&self) {
        kept_rule(
            self,
            "01JE0000000000000000000001",
            PNPM,
            &["pnpm", "npm"],
            3,
            "machine",
            None,
        );
    }

    fn config_line(&self, line: &str) {
        let path = self.home.path().join("config.toml");
        let text = fs::read_to_string(&path).unwrap();
        fs::write(&path, format!("{line}\n{text}")).unwrap();
    }

    fn claims(&self, session: &str) -> Vec<String> {
        let dir = self.home.path().join("hook-state/claims");
        let Ok(entries) = fs::read_dir(dir) else {
            return Vec::new();
        };
        entries
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(&format!("{session}.")))
            .collect()
    }

    fn records(&self) -> usize {
        fs::read_dir(self.workspace.join(".cyber/sessions"))
            .map(|d| d.count())
            .unwrap_or(0)
    }
}

fn git_repo(at: &Path) {
    fs::create_dir_all(at.join(".git")).unwrap();
    fs::write(
        at.join(".git/config"),
        "[remote \"origin\"]\n\turl = https://github.com/acme/app.git\n",
    )
    .unwrap();
}

fn git_worktree(wt: &Path, main: &Path, name: &str) {
    let git = main.join(".git/worktrees").join(name);
    fs::create_dir_all(&git).unwrap();
    fs::create_dir_all(wt).unwrap();
    fs::write(wt.join(".git"), format!("gitdir: {}\n", git.display())).unwrap();
    fs::write(
        git.join("gitdir"),
        format!("{}\n", wt.join(".git").display()),
    )
    .unwrap();
    fs::write(git.join("commondir"), "../..\n").unwrap();
}

fn tmp() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = fs::canonicalize(dir.path()).unwrap();
    (dir, path)
}

fn start(id: &str, cwd: &Path) -> Value {
    serde_json::json!({"session_id": id, "cwd": cwd, "hook_event_name": "SessionStart", "source": "startup"})
}

fn transcript(profile: &Path, id: &str) -> PathBuf {
    profile.join(format!("projects/-work/{id}.jsonl"))
}

fn line_of<'a>(line: &'a Value, keys: &[&str]) -> Vec<&'a Value> {
    keys.iter().map(|k| &line[*k]).collect()
}

#[test]
fn a_codex_hook_in_a_worktree_outside_the_workspace_gets_its_repositorys_block() {
    let cyber = Cyber::init();
    let main = cyber.workspace.join("app");
    git_repo(&main);
    let (_keep, outside) = tmp();
    let wt = outside.join("app-feature");
    git_worktree(&wt, &main, "app-feature");
    let out = cyber.hook(
        &["session-start", "--agent", "codex"],
        &start("w1", &wt),
        &[],
    );
    let v: Value = serde_json::from_str(out.trim()).unwrap();
    let text = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(text.starts_with(BLOCK), "{text}");
    assert_eq!(cyber.session("codex-w1")["tool"], "codex");
    let line = cyber.last();
    assert_eq!(
        line_of(&line, &["agent", "session", "event", "outcome", "profile"]),
        ["codex", "codex-w1", "start", "delivered", "codex"]
    );
    assert_eq!(line["scope"]["kind"], "repository");
    assert_eq!(line["source"], "startup");
}

#[test]
fn the_opencode_and_dsh_starts_are_read_only_and_answer_a_retry() {
    let cyber = Cyber::init();
    cyber.machine_rule();
    let sub = cyber.workspace.join("app/src");
    fs::create_dir_all(&sub).unwrap();
    let (_keep, elsewhere) = tmp();
    for agent in ["opencode", "dsh"] {
        let input = serde_json::json!({"session_id": format!("ses_{agent}1"), "cwd": sub});
        let out = cyber.hook(&["session-start", "--agent", agent], &input, &[]);
        assert!(out.starts_with(BLOCK), "{out}");
        assert!(out.contains(PNPM), "{out}");
        assert!(!out.contains("session:"), "{out}");
        assert_eq!(cyber.records(), 0);
        let line = cyber.last();
        let id = cyber_core::adapters::session_id(agent, &format!("ses_{agent}1")).unwrap();
        assert_eq!(
            line_of(&line, &["agent", "session", "event", "outcome"]),
            [agent, id.as_str(), "start", "delivered"]
        );
        assert_eq!(line["source"], Value::Null);
        let before = cyber.lines().len();
        let again = cyber.hook(&["session-start", "--agent", agent], &input, &[]);
        assert_eq!(again, out);
        assert_eq!(cyber.lines().len(), before + 1);
        let line = cyber.last();
        assert_eq!(
            line_of(&line, &["session", "outcome"]),
            [id.as_str(), "delivered"]
        );
        let claims = fs::read_dir(cyber.home.path().join("hook-state/claims"))
            .map(|d| d.flatten().map(|e| e.file_name()).collect::<Vec<_>>())
            .unwrap_or_default();
        assert!(claims.is_empty(), "{claims:?}");
        let input = serde_json::json!({"session_id": format!("ses_{agent}2"), "cwd": elsewhere});
        let out = cyber.hook(&["session-start", "--agent", agent], &input, &[]);
        assert!(
            out.contains(PNPM) && !out.contains("Read the protocol"),
            "{out}"
        );
        let line = cyber.last();
        assert_eq!(
            line_of(&line, &["event", "outcome"]),
            ["start", "delivered"]
        );
        assert_eq!(line["scope"]["kind"], "person");
        let before = cyber.lines().len();
        assert_eq!(cyber.hook(&["prompt", "--agent", agent], &input, &[]), "");
        assert_eq!(
            cyber.hook(&["session-end", "--agent", agent], &input, &[]),
            ""
        );
        assert_eq!(cyber.lines().len(), before);
    }
}

#[test]
fn a_start_with_no_session_id_prints_the_block_and_records_nothing() {
    let cyber = Cyber::init();
    let input = serde_json::json!({"hook_event_name": "SessionStart", "source": "startup"});
    for _ in 0..2 {
        let out = cyber.hook(&["session-start"], &input, &[]);
        assert!(out.starts_with(BLOCK), "{out}");
        assert!(!out.contains("session:"), "{out}");
        let line = cyber.last();
        assert_eq!(
            line_of(&line, &["id_source", "outcome"]),
            ["generated", "delivered"]
        );
    }
    assert_eq!(cyber.records(), 0);
    let claims = cyber.home.path().join("hook-state/claims");
    let starts = fs::read_dir(&claims)
        .map(|d| {
            d.filter(|e| {
                e.as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .contains(".start-")
            })
            .count()
        })
        .unwrap_or(0);
    assert_eq!(starts, 0, "a generated id takes no claim");
}

#[test]
fn claude_code_outside_any_served_folder_gets_person_rules_and_no_record() {
    let cyber = Cyber::init();
    cyber.machine_rule();
    let (_keep, elsewhere) = tmp();
    let out = cyber.hook(&["session-start"], &start("x1", &elsewhere), &[]);
    assert!(
        out.contains(PNPM) && !out.contains("Read the protocol"),
        "{out}"
    );
    assert_eq!(cyber.records(), 0);
    let line = cyber.last();
    assert_eq!(
        line_of(&line, &["event", "outcome"]),
        ["start", "delivered"]
    );
    assert_eq!(line["scope"]["kind"], "person");
    let repo = elsewhere.join("tool");
    git_repo(&repo);
    let out = cyber.hook(&["session-start"], &start("x2", &repo), &[]);
    assert!(
        out.contains(PNPM) && !out.contains("Read the protocol"),
        "{out}"
    );
    assert_eq!(cyber.last()["scope"]["kind"], "repository");
    let prompt = serde_json::json!({"session_id": "x1", "cwd": elsewhere, "prompt": "hello"});
    assert_eq!(cyber.hook(&["prompt"], &prompt, &[]), "");
    let line = cyber.last();
    assert_eq!(line_of(&line, &["event", "outcome"]), ["prompt", "empty"]);
    assert!(cyber.claims("x1").iter().all(|c| !c.contains(".prompt-")));
    assert_eq!(cyber.hook(&["session-end"], &prompt, &[]), "");
    let line = cyber.last();
    assert_eq!(
        line_of(&line, &["event", "outcome"]),
        ["session-end", "empty"]
    );
}

#[test]
fn each_start_of_a_session_gets_its_block_and_two_copies_of_one_start_give_one() {
    let cyber = Cyber::init();
    let ws = cyber.workspace.clone();
    let with =
        |id: &str, source: &str| serde_json::json!({"session_id": id, "cwd": ws, "source": source});
    assert!(cyber
        .hook(&["session-start"], &with("s1", "startup"), &[])
        .starts_with(BLOCK));
    assert!(cyber
        .hook(&["session-start"], &with("s1", "resume"), &[])
        .starts_with(BLOCK));
    assert!(cyber
        .hook(&["session-start"], &with("s1", "compact"), &[])
        .starts_with(BLOCK));
    assert_eq!(
        cyber.hook(&["session-start"], &with("s1", "compact"), &[]),
        ""
    );
    assert_eq!(cyber.last()["why"], "claimed");
    let claim = cyber.home.path().join("hook-state/claims/s1.start-compact");
    fs::write(&claim, "1000").unwrap();
    assert!(cyber
        .hook(&["session-start"], &with("s1", "compact"), &[])
        .starts_with(BLOCK));
    for source in ["startup", "compact"] {
        let input = with("s2", source).to_string();
        let children: Vec<_> = (0..2)
            .map(|_| cyber.spawn(&["hook", "session-start"], Some(&input), &[]))
            .collect();
        let printed: Vec<String> = children
            .into_iter()
            .map(|c| stdout(&c.wait_with_output().unwrap()))
            .collect();
        assert_eq!(
            printed.iter().filter(|p| p.starts_with(BLOCK)).count(),
            1,
            "{source}: {printed:?}"
        );
        assert_eq!(printed.iter().filter(|p| p.is_empty()).count(), 1);
    }
}

#[test]
fn rules_only_stands_down_for_the_full_hook_and_the_plugin_in_its_own_profile() {
    let cyber = Cyber::init();
    cyber.machine_rule();
    let home = cyber.user_home.path();
    let (_keep, elsewhere) = tmp();
    fs::create_dir_all(home.join(".claude")).unwrap();
    fs::write(home.join(".claude/settings.json"), FULL_HOOK).unwrap();
    let out = cyber.hook(
        &["session-start", "--rules-only"],
        &start("ro1", &elsewhere),
        &[],
    );
    assert_eq!(out, "");
    let line = cyber.last();
    assert_eq!(
        line_of(&line, &["event", "outcome", "why", "profile"]),
        ["rules-only", "skipped", "hooked-elsewhere", "default"]
    );
    assert!(
        cyber.claims("ro1").is_empty(),
        "a stand-down takes no claim"
    );
    let client = home.join(".claude-client");
    fs::create_dir_all(&client).unwrap();
    fs::write(client.join("settings.json"), "{}").unwrap();
    let mut input = start("ro2", &elsewhere);
    input["transcript_path"] = Value::from(transcript(&client, "ro2").display().to_string());
    let out = cyber.hook(&["session-start", "--rules-only"], &input, &[]);
    assert!(out.contains(PNPM), "{out}");
    assert_eq!(cyber.last()["profile"], "client");
    let plugged = home.join(".claude-pl");
    fs::create_dir_all(&plugged).unwrap();
    fs::write(
        plugged.join("settings.json"),
        r#"{"enabledPlugins": {"cyber@cyber": true}}"#,
    )
    .unwrap();
    let mut input = start("ro3", &cyber.workspace);
    input["transcript_path"] = Value::from(transcript(&plugged, "ro3").display().to_string());
    assert_eq!(
        cyber.hook(&["session-start", "--rules-only"], &input, &[]),
        ""
    );
    assert_eq!(cyber.last()["why"], "hooked-elsewhere");
    let out = cyber.hook(&["session-start", "--plugin"], &input, &[]);
    assert!(out.starts_with(BLOCK), "{out}");
    let line = cyber.last();
    assert_eq!(
        line_of(&line, &["agent", "event", "outcome", "profile"]),
        ["claude-code", "start", "delivered", "pl"]
    );
    let (_keep2, project) = tmp();
    fs::create_dir_all(project.join(".claude")).unwrap();
    fs::write(project.join(".claude/settings.local.json"), FULL_HOOK).unwrap();
    let mut input = start("ro4", &project);
    input["transcript_path"] = Value::from(transcript(&client, "ro4").display().to_string());
    assert_eq!(
        cyber.hook(&["session-start", "--rules-only"], &input, &[]),
        ""
    );
    assert_eq!(cyber.last()["why"], "hooked-elsewhere");
}

#[test]
fn the_stand_down_walk_stays_in_the_checkout_and_below_home() {
    let cyber = Cyber::init();
    cyber.machine_rule();
    let home = cyber.user_home.path();
    fs::create_dir_all(home.join(".claude")).unwrap();
    fs::write(home.join(".claude/settings.json"), FULL_HOOK).unwrap();
    let client = home.join(".claude-client");
    fs::create_dir_all(&client).unwrap();
    fs::write(
        client.join("settings.json"),
        r#"{"enabledPlugins": {"cyber@cyber": true}}"#,
    )
    .unwrap();
    let main = cyber.workspace.join("app");
    git_repo(&main);
    let (_keep, outside) = tmp();
    let wt = outside.join("t3-wt");
    git_worktree(&wt, &main, "t3-wt");
    let mut input = start("t1", &wt);
    input["transcript_path"] = Value::from(transcript(&client, "t1").display().to_string());
    let out = cyber.hook(&["session-start", "--plugin"], &input, &[]);
    assert!(out.starts_with(BLOCK), "{out}");
    assert_eq!(cyber.last()["scope"]["kind"], "repository");
    let mut input = start("t2", home);
    input["transcript_path"] = Value::from(transcript(&client, "t2").display().to_string());
    let out = cyber.hook(&["session-start", "--plugin"], &input, &[]);
    assert!(out.contains(PNPM), "{out}");
    let line = cyber.last();
    assert_eq!(
        line_of(&line, &["event", "outcome"]),
        ["rules-only", "delivered"]
    );
}

#[test]
fn a_plugin_start_stands_down_for_a_project_copy_and_logs_where_it_served() {
    let cyber = Cyber::init();
    cyber.machine_rule();
    let repo = cyber.workspace.join("app");
    git_repo(&repo);
    let src = repo.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(repo.join(".claude")).unwrap();
    fs::write(repo.join(".claude/settings.json"), FULL_HOOK).unwrap();
    assert_eq!(
        cyber.hook(&["session-start", "--plugin"], &start("pc1", &src), &[]),
        ""
    );
    assert_eq!(cyber.last()["why"], "hooked-elsewhere");
    let out = cyber.hook(
        &["session-start", "--plugin"],
        &start("pc2", &cyber.workspace),
        &[],
    );
    assert!(out.starts_with(BLOCK), "{out}");
    let line = cyber.last();
    assert_eq!(
        line_of(&line, &["agent", "event", "profile"]),
        ["claude-code", "start", "default"]
    );
    let (_keep, elsewhere) = tmp();
    let out = cyber.hook(
        &["session-start", "--plugin"],
        &start("pc3", &elsewhere),
        &[],
    );
    assert!(out.contains(PNPM), "{out}");
    assert_eq!(cyber.last()["event"], "rules-only");
}

#[cfg(unix)]
#[test]
fn a_served_folder_whose_git_is_a_fifo_still_gets_its_first_prompt() {
    let cyber = Cyber::init();
    fs::write(
        cyber.workspace.join("notes/Retry policy.md"),
        "# Retry policy\n\nRetries back off.\n",
    )
    .unwrap();
    let app = cyber.workspace.join("fifo-app");
    fs::create_dir_all(&app).unwrap();
    let made = Command::new("mkfifo")
        .arg(app.join(".git"))
        .status()
        .unwrap();
    assert!(made.success());
    assert!(cyber
        .hook(&["session-start"], &start("ff1", &app), &[])
        .starts_with(BLOCK));
    let prompt = serde_json::json!({"session_id": "ff1", "cwd": app, "prompt": "the retry policy"});
    let begun = std::time::Instant::now();
    let out = cyber.hook(&["prompt"], &prompt, &[]);
    assert!(begun.elapsed() < std::time::Duration::from_secs(10));
    assert!(out.contains("Retry policy"), "{out}");
    let line = cyber.last();
    assert_eq!(
        line_of(&line, &["event", "outcome"]),
        ["prompt", "delivered"]
    );
    assert_eq!(line["scope"]["kind"], "workspace");
    assert_eq!(cyber.hook(&["prompt"], &prompt, &[]), "");
    assert_eq!(cyber.last()["why"], "claimed");
}

#[test]
fn a_cursor_call_through_claude_codes_hooks_is_left_to_cursor() {
    let cyber = Cyber::init();
    let mut input = start("cv1", &cyber.workspace);
    input["cursor_version"] = Value::from("1.7.0");
    assert_eq!(cyber.hook(&["session-start"], &input, &[]), "");
    let line = cyber.last();
    assert_eq!(
        line_of(&line, &["agent", "session", "outcome", "why"]),
        ["cursor", "cursor-cv1", "skipped", "hooked-elsewhere"]
    );
    assert_eq!(cyber.records(), 0);
}

#[test]
fn an_excluded_transcript_folder_stops_the_hook_before_it_claims() {
    let cyber = Cyber::init();
    let home = cyber.user_home.path();
    let off = home.join(".claude-off");
    let one_project = home.join(".claude/projects/-work");
    cyber.config_line(&format!(
        "exclude_roots = [{}, {}, \"~/.dsh/sessions\", {}]",
        Value::from(off.display().to_string()),
        Value::from(home.join(".codex/sessions").display().to_string()),
        Value::from(one_project.display().to_string()),
    ));
    let ws = cyber.workspace.clone();
    let mut input = start("e1", &ws);
    input["transcript_path"] = Value::from(transcript(&off, "e1").display().to_string());
    assert_eq!(cyber.hook(&["session-start"], &input, &[]), "");
    assert_eq!(cyber.last()["why"], "excluded");
    assert_eq!(cyber.records(), 0);
    assert!(cyber.claims("e1").is_empty());
    assert_eq!(
        cyber.hook(
            &["session-start", "--agent", "codex"],
            &start("e2", &ws),
            &[]
        ),
        ""
    );
    assert_eq!(
        line_of(&cyber.last(), &["agent", "why"]),
        ["codex", "excluded"]
    );
    assert_eq!(
        cyber.hook(&["session-start", "--agent", "dsh"], &start("e3", &ws), &[]),
        ""
    );
    assert_eq!(
        line_of(&cyber.last(), &["agent", "why"]),
        ["dsh", "excluded"]
    );
    let mut input = start("e4", &ws);
    input["transcript_path"] = Value::from(
        transcript(&home.join(".claude"), "e4")
            .display()
            .to_string(),
    );
    assert!(cyber
        .hook(&["session-start"], &input, &[])
        .starts_with(BLOCK));
    assert_eq!(cyber.last()["outcome"], "delivered");
}

#[test]
fn a_hook_never_writes_to_stderr_even_with_debug_logging() {
    let cyber = Cyber::init();
    let ws = cyber.workspace.clone();
    let codex = |args: &[&str], input: &Value| {
        let mut all = vec!["hook"];
        all.extend_from_slice(args);
        all.extend_from_slice(&["--agent", "codex"]);
        cyber.run_env(&all, Some(&input.to_string()), &[("RUST_LOG", "debug")])
    };
    let out = codex(&["session-start"], &start("dbg1", &ws));
    assert!(out.status.success());
    assert_eq!(stderr(&out), "");
    let rollout = ws.join("rollout-2026-11-01T09-00-00-dbg1.jsonl");
    fs::write(
        &rollout,
        "{\"type\":\"session_meta\",\"timestamp\":\"2026-11-01T09:00:00Z\",\"payload\":{\"id\":\"dbg1\",\"timestamp\":\"2026-11-01T09:00:00Z\",\"cwd\":\"/w\"}}\n\
         {\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"role\":\"assistant\",\"content\":[{\"type\":\"output_text\",\"text\":\"done\"}]}}\n",
    )
    .unwrap();
    let mut end = start("dbg1", &ws);
    end["transcript_path"] = Value::from(rollout.display().to_string());
    let out = codex(&["session-end"], &end);
    assert!(out.status.success());
    assert_eq!((stdout(&out), stderr(&out)), (String::new(), String::new()));
    assert!(cyber.session("codex-dbg1")["ended"].is_string());
}

#[test]
fn a_model_run_a_newer_home_and_no_home_leave_the_session_alone() {
    let cyber = Cyber::init();
    let ws = cyber.workspace.clone();
    let before = cyber.lines().len();
    let out = cyber.hook(
        &["session-start"],
        &start("m1", &ws),
        &[("CYBER_RUNNER", "1")],
    );
    assert_eq!(out, "");
    assert_eq!(cyber.lines().len(), before, "a model run logs nothing");
    fs::write(
        cyber.home.path().join("format.json"),
        r#"{"format": 99, "engine": "9.0.0"}"#,
    )
    .unwrap();
    assert_eq!(cyber.hook(&["session-start"], &start("m2", &ws), &[]), "");
    assert_eq!(cyber.last()["outcome"], "engine-too-old");
    assert_eq!(cyber.records(), 0);
    let (_keep, nowhere) = tmp();
    let home = nowhere.join("cyber-home");
    let out = Command::new(env!("CARGO_BIN_EXE_cyber"))
        .args(["hook", "session-start"])
        .env("CYBER_HOME", &home)
        .env("HOME", cyber.user_home.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!((stdout(&out), stderr(&out)), (String::new(), String::new()));
    assert!(!home.exists());
}

#[cfg(unix)]
#[test]
fn a_broken_config_or_home_logs_its_reason_and_prints_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let cyber = Cyber::init();
    let ws = cyber.workspace.clone();
    let config = cyber.home.path().join("config.toml");
    let good = fs::read_to_string(&config).unwrap();
    fs::write(&config, "workspace = [not toml").unwrap();
    assert_eq!(cyber.hook(&["session-start"], &start("b1", &ws), &[]), "");
    assert_eq!(
        line_of(&cyber.last(), &["outcome", "why"]),
        ["error", "config"]
    );
    fs::write(&config, good).unwrap();
    let state = cyber.home.path().join("hook-state");
    fs::create_dir_all(&state).unwrap();
    fs::set_permissions(&state, fs::Permissions::from_mode(0o500)).unwrap();
    let out = cyber.hook(&["session-start"], &start("b2", &ws), &[]);
    fs::set_permissions(&state, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(out, "");
    assert_eq!(
        line_of(&cyber.last(), &["outcome", "why"]),
        ["error", "home"]
    );
    fs::set_permissions(cyber.home.path(), fs::Permissions::from_mode(0o000)).unwrap();
    let out = cyber.run(
        &["hook", "session-start"],
        Some(&start("b3", &ws).to_string()),
    );
    fs::set_permissions(cyber.home.path(), fs::Permissions::from_mode(0o700)).unwrap();
    assert!(out.status.success());
    assert_eq!((stdout(&out), stderr(&out)), (String::new(), String::new()));
}

#[cfg(unix)]
#[test]
fn a_missing_workspace_folder_is_no_workspace_and_a_symlinked_one_is_compared_as_written() {
    let cyber = Cyber::init();
    cyber.machine_rule();
    let config = cyber.home.path().join("config.toml");
    let text = fs::read_to_string(&config).unwrap();
    let ws = cyber.workspace.display().to_string();
    let (_keep, other) = tmp();
    let link = other.join("ws-link");
    std::os::unix::fs::symlink(&cyber.workspace, &link).unwrap();
    fs::write(&config, text.replace(&ws, &link.display().to_string())).unwrap();
    let out = cyber.hook(&["session-start"], &start("l0", &cyber.workspace), &[]);
    assert!(out.contains(PNPM) && !out.starts_with(BLOCK), "{out}");
    assert_eq!(cyber.last()["scope"]["kind"], "person");
    fs::write(&config, &text).unwrap();
    let out = cyber.hook(&["session-start"], &start("l1", &cyber.workspace), &[]);
    assert!(out.starts_with(BLOCK), "{out}");
    assert_eq!(cyber.last()["scope"]["kind"], "workspace");
    let gone = other.join("gone");
    fs::write(&config, text.replace(&ws, &gone.display().to_string())).unwrap();
    let out = cyber.hook(&["session-start"], &start("l2", &other), &[]);
    assert!(out.contains(PNPM), "{out}");
    assert_eq!(
        line_of(&cyber.last(), &["outcome", "event"]),
        ["delivered", "start"]
    );
}

fn chip(home: &Path, args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_cyber"))
        .arg("chip")
        .args(args)
        .env("CYBER_HOME", home)
        .env_remove("RUST_LOG")
        .output()
        .unwrap();
    assert!(out.status.success(), "chip {args:?}: {}", stderr(&out));
    stdout(&out)
}

#[test]
fn chip_list_and_show_say_when_chips_are_off() {
    let home = tempfile::tempdir().unwrap();
    let off = format!(
        "cyber: chips are off; create {} to turn them on.\n",
        home.path().join("chips").display()
    );
    assert_eq!(chip(home.path(), &["list"]), off);
    assert_eq!(chip(home.path(), &["list", "--json"]), "[]\n");
    assert_eq!(chip(home.path(), &["show", "craft"]), off);

    fs::create_dir(home.path().join("chips")).unwrap();
    assert_eq!(
        chip(home.path(), &["list"]),
        "no chips yet; `cyber chip write <name> --from <file>` makes the first\n"
    );
    assert_eq!(chip(home.path(), &["list", "--json"]), "[]\n");
}

#[test]
fn chip_list_shows_each_chip_and_what_is_wrong() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("chips");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("craft.md"), "# UI work\n\nNo slop.\n").unwrap();
    fs::write(dir.join("ops.md"), "Operations.\n").unwrap();
    fs::write(dir.join("big.md"), "x".repeat(9_001)).unwrap();
    fs::write(dir.join("empty.md"), "").unwrap();
    fs::write(dir.join("Bad_Name.md"), "text").unwrap();
    fs::write(dir.join(".draft.md"), "text").unwrap();
    fs::write(dir.join("readme.txt"), "text").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(dir.join("ops.md"), dir.join("link.md")).unwrap();

    let mut want = String::from(
        "Bad_Name\tbad name\nbig\tover cap (9001 bytes)\ncraft\tUI work\nempty\tunreadable (empty)\n",
    );
    #[cfg(unix)]
    want.push_str("link\tunreadable (not a regular file)\n");
    want.push_str("ops\n");
    assert_eq!(chip(home.path(), &["list"]), want);

    let json: serde_json::Value =
        serde_json::from_str(&chip(home.path(), &["list", "--json"])).unwrap();
    let craft = json
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "craft")
        .unwrap();
    assert_eq!(
        *craft,
        serde_json::json!({ "name": "craft", "heading": "UI work", "bytes": 20, "problem": null })
    );
    let big = json
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "big")
        .unwrap();
    assert_eq!(big["problem"], "over-cap");
}

#[test]
fn chip_show_prints_the_chip_or_a_miss_line_and_exits_0() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("chips");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("craft.md"), "# UI work\n\nNo slop.\n").unwrap();
    fs::write(dir.join("big.md"), "x".repeat(11_204)).unwrap();
    fs::write(dir.join("empty.md"), " \n").unwrap();

    assert_eq!(
        chip(home.path(), &["show", "CRAFT"]),
        "cyber chip: craft\n\n# UI work\n\nNo slop.\n"
    );
    assert_eq!(
        chip(home.path(), &["show", "crafts"]),
        "cyber: no chip named crafts. Chips: craft (cyber chip list).\n"
    );
    assert_eq!(
        chip(home.path(), &["show", "../craft"]),
        "cyber: no chip by that name. Chips: craft (cyber chip list).\n"
    );
    assert_eq!(
        chip(home.path(), &["show", "big"]),
        "cyber: chip big is 11 204 bytes, over the 9 000-byte cap; not loaded. Shorten $CYBER_HOME/chips/big.md.\n"
    );
    assert_eq!(
        chip(home.path(), &["show", "empty"]),
        "cyber: chip empty is empty; not loaded. Write the chip into $CYBER_HOME/chips/empty.md.\n"
    );
}

mod scorecard {
    use std::fs;
    use std::path::PathBuf;
    use std::process::{Command, Output};

    use cyber_core::adapters::Role;
    use cyber_core::hook_log::{self, ChipVia, Event, HookRun, LoggedArm};
    use cyber_core::index::{Index, SessionSource, Turn};
    use cyber_core::records::Tool;
    use cyber_core::redact::redact;
    use serde_json::{json, Value};
    use time::{Duration, OffsetDateTime};

    struct Card {
        home: tempfile::TempDir,
        user_home: tempfile::TempDir,
        now: OffsetDateTime,
        seq: std::cell::Cell<i64>,
    }

    impl Card {
        fn new(holdout: bool) -> Card {
            let home = tempfile::tempdir().unwrap();
            let mut config = "exclude_roots = []\n".to_owned();
            if holdout {
                config.push_str("scorecard_holdout = true\n");
            }
            fs::write(home.path().join("config.toml"), config).unwrap();
            Card {
                home,
                user_home: tempfile::tempdir().unwrap(),
                now: OffsetDateTime::now_utc(),
                seq: std::cell::Cell::new(0),
            }
        }

        fn ago(&self, hours: i64) -> OffsetDateTime {
            self.now - Duration::hours(hours)
        }

        fn run(&self, args: &[&str]) -> Output {
            Command::new(env!("CARGO_BIN_EXE_cyber"))
                .args(args)
                .env("CYBER_HOME", self.home.path())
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

        fn json(&self) -> Value {
            serde_json::from_str(&self.ok(&["stats", "scorecard", "--json"])).unwrap()
        }

        fn session(&self, id: &str, hours_ago: i64, corrections: usize, tool: Tool) {
            let mut turns = Vec::new();
            self.seq.set(self.seq.get() + 1);
            let start = self.ago(hours_ago) + Duration::minutes(10 * self.seq.get());
            let mut add = |role: Role, tool_name: Option<&str>, text: String| {
                let n = turns.len() as u32;
                turns.push(Turn {
                    ordinal: n,
                    role,
                    ts: start + Duration::minutes(i64::from(n)),
                    tool_name: tool_name.map(str::to_owned),
                    text: redact(&text),
                });
            };
            add(Role::User, None, "format the page source".into());
            for k in 0..corrections {
                add(
                    Role::Tool,
                    Some("Bash"),
                    r#"Bash {"command":"npx prettier --use-spaces a.html"}"#.into(),
                );
                let said = [
                    "no spaces for indentation. tabs only",
                    "dont use spaces for indentation again, tabs only",
                    "never indent with spaces. use tabs only please",
                    "stop using spaces for indentation. tabs only",
                    "no, tabs for indentation, not spaces",
                ][k % 5];
                add(Role::User, None, said.into());
            }
            let mut index = Index::open(self.home.path(), true).unwrap();
            let path = PathBuf::from(format!("/synthetic/{id}.jsonl"));
            index
                .replace_session(
                    &SessionSource {
                        id,
                        tool,
                        transcript_path: &path,
                        file_hash: id,
                    },
                    &turns,
                )
                .unwrap();
        }

        fn refresh(&self) {
            let index = Index::open(self.home.path(), true).unwrap();
            cyber_core::rollup::refresh(self.home.path(), None, &index).unwrap();
        }

        fn log(
            &self,
            session: &str,
            hours_ago: i64,
            agent: &str,
            chip: Option<(&str, &str)>,
            arm: Option<&str>,
        ) {
            let mut run = HookRun::new(self.ago(hours_ago), agent, session, Event::Prompt);
            if let Some((name, via)) = chip {
                run.chip = Some(name.to_owned());
                run.chip_via = Some(ChipVia::from(via));
            }
            run.arm = arm.map(LoggedArm::from);
            run.outcome = hook_log::Outcome::Delivered;
            hook_log::append(self.home.path(), &run, true);
        }

        fn drawn(&self, session: &str, hours_ago: i64, arm: &str, corrections: usize) {
            self.session(session, hours_ago, corrections, Tool::ClaudeCode);
            let via = if arm == "chip" { "default" } else { "held-out" };
            self.log(
                session,
                hours_ago,
                "claude-code",
                Some(("craft", via)),
                Some(arm),
            );
        }
    }

    fn keys(v: &Value) -> Vec<&str> {
        let mut k: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        k.sort_unstable();
        k
    }

    fn no_per_arm_numbers(v: &Value) {
        for arm in ["chip", "holdout"] {
            let keys = keys(&v["arms"][arm]);
            for banned in ["mean", "corrections", "ratio", "outcome", "se"] {
                assert!(!keys.contains(&banned), "{arm}: {keys:?}");
            }
        }
        assert!(v.get("ratio").is_none() && v["pooled"].get("ratio").is_none());
    }

    #[test]
    fn a_session_with_an_arm_that_is_not_eligible_is_left_out() {
        let f = Card::new(true);
        f.drawn("kept", 5, "chip", 0);
        f.drawn("held", 5, "holdout", 0);
        f.drawn("parent-agent-1", 5, "chip", 2);
        f.refresh();
        let v = f.json();
        assert_eq!(v["left_out"], 1);
        assert_eq!(v["arms"]["chip"]["sessions"], 2);
        assert_eq!(v["arms"]["chip"]["compared"], 1);
        assert_eq!(v["arms"]["holdout"]["compared"], 1);
        assert_eq!(v["pooled"]["sessions"], 2);
        assert_eq!(
            v["by_chip"]["craft"],
            json!({"chip": 2, "holdout": 1, "named": 0})
        );
    }

    #[test]
    fn a_session_nobody_typed_in_counts_as_a_zero() {
        let f = Card::new(true);
        f.drawn("quiet-a", 5, "chip", 0);
        f.drawn("quiet-b", 5, "holdout", 0);
        f.drawn("typed-a", 5, "chip", 1);
        f.drawn("typed-b", 5, "holdout", 1);
        f.refresh();
        let v = f.json();
        assert_eq!(v["pooled"]["sessions"], 4);
        assert_eq!(v["pooled"]["mean"], 0.5);
    }

    #[test]
    fn many_corrections_in_one_session_count_three() {
        let f = Card::new(true);
        f.drawn("long-a", 5, "chip", 5);
        f.drawn("long-b", 5, "holdout", 0);
        f.refresh();
        let v = f.json();
        assert_eq!(v["pooled"]["sessions"], 2);
        assert_eq!(v["pooled"]["mean"], 1.5);
    }

    #[test]
    fn a_crossover_by_a_later_chip_line_or_an_ask_stays_compared() {
        let f = Card::new(true);
        f.drawn("by-line", 6, "holdout", 0);
        f.log("by-line", 5, "claude-code", Some(("ops", "named")), None);
        f.drawn("by-ask", 6, "holdout", 0);
        f.drawn("plain", 6, "holdout", 0);
        f.drawn("chip-side", 6, "chip", 0);
        let ask = r#"mcp__cyber__cyber_chip {"name":"ops"}"#;
        let mut index = Index::open(f.home.path(), true).unwrap();
        let turns: Vec<Turn> = [
            (Role::User, None, "start"),
            (Role::Tool, Some("mcp__cyber__cyber_chip"), ask),
            (
                Role::Tool,
                Some("mcp__cyber__cyber_chip"),
                "cyber chip: ops\n\nOperations.\n",
            ),
        ]
        .iter()
        .enumerate()
        .map(|(n, (role, tool, text))| Turn {
            ordinal: n as u32,
            role: *role,
            ts: f.ago(6) + Duration::minutes(n as i64),
            tool_name: tool.map(str::to_owned),
            text: redact(text),
        })
        .collect();
        let path = PathBuf::from("/synthetic/by-ask.jsonl");
        index
            .replace_session(
                &SessionSource {
                    id: "by-ask",
                    tool: Tool::ClaudeCode,
                    transcript_path: &path,
                    file_hash: "ask",
                },
                &turns,
            )
            .unwrap();
        f.refresh();
        let v = f.json();
        let held = &v["arms"]["holdout"];
        assert_eq!(held["sessions"], 3);
        assert_eq!(held["compared"], 3);
        assert_eq!(held["crossovers"], json!({"named": 1, "asked": 1}));
        assert_eq!(v["by_chip"]["ops"]["named"], 1);
        assert_eq!(v["pooled"]["sessions"], 4);
    }

    #[test]
    fn the_pooled_se_matches_a_hand_computation_and_no_arm_shows_a_mean() {
        let f = Card::new(true);
        let chip = [1, 1, 0, 0, 0, 0, 0, 0, 0, 2];
        let held = [1, 0, 0, 0, 0, 0, 0, 0, 3, 5];
        for (k, c) in chip.iter().enumerate() {
            f.drawn(&format!("c{k}"), 5, "chip", *c);
        }
        for (k, c) in held.iter().enumerate() {
            f.drawn(&format!("h{k}"), 5, "holdout", *c);
        }
        f.refresh();
        let v = f.json();
        let values = [1.0, 1.0, 2.0, 1.0, 3.0, 3.0];
        let sum: f64 = values.iter().sum();
        let mean = sum / 20.0;
        let ss: f64 = values.iter().map(|x| x * x).sum::<f64>() - 20.0 * mean * mean;
        let var = ss / 19.0;
        let se = (var / (mean * mean) * (1.0 / 10.0 + 1.0 / 10.0)).sqrt();
        let needed = (2.0 * (var / (mean * mean)) / (0.1741 * 0.1741)).ceil() as u64;
        assert_eq!(v["pooled"]["sessions"], 20);
        assert!((v["pooled"]["mean"].as_f64().unwrap() - mean).abs() < 1e-9);
        assert!(
            (v["pooled"]["se"].as_f64().unwrap() - se).abs() < 1e-9,
            "{v}"
        );
        assert_eq!(v["pooled"]["enough"], false);
        assert_eq!(v["pooled"]["needed_per_arm"], needed);
        no_per_arm_numbers(&v);
        let text = f.ok(&["stats", "scorecard"]);
        for banned in ["ratio", "per arm mean", "chip arm mean"] {
            assert!(!text.contains(banned), "{text}");
        }
        assert!(text.contains("needed per arm"), "{text}");
    }

    #[test]
    fn with_fewer_than_twenty_compared_sessions_the_number_needed_is_null() {
        let f = Card::new(true);
        f.drawn("a", 5, "chip", 1);
        f.drawn("b", 5, "holdout", 0);
        f.refresh();
        let v = f.json();
        assert!(v["pooled"]["needed_per_arm"].is_null(), "{v}");
        assert_eq!(v["pooled"]["enough"], false);
    }

    #[test]
    fn no_arm_counts_eligible_default_picks_and_the_off_line_says_how_to_start() {
        let f = Card::new(false);
        for (id, agent) in [("p1", "claude-code"), ("p2", "codex"), ("g1", "gemini")] {
            f.session(id, 5, 0, Tool::ClaudeCode);
            f.log(id, 5, agent, Some(("craft", "default")), None);
        }
        f.session("sub-agent-1", 5, 0, Tool::ClaudeCode);
        f.log(
            "sub-agent-1",
            5,
            "claude-code",
            Some(("craft", "default")),
            None,
        );
        f.session("named", 5, 0, Tool::ClaudeCode);
        f.log("named", 5, "claude-code", Some(("craft", "named")), None);
        f.refresh();
        let v = f.json();
        assert_eq!(v["holdout"], false);
        assert_eq!(v["no_arm"], 2);
        let text = f.ok(&["stats", "scorecard"]);
        let mut lines = text.lines();
        assert_eq!(
            lines.next().unwrap(),
            "scorecard: the holdout is off; cyber config set scorecard_holdout on --yes starts it."
        );
        assert!(lines.next().unwrap().ends_with(" 2"), "{text}");
        assert_eq!(lines.next(), None);
    }

    #[test]
    fn baseline_recomputes_the_outcome_table_for_a_past_range() {
        let f = Card::new(false);
        for k in 0..30 {
            let corrections = [0, 0, 0, 1, 5][k % 5];
            f.session(&format!("old-{k}"), 24 * 20, corrections, Tool::ClaudeCode);
        }
        f.session("old-agent-1", 24 * 20, 4, Tool::ClaudeCode);
        f.refresh();
        let since = (f.now - Duration::days(30)).date().to_string();
        let until = (f.now - Duration::days(10)).date().to_string();
        let v: Value = serde_json::from_str(&f.ok(&[
            "stats",
            "scorecard",
            "--baseline",
            "--since",
            &since,
            "--until",
            &until,
            "--json",
        ]))
        .unwrap();
        assert_eq!(v["sessions"], 30);
        assert_eq!(v["corrections"], 36);
        let measures = v["measures"].as_array().unwrap();
        assert_eq!(measures.len(), 3);
        assert!((measures[0]["mean"].as_f64().unwrap() - 0.4).abs() < 1e-9);
        assert!((measures[1]["mean"].as_f64().unwrap() - 0.8).abs() < 1e-9);
        assert!((measures[2]["mean"].as_f64().unwrap() - 1.2).abs() < 1e-9);
        assert!(measures.iter().all(|m| m["needed_per_arm"].is_u64()));
        let text = f.ok(&[
            "stats",
            "scorecard",
            "--baseline",
            "--since",
            &since,
            "--until",
            &until,
        ]);
        assert!(text.contains("eligible sessions     30"), "{text}");
        assert!(!text.contains("ratio"), "{text}");
    }

    #[test]
    fn baseline_is_refused_inside_an_open_window() {
        let f = Card::new(true);
        f.drawn("a", 5, "chip", 0);
        f.drawn("b", 5, "holdout", 0);
        f.refresh();
        let open = f.ago(5).date();
        for args in [
            vec!["stats", "scorecard", "--baseline"],
            vec!["stats", "scorecard", "--baseline", "--json"],
        ] {
            let out = f.run(&args);
            assert_eq!(out.status.code(), Some(1));
            assert!(out.stdout.is_empty());
            assert_eq!(
                String::from_utf8_lossy(&out.stderr).lines().last().unwrap(),
                format!(
                    "scorecard: --baseline can't read inside an open window (open since {open})."
                )
            );
        }
        let before = (f.ago(24 * 20).date() - Duration::days(1)).to_string();
        let early = (f.ago(24 * 20).date()).to_string();
        let out = f.run(&[
            "stats",
            "scorecard",
            "--baseline",
            "--since",
            &before,
            "--until",
            &early,
        ]);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn counts_show_arms_chips_and_where_a_chip_did_not_arrive() {
        let f = Card::new(true);
        f.drawn("ok", 5, "chip", 0);
        f.session("late", 5, 0, Tool::ClaudeCode);
        let mut run = HookRun::new(f.ago(5), "claude-code", "late", Event::Prompt);
        run.chip = Some("craft".into());
        run.chip_via = Some(ChipVia::Default);
        run.arm = Some(LoggedArm::Chip);
        run.outcome = hook_log::Outcome::Error;
        hook_log::append(f.home.path(), &run, true);
        f.refresh();
        let text = f.ok(&["stats", "scorecard"]);
        assert!(text.contains("holdout               on"), "{text}");
        assert!(
            text.contains("2 sessions, 2 compared, 1 where the chip did not arrive"),
            "{text}"
        );
        let v = f.json();
        assert_eq!(v["arms"]["chip"]["not_arrived"], 1);
        assert!(v["counter"]["version"].is_string());
        assert!(v["counter"].get("commit").is_some());
        assert!(v["pending_days"].is_array());
        assert_eq!(
            keys(&v),
            [
                "arms",
                "by_chip",
                "counter",
                "holdout",
                "left_out",
                "no_arm",
                "pending_days",
                "pooled",
                "since",
                "until",
            ]
        );
        assert_eq!(
            keys(&v["arms"]["holdout"]),
            ["compared", "crossovers", "sessions"]
        );
        assert_eq!(
            keys(&v["pooled"]),
            ["enough", "mean", "needed_per_arm", "se", "sessions"]
        );
    }

    #[test]
    fn xray_prints_each_arm_in_text_and_json() {
        let f = Card::new(true);
        f.drawn("in-chip", 5, "chip", 0);
        f.drawn("in-held", 5, "holdout", 0);
        f.session("none", 5, 0, Tool::ClaudeCode);
        f.session("swept", 5, 0, Tool::ClaudeCode);
        let state = cyber_core::chips::State {
            chip: None,
            at: f.ago(5),
            via: Some(cyber_core::chips::Via::HeldOut),
            from: None,
            held_out: Some("craft".into()),
            arm: Some(cyber_core::scorecard::Arm::Holdout),
        };
        state
            .save(f.home.path(), "swept", &hook_log::IdSource::Input)
            .unwrap();
        for (id, line, arm) in [
            ("in-chip", Some("scorecard: chip arm (craft)"), Some("chip")),
            (
                "in-held",
                Some("scorecard: holdout (craft held out)"),
                Some("holdout"),
            ),
            (
                "swept",
                Some("scorecard: holdout (craft held out)"),
                Some("holdout"),
            ),
            ("none", None, None),
        ] {
            let text = f.ok(&["xray", id]);
            let json: Value = serde_json::from_str(&f.ok(&["xray", id, "--json"])).unwrap();
            match (line, arm) {
                (Some(line), Some(arm)) => {
                    let at = text.lines().position(|l| l == line);
                    assert_eq!(at, Some(2), "{id}\n{text}");
                    assert_eq!(json["arm"], arm);
                }
                _ => {
                    assert!(!text.contains("scorecard:"), "{text}");
                    assert!(json.get("arm").is_none(), "{json}");
                }
            }
        }
    }
}

fn fails_with(out: &Output, code: i32, says: &[&str]) {
    let said = stderr(out);
    assert_eq!(out.status.code(), Some(code), "{said}{}", stdout(out));
    for text in says {
        assert!(said.contains(text), "{said:?} lacks {text:?}");
    }
}

#[test]
fn recall_limit_is_one_or_more() {
    let cyber = Cyber::init();
    let copies = cyber.home.path().join("transcripts");
    fixtures_in(&copies, &cyber.workspace);
    let config = format!(
        "workspace = \"{}\"\ntranscript_roots = [\"{}/claude-code\", \"{}/codex\"]\n\
         model_command = []\n",
        cyber.workspace.display(),
        copies.display(),
        copies.display(),
    );
    fs::write(cyber.home.path().join("config.toml"), config).unwrap();
    assert!(cyber.run(&["ingest"], None).status.success());

    let out = cyber.run(&["recall", "--limit", "0", "retry backoff"], None);
    fails_with(&out, 2, &["--limit", "0 is not in 1.."]);
    assert!(
        !stdout(&out).contains("no turn matches"),
        "{}",
        stdout(&out)
    );
    let out = cyber.run(&["recall", "--limit", "1", "retry backoff"], None);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out).lines().count(), 1, "{}", stdout(&out));
}

#[test]
fn dismiss_refuses_reason_and_of_for_a_lesson_of_yours() {
    let cyber = Cyber::init();
    let id = "01JF0000000000000000000001";
    pending_rule(&cyber, id, "Run the linter before every commit.", 3);
    for flags in [
        &["--reason", "wrong"][..],
        &["--of", "L-01JF0000000000000000000002"],
    ] {
        let mut args = vec!["lessons", "dismiss", id];
        args.extend_from_slice(flags);
        let out = cyber.run(&args, None);
        fails_with(
            &out,
            1,
            &["--reason and --of apply only to a shared lesson"],
        );
        let record = fs::read_to_string(cyber.home.path().join(format!("lessons/{id}.json")));
        assert!(record.unwrap().contains("\"status\":\"pending\""));
    }
    let out = cyber.run(&["lessons", "dismiss", id], None);
    assert!(out.status.success(), "{}", stderr(&out));
}

#[test]
fn a_bad_id_says_what_an_id_is_and_what_lists_them() {
    let cyber = Cyber::init();
    for (args, lists) in [
        (&["lessons", "keep", "nope"][..], "cyber lessons --all"),
        (&["lessons", "undo", "nope"], "cyber lessons --all"),
        (&["lessons", "dismiss", "nope"], "cyber lessons --all"),
        (&["lessons", "restore", "nope"], "cyber lessons --all"),
        (&["revert", "x"], "cyber view morning"),
        (&["show", "proposal", "nope"], "cyber show note <path>"),
        (&["review", "--ok", "nope"], "cyber view morning"),
    ] {
        let out = cyber.run(args, None);
        fails_with(
            &out,
            1,
            &["26 letters and digits", "01M6X6VZNTGPYXYWFBCW5RQFXH", lists],
        );
        assert!(!stderr(&out).contains("invalid length"), "{args:?}");
    }
}

#[test]
fn an_agent_may_not_keep_or_dismiss_a_teammates_shared_lesson() {
    let cyber = Cyber::init();
    let shared = "L-01JF0000000000000000000009";
    for verb in ["keep", "dismiss"] {
        for marker in ["CLAUDECODE", "CODEX_THREAD_ID"] {
            let out = cyber.run_env(&["lessons", verb, shared], None, &[(marker, "1")]);
            fails_with(
                &out,
                1,
                &[
                    &format!(
                        "cyber lessons {verb} of a teammate's shared lesson is for the person"
                    ),
                    marker,
                ],
            );
            assert!(
                !stderr(&out).contains("no shared lesson"),
                "{}",
                stderr(&out)
            );
        }
        let out = cyber.run(&["lessons", verb, shared], None);
        fails_with(&out, 1, &["no shared lesson"]);
    }
}

#[test]
fn a_lesson_that_is_missing_or_in_the_wrong_state_is_not_an_invalid_proposal() {
    let cyber = Cyber::init();
    let id = "01JF0000000000000000000001";
    pending_rule(&cyber, id, "Run the linter before every commit.", 3);
    let unknown = "01JF0000000000000000000009";
    let shared_unknown = "L-01JF0000000000000000000009";
    for (args, says) in [
        (vec!["lessons", "undo", id], "is not kept"),
        (vec!["lessons", "restore", id], "is not dismissed"),
        (vec!["lessons", "dismiss", unknown], "no lesson"),
        (vec!["lessons", "restore", unknown], "no lesson"),
        (vec!["lessons", "undo", unknown], "no lesson"),
        (vec!["lessons", "keep", unknown], "no lesson"),
        (vec!["lessons", "keep", shared_unknown], "no shared lesson"),
        (
            vec!["lessons", "dismiss", shared_unknown],
            "no shared lesson",
        ),
        (vec!["lessons", "keep", "L-nope"], "not a shared lesson id"),
        (vec!["lessons", "dismiss", "L-nope"], "no shared lesson"),
    ] {
        let out = cyber.run(&args, None);
        fails_with(&out, 1, &[says]);
        let said = stderr(&out);
        assert!(!said.contains("invalid proposal"), "{args:?}: {said}");
        assert!(!said.contains("member"), "{args:?}: {said}");
    }
    assert!(cyber
        .run(&["lessons", "dismiss", id], None)
        .status
        .success());
    let out = cyber.run(&["lessons", "dismiss", id], None);
    fails_with(&out, 1, &["is not pending"]);
    assert!(
        !stderr(&out).contains("invalid proposal"),
        "{}",
        stderr(&out)
    );
    let out = cyber.run(&["lessons", "keep", id], None);
    fails_with(&out, 1, &["is dismissed, not pending"]);
    assert!(
        !stderr(&out).contains("invalid proposal"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn doctor_model_flags_need_model_and_an_unknown_runner_is_an_error() {
    let cyber = Cyber::init();
    for flag in [&["--canary"][..], &["--runner", "claude"]] {
        let mut args = vec!["doctor"];
        args.extend_from_slice(flag);
        let out = cyber.run(&args, None);
        fails_with(&out, 2, &["--model"]);
        assert!(stdout(&out).is_empty(), "{}", stdout(&out));
    }
    let out = cyber.run(&["doctor", "--model", "--runner", "nope"], None);
    fails_with(&out, 1, &["no runner named nope", "cyber runners"]);
    assert!(stdout(&out).is_empty(), "{}", stdout(&out));
}

#[test]
fn config_set_dream_at_says_hh_mm() {
    let cyber = Cyber::init();
    for bad in ["4:30", "24:00", "04:60", "0430", "4.30"] {
        let out = cyber.run(&["config", "set", "dream_at", bad], None);
        fails_with(
            &out,
            1,
            &["dream_at is a time of day as HH:MM", "two digits each"],
        );
        assert!(!stderr(&out).contains("TOML"), "{}", stderr(&out));
    }
    let out = cyber.run(&["config", "set", "dream_at", "04:30", "--yes"], None);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        stdout(&out).contains("dream_at = \"04:30\""),
        "{}",
        stdout(&out)
    );
}

#[test]
fn config_add_roots_must_be_absolute_or_under_the_home() {
    let cyber = Cyber::init();
    for key in ["transcript_roots", "exclude_roots"] {
        for bad in ["relative/path", "./here", "~other/x", "~"] {
            let out = cyber.run(&["config", "add", key, bad], None);
            fails_with(&out, 1, &["absolute paths or start with ~/"]);
        }
        for good in ["/Volumes/Old/projects", "~/.claude-work/projects"] {
            let out = cyber.run(&["config", "add", key, good, "--yes"], None);
            assert!(out.status.success(), "{key} {good}: {}", stderr(&out));
        }
        let out = cyber.run(
            &["config", "remove", key, "/Volumes/Old/projects", "--yes"],
            None,
        );
        assert!(out.status.success(), "{}", stderr(&out));
    }
}

#[test]
fn config_set_role_to_a_name_that_is_not_a_runner_says_so() {
    let cyber = Cyber::init();
    let out = cyber.run(
        &["config", "set", "model_command", "[\"echo\"]", "--yes"],
        None,
    );
    assert!(out.status.success(), "{}", stderr(&out));
    for args in [
        &["config", "set", "role.default", "nothere"][..],
        &["config", "set", "fallback.default", "nothere"],
    ] {
        let out = cyber.run(args, None);
        fails_with(&out, 1, &["nothere is not a runner", "cyber runners"]);
        assert!(!stderr(&out).contains("both"), "{}", stderr(&out));
    }
    let out = cyber.run(&["config", "set", "role.default", "custom"], None);
    fails_with(&out, 1, &["cyber runners migrate"]);

    let out = cyber.run(&["runners", "migrate", "--yes"], None);
    assert!(out.status.success(), "{}", stderr(&out));
    let out = cyber.run(&["config", "set", "role.review", "nothere"], None);
    fails_with(&out, 1, &["nothere is not a runner", "cyber runners"]);
    let out = cyber.run(&["config", "set", "role.review", "custom"], None);
    assert!(out.status.success(), "{}", stderr(&out));
}

#[test]
fn hooks_install_for_a_missing_workspace_folder_writes_nothing() {
    let cyber = Cyber::init();
    let missing = cyber.workspace.join("not/here");
    let out = cyber.run(
        &[
            "hooks",
            "install",
            "--workspace",
            &missing.display().to_string(),
        ],
        None,
    );
    fails_with(&out, 1, &["no such folder"]);
    assert!(!cyber.workspace.join("not").exists());
    let out = cyber.run(
        &[
            "hooks",
            "status",
            "--workspace",
            &missing.display().to_string(),
        ],
        None,
    );
    fails_with(&out, 1, &["no such folder"]);
}

#[test]
fn show_day_offset_is_a_real_utc_offset() {
    let cyber = Cyber::init();
    for bad in ["+25:00", "+14:30", "-12:30", "-13:00", "+15:00", "9", "+09"] {
        let out = cyber.run(&["show", "day", "--offset", bad], None);
        fails_with(&out, 1, &["--offset", "give it as +09:30"]);
    }
    for good in ["+14:00", "-12:00", "+09:30", "-03:30", "+00:00"] {
        let out = cyber.run(&["show", "day", "--offset", good], None);
        assert!(
            !stderr(&out).contains("--offset"),
            "{good}: {}",
            stderr(&out)
        );
    }
}
