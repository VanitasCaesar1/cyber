#![allow(clippy::disallowed_methods)]

mod common;

use std::fs;

use cyber_core::config::{Config, Workspace};
use cyber_core::index::Index;
use cyber_view::status;
use time::macros::datetime;

#[test]
fn status_writes_nothing() {
    let env = common::env();
    fs::write(
        env.home.join("ingest-state.json"),
        r#"{"protocol":"CYBER_V1","last_ingest":"2026-11-08T11:50:00Z","files_seen":1,"files_indexed":1}"#,
    )
    .unwrap();
    let reports = env.workspace.join(".cyber").join("reports");
    fs::create_dir_all(&reports).unwrap();
    fs::write(reports.join("2026-11-07-dream.md"), "status: ok\n").unwrap();
    Index::open(&env.home, true).unwrap();

    let before = common::snapshot(env.dir.path());
    for _ in 0..2 {
        let cfg = Config::load_in(&env.home).unwrap();
        let ws = Workspace::load(&cfg).unwrap();
        let got = status::load(&cfg, &ws, datetime!(2026-11-08 12:00 UTC));
        assert_eq!(got.index_format, Some(2));
    }
    assert_eq!(common::snapshot(env.dir.path()), before);
}

#[test]
fn a_missing_index_is_not_created() {
    let env = common::env();
    let before = common::snapshot(env.dir.path());
    let cfg = Config::load_in(&env.home).unwrap();
    let ws = Workspace::load(&cfg).unwrap();
    assert_eq!(
        status::load(&cfg, &ws, datetime!(2026-11-08 12:00 UTC)).index_format,
        None
    );
    assert_eq!(common::snapshot(env.dir.path()), before);
    assert!(!env.home.join("index.sqlite").exists());
}

#[test]
fn the_panel_models_write_nothing() {
    use cyber_core::adapters::Role;
    use cyber_core::dream;
    use cyber_core::notes;
    use cyber_core::records::Verdict;
    use cyber_view::{brain, dreaming};
    use std::path::PathBuf;

    let env = common::env();
    common::note(&env, "brain/a.md", "# A\n\nsee [[B]]\n");
    common::note(&env, "brain/b.md", "# B\n\nold\n");
    let ws = common::workspace(&env);
    common::session(&ws, "s1", "a task", datetime!(2026-11-07 09:00 UTC));
    let id = common::ulid_at(1_794_139_200_000, 1);
    common::proposal(&ws, id, "brain/b.md", "old", "new", &[("s1", 0), ("s1", 5)]);
    let snapshot = notes::snapshot(&ws.root, id, &PathBuf::from("brain/b.md")).unwrap();
    let (before, after) = ("# B\n\nold\n", "# B\n\nnew\n");
    common::note(&env, "brain/b.md", after);
    common::receipt(
        &ws,
        common::ulid_at(1_794_139_200_001, 2),
        id,
        Verdict::Confirm,
        Some((
            &cyber_core::hash(before.as_bytes()),
            &cyber_core::hash(after.as_bytes()),
            snapshot,
        )),
    );
    common::report(&ws, "2026-11-08", &[id]);
    common::index_with(&env.home, "s1", &[(Role::User, "hello there")]);

    let snap = common::snapshot(env.dir.path());
    for _ in 0..2 {
        let history = dream::history(&ws).unwrap();
        let loaded = brain::load(&ws, &history);
        assert_eq!(loaded.rows.len(), 2);
        let runs = dreaming::load(&ws, &history).unwrap();
        assert!(!runs.runs.is_empty());
        Index::open(&env.home, false).unwrap();
    }
    assert_eq!(common::snapshot(env.dir.path()), snap);
}

