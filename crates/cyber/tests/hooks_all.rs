//! `cyber hooks install|uninstall|status --all` through the binary, in a
//! scratch `HOME` with `CYBER_HOME` at its default, `~/.cyber`: the
//! environment variables a profile or Codex home comes from, a home with
//! no `config.toml`, exclusions read from the config, a file that can't be
//! written, project copies, and the binary path the hooks name. What
//! `install_all` decides row by row is `cyber_core::hooks`'s own tests.
//!
//! Design: docs/designs/coverage.md, "Installing everywhere".

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::Value;

const CYBER: &str = env!("CARGO_BIN_EXE_cyber");

struct Machine {
    _dir: tempfile::TempDir,
    /// `$HOME`, canonical.
    home: PathBuf,
}

impl Machine {
    fn new() -> Machine {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap().join("u");
        fs::create_dir_all(&home).unwrap();
        Machine { _dir: dir, home }
    }

    fn cyber_home(&self) -> PathBuf {
        self.home.join(".cyber")
    }

    /// A Claude Code profile: a folder holding `projects/`.
    fn profile(&self, name: &str) -> PathBuf {
        let dir = self.home.join(name);
        fs::create_dir_all(dir.join("projects")).unwrap();
        dir
    }

    fn config(&self, text: &str) {
        fs::create_dir_all(self.cyber_home()).unwrap();
        fs::write(self.cyber_home().join("config.toml"), text).unwrap();
    }

    /// `bin <args>` with `env` added to a clean environment.
    fn run_with(&self, bin: &Path, args: &[&str], env: &[(&str, &Path)]) -> Output {
        let mut cmd = Command::new(bin);
        cmd.env_clear()
            .env("HOME", &self.home)
            .env("CYBER_HOME", self.cyber_home())
            .env("PATH", "/usr/bin:/bin")
            .env("TZ", "UTC");
        for (k, v) in env {
            cmd.env(k, v);
        }
        cmd.args(args).current_dir(&self.home).stdin(Stdio::null());
        // A binary `copy_of_cyber` just wrote can be busy for a moment on
        // Linux: another test's child, forked while the copy's write handle
        // was open, holds it until it execs. Try again for up to a second.
        for _ in 0..50 {
            match cmd.output() {
                Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                    std::thread::sleep(std::time::Duration::from_millis(20))
                }
                out => return out.unwrap(),
            }
        }
        cmd.output().unwrap()
    }

    fn run(&self, args: &[&str]) -> Output {
        self.run_with(Path::new(CYBER), args, &[])
    }

    fn ok(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert!(out.status.success(), "{args:?}: {}", said(&out));
        String::from_utf8(out.stdout).unwrap()
    }

    fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.ok(args)).unwrap()
    }

    fn record(&self) -> Value {
        serde_json::from_str(
            &fs::read_to_string(self.cyber_home().join("installed-hooks.json")).unwrap(),
        )
        .unwrap()
    }
}

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn text(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

fn s(path: &Path) -> String {
    path.display().to_string()
}

/// The paths in a report's list.
fn paths(v: &Value, key: &str) -> Vec<String> {
    v[key]
        .as_array()
        .unwrap_or_else(|| panic!("{key} in {v}"))
        .iter()
        .map(|p| p.as_str().unwrap().to_owned())
        .collect()
}

/// The status row whose file (or folder) is `path`.
fn row<'a>(status: &'a Value, path: &Path) -> &'a Value {
    status["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["file"] == s(path) || (r["file"].is_null() && r["dir"] == s(path)))
        .unwrap_or_else(|| panic!("no row for {} in {status}", path.display()))
}

