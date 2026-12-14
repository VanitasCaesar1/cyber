use std::path::Path;
use std::process::{Command, Output};

fn cyber(home: &Path, args: &[&str], marker: Option<&str>) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cyber"));
    cmd.args(["app"])
        .args(args)
        .env("HOME", home)
        .env("CYBER_HOME", home.join("cyber-home"))
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME")
        .env_remove("CYBER_BASE_URL")
        .stdin(std::process::Stdio::null());
    for name in cyber_core::accept::AGENT_MARKERS.map(|(name, _)| name) {
        cmd.env_remove(name);
    }
    if let Some(name) = marker {
        cmd.env(name, "1");
    }
    cmd.output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn help_lists_the_five_subcommands() {
    let home = tempfile::tempdir().unwrap();
    let out = cyber(home.path(), &["--help"], None);
    assert!(out.status.success());
    let help = text(&out.stdout);
    for name in ["install", "update", "rollback", "status", "uninstall"] {
        assert!(
            help.lines().any(|l| l.trim_start().starts_with(name)),
            "{name} is not in:\n{help}"
        );
    }
}

#[cfg(not(target_os = "macos"))]
#[test]
fn every_subcommand_says_the_app_is_for_macos_and_exits_1() {
    let home = tempfile::tempdir().unwrap();
    for args in [
        &["install"][..],
        &["install", "--version", "1.2.3", "--replace"],
        &["update"],
        &["update", "--version", "1.2.3"],
        &["rollback"],
        &["status"],
        &["uninstall"],
        &["uninstall", "--forget"],
    ] {
        let out = cyber(home.path(), args, None);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert_eq!(
            text(&out.stderr).trim(),
            "cyber app is for macOS: Cyber.app runs only there.",
            "{args:?}"
        );
        assert!(out.stdout.is_empty());
    }
    assert!(!home.path().join("cyber-home").exists());
}

#[cfg(target_os = "macos")]
#[test]
fn the_four_commands_that_change_the_mac_are_refused_under_an_agent_marker() {
    let home = tempfile::tempdir().unwrap();
    for marker in ["CLAUDECODE", "CODEX_THREAD_ID", "AI_AGENT"] {
        for sub in ["install", "update", "rollback", "uninstall"] {
            let out = cyber(home.path(), &[sub], Some(marker));
            assert_eq!(out.status.code(), Some(1), "{sub} under {marker}");
            let err = text(&out.stderr);
            assert!(
                err.contains(&format!("cyber app {sub} is for the person, not an agent")),
                "{err}"
            );
            assert!(err.contains(&format!("{marker} is set")), "{err}");
            assert!(err.contains("Nothing was changed."), "{err}");
            assert!(out.stdout.is_empty());
        }
    }
    let out = cyber(home.path(), &["uninstall", "--forget"], Some("CLAUDECODE"));
    assert_eq!(out.status.code(), Some(1));
    assert!(std::fs::read_dir(home.path()).unwrap().next().is_none());
}

#[cfg(target_os = "macos")]
#[test]
fn status_is_not_refused_under_an_agent_marker() {
    if Path::new("/Applications/Cyber.app").exists()
        || Path::new("/Applications/.cyber-staging").exists()
    {
        return;
    }
    let home = tempfile::tempdir().unwrap();
    let out = cyber(home.path(), &["status"], Some("CLAUDECODE"));
    assert!(out.status.success(), "{}", text(&out.stderr));
    let lines = text(&out.stdout);
    assert!(
        lines.starts_with("app: not installed\nowner: none\n"),
        "{lines}"
    );
    assert!(!text(&out.stderr).contains("for the person"));
    assert!(!home.path().join("cyber-home").exists());
}

#[cfg(target_os = "macos")]
#[test]
fn a_version_that_is_not_three_numbers_is_refused_before_anything_is_touched() {
    let home = tempfile::tempdir().unwrap();
    for sub in ["install", "update"] {
        for bad in ["x.y", "1.2", "../1.2.3"] {
            let out = cyber(home.path(), &[sub, "--version", bad], None);
            assert_eq!(out.status.code(), Some(1), "{sub} {bad}");
            assert_eq!(text(&out.stderr).trim(), format!("{bad} is not a version."));
            assert!(out.stdout.is_empty());
        }
    }
    assert!(!home.path().join("cyber-home").exists());
}
