#![allow(clippy::disallowed_methods)] // tests build temporary homes

//! `delivery::load` and the reaches read from it, on a fake machine: a
//! user's home with agents' folders, a cyber home, a workspace and a
//! binary, all under one temporary folder and passed in through
//! `AgentDirs`. Nothing reads the process's environment.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use cyber_core::adapters::Role;
use cyber_core::config::{self, Config};
use cyber_core::coverage::{self, Measure, Reason};
use cyber_core::hook_log::{self, Event, HookRun, Outcome};
use cyber_core::hooks::{self, Agent, AgentDirs, KeptWhy, RowAgent, RowState};
use cyber_core::index::{Index, SessionSource, Turn};
use cyber_core::records::Tool;
use cyber_view::delivery::{self, Delivery, Rate};
use cyber_view::night::reach;
use time::macros::datetime;
use time::{Duration, OffsetDateTime};

const NOW: OffsetDateTime = datetime!(2026-12-08 12:00 UTC);

/// `hours` before [`NOW`].
fn ago(hours: i64) -> OffsetDateTime {
    NOW - Duration::hours(hours)
}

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
    let home = user.join(".cyber");
    let ws = base.join("ws");
    let bin = base.join("bin/cyber");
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

    /// A profile with cyber's full hook.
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
        delivery::load(&self.home, &self.dirs, &self.cfg, bin, NOW)
    }

    /// A session of `tool` at `path` whose first turn is at `ts`, in the
    /// index and (after `refresh`) the rollup.
    fn session(&self, tool: Tool, id: &str, path: &Path, ts: OffsetDateTime) {
        let mut index = Index::open(&self.home, true).unwrap();
        let turn = |ordinal: u32, role: Role, ts: OffsetDateTime| Turn {
            ordinal,
            role,
            ts,
            tool_name: None,
            text: cyber_core::redact::redact("a synthetic turn"),
        };
        let source = SessionSource {
            id,
            tool,
            transcript_path: path,
            file_hash: id,
        };
        index
            .replace_session(
                &source,
                &[
                    turn(0, Role::User, ts),
                    turn(1, Role::Assistant, ts + Duration::minutes(1)),
                ],
            )
            .unwrap();
    }

    /// A Claude Code session in the profile `dir`.
    fn claude(&self, id: &str, dir: &Path, ts: OffsetDateTime) {
        let path = dir.join(format!("projects/p/{id}.jsonl"));
        self.session(Tool::ClaudeCode, id, &path, ts);
    }

    /// Brings the rollup up to the index.
    fn refresh(&self) {
        let index = Index::open(&self.home, true).unwrap();
        cyber_core::rollup::refresh(&self.home, None, &index).unwrap();
    }

    /// A start line for `session` a minute after `ts`, with `outcome`.
    fn line(&self, agent: &str, session: &str, ts: OffsetDateTime, outcome: Outcome) {
        let mut run = HookRun::new(ts + Duration::minutes(1), agent, session, Event::Start);
        run.outcome = outcome;
        run.source = Some("startup".to_owned());
        run.ms = 10;
        hook_log::append(&self.home, &run, true);
    }

    /// A line that opens the window `hours` before `NOW`.
    fn open_window(&self, hours: i64) {
        self.line(
            "claude-code",
            "opened",
            ago(hours) - Duration::minutes(1),
            Outcome::Empty,
        );
    }
}

fn state_of(d: &Delivery, profile: &str) -> RowState {
    d.rows
        .iter()
        .find(|r| r.profile.as_deref() == Some(profile))
        .unwrap_or_else(|| panic!("no row for {profile}: {:#?}", d.rows))
        .state
        .unwrap_or_else(|| panic!("no state for {profile}"))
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
        assert_eq!((row.agent, row.state), (want.agent, Some(want.state)));
        assert_eq!(row.file, want.file);
    }

    // Every folder is read by the default roots, and none opens a gap.
    assert!(d.gaps().is_empty(), "{:#?}", d.gaps());
}

