//! Tests of installing everywhere. Every folder is synthetic, under a
//! temporary folder, and passed in through `AgentDirs`; no test reads or
//! sets the process's environment.

use std::os::unix::fs::{symlink, PermissionsExt};

use super::*;
use crate::hooks::{install_file, status_file};

/// A machine: a user's home with agents' folders, a cyber home, and the
/// binary the hooks name.
struct World {
    _tmp: tempfile::TempDir,
    base: PathBuf,
    user: PathBuf,
    home: PathBuf,
    bin: PathBuf,
    dirs: AgentDirs,
    cfg: Config,
}

fn world() -> World {
    let tmp = tempfile::tempdir().unwrap();
    let base = fs::canonicalize(tmp.path()).unwrap();
    let user = base.join("u");
    fs::create_dir_all(&user).unwrap();
    let home = user.join(".cyber");
    let bin = base.join("bin/cyber");
    fs::create_dir_all(bin.parent().unwrap()).unwrap();
    fs::write(&bin, "").unwrap();
    let dirs = AgentDirs {
        user_home: Some(user.clone()),
        claude_config_dir: None,
        codex_home: Some(user.join(".codex")),
    };
    let cfg = Config::defaults_in(&home);
    World {
        _tmp: tmp,
        base,
        user,
        home,
        bin,
        dirs,
        cfg,
    }
}

const NOW: &str = "2026-12-07T09:14:03Z";
const LATER: &str = "2026-12-08T10:00:00Z";

fn at(ts: &str) -> OffsetDateTime {
    OffsetDateTime::parse(ts, &time::format_description::well_known::Rfc3339).unwrap()
}

impl World {
    /// A Claude Code profile folder with a `projects` folder.
    fn profile(&self, name: &str) -> PathBuf {
        let dir = self.user.join(name);
        fs::create_dir_all(dir.join("projects")).unwrap();
        dir
    }

    fn install(&self, agents: &[RowAgent]) -> AllReport {
        self.install_at(agents, NOW)
    }

    fn install_at(&self, agents: &[RowAgent], now: &str) -> AllReport {
        let opts = AllOptions {
            agents: agents.to_vec(),
            ..AllOptions::default()
        };
        install_with(
            &self.home,
            &self.dirs,
            &self.cfg,
            Sources::default(),
            &opts,
            &self.bin,
            None,
            at(now),
        )
        .unwrap()
    }

    fn uninstall(&self, agents: &[RowAgent]) -> AllReport {
        let opts = AllOptions {
            agents: agents.to_vec(),
            ..AllOptions::default()
        };
        uninstall_with(
            &self.home,
            &self.dirs,
            &self.cfg,
            Sources::default(),
            &opts,
            at(LATER),
        )
        .unwrap()
    }

    fn status(&self) -> Vec<StatusRow> {
        status_all(&self.home, &self.dirs, &self.cfg)
    }

    fn state_of(&self, file: &Path) -> RowState {
        self.status()
            .into_iter()
            .find(|r| r.file.as_deref() == Some(file))
            .unwrap_or_else(|| panic!("no row for {}: {:#?}", file.display(), self.status()))
            .state
    }

    fn bin_text(&self) -> String {
        self.bin.to_string_lossy().into_owned()
    }
}

fn full(file: &Path) -> bool {
    status_file(file, Agent::ClaudeCode)
        .unwrap()
        .iter()
        .all(|(_, has)| *has)
}

// ---------------------------------------------------------------- binary

#[test]
fn a_stable_link_is_found_on_path_then_in_the_usual_folders() {
    let w = world();
    let real = w.base.join("Cellar/cyber/1.0.0/bin/cyber");
    fs::create_dir_all(real.parent().unwrap()).unwrap();
    fs::write(&real, "").unwrap();
    let on_path = w.base.join("path");
    fs::create_dir_all(&on_path).unwrap();
    symlink(&real, on_path.join("cyber")).unwrap();
    let path_var = Some(OsString::from(on_path.as_os_str()));
    assert_eq!(
        linked_binary_for(&real, path_var.clone(), Some(&w.user)),
        Some(on_path.join("cyber"))
    );

    // No PATH entry: ~/.local/bin before ~/.cargo/bin.
    for dir in [".local/bin", ".cargo/bin"] {
        fs::create_dir_all(w.user.join(dir)).unwrap();
        symlink(&real, w.user.join(dir).join("cyber")).unwrap();
    }
    assert_eq!(
        linked_binary_for(&real, None, Some(&w.user)),
        Some(w.user.join(".local/bin/cyber"))
    );
    // A link to another binary is not this one.
    let other = w.base.join("other");
    fs::write(&other, "").unwrap();
    assert_eq!(linked_binary_for(&other, path_var, Some(&w.user)), None);
}

