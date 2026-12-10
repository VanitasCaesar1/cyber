//! The home rule's table, `fixtures/rename/home-rule.json`
//! (`docs/designs/rename.md`, The home). Each case builds a person's home
//! folder under a temporary `$HOME`, so the real `~/.hippo` and `~/.cyber`
//! are never read or written, and checks the folder the rule picks, why, and
//! what `doctor` warns about. The plugins' tests read the same file.

use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use hippo_core::names::{self, HomeRule, HomeWarning};
use serde_json::Value;

const TABLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/rename/home-rule.json"
);

/// Builds `folder` in the state a case names.
fn build(folder: &Path, state: &str, other: &Path) {
    let touch = |rel: &str| {
        let path = folder.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "x").unwrap();
    };
    match state {
        "absent" => {}
        "empty" => fs::create_dir_all(folder).unwrap(),
        "chips" => fs::create_dir_all(folder.join("chips")).unwrap(),
        "index" => touch("index.sqlite"),
        "guard-check" => {
            touch("guard/compiled.json");
            fs::create_dir_all(folder.join("accepted")).unwrap();
        }
        "machine" => touch("guard/machine.toml"),
        "config" => touch("config.toml"),
        "link-to-cyber" => symlink(other, folder).unwrap(),
        other => panic!("unknown folder state {other}"),
    }
}

fn rule(name: &str) -> HomeRule {
    match name {
        "cyber-home" => HomeRule::CyberHome,
        "hippo-home" => HomeRule::HippoHome,
        "set-up-hippo" => HomeRule::SetUpHippo,
        "new-install" => HomeRule::NewInstall,
        other => panic!("unknown rule {other}"),
    }
}

fn warning_kind(w: &HomeWarning) -> &'static str {
    match w {
        HomeWarning::BothSetUp { .. } => "both-set-up",
        HomeWarning::UnusedNotEmpty { .. } => "unused-not-empty",
        HomeWarning::VarsDiffer { .. } => "vars-differ",
    }
}

#[test]
fn the_table_holds() {
    let table: Value = serde_json::from_str(&fs::read_to_string(TABLE).unwrap()).unwrap();
    let cases = table["cases"].as_array().unwrap();
    assert!(cases.len() > 30, "the table is the proof; it shrank");
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let user = tmp.path();
        let hippo = user.join(".hippo");
        let cyber = user.join(".cyber");
        build(&cyber, case["cyber"].as_str().unwrap(), &hippo);
        build(&hippo, case["hippo"].as_str().unwrap(), Path::new(".cyber"));
        let at = |key: &str| {
            case[key]
                .as_str()
                .map(|v| v.replace("$HOME", user.to_str().unwrap()))
        };
        let (cyber_var, hippo_var) = (at("cyber_home"), at("hippo_home"));
        let (cyber_var, hippo_var) = (
            cyber_var.as_deref().map(OsStr::new),
            hippo_var.as_deref().map(OsStr::new),
        );

        let choice = names::home_choice(cyber_var, hippo_var, Some(user)).unwrap();
        let want = at("home").unwrap();
        assert_eq!(choice.path, Path::new(&want), "{name}: the home");
        assert_eq!(
            choice.rule,
            rule(case["rule"].as_str().unwrap()),
            "{name}: the rule"
        );
        assert_eq!(
            names::home(cyber_var, hippo_var, Some(user)),
            Some(choice.path.clone()),
            "{name}: home() is the choice's folder"
        );

        let mut got: Vec<&str> =
            names::home_warnings(cyber_var, hippo_var, Some(user), &choice.path)
                .iter()
                .map(warning_kind)
                .collect();
        let mut expect: Vec<&str> = case["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w.as_str().unwrap())
            .collect();
        got.sort_unstable();
        expect.sort_unstable();
        assert_eq!(got, expect, "{name}: the warnings");
    }
}

#[test]
fn asking_the_rule_changes_nothing_on_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let before = fs::read_dir(tmp.path()).unwrap().count();
    let choice = names::home_choice(None, None, Some(tmp.path())).unwrap();
    names::home_warnings(None, None, Some(tmp.path()), &choice.path);
    assert_eq!(choice.rule, HomeRule::NewInstall);
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), before);
    assert!(!tmp.path().join(".cyber").exists() && !tmp.path().join(".hippo").exists());
}

#[test]
fn no_variable_and_no_user_home_is_no_home() {
    assert_eq!(names::home_choice(None, None, None), None);
    assert_eq!(
        names::home(Some(OsStr::new("/h")), None, None),
        Some("/h".into())
    );
}