#[test]
fn a_broken_hook_and_an_unread_folder_open_gaps_and_an_off_row_none() {
    let mut m = machine();
    let dir = m.hooked(".claude");
    // The hook's cyber goes away.
    fs::remove_file(&m.bin).unwrap();
    let d = m.load();
    assert_eq!(state_of(&d, "default"), RowState::Broken);
    let gaps = d.gaps();
    assert_eq!(gaps.len(), 1);
    assert_eq!(
        gaps[0].sentence,
        "default profile: the hook's cyber is gone"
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

/// The cyber hook in a project's settings file, naming `bin`.
fn copy(folder: &Path, name: &str, bin: &Path) -> PathBuf {
    let file = folder.join(".claude").join(name);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    hooks::install_file(&file, Agent::ClaudeCode, &bin.to_string_lossy()).unwrap();
    file
}

/// Gives every hook in `file` a timeout, which cyber's own entry doesn't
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
    let other = m.ws.join("../old/cyber");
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

    // An exact copy naming another cyber is still removable, and says so.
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
                file_hash: &cyber_core::hash(b"s1"),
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
    let linked = m.ws.join("../link/cyber");
    fs::create_dir_all(linked.parent().unwrap()).unwrap();
    symlink(&m.bin, &linked).unwrap();
    let elsewhere = m.ws.join("../elsewhere/cyber");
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
    // Another cyber is another binary.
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

// ---------------------------------------------------------------- coverage

/// The report as the doctor reads it, for the home `m` is.
fn measured(m: &Machine) -> coverage::Coverage {
    let index = Index::open(&m.home, false).ok();
    match coverage::measure(&m.cfg, index.as_ref(), &m.dirs, Duration::days(14), NOW) {
        Measure::Measured(cov) => cov,
        Measure::NotMeasured { why, .. } => panic!("not measured: {why:?}"),
    }
}

fn row_of<'a>(d: &'a Delivery, profile: &str) -> &'a delivery::Row {
    d.rows
        .iter()
        .find(|r| r.profile.as_deref() == Some(profile))
        .unwrap_or_else(|| panic!("no row for {profile}: {:#?}", d.rows))
}

#[test]
fn with_no_hook_log_and_no_record_the_window_is_not_open() {
    let m = machine();
    let dir = m.hooked(".claude");
    m.claude("a", &dir, ago(5));
    m.refresh();
    let d = m.load();
    let got = d.measured.as_ref().expect("the report was read");
    assert_eq!(got.rate, Rate::NotOpen);
    assert_eq!(got.rate.percent(), None);
    assert_eq!(d.rate(), Rate::NotOpen);
    assert!(got.misses.is_empty() && got.days.is_empty());
    assert_eq!(row_of(&d, "default").eligible, Some(0));
}

#[test]
fn with_no_rollup_the_report_is_not_read_and_the_rows_are_status_alls() {
    let m = machine();
    m.hooked(".claude");
    let d = m.load();
    assert_eq!(d.measured, None);
    assert_eq!(d.rate(), Rate::NotMeasured);
    let row = row_of(&d, "default");
    assert_eq!(
        (row.eligible, row.missed, row.last_covered),
        (None, None, None)
    );
    assert_eq!(d.gaps(), d.fallback);
}

#[test]
fn the_rows_are_the_reports_rows_one_to_one_with_their_counts() {
    let m = machine();
    let default = m.hooked(".claude");
    m.profile(".claude-new");
    m.open_window(48);
    for (i, delivered) in [true, true, false].into_iter().enumerate() {
        let id = format!("s{i}");
        let ts = ago(10 - i as i64);
        m.claude(&id, &default, ts);
        if delivered {
            m.line("claude-code", &id, ts, Outcome::Delivered);
        }
    }
    // A transcript outside every `projects` folder: the unknown profile.
    m.session(
        Tool::ClaudeCode,
        "odd",
        &m.user.join("custom/odd.jsonl"),
        ago(4),
    );
    m.refresh();

    let d = m.load();
    let cov = measured(&m);
    assert_eq!(d.rows.len(), cov.rows.len());
    for (row, want) in d.rows.iter().zip(&cov.rows) {
        assert_eq!(
            (row.agent, &row.dir, &row.file),
            (want.agent, &want.dir, &want.file)
        );
        assert_eq!(row.state, want.state);
        assert_eq!(row.eligible, want.eligible);
        assert_eq!(
            row.missed,
            want.eligible.zip(want.covered).map(|(e, c)| e - c)
        );
        assert_eq!(row.last_covered, want.last_covered);
    }
    let default_row = row_of(&d, "default");
    assert_eq!(
        (default_row.eligible, default_row.missed),
        (Some(3), Some(1))
    );
    assert_eq!(
        default_row.last_covered,
        Some(ago(9) + Duration::minutes(1))
    );
    assert_eq!(default_row.reader_dir, Some(default.join("projects")));
    assert_eq!(row_of(&d, "new").eligible, Some(0));
    let unknown = d.rows.iter().find(|r| r.state.is_none()).unwrap();
    assert_eq!((unknown.eligible, unknown.missed), (Some(1), Some(1)));
    assert_eq!((&unknown.dir, &unknown.reader_dir), (&None, &None));

    // The rate counts under 20 sessions as measuring; the misses and days
    // are the report's.
    let got = d.measured.as_ref().unwrap();
    assert_eq!(got.rate, Rate::Measuring(4));
    assert_eq!(got.misses, cov.misses);
    assert_eq!(got.days, cov.days);
    assert_eq!(got.gaps.len(), cov.open.len());
}