#[test]
fn the_real_file_itself_counts_as_found() {
    let w = world();
    // `cargo install` and install.sh put the real file in a searched folder.
    let real = w.user.join(".cargo/bin/cyber");
    fs::create_dir_all(real.parent().unwrap()).unwrap();
    fs::write(&real, "").unwrap();
    assert_eq!(
        linked_binary_for(&real, None, Some(&w.user)),
        Some(real.clone())
    );
    let path_var = Some(OsString::from(real.parent().unwrap().as_os_str()));
    assert_eq!(linked_binary_for(&real, path_var, None), Some(real));
}

#[test]
fn a_recorded_link_is_kept_and_anything_else_warns() {
    let w = world();
    let real = w.bin.clone();
    let link = w.base.join("elsewhere/cyber");
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    symlink(&real, &link).unwrap();
    assert_eq!(chosen_from(&real, Some(link.clone())), (link, None));

    let warned = (
        real.clone(),
        Some(Warning::UnlinkedBinary { path: real.clone() }),
    );
    // The real path itself, as `init` records it: warned every time.
    assert_eq!(chosen_from(&real, Some(real.clone())), warned);
    // A link to another binary, a missing path, a relative one, none.
    let other = w.base.join("other");
    fs::write(&other, "").unwrap();
    let to_other = w.base.join("to-other");
    symlink(&other, &to_other).unwrap();
    assert_eq!(chosen_from(&real, Some(to_other)), warned);
    assert_eq!(chosen_from(&real, Some(w.base.join("gone"))), warned);
    assert_eq!(chosen_from(&real, Some(PathBuf::from("cyber"))), warned);
    assert_eq!(chosen_from(&real, None), warned);
}

// ---------------------------------------------------------------- record

#[test]
fn the_record_keeps_what_a_newer_engine_wrote() {
    let w = world();
    fs::create_dir_all(&w.home).unwrap();
    let text = r#"{"v": 1, "off_since": null, "later": {"x": 1}, "rows": [
      {"agent": "claude-code", "profile": "client", "file": "/u/.claude-client/settings.json",
       "state": "on", "at": "2026-12-07T09:14:03.120Z", "source": "app"},
      {"agent": "zed", "profile": null, "file": null, "state": "off", "by": "agent",
       "at": "2026-12-01T18:02:44.501Z"}
    ]}"#;
    fs::write(w.home.join(RECORD_FILE), text).unwrap();
    let record = read_installed(&w.home);
    assert_eq!(record.rows.len(), 2);
    assert_eq!(record.rows[1].agent, "zed");
    write_installed(&w.home, &record).unwrap();
    let again = read_installed(&w.home);
    assert_eq!(again, record);
    let raw: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(w.home.join(RECORD_FILE)).unwrap()).unwrap();
    assert_eq!(raw["later"]["x"], 1);
    assert_eq!(raw["rows"][0]["source"], "app");
    assert!(raw["rows"][0].get("by").is_none());

    // Missing or unreadable: nothing recorded.
    fs::write(w.home.join(RECORD_FILE), "not json").unwrap();
    assert_eq!(read_installed(&w.home), HookRecord::default());
    assert_eq!(read_installed(&w.base.join("none")), HookRecord::default());
}

// ---------------------------------------------------------------- status

#[test]
fn each_profile_reads_the_first_state_that_fits() {
    let w = world();
    let bin = w.bin_text();
    let installed = w.profile(".claude");
    install_file(&claude_settings_path(&installed), Agent::ClaudeCode, &bin).unwrap();
    let rules = w.profile(".claude-client");
    install_file(&claude_settings_path(&rules), Agent::ClaudeCodeUser, &bin).unwrap();
    let plugin = w.profile(".claude-work");
    fs::write(
        claude_settings_path(&plugin),
        r#"{"enabledPlugins": {"cyber@cyber": true}}"#,
    )
    .unwrap();
    let broken = w.profile(".claude-old");
    install_file(
        &claude_settings_path(&broken),
        Agent::ClaudeCode,
        w.base.join("gone/cyber").to_str().unwrap(),
    )
    .unwrap();
    let partly = w.profile(".claude-part");
    fs::write(
        claude_settings_path(&partly),
        format!(
            r#"{{"hooks": {{"SessionStart": [{{"hooks": [{{"type": "command", "command": "{bin} hook session-start"}}]}}]}}}}"#
        ),
    )
    .unwrap();
    let empty = w.user.join(".claude-backup");
    fs::create_dir_all(&empty).unwrap();

    let rows = w.status();
    let by_profile = |name: &str| {
        rows.iter()
            .find(|r| r.profile.as_deref() == Some(name))
            .unwrap()
    };
    assert_eq!(by_profile("default").state, RowState::Installed);
    assert_eq!(by_profile("client").state, RowState::RulesOnly);
    assert_eq!(by_profile("work").state, RowState::Plugin);
    assert_eq!(by_profile("old").state, RowState::Broken);
    assert_eq!(
        by_profile("old").notes,
        [RowNote::MissingProgram {
            path: w.base.join("gone/cyber")
        }]
    );
    assert_eq!(by_profile("part").state, RowState::Missing);
    assert_eq!(by_profile("part").notes, [RowNote::PartlyInstalled]);
    let backup = by_profile("backup");
    assert_eq!(backup.state, RowState::NotAProfile);
    assert_eq!(backup.file, None);
    assert_eq!(backup.dir.as_deref(), Some(empty.as_path()));
    // Each row's folder is canonical, and only Claude Code rows have a
    // profile.
    assert!(rows.iter().all(|r| r.agent == RowAgent::ClaudeCode));
    assert_eq!(
        by_profile("default").dir.as_deref(),
        Some(installed.as_path())
    );
    // Rows come in folder order.
    let dirs: Vec<_> = rows.iter().map(|r| r.dir.clone()).collect();
    let mut sorted = dirs.clone();
    sorted.sort();
    assert_eq!(dirs, sorted);
}

