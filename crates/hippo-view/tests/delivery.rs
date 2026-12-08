#![allow(clippy::disallowed_methods)] // tests build temporary homes

//! `delivery::load` and the reaches read from it, on a fake machine: a
//! user's home with agents' folders, a hippo home, a workspace and a
//! binary, all under one temporary folder and passed in through
//! `AgentDirs`. Nothing reads the process's environment.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use hippo_core::config::{self, Config};
use hippo_core::hooks::{self, Agent, AgentDirs, KeptWhy, RowAgent, RowState};
use hippo_core::index::{Index, SessionSource};
use hippo_core::records::Tool;
use hippo_view::delivery::{self, Delivery};
use hippo_view::night::reach;
use time::macros::datetime;

struct Machine {
    _tmp: tempfile::TempDir,
    user: PathBuf,
    home: PathBuf,
    ws: PathBuf,
    bin: PathBuf,
    dirs: AgentDirs,
    cfg: Config,
}

/// Not under the system's temporary folder: on macOS that is where
/// automated sessions run, and the project-copy scan skips them.
fn machine() -> Machine {
    let tmp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let base = fs::canonicalize(tmp.path()).unwrap();
    let user = base.join("u");
    let home = user.join(".hippo");
    let ws = base.join("ws");
    let bin = base.join("bin/hippo");
    for dir in [&user, &home, &ws, bin.parent().unwrap()] {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(&bin, "").unwrap();
    let dirs = AgentDirs {
        user_home: Some(user.clone()),
        claude_config_dir: None,
        codex_home: Some(user.join(".codex")),
    };
    let mut cfg = Config::defaults_in(&home);
    cfg.workspace = Some(ws.clone());
    // The roots as `config.toml` writes them, `~` and all, which the
    // gap rule expands against the fake home.
    cfg.transcript_roots = config::default_transcript_roots();
    Machine {
        _tmp: tmp,
        user,
        home,
        ws,
        bin,
        dirs,
        cfg,
    }
}

impl Machine {
    fn profile(&self, name: &str) -> PathBuf {
        let dir = self.user.join(name);
        fs::create_dir_all(dir.join("projects")).unwrap();
        dir
    }

    /// A profile with hippo's full hook.
    fn hooked(&self, name: &str) -> PathBuf {
        let dir = self.profile(name);
        hooks::install_file(
            &hooks::claude_settings_path(&dir),
            Agent::ClaudeCode,
            &self.bin.to_string_lossy(),
        )
        .unwrap();
        dir
    }

    fn load(&self) -> Delivery {
        self.load_with(&self.bin)
    }

    fn load_with(&self, bin: &Path) -> Delivery {
        delivery::load(
            &self.home,
            &self.dirs,
            &self.cfg,
            bin,
            datetime!(2026-12-08 12:00 UTC),
        )
    }
}

fn state_of(d: &Delivery, profile: &str) -> RowState {
    d.rows
        .iter()
        .find(|r| r.profile.as_deref() == Some(profile))
        .unwrap_or_else(|| panic!("no row for {profile}: {:#?}", d.rows))
        .state
}

#[test]
fn rows_come_from_the_agents_folders() {
    let m = machine();
    m.hooked(".claude");
    // A profile with no hook, a rules-only one, and a folder that only
    // looks like one.
    m.profile(".claude-new");
    let work = m.profile(".claude-work");
    hooks::install_file(
        &hooks::claude_settings_path(&work),
        Agent::ClaudeCodeUser,
        &m.bin.to_string_lossy(),
    )
    .unwrap();
    fs::create_dir_all(m.user.join(".claude-backup")).unwrap();

    let d = m.load();
    assert_eq!(state_of(&d, "default"), RowState::Installed);
    assert_eq!(state_of(&d, "new"), RowState::Missing);
    assert_eq!(state_of(&d, "work"), RowState::RulesOnly);
    assert_eq!(state_of(&d, "backup"), RowState::NotAProfile);
    let default = d
        .rows
        .iter()
        .find(|r| r.profile.as_deref() == Some("default"))
        .unwrap();
    assert_eq!(default.agent, RowAgent::ClaudeCode);
    assert_eq!(default.dir, Some(m.user.join(".claude")));
    assert_eq!(default.reader_dir, Some(m.user.join(".claude/projects")));

    // The rows are `status_all`'s, in its order.
    let direct = hooks::status_all(&m.home, &m.dirs, &m.cfg);
    assert_eq!(d.rows.len(), direct.len());
    for (row, want) in d.rows.iter().zip(&direct) {
        assert_eq!((row.agent, row.state), (want.agent, want.state));
        assert_eq!(row.file, want.file);
    }

    // Every folder is read by the default roots, and none opens a gap.
    assert!(d.gaps().is_empty(), "{:#?}", d.gaps());
}

#[test]
fn a_broken_hook_and_an_unread_folder_open_gaps_and_an_off_row_none() {
    let mut m = machine();
    let dir = m.hooked(".claude");
    // The hook's hippo goes away.
    fs::remove_file(&m.bin).unwrap();
    let d = m.load();
    assert_eq!(state_of(&d, "default"), RowState::Broken);
    let gaps = d.gaps();
    assert_eq!(gaps.len(), 1);
    assert_eq!(
        gaps[0].sentence,
        "default profile: the hook's hippo is gone"
    );
    assert_eq!(gaps[0].row, format!("claude-code:{}", dir.display()));
    assert_eq!(
        gaps[0].command,
        Some(vec![
            "hooks".into(),
            "install".into(),
            "--agent".into(),
            "claude-code".into()
        ])
    );
    fs::write(&m.bin, "").unwrap();

    // Hooked, but its sessions aren't read.
    m.cfg.transcript_roots = vec!["~/.codex/sessions".into()];
    let d = m.load();
    let gaps = d.gaps();
    assert_eq!(gaps.len(), 1);
    assert_eq!(
        gaps[0].sentence,
        "default profile: hooked, but its sessions aren't read"
    );
    assert_eq!(
        gaps[0].fix,
        "add ~/.claude/projects to transcript_roots in config.toml"
    );
    assert_eq!(gaps[0].command, None);

    // A profile the person said no to is no gap, though its hook stays.
    let record = serde_json::json!({
        "v": 1,
        "rows": [{
            "agent": "claude-code",
            "profile": "default",
            "file": dir.join("settings.json"),
            "state": "off",
            "at": "2026-12-07T09:00:00Z"
        }]
    });
    fs::write(
        m.home.join(hooks::RECORD_FILE),
        serde_json::to_string(&record).unwrap(),
    )
    .unwrap();
    let d = m.load();
    assert_eq!(state_of(&d, "default"), RowState::Off);
    assert!(d.gaps().is_empty(), "{:#?}", d.gaps());
}

/// The hippo hook in a project's settings file, naming `bin`.
fn copy(folder: &Path, name: &str, bin: &Path) -> PathBuf {
    let file = folder.join(".claude").join(name);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    hooks::install_file(&file, Agent::ClaudeCode, &bin.to_string_lossy()).unwrap();
    file
}

/// Gives every hook in `file` a timeout, which hippo's own entry doesn't
/// have: a hand edit.
fn hand_edit(file: &Path) {
    let mut tree: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap();
    for groups in tree["hooks"].as_object_mut().unwrap().values_mut() {
        for group in groups.as_array_mut().unwrap() {
            for hook in group["hooks"].as_array_mut().unwrap() {
                hook["timeout"] = serde_json::json!(5);
            }
        }
    }
    fs::write(file, serde_json::to_string_pretty(&tree).unwrap()).unwrap();
}

fn kept<'a>(d: &'a Delivery, file: &Path) -> Vec<&'a hooks::KeptCopy> {
    d.copies.iter().filter(|c| c.file == file).collect()
}

