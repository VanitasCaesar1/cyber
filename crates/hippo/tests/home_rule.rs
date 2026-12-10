//! The home rule through the built binary (`docs/designs/rename.md`, The
//! home, and R2's tests). The table of cases is `tests/home_rule.rs` in
//! `hippo-core`; this file runs the commands that must leave the rule where
//! it was: a hook on an empty home, a guard check by a binary that reads only
//! `HIPPO_HOME`, and a stray file in `~/.cyber`. `HOME` is a temporary
//! folder in each, so the real `~/.hippo` and `~/.cyber` are never touched.

use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const MARKERS: [&str; 6] = [
    "CLAUDECODE",
    "CLAUDE_CODE_ENTRYPOINT",
    "CODEX_SANDBOX",
    "CODEX_THREAD_ID",
    "AI_AGENT",
    "AGENT",
];

/// Runs `hippo` with `HOME` = `home` and the home variables as given (neither
/// by default), with `stdin` fed to it.
fn hippo(home: &Path, vars: &[(&str, &Path)], args: &[&str], stdin: &str) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_hippo"));
    cmd.args(args)
        .current_dir(home)
        .env("HOME", home)
        .env_remove("CYBER_HOME")
        .env_remove("HIPPO_HOME")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("RUST_LOG")
        .env("CODEX_HOME", home.join("codex"))
        .env("PATH", "/usr/bin:/bin");
    for marker in MARKERS {
        cmd.env_remove(marker);
    }
    for (name, value) in vars {
        cmd.env(name, value);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(stdin.as_bytes()).unwrap();
    drop(input);
    child.wait_with_output().unwrap()
}

fn text(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// `hippo doctor`'s `home` row and its `home warning` rows.
fn home_rows(home: &Path, vars: &[(&str, &Path)]) -> Vec<String> {
    text(&hippo(home, vars, &["doctor"], ""))
        .lines()
        .filter(|l| l.starts_with("home | ") || l.starts_with("home warning | "))
        .map(str::to_owned)
        .collect()
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn a_new_install_is_at_cyber_and_says_why() {
    let tmp = tempfile::tempdir().unwrap();
    let rows = home_rows(tmp.path(), &[]);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        rows[0],
        "home | ok | ~/.cyber; chosen because a new install: no set-up ~/.hippo, so ~/.cyber"
    );
}

#[test]
fn a_hook_on_an_empty_home_creates_neither_config_nor_guard_rules() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let cwd = home.display().to_string();
    for hook in ["session-start", "prompt", "session-end"] {
        let input =
            format!(r#"{{"session_id":"s1","cwd":{cwd:?},"source":"startup","prompt":"fix it"}}"#);
        let out = hippo(home, &[], &["hook", hook], &input);
        assert_eq!(out.status.code(), Some(0), "{hook}");
        assert!(
            out.stdout.is_empty(),
            "{hook}: a hook with no config says nothing"
        );
    }
    for dir in [".cyber", ".hippo"] {
        assert!(!home.join(dir).join("config.toml").exists(), "{dir}");
        assert!(!home.join(dir).join("guard/machine.toml").exists(), "{dir}");
    }
    // And the rule is where it was.
    assert!(home_rows(home, &[])[0].contains("a new install"));
}

#[test]
fn a_guard_check_by_a_binary_that_reads_only_hippo_home_leaves_the_rule_on_cyber() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    // A new install: set up at ~/.cyber.
    write(&home.join(".cyber/config.toml"), "");
    // What 0.9.0 does on it: it reads HIPPO_HOME, else ~/.hippo, so its guard
    // check runs against ~/.hippo and writes its own files there.
    let payload = format!(
        r#"{{"session_id":"s1","transcript_path":"/t","cwd":{:?},"permission_mode":"default","hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{{"command":"ls"}}}}"#,
        home.display().to_string()
    );
    let old = home.join(".hippo");
    let out = hippo(
        home,
        &[("HIPPO_HOME", &old)],
        &["guard", "check", "--agent", "claude-code"],
        &payload,
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    // It wrote its own files into ~/.hippo, so the folder is no longer empty,
    // and none of them is a person's setup.
    assert!(old.join("guard/compiled.json").exists());
    assert!(!old.join("config.toml").exists());
    assert!(!old.join("guard/machine.toml").exists());
    // Without the variable, the rule still finds ~/.cyber.
    let rows = home_rows(home, &[]);
    assert!(
        rows[0].starts_with("home | ok | ~/.cyber; chosen because a new install"),
        "{rows:?}"
    );
}

#[test]
fn a_stray_file_in_cyber_leaves_an_upgrader_on_hippo() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    write(&home.join(".hippo/config.toml"), "");
    for stray in ["index.sqlite", "chips/craft.md", "guard/compiled.json"] {
        write(&home.join(".cyber").join(stray), "x");
        let rows = home_rows(home, &[]);
        assert!(
            rows[0].starts_with("home | ok | ~/.hippo; chosen because ~/.hippo is set up"),
            "{stray}: {rows:?}"
        );
        assert!(
            rows.iter().any(|r| r
                .starts_with("home warning | warn | ~/.cyber is not the home and is not empty")),
            "{stray}: {rows:?}"
        );
    }
    // A config.toml there is a second set-up home: still ~/.hippo, now with
    // the both-set-up warning.
    write(&home.join(".cyber/config.toml"), "");
    let rows = home_rows(home, &[]);
    assert!(rows[0].contains("~/.hippo is set up"), "{rows:?}");
    assert!(
        rows.iter().any(|r| r.contains("are both set up")),
        "{rows:?}"
    );
}

#[test]
fn cyber_home_wins_over_hippo_home_and_the_two_differing_warns() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let (one, two) = (home.join("one"), home.join("two"));
    write(&one.join("config.toml"), "");
    write(&two.join("config.toml"), "");
    let rows = home_rows(home, &[("CYBER_HOME", &one), ("HIPPO_HOME", &two)]);
    assert!(
        rows[0].contains("chosen because CYBER_HOME is set"),
        "{rows:?}"
    );
    assert!(
        rows.iter().any(|r| r.contains("CYBER_HOME wins")),
        "{rows:?}"
    );
    let rows = home_rows(home, &[("HIPPO_HOME", &two)]);
    assert!(
        rows[0].contains("chosen because HIPPO_HOME is set"),
        "{rows:?}"
    );
}
