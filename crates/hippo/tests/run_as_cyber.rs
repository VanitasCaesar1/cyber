//! The binary run as `cyber` (`docs/designs/rename.md`, Text; R6). What a
//! person reads says the name it was run under; what an agent reads says
//! `hippo` whatever the name, because People's allow rules and Codex's
//! prefix rules name `hippo`.
//!
//! A symlink named `cyber` to the built binary stands for the Homebrew and
//! release link. Every home is a scratch folder (`HOME`, `CYBER_HOME`): the
//! real `~/.hippo`, `~/.cyber` and agent folders are never read.
#![allow(clippy::disallowed_methods)] // tests build temporary homes

use std::fs;
use std::io::Write as _;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use hippo_core::names::say_as;
use serde_json::{json, Value};

const HIPPO: &str = env!("CARGO_BIN_EXE_hippo");

struct World {
    _dir: tempfile::TempDir,
    user: PathBuf,
    home: PathBuf,
    ws: PathBuf,
    cyber: PathBuf,
}

impl World {
    /// A user's home, a home named by `CYBER_HOME`, a workspace set up by
    /// `cyber init`, and a chip.
    fn new() -> World {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let root = dir.path().canonicalize().unwrap();
        let user = root.join("u");
        let ws = user.join("ws");
        fs::create_dir_all(ws.join("notes")).unwrap();
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::write(
            ws.join("notes/START HERE.md"),
            "# Start here\n\nRead the protocol first.\n",
        )
        .unwrap();
        let cyber = root.join("bin/cyber");
        symlink(HIPPO, &cyber).unwrap();
        let w = World {
            home: root.join("cyber-home"),
            user,
            ws,
            cyber,
            _dir: dir,
        };
        let ws = w.ws.display().to_string();
        let out = w.run(
            &w.cyber,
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
        );
        assert!(out.status.success(), "{}", text(&out.stderr));
        fs::create_dir_all(w.home.join("chips")).unwrap();
        fs::write(
            w.home.join("chips/craft.md"),
            "# Craft\n\nRun the linter before every commit.\n",
        )
        .unwrap();
        w
    }

    /// `program args` with `stdin`, in a scratch environment.
    fn run(&self, program: &std::path::Path, args: &[&str], stdin: &str) -> Output {
        let mut child = Command::new(program)
            .env_clear()
            .env("HOME", &self.user)
            .env("CYBER_HOME", &self.home)
            .env("PATH", "/usr/bin:/bin")
            .env("TZ", "UTC")
            .args(args)
            .current_dir(&self.ws)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = child.stdin.take().unwrap();
        input.write_all(stdin.as_bytes()).unwrap();
        drop(input);
        child.wait_with_output().unwrap()
    }

    fn cyber(&self, args: &[&str]) -> Output {
        self.run(&self.cyber, args, "")
    }

    fn hippo(&self, args: &[&str]) -> Output {
        self.run(std::path::Path::new(HIPPO), args, "")
    }

