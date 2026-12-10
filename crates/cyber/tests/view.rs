//! `cyber view …` as the night map reads it: on an empty workspace
//! everywhere, and on the synthetic demo home (`scripts/demo-home.sh`, macOS
//! only: it uses BSD `date`). `brief` and `fleet` are tested in `brief.rs`.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

/// A time zone where it is about noon now. The demo home stamps its
/// sessions minutes and hours before now, and cyber groups corrections by
/// local day: run where midnight is far from now, so the counts never
/// depend on the hour the test runs at.
fn midday_tz() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let off = 12 - (secs / 3600 % 24) as i64;
    match off {
        0 => "UTC".into(),
        // The Etc zones' sign is the other way round: Etc/GMT-5 is UTC+5.
        o if o > 0 => format!("Etc/GMT-{o}"),
        o => format!("Etc/GMT+{}", -o),
    }
}

/// Runs `cyber` as a person with `user_home` as their home would.
fn run(home: &Path, user_home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cyber"))
        .args(args)
        .env("TZ", midday_tz())
        .env("CYBER_HOME", home)
        .env("HOME", user_home)
        .env("CODEX_HOME", user_home.join(".codex"))
        .env("CLAUDE_CONFIG_DIR", user_home.join(".claude"))
        .env("XDG_CONFIG_HOME", user_home.join(".config"))
        .env("PATH", "/usr/bin:/bin")
        .env_remove("RUST_LOG")
        .output()
        .unwrap()
}

fn cyber(home: &Path, user_home: &Path, args: &[&str]) -> Value {
    let out = run(home, user_home, args);
    assert!(
        out.status.success(),
        "cyber {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "cyber {args:?} printed no JSON ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    })
}

#[test]
fn an_empty_workspace_says_no_pass_has_run() {
    let home = tempfile::tempdir().unwrap();
    let user = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let ws = fs::canonicalize(dir.path()).unwrap();
    fs::create_dir(ws.join("notes")).unwrap();
    fs::write(
        ws.join("notes/START HERE.md"),
        "# Start here\n\nRead [[Other]].\n",
    )
    .unwrap();
    fs::write(ws.join("notes/Other.md"), "# Other\n\nThe other note.\n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_cyber"))
        .args([
            "init",
            "--workspace",
            &ws.display().to_string(),
            "--notes-dir",
            "notes",
            "--entry-note",
            "notes/START HERE.md",
        ])
        .env("CYBER_HOME", home.path())
        .env("HOME", user.path())
        .env("PATH", "/usr/bin:/bin")
        .output()
        .unwrap();
    assert!(out.status.success());

    let m = cyber(home.path(), user.path(), &["view", "morning", "--json"]);
    assert_eq!(m["headline"], "cyber has not run a night pass yet");
    assert!(m["pass"].is_null());
    assert_eq!(m["figures"]["rules_waiting"], 0);

    let map = cyber(home.path(), user.path(), &["view", "map", "--json"]);
    assert_eq!(map["notes"].as_array().unwrap().len(), 2);
    assert_eq!(map["edges"].as_array().unwrap().len(), 1);
    assert_eq!(map["mid"]["cards"].as_array().unwrap().len(), 2);
    // No line at rest; each of the two notes has the one link as its own.
    let focus = map["mid"]["focus"].as_array().unwrap();
    assert_eq!(focus.len(), 2);
    assert!(focus.iter().all(|f| f[1].as_array().unwrap().len() == 1));

    let note = cyber(
        home.path(),
        user.path(),
        &["view", "note", "notes/Other.md", "--json"],
    );
    assert_eq!(note["title"], "Other");
    assert_eq!(note["links_in"][0][1], "Start here");

    let g = cyber(home.path(), user.path(), &["view", "guard", "--json"]);
    assert_eq!(g["headline"], "Nothing to look at");

    let c = cyber(home.path(), user.path(), &["view", "counts", "--json"]);
    assert_eq!(c["rules_waiting"], 0);
    assert_eq!(c["guard_important"], 0);
}

/// Builds the synthetic demo home (`scripts/demo-home.sh`) in a new folder
/// under the build's, with `user` as the person's home while it runs. Not
/// under /var/folders, whose sessions the lessons pass counts as a
/// program's.
#[cfg(target_os = "macos")]
fn build_demo(user: &Path) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let demo = fs::canonicalize(dir.path()).unwrap().join("demo");
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/demo-home.sh");
    let out = Command::new("sh")
        .arg(script)
        .arg(&demo)
        .env("CYBER_BIN", env!("CARGO_BIN_EXE_cyber"))
        .env("TZ", midday_tz())
        .env("HOME", user)
        .env("CODEX_HOME", user.join(".codex"))
        .env("CLAUDE_CONFIG_DIR", user.join(".claude"))
        .env("PATH", "/usr/bin:/bin")
        .env_remove("CYBER_HOME")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "demo-home.sh: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    (dir, demo)
}

