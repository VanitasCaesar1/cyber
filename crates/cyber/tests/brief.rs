//! `cyber brief --json` and `cyber fleet --json` on the synthetic demo home
//! (`scripts/demo-home.sh`), and the night models `cyber-view` keeps, loaded
//! in process from the same home. macOS only: the script uses BSD `date`.
#![cfg(target_os = "macos")]

use std::fs;
use std::path::Path;
use std::process::Command;

use cyber_core::config::{Config, Workspace};
use cyber_core::rollup::Rollup;
use cyber_view::night;
use cyber_view::night::note;
use serde_json::{to_value, Value};
use time::{OffsetDateTime, UtcOffset};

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

/// The whole-hour offset `midday_tz` names.
fn midday_offset() -> UtcOffset {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    UtcOffset::from_hms((12 - (secs / 3600 % 24) as i64) as i8, 0, 0).unwrap()
}

fn cyber(home: &Path, user_home: &Path, args: &[&str]) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_cyber"))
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
        .unwrap();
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
fn the_demo_home_fills_brief_fleet_and_the_night_models() {
    // Not under /var/folders, whose sessions the lessons pass counts as a
    // program's.
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let user = tempfile::tempdir().unwrap();
    let demo = fs::canonicalize(dir.path()).unwrap().join("demo");
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/demo-home.sh");
    let out = Command::new("sh")
        .arg(script)
        .arg(&demo)
        .env("CYBER_BIN", env!("CARGO_BIN_EXE_cyber"))
        .env("TZ", midday_tz())
        .env("HOME", user.path())
        .env("CODEX_HOME", user.path().join(".codex"))
        .env("CLAUDE_CONFIG_DIR", user.path().join(".claude"))
        .env("PATH", "/usr/bin:/bin")
        .env_remove("CYBER_HOME")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "demo-home.sh: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let home = demo.join("home");

    let b = cyber(
        &home,
        user.path(),
        &[
            "brief",
            "--task",
            "Run a preview of the album page",
            "--json",
        ],
    );
    assert!(!b["parts"]["required"].as_array().unwrap().is_empty());
    assert_eq!(b["parts"]["waiting"].as_array().unwrap().len(), 4);
    // Nothing in the demo's agent folders holds cyber's hook, so no agent
    // is reached, as before `reaches` read the profiles.
    assert_eq!(b["reaches"], serde_json::json!([]));

    let f = cyber(&home, user.path(), &["fleet", "--json"]);
    assert!(!f["recent"].as_array().unwrap().is_empty());

    // The models, in process.
    let cfg = Config::load_in(&home).unwrap();
    let ws = Workspace::load(&cfg).unwrap();
    let now = OffsetDateTime::now_utc();
    let offset = midday_offset();
    let dirs = cyber_core::hooks::AgentDirs {
        user_home: Some(user.path().to_path_buf()),
        claude_config_dir: None,
        codex_home: Some(user.path().join(".codex")),
    };
    let bin = Path::new(env!("CARGO_BIN_EXE_cyber"));
    let delivery = cyber_view::delivery::load(&home, &dirs, &cfg, bin, now);
    let night = night::load(&cfg, &ws, now, offset, &delivery).unwrap();
    assert!(night.reaches.is_empty());

    let m = to_value(&night.morning).unwrap();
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

    let s = to_value(&night.strip).unwrap();
    assert!(s["beats"].as_array().unwrap().len() > 96);
    assert!(s["night"].as_str().unwrap().starts_with("pass at "));

    let map = to_value(&night.map).unwrap();
    let notes = map["notes"].as_array().unwrap();
    assert!(notes.len() >= 20);
    assert!(!map["edges"].as_array().unwrap().is_empty());
    assert_eq!(map["mid"]["cards"].as_array().unwrap().len(), notes.len());
    assert!(notes.iter().any(|n| n["flags"]["fixed"] == true));
    assert!(notes.iter().any(|n| n["flags"]["rejected"] == true));
    assert!(notes.iter().any(|n| n["flags"]["stale_days"].is_number()));

    let history = cyber_core::dream::history(&ws).unwrap();
    let lessons = cyber_core::lessons::list(&cfg.home).unwrap_or_default();
    let rollup = Rollup::open(&cfg.home).ok().flatten();
    let panel = note::build(
        &note::Inputs {
            ws: &ws,
            map: &night.map,
            history: Some(&history),
            lessons: &lessons,
            rollup: rollup.as_ref(),
            now,
            offset,
        },
        Path::new("notes/Thumbnail pipeline.md"),
    )
    .unwrap();
    let panel = to_value(&panel).unwrap();
    assert_eq!(panel["receipts"].as_array().unwrap().len(), 1);
    assert!(!panel["links_in"].as_array().unwrap().is_empty());

    let g = to_value(night.guard(&|_| false, now, offset)).unwrap();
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
}