#[test]
fn an_excluded_profile_is_one_whose_projects_folder_is_excluded() {
    let mut w = world();
    let work = w.profile(".claude-work");
    let other = w.profile(".claude-other");
    let deeper = w.profile(".claude-deep");
    install_file(
        &claude_settings_path(&work),
        Agent::ClaudeCode,
        &w.bin_text(),
    )
    .unwrap();
    w.cfg.exclude_roots = vec![
        work.join("projects").to_string_lossy().into_owned(),
        deeper
            .join("projects/-u-one")
            .to_string_lossy()
            .into_owned(),
    ];
    let rows = w.status();
    let of = |dir: &Path| rows.iter().find(|r| r.dir.as_deref() == Some(dir)).unwrap();
    assert_eq!(of(&work).state, RowState::Excluded);
    assert_eq!(of(&work).notes, [RowNote::HookStillInstalled]);
    assert_eq!(of(&other).state, RowState::Missing);
    // One project inside a profile changes nothing.
    assert_eq!(of(&deeper).state, RowState::Missing);

    // install --all removes the excluded profile's entries and writes the
    // rest; the record keeps the excluded row as it was.
    let report = w.install(&[]);
    assert_eq!(report.removed, [claude_settings_path(&work)]);
    assert!(report.written.contains(&claude_settings_path(&other)));
    assert!(!full(&claude_settings_path(&work)));
    assert!(read_installed(&w.home)
        .row(RowAgent::ClaudeCode, Some(&claude_settings_path(&work)))
        .is_none());
    // A second run finds nothing to remove there.
    let again = w.install(&[]);
    assert!(again.skipped.contains(&Skipped {
        file: claude_settings_path(&work),
        why: SkipWhy::Excluded
    }));
}

// ---------------------------------------------------------------- install

#[test]
fn install_all_writes_replaces_and_then_changes_nothing() {
    let w = world();
    let fresh = w.profile(".claude");
    let rules = w.profile(".claude-client");
    install_file(
        &claude_settings_path(&rules),
        Agent::ClaudeCodeUser,
        &w.bin_text(),
    )
    .unwrap();
    fs::create_dir_all(w.user.join(".codex")).unwrap();
    fs::create_dir_all(w.user.join(".claude-backup")).unwrap();

    let report = w.install(&[]);
    let codex = w.user.join(".codex/hooks.json");
    assert_eq!(
        report.written,
        [claude_settings_path(&fresh), codex.clone()]
    );
    assert_eq!(report.replaced, [claude_settings_path(&rules)]);
    assert_eq!(
        report.skipped,
        [Skipped {
            file: w.user.join(".claude-backup"),
            why: SkipWhy::NotAProfile
        }]
    );
    assert!(full(&claude_settings_path(&rules)));
    // The rules-only entry is gone, not kept beside the full hook.
    assert!(
        status_file(&claude_settings_path(&rules), Agent::ClaudeCodeUser)
            .unwrap()
            .iter()
            .all(|(_, has)| !*has)
    );
    assert_eq!(read_bin_path(&w.home), Some(w.bin.clone()));
    let record = read_installed(&w.home);
    assert_eq!(record.rows.len(), 3);
    assert!(record
        .rows
        .iter()
        .all(|r| r.state == RecordState::On && r.at == at(NOW)));
    assert_eq!(
        record
            .row(RowAgent::ClaudeCode, Some(&claude_settings_path(&rules)))
            .unwrap()
            .profile
            .as_deref(),
        Some("client")
    );

    // Again, later: nothing changes, and each `on` keeps its time.
    let again = w.install_at(&[], LATER);
    assert!(again.written.is_empty() && again.replaced.is_empty());
    assert_eq!(again.unchanged.len(), 3);
    assert_eq!(read_installed(&w.home), record);
    assert!(w
        .status()
        .iter()
        .filter(|r| r.file.is_some())
        .all(|r| r.state == RowState::Installed && r.on_at == Some(at(NOW))));
}

