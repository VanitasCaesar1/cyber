//! `cyber stats repeats --sample` (`docs/eval/repeats-2026-12-10.md`), over
//! a synthetic group store in a temporary home. The real `~/.cyber` is
//! never read or written, and no real history is used.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use cyber_core::index::Index;
use cyber_core::lessons::groups::{Group, Matched, Member, Source, Store};
use serde_json::Value;
use time::{Duration, OffsetDateTime};
use ulid::Ulid;

struct Fixture {
    home: tempfile::TempDir,
    user_home: tempfile::TempDir,
    /// Where samples may go: outside every repository.
    out: tempfile::TempDir,
}

impl Fixture {
    fn new(workspace: Option<&Path>) -> Fixture {
        let home = tempfile::tempdir().unwrap();
        let mut config = "exclude_roots = []\n".to_owned();
        if let Some(ws) = workspace {
            config.push_str(&format!("workspace = {:?}\n", ws.display().to_string()));
        }
        fs::write(home.path().join("config.toml"), config).unwrap();
        Fixture {
            home,
            user_home: tempfile::tempdir().unwrap(),
            out: tempfile::tempdir().unwrap(),
        }
    }

    /// An index, a rollup and one group of `sessions` sessions, one a day
    /// ending today.
    fn seed(&self, sessions: i64) {
        let index = Index::open(self.home.path(), true).unwrap();
        cyber_core::rollup::refresh(self.home.path(), None, &index).unwrap();
        let now = OffsetDateTime::now_utc();
        let members = (0..sessions)
            .map(|k| Member {
                session: Some(format!("session-{k}")),
                ordinal: Some(1),
                at: now - Duration::hours(sessions - k),
                profile: None,
                project: None,
                quote: format!("use pnpm {k}"),
                action: None,
                terms: vec!["pnpm".into()],
                source: Source::Correction,
                memory: None,
                matched: Matched::New,
            })
            .collect();
        let store = Store {
            covered_from: Some(OffsetDateTime::UNIX_EPOCH),
            groups: vec![Group {
                id: Ulid::from(1u128),
                reverses: None,
                lesson: None,
                members,
                created: now,
            }],
            ..Store::default()
        };
        store.save(self.home.path()).unwrap();
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_cyber"))
            .args(["stats", "repeats"])
            .args(args)
            .env("CYBER_HOME", self.home.path())
            .env("HOME", self.user_home.path())
            .env_remove("CODEX_HOME")
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("RUST_LOG")
            .output()
            .unwrap()
    }
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn a_sample_writes_the_file_and_the_key_and_prints_a_summary() {
    let f = Fixture::new(None);
    f.seed(4);
    let path = f.out.path().join("repeats.json");
    let out = f.run(&["--sample", "10", "--out", path.to_str().unwrap()]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("repeats in the window: 3"), "{text}");
    assert!(text.contains("sampled:               3"), "{text}");
    assert!(text.contains("20261210"), "{text}");
    assert!(text.contains("Do not open the key until"), "{text}");
    assert!(!text.contains("per 100 sessions"));
    let key = f.out.path().join("repeats.key.json");
    let sample: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let keyed: Value = serde_json::from_slice(&fs::read(&key).unwrap()).unwrap();
    assert_eq!(sample["format"], "cyber-repeats-sample-1");
    assert_eq!(keyed["format"], "cyber-repeats-key-1");
    assert_eq!(sample["items"].as_array().unwrap().len(), 3);
    assert_eq!(keyed["items"][0]["number"], 1);
    let raw = fs::read_to_string(&path).unwrap();
    assert!(!raw.contains("session-") && !raw.contains("cause") && !raw.contains("route"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for p in [&path, &key] {
            assert_eq!(fs::metadata(p).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }
}

#[test]
fn json_prints_the_summary_not_the_report() {
    let f = Fixture::new(None);
    f.seed(3);
    let path = f.out.path().join("s.json");
    let out = f.run(&[
        "--sample",
        "2",
        "--seed",
        "5",
        "--json",
        "--out",
        path.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        (v["total_in_window"].as_u64(), v["n"].as_u64()),
        (Some(2), Some(2))
    );
    assert_eq!(v["seed"], 5);
    assert!(v["key"].as_str().unwrap().ends_with("s.key.json"));
    assert!(v.get("weeks").is_none());
}

#[test]
fn an_existing_file_is_refused_and_left_alone() {
    let f = Fixture::new(None);
    let path = f.out.path().join("repeats.json");
    fs::write(&path, "mine").unwrap();
    let out = f.run(&["--sample", "5", "--out", path.to_str().unwrap()]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("already exists"), "{}", stderr(&out));
    assert_eq!(fs::read_to_string(&path).unwrap(), "mine");
    assert!(!f.out.path().join("repeats.key.json").exists());
    // The key's name taken is refused too, and the sample not written.
    fs::remove_file(&path).unwrap();
    fs::write(f.out.path().join("repeats.key.json"), "mine").unwrap();
    let out = f.run(&["--sample", "5", "--out", path.to_str().unwrap()]);
    assert!(!out.status.success());
    assert!(!path.exists());
}

#[test]
fn a_path_inside_a_git_repository_is_refused() {
    let f = Fixture::new(None);
    let repo = tempfile::tempdir().unwrap();
    fs::create_dir(repo.path().join(".git")).unwrap();
    fs::create_dir(repo.path().join("sub")).unwrap();
    for dir in [repo.path().to_path_buf(), repo.path().join("sub")] {
        let path = dir.join("repeats.json");
        let out = f.run(&["--sample", "5", "--out", path.to_str().unwrap()]);
        assert!(!out.status.success());
        assert!(stderr(&out).contains("git work tree"), "{}", stderr(&out));
        assert!(!path.exists());
    }
    // A worktree's `.git` is a file.
    let wt = tempfile::tempdir().unwrap();
    fs::write(wt.path().join(".git"), "gitdir: elsewhere").unwrap();
    let out = f.run(&[
        "--sample",
        "5",
        "--out",
        wt.path().join("r.json").to_str().unwrap(),
    ]);
    assert!(stderr(&out).contains("git work tree"), "{}", stderr(&out));
}

#[test]
fn a_path_inside_the_workspace_is_refused() {
    let ws = tempfile::tempdir().unwrap();
    fs::create_dir(ws.path().join("audit")).unwrap();
    let f = Fixture::new(Some(ws.path()));
    let path = ws.path().join("audit").join("repeats.json");
    let out = f.run(&["--sample", "5", "--out", path.to_str().unwrap()]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("workspace"), "{}", stderr(&out));
    assert!(!path.exists());
}

#[test]
fn a_missing_folder_is_an_error_and_none_is_created() {
    let f = Fixture::new(None);
    let dir = f.out.path().join("nope");
    let out = f.run(&[
        "--sample",
        "5",
        "--out",
        dir.join("r.json").to_str().unwrap(),
    ]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("does not exist"), "{}", stderr(&out));
    assert!(!dir.exists());
}

#[test]
fn the_flags_need_each_other() {
    let f = Fixture::new(None);
    let path = f.out.path().join("r.json");
    let p = path.to_str().unwrap();
    for args in [
        vec!["--out", p],
        vec!["--sample", "5"],
        vec!["--seed", "3"],
        vec!["--seed", "3", "--out", p],
        vec!["--sample", "0", "--out", p],
        vec!["--sample", "1001", "--out", p],
    ] {
        let out = f.run(&args);
        assert!(!out.status.success(), "{args:?}");
    }
    assert!(!path.exists());
}

#[test]
fn the_report_shows_a_route_table_and_rules_lists_nothing_without_added_rules() {
    let f = Fixture::new(None);
    f.seed(4);
    let out = f.run(&[]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("repeats/100 by route"), "{text}");
    assert!(text.contains("held by guard"), "{text}");
    let out = f.run(&["--json"]);
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    let routes = &json["weeks"].as_array().unwrap().last().unwrap()["by_route"];
    assert_eq!(routes[2]["route"], "unrouted");
    assert_eq!(routes[2]["repeats"], 3);
    let out = f.run(&["--rules"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(String::from_utf8(out.stdout)
        .unwrap()
        .contains("no guard rule"));
}