#[test]
fn the_workspaces_copies_are_listed_with_why() {
    let m = machine();
    m.hooked(".claude");
    let other = m.ws.join("../old/hippo");
    fs::create_dir_all(other.parent().unwrap()).unwrap();
    fs::write(&other, "").unwrap();

    // Exact, and removable.
    let exact = copy(&m.ws, "settings.local.json", &m.bin);
    // The workspace's shared file is not the one an install removes from.
    let shared = copy(&m.ws, "settings.json", &m.bin);
    let d = m.load();
    assert!(!kept(&d, &exact).is_empty());
    assert!(kept(&d, &exact)
        .iter()
        .all(|c| c.removable && c.why.is_none()));
    assert!(kept(&d, &shared)
        .iter()
        .all(|c| !c.removable && c.why == Some(KeptWhy::Elsewhere)));

    // The same file hand-edited is kept, as edited.
    hand_edit(&exact);
    let d = m.load();
    assert!(!kept(&d, &exact).is_empty());
    assert!(kept(&d, &exact)
        .iter()
        .all(|c| !c.removable && c.why == Some(KeptWhy::Edited)));

    // An exact copy naming another hippo is still removable, and says so.
    fs::remove_file(&exact).unwrap();
    copy(&m.ws, "settings.local.json", &other);
    let d = m.load();
    assert!(!kept(&d, &exact).is_empty());
    assert!(kept(&d, &exact)
        .iter()
        .all(|c| c.removable && c.why == Some(KeptWhy::OtherBinary)));
}