#[test]
fn a_dry_run_writes_nothing() {
    let w = world();
    let profile = w.profile(".claude");
    let opts = AllOptions {
        dry_run: true,
        ..AllOptions::default()
    };
    let report = install_with(
        &w.home,
        &w.dirs,
        &w.cfg,
        Sources::default(),
        &opts,
        &w.bin,
        None,
        at(NOW),
    )
    .unwrap();
    assert_eq!(report.written, [claude_settings_path(&profile)]);
    assert!(!claude_settings_path(&profile).exists());
    assert!(!w.home.exists(), "no record, no bin-path, no home");
    let report =
        uninstall_with(&w.home, &w.dirs, &w.cfg, Sources::default(), &opts, at(NOW)).unwrap();
    assert_eq!(report.unchanged, [claude_settings_path(&profile)]);
    assert!(!w.home.exists());
}

#[test]
fn with_no_profile_claude_code_is_skipped_unless_named() {
    let w = world();
    let report = w.install(&[]);
    assert_eq!(
        report.skipped,
        [Skipped {
            file: w.user.join(".claude"),
            why: SkipWhy::NoFolder
        }]
    );
    assert!(!w.user.join(".claude").exists());
    // Codex's folder is missing too: --all alone leaves it.
    assert!(!w.user.join(".codex").exists());

    let report = w.install(&[RowAgent::ClaudeCode, RowAgent::Codex]);
    assert_eq!(
        report.written,
        [
            w.user.join(".claude/settings.json"),
            w.user.join(".codex/hooks.json")
        ]
    );
    assert!(full(&w.user.join(".claude/settings.json")));
}

