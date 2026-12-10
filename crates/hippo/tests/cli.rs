//! Drives the `hippo` binary with `HIPPO_HOME` in a temporary directory:
//! init, sessions, context, the hooks, ingest and recall over `fixtures/`,
//! the log and doctor.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::Value;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures");

const ENTRY: &str = "---\ntype: policy\n---\n# Start here\n\nRead the protocol first.\n\n\
                     ## Later\n\nNot part of the entry section.\n";

/// A hippo home and an initialised workspace, in temporary directories.
/// `HOME` is a temporary directory too, where both launchd jobs look
/// installed, so `hippo doctor` never reads the real user's
/// `~/Library/LaunchAgents`.
struct Hippo {
    home: tempfile::TempDir,
    _dir: tempfile::TempDir,
    user_home: tempfile::TempDir,
    workspace: PathBuf,
}

impl Hippo {
    fn init() -> Hippo {
        let home = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let workspace = fs::canonicalize(dir.path()).unwrap();
        fs::create_dir(workspace.join("notes")).unwrap();
        fs::write(workspace.join("notes/START HERE.md"), ENTRY).unwrap();
        let user_home = tempfile::tempdir().unwrap();
        let agents = user_home.path().join("Library/LaunchAgents");
        fs::create_dir_all(&agents).unwrap();
        for label in ["dev.hippo.ingest", "dev.hippo.dream"] {
            // Current job files carry ProcessType; doctor warns on one without.
            fs::write(
                agents.join(format!("{label}.plist")),
                "<plist><key>ProcessType</key></plist>",
            )
            .unwrap();
        }
        let hippo = Hippo {
            home,
            _dir: dir,
            user_home,
            workspace,
        };
        let workspace = hippo.workspace.display().to_string();
        let out = hippo.run(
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
            ".hippo/hippo.toml",
            ".hippo/packs/core/passes/verify.toml",
        ] {
            assert!(written.contains(file), "{written}");
        }
        hippo
    }

    /// Runs `hippo` with `args`, writing `stdin` to it.
    fn run(&self, args: &[&str], stdin: Option<&str>) -> Output {
        self.run_env(args, stdin, &[])
    }

    /// [`Hippo::run`] with no agent marker but those in `env`.
    fn run_env(&self, args: &[&str], stdin: Option<&str>, env: &[(&str, &str)]) -> Output {
        self.spawn(args, stdin, env).wait_with_output().unwrap()
    }

    /// [`Hippo::run_env`], without waiting for it to end.
    fn spawn(
        &self,
        args: &[&str],
        stdin: Option<&str>,
        env: &[(&str, &str)],
    ) -> std::process::Child {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_hippo"));
        for (marker, _) in hippo_core::accept::AGENT_MARKERS {
            cmd.env_remove(marker);
        }
        cmd.envs(env.iter().copied());
        let mut child = cmd
            .args(args)
            .env("HIPPO_HOME", self.home.path())
            .env("HOME", self.user_home.path())
            .env_remove("CODEX_HOME")
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("RUST_LOG")
            // A hook with no `cwd` resolves this folder: the workspace, not
            // cargo's, which is inside the hippo checkout.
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
        let path = self.workspace.join(format!(".hippo/sessions/{id}.json"));
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
    }
}

fn stdout(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).unwrap()
}

fn stderr(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).unwrap()
}

/// Every line of the hook log under `home`, oldest month first.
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

/// The last line of the hook log under `home`.
fn last_line(home: &Path) -> Value {
    hook_lines(home).pop().expect("a hook-log line")
}

#[test]
fn init_then_session_start_then_context_prints_the_parts() {
    let hippo = Hippo::init();
    let start = [
        "session",
        "start",
        "--tool",
        "claude-code",
        "--session",
        "s1",
    ];
    let out = hippo.run(&[&start[..], &["--task", "fix the retry"]].concat(), None);
    assert!(out.status.success(), "{}", stderr(&out));
    let started = hippo.session("s1")["started"].as_str().unwrap().to_owned();

    let out = hippo.run(&["context", "--session", "s1"], None);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        format!(
            "# Start here\n\nRead the protocol first.\n\n\
             session: s1 claude-code {started}\n\nlinter: overdue=0 dangling=0\n"
        )
    );

    // Required parts over the budget fail; optional ones are omitted.
    let out = hippo.run(&["context", "--budget", "10"], None);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).starts_with("context over budget: "),
        "{}",
        stderr(&out)
    );
    assert!(stderr(&out).ends_with(" > 10\n"), "{}", stderr(&out));
    fs::write(
        hippo.workspace.join("notes/Retry policy.md"),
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
    let out = hippo.run(&optional, None);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), "");
    let omitted = stderr(&out);
    assert!(omitted.contains("omitted: relevant (") && omitted.contains("omitted: linter ("));

    // A session that does not exist, or an id that cannot be one, is an error.
    assert_eq!(
        hippo
            .run(&["context", "--session", "nobody"], None)
            .status
            .code(),
        Some(1)
    );
    let bad = ["session", "start", "--tool", "codex", "--session", "../x"];
    assert_eq!(hippo.run(&bad, None).status.code(), Some(1));

    // Ending with a handoff from stdin.
    let end = [
        "session",
        "end",
        "--session",
        "s1",
        "--note",
        "notes/START HERE.md",
    ];
    let out = hippo.run(
        &[&end[..], &["--handoff", "-"]].concat(),
        Some("Done; see [[START HERE]].\n"),
    );
    assert!(out.status.success(), "{}", stderr(&out));
    let record = hippo.session("s1");
    assert_eq!(record["handoff"], "Done; see [[START HERE]].\n");
    assert_eq!(record["notes_touched"][0], "notes/START HERE.md");
    assert!(record["no_change_reason"].is_null());
}

