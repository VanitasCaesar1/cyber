//! Tests of the project-copy scan. Every folder is synthetic, under a
//! temporary folder, and passed in; no test reads or sets the process's
//! environment.

use std::time::Duration;

use super::*;
use crate::scope::StoredScope;

/// A user's home, a cyber home at its default place, a workspace and the
/// binary an install would choose.
struct Machine {
    _tmp: tempfile::TempDir,
    base: PathBuf,
    user: PathBuf,
    home: PathBuf,
    ws: PathBuf,
    bin: PathBuf,
    other_bin: PathBuf,
}

fn machine_in(tmp: tempfile::TempDir) -> Machine {
    let base = fs::canonicalize(tmp.path()).unwrap();
    let user = base.join("u");
    let home = user.join(".cyber");
    let ws = base.join("ws");
    let bin = base.join("bin/cyber");
    let other_bin = base.join("old/cyber");
    for dir in [
        &home,
        &ws,
        &bin.parent().unwrap().to_path_buf(),
        &other_bin.parent().unwrap().to_path_buf(),
    ] {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(&bin, "").unwrap();
    fs::write(&other_bin, "").unwrap();
    // A set-up `~/.cyber` is the default home (the home rule), not `~/.cyber`.
    fs::write(home.join("config.toml"), "").unwrap();
    Machine {
        _tmp: tmp,
        base,
        user,
        home,
        ws,
        bin,
        other_bin,
    }
}

fn machine() -> Machine {
    machine_in(tempfile::tempdir().unwrap())
}

impl Machine {
    fn dirs(&self) -> AgentDirs {
        AgentDirs {
            user_home: Some(self.user.clone()),
            claude_config_dir: None,
            codex_home: None,
        }
    }

    fn ctx(&self, profile_off: bool) -> ScanCtx {
        ScanCtx {
            dirs: self.dirs(),
            home: self.home.clone(),
            chosen_bin: self.bin.clone(),
            workspace: Some(self.ws.clone()),
            profile_off,
        }
    }

    fn cfg(&self) -> Config {
        let mut cfg = Config::defaults_in(&self.home);
        cfg.workspace = Some(self.ws.clone());
        cfg
    }
}

/// The command cyber writes for `sub`, naming `bin`.
fn cmd(bin: &Path, sub: &str) -> String {
    Agent::ClaudeCode.command(&bin.to_string_lossy(), sub)
}

/// A hook group as cyber writes it.
fn group(command: &str) -> serde_json::Value {
    serde_json::json!({"hooks": [{"type": "command", "command": command}]})
}

/// Writes `<folder>/.claude/<name>` holding `SessionStart` groups.
fn settings(folder: &Path, name: &str, groups: Vec<serde_json::Value>) -> PathBuf {
    let file = folder.join(".claude").join(name);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let text = serde_json::json!({"hooks": {"SessionStart": groups}});
    fs::write(&file, serde_json::to_string_pretty(&text).unwrap()).unwrap();
    file
}

fn scan(m: &Machine, folders: &[&Path], profile_off: bool) -> CopyReport {
    let candidates = folders
        .iter()
        .map(|f| Candidate::Folder(f.to_path_buf()))
        .collect();
    scan_copies(
        candidates,
        m.ctx(profile_off),
        crate::scope::read_small,
        SCAN_LIMIT,
    )
}

fn whys(report: &CopyReport) -> Vec<(PathBuf, Option<KeptWhy>, bool)> {
    report
        .listed()
        .into_iter()
        .map(|c| (c.file, c.why, c.removable))
        .collect()
}

#[test]
fn only_the_workspace_local_exact_copy_is_removable() {
    let m = machine();
    let exact = group(&cmd(&m.bin, "session-start"));
    let local = settings(&m.ws, "settings.local.json", vec![exact.clone()]);
    let shared = settings(&m.ws, "settings.json", vec![exact.clone()]);
    // A repository nested under the workspace is its own folder.
    let nested = m.ws.join("libs/nested");
    let nested_shared = settings(&nested, "settings.json", vec![exact.clone()]);
    let nested_local = settings(&nested, "settings.local.json", vec![exact.clone()]);
    let session = m.base.join("elsewhere");
    let session_local = settings(&session, "settings.local.json", vec![exact]);

    let report = scan(&m, &[&m.ws, &nested, &session], false);
    assert_eq!(
        whys(&report),
        vec![
            (local.clone(), None, true),
            (shared.clone(), Some(KeptWhy::Elsewhere), false),
            (nested_local.clone(), Some(KeptWhy::Elsewhere), false),
            (nested_shared.clone(), Some(KeptWhy::Elsewhere), false),
            (session_local.clone(), Some(KeptWhy::Elsewhere), false),
        ]
    );
    assert!(!report.unfinished);

    // While a Claude Code profile has no hook, the workspace's copy stays.
    let off = scan(&m, &[&m.ws, &nested, &session], true);
    assert!(off.removable.is_empty());
    assert_eq!(off.kept[0].file, local);
    assert_eq!(off.kept[0].why, Some(KeptWhy::ProfileOff));
}

#[test]
fn each_kept_copy_says_why_in_order() {
    let m = machine();
    let other_home = m.base.join("other-home");
    let mut edited = group(&cmd(&m.bin, "session-start"));
    edited["hooks"][0]["timeout"] = serde_json::json!(5);
    let mut edited_other = group(&cmd(&m.other_bin, "session-start"));
    edited_other["matcher"] = serde_json::json!("startup");
    let groups = vec![
        group(&format!(
            "CYBER_HOME={} {}",
            other_home.display(),
            cmd(&m.bin, "session-start")
        )),
        group(&format!(
            "CYBER_HOME={} {}",
            m.home.display(),
            cmd(&m.bin, "session-start")
        )),
        group(&cmd(&m.other_bin, "session-start")),
        edited,
        edited_other,
        // Not cyber's: never listed.
        group("echo hi"),
        group(&format!(
            "{} hook session-start --rules-only",
            m.bin.display()
        )),
    ];
    let file = settings(&m.ws, "settings.local.json", groups);
    let report = scan(&m, &[&m.ws], false);
    let got: Vec<(Option<KeptWhy>, bool)> =
        whys(&report).into_iter().map(|(_, w, r)| (w, r)).collect();
    assert_eq!(
        got,
        vec![
            // A CYBER_HOME prefix naming this home, which is the default,
            // serves the same home as the user-level hook.
            (None, true),
            // An exact copy naming another binary is removed, and says so.
            (Some(KeptWhy::OtherBinary), true),
            (Some(KeptWhy::OtherHome), false),
            (Some(KeptWhy::Edited), false),
            (Some(KeptWhy::OtherBinary), false),
        ]
    );
    assert!(report.listed().iter().all(|c| c.file == file));
}

#[test]
fn a_copy_pinned_to_a_home_that_is_not_the_default_stays() {
    let m = machine();
    let pinned_home = m.base.join("work-home");
    fs::create_dir_all(&pinned_home).unwrap();
    settings(
        &m.ws,
        "settings.local.json",
        vec![group(&format!(
            "CYBER_HOME={} {}",
            pinned_home.display(),
            cmd(&m.bin, "session-start")
        ))],
    );
    let mut ctx = m.ctx(false);
    ctx.home = pinned_home;
    let report = scan_copies(
        vec![Candidate::Folder(m.ws.clone())],
        ctx,
        crate::scope::read_small,
        SCAN_LIMIT,
    );
    assert_eq!(report.kept[0].why, Some(KeptWhy::PinnedHome));
    assert!(report.removable.is_empty());
}

#[test]
fn remove_copies_takes_exact_copies_and_nothing_else() {
    let m = machine();
    let exact = cmd(&m.bin, "session-start");
    let exact_other = cmd(&m.other_bin, "session-start");
    let mut edited_key = group(&exact);
    edited_key["hooks"][0]["timeout"] = serde_json::json!(5);
    let mut edited_other = group(&exact_other);
    edited_other["hooks"][0]["timeout"] = serde_json::json!(5);
    let other_home = format!("CYBER_HOME={} {exact}", m.base.join("other-home").display());
    // The exact copy shares its group with a team's hook, which stays.
    let shared_group = serde_json::json!({"hooks": [
        {"type": "command", "command": exact},
        {"type": "command", "command": "team-tool start"}
    ]});
    let file = settings(
        &m.ws,
        "settings.local.json",
        vec![
            shared_group,
            group(&exact_other),
            edited_key,
            edited_other,
            group(&other_home),
        ],
    );
    let copies = vec![
        ProjectCopy {
            file: file.clone(),
            event: "SessionStart".into(),
            command: exact.clone(),
        },
        ProjectCopy {
            file: file.clone(),
            event: "SessionStart".into(),
            command: exact_other.clone(),
        },
    ];
    let removed = remove_copies(&file, &copies).unwrap();
    assert_eq!(removed, copies);
    let tree: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    let left = tree["hooks"]["SessionStart"].as_array().unwrap();
    assert_eq!(left.len(), 4, "{tree:#}");
    assert_eq!(
        left[0],
        serde_json::json!({"hooks": [{"type": "command", "command": "team-tool start"}]})
    );
    assert_eq!(left[1]["hooks"][0]["timeout"], 5);
    assert_eq!(left[2]["hooks"][0]["command"], exact_other);
    assert_eq!(left[3]["hooks"][0]["command"], other_home);

    // A second run finds nothing and writes nothing.
    let before = fs::read_to_string(&file).unwrap();
    assert!(remove_copies(&file, &copies).unwrap().is_empty());
    assert_eq!(fs::read_to_string(&file).unwrap(), before);
}

#[test]
fn removing_the_last_copy_drops_its_event() {
    let m = machine();
    let exact = cmd(&m.bin, "session-start");
    let file = settings(&m.ws, "settings.local.json", vec![group(&exact)]);
    let copies = [ProjectCopy {
        file: file.clone(),
        event: "SessionStart".into(),
        command: exact,
    }];
    assert_eq!(remove_copies(&file, &copies).unwrap().len(), 1);
    let tree: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(tree, serde_json::json!({"hooks": {}}));
}

#[test]
fn a_slow_folder_leaves_the_scan_unfinished_and_nothing_removed() {
    let m = machine();
    let exact = group(&cmd(&m.bin, "session-start"));
    let first = m.base.join("first");
    settings(&first, "settings.json", vec![exact.clone()]);
    let local = settings(&m.ws, "settings.local.json", vec![exact]);
    // The workspace's folder is the second scanned, and it stalls.
    let slow = |path: &Path| {
        if path.to_string_lossy().contains("/ws/") {
            std::thread::sleep(Duration::from_millis(600));
        }
        crate::scope::read_small(path)
    };
    let report = scan_copies(
        vec![
            Candidate::Folder(first.clone()),
            Candidate::Folder(m.ws.clone()),
        ],
        m.ctx(false),
        slow,
        Duration::from_millis(200),
    );
    assert!(report.unfinished);
    assert_eq!(report.kept.len(), 1);
    assert_eq!(report.kept[0].why, Some(KeptWhy::Elsewhere));
    assert!(report.removable.is_empty());

    // An unfinished report removes nothing, even confirmed.
    let mut unfinished = scan(&m, &[&m.ws], false);
    assert_eq!(unfinished.removable.len(), 1);
    unfinished.unfinished = true;
    let after = remove_found(unfinished, true, false).unwrap();
    assert_eq!(after.removable.len(), 1);
    assert!(fs::read_to_string(&local)
        .unwrap()
        .contains("session-start"));
}

#[test]
fn a_fifo_is_listed_unreadable_and_never_opened() {
    let m = machine();
    let fifo = m.ws.join(".claude/settings.local.json");
    fs::create_dir_all(fifo.parent().unwrap()).unwrap();
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(made.success());
    let report = scan(&m, &[&m.ws], false);
    assert_eq!(report.unreadable, vec![fifo]);
    assert!(report.listed().is_empty());
    assert!(!report.unfinished);
}

#[test]
fn home_missing_folders_and_repeats_are_skipped() {
    let m = machine();
    let exact = group(&cmd(&m.bin, "session-start"));
    settings(&m.user, "settings.local.json", vec![exact.clone()]);
    settings(&m.ws, "settings.local.json", vec![exact]);
    let gone = m.base.join("gone");
    let report = scan(&m, &[&m.user, &gone, &m.ws, &m.ws], false);
    assert_eq!(report.listed().len(), 1);
    assert_eq!(report.removable.len(), 1);
}

#[test]
fn a_transcript_gives_its_folder_unless_it_was_automated() {
    // Not under the system's temporary folder: on macOS that is where
    // automated sessions run, and they are skipped.
    let m = machine_in(tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap());
    let project = m.base.join("project");
    let local = settings(
        &project,
        "settings.local.json",
        vec![group(&cmd(&m.bin, "session-start"))],
    );
    let transcripts = m.base.join("projects/-project");
    fs::create_dir_all(&transcripts).unwrap();
    let transcript = transcripts.join("s1.jsonl");
    let line = serde_json::json!({
        "type": "user", "sessionId": "s1", "cwd": project, "entrypoint": "cli",
        "message": {"role": "user", "content": "hi"}
    });
    fs::write(&transcript, format!("{line}\n")).unwrap();
    let sdk = transcripts.join("s2.jsonl");
    let line = serde_json::json!({
        "type": "user", "sessionId": "s2", "cwd": project, "entrypoint": "sdk-cli",
        "message": {"role": "user", "content": "hi"}
    });
    fs::write(&sdk, format!("{line}\n")).unwrap();

    let found = |id: &str, path: &Path| {
        scan_copies(
            vec![Candidate::Transcript {
                tool: "claude-code".into(),
                id: id.into(),
                path: path.to_path_buf(),
            }],
            m.ctx(false),
            crate::scope::read_small,
            SCAN_LIMIT,
        )
    };
    let report = found("s1", &transcript);
    assert_eq!(report.kept.len(), 1, "{report:#?}");
    assert_eq!(report.kept[0].file, local);
    assert_eq!(report.kept[0].why, Some(KeptWhy::Elsewhere));
    assert!(found("s2", &sdk).listed().is_empty());
}

#[test]
fn the_index_gives_the_folders_sessions_ran_in() {
    let m = machine();
    let project = m.base.join("project");
    let local = settings(
        &project,
        "settings.local.json",
        vec![group(&cmd(&m.bin, "session-start"))],
    );
    let ws_local = settings(
        &m.ws,
        "settings.local.json",
        vec![group(&cmd(&m.bin, "session-start"))],
    );
    let mut index = Index::open(&m.home, true).unwrap();
    let scope = StoredScope {
        kind: "folder".into(),
        key: Some(project.to_string_lossy().into_owned()),
        folder: Some(project.clone()),
        root: None,
        resolved_at: time::OffsetDateTime::UNIX_EPOCH,
    };
    index.put_scope("s1", &scope).unwrap();
    let report = project_copies(
        &m.home,
        &m.dirs(),
        &m.cfg(),
        None,
        Some(&index),
        &[],
        &m.bin,
    );
    assert_eq!(
        whys(&report),
        vec![
            (ws_local, None, true),
            (local, Some(KeptWhy::Elsewhere), false),
        ]
    );

    // Without an index, only the workspace is scanned.
    let alone = project_copies(&m.home, &m.dirs(), &m.cfg(), None, None, &[], &m.bin);
    assert_eq!(alone.listed().len(), 1);
}