#[test]
fn a_file_that_cannot_be_written_fails_the_run_after_the_others() {
    let w = world();
    let good = w.profile(".claude");
    let stuck = w.profile(".claude-stuck");
    fs::write(claude_settings_path(&stuck), "{}\n").unwrap();
    fs::set_permissions(&stuck, fs::Permissions::from_mode(0o500)).unwrap();
    let opts = AllOptions::default();
    let err = install_with(
        &w.home,
        &w.dirs,
        &w.cfg,
        Sources::default(),
        &opts,
        &w.bin,
        None,
        at(NOW),
    )
    .unwrap_err();
    fs::set_permissions(&stuck, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(
        err.to_string()
            .contains(&claude_settings_path(&stuck).display().to_string()),
        "{err}"
    );
    assert!(full(&claude_settings_path(&good)));
    let record = read_installed(&w.home);
    assert!(record
        .row(RowAgent::ClaudeCode, Some(&claude_settings_path(&good)))
        .is_some());
    assert!(record
        .row(RowAgent::ClaudeCode, Some(&claude_settings_path(&stuck)))
        .is_none());
}

#[test]
fn a_linked_settings_file_is_written_through_and_named_when_in_a_repository() {
    let w = world();
    let profile = w.profile(".claude");
    let dotfiles = w.base.join("dotfiles");
    fs::create_dir_all(dotfiles.join(".git")).unwrap();
    fs::create_dir_all(dotfiles.join("claude")).unwrap();
    let target = dotfiles.join("claude/settings.json");
    fs::write(&target, "{\"model\": \"x\"}\n").unwrap();
    symlink(&target, claude_settings_path(&profile)).unwrap();

    let report = w.install(&[]);
    assert!(fs::symlink_metadata(claude_settings_path(&profile))
        .unwrap()
        .file_type()
        .is_symlink());
    assert!(full(&target));
    assert!(fs::read_to_string(&target).unwrap().contains("\"model\""));
    assert!(report.warnings.contains(&Warning::SharedSettings {
        file: target.clone(),
        repository: dotfiles.clone()
    }));

    // A link outside any repository warns of nothing.
    let w2 = world();
    let p2 = w2.profile(".claude");
    let plain = w2.base.join("plain/settings.json");
    fs::create_dir_all(plain.parent().unwrap()).unwrap();
    fs::write(&plain, "{}\n").unwrap();
    symlink(&plain, claude_settings_path(&p2)).unwrap();
    let report = w2.install(&[]);
    assert!(!report
        .warnings
        .iter()
        .any(|w| matches!(w, Warning::SharedSettings { .. })));
}

#[test]
fn a_home_other_than_the_default_is_warned_of() {
    let mut w = world();
    // A set-up `~/.cyber` is the default home (the home rule), not `~/.cyber`.
    fs::create_dir_all(&w.home).unwrap();
    fs::write(w.home.join("config.toml"), "").unwrap();
    w.profile(".claude");
    assert!(w.install(&[]).warnings.is_empty());
    w.home = w.base.join("other-home");
    assert_eq!(
        w.install(&[]).warnings,
        [Warning::NonDefaultHome {
            home: w.base.join("other-home")
        }]
    );
}

// ---------------------------------------------------------------- uninstall

#[test]
fn uninstall_removes_hook_entries_and_leaves_the_guard() {
    let w = world();
    let profile = w.profile(".claude");
    let settings = claude_settings_path(&profile);
    let plan = crate::hooks::guard_plan(
        &settings,
        GuardAgent::ClaudeCode,
        &w.bin_text(),
        2000,
        false,
    )
    .unwrap();
    plan.apply().unwrap();
    w.install(&[]);
    let report = w.uninstall(&[]);
    assert_eq!(report.removed, std::slice::from_ref(&settings));
    assert_eq!(
        report.off,
        [
            RowRef {
                agent: RowAgent::OpenCode,
                profile: None,
                file: None
            },
            RowRef {
                agent: RowAgent::Dsh,
                profile: None,
                file: None
            }
        ]
    );
    assert!(!full(&settings));
    assert!(
        crate::hooks::guard_installed(&settings, GuardAgent::ClaudeCode)
            .unwrap()
            .is_some()
    );
    let record = read_installed(&w.home);
    assert_eq!(record.off_since, Some(at(LATER)));
    assert!(record
        .rows
        .iter()
        .all(|r| r.state == RecordState::Off && r.by.is_none()));
    assert_eq!(w.state_of(&settings), RowState::Off);

    // A plain install turns every row without `by` back on, the plugins'
    // too, and clears `off_since`.
    let back = w.install(&[]);
    assert_eq!(back.written, std::slice::from_ref(&settings));
    assert_eq!(back.turned_on.len(), 2);
    let record = read_installed(&w.home);
    assert_eq!(record.off_since, None);
    assert_eq!(record.rows.len(), 1);
    assert_eq!(w.state_of(&settings), RowState::Installed);
}

#[test]
fn no_to_one_agent_holds_until_that_agent_is_named() {
    let w = world();
    w.profile(".claude");
    fs::create_dir_all(w.user.join(".codex")).unwrap();
    let codex = w.user.join(".codex/hooks.json");
    w.install(&[]);
    let report = w.uninstall(&[RowAgent::Codex]);
    assert_eq!(report.removed, std::slice::from_ref(&codex));
    let row = read_installed(&w.home)
        .row(RowAgent::Codex, Some(&codex))
        .cloned()
        .unwrap();
    assert_eq!(
        (row.state, row.by.as_deref()),
        (RecordState::Off, Some("agent"))
    );
    assert_eq!(read_installed(&w.home).off_since, None);

    // A plain install keeps it off.
    let plain = w.install(&[]);
    assert_eq!(
        plain.kept_off,
        [RowRef {
            agent: RowAgent::Codex,
            profile: None,
            file: Some(codex.clone())
        }]
    );
    assert_eq!(w.state_of(&codex), RowState::Off);
    // Naming it turns it on.
    let named = w.install(&[RowAgent::Codex]);
    assert_eq!(named.written, std::slice::from_ref(&codex));
    assert_eq!(w.state_of(&codex), RowState::Installed);

    // OpenCode: no file; the no is recorded and listed, and naming it
    // clears it.
    let off = w.uninstall(&[RowAgent::OpenCode]);
    assert_eq!(off.off.len(), 1);
    assert!(off.removed.is_empty() && off.unchanged.is_empty());
    assert_eq!(w.install(&[]).kept_off.len(), 1);
    let opts = AllOptions {
        agents: vec![RowAgent::OpenCode],
        dry_run: true,
        ..AllOptions::default()
    };
    let dry = install_with(
        &w.home,
        &w.dirs,
        &w.cfg,
        Sources::default(),
        &opts,
        &w.bin,
        None,
        at(NOW),
    )
    .unwrap();
    assert_eq!(
        dry.turned_on,
        [RowRef {
            agent: RowAgent::OpenCode,
            profile: None,
            file: None
        }]
    );
}

#[test]
fn new_profiles_after_a_no_read_off_until_their_agent_is_on() {
    let w = world();
    w.profile(".claude");
    w.install(&[]);
    w.uninstall(&[]);
    w.install(&[RowAgent::ClaudeCode]);
    // Claude Code has an `on` row again: a new profile reads missing.
    let client = w.profile(".claude-client");
    assert_eq!(
        w.state_of(&claude_settings_path(&client)),
        RowState::Missing
    );
    // Gemini has no `on` row while `off_since` holds: a new one reads off.
    fs::create_dir_all(w.user.join(".gemini")).unwrap();
    let gemini = w.user.join(".gemini/settings.json");
    assert_eq!(w.state_of(&gemini), RowState::Off);

    // After a no to Claude Code alone, a new profile reads off.
    w.uninstall(&[RowAgent::ClaudeCode]);
    let x = w.profile(".claude-x");
    assert_eq!(w.state_of(&claude_settings_path(&x)), RowState::Off);
}

#[test]
fn an_off_profile_that_still_has_the_hook_and_the_plugin_says_both() {
    let w = world();
    let profile = w.profile(".claude");
    let settings = claude_settings_path(&profile);
    fs::write(&settings, r#"{"enabledPlugins": {"cyber@cyber": true}}"#).unwrap();
    w.install(&[]);
    w.uninstall(&[]);
    // Put back by hand.
    install_file(&settings, Agent::ClaudeCode, &w.bin_text()).unwrap();
    let row = w
        .status()
        .into_iter()
        .find(|r| r.file.as_deref() == Some(settings.as_path()))
        .unwrap();
    assert_eq!(row.state, RowState::Off);
    assert_eq!(
        row.notes,
        [RowNote::HookStillInstalled, RowNote::PluginStillOn]
    );
}

#[test]
fn plugin_profiles_are_those_that_enable_cybers_plugin() {
    let w = world();
    let on = w.profile(".claude");
    let other = w.profile(".claude-other");
    let no = w.profile(".claude-no");
    fs::write(
        claude_settings_path(&on),
        r#"{"enabledPlugins": {"cyber@cyber": true}}"#,
    )
    .unwrap();
    fs::write(
        claude_settings_path(&other),
        r#"{"enabledPlugins": {"cyber@other": true}}"#,
    )
    .unwrap();
    fs::write(
        claude_settings_path(&no),
        r#"{"enabledPlugins": {"cyber@cyber": false}}"#,
    )
    .unwrap();
    w.install(&[]);
    let opts = AllOptions {
        dry_run: true,
        ..AllOptions::default()
    };
    let report = uninstall_with(
        &w.home,
        &w.dirs,
        &w.cfg,
        Sources::default(),
        &opts,
        at(LATER),
    )
    .unwrap();
    assert_eq!(report.plugin_profiles, [on]);
}

#[test]
fn recorded_files_outside_todays_folders_are_still_found() {
    let mut w = world();
    // Installed while CLAUDE_CONFIG_DIR and CODEX_HOME named other folders.
    let work = w.base.join("work/claude");
    fs::create_dir_all(&work).unwrap();
    let codex_elsewhere = w.base.join("codex");
    fs::create_dir_all(&codex_elsewhere).unwrap();
    let guard = crate::hooks::guard_plan(
        &claude_settings_path(&work),
        GuardAgent::ClaudeCode,
        &w.bin_text(),
        2000,
        false,
    )
    .unwrap();
    guard.apply().unwrap();
    w.dirs.claude_config_dir = Some(work.clone());
    w.dirs.codex_home = Some(codex_elsewhere.clone());
    w.install(&[RowAgent::ClaudeCode, RowAgent::Codex]);
    assert!(full(&claude_settings_path(&work)));

    // Now with neither variable set, and the default Codex home present.
    w.dirs.claude_config_dir = None;
    w.dirs.codex_home = Some(w.user.join(".codex"));
    fs::create_dir_all(w.user.join(".codex")).unwrap();
    let rows = w.status();
    let codex: Vec<_> = rows.iter().filter(|r| r.agent == RowAgent::Codex).collect();
    assert_eq!(codex.len(), 2, "{rows:#?}");
    let codex_dirs: Vec<_> = codex.iter().map(|r| r.dir.clone().unwrap()).collect();
    assert!(codex_dirs.contains(&codex_elsewhere));
    assert!(codex_dirs.contains(&w.user.join(".codex")));
    assert!(rows
        .iter()
        .any(|r| r.dir.as_deref() == Some(work.as_path()) && r.state == RowState::Installed));

    let report = w.uninstall(&[]);
    assert!(report.removed.contains(&claude_settings_path(&work)));
    assert!(report.removed.contains(&codex_hooks_path(&codex_elsewhere)));
    assert!(!full(&claude_settings_path(&work)));
    assert!(
        crate::hooks::guard_installed(&claude_settings_path(&work), GuardAgent::ClaudeCode)
            .unwrap()
            .is_some()
    );
    assert_eq!(
        read_installed(&w.home)
            .row(RowAgent::ClaudeCode, Some(&claude_settings_path(&work)))
            .unwrap()
            .state,
        RecordState::Off
    );
}

#[test]
fn a_named_agent_gets_its_default_file_beside_recorded_ones() {
    let mut w = world();
    let elsewhere = w.base.join("codex");
    fs::create_dir_all(&elsewhere).unwrap();
    w.dirs.codex_home = Some(elsewhere.clone());
    w.install(&[RowAgent::Codex]);
    w.dirs.codex_home = Some(w.user.join(".codex"));
    assert!(!w.user.join(".codex").exists());

    // Not named: only the recorded file, and no ~/.codex.
    w.install(&[]);
    assert!(!w.user.join(".codex").exists());

    // Named: ~/.codex is created and hooked, the recorded file kept.
    let report = w.install(&[RowAgent::Codex]);
    let default = codex_hooks_path(&w.user.join(".codex"));
    assert!(report.written.contains(&default), "{report:#?}");
    assert!(report.unchanged.contains(&codex_hooks_path(&elsewhere)));
    assert_eq!(w.state_of(&default), RowState::Installed);
}

#[test]
fn the_report_and_rows_serialise_as_the_cli_surface_says() {
    let w = world();
    let profile = w.profile(".claude");
    w.install(&[]);
    let rows = w.status();
    let json = serde_json::to_value(&rows[0]).unwrap();
    assert_eq!(json["agent"], "claude-code");
    assert_eq!(json["profile"], "default");
    assert_eq!(json["state"], "installed");
    assert_eq!(json["dir"], profile.to_string_lossy().as_ref());
    assert!(json["on_at"]
        .as_str()
        .unwrap()
        .starts_with("2026-12-07T09:14:03"));
    let report = AllReport {
        v: 1,
        kept_off: vec![RowRef {
            agent: RowAgent::OpenCode,
            profile: None,
            file: None,
        }],
        skipped: vec![Skipped {
            file: PathBuf::from("/u/.claude-backup"),
            why: SkipWhy::NotAProfile,
        }],
        kept_copies: vec![KeptCopy {
            file: PathBuf::from("/s/.claude/settings.local.json"),
            event: "SessionStart".into(),
            command: "/b/cyber hook session-start".into(),
            why: Some(KeptWhy::OtherBinary),
            removable: false,
        }],
        warnings: vec![
            Warning::UnlinkedBinary {
                path: PathBuf::from("/c/cyber"),
            },
            Warning::SharedSettings {
                file: PathBuf::from("/d/settings.json"),
                repository: PathBuf::from("/d"),
            },
        ],
        ..AllReport::default()
    };
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["kept_off"][0]["agent"], "opencode");
    assert_eq!(json["skipped"][0]["why"], "not-a-profile");
    assert_eq!(json["kept_copies"][0]["why"], "other-binary");
    assert_eq!(json["warnings"][0]["kind"], "unlinked-binary");
    assert_eq!(json["warnings"][1]["repository"], "/d");
    assert_eq!(json["copies_unfinished"], false);
    let notes = serde_json::to_value([
        RowNote::PartlyInstalled,
        RowNote::MissingProgram {
            path: PathBuf::from("/x"),
        },
    ])
    .unwrap();
    assert_eq!(notes[0]["kind"], "partly-installed");
    assert_eq!(notes[1]["path"], "/x");
    assert_eq!(
        serde_json::to_value(RowState::RulesOnly).unwrap(),
        "rules-only"
    );
    assert_eq!(
        serde_json::to_value(RowState::NoPluginHook).unwrap(),
        "no-plugin-hook"
    );
}

#[test]
fn every_row_agent_names_its_files_and_every_guard_agent_its_row() {
    assert_eq!(
        RowAgent::ClaudeCode.file_agents(),
        [Agent::ClaudeCode, Agent::ClaudeCodeUser]
    );
    assert!(RowAgent::OpenCode.file_agents().is_empty());
    assert!(RowAgent::Dsh.file_agents().is_empty());
    for guard in GuardAgent::ALL {
        assert_eq!(RowAgent::from(guard).as_str(), guard.name());
    }
}

// ---------------------------------------------------------------- copies

impl World {
    fn run(&self, agents: &[RowAgent], yes: bool, dry_run: bool) -> AllReport {
        let opts = AllOptions {
            agents: agents.to_vec(),
            yes,
            dry_run,
        };
        install_with(
            &self.home,
            &self.dirs,
            &self.cfg,
            Sources::default(),
            &opts,
            &self.bin,
            None,
            at(NOW),
        )
        .unwrap()
    }

    /// A workspace whose `settings.local.json` holds cyber's three hooks as
    /// cyber wrote them before the user-level hook; returns that file.
    fn workspace_with_copy(&mut self) -> PathBuf {
        let ws = self.base.join("ws");
        fs::create_dir_all(&ws).unwrap();
        self.cfg.workspace = Some(ws.clone());
        let file = crate::hooks::settings_path(&ws);
        install_file(&file, Agent::ClaudeCode, &self.bin.to_string_lossy()).unwrap();
        file
    }
}

fn holds_cyber(file: &Path) -> bool {
    fs::read_to_string(file)
        .unwrap()
        .contains("hook session-start")
}

#[test]
fn only_a_confirmed_install_covering_claude_code_removes_the_workspace_copy() {
    let mut w = world();
    w.profile(".claude");
    let copy = w.workspace_with_copy();

    // Narrowed to another agent: left, and not listed.
    let codex = w.run(&[RowAgent::Codex], true, false);
    assert!(codex.removed_copies.is_empty() && codex.kept_copies.is_empty());
    assert!(holds_cyber(&copy));

    // Not confirmed: listed with no reason, and left.
    let asked = w.run(&[], false, false);
    assert!(asked.removed_copies.is_empty());
    assert_eq!(asked.kept_copies.len(), 3, "{asked:#?}");
    assert!(asked
        .kept_copies
        .iter()
        .all(|c| c.file == copy && c.why.is_none() && c.removable));
    assert!(holds_cyber(&copy));

    // A dry run lists what it would remove and writes nothing.
    let before = fs::read_to_string(&copy).unwrap();
    let dry = w.run(&[], false, true);
    assert_eq!(dry.removed_copies.len(), 3);
    assert_eq!(fs::read_to_string(&copy).unwrap(), before);

    // Confirmed: removed, and the profile has the full hook.
    let done = w.run(&[], true, false);
    let events: Vec<&str> = done
        .removed_copies
        .iter()
        .map(|c| c.event.as_str())
        .collect();
    assert_eq!(events, ["SessionStart", "UserPromptSubmit", "SessionEnd"]);
    assert!(!holds_cyber(&copy));
    assert!(holds_cyber(&w.user.join(".claude/settings.json")));
    assert!(w.run(&[], true, false).removed_copies.is_empty());
}

#[test]
fn the_workspace_copy_stays_while_a_profile_is_excluded() {
    let mut w = world();
    w.profile(".claude");
    let work = w.profile(".claude-work");
    let copy = w.workspace_with_copy();
    w.cfg.exclude_roots = vec![work.join("projects").to_string_lossy().into_owned()];
    let first = w.run(&[], true, false);
    assert!(first.removed_copies.is_empty());
    assert!(first
        .kept_copies
        .iter()
        .all(|c| c.why == Some(KeptWhy::ProfileOff)));
    assert!(holds_cyber(&copy));

    w.cfg.exclude_roots.clear();
    let second = w.run(&[], true, false);
    assert_eq!(second.removed_copies.len(), 3);
    assert!(!holds_cyber(&copy));
}

#[test]
fn a_failed_claude_code_write_removes_no_copy() {
    let mut w = world();
    // One profile is written, the other can't be: a copy serves both.
    let written = w.profile(".claude-work");
    let profile = w.profile(".claude");
    let copy = w.workspace_with_copy();
    let mut perms = fs::metadata(&profile).unwrap().permissions();
    perms.set_mode(0o555);
    fs::set_permissions(&profile, perms.clone()).unwrap();
    let opts = AllOptions {
        agents: Vec::new(),
        yes: true,
        dry_run: false,
    };
    let result = install_with(
        &w.home,
        &w.dirs,
        &w.cfg,
        Sources::default(),
        &opts,
        &w.bin,
        None,
        at(NOW),
    );
    perms.set_mode(0o755);
    fs::set_permissions(&profile, perms).unwrap();
    assert!(result.is_err());
    assert!(holds_cyber(&written.join("settings.json")));
    assert!(holds_cyber(&copy));
}

#[test]
fn an_uninstall_lists_the_copies_it_leaves() {
    let mut w = world();
    w.profile(".claude");
    let copy = w.workspace_with_copy();
    w.install(&[]);
    let report = w.uninstall(&[]);
    assert!(report.removed_copies.is_empty());
    assert_eq!(report.kept_copies.len(), 3, "{report:#?}");
    assert!(report
        .kept_copies
        .iter()
        .all(|c| c.file == copy && c.removable));
    assert!(holds_cyber(&copy));
}