#[test]
fn hooks_print_context_and_never_fail_the_session() {
    let hippo = Hippo::init();
    let start = r#"{"session_id":"h1","hook_event_name":"SessionStart","source":"startup"}"#;
    let out = hippo.run(&["hook", "session-start"], Some(start));
    assert!(out.status.success(), "{}", stderr(&out));
    let record = hippo.session("h1");
    let started = record["started"].as_str().unwrap();
    let printed = stdout(&out);
    assert_eq!(
        printed,
        format!("# Start here\n\nRead the protocol first.\n\nsession: h1 claude-code {started}\n")
    );
    assert_eq!(record["context_bytes_at_start"], printed.len());
    assert_eq!(record["derived"], false);

    // The first prompt gets the relevant notes (never the entry note,
    // which the block already has) and the linter counts and becomes the
    // task; later prompts get nothing.
    fs::write(
        hippo.workspace.join("notes/Retry policy.md"),
        "# Retry policy\n\nRetries back off.\n",
    )
    .unwrap();
    let prompt = r#"{"session_id":"h1","hook_event_name":"UserPromptSubmit","prompt":"the retry policy, please"}"#;
    let out = hippo.run(&["hook", "prompt"], Some(prompt));
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "relevant:\n- Retry policy: Retries back off.\n\nlinter: overdue=0 dangling=0\n"
    );
    let record = hippo.session("h1");
    assert_eq!(record["task"], "the retry policy, please");
    assert_eq!(record["task_seen"], true);
    let out = hippo.run(&["hook", "prompt"], Some(prompt));
    assert!(out.status.success());
    assert_eq!(stdout(&out), "");

    let end = r#"{"session_id":"h1","hook_event_name":"SessionEnd"}"#;
    assert!(hippo
        .run(&["hook", "session-end"], Some(end))
        .status
        .success());
    let record = hippo.session("h1");
    assert!(record["ended"].is_string());
    assert_eq!(record["no_change_reason"], "unspecified");

    // A prompt of a session the hooks did not start is passed over.
    let out = hippo.run(
        &["hook", "prompt"],
        Some(r#"{"session_id":"nobody","prompt":"hi"}"#),
    );
    assert!(out.status.success());
    assert_eq!((stdout(&out), stderr(&out)), (String::new(), String::new()));
    let line = last_line(hippo.home.path());
    assert_eq!(
        (&line["event"], &line["outcome"], &line["session"]),
        (
            &Value::from("prompt"),
            &Value::from("empty"),
            &Value::from("nobody")
        )
    );

    // A session end with no session id gets a generated one, and ends
    // nothing.
    let out = hippo.run(
        &["hook", "session-end"],
        Some(r#"{"hook_event_name":"SessionEnd"}"#),
    );
    assert!(out.status.success());
    assert_eq!((stdout(&out), stderr(&out)), (String::new(), String::new()));
    let line = last_line(hippo.home.path());
    assert_eq!(line["event"], "session-end");
    assert_eq!(line["outcome"], "empty");
    assert_eq!(line["id_source"], "generated");

    // Errors print nothing anywhere, exit 0, and log their reason.
    for (hook, input) in [
        ("session-start", "not json"),
        ("session-start", r#"{"session_id":"../escape"}"#),
    ] {
        let out = hippo.run(&["hook", hook], Some(input));
        assert!(out.status.success(), "{hook} {input}");
        assert_eq!((stdout(&out), stderr(&out)), (String::new(), String::new()));
        let line = last_line(hippo.home.path());
        assert_eq!(
            (&line["outcome"], &line["why"]),
            (&Value::from("error"), &Value::from("input")),
            "{input}"
        );
    }
}

#[test]
fn a_session_start_whose_compile_fails_still_leaves_the_started_record() {
    let hippo = Hippo::init();
    let out = hippo.run(&["config", "set", "budget_bytes", "10", "--yes"], None);
    assert!(out.status.success(), "{}", stderr(&out));
    let app = hippo.workspace.join("app");
    fs::create_dir(&app).unwrap();
    let cwd = Value::from(app.display().to_string());

    // Claude Code: nothing printed, exit 0, a `budget` line, and the
    // record as `session start` writes it.
    let start = r#"{"session_id":"f1","hook_event_name":"SessionStart","source":"startup"}"#;
    let out = hippo.run(&["hook", "session-start"], Some(start));
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!((stdout(&out), stderr(&out)), (String::new(), String::new()));
    assert_eq!(last_line(hippo.home.path())["why"], "budget");
    let record = hippo.session("f1");
    assert_eq!(record["derived"], false);
    assert_eq!(record["ended"], Value::Null);
    assert_eq!(record["context_bytes_at_start"], 0);
    assert!(record.get("context_start").is_none_or(Value::is_null));

    // Codex and Gemini go through the second compile site.
    let start = format!(
        r#"{{"session_id":"f2","cwd":{cwd},"hook_event_name":"SessionStart","source":"startup"}}"#
    );
    let out = hippo.run(&["hook", "session-start", "--agent", "codex"], Some(&start));
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!((stdout(&out), stderr(&out)), (String::new(), String::new()));
    let line = last_line(hippo.home.path());
    assert_eq!(
        (&line["agent"], &line["why"]),
        (&Value::from("codex"), &Value::from("budget"))
    );
    let record = hippo.session("codex-f2");
    assert_eq!(record["tool"], "codex");
    assert_eq!(record["derived"], false);
    assert_eq!(record["context_bytes_at_start"], 0);
    assert!(record.get("context_start").is_none_or(Value::is_null));
}

#[test]
fn codex_hooks_act_only_in_the_workspace_and_answer_in_json() {
    let hippo = Hippo::init();
    fs::write(
        hippo.workspace.join("notes/Retry policy.md"),
        "# Retry policy\n\nRetries back off.\n",
    )
    .unwrap();
    let app = hippo.workspace.join("app");
    fs::create_dir(&app).unwrap();
    let cwd = Value::from(app.display().to_string());
    let codex = ["--agent", "codex"];
    let run = |hook: &str, input: &str| {
        let out = hippo.run(&[&["hook", hook][..], &codex[..]].concat(), Some(input));
        assert!(out.status.success(), "{hook} {input}");
        out
    };

    // Install, idempotent, then status, in the scratch ~/.codex.
    let out = hippo.run(&["hooks", "install", "--agent", "codex"], None);
    assert!(
        stdout(&out).contains("installed   ~/.codex/hooks.json\n"),
        "{}",
        stdout(&out)
    );
    let file = hippo.user_home.path().join(".codex/hooks.json");
    let hooks: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    // Run by this binary's absolute path, never through PATH.
    let command = hooks["hooks"]["SessionStart"][0]["hooks"][0]["command"]
        .as_str()
        .unwrap();
    assert!(command.starts_with('/'), "{command}");
    assert!(
        command.ends_with("/hippo hook session-start --agent codex"),
        "{command}"
    );
    assert_eq!(hooks["hooks"]["SessionEnd"][0]["hooks"][0]["timeout"], 3);
    let out = hippo.run(&["hooks", "install", "--agent", "codex"], None);
    assert!(
        stdout(&out).contains("unchanged   ~/.codex/hooks.json\n"),
        "{}",
        stdout(&out)
    );
    let out = hippo.run(&["hooks", "status", "--agent", "codex"], None);
    assert_eq!(
        stdout(&out)
            .lines()
            .filter(|l| l.contains("installed"))
            .count(),
        1,
        "{}",
        stdout(&out)
    );
    let out = hippo.run(
        &["hooks", "install", "--agent", "codex", "--workspace", "/x"],
        None,
    );
    assert!(!out.status.success());

    // Session start: JSON with the block, a declared codex record.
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
    let record = hippo.session("codex-019a");
    assert_eq!(record["tool"], "codex");
    assert_eq!(record["derived"], false);
    assert_eq!(record["context_start"], block);

    // A sub-agent's prompt is passed over; the first prompt gets the
    // relevant notes; a later one gets nothing.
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
        hippo.session("codex-019a")["task"],
        "the retry policy, please"
    );
    assert_eq!(stdout(&run("prompt", &prompt(""))), "");

    // Session end with a transcript: the last assistant message, redacted,
    // is a derived handoff.
    let transcript = hippo.user_home.path().join("rollout-x.jsonl");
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
    let record = hippo.session("codex-019a");
    let handoff = record["handoff"].as_str().unwrap();
    assert!(
        handoff.starts_with("Done; key ") && !handoff.contains("sk-ant-"),
        "{handoff}"
    );
    assert_eq!(record["handoff_derived"], true);
    assert!(record["no_change_reason"].is_null());
    assert!(record["ended"].is_string());

    // Without a readable transcript the end is unspecified.
    let start2 = start.replace("019a", "019b");
    run("session-start", &start2);
    run(
        "session-end",
        &format!(r#"{{"session_id":"019b","cwd":{cwd},"transcript_path":"/nonexistent"}}"#),
    );
    assert_eq!(
        hippo.session("codex-019b")["no_change_reason"],
        "unspecified"
    );

    // Outside the workspace: nothing printed, nothing written.
    let outside = hippo.user_home.path().display().to_string();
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
    assert!(!hippo
        .workspace
        .join(".hippo/sessions/codex-019c.json")
        .exists());

    // Uninstall leaves an empty hooks object.
    let out = hippo.run(&["hooks", "uninstall", "--agent", "codex"], None);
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
    let hippo = Hippo::init();
    fs::write(
        hippo.workspace.join("notes/Retry policy.md"),
        "# Retry policy\n\nRetries back off.\n",
    )
    .unwrap();
    let app = hippo.workspace.join("app");
    fs::create_dir(&app).unwrap();
    let cwd = Value::from(app.display().to_string());
    let run = |hook: &str, input: &str| {
        let out = hippo.run(&["hook", hook, "--agent", "gemini"], Some(input));
        assert!(out.status.success(), "{hook} {input}");
        out
    };

    // Install beside the other settings, in the scratch ~/.gemini.
    let file = hippo.user_home.path().join(".gemini/settings.json");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, r#"{"mcpServers": {"x": {"command": "x"}}}"#).unwrap();
    let out = hippo.run(&["hooks", "install", "--agent", "gemini"], None);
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
        command.starts_with('/') && command.ends_with("/hippo hook prompt --agent gemini"),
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
    assert_eq!(hippo.session("gemini-g1")["tool"], "gemini");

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

    // Session end: the last answer of the session file is the handoff.
    let transcript = hippo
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
    let record = hippo.session("gemini-g1");
    assert_eq!(record["handoff"], "done, see retry.ts");

    // Outside the workspace: nothing.
    let elsewhere = r#"{"session_id":"g2","cwd":"/","hook_event_name":"SessionStart"}"#;
    assert_eq!(stdout(&run("session-start", elsewhere)), "");
}

#[test]
fn codex_hooks_without_a_set_up_hippo_say_nothing() {
    let home = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_hippo"))
        .args(["hook", "session-start", "--agent", "codex"])
        .env("HIPPO_HOME", home.path().join("none"))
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
    let hippo = Hippo::init();
    // Index the synthetic transcripts only (not the eval set's under
    // `eval/`), run in the workspace, and never run a model.
    let copies = hippo.home.path().join("transcripts");
    fixtures_in(&copies, &hippo.workspace);
    let config = format!(
        "workspace = \"{}\"\ntranscript_roots = [\"{}/claude-code\", \"{}/codex\"]\n\
         model_command = []\n",
        hippo.workspace.display(),
        copies.display(),
        copies.display(),
    );
    fs::write(hippo.home.path().join("config.toml"), config).unwrap();

    let out = hippo.run(&["ingest"], None);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "indexed 3 files, skipped 0, derived 3 sessions\n"
    );
    let out = hippo.run(&["ingest"], None);
    assert_eq!(
        stdout(&out),
        "indexed 0 files, skipped 3, derived 0 sessions\n"
    );

    let codex = "codex-01900000-c0de-7000-8000-000000000001";
    let out = hippo.run(&["recall", "retry backoff"], None);
    assert!(out.status.success(), "{}", stderr(&out));
    let lines = stdout(&out);
    assert!(
        lines
            .lines()
            .any(|line| line.starts_with(&format!("{codex} codex "))),
        "{lines}"
    );
    let out = hippo.run(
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
    // The key is redacted, so nothing matches: the empty result names the
    // next step, and JSON stays empty.
    let out = hippo.run(&["recall", "AKIAFAKEFAKEFAKE0000"], None);
    assert!(
        stdout(&out).starts_with("no turn matches \"AKIAFAKEFAKEFAKE0000\"\n"),
        "{}",
        stdout(&out)
    );
    let out = hippo.run(&["recall", "AKIAFAKEFAKEFAKE0000", "--json"], None);
    assert_eq!(stdout(&out), "");
    let out = hippo.run(&["recall", "--raw", "AND AND"], None);
    assert_eq!(out.status.code(), Some(1));
    assert!(!stderr(&out).is_empty());

    let out = hippo.run(&["log"], None);
    assert!(out.status.success(), "{}", stderr(&out));
    let path = PathBuf::from(stdout(&out).trim_end());
    assert_eq!(path, hippo.workspace.join("notes/Session log.md"));
    assert!(fs::read_to_string(&path)
        .unwrap()
        .starts_with("# Session log\n"));
    let out = hippo.run(&["log", "--stdout"], None);
    assert!(stdout(&out).contains(&format!("codex {codex} — (no task)")));

    // Nothing is wrong yet; a snapshot without a receipt is a problem.
    let out = hippo.run(&["doctor"], None);
    assert!(out.status.success(), "{}", stdout(&out));
    assert!(stdout(&out).starts_with("check | status | detail\n"));
    let snapshot = hippo
        .workspace
        .join(".hippo/snapshots/01JC9X4Q3A8M2K7N5P6R8S9T0V");
    fs::create_dir_all(&snapshot).unwrap();
    let out = hippo.run(&["doctor"], None);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stdout(&out).contains("snapshots | problem"),
        "{}",
        stdout(&out)
    );
}

// `hippo show` and `hippo context --json`.

use hippo_core::adapters::Role;
use hippo_core::index::{Index, SessionSource, Turn};
use hippo_core::records::{
    Evidence, Proposal, ProposalKind, Receipt, Session, Tool as RecordTool, Verdict,
};
use hippo_core::redact::redact;
use time::macros::datetime;

const PROPOSAL: &str = "01JC9X4Q3A8M2K7N5P6R8S9T0V";
const CONFIRM: &str = "01JC9X4Q3A8M2K7N5P6R8S9T1A";
const REJECT: &str = "01JC9X4Q3A8M2K7N5P6R8S9T1B";
const OTHER: &str = "01JC9X4Q3A8M2K7N5P6R8S9T0W";

impl Hippo {
    /// Writes the index turns of session `id`: user, then a tool turn.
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
            .save(&self.workspace.join(format!(".hippo/sessions/{id}.json")))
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
            .save(&self.workspace.join(format!(".hippo/proposals/{id}.json")))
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
            .save(&self.workspace.join(format!(".hippo/receipts/{id}.json")))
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
    let hippo = Hippo::init();
    assert_eq!(
        hippo.fail(&["show", "day", "2026-11-08"]),
        format!(
            "no rollup in {}: run hippo ingest, which writes it\n",
            hippo.home.path().display()
        )
    );
    hippo.index_turns("s1");
    let index = Index::open(hippo.home.path(), false).unwrap();
    hippo_core::rollup::refresh(hippo.home.path(), None, &index).unwrap();

    let text = hippo.ok(&["show", "day", "2026-11-08"]);
    assert_eq!(
        text,
        "2026-11-08: 1 sessions, 0 agents, 2 turns, 0 edits, 0 pull requests opened, 0 merged\n\
         fix the · - · 2 turns · 0 edits · interrupted · s1\n"
    );
    // 03:00 UTC is the day before at -05:00.
    let text = hippo.ok(&["show", "day", "2026-11-08", "--offset", "-05:00"]);
    assert!(text.starts_with("2026-11-08: 0 sessions"), "{text}");
    let value: Value =
        serde_json::from_str(&hippo.ok(&["show", "day", "2026-11-08", "--json"])).unwrap();
    assert_eq!(value["rows"][0]["id"], "s1");
    assert_eq!(value["rows"][0]["ending"], "interrupted");
    assert!(hippo.fail(&["show", "day", "8 Nov"]).contains("YYYY-MM-DD"));
}

#[test]
fn show_session_prints_the_log_line_and_the_turns() {
    let hippo = Hippo::init();
    hippo.write_session("s1");
    // No index yet.
    assert_eq!(
        hippo.fail(&["show", "session", "s1"]),
        "no index; run hippo ingest\n"
    );
    hippo.index_turns("s1");
    hippo.index_turns("orphan");

    let log = hippo.ok(&["log", "--stdout"]);
    let line = log.lines().find(|l| l.starts_with("- ")).unwrap();
    let text = hippo.ok(&["show", "session", "s1"]);
    assert_eq!(
        text,
        format!("{line}\ntitle: fix the\n0 user fix the retry backoff\n1 tool Bash cargo test\n")
    );
    assert!(line.contains("turns 2"));

    let lines = json_lines(&hippo.ok(&["show", "session", "s1", "--json"]));
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0], hippo.session("s1"));
    assert_eq!(lines[1]["ordinal"], 0);
    assert_eq!(lines[1]["text"], "fix the\nretry backoff");
    assert_eq!(lines[1]["tool_name"], Value::Null);
    assert_eq!(lines[1]["ts"], "2026-11-08T03:00:00.000000Z");
    assert_eq!(lines[2]["tool_name"], "Bash");
    assert!(hippo
        .ok(&["show", "session", "s1", "--json"])
        .lines()
        .all(|l| !l.contains('\n')));

    // Turns without a record.
    let text = hippo.ok(&["show", "session", "orphan"]);
    assert!(text.starts_with("(no session record)\ntitle: "), "{text}");
    let lines = json_lines(&hippo.ok(&["show", "session", "orphan", "--json"]));
    assert_eq!(lines[0], Value::Null);
    assert_eq!(lines.len(), 3);

    // A record without turns.
    hippo.write_session("quiet");
    let text = hippo.ok(&["show", "session", "quiet"]);
    assert!(text.ends_with("\nno indexed turns\n"), "{text}");
    assert!(text.starts_with("- 03:00 claude-code quiet"), "{text}");
    assert_eq!(
        json_lines(&hippo.ok(&["show", "session", "quiet", "--json"])).len(),
        1
    );

    assert_eq!(
        hippo.fail(&["show", "session", "nope"]),
        "no indexed session nope (hippo fleet lists today's sessions, hippo show day <date> a day's)\n"
    );
    assert_eq!(
        hippo.fail(&["show", "session", "bad/id"]),
        "invalid session id \"bad/id\"\n"
    );
}

