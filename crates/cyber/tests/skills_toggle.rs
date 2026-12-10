//! `cyber skills set` and `cyber skills undo` refuse an agent and a missing
//! terminal before they read or show anything
//! (`docs/designs/skill-toggles.md`, "Who may write: the person only"). The
//! harness has no terminal, so every write here is a refusal; the `y` path
//! needs a terminal and is checked by hand in one, as `cyber accept`'s is.
//! Every file is in a temporary home: no real `~/.claude*`, `~/.cyber` or
//! settings file is read or written, and `claude` is a script written here.
#![allow(clippy::disallowed_methods)] // tests build temporary homes

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

const CYBER: &str = env!("CARGO_BIN_EXE_cyber");

/// Every variable `accept::AGENT_MARKERS` names.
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

const SETTINGS: &str = "{\n  \"model\": \"opus\"\n}\n";

struct World {
    dir: tempfile::TempDir,
    home: PathBuf,
    user: PathBuf,
}

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let base = dir.path().canonicalize().unwrap();
        let user = base.join("user");
        let home = base.join("cyber");
        fs::create_dir_all(&home).unwrap();
        let skill = user.join(".claude/skills/design");
        fs::create_dir_all(&skill).unwrap();
        fs::write(skill.join("SKILL.md"), "---\ndescription: A skill\n---\n").unwrap();
        fs::write(user.join(".claude/settings.json"), SETTINGS).unwrap();
        let claude = user.join(".local/bin/claude");
        fs::create_dir_all(claude.parent().unwrap()).unwrap();
        fs::write(&claude, "#!/bin/sh\necho \"2.1.340 (Claude Code)\"\n").unwrap();
        fs::set_permissions(&claude, fs::Permissions::from_mode(0o755)).unwrap();
        World { dir, home, user }
    }

    fn run(&self, args: &[&str], marker: Option<&str>) -> Output {
        let mut cmd = Command::new(CYBER);
        cmd.args(args)
            .env("CYBER_HOME", &self.home)
            .env("HOME", &self.user)
            .env_remove("CLAUDE_CONFIG_DIR")
            .stdin(Stdio::null());
        for m in MARKERS {
            cmd.env_remove(m);
        }
        if let Some(m) = marker {
            cmd.env(m, "1");
        }
        cmd.output().unwrap()
    }

    fn untouched(&self) {
        assert_eq!(
            fs::read_to_string(self.user.join(".claude/settings.json")).unwrap(),
            SETTINGS
        );
        assert!(!self.home.join("skills-undo").exists());
        assert!(!self.home.join("logs").exists());
        let names: Vec<_> = fs::read_dir(self.user.join(".claude"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert!(names.contains(&"settings.json".to_owned()), "{names:?}");
        assert!(
            names.iter().all(|n| !n.ends_with(".tmp")),
            "no temp file: {names:?}"
        );
        let _ = &self.dir;
    }
}

fn err(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn out(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

const COMMANDS: [&[&str]; 2] = [
    &["skills", "set", "design", "off", "--agent", "claude-code"],
    &["skills", "undo", "--agent", "claude-code"],
];

#[test]
fn both_commands_are_refused_under_each_agent_marker_and_write_nothing() {
    let w = World::new();
    for marker in MARKERS {
        for args in COMMANDS {
            let o = w.run(args, Some(marker));
            assert_eq!(o.status.code(), Some(1), "{marker} {args:?}");
            let e = err(&o);
            assert!(
                e.contains(&format!(
                    "cyber skills {} is for the person, not an agent",
                    args[1]
                )) && e.contains(&format!("{marker} is set")),
                "{marker} {args:?}: {e}"
            );
            // Refused before anything is shown.
            assert_eq!(out(&o), "", "{marker} {args:?}");
            w.untouched();
        }
    }
}

#[test]
fn both_commands_are_refused_without_a_terminal_and_name_the_reason() {
    let w = World::new();
    for args in COMMANDS {
        let o = w.run(args, None);
        assert_eq!(o.status.code(), Some(1), "{args:?}");
        let e = err(&o);
        assert!(
            e.contains("asks a question and needs a terminal on stdin and stdout"),
            "{e}"
        );
        assert_eq!(out(&o), "");
        w.untouched();
    }
}

#[test]
fn the_switch_is_refused_for_the_other_agents_and_unknown_profiles_and_writes_nothing() {
    let w = World::new();
    // The person check comes first; these run past it only with a terminal,
    // so a refusal here is the person check. The agent and profile rules are
    // in the core tests; here only that nothing is written.
    for agent in ["codex", "opencode", "nobody"] {
        let o = w.run(&["skills", "set", "design", "off", "--agent", agent], None);
        assert_eq!(o.status.code(), Some(1), "{agent}");
        assert_eq!(out(&o), "");
        w.untouched();
    }
    let o = w.run(
        &[
            "skills",
            "set",
            "design",
            "off",
            "--agent",
            "claude-code",
            "--profile",
            "nope",
        ],
        None,
    );
    assert_eq!(o.status.code(), Some(1));
    w.untouched();
    // A value other than on or off is a usage error, never written.
    for value in ["name-only", "user-invocable-only", "maybe"] {
        let o = w.run(
            &["skills", "set", "design", value, "--agent", "claude-code"],
            None,
        );
        assert_eq!(o.status.code(), Some(2), "{value}");
        w.untouched();
    }
}

#[test]
fn the_list_works_for_an_agent_and_reads_nothing_it_may_not() {
    let w = World::new();
    for marker in [None, Some("CLAUDECODE"), Some("CODEX_THREAD_ID")] {
        let o = w.run(&["skills"], marker);
        assert!(o.status.success(), "{marker:?}: {}", err(&o));
        let text = out(&o);
        assert!(
            text.contains("Claude Code 2.1.340 at ~/.local/bin/claude"),
            "{text}"
        );
        assert!(text.contains("design"), "{text}");
        let o = w.run(&["skills", "--json"], marker);
        assert!(o.status.success());
        let v: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
        assert_eq!(v["claude_code"]["check"], "ready");
        assert_eq!(v["claude_code"]["switch"], true);
        assert_eq!(v["profiles"][0]["profile"], "default");
        assert_eq!(v["profiles"][0]["skills"][0]["name"], "design");
        w.untouched();
    }
}

#[test]
fn the_list_says_read_only_when_claude_is_too_old_or_missing() {
    let w = World::new();
    let claude = w.user.join(".local/bin/claude");
    fs::write(&claude, "#!/bin/sh\necho \"2.1.128 (Claude Code)\"\n").unwrap();
    let o = w.run(&["skills", "--json"], None);
    let v: serde_json::Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(v["claude_code"]["check"], "too-old");
    assert_eq!(v["claude_code"]["switch"], false);
    let text = out(&w.run(&["skills"], None));
    assert!(text.contains("Skills are read-only"), "{text}");
    w.untouched();
}

#[test]
fn the_help_says_set_and_undo_are_for_the_person_and_ask() {
    let w = World::new();
    for args in [["skills", "set", "--help"], ["skills", "undo", "--help"]] {
        let h = out(&w.run(&args, None));
        assert!(
            h.contains("For you, at a terminal: it shows the change and asks"),
            "{h}"
        );
    }
}