#[test]
fn twenty_sessions_make_a_share() {
    let m = machine();
    let dir = m.hooked(".claude");
    m.open_window(72);
    for i in 0..20 {
        let id = format!("s{i}");
        let ts = ago(60 - i);
        m.claude(&id, &dir, ts);
        if i != 7 {
            m.line("claude-code", &id, ts, Outcome::Delivered);
        }
    }
    m.refresh();
    let d = m.load();
    let rate = d.rate();
    assert_eq!(
        rate,
        Rate::Share {
            covered: 19,
            eligible: 20
        }
    );
    assert_eq!(rate.percent(), Some(95));
}

#[test]
fn a_gap_closes_once_the_hook_is_installed_while_the_rate_is_unchanged() {
    let m = machine();
    let dir = m.profile(".claude");
    m.open_window(100);
    for i in 0..3 {
        let id = format!("s{i}");
        let ts = ago(60 - i);
        m.claude(&id, &dir, ts);
        m.line("claude-code", &id, ts, Outcome::Delivered);
    }
    m.refresh();
    // The record says the hook was turned on; its file holds none.
    let record = serde_json::json!({
        "v": 1,
        "rows": [{
            "agent": "claude-code",
            "profile": "default",
            "file": dir.join("settings.json"),
            "state": "on",
            "at": ago(100)
                .format(&time::format_description::well_known::Rfc3339)
                .unwrap()
        }]
    });
    fs::write(
        m.home.join(hooks::RECORD_FILE),
        serde_json::to_string(&record).unwrap(),
    )
    .unwrap();

    let before = m.load();
    let gaps = before.gaps();
    assert_eq!(gaps.len(), 1, "{gaps:#?}");
    assert_eq!(gaps[0].row, format!("claude-code:{}", dir.display()));
    assert_eq!(
        gaps[0].command,
        Some(
            ["hooks", "install", "--agent", "claude-code"]
                .map(String::from)
                .to_vec()
        )
    );

    hooks::install_file(
        &hooks::claude_settings_path(&dir),
        Agent::ClaudeCode,
        &m.bin.to_string_lossy(),
    )
    .unwrap();
    let after = m.load();
    assert!(after.gaps().is_empty(), "{:#?}", after.gaps());
    assert_eq!(after.rate(), before.rate());
    assert_eq!(after.rate(), Rate::Measuring(3));
}

#[test]
fn a_never_hooked_missing_row_with_no_eligible_sessions_is_no_gap() {
    let m = machine();
    m.profile(".claude-new");
    m.open_window(48);
    m.refresh();
    let d = m.load();
    assert!(d.measured.is_some());
    assert_eq!(state_of(&d, "new"), RowState::Missing);
    assert!(d.gaps().is_empty(), "{:#?}", d.gaps());
}

#[test]
fn a_rollup_of_another_format_gives_the_fallback_gaps() {
    let m = machine();
    m.hooked(".claude");
    fs::remove_file(&m.bin).unwrap();
    m.open_window(48);
    m.refresh();
    // A newer or older cyber's rollup.
    let conn = rusqlite::Connection::open(m.home.join("rollup.sqlite")).unwrap();
    conn.pragma_update(None, "user_version", 9999).unwrap();
    drop(conn);
    let d = m.load();
    assert_eq!(d.measured, None);
    assert_eq!(d.rate(), Rate::NotMeasured);
    let gaps = d.gaps();
    assert_eq!(gaps.len(), 1, "{gaps:#?}");
    assert_eq!(
        gaps[0].sentence,
        "default profile: the hook's cyber is gone"
    );
    assert_eq!(gaps, d.fallback);
}