/// A copy in a repository nested under the workspace, found through the
/// folder a session ran in.
#[test]
fn a_nested_repositorys_copy_is_listed_elsewhere() {
    let m = machine();
    let nested = m.ws.join("libs/nested");
    fs::create_dir_all(&nested).unwrap();
    let file = copy(&nested, "settings.local.json", &m.bin);

    let transcript = m.user.join(".claude/projects/-nested/s1.jsonl");
    fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    let line = serde_json::json!({
        "type": "user", "sessionId": "s1", "cwd": nested, "entrypoint": "cli",
        "message": {"role": "user", "content": "hi"}
    });
    fs::write(&transcript, format!("{line}\n")).unwrap();
    let mut index = Index::open(&m.home, true).unwrap();
    index
        .replace_session(
            &SessionSource {
                id: "s1",
                tool: Tool::ClaudeCode,
                transcript_path: &transcript,
                file_hash: &hippo_core::hash(b"s1"),
            },
            &[],
        )
        .unwrap();
    drop(index);

    let d = m.load();
    let got = kept(&d, &file);
    assert!(!got.is_empty(), "{:#?}", d.copies);
    assert!(got
        .iter()
        .all(|c| !c.removable && c.why == Some(KeptWhy::Elsewhere)));
}

#[test]
fn the_binary_given_is_the_one_a_copy_is_compared_with() {
    let m = machine();
    let linked = m.ws.join("../link/hippo");
    fs::create_dir_all(linked.parent().unwrap()).unwrap();
    symlink(&m.bin, &linked).unwrap();
    let elsewhere = m.ws.join("../elsewhere/hippo");
    fs::create_dir_all(elsewhere.parent().unwrap()).unwrap();
    fs::write(&elsewhere, "").unwrap();

    let file = copy(&m.ws, "settings.local.json", &m.bin);
    let edit = |bin: &Path| {
        copy(&m.ws, "settings.local.json", bin);
        hand_edit(&file);
    };
    let whys =
        |d: &Delivery| -> Vec<Option<KeptWhy>> { kept(d, &file).iter().map(|c| c.why).collect() };

    // An edited copy naming `cli_bin` is edited; so is one naming a link to it.
    edit(&m.bin);
    let d = m.load();
    assert!(!whys(&d).is_empty());
    assert!(whys(&d).iter().all(|w| *w == Some(KeptWhy::Edited)));
    edit(&linked);
    let d = m.load();
    assert!(!whys(&d).is_empty());
    assert!(whys(&d).iter().all(|w| *w == Some(KeptWhy::Edited)));
    // Another hippo is another binary.
    edit(&elsewhere);
    let d = m.load();
    assert!(whys(&d).iter().all(|w| *w == Some(KeptWhy::OtherBinary)));
    // And with the other as `cli_bin`, the first is.
    let d = m.load_with(&elsewhere);
    assert!(!whys(&d).is_empty());
    assert!(whys(&d).iter().all(|w| *w == Some(KeptWhy::Edited)));
}

#[test]
fn reaches_lists_claude_code_from_a_profiles_settings_with_its_profiles() {
    let m = machine();
    m.hooked(".claude");
    m.hooked(".claude-work");
    let d = m.load();
    let got = reach::reaches(&d);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].agent.code, "cc");
    assert_eq!(got[0].how, "at session start");
    assert_eq!(got[0].profiles, ["default", "work"]);
    let json = serde_json::to_value(&got).unwrap();
    assert_eq!(json[0]["profiles"], serde_json::json!(["default", "work"]));
}

#[test]
fn reaches_name_how_each_agent_is_reached() {
    let m = machine();
    let work = m.profile(".claude-work");
    hooks::install_file(
        &hooks::claude_settings_path(&work),
        Agent::ClaudeCodeUser,
        &m.bin.to_string_lossy(),
    )
    .unwrap();
    let codex = m.user.join(".codex");
    fs::create_dir_all(&codex).unwrap();
    hooks::install_file(
        &hooks::codex_hooks_path(&codex),
        Agent::Codex,
        &m.bin.to_string_lossy(),
    )
    .unwrap();
    let got = reach::reaches(&m.load());
    let hows: Vec<(&str, &str)> = got.iter().map(|r| (&*r.agent.code, r.how)).collect();
    assert_eq!(
        hows,
        [
            ("cc", "at session start, rules only"),
            ("cx", "at session start, through its hooks")
        ]
    );
    assert_eq!(got[0].profiles, ["work"]);
    assert!(got[1].profiles.is_empty());
    // A machine with nothing installed reaches nothing.
    assert!(reach::reaches(&Delivery::default()).is_empty());
}