    /// A Claude Code hook run as `cyber`, with the workspace as its `cwd`.
    fn hook_as_cyber(&self, hook: &str, mut input: Value) -> String {
        input["cwd"] = self.ws.display().to_string().into();
        let out = self.run(&self.cyber, &["hook", hook], &input.to_string());
        assert!(out.status.success(), "{}", text(&out.stderr));
        text(&out.stdout)
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Nothing in `out` still names the program `hippo` where a person would
/// copy it: renaming it again changes nothing.
fn says_only_cyber(out: &str) {
    assert_eq!(say_as("cyber", out), out, "a `hippo` is left in:\n{out}");
}

// ---------------------------------------------------------------------------
// What an agent reads says hippo

#[test]
fn a_start_block_says_hippo_run_as_cyber() {
    let w = World::new();
    let out = w.cyber(&["brief", "--task", "make the screen"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let block = text(&out.stdout);
    assert!(block.starts_with("# hippo brief · "), "{block}");
    assert!(!block.contains("cyber"), "{block}");

    // The session-start hook's block names no program, and invents none.
    let hook = w.hook_as_cyber(
        "session-start",
        json!({"session_id": "s1", "hook_event_name": "SessionStart", "source": "startup"}),
    );
    assert!(hook.contains("Read the protocol first."), "{hook}");
    assert!(!hook.contains("cyber"), "{hook}");
}

#[test]
fn a_chip_line_says_hippo_run_as_cyber() {
    let w = World::new();
    w.hook_as_cyber(
        "session-start",
        json!({"session_id": "s1", "hook_event_name": "SessionStart", "source": "startup"}),
    );
    let out = w.hook_as_cyber(
        "prompt",
        json!({"session_id": "s1", "hook_event_name": "UserPromptSubmit",
               "prompt": "chip: craft\nmake the screen"}),
    );
    let v: Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}"));
    let context = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(context.starts_with("hippo chip: craft\n\n"), "{context}");
    assert!(!context.contains("cyber"), "{context}");
}

#[test]
fn a_guard_refusal_says_hippo_run_as_cyber() {
    let w = World::new();
    let payload = json!({"session_id": "s1", "transcript_path": "/t", "cwd": w.ws,
        "permission_mode": "default", "hook_event_name": "PreToolUse",
        "tool_name": "Bash", "tool_input": {"command": "hippo guard accept"}});
    let out = w.run(
        &w.cyber,
        &["guard", "check", "--agent", "claude-code"],
        &payload.to_string(),
    );
    assert!(out.status.success(), "{}", text(&out.stderr));
    let v: Value = serde_json::from_str(text(&out.stdout).trim()).unwrap();
    assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny");
    let why = v["hookSpecificOutput"]["permissionDecisionReason"]
        .as_str()
        .unwrap();
    assert!(
        why.starts_with("hippo guard blocked this") && why.contains("(hippo guard accept)"),
        "{why}"
    );
    assert!(!why.contains("cyber"), "{why}");
}

#[test]
fn what_an_agent_runs_for_a_search_says_hippo_in_its_errors() {
    // No index yet: the search tells the agent how to go on, in the command
    // its allow rule names.
    let w = World::new();
    let out = w.cyber(&["ask", "--sources-only", "the linter"]);
    assert!(!out.status.success());
    let err = text(&out.stderr);
    assert!(err.contains("run hippo ingest"), "{err}");
    assert!(!err.contains("cyber"), "{err}");
}

// ---------------------------------------------------------------------------
// What a person reads says the name it was run as

#[test]
fn doctor_says_cyber_run_as_cyber_and_hippo_run_as_hippo() {
    let w = World::new();
    let out = w.cyber(&["doctor"]);
    let rows = text(&out.stdout);
    assert!(rows.contains("run cyber ingest"), "{rows}");
    // Only macOS has a schedule row (launchd); elsewhere doctor can't see one.
    if cfg!(target_os = "macos") {
        assert!(rows.contains("cyber schedule install"), "{rows}");
    }
    assert!(rows.contains("cyber guard install"), "{rows}");
    says_only_cyber(&rows);

    let out = w.hippo(&["doctor"]);
    let rows = text(&out.stdout);
    assert!(rows.contains("run hippo ingest"), "{rows}");
    if cfg!(target_os = "macos") {
        assert!(rows.contains("hippo schedule install"), "{rows}");
    }
    assert!(!rows.contains("run cyber"), "{rows}");
}

#[test]
fn help_hooks_and_errors_say_the_name_run_as() {
    let w = World::new();
    let help = text(&w.cyber(&["--help"]).stdout);
    assert!(help.contains("Usage: cyber"), "{help}");
    assert!(help.contains("Set cyber up"), "{help}");
    says_only_cyber(&help);
    let version = text(&w.cyber(&["--version"]).stdout);
    assert!(version.starts_with("cyber "), "{version}");

    let status = w.cyber(&["hooks", "status"]);
    says_only_cyber(&text(&status.stdout));
    let install = w.cyber(&["hooks", "install", "--agent", "claude-code"]);
    says_only_cyber(&text(&install.stdout));

    // A reader's error names the name too, and its data is not touched.
    let out = w.cyber(&["incidents"]);
    let err = text(&out.stderr);
    assert!(err.contains("run cyber ingest"), "{err}");

    let help = text(&w.hippo(&["--help"]).stdout);
    assert!(
        help.contains("Usage: hippo") && !help.contains("cyber"),
        "{help}"
    );
}
