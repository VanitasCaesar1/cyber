use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::Value;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures");
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

struct Machine {
    _dir: tempfile::TempDir,
    home: PathBuf,
    project: PathBuf,
}

fn machine() -> Machine {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    let history = home.join(".claude/projects/-work-tern");
    fs::create_dir_all(&history).unwrap();
    fs::copy(
        format!("{FIXTURES}/claude-code/synthetic.jsonl"),
        history.join("synthetic.jsonl"),
    )
    .unwrap();
    let project = home.join("code/tern");
    fs::create_dir_all(project.join(".git")).unwrap();
    fs::create_dir_all(project.join("src")).unwrap();
    Machine {
        _dir: dir,
        home,
        project,
    }
}

fn env(cmd: &mut Command, home: &Path) {
    cmd.env_clear()
        .env("HOME", home)
        .env("CYBER_HOME", home.join(".cyber"))
        .env("CODEX_HOME", home.join(".codex"))
        .env("CLAUDE_CONFIG_DIR", home.join(".claude"))
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("PATH", "/usr/bin:/bin")
        .env("TZ", "UTC");
}

fn cyber(m: &Machine, dir: &Path, args: &[&str]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cyber"));
    env(&mut cmd, &m.home);
    cmd.args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn run_hook(m: &Machine, dir: &Path, command: &str, input: &Value) -> String {
    let mut cmd = Command::new("/bin/sh");
    env(&mut cmd, &m.home);
    let mut child = cmd
        .arg("-c")
        .arg(command)
        .current_dir(dir)
        .env("CLAUDE_PROJECT_DIR", dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", text(&out));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn session_start(file: &Path) -> Vec<String> {
    let v: Value = serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap();
    v["hooks"]["SessionStart"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["hooks"].as_array().unwrap().iter())
        .map(|h| h["command"].as_str().unwrap().to_owned())
        .collect()
}

const ENTRY: &str = "The entry note: every new agent session in this workspace reads";

#[test]
fn without_yes_it_prints_the_steps_and_writes_nothing() {
    let m = machine();
    let out = cyber(&m, &m.project.join("src"), &["setup", "--agent", "codex"]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    let root = m.project.display().to_string();
    assert!(
        said.contains(&format!(
            "cyber init --workspace {root} --notes-dir notes --entry-note 'notes/START HERE.md'"
        )),
        "{said}"
    );
    assert!(
        said.contains("cyber hooks install --all --agent codex --yes"),
        "{said}"
    );
    assert!(said.contains("cyber ingest"), "{said}");
    assert!(said.contains("It schedules nothing"), "{said}");
    assert!(!m.home.join(".cyber").exists());
    assert!(!m.home.join(".codex").exists());
    assert!(!m.project.join("notes").exists());
}

#[test]
fn codex_a_new_session_starts_with_the_block() {
    let m = machine();
    let out = cyber(&m, &m.project, &["setup", "--agent", "codex", "--yes"]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert!(said.contains("Ready. Start a new Codex session"), "{said}");
    assert!(said.contains("trust them"), "{said}");
    assert!(said.contains("cyber schedule install"), "{said}");
    assert!(m.project.join("notes/START HERE.md").is_file());
    assert!(m.home.join(".cyber/index.sqlite").is_file(), "ingest ran");
    assert!(!m.home.join("Library/LaunchAgents").exists());

    let commands = session_start(&m.home.join(".codex/hooks.json"));
    assert_eq!(commands.len(), 1, "{commands:?}");
    let input = serde_json::json!({
        "session_id": "019a0000-0000-7000-8000-000000000001",
        "hook_event_name": "SessionStart",
        "source": "startup",
        "cwd": m.project.join("src"),
        "model": "stub",
    });
    let printed = run_hook(&m, &m.project.join("src"), &commands[0], &input);
    assert!(printed.contains(ENTRY), "{printed}");

    let again = cyber(&m, &m.project, &["setup", "--agent", "codex", "--yes"]);
    assert_eq!(again.status.code(), Some(0), "{}", text(&again));
    assert!(!text(&again).contains("cyber init"), "{}", text(&again));
    assert_eq!(session_start(&m.home.join(".codex/hooks.json")).len(), 1);
}

#[test]
fn claude_code_a_new_session_starts_with_the_block() {
    let m = machine();
    let out = cyber(&m, &m.project, &["setup", "--yes"]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert!(
        said.contains("Ready. Start a new Claude Code session"),
        "{said}"
    );
    assert!(!m.project.join(".claude/settings.local.json").exists());
    let settings = m.home.join(".claude/settings.json");
    let commands = session_start(&settings);
    assert_eq!(commands.len(), 1, "{commands:?}");
    let input = serde_json::json!({
        "session_id": "11111111-2222-3333-4444-555555555555",
        "hook_event_name": "SessionStart",
        "source": "startup",
        "cwd": m.project,
    });
    let printed = run_hook(&m, &m.project, &commands[0], &input);
    assert!(printed.contains(ENTRY), "{printed}");

    let plugin = session_start(&Path::new(ROOT).join("plugin/hooks/hooks.json"));
    let quiet = run_hook(&m, &m.project, &plugin[0], &input);
    assert!(quiet.trim().is_empty(), "{quiet}");
}

#[test]
fn another_workspace_is_added_not_replaced() {
    let m = machine();
    assert!(cyber(&m, &m.project, &["setup", "--yes"]).status.success());
    let other = m.home.join("code/other");
    fs::create_dir_all(other.join(".git")).unwrap();
    let out = cyber(&m, &other, &["setup", "--agent", "codex", "--yes"]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert!(!said.contains("--force"), "{said}");
    assert!(other.join("notes").is_dir(), "{said}");
    assert!(m.project.join("notes").is_dir());
    let config = fs::read_to_string(m.home.join(".cyber/config.toml")).unwrap();
    assert_eq!(
        config
            .lines()
            .filter(|l| l.trim() == "[[workspaces]]")
            .count(),
        1,
        "{config}"
    );
    assert!(config.contains("code/other"), "{config}");
    assert!(m.home.join(".cyber/format.json").is_file());
}

fn cyber_in(m: &Machine, dir: &Path, args: &[&str], cyber_home: &Path) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cyber"));
    env(&mut cmd, &m.home);
    cmd.env("CYBER_HOME", cyber_home)
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn bin() -> String {
    fs::canonicalize(env!("CARGO_BIN_EXE_cyber"))
        .unwrap()
        .display()
        .to_string()
}

fn group(command: &str, edited: bool) -> Value {
    let hook = serde_json::json!({"type": "command", "command": command});
    if edited {
        serde_json::json!({"matcher": "startup", "hooks": [hook]})
    } else {
        serde_json::json!({"hooks": [hook]})
    }
}

fn write_groups(file: &Path, groups: &[Value]) {
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let v = serde_json::json!({"hooks": {"SessionStart": groups}});
    fs::write(file, serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

fn copies(m: &Machine, cyber_home: &Path) -> Vec<(String, Value)> {
    let out = cyber_in(
        m,
        &m.project,
        &["hooks", "status", "--all", "--json"],
        cyber_home,
    );
    assert!(out.status.success(), "{}", text(&out));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    v["copies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["command"].as_str().unwrap().to_owned(), c["why"].clone()))
        .collect()
}

fn history_only(m: &Machine, extra: &str) {
    let home = m.home.join(".cyber");
    fs::create_dir_all(&home).unwrap();
    fs::write(
        home.join("config.toml"),
        format!("exclude_roots = [{extra}]\n"),
    )
    .unwrap();
}

#[test]
fn setup_hooks_every_profile_and_removes_only_the_exact_workspace_copy() {
    let m = machine();
    let work = m.home.join(".claude-work");
    fs::create_dir_all(&work).unwrap();
    let rules_only = format!("{} hook session-start --rules-only", bin());
    write_groups(&work.join("settings.json"), &[group(&rules_only, false)]);
    fs::create_dir_all(m.home.join(".claude-backup")).unwrap();
    history_only(&m, "");

    let start = format!("{} hook session-start", bin());
    let pinned = format!("CYBER_HOME={} {start}", m.home.join(".cyber").display());
    let other_home = format!("CYBER_HOME=/elsewhere/.cyber {start}");
    let old = "/old/cyber hook session-start".to_owned();
    let both = format!("CYBER_HOME=/elsewhere/.cyber {old}");
    let local = m.project.join(".claude/settings.local.json");
    write_groups(
        &local,
        &[
            group(&start, false),
            group(&pinned, false),
            group(&start, true),
            group(&other_home, false),
            group(&old, true),
            group(&both, false),
        ],
    );
    write_groups(
        &m.project.join(".claude/settings.json"),
        &[group(&start, false)],
    );

    let out = cyber(&m, &m.project, &["setup", "--yes"]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert!(
        said.contains(
            "Ready. Start a new Claude Code session: in this workspace or any repository it serves"
        ),
        "{said}"
    );
    assert!(
        !said.contains("unless the agent's environment sets CYBER_HOME"),
        "{said}"
    );
    for profile in [m.home.join(".claude"), work.clone()] {
        let commands = session_start(&profile.join("settings.json"));
        assert_eq!(commands, [start.as_str()], "{}", profile.display());
    }
    assert!(!m.home.join(".claude-backup/settings.json").exists());

    let left = session_start(&local);
    assert_eq!(
        left,
        [start.clone(), other_home.clone(), old.clone(), both.clone()]
    );
    let listed = copies(&m, &m.home.join(".cyber"));
    let why = |command: &str| {
        listed
            .iter()
            .filter(|(c, _)| c == command)
            .map(|(_, w)| w.as_str().unwrap_or("none").to_owned())
            .collect::<Vec<_>>()
    };
    let mut start_whys = why(&start);
    start_whys.sort();
    assert_eq!(start_whys, ["edited", "elsewhere"], "{listed:?}");
    assert_eq!(why(&other_home), ["other-home"], "{listed:?}");
    assert_eq!(why(&old), ["other-binary"], "{listed:?}");
    assert_eq!(why(&both), ["other-home"], "{listed:?}");
}

#[test]
fn setup_keeps_the_workspace_copy_while_a_profile_is_excluded() {
    let m = machine();
    fs::create_dir_all(m.home.join(".claude-work2/projects")).unwrap();
    history_only(&m, "\"~/.claude-work2\"");
    let start = format!("{} hook session-start", bin());
    let local = m.project.join(".claude/settings.local.json");
    write_groups(&local, &[group(&start, false)]);

    let out = cyber(&m, &m.project, &["setup", "--yes"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(!m.home.join(".claude-work2/settings.json").exists());
    assert_eq!(session_start(&local), [start.as_str()]);
    let listed = copies(&m, &m.home.join(".cyber"));
    assert_eq!(listed, [(start.clone(), Value::from("profile-off"))]);

    let config = m.home.join(".cyber/config.toml");
    let lifted: String = fs::read_to_string(&config)
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with("exclude_roots"))
        .map(|l| format!("{l}\n"))
        .collect();
    fs::write(&config, lifted).unwrap();
    let out = cyber(&m, &m.project, &["setup", "--yes"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let after = fs::read_to_string(&local).unwrap();
    assert!(!after.contains("hook session-start"), "{after}");
}

#[test]
fn setup_for_codex_leaves_the_workspace_copy() {
    let m = machine();
    let start = format!("{} hook session-start", bin());
    let local = m.project.join(".claude/settings.local.json");
    write_groups(&local, &[group(&start, false)]);
    let out = cyber(&m, &m.project, &["setup", "--agent", "codex", "--yes"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert_eq!(session_start(&local), [start]);
    assert!(!m.home.join(".claude/settings.json").exists());
}

#[test]
fn setup_in_another_home_keeps_a_copy_pinned_to_it_and_says_so() {
    let m = machine();
    let other = m.home.join("elsewhere-home");
    let start = format!("{} hook session-start", bin());
    let pinned = format!("CYBER_HOME={} {start}", other.display());
    let local = m.project.join(".claude/settings.local.json");
    write_groups(&local, &[group(&pinned, false)]);
    let out = cyber_in(&m, &m.project, &["setup", "--yes"], &other);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert!(
        said.contains("unless the agent's environment sets CYBER_HOME"),
        "{said}"
    );
    assert_eq!(session_start(&local), [pinned.as_str()]);
    assert_eq!(copies(&m, &other), [(pinned, Value::from("pinned-home"))]);
}