#[cfg(target_os = "macos")]
#[test]
fn the_demo_home_fills_every_view() {
    let user = tempfile::tempdir().unwrap();
    let (_dir, demo) = build_demo(user.path());
    let home = demo.join("home");
    let v = |args: &[&str]| cyber(&home, user.path(), args);

    let m = v(&["view", "morning", "--json"]);
    let pass = &m["pass"];
    assert!(pass["started"].is_string(), "{pass}");
    assert!(pass["took"].is_string(), "{pass}");
    assert!(pass["sessions_read"].as_u64().unwrap() > 0);
    assert!(pass["notes_checked"].as_u64().unwrap() > 0);
    assert_eq!(m["figures"]["rules_waiting"], 4);
    let rejected = m["rejected"].as_array().unwrap();
    assert_eq!(rejected.len(), 2);
    assert!(rejected
        .iter()
        .any(|r| r["reason"].as_str().unwrap().contains("Keep 7 days")));
    let applied = m["applied"].as_array().unwrap();
    assert_eq!(applied.len(), 5);
    assert!(applied.iter().any(|a| a["reverted"] == true));
    assert!(applied
        .iter()
        .filter(|a| a["reverted"] == false)
        .all(|a| a["undo"][0] == "revert"));
    for r in m["rules"].as_array().unwrap() {
        assert!(!r["evidence"].as_array().unwrap().is_empty(), "{r}");
        assert!(r["note_label"].is_string(), "{r}");
    }

    let s = v(&["view", "strip", "--json"]);
    assert!(s["beats"].as_array().unwrap().len() > 96);
    assert!(s["night"].as_str().unwrap().starts_with("pass at "));

    let map = v(&["view", "map", "--json"]);
    let notes = map["notes"].as_array().unwrap();
    assert!(notes.len() >= 20);
    assert!(!map["edges"].as_array().unwrap().is_empty());
    assert_eq!(map["mid"]["cards"].as_array().unwrap().len(), notes.len());
    assert!(notes.iter().any(|n| n["flags"]["fixed"] == true));
    assert!(notes.iter().any(|n| n["flags"]["rejected"] == true));
    assert!(notes.iter().any(|n| n["flags"]["stale_days"].is_number()));

    let note = v(&["view", "note", "notes/Thumbnail pipeline.md", "--json"]);
    assert_eq!(note["receipts"].as_array().unwrap().len(), 1);
    assert!(!note["links_in"].as_array().unwrap().is_empty());

    let g = v(&["view", "guard", "--json"]);
    let kinds: Vec<&str> = g["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["kind"].as_str().unwrap())
        .collect();
    for k in ["remote-script", "credential-read", "fresh-clone-exec"] {
        assert!(kinds.contains(&k), "{kinds:?}");
    }
    assert_eq!(g["important"], 2);

    let c = v(&["view", "counts", "--json"]);
    assert_eq!(c["rules_waiting"], 4);
    assert_eq!(c["guard_important"], 2);
    assert!(c["indexed"].is_string());
}

/// Goal 8's parity test: `delivery::load` in this process reads what the
/// CLI's `doctor --coverage --json` and `hooks status --all --json` print,
/// on the demo home, so the view model and the CLI can't drift. The demo's
/// hook log opens the window three days ago and puts every other line a
/// minute before now, so the seconds between the two halves change no
/// count; `days`, the one field that depends on the local offset, is left
/// out.
#[cfg(target_os = "macos")]
#[test]
fn delivery_load_agrees_with_the_cli_on_the_demo_home() {
    use cyber_core::config::Config;
    use cyber_core::hooks::{self, Agent, AgentDirs};
    use cyber_view::delivery::{self, Rate};
    use time::OffsetDateTime;

    let user = tempfile::tempdir().unwrap();
    let (_dir, demo) = build_demo(user.path());
    let home = demo.join("home");
    let profiles = demo.join("profiles");
    let cli_bin = fs::canonicalize(env!("CARGO_BIN_EXE_cyber")).unwrap();
    // The workspace's own project copy and its shared one: an exact copy
    // an install removes, and one it keeps.
    let ws = demo.join("ws");
    let cli = cli_bin.to_string_lossy();
    for name in ["settings.local.json", "settings.json"] {
        let file = ws.join(".claude").join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        hooks::install_file(&file, Agent::ClaudeCode, &cli).unwrap();
    }

    let dirs = AgentDirs {
        user_home: Some(profiles.clone()),
        claude_config_dir: Some(profiles.join(".claude")),
        codex_home: Some(profiles.join(".codex")),
    };
    let cfg = Config::load_in(&home).unwrap();
    let now = OffsetDateTime::now_utc();
    let d = delivery::load(&home, &dirs, &cfg, &cli_bin, now);

    let cli_json = |args: &[&str], allowed: &[i32]| -> Value {
        let out = run(&home, &profiles, args);
        let code = out.status.code().unwrap();
        assert!(
            allowed.contains(&code),
            "cyber {args:?} exited {code}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    };
    // `doctor --coverage` exits 1 when the rate is under its target.
    let cov = cli_json(&["doctor", "--coverage", "--json", "--days", "14"], &[0, 1]);
    let status = cli_json(&["hooks", "status", "--all", "--json"], &[0]);

    // The rate: the counts are equal and there is something to count.
    let eligible = cov["eligible"].as_u64().unwrap() as usize;
    let covered = cov["covered"].as_u64().unwrap() as usize;
    assert!(eligible > 0, "{cov}");
    let measured = d.measured.as_ref().expect("the demo has a rollup");
    let want = if eligible >= cyber_core::coverage::MEASURED_FROM {
        Rate::Share { covered, eligible }
    } else {
        Rate::Measuring(eligible)
    };
    assert_eq!(measured.rate, want);

    // The rows, unfiltered, by agent and canonical folder.
    let key = |r: &Value| format!("{}\u{1}{}", r["agent"], r["dir"]);
    let mut got: Vec<Value> = serde_json::to_value(&d.rows)
        .unwrap()
        .as_array()
        .unwrap()
        .clone();
    let mut want_rows: Vec<Value> = cov["rows"].as_array().unwrap().clone();
    got.sort_by_key(key);
    want_rows.sort_by_key(key);
    assert_eq!(got.len(), want_rows.len(), "{got:#?}\n{want_rows:#?}");
    for (g, w) in got.iter().zip(&want_rows) {
        assert_eq!(key(g), key(w));
        assert_eq!(g["state"], w["state"], "{w}");
        assert_eq!(g["file"], w["file"], "{w}");
        assert_eq!(g["eligible"], w["eligible"], "{w}");
        assert_eq!(g["last_covered"], w["last_covered"], "{w}");
        let missed = w["eligible"]
            .as_u64()
            .map(|e| e - w["covered"].as_u64().unwrap());
        assert_eq!(g["missed"].as_u64(), missed, "{w}");
    }

    // The misses' sessions and reasons, in the report's order.
    let misses = |v: &Value| -> Vec<(Value, Value)> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|m| (m["session"].clone(), m["reason"].clone()))
            .collect()
    };
    assert!(!measured.misses.is_empty(), "the demo has misses");
    assert_eq!(
        misses(&serde_json::to_value(&measured.misses).unwrap()),
        misses(&cov["misses"])
    );

    // The open gaps, and none of them a command that installs everywhere or
    // in a workspace.
    let open: Vec<Value> = cov["open"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| {
            serde_json::json!({
                "row": o["row"], "sentence": o["sentence"], "menu": o["menu"],
                "fix": o["fix"], "command": o["command"],
            })
        })
        .collect();
    assert!(!open.is_empty(), "the demo has gaps");
    assert_eq!(serde_json::to_value(d.gaps()).unwrap(), Value::Array(open));
    for gap in d.gaps() {
        let command = gap.command.unwrap_or_default().join(" ");
        assert!(
            command != "hooks install --workspace" && command != "hooks install",
            "{command}"
        );
    }

    // The project copies, exact one with a null `why` included.
    let by_file = |v: &Value| -> Vec<Value> {
        let mut all = v.as_array().unwrap().clone();
        all.sort_by_key(|c| format!("{}{}", c["file"], c["why"]));
        all
    };
    let copies = serde_json::to_value(&d.copies).unwrap();
    assert_eq!(by_file(&copies), by_file(&status["copies"]));
    assert!(d.copies.iter().any(|c| c.why.is_none()), "{:#?}", d.copies);
    assert!(d.copies.iter().any(|c| c.why.is_some()), "{:#?}", d.copies);
}