#[test]
fn show_proposal_prints_receipts_and_evidence() {
    let hippo = Hippo::init();
    hippo.index_turns("s1");
    hippo.write_proposal(PROPOSAL, "notes/START HERE.md", &[("s1", 1), ("s2", 7)]);
    hippo.write_receipt(REJECT, PROPOSAL, Verdict::Reject, false);
    hippo.write_receipt(CONFIRM, PROPOSAL, Verdict::Confirm, true);
    hippo.write_receipt("01JC9X4Q3A8M2K7N5P6R8S9T1C", OTHER, Verdict::Confirm, true);

    let text = hippo.ok(&["show", "proposal", PROPOSAL]);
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
    let value = json_lines(&hippo.ok(&["show", "proposal", PROPOSAL, "--json"]));
    assert_eq!(value.len(), 1);
    let value = &value[0];
    let on_disk: Value = serde_json::from_str(
        &fs::read_to_string(
            hippo
                .workspace
                .join(format!(".hippo/proposals/{PROPOSAL}.json")),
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

    // A receipt whose proposal is missing.
    assert_eq!(
        hippo.fail(&["show", "proposal", OTHER]),
        format!("no proposal {OTHER}\n")
    );
    let err = hippo.fail(&["show", "proposal", "nope"]);
    assert!(err.starts_with("not a proposal id: nope"), "{err}");
}

#[test]
fn show_note_prints_lint_findings_and_receipts() {
    let hippo = Hippo::init();
    fs::write(
        hippo.workspace.join("notes/Topic.md"),
        "---\ntype: policy\n---\n# Topic\n\nSee [[Missing note]].\n",
    )
    .unwrap();
    hippo.write_proposal(PROPOSAL, "./notes/Topic.md", &[]);
    hippo.write_receipt(CONFIRM, PROPOSAL, Verdict::Confirm, true);
    hippo.write_proposal(OTHER, "notes/START HERE.md", &[]);
    hippo.write_receipt(REJECT, OTHER, Verdict::Reject, false);

    let text = hippo.ok(&["show", "note", "notes/Topic.md"]);
    assert_eq!(
        text,
        format!(
            "lint dangling-link [[Missing note]]\n\
             receipt {CONFIRM} confirm {PROPOSAL} 2026-11-08T04:00:01Z\n"
        )
    );
    let same = hippo.ok(&["show", "note", "./notes/Topic.md"]);
    assert_eq!(same, text);
    let value = json_lines(&hippo.ok(&["show", "note", "notes/Topic.md", "--json"]));
    assert_eq!(value.len(), 1);
    assert_eq!(value[0]["note"], "notes/Topic.md");
    assert_eq!(
        value[0]["lint"],
        serde_json::json!([{"kind": "dangling-link", "detail": "[[Missing note]]"}])
    );
    assert_eq!(value[0]["receipts"].as_array().unwrap().len(), 1);
    assert_eq!(value[0]["receipts"][0]["id"], CONFIRM);

    // A clean note prints nothing.
    assert_eq!(
        hippo.ok(&["show", "note", "notes/START HERE.md"]),
        format!("receipt {REJECT} reject {OTHER} no\n")
    );

    assert_eq!(
        hippo.fail(&["show", "note", "notes/Gone.md"]),
        "no note notes/Gone.md\n"
    );
    for outside in ["../x.md", ".hippo/hippo.toml", "README.md"] {
        let err = hippo.fail(&["show", "note", outside]);
        assert!(err.starts_with("not a note inside notes_dir"), "{err}");
    }
}

#[test]
fn context_json_matches_the_text_and_the_omitted_lines() {
    let hippo = Hippo::init();
    let settings = hippo.workspace.join(".hippo/hippo.toml");
    let toml = fs::read_to_string(&settings).unwrap();
    let toml = toml.replace(
        "required_notes = []",
        "required_notes = [\"notes/START HERE.md\"]",
    );
    assert!(toml.contains("START HERE"), "{toml}");
    fs::write(&settings, toml).unwrap();
    let text = hippo.ok(&["context", "--task", "protocol"]);
    let out = hippo.run(&["context", "--task", "protocol", "--json"], None);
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

    // A budget that fits only the required parts omits the rest, as the
    // text form reports on stderr.
    let plain = hippo.run(&["context", "--task", "protocol", "--budget", "100"], None);
    let json = hippo.run(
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

    // Errors are as without --json.
    let err = hippo.fail(&["context", "--budget", "10", "--json"]);
    assert!(err.starts_with("context over budget: "), "{err}");
    assert_eq!(
        hippo.fail(&["context", "--session", "nope", "--json"]),
        "no session nope\n"
    );
}

/// Runs `hippo hook session-start --plugin` with `input` on stdin, the
/// user's Claude settings in `claude_dir`, in `cwd`, with `HIPPO_HOME`
/// `home`.
fn plugin_hook(
    home: &std::path::Path,
    user_home: &std::path::Path,
    claude_dir: &std::path::Path,
    cwd: &std::path::Path,
    input: &str,
) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_hippo"))
        .args(["hook", "session-start", "--plugin"])
        .current_dir(cwd)
        .env("HIPPO_HOME", home)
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
    // Each start is a session of its own: a second answer to one start
    // within seconds is claimed.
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

    // Not set up: nothing, not even the not-set-up line.
    let empty = tempfile::tempdir().unwrap();
    let out = plugin_hook(
        empty.path(),
        empty.path(),
        claude.path(),
        &elsewhere,
        &input(&elsewhere),
    );
    silent(&out, "not set up");

    // History only: no notes to give.
    let history = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_hippo"))
        .arg("init")
        .current_dir(&elsewhere)
        .env("HIPPO_HOME", history.path())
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

    // A workspace: outside it nothing, inside it the required parts, with
    // no session line and no session record.
    let hippo = Hippo::init();
    let run = |cwd: &std::path::Path, stdin: &str| {
        plugin_hook(
            hippo.home.path(),
            hippo.user_home.path(),
            claude.path(),
            cwd,
            stdin,
        )
    };
    silent(
        &run(&elsewhere, &input(&elsewhere)),
        "outside the workspace",
    );
    let block = "# Start here\n\nRead the protocol first.\n";
    let ws = hippo.workspace.clone();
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
        !ws.join(".hippo/sessions").exists()
            || fs::read_dir(ws.join(".hippo/sessions"))
                .unwrap()
                .next()
                .is_none()
    );
    let line = last_line(hippo.home.path());
    assert_eq!(
        (&line["agent"], &line["event"], &line["outcome"]),
        (
            &Value::from("claude-code"),
            &Value::from("start"),
            &Value::from("delivered")
        )
    );
    // A second copy answering the same start within seconds stays quiet.
    let again = format!("p{}", n.get());
    silent(
        &run(&elsewhere, &with_id(&again, &sub)),
        "the same start again",
    );
    assert_eq!(last_line(hippo.home.path())["why"], "claimed");
    // Without a cwd in the input, the process's directory counts.
    let out = run(&ws, r#"{"session_id":"p-no-cwd"}"#);
    assert_eq!(stdout(&out).trim_end(), block.trim_end());
    // Input that is not JSON prints nothing and logs an input error.
    silent(&run(&elsewhere, "not json"), "not json, outside");
    assert_eq!(last_line(hippo.home.path())["why"], "input");

    // A settings file that already runs the workspace hook silences it.
    let hook = r#"{"hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": "hippo hook session-start"}]}]}}"#;
    for file in [
        ws.join(".claude/settings.json"),
        ws.join(".claude/settings.local.json"),
        sub.join(".claude/settings.json"),
        claude.path().join("settings.json"),
    ] {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, hook).unwrap();
        silent(&run(&elsewhere, &input(&sub)), &file.display().to_string());
        // An unreadable file is the same as no hook.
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
    // `hippo hooks install` writes what the check looks for.
    let out = hippo.run(
        &["hooks", "install", "--workspace", &ws.display().to_string()],
        None,
    );
    assert!(out.status.success(), "{}", stderr(&out));
    silent(&run(&elsewhere, &input(&ws)), "after hooks install");
}

/// Copies the fixtures' Claude Code and Codex transcripts under `to`,
/// moving their working directory (`/work/example`) to `cwd`, so that their
/// sessions ran in that workspace and get records there.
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

/// A kept rule's record in `$HIPPO_HOME/lessons/`.
fn kept_rule(
    hippo: &Hippo,
    id: &str,
    rule: &str,
    terms: &[&str],
    sessions: usize,
    scope: &str,
    note: Option<&str>,
) {
    let record = serde_json::json!({
        "protocol": "HIPPO_V1",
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
    let dir = hippo.home.path().join("lessons");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(format!("{id}.json")), record.to_string()).unwrap();
}

#[test]
fn a_start_with_no_room_for_its_rules_cache_still_prints_the_rules() {
    let hippo = Hippo::init();
    kept_rule(
        &hippo,
        "01JE0000000000000000000001",
        "Use pnpm in every repository, never npm.",
        &["pnpm", "npm"],
        3,
        "machine",
        None,
    );
    fs::write(hippo.home.path().join("cache"), "not a folder").unwrap();
    let start = r#"{"session_id":"r1","hook_event_name":"SessionStart","source":"startup"}"#;
    let out = hippo.run(&["hook", "session-start"], Some(start));
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("- Use pnpm in every repository, never npm."));
}

#[test]
fn kept_rules_reach_every_start_block_outside_the_workspace_and_on_a_new_topic() {
    let hippo = Hippo::init();
    fs::write(
        hippo.workspace.join("notes/Agent rules.md"),
        "# Agent rules\n\n- **Lint.** Run the linter before every commit. <!-- hippo:lesson L-01JE0000000000000000000003 -->\n",
    )
    .unwrap();
    kept_rule(
        &hippo,
        "01JE0000000000000000000001",
        "Use pnpm in every repository, never npm.",
        &["pnpm", "npm"],
        3,
        "machine",
        None,
    );
    kept_rule(
        &hippo,
        "01JE0000000000000000000002",
        "Build the Android app with the gradle wrapper, never a global gradle.",
        &["androi", "gradle", "wrappe"],
        2,
        "machine",
        None,
    );
    kept_rule(
        &hippo,
        "01JE0000000000000000000003",
        "Run the linter before every commit.",
        &["linter", "commit"],
        2,
        "workspace",
        Some("notes/Agent rules.md"),
    );
    // A workspace rule whose bullet was reverted is not given.
    kept_rule(
        &hippo,
        "01JE0000000000000000000004",
        "Deploy only on Tuesdays.",
        &["deploy", "tuesda"],
        9,
        "workspace",
        Some("notes/Agent rules.md"),
    );

    // In the workspace: every rule in force, best first.
    let start = r#"{"session_id":"r1","hook_event_name":"SessionStart","source":"startup"}"#;
    let out = hippo.run(&["hook", "session-start"], Some(start));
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
    // The start left its rules cache, and a second start prints the same.
    assert!(hippo.home.path().join("cache/rules.json").is_file());
    let again = r#"{"session_id":"r1b","hook_event_name":"SessionStart","source":"startup"}"#;
    let second = stdout(&hippo.run(&["hook", "session-start"], Some(again)));
    let rules = |text: &str| text[text.find("rules (kept").unwrap()..].to_owned();
    assert_eq!(rules(&second), rules(&printed));

    // Outside it, a Codex session gets the machine rules only.
    let elsewhere = tempfile::tempdir().unwrap();
    let input = serde_json::json!({"session_id": "c9", "cwd": elsewhere.path(), "hook_event_name": "SessionStart"}).to_string();
    let out = hippo.run(&["hook", "session-start", "--agent", "codex"], Some(&input));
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

    // The rules-only hook, with no profile settings file yet: machine rules
    // outside the workspace, everything inside.
    let u = std::cell::Cell::new(0);
    let at = |dir: &Path| {
        u.set(u.get() + 1);
        serde_json::json!({"session_id": format!("u{}", u.get()), "cwd": dir}).to_string()
    };
    let out = hippo.run(
        &["hook", "session-start", "--rules-only"],
        Some(&at(elsewhere.path())),
    );
    let printed = stdout(&out);
    assert!(
        printed.contains("Use pnpm") && !printed.contains("linter"),
        "{printed}"
    );
    let out = hippo.run(
        &["hook", "session-start", "--rules-only"],
        Some(&at(&hippo.workspace)),
    );
    assert!(stdout(&out).contains("linter"), "{}", stdout(&out));

    // `--user` installs the full hook in the profile, ~/.claude, so the
    // rules-only hook stands aside inside the workspace and out.
    let out = hippo.run(&["hooks", "install", "--user"], None);
    assert!(out.status.success(), "{}", stderr(&out));
    let settings =
        fs::read_to_string(hippo.user_home.path().join(".claude/settings.json")).unwrap();
    assert!(settings.contains("hook session-start\""), "{settings}");
    assert!(settings.contains("hook prompt\""), "{settings}");
    assert!(!settings.contains("--rules-only"), "{settings}");
    for dir in [elsewhere.path(), hippo.workspace.as_path()] {
        let out = hippo.run(&["hook", "session-start", "--rules-only"], Some(&at(dir)));
        assert_eq!(stdout(&out), "", "{}", dir.display());
        let line = last_line(hippo.home.path());
        assert_eq!(line["outcome"], "skipped", "{line}");
        assert_eq!(line["why"], "hooked-elsewhere", "{line}");
    }

    // A long session: with a small Rules budget the Android rule is cut at
    // the start, and a prompt on Android later brings it.
    let out = hippo.run(
        &["config", "set", "rules_budget_bytes", "140", "--yes"],
        None,
    );
    assert!(out.status.success(), "{}", stderr(&out));
    let start = r#"{"session_id":"r2","hook_event_name":"SessionStart","source":"startup"}"#;
    let printed = stdout(&hippo.run(&["hook", "session-start"], Some(start)));
    assert!(
        printed.contains("Use pnpm") && !printed.contains("gradle"),
        "{printed}"
    );
    assert!(printed.contains("more: hippo lessons --all"), "{printed}");
    let prompt = |text: &str| {
        let input = serde_json::json!({"session_id": "r2", "prompt": text}).to_string();
        stdout(&hippo.run(&["hook", "prompt"], Some(&input)))
    };
    prompt("fix the checkout page totals");
    // Distinct texts: the same text twice within seconds is one prompt.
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
    // The hook log names each output, never the prompt.
    let logs = hippo.home.path().join("logs");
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

/// A pending lesson's record, kept into `notes/Agent rules.md`.
fn pending_rule(hippo: &Hippo, id: &str, rule: &str, sessions: usize) {
    let record = serde_json::json!({
        "protocol": "HIPPO_V1",
        "id": id,
        "kind": "correction",
        "key": "k",
        "terms": ["k"],
        "title": rule,
        "rule": rule,
        "target": {"note": "notes/Agent rules.md", "section": null, "new": false},
        "evidence": [],
        "seen": {"sessions": sessions, "profiles": [], "first": "2026-11-01T00:00:00Z", "last": "2026-11-02T00:00:00Z"},
        "status": "pending",
        "created": "2026-11-01T00:00:00Z",
        "updated": "2026-11-02T00:00:00Z",
        "scope": "workspace",
    });
    let dir = hippo.home.path().join("lessons");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(format!("{id}.json")), record.to_string()).unwrap();
}

#[test]
fn the_start_block_asks_once_and_an_agent_records_only_that_answer() {
    let hippo = Hippo::init();
    fs::write(
        hippo.workspace.join("notes/Agent rules.md"),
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
    pending_rule(&hippo, a, "Run the linter before every commit.", 4);
    pending_rule(&hippo, b, "Use pnpm, never npm.", 3);
    pending_rule(&hippo, c, "Write commit messages in the imperative.", 2);
    pending_rule(&hippo, d, "Keep pull requests under 400 lines.", 1);
    let start = |id: &str| {
        let input =
            serde_json::json!({"session_id": id, "hook_event_name": "SessionStart"}).to_string();
        stdout(&hippo.run(&["hook", "session-start"], Some(&input)))
    };
    let first = start("k1");
    assert!(
        first.contains("hippo drafted 3 rules from the person's corrections."),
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
    // The next session the same day asks only about the rule left.
    let second = start("k2");
    assert!(
        second.contains("hippo drafted 1 rule from") && second.contains(d),
        "{second}"
    );
    assert!(!start("k3").contains("hippo drafted"));

    let claude = [("CLAUDECODE", "1")];
    let out = hippo.run_env(&["lessons", "keep", a], None, &claude);
    assert!(out.status.success(), "{}", stderr(&out));
    let record: Value = serde_json::from_str(
        &fs::read_to_string(hippo.home.path().join(format!("lessons/{a}.json"))).unwrap(),
    )
    .unwrap();
    assert_eq!(record["status"], "kept");
    assert_eq!(record["kept"]["by"], "agent");
    let note = || fs::read_to_string(hippo.workspace.join("notes/Agent rules.md")).unwrap();
    assert!(note().contains("Run the linter before every commit."));
    let out = hippo.run_env(&["lessons", "dismiss", b], None, &claude);
    assert!(out.status.success(), "{}", stderr(&out));

    // A rule hippo did not ask about: refused for an agent, fine for the
    // person.
    pending_rule(&hippo, "01JF0000000000000000000005", "Never force-push.", 2);
    let out = hippo.run_env(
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
    let out = hippo.run(&["lessons", "keep", "01JF0000000000000000000005"], None);
    assert!(out.status.success(), "{}", stderr(&out));

    // Undo takes a kept rule back out of its note.
    let out = hippo.run(&["lessons", "undo", a], None);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(!note().contains("Run the linter before every commit."));
    let record: Value = serde_json::from_str(
        &fs::read_to_string(hippo.home.path().join(format!("lessons/{a}.json"))).unwrap(),
    )
    .unwrap();
    assert_eq!(record["status"], "dismissed");
}

// ---------------------------------------------------------------------------
// The hook's checks, claims and scopes (docs/designs/coverage.md, PR 5)

const FULL_HOOK: &str = r#"{"hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": "hippo hook session-start"}]}]}}"#;
const BLOCK: &str = "# Start here\n\nRead the protocol first.\n";
const PNPM: &str = "Use pnpm in every repository, never npm.";

impl Hippo {
    fn lines(&self) -> Vec<Value> {
        hook_lines(self.home.path())
    }

    fn last(&self) -> Value {
        last_line(self.home.path())
    }

    /// Runs a hook with `input` (JSON) on stdin and the extra `env`; its
    /// stdout, after checking it exited 0 and wrote nothing on stderr.
    fn hook(&self, args: &[&str], input: &Value, env: &[(&str, &str)]) -> String {
        let mut all = vec!["hook"];
        all.extend_from_slice(args);
        let out = self.run_env(&all, Some(&input.to_string()), env);
        assert!(out.status.success(), "{args:?}");
        assert_eq!(stderr(&out), "", "{args:?} {input}");
        stdout(&out)
    }

    /// A machine rule, given in every session.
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

    /// Puts `line` first in `config.toml`, where a top-level key belongs.
    fn config_line(&self, line: &str) {
        let path = self.home.path().join("config.toml");
        let text = fs::read_to_string(&path).unwrap();
        fs::write(&path, format!("{line}\n{text}")).unwrap();
    }

    /// The claim files of `session`.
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

    /// The session records in the workspace.
    fn records(&self) -> usize {
        fs::read_dir(self.workspace.join(".hippo/sessions"))
            .map(|d| d.count())
            .unwrap_or(0)
    }
}

/// A git repository at `at` whose `origin` is on GitHub.
fn git_repo(at: &Path) {
    fs::create_dir_all(at.join(".git")).unwrap();
    fs::write(
        at.join(".git/config"),
        "[remote \"origin\"]\n\turl = https://github.com/acme/app.git\n",
    )
    .unwrap();
}

/// A worktree of `main` at `wt`, linked as git links one.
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

/// A Claude Code transcript path in `profile`.
fn transcript(profile: &Path, id: &str) -> PathBuf {
    profile.join(format!("projects/-work/{id}.jsonl"))
}

fn line_of<'a>(line: &'a Value, keys: &[&str]) -> Vec<&'a Value> {
    keys.iter().map(|k| &line[*k]).collect()
}

#[test]
fn a_codex_hook_in_a_worktree_outside_the_workspace_gets_its_repositorys_block() {
    let hippo = Hippo::init();
    let main = hippo.workspace.join("app");
    git_repo(&main);
    let (_keep, outside) = tmp();
    let wt = outside.join("app-feature");
    git_worktree(&wt, &main, "app-feature");
    let out = hippo.hook(
        &["session-start", "--agent", "codex"],
        &start("w1", &wt),
        &[],
    );
    let v: Value = serde_json::from_str(out.trim()).unwrap();
    let text = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(text.starts_with(BLOCK), "{text}");
    assert_eq!(hippo.session("codex-w1")["tool"], "codex");
    let line = hippo.last();
    assert_eq!(
        line_of(&line, &["agent", "session", "event", "outcome", "profile"]),
        ["codex", "codex-w1", "start", "delivered", "codex"]
    );
    assert_eq!(line["scope"]["kind"], "repository");
    assert_eq!(line["source"], "startup");
}

#[test]
fn the_opencode_and_dsh_starts_are_read_only_and_answer_a_retry() {
    let hippo = Hippo::init();
    hippo.machine_rule();
    let sub = hippo.workspace.join("app/src");
    fs::create_dir_all(&sub).unwrap();
    let (_keep, elsewhere) = tmp();
    for agent in ["opencode", "dsh"] {
        let input = serde_json::json!({"session_id": format!("ses_{agent}1"), "cwd": sub});
        let out = hippo.hook(&["session-start", "--agent", agent], &input, &[]);
        assert!(out.starts_with(BLOCK), "{out}");
        assert!(out.contains(PNPM), "{out}");
        assert!(!out.contains("session:"), "{out}");
        assert_eq!(hippo.records(), 0);
        let line = hippo.last();
        let id = hippo_core::adapters::session_id(agent, &format!("ses_{agent}1")).unwrap();
        assert_eq!(
            line_of(&line, &["agent", "session", "event", "outcome"]),
            [agent, id.as_str(), "start", "delivered"]
        );
        assert_eq!(line["source"], Value::Null);
        // The plugin asking again within seconds (a cancelled call sent
        // again, a quick restart) still gets the block: no claim.
        let before = hippo.lines().len();
        let again = hippo.hook(&["session-start", "--agent", agent], &input, &[]);
        assert_eq!(again, out);
        assert_eq!(hippo.lines().len(), before + 1);
        let line = hippo.last();
        assert_eq!(
            line_of(&line, &["session", "outcome"]),
            [id.as_str(), "delivered"]
        );
        let claims = fs::read_dir(hippo.home.path().join("hook-state/claims"))
            .map(|d| d.flatten().map(|e| e.file_name()).collect::<Vec<_>>())
            .unwrap_or_default();
        assert!(claims.is_empty(), "{claims:?}");
        // Outside the workspace: person rules.
        let input = serde_json::json!({"session_id": format!("ses_{agent}2"), "cwd": elsewhere});
        let out = hippo.hook(&["session-start", "--agent", agent], &input, &[]);
        assert!(
            out.contains(PNPM) && !out.contains("Read the protocol"),
            "{out}"
        );
        let line = hippo.last();
        assert_eq!(
            line_of(&line, &["event", "outcome"]),
            ["start", "delivered"]
        );
        assert_eq!(line["scope"]["kind"], "person");
        // Only their start goes through the hook.
        let before = hippo.lines().len();
        assert_eq!(hippo.hook(&["prompt", "--agent", agent], &input, &[]), "");
        assert_eq!(
            hippo.hook(&["session-end", "--agent", agent], &input, &[]),
            ""
        );
        assert_eq!(hippo.lines().len(), before);
    }
}

#[test]
fn a_start_with_no_session_id_prints_the_block_and_records_nothing() {
    let hippo = Hippo::init();
    let input = serde_json::json!({"hook_event_name": "SessionStart", "source": "startup"});
    for _ in 0..2 {
        let out = hippo.hook(&["session-start"], &input, &[]);
        assert!(out.starts_with(BLOCK), "{out}");
        assert!(!out.contains("session:"), "{out}");
        let line = hippo.last();
        assert_eq!(
            line_of(&line, &["id_source", "outcome"]),
            ["generated", "delivered"]
        );
    }
    assert_eq!(hippo.records(), 0);
    let claims = hippo.home.path().join("hook-state/claims");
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
    let hippo = Hippo::init();
    hippo.machine_rule();
    let (_keep, elsewhere) = tmp();
    let out = hippo.hook(&["session-start"], &start("x1", &elsewhere), &[]);
    assert!(
        out.contains(PNPM) && !out.contains("Read the protocol"),
        "{out}"
    );
    assert_eq!(hippo.records(), 0);
    let line = hippo.last();
    assert_eq!(
        line_of(&line, &["event", "outcome"]),
        ["start", "delivered"]
    );
    assert_eq!(line["scope"]["kind"], "person");
    // A repository outside the workspace is not served either.
    let repo = elsewhere.join("tool");
    git_repo(&repo);
    let out = hippo.hook(&["session-start"], &start("x2", &repo), &[]);
    assert!(
        out.contains(PNPM) && !out.contains("Read the protocol"),
        "{out}"
    );
    assert_eq!(hippo.last()["scope"]["kind"], "repository");
    // A prompt and an end there cost a resolve and a line, and no claim.
    let prompt = serde_json::json!({"session_id": "x1", "cwd": elsewhere, "prompt": "hello"});
    assert_eq!(hippo.hook(&["prompt"], &prompt, &[]), "");
    let line = hippo.last();
    assert_eq!(line_of(&line, &["event", "outcome"]), ["prompt", "empty"]);
    assert!(hippo.claims("x1").iter().all(|c| !c.contains(".prompt-")));
    assert_eq!(hippo.hook(&["session-end"], &prompt, &[]), "");
    let line = hippo.last();
    assert_eq!(
        line_of(&line, &["event", "outcome"]),
        ["session-end", "empty"]
    );
}

#[test]
fn each_start_of_a_session_gets_its_block_and_two_copies_of_one_start_give_one() {
    let hippo = Hippo::init();
    let ws = hippo.workspace.clone();
    let with =
        |id: &str, source: &str| serde_json::json!({"session_id": id, "cwd": ws, "source": source});
    assert!(hippo
        .hook(&["session-start"], &with("s1", "startup"), &[])
        .starts_with(BLOCK));
    // A resume within seconds of the startup is a start of its own.
    assert!(hippo
        .hook(&["session-start"], &with("s1", "resume"), &[])
        .starts_with(BLOCK));
    assert!(hippo
        .hook(&["session-start"], &with("s1", "compact"), &[])
        .starts_with(BLOCK));
    // The same compact answered twice within seconds: once.
    assert_eq!(
        hippo.hook(&["session-start"], &with("s1", "compact"), &[]),
        ""
    );
    assert_eq!(hippo.last()["why"], "claimed");
    // A later compact, past the window, gets the block again: the claim
    // holds the time it was taken.
    let claim = hippo.home.path().join("hook-state/claims/s1.start-compact");
    fs::write(&claim, "1000").unwrap();
    assert!(hippo
        .hook(&["session-start"], &with("s1", "compact"), &[])
        .starts_with(BLOCK));
    // Two copies racing on one start, and on a later compact: one block each.
    for source in ["startup", "compact"] {
        let input = with("s2", source).to_string();
        let children: Vec<_> = (0..2)
            .map(|_| hippo.spawn(&["hook", "session-start"], Some(&input), &[]))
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
    let hippo = Hippo::init();
    hippo.machine_rule();
    let home = hippo.user_home.path();
    let (_keep, elsewhere) = tmp();
    // The default profile runs the full hook.
    fs::create_dir_all(home.join(".claude")).unwrap();
    fs::write(home.join(".claude/settings.json"), FULL_HOOK).unwrap();
    let out = hippo.hook(
        &["session-start", "--rules-only"],
        &start("ro1", &elsewhere),
        &[],
    );
    assert_eq!(out, "");
    let line = hippo.last();
    assert_eq!(
        line_of(&line, &["event", "outcome", "why", "profile"]),
        ["rules-only", "skipped", "hooked-elsewhere", "default"]
    );
    assert!(
        hippo.claims("ro1").is_empty(),
        "a stand-down takes no claim"
    );
    // Another profile, without it: the rules.
    let client = home.join(".claude-client");
    fs::create_dir_all(&client).unwrap();
    fs::write(client.join("settings.json"), "{}").unwrap();
    let mut input = start("ro2", &elsewhere);
    input["transcript_path"] = Value::from(transcript(&client, "ro2").display().to_string());
    let out = hippo.hook(&["session-start", "--rules-only"], &input, &[]);
    assert!(out.contains(PNPM), "{out}");
    assert_eq!(hippo.last()["profile"], "client");
    // A profile that enables hippo's plugin: the plugin gives the block.
    let plugged = home.join(".claude-pl");
    fs::create_dir_all(&plugged).unwrap();
    fs::write(
        plugged.join("settings.json"),
        r#"{"enabledPlugins": {"hippo@hippo": true}}"#,
    )
    .unwrap();
    let mut input = start("ro3", &hippo.workspace);
    input["transcript_path"] = Value::from(transcript(&plugged, "ro3").display().to_string());
    assert_eq!(
        hippo.hook(&["session-start", "--rules-only"], &input, &[]),
        ""
    );
    assert_eq!(hippo.last()["why"], "hooked-elsewhere");
    let out = hippo.hook(&["session-start", "--plugin"], &input, &[]);
    assert!(out.starts_with(BLOCK), "{out}");
    let line = hippo.last();
    assert_eq!(
        line_of(&line, &["agent", "event", "outcome", "profile"]),
        ["claude-code", "start", "delivered", "pl"]
    );
    // A project settings file on the way up holds the full hook.
    let (_keep2, project) = tmp();
    fs::create_dir_all(project.join(".claude")).unwrap();
    fs::write(project.join(".claude/settings.local.json"), FULL_HOOK).unwrap();
    let mut input = start("ro4", &project);
    input["transcript_path"] = Value::from(transcript(&client, "ro4").display().to_string());
    assert_eq!(
        hippo.hook(&["session-start", "--rules-only"], &input, &[]),
        ""
    );
    assert_eq!(hippo.last()["why"], "hooked-elsewhere");
}

#[test]
fn the_stand_down_walk_stays_in_the_checkout_and_below_home() {
    let hippo = Hippo::init();
    hippo.machine_rule();
    let home = hippo.user_home.path();
    fs::create_dir_all(home.join(".claude")).unwrap();
    fs::write(home.join(".claude/settings.json"), FULL_HOOK).unwrap();
    let client = home.join(".claude-client");
    fs::create_dir_all(&client).unwrap();
    fs::write(
        client.join("settings.json"),
        r#"{"enabledPlugins": {"hippo@hippo": true}}"#,
    )
    .unwrap();
    // A T3-style worktree outside the workspace, of a repository it serves.
    let main = hippo.workspace.join("app");
    git_repo(&main);
    let (_keep, outside) = tmp();
    let wt = outside.join("t3-wt");
    git_worktree(&wt, &main, "t3-wt");
    let mut input = start("t1", &wt);
    input["transcript_path"] = Value::from(transcript(&client, "t1").display().to_string());
    let out = hippo.hook(&["session-start", "--plugin"], &input, &[]);
    assert!(out.starts_with(BLOCK), "{out}");
    assert_eq!(hippo.last()["scope"]["kind"], "repository");
    // A session in $HOME: ~/.claude/settings.json is a profile's file, not
    // a project's.
    let mut input = start("t2", home);
    input["transcript_path"] = Value::from(transcript(&client, "t2").display().to_string());
    let out = hippo.hook(&["session-start", "--plugin"], &input, &[]);
    assert!(out.contains(PNPM), "{out}");
    let line = hippo.last();
    assert_eq!(
        line_of(&line, &["event", "outcome"]),
        ["rules-only", "delivered"]
    );
}

#[test]
fn a_plugin_start_stands_down_for_a_project_copy_and_logs_where_it_served() {
    let hippo = Hippo::init();
    hippo.machine_rule();
    let repo = hippo.workspace.join("app");
    git_repo(&repo);
    let src = repo.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(repo.join(".claude")).unwrap();
    fs::write(repo.join(".claude/settings.json"), FULL_HOOK).unwrap();
    assert_eq!(
        hippo.hook(&["session-start", "--plugin"], &start("pc1", &src), &[]),
        ""
    );
    assert_eq!(hippo.last()["why"], "hooked-elsewhere");
    let out = hippo.hook(
        &["session-start", "--plugin"],
        &start("pc2", &hippo.workspace),
        &[],
    );
    assert!(out.starts_with(BLOCK), "{out}");
    let line = hippo.last();
    assert_eq!(
        line_of(&line, &["agent", "event", "profile"]),
        ["claude-code", "start", "default"]
    );
    let (_keep, elsewhere) = tmp();
    let out = hippo.hook(
        &["session-start", "--plugin"],
        &start("pc3", &elsewhere),
        &[],
    );
    assert!(out.contains(PNPM), "{out}");
    assert_eq!(hippo.last()["event"], "rules-only");
}

#[cfg(unix)]
#[test]
fn a_served_folder_whose_git_is_a_fifo_still_gets_its_first_prompt() {
    let hippo = Hippo::init();
    fs::write(
        hippo.workspace.join("notes/Retry policy.md"),
        "# Retry policy\n\nRetries back off.\n",
    )
    .unwrap();
    let app = hippo.workspace.join("fifo-app");
    fs::create_dir_all(&app).unwrap();
    let made = Command::new("mkfifo")
        .arg(app.join(".git"))
        .status()
        .unwrap();
    assert!(made.success());
    assert!(hippo
        .hook(&["session-start"], &start("ff1", &app), &[])
        .starts_with(BLOCK));
    let prompt = serde_json::json!({"session_id": "ff1", "cwd": app, "prompt": "the retry policy"});
    let begun = std::time::Instant::now();
    let out = hippo.hook(&["prompt"], &prompt, &[]);
    assert!(begun.elapsed() < std::time::Duration::from_secs(10));
    assert!(out.contains("Retry policy"), "{out}");
    let line = hippo.last();
    assert_eq!(
        line_of(&line, &["event", "outcome"]),
        ["prompt", "delivered"]
    );
    assert_eq!(line["scope"]["kind"], "workspace");
    // The same prompt from a second copy of the hook: once.
    assert_eq!(hippo.hook(&["prompt"], &prompt, &[]), "");
    assert_eq!(hippo.last()["why"], "claimed");
}

#[test]
fn a_cursor_call_through_claude_codes_hooks_is_left_to_cursor() {
    let hippo = Hippo::init();
    let mut input = start("cv1", &hippo.workspace);
    input["cursor_version"] = Value::from("1.7.0");
    assert_eq!(hippo.hook(&["session-start"], &input, &[]), "");
    let line = hippo.last();
    assert_eq!(
        line_of(&line, &["agent", "session", "outcome", "why"]),
        ["cursor", "cursor-cv1", "skipped", "hooked-elsewhere"]
    );
    assert_eq!(hippo.records(), 0);
}

#[test]
fn an_excluded_transcript_folder_stops_the_hook_before_it_claims() {
    let hippo = Hippo::init();
    let home = hippo.user_home.path();
    let off = home.join(".claude-off");
    let one_project = home.join(".claude/projects/-work");
    hippo.config_line(&format!(
        "exclude_roots = [{}, {}, \"~/.dsh/sessions\", {}]",
        Value::from(off.display().to_string()),
        Value::from(home.join(".codex/sessions").display().to_string()),
        Value::from(one_project.display().to_string()),
    ));
    let ws = hippo.workspace.clone();
    let mut input = start("e1", &ws);
    input["transcript_path"] = Value::from(transcript(&off, "e1").display().to_string());
    assert_eq!(hippo.hook(&["session-start"], &input, &[]), "");
    assert_eq!(hippo.last()["why"], "excluded");
    assert_eq!(hippo.records(), 0);
    assert!(hippo.claims("e1").is_empty());
    assert_eq!(
        hippo.hook(
            &["session-start", "--agent", "codex"],
            &start("e2", &ws),
            &[]
        ),
        ""
    );
    assert_eq!(
        line_of(&hippo.last(), &["agent", "why"]),
        ["codex", "excluded"]
    );
    assert_eq!(
        hippo.hook(&["session-start", "--agent", "dsh"], &start("e3", &ws), &[]),
        ""
    );
    assert_eq!(
        line_of(&hippo.last(), &["agent", "why"]),
        ["dsh", "excluded"]
    );
    // An entry for one project inside a profile's projects excludes nothing.
    let mut input = start("e4", &ws);
    input["transcript_path"] = Value::from(
        transcript(&home.join(".claude"), "e4")
            .display()
            .to_string(),
    );
    assert!(hippo
        .hook(&["session-start"], &input, &[])
        .starts_with(BLOCK));
    assert_eq!(hippo.last()["outcome"], "delivered");
}

#[test]
fn a_hook_never_writes_to_stderr_even_with_debug_logging() {
    let hippo = Hippo::init();
    let ws = hippo.workspace.clone();
    let codex = |args: &[&str], input: &Value| {
        let mut all = vec!["hook"];
        all.extend_from_slice(args);
        all.extend_from_slice(&["--agent", "codex"]);
        hippo.run_env(&all, Some(&input.to_string()), &[("RUST_LOG", "debug")])
    };
    let out = codex(&["session-start"], &start("dbg1", &ws));
    assert!(out.status.success());
    assert_eq!(stderr(&out), "");
    // A rollout whose response_item has no timestamp makes the adapter warn.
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
    assert!(hippo.session("codex-dbg1")["ended"].is_string());
}

#[test]
fn a_model_run_a_newer_home_and_no_home_leave_the_session_alone() {
    let hippo = Hippo::init();
    let ws = hippo.workspace.clone();
    let before = hippo.lines().len();
    let out = hippo.hook(
        &["session-start"],
        &start("m1", &ws),
        &[("HIPPO_RUNNER", "1")],
    );
    assert_eq!(out, "");
    assert_eq!(hippo.lines().len(), before, "a model run logs nothing");
    fs::write(
        hippo.home.path().join("format.json"),
        r#"{"format": 99, "engine": "9.0.0"}"#,
    )
    .unwrap();
    assert_eq!(hippo.hook(&["session-start"], &start("m2", &ws), &[]), "");
    assert_eq!(hippo.last()["outcome"], "engine-too-old");
    assert_eq!(hippo.records(), 0);
    // No config at all: nothing printed, and no home made.
    let (_keep, nowhere) = tmp();
    let home = nowhere.join("hippo-home");
    let out = Command::new(env!("CARGO_BIN_EXE_hippo"))
        .args(["hook", "session-start"])
        .env("HIPPO_HOME", &home)
        .env("HOME", hippo.user_home.path())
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
    let hippo = Hippo::init();
    let ws = hippo.workspace.clone();
    let config = hippo.home.path().join("config.toml");
    let good = fs::read_to_string(&config).unwrap();
    fs::write(&config, "workspace = [not toml").unwrap();
    assert_eq!(hippo.hook(&["session-start"], &start("b1", &ws), &[]), "");
    assert_eq!(
        line_of(&hippo.last(), &["outcome", "why"]),
        ["error", "config"]
    );
    fs::write(&config, good).unwrap();
    // hook-state can't be written, logs/ can.
    let state = hippo.home.path().join("hook-state");
    fs::create_dir_all(&state).unwrap();
    fs::set_permissions(&state, fs::Permissions::from_mode(0o500)).unwrap();
    let out = hippo.hook(&["session-start"], &start("b2", &ws), &[]);
    fs::set_permissions(&state, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(out, "");
    assert_eq!(
        line_of(&hippo.last(), &["outcome", "why"]),
        ["error", "home"]
    );
    // A home that can't be read at all: nothing anywhere.
    fs::set_permissions(hippo.home.path(), fs::Permissions::from_mode(0o000)).unwrap();
    let out = hippo.run(
        &["hook", "session-start"],
        Some(&start("b3", &ws).to_string()),
    );
    fs::set_permissions(hippo.home.path(), fs::Permissions::from_mode(0o700)).unwrap();
    assert!(out.status.success());
    assert_eq!((stdout(&out), stderr(&out)), (String::new(), String::new()));
}

#[cfg(unix)]
#[test]
fn a_missing_workspace_folder_is_no_workspace_and_a_symlinked_one_still_serves() {
    let hippo = Hippo::init();
    hippo.machine_rule();
    let config = hippo.home.path().join("config.toml");
    let text = fs::read_to_string(&config).unwrap();
    let ws = hippo.workspace.display().to_string();
    let (_keep, other) = tmp();
    // A symlink to the workspace, as the configured path.
    let link = other.join("ws-link");
    std::os::unix::fs::symlink(&hippo.workspace, &link).unwrap();
    fs::write(&config, text.replace(&ws, &link.display().to_string())).unwrap();
    let out = hippo.hook(&["session-start"], &start("l1", &hippo.workspace), &[]);
    assert!(out.starts_with(BLOCK), "{out}");
    assert_eq!(hippo.last()["scope"]["kind"], "workspace");
    // A configured folder that is gone: person rules, not an error.
    let gone = other.join("gone");
    fs::write(&config, text.replace(&ws, &gone.display().to_string())).unwrap();
    let out = hippo.hook(&["session-start"], &start("l2", &other), &[]);
    assert!(out.contains(PNPM), "{out}");
    assert_eq!(
        line_of(&hippo.last(), &["outcome", "event"]),
        ["delivered", "start"]
    );
}

/// `hippo chip <args>` with `HIPPO_HOME` at `home`, which needs no setup:
/// its stdout, after checking it exits 0.
fn chip(home: &Path, args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_hippo"))
        .arg("chip")
        .args(args)
        .env("HIPPO_HOME", home)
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
        "hippo: chips are off; create {} to turn them on.\n",
        home.path().join("chips").display()
    );
    assert_eq!(chip(home.path(), &["list"]), off);
    assert_eq!(chip(home.path(), &["list", "--json"]), "[]\n");
    assert_eq!(chip(home.path(), &["show", "craft"]), off);

    fs::create_dir(home.path().join("chips")).unwrap();
    assert_eq!(chip(home.path(), &["list"]), "");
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
        "hippo chip: craft\n\n# UI work\n\nNo slop.\n"
    );
    assert_eq!(
        chip(home.path(), &["show", "crafts"]),
        "hippo: no chip named crafts. Chips: craft (hippo chip list).\n"
    );
    assert_eq!(
        chip(home.path(), &["show", "../craft"]),
        "hippo: no chip by that name. Chips: craft (hippo chip list).\n"
    );
    assert_eq!(
        chip(home.path(), &["show", "big"]),
        "hippo: chip big is 11 204 bytes, over the 9 000-byte cap; not loaded. Shorten $HIPPO_HOME/chips/big.md.\n"
    );
    assert_eq!(
        chip(home.path(), &["show", "empty"]),
        "hippo: chip empty is empty; not loaded. Write the chip into $HIPPO_HOME/chips/empty.md.\n"
    );
}

/// `program args…` with nothing from the environment but a scratch `HOME`:
/// the exit code and the text it printed.
fn run_bare(program: &Path, home: &Path, args: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(program)
        .args(args)
        .env_clear()
        .env("HOME", home)
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (
        out.status.code(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

/// The command names a help text lists: the first word of each indented line
/// that starts with a lower-case letter, in its sections of commands.
fn listed_commands(help: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_options = false;
    for line in help.lines() {
        if line.is_empty() || !line.starts_with(' ') {
            in_options = line.starts_with("Options:") || line.starts_with("Arguments:");
            continue;
        }
        let Some(word) = line.split_whitespace().next() else {
            continue;
        };
        let indent = line.len() - line.trim_start().len();
        if !in_options && indent == 2 && word.starts_with(|c: char| c.is_ascii_lowercase()) {
            out.push(word.to_owned());
        }
    }
    out
}

/// R3: a `cyber` link to the binary gives every subcommand's `--help` the
/// same exit and output, but for the name it prints in its usage line.
#[test]
fn every_help_through_a_cyber_link_matches_hippos_but_for_the_name() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    let hippo = PathBuf::from(env!("CARGO_BIN_EXE_hippo"));
    let cyber = home.join("cyber");
    std::os::unix::fs::symlink(&hippo, &cyber).unwrap();

    let mut checked = 0;
    let mut queue: Vec<Vec<String>> = vec![Vec::new()];
    while let Some(path) = queue.pop() {
        let mut args: Vec<&str> = path.iter().map(String::as_str).collect();
        args.push("--help");
        let (code, said) = run_bare(&hippo, &home, &args);
        let (cyber_code, cyber_said) = run_bare(&cyber, &home, &args);
        assert_eq!(code, cyber_code, "{args:?}");
        assert_eq!(
            said,
            cyber_said.replace("cyber", "hippo"),
            "{args:?}: output differs by more than the name"
        );
        assert!(
            path.is_empty() || cyber_said.contains("Usage: cyber ") || code != Some(0),
            "{args:?}: {cyber_said}"
        );
        checked += 1;
        if code == Some(0) && (path.is_empty() || said.contains("Commands:")) {
            for name in listed_commands(&said) {
                let mut next = path.clone();
                next.push(name);
                queue.push(next);
            }
        }
    }
    // The top level lists dozens of commands, and the nested ones run too.
    assert!(checked > 40, "only {checked} help texts were compared");
    let (code, usage) = run_bare(&cyber, &home, &["--help"]);
    assert_eq!(code, Some(0));
    assert!(usage.contains("Usage: cyber [COMMAND]"), "{usage}");
}