fn kinds(v: &Value) -> Vec<String> {
    v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["kind"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn before_init_a_dry_run_lists_the_profiles_and_creates_no_home() {
    let m = Machine::new();
    let claude = m.profile(".claude");
    let work = m.profile(".claude-work");
    fs::create_dir_all(m.home.join(".claude-backup")).unwrap();

    let v = m.json(&["hooks", "install", "--all", "--dry-run", "--json"]);
    assert_eq!(v["v"], 1);
    let written = paths(&v, "written");
    assert!(written.contains(&s(&claude.join("settings.json"))), "{v}");
    assert!(written.contains(&s(&work.join("settings.json"))), "{v}");
    assert_eq!(v["skipped"][0]["why"], "not-a-profile", "{v}");
    assert!(!m.cyber_home().exists(), "a dry run created the home");
    assert!(!claude.join("settings.json").exists());

    // A named agent's file is written before init too, its folder created.
    m.ok(&["hooks", "install", "--agent", "codex"]);
    assert!(text(&m.home.join(".codex/hooks.json")).contains("hook session-start --agent codex"));
}

#[test]
fn a_profile_hooked_through_claude_config_dir_is_removed_without_it() {
    let m = Machine::new();
    m.profile(".claude");
    let work = m.home.join("work/claude");
    fs::create_dir_all(&work).unwrap();
    let file = work.join("settings.json");
    fs::write(
        &file,
        r#"{"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "/x/cyber guard check --agent claude-code"}]}]}}"#,
    )
    .unwrap();

    let out = m.run_with(
        Path::new(CYBER),
        &["hooks", "install", "--all"],
        &[("CLAUDE_CONFIG_DIR", &work)],
    );
    assert!(out.status.success(), "{}", said(&out));
    assert!(
        text(&file).contains("hook session-start"),
        "{}",
        text(&file)
    );

    // Without the variable, the record still names the file.
    let out = m.ok(&["hooks", "uninstall", "--all"]);
    assert!(
        out.contains("removed     ~/work/claude/settings.json"),
        "{out}"
    );
    let after = text(&file);
    assert!(!after.contains("hook session-start"), "{after}");
    assert!(after.contains("guard check"), "the guard stays: {after}");
    let record = m.record();
    let rows = record["rows"].as_array().unwrap();
    let r = rows.iter().find(|r| r["file"] == s(&file)).unwrap();
    assert_eq!(r["state"], "off", "{record}");
}

#[test]
fn a_codex_home_from_the_environment_is_recorded_and_found_later() {
    let m = Machine::new();
    let other = m.home.join("codex2");
    fs::create_dir_all(&other).unwrap();
    let out = m.run_with(
        Path::new(CYBER),
        &["hooks", "install", "--agent", "codex"],
        &[("CODEX_HOME", &other)],
    );
    assert!(out.status.success(), "{}", said(&out));
    m.ok(&["hooks", "install", "--agent", "codex"]);

    let status = m.json(&["hooks", "status", "--all", "--json"]);
    let a = row(&status, &other.join("hooks.json"));
    let b = row(&status, &m.home.join(".codex/hooks.json"));
    assert_eq!(a["state"], "installed", "{status}");
    assert_eq!(b["state"], "installed", "{status}");
    assert_eq!(a["dir"], s(&other));
    assert_eq!(b["dir"], s(&m.home.join(".codex")));

    m.ok(&["hooks", "uninstall", "--all"]);
    assert!(!text(&other.join("hooks.json")).contains("hook session-start"));
}

#[test]
fn a_no_holds_for_folders_found_later() {
    let m = Machine::new();
    m.profile(".claude");
    m.ok(&["hooks", "uninstall", "--all"]);
    m.ok(&["hooks", "install", "--agent", "claude-code"]);
    let client = m.profile(".claude-client");
    fs::create_dir_all(m.home.join(".gemini")).unwrap();
    let status = m.json(&["hooks", "status", "--all", "--json"]);
    assert_eq!(
        row(&status, &client.join("settings.json"))["state"],
        "missing",
        "{status}"
    );
    assert_eq!(
        row(&status, &m.home.join(".gemini/settings.json"))["state"],
        "off",
        "{status}"
    );

    m.ok(&["hooks", "uninstall", "--agent", "claude-code"]);
    let client2 = m.profile(".claude-client2");
    let status = m.json(&["hooks", "status", "--all", "--json"]);
    assert_eq!(
        row(&status, &client2.join("settings.json"))["state"],
        "off",
        "{status}"
    );
}

#[test]
fn a_no_to_opencode_writes_no_file_and_install_turns_it_on() {
    let m = Machine::new();
    let v = m.json(&["hooks", "uninstall", "--agent", "opencode", "--json"]);
    assert_eq!(
        v["off"],
        serde_json::json!([{"agent": "opencode", "profile": null, "file": null}])
    );
    assert!(paths(&v, "removed").is_empty() && paths(&v, "unchanged").is_empty());
    let entries: Vec<_> = fs::read_dir(&m.home)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(entries, [".cyber"], "only the record is written");

    let v = m.json(&[
        "hooks",
        "install",
        "--agent",
        "opencode",
        "--dry-run",
        "--json",
    ]);
    assert_eq!(v["turned_on"][0]["agent"], "opencode", "{v}");
    let out = m.ok(&["hooks", "status", "--agent", "opencode"]);
    assert!(out.starts_with("opencode") && out.contains("off"), "{out}");
}

#[test]
fn profiles_that_enable_cybers_plugin_are_listed_and_noted() {
    let m = Machine::new();
    let claude = m.profile(".claude");
    let other = m.profile(".claude-other");
    let disabled = m.profile(".claude-disabled");
    let plugins = |dir: &Path, json: &str| {
        fs::write(
            dir.join("settings.json"),
            format!(r#"{{"enabledPlugins": {json}}}"#),
        )
        .unwrap();
    };
    plugins(&claude, r#"{"cyber@cyber": true}"#);
    plugins(&other, r#"{"cyber@other": true}"#);
    plugins(&disabled, r#"{"cyber@cyber": false}"#);
    m.ok(&["hooks", "install", "--all"]);

    let v = m.json(&["hooks", "uninstall", "--all", "--dry-run", "--json"]);
    assert_eq!(paths(&v, "plugin_profiles"), [s(&claude)], "{v}");

    // Off, with the hook put back by hand and the plugin on: both notes.
    let hooked = text(&claude.join("settings.json"));
    m.ok(&["hooks", "uninstall", "--all"]);
    fs::write(claude.join("settings.json"), hooked).unwrap();
    let status = m.json(&["hooks", "status", "--all", "--json"]);
    let r = row(&status, &claude.join("settings.json"));
    assert_eq!(r["state"], "off", "{status}");
    let notes: Vec<&str> = r["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["kind"].as_str().unwrap())
        .collect();
    assert!(
        notes.contains(&"hook-still-installed") && notes.contains(&"plugin-still-on"),
        "{r}"
    );
}

#[test]
fn a_settings_file_linked_into_a_repository_is_warned_of() {
    let m = Machine::new();
    let claude = m.profile(".claude");
    let dotfiles = m.home.join("dotfiles");
    fs::create_dir_all(dotfiles.join(".git")).unwrap();
    fs::create_dir_all(dotfiles.join("claude")).unwrap();
    fs::write(dotfiles.join("claude/settings.json"), "{}").unwrap();
    std::os::unix::fs::symlink(
        dotfiles.join("claude/settings.json"),
        claude.join("settings.json"),
    )
    .unwrap();
    let v = m.json(&["hooks", "install", "--all", "--dry-run", "--json"]);
    let shared: Vec<&Value> = v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|w| w["kind"] == "shared-settings")
        .collect();
    assert_eq!(shared.len(), 1, "{v}");
    assert_eq!(shared[0]["repository"], s(&dotfiles), "{v}");
    assert_eq!(shared[0]["file"], s(&dotfiles.join("claude/settings.json")));

    // A link outside any repository is no warning.
    let plain = m.home.join("plain");
    fs::create_dir_all(&plain).unwrap();
    fs::write(plain.join("settings.json"), "{}").unwrap();
    fs::remove_file(claude.join("settings.json")).unwrap();
    std::os::unix::fs::symlink(plain.join("settings.json"), claude.join("settings.json")).unwrap();
    let v = m.json(&["hooks", "install", "--all", "--dry-run", "--json"]);
    assert!(!kinds(&v).contains(&"shared-settings".to_owned()), "{v}");
}

#[test]
fn an_excluded_codex_gets_no_hook_and_loses_one_it_had() {
    let m = Machine::new();
    fs::create_dir_all(m.home.join(".codex")).unwrap();
    let file = m.home.join(".codex/hooks.json");
    m.config("exclude_roots = [\"~/.codex/sessions\"]\n");
    let v = m.json(&["hooks", "install", "--all", "--json"]);
    assert!(!file.exists(), "{v}");
    assert!(
        v["skipped"]
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k["why"] == "excluded" && k["file"].as_str().unwrap().contains("/.codex")),
        "{v}"
    );

    m.config("");
    m.ok(&["hooks", "install", "--agent", "codex"]);
    m.config("exclude_roots = [\"~/.codex/sessions\"]\n");
    let v = m.json(&["hooks", "install", "--all", "--json"]);
    assert_eq!(paths(&v, "removed"), [s(&file)], "{v}");
    assert!(!text(&file).contains("hook session-start"));
    let status = m.json(&["hooks", "status", "--all", "--json"]);
    assert_eq!(row(&status, &file)["state"], "excluded", "{status}");
}

#[test]
fn excluding_one_profiles_projects_leaves_the_others_hooked() {
    let m = Machine::new();
    let claude = m.profile(".claude");
    let work = m.profile(".claude-work");
    m.config(
        "exclude_roots = [\"~/.claude-work/projects\", \"~/.claude/projects/-w-one-project\"]\n",
    );
    m.ok(&["hooks", "install", "--all"]);
    let status = m.json(&["hooks", "status", "--all", "--json"]);
    assert_eq!(
        row(&status, &work.join("settings.json"))["state"],
        "excluded",
        "{status}"
    );
    assert!(!text(&work.join("settings.json")).contains("hook session-start"));
    // An entry for one project inside a profile changes nothing.
    assert_eq!(
        row(&status, &claude.join("settings.json"))["state"],
        "installed",
        "{status}"
    );

    // Lifting the exclusion: the profile reads missing until installed.
    m.config("");
    let status = m.json(&["hooks", "status", "--all", "--json"]);
    assert_eq!(
        row(&status, &work.join("settings.json"))["state"],
        "missing",
        "{status}"
    );
}

#[test]
fn a_settings_file_that_cannot_be_written_fails_the_run_after_the_others() {
    use std::os::unix::fs::PermissionsExt as _;
    let m = Machine::new();
    let claude = m.profile(".claude");
    let locked = m.profile(".claude-locked");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
    let out = m.run(&["hooks", "install", "--all"]);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(
        said(&out).contains(".claude-locked/settings.json"),
        "{}",
        said(&out)
    );
    assert!(text(&claude.join("settings.json")).contains("hook session-start"));
    let record = m.record();
    let rows = record["rows"].as_array().unwrap();
    assert!(
        !rows
            .iter()
            .any(|r| r["file"].as_str().unwrap_or("").contains(".claude-locked")),
        "{record}"
    );
}

#[test]
fn only_the_workspaces_own_exact_copy_goes_and_only_when_claude_code_is_covered() {
    let m = Machine::new();
    m.profile(".claude");
    let ws = m.home.join("ws");
    fs::create_dir_all(&ws).unwrap();
    m.config(&format!("workspace = \"{}\"\n", ws.display()));
    m.ok(&["hooks", "install", "--workspace", &s(&ws)]);
    let local = ws.join(".claude/settings.local.json");
    let shared = ws.join(".claude/settings.json");
    fs::copy(&local, &shared).unwrap();
    // A nested repository's copies are only listed for a folder a session
    // ran in; the workspace's own settings.json is enough here.

    // Narrowed to Codex: the copy stays, and isn't listed.
    let v = m.json(&["hooks", "install", "--agent", "codex", "--yes", "--json"]);
    assert!(v["removed_copies"].as_array().unwrap().is_empty(), "{v}");
    assert!(text(&local).contains("hook session-start"));

    // Without --yes and no terminal: listed, left, exit 0.
    let out = m.ok(&["hooks", "install", "--all"]);
    assert!(
        out.contains("(cyber hooks install --agent claude-code --yes removes it)"),
        "{out}"
    );
    assert!(text(&local).contains("hook session-start"));

    let v = m.json(&["hooks", "install", "--all", "--yes", "--json"]);
    let removed: Vec<&str> = v["removed_copies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["file"].as_str().unwrap())
        .collect();
    assert_eq!(removed, vec![s(&local).as_str(); 3], "{v}");
    assert!(!text(&local).contains("hook session-start"));
    assert!(v["kept_copies"]
        .as_array()
        .unwrap()
        .iter()
        .all(|c| c["file"] == s(&shared) && c["why"] == "elsewhere" && c["removable"] == false));
    assert!(text(&shared).contains("hook session-start"));

    let status = m.json(&["hooks", "status", "--all", "--json"]);
    assert_eq!(status["copies"], v["kept_copies"], "{status}");
}

#[test]
fn the_workspace_copy_stays_while_a_profile_is_excluded() {
    let m = Machine::new();
    m.profile(".claude");
    m.profile(".claude-work");
    let ws = m.home.join("ws");
    fs::create_dir_all(&ws).unwrap();
    let with = format!(
        "workspace = \"{}\"\nexclude_roots = [\"~/.claude-work\"]\n",
        ws.display()
    );
    m.config(&with);
    m.ok(&["hooks", "install", "--workspace", &s(&ws)]);
    let local = ws.join(".claude/settings.local.json");
    let v = m.json(&["hooks", "install", "--all", "--yes", "--json"]);
    assert!(v["removed_copies"].as_array().unwrap().is_empty(), "{v}");
    assert!(v["kept_copies"]
        .as_array()
        .unwrap()
        .iter()
        .all(|c| c["why"] == "profile-off"));
    assert!(text(&local).contains("hook session-start"));

    m.config(&format!("workspace = \"{}\"\n", ws.display()));
    m.ok(&["hooks", "install", "--all", "--yes"]);
    assert!(!text(&local).contains("hook session-start"));
}

// ---------------------------------------------------------------- binary

/// A copy of cyber at `<home>/<rel>/cyber`, the real file.
fn copy_of_cyber(m: &Machine, rel: &str) -> PathBuf {
    let dir = m.home.join(rel);
    fs::create_dir_all(&dir).unwrap();
    let bin = dir.join("cyber");
    fs::copy(CYBER, &bin).unwrap();
    bin
}

fn session_start_command(file: &Path) -> String {
    let v: Value = serde_json::from_str(&text(file)).unwrap();
    v["hooks"]["SessionStart"][0]["hooks"][0]["command"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn a_real_binary_in_the_usual_folders_is_stable_with_no_warning() {
    // `cargo install` puts the real file in ~/.cargo/bin; install.sh in
    // ~/.local/bin, and records it in bin-path.
    for rel in [".cargo/bin", ".local/bin"] {
        let m = Machine::new();
        let claude = m.profile(".claude");
        let bin = copy_of_cyber(&m, rel);
        fs::create_dir_all(m.cyber_home()).unwrap();
        fs::write(m.cyber_home().join("bin-path"), s(&bin)).unwrap();
        let out = m.run_with(
            &bin,
            &["hooks", "install", "--all", "--dry-run", "--json"],
            &[],
        );
        assert!(out.status.success(), "{}", said(&out));
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert!(
            !kinds(&v).contains(&"unlinked-binary".to_owned()),
            "{rel}: {v}"
        );
        let out = m.run_with(&bin, &["hooks", "install", "--all"], &[]);
        assert!(out.status.success(), "{}", said(&out));
        assert_eq!(
            session_start_command(&claude.join("settings.json")),
            format!("{} hook session-start", bin.display()),
            "{rel}"
        );
        assert_eq!(text(&m.cyber_home().join("bin-path")).trim(), s(&bin));
    }
}

#[test]
fn the_real_path_warns_on_every_run_and_replaces_another_binary() {
    let m = Machine::new();
    let claude = m.profile(".claude");
    let real = fs::canonicalize(CYBER).unwrap();
    // bin-path names another binary that exists.
    fs::create_dir_all(m.cyber_home()).unwrap();
    fs::write(m.cyber_home().join("bin-path"), "/bin/sh").unwrap();
    let v = m.json(&["hooks", "install", "--all", "--dry-run", "--json"]);
    assert_eq!(v["warnings"][0]["kind"], "unlinked-binary", "{v}");
    assert_eq!(v["warnings"][0]["path"], s(&real), "{v}");
    m.ok(&["hooks", "install", "--all"]);
    assert_eq!(
        session_start_command(&claude.join("settings.json")),
        format!("{} hook session-start", real.display())
    );
    assert_eq!(text(&m.cyber_home().join("bin-path")).trim(), s(&real));
    // bin-path now holds the real path itself: still a warning.
    let v = m.json(&["hooks", "install", "--all", "--dry-run", "--json"]);
    assert!(kinds(&v).contains(&"unlinked-binary".to_owned()), "{v}");
}

#[test]
fn a_recorded_link_outside_the_usual_folders_is_kept_by_every_writer() {
    let m = Machine::new();
    let claude = m.profile(".claude");
    let real = copy_of_cyber(&m, "opt/cyber-1.0");
    let link_dir = m.home.join("tools");
    fs::create_dir_all(&link_dir).unwrap();
    let link = link_dir.join("cyber");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    fs::create_dir_all(m.cyber_home()).unwrap();
    fs::write(m.cyber_home().join("bin-path"), s(&link)).unwrap();
    let bin_path = || text(&m.cyber_home().join("bin-path")).trim().to_owned();
    let ws = m.home.join("ws");
    fs::create_dir_all(&ws).unwrap();

    let run = |args: &[&str]| {
        let out = m.run_with(&real, args, &[]);
        assert!(out.status.success(), "{args:?}: {}", said(&out));
        String::from_utf8(out.stdout).unwrap()
    };
    let out = run(&[
        "init",
        "--workspace",
        &s(&ws),
        "--notes-dir",
        "notes",
        "--entry-note",
        "notes/START HERE.md",
    ]);
    assert!(!out.contains("versioned folder"), "{out}");
    assert_eq!(bin_path(), s(&link));

    run(&["guard", "install", "--agent", "claude", "--yes"]);
    assert!(
        text(&claude.join("settings.json")).contains(&format!("{} guard check", link.display())),
        "{}",
        text(&claude.join("settings.json"))
    );
    assert_eq!(bin_path(), s(&link));

    run(&["hooks", "install", "--workspace", &s(&ws), "--yes"]);
    assert_eq!(
        session_start_command(&ws.join(".claude/settings.local.json")),
        format!("{} hook session-start", link.display())
    );
    assert_eq!(bin_path(), s(&link));

    let out = m.run_with(
        &real,
        &["hooks", "install", "--all", "--dry-run", "--json"],
        &[],
    );
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(!kinds(&v).contains(&"unlinked-binary".to_owned()), "{v}");
}
