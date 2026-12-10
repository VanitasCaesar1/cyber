//! `cyber_view::delivery::load` on a fake `AgentDirs` gives the rows and
//! project copies `cyber hooks status --all --json` prints, for the same
//! scratch `HOME`: the view model and the CLI read hooks through the same
//! engine functions, and this keeps them from drifting.
//!
//! Design: docs/designs/coverage.md, item 24.
#![allow(clippy::disallowed_methods)] // tests build temporary homes

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use cyber_core::config::Config;
use cyber_core::hooks::{self, Agent, AgentDirs};
use cyber_view::delivery;
use serde_json::Value;
use time::OffsetDateTime;

const CYBER: &str = env!("CARGO_BIN_EXE_cyber");

fn cyber(home: &Path, args: &[&str]) -> String {
    let out = Command::new(CYBER)
        .env_clear()
        .env("HOME", home)
        .env("CYBER_HOME", home.join(".cyber"))
        .env("PATH", "/usr/bin:/bin")
        .env("TZ", "UTC")
        .args(args)
        .current_dir(home)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn load_equals_hooks_status_all_json() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let home = fs::canonicalize(dir.path()).unwrap().join("u");
    let cyber_home = home.join(".cyber");
    let ws = home.join("ws");
    for d in [
        home.join(".claude/projects"),
        home.join(".claude-work/projects"),
        home.join(".claude-backup"),
        home.join(".codex"),
        ws.clone(),
    ] {
        fs::create_dir_all(d).unwrap();
    }
    fs::create_dir_all(&cyber_home).unwrap();
    fs::write(
        cyber_home.join("config.toml"),
        format!("workspace = \"{}\"\n", ws.display()),
    )
    .unwrap();

    // Hooked profiles and Codex, the workspace's own copy and a shared one,
    // and one profile with the rules-only entry in place of the hook.
    cyber(&home, &["hooks", "install", "--all"]);
    cyber(
        &home,
        &["hooks", "install", "--workspace", &ws.to_string_lossy()],
    );
    let shared = ws.join(".claude/settings.json");
    fs::copy(ws.join(".claude/settings.local.json"), &shared).unwrap();
    // Profiles that appear after the install: one with the rules-only entry
    // and one with nothing.
    fs::create_dir_all(home.join(".claude-new/projects")).unwrap();
    let rules = home.join(".claude-rules");
    fs::create_dir_all(rules.join("projects")).unwrap();
    hooks::install_file(&rules.join("settings.json"), Agent::ClaudeCodeUser, CYBER).unwrap();

    let cli: Value =
        serde_json::from_str(&cyber(&home, &["hooks", "status", "--all", "--json"])).unwrap();

    let dirs = AgentDirs {
        user_home: Some(home.clone()),
        claude_config_dir: None,
        codex_home: Some(home.join(".codex")),
    };
    let cfg = Config::load_in(&cyber_home).unwrap();
    let cli_bin: PathBuf = fs::canonicalize(CYBER).unwrap();
    let d = delivery::load(
        &cyber_home,
        &dirs,
        &cfg,
        &cli_bin,
        OffsetDateTime::now_utc(),
    );

    // The rows, key for key: `on_at` is the record's, which a row of the
    // view leaves out, and `reader_dir` and the counts the view's (the
    // home has no rollup, so the report isn't read and no count is set).
    let mut want = cli["rows"].clone();
    for row in want.as_array_mut().unwrap() {
        row.as_object_mut().unwrap().remove("on_at");
    }
    let mut got = serde_json::to_value(&d.rows).unwrap();
    for row in got.as_array_mut().unwrap() {
        for key in ["reader_dir", "eligible", "missed", "last_covered"] {
            assert!(row.as_object_mut().unwrap().remove(key).is_some());
        }
    }
    assert_eq!(d.measured, None);
    assert_eq!(got, want);
    let states: Vec<&str> = want
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["state"].as_str().unwrap())
        .collect();
    for state in ["installed", "rules-only", "missing", "not-a-profile"] {
        assert!(states.contains(&state), "{state} in {states:?}");
    }

    let copies = serde_json::to_value(&d.copies).unwrap();
    assert_eq!(copies, cli["copies"]);
    assert!(!d.copies.is_empty());
    assert!(d.copies.iter().any(|c| c.removable));
    assert!(d.copies.iter().any(|c| c.file == shared));
}

/// `cyber brief --json` writes each reach's `rate` and `last_covered`, null
/// while there is no rollup to measure from, beside its `profiles`.
#[test]
fn brief_json_writes_rate_and_last_covered_as_null_without_a_rollup() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let home = fs::canonicalize(dir.path()).unwrap().join("u");
    let ws = home.join("ws");
    for d in [home.join(".claude/projects"), ws.join("brain")] {
        fs::create_dir_all(d).unwrap();
    }
    fs::write(ws.join("brain/index.md"), "# Notes\n").unwrap();
    cyber(
        &home,
        &[
            "init",
            "--workspace",
            &ws.to_string_lossy(),
            "--notes-dir",
            "brain",
            "--entry-note",
            "brain/index.md",
        ],
    );
    cyber(&home, &["hooks", "install", "--agent", "claude-code"]);

    let brief: Value =
        serde_json::from_str(&cyber(&home, &["brief", "--task", "a task", "--json"])).unwrap();
    let reaches = brief["reaches"].as_array().unwrap();
    assert_eq!(reaches.len(), 1, "{reaches:#?}");
    let claude = reaches[0].as_object().unwrap();
    assert_eq!(claude["profiles"], serde_json::json!(["default"]));
    assert_eq!(claude["rate"], Value::Null);
    assert_eq!(claude["last_covered"], Value::Null);
}