#[test]
fn with_a_readable_report_reaches_still_lists_cursor_and_counts_the_others() {
    let m = machine();
    let dir = m.hooked(".claude");
    let cursor = hooks::cursor_hooks_path(&m.dirs).unwrap();
    fs::create_dir_all(cursor.parent().unwrap()).unwrap();
    hooks::install_file(&cursor, Agent::Cursor, &m.bin.to_string_lossy()).unwrap();
    m.open_window(48);
    for (i, delivered) in [true, true, true, false].into_iter().enumerate() {
        let id = format!("s{i}");
        let ts = ago(10 - i as i64);
        m.claude(&id, &dir, ts);
        if delivered {
            m.line("claude-code", &id, ts, Outcome::Delivered);
        }
    }
    m.session(
        Tool::Cursor,
        "chat",
        &m.user.join(".cursor/chats/chat.db"),
        ago(3),
    );
    m.refresh();

    let d = m.load();
    assert!(d.measured.is_some());
    let got = reach::reaches(&d);
    let agents: Vec<&str> = got.iter().map(|r| &*r.agent.code).collect();
    assert_eq!(agents, ["cc", "cu"], "{got:#?}");
    let cc = &got[0];
    assert_eq!(
        cc.rate,
        Some(reach::Share {
            covered: 3,
            eligible: 4
        })
    );
    assert_eq!(cc.last_covered, Some(ago(8) + Duration::minutes(1)));
    // Cursor has no rate: its sessions are outside the target.
    assert_eq!((got[1].rate, got[1].last_covered), (None, None));

    let json = serde_json::to_value(&got).unwrap();
    assert_eq!(
        json[0]["rate"],
        serde_json::json!({"covered": 3, "eligible": 4})
    );
    assert_eq!(json[0]["last_covered"], "2026-12-08T04:01:00Z");
    assert!(json[1]["rate"].is_null() && json[1]["last_covered"].is_null());
    // Without the report both are null.
    let plain = machine();
    plain.hooked(".claude");
    let json = serde_json::to_value(reach::reaches(&plain.load())).unwrap();
    assert!(json[0]["rate"].is_null() && json[0]["last_covered"].is_null());
}

#[test]
fn of_session_gives_a_misss_reason_and_fix_and_a_covered_sessions_lines() {
    let m = machine();
    let dir = m.hooked(".claude");
    m.open_window(48);
    m.claude("ok", &dir, ago(10));
    m.line("claude-code", "ok", ago(10), Outcome::Delivered);
    m.claude("late", &dir, ago(9));
    m.claude("old", &dir, ago(24 * 20));
    m.refresh();
    let of = |id: &str| delivery::of_session(&m.home, &m.dirs, &m.cfg, id, NOW);

    let ok = of("ok").unwrap();
    assert_eq!(ok.lines.len(), 1);
    assert_eq!(ok.lines[0].outcome, Outcome::Delivered);
    assert_eq!(ok.lines[0].at, ago(10) + Duration::minutes(1));
    assert_eq!(ok.lines[0].source.as_deref(), Some("startup"));
    assert_eq!(
        (ok.lines[0].rules, ok.lines[0].notes, ok.lines[0].ms),
        (0, 0, 10)
    );
    assert_eq!((ok.reason, ok.fix), (None, None));

    let late = of("late").unwrap();
    assert!(late.lines.is_empty());
    assert_eq!(late.reason, Some(Reason::NoHookRun));
    let (text, command) = late.fix.unwrap();
    assert!(text.starts_with("check that claude-code loads"), "{text}");
    assert_eq!(command, None);

    // Before the window, and not in the rollup: nothing.
    assert_eq!(of("old"), None);
    assert_eq!(of("nobody"), None);
}

#[test]
fn of_session_for_an_unknown_profile_gives_its_text_and_no_command() {
    let m = machine();
    m.hooked(".claude");
    m.open_window(48);
    m.session(
        Tool::ClaudeCode,
        "odd",
        &m.user.join("custom/odd.jsonl"),
        ago(5),
    );
    m.refresh();
    let got = delivery::of_session(&m.home, &m.dirs, &m.cfg, "odd", NOW).unwrap();
    assert_eq!(got.reason, Some(Reason::NoHookRun));
    let (text, command) = got.fix.unwrap();
    assert!(
        text.starts_with("cyber can't tell which profile ran this session"),
        "{text}"
    );
    assert_eq!(command, None);
}

#[test]
fn of_session_in_a_folder_only_sessions_name_gives_the_config_dir_sentence() {
    let m = machine();
    m.open_window(48);
    let folder = m.user.join("work/claude");
    m.claude("named", &folder, ago(5));
    m.refresh();
    let got = delivery::of_session(&m.home, &m.dirs, &m.cfg, "named", NOW).unwrap();
    assert_eq!(got.reason, Some(Reason::NoHookInstalled));
    let (text, command) = got.fix.unwrap();
    assert_eq!(
        text,
        "run cyber hooks install --agent claude-code from a shell where CLAUDE_CONFIG_DIR is ~/work/claude"
    );
    assert_eq!(command, None);
}