#[test]
fn delivery_load_writes_nothing() {
    use cyber_core::hooks::{self, Agent, AgentDirs};
    use cyber_view::delivery;

    let env = common::env();
    let user = env.dir.path().join("u");
    let profile = user.join(".claude");
    fs::create_dir_all(profile.join("projects")).unwrap();
    let bin = env.dir.path().join("bin/cyber");
    fs::create_dir_all(bin.parent().unwrap()).unwrap();
    fs::write(&bin, "").unwrap();
    let bin_text = bin.to_string_lossy();
    hooks::install_file(
        &hooks::claude_settings_path(&profile),
        Agent::ClaudeCode,
        &bin_text,
    )
    .unwrap();
    hooks::install_file(
        &hooks::settings_path(&env.workspace),
        Agent::ClaudeCode,
        &bin_text,
    )
    .unwrap();
    fs::create_dir_all(user.join(".claude-old/projects")).unwrap();
    hooks::install_file(
        &hooks::claude_settings_path(&user.join(".claude-old")),
        Agent::ClaudeCode,
        "/gone/cyber",
    )
    .unwrap();
    Index::open(&env.home, true).unwrap();
    let dirs = AgentDirs {
        user_home: Some(user.clone()),
        claude_config_dir: None,
        codex_home: Some(user.join(".codex")),
    };

    let before = common::snapshot(env.dir.path());
    for _ in 0..2 {
        let cfg = Config::load_in(&env.home).unwrap();
        let got = delivery::load(
            &env.home,
            &dirs,
            &cfg,
            &bin,
            datetime!(2026-11-08 12:00 UTC),
        );
        assert!(got.rows.len() >= 2);
        assert!(!got.copies.is_empty());
        assert!(!got.gaps().is_empty());
    }
    assert_eq!(common::snapshot(env.dir.path()), before);
}

#[test]
fn delivery_load_creates_no_index_or_record() {
    use cyber_core::hooks::AgentDirs;
    use cyber_view::delivery;

    let env = common::env();
    let dirs = AgentDirs {
        user_home: Some(env.dir.path().join("u")),
        claude_config_dir: None,
        codex_home: None,
    };
    let before = common::snapshot(env.dir.path());
    let cfg = Config::load_in(&env.home).unwrap();
    let got = delivery::load(
        &env.home,
        &dirs,
        &cfg,
        &env.dir.path().join("cyber"),
        datetime!(2026-11-08 12:00 UTC),
    );
    assert!(got.rows.is_empty());
    assert_eq!(common::snapshot(env.dir.path()), before);
    assert!(!env.home.join("index.sqlite").exists());
    assert!(!env.home.join("installed-hooks.json").exists());
}

#[test]
fn the_coverage_report_and_of_session_write_nothing() {
    use cyber_core::adapters::Role;
    use cyber_core::hook_log::{self, Event, HookRun, Outcome};
    use cyber_core::hooks::AgentDirs;
    use cyber_view::delivery::{self, Rate};
    use time::{Duration, OffsetDateTime};

    let env = common::env();
    let at = OffsetDateTime::from_unix_timestamp(1_794_000_000).unwrap();
    let index = common::index_with(&env.home, "s1", &[(Role::User, "hello")]);
    cyber_core::rollup::refresh(&env.home, None, &index).unwrap();
    drop(index);
    let mut run = HookRun::new(
        at - Duration::hours(2),
        "claude-code",
        "opened",
        Event::Start,
    );
    run.outcome = Outcome::Empty;
    hook_log::append(&env.home, &run, true);
    let now = at + Duration::days(1);
    let dirs = AgentDirs {
        user_home: Some(env.dir.path().join("u")),
        claude_config_dir: None,
        codex_home: None,
    };

    let snapshot = || {
        let mut all = common::snapshot(env.dir.path());
        all.retain(|(path, ..)| {
            !path.to_string_lossy().ends_with("-shm") && !path.to_string_lossy().ends_with("-wal")
        });
        all
    };
    let before = snapshot();
    for _ in 0..2 {
        let cfg = Config::load_in(&env.home).unwrap();
        let bin = env.dir.path().join("cyber");
        let got = delivery::load(&env.home, &dirs, &cfg, &bin, now);
        let measured = got.measured.expect("the rollup was read");
        assert_eq!(measured.rate, Rate::Measuring(1));
        assert!(delivery::of_session(&env.home, &dirs, &cfg, "s1", now).is_some());
    }
    assert_eq!(snapshot(), before);
}
