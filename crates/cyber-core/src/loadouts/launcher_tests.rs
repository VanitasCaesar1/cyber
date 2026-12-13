use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt as _};
use std::path::Path;

use super::*;
use crate::hooks::RowAgent;

fn vars<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
    move |key| {
        pairs
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| (*v).to_owned())
    }
}

fn hash() -> String {
    "0123456789abcdef".repeat(4)
}

#[test]
fn the_variables_count_when_the_launcher_is_the_parent() {
    let h = hash();
    let env = [
        (LAUNCHED_VAR, "4242"),
        (LOADOUT_VAR, "web"),
        (HASH_VAR, h.as_str()),
        (VIA_VAR, "project"),
    ];
    let got = launched_from_env(vars(&env), Some(4242), || panic!("no need to look further"));
    assert_eq!(
        got,
        Some(Launched {
            loadout: "web".into(),
            hash: h,
            via: crate::hook_log::LoggedLoadoutVia::Project,
        })
    );
}

#[test]
fn the_variables_count_when_the_launcher_is_the_grandparent() {
    let h = hash();
    let env = [
        (LAUNCHED_VAR, "4242"),
        (LOADOUT_VAR, "web"),
        (HASH_VAR, h.as_str()),
        (VIA_VAR, "flag"),
    ];
    assert!(launched_from_env(vars(&env), Some(77), || Some(4242)).is_some());
}

#[test]
fn the_variables_are_ignored_when_the_launcher_is_neither() {
    let h = hash();
    let env = [
        (LAUNCHED_VAR, "4242"),
        (LOADOUT_VAR, "web"),
        (HASH_VAR, h.as_str()),
        (VIA_VAR, "flag"),
    ];
    assert_eq!(launched_from_env(vars(&env), Some(77), || Some(88)), None);
    assert_eq!(launched_from_env(vars(&env), Some(77), || None), None);
    assert_eq!(launched_from_env(vars(&env), None, || Some(4242)), None);
}

#[test]
fn a_missing_or_malformed_variable_gives_no_loadout() {
    let h = hash();
    let good = [
        (LAUNCHED_VAR, "9"),
        (LOADOUT_VAR, "web"),
        (HASH_VAR, h.as_str()),
        (VIA_VAR, "flag"),
    ];
    assert!(launched_from_env(vars(&good), Some(9), || None).is_some());
    for broken in [
        [
            (LAUNCHED_VAR, "9"),
            (LOADOUT_VAR, "web"),
            (HASH_VAR, h.as_str()),
        ]
        .to_vec(),
        [
            (LAUNCHED_VAR, "9"),
            (LOADOUT_VAR, "Web Site"),
            (HASH_VAR, h.as_str()),
            (VIA_VAR, "flag"),
        ]
        .to_vec(),
        [
            (LAUNCHED_VAR, "9"),
            (LOADOUT_VAR, "web"),
            (HASH_VAR, "nothex"),
            (VIA_VAR, "flag"),
        ]
        .to_vec(),
        [
            (LAUNCHED_VAR, "9"),
            (LOADOUT_VAR, "web"),
            (HASH_VAR, h.as_str()),
            (VIA_VAR, "apply"),
        ]
        .to_vec(),
        [
            (LAUNCHED_VAR, "nine"),
            (LOADOUT_VAR, "web"),
            (HASH_VAR, h.as_str()),
            (VIA_VAR, "flag"),
        ]
        .to_vec(),
    ] {
        assert_eq!(launched_from_env(vars(&broken), Some(9), || None), None);
    }
}

#[test]
fn a_process_has_a_parent_we_can_read() {
    let me = std::process::id();
    let parent = parent_of(me).expect("this process has a parent");
    assert_eq!(parent, std::os::unix::process::parent_id());
    assert_eq!(parent_of(u32::MAX - 1), None);
}

#[test]
fn codex_versions_read_from_the_version_line() {
    let v = |l: &str| parse_codex_line(l).map(|v| v.to_string());
    assert_eq!(v("codex-cli 0.177.3").as_deref(), Some("0.177.3"));
    assert_eq!(v("codex-cli 0.176.0-alpha.2").as_deref(), Some("0.176.0"));
    assert_eq!(v("0.175.0").as_deref(), Some("0.175.0"));
    assert_eq!(v("codex-cli"), None);
    assert_eq!(v("codex-cli 0.177"), None);
    assert_eq!(v("codex-cli 0.177.3.1"), None);
    assert!(parse_codex_line("codex-cli 0.177.2").unwrap() < MIN_CODEX);
    assert!(parse_codex_line("codex-cli 0.177.3").unwrap() >= MIN_CODEX);
}

fn script(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn the_real_agent_is_the_first_executable_that_is_not_cyber() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let cyber = base.join("one/cyber");
    script(&cyber);
    symlink(&cyber, base.join("one/claude")).unwrap();
    fs::create_dir_all(base.join("two")).unwrap();
    fs::write(base.join("two/claude"), "not executable").unwrap();
    script(&base.join("three/claude"));
    let path = format!(
        "{}:{}:{}",
        base.join("one").display(),
        base.join("two").display(),
        base.join("three").display()
    );
    assert_eq!(
        find_agent(Program::Claude, &path, Some(&cyber)),
        Some(base.join("three/claude"))
    );
    assert_eq!(
        find_agent(Program::Claude, &path, None),
        Some(base.join("one/claude"))
    );
    let only_cyber = base.join("one").display().to_string();
    assert_eq!(find_agent(Program::Claude, &only_cyber, Some(&cyber)), None);
    assert_eq!(find_agent(Program::Codex, &path, Some(&cyber)), None);
}

const CLAUDE_LISTING: &str = "- alpha: Does alpha things\n- plugin:beta: Beta from a plugin\n- gamma\n- delta:\n  a wrapped line\n- epsilon: Has: a colon\nsome other text\n";

#[test]
fn claude_names_come_from_each_dash_line_up_to_the_first_colon_and_space() {
    assert_eq!(
        claude_names(CLAUDE_LISTING),
        ["alpha", "plugin:beta", "gamma", "delta", "epsilon"]
    );
}

#[test]
fn codex_names_come_from_the_file_path_when_there_is_one() {
    let body = "\n## Skills\n- not a skill row: here\n### Skill roots\n- `r1` = `/h/.agents/skills`\n### Available skills\n- one: (file: r1/one/SKILL.md)\n- named: desc (file: r1/folder-name/SKILL.md)\n- bare: no file\n- nested: (file: r1/synced/abc/SKILL.md)\n";
    assert_eq!(codex_names(body), ["one", "folder-name", "bare", "abc"]);
}

#[test]
fn codex_plugin_entries_keep_their_namespaced_name_and_duplicates_stay_listed() {
    let body = "### Skill roots\n- `r1` = `/h/.agents/skills`\n- `r2` = `/h/.codex/plugins/cache/m/p/1/skills`\n### Available skills\n- pdf: (file: r1/pdf/SKILL.md)\n- p:pdf: About it (file: r2/pdf/SKILL.md)\n- pdf: (file: r1/synced/abc/pdf/SKILL.md)\n";
    assert_eq!(codex_names(body), ["pdf", "p:pdf", "pdf"]);
    let resolved = Resolved {
        loadout: "web".into(),
        agent: RowAgent::Codex,
        profile: "codex".into(),
        on: vec!["keep".into()],
        hidden: vec!["pdf".into()],
        visible: vec![("p:pdf".into(), crate::skills::Why::Plugin)],
        missing: Vec::new(),
        bytes_before: 0,
        bytes_after: 0,
        hash: hash(),
        installed: Vec::new(),
        plugin_dir: None,
        unhide: Vec::new(),
    };
    let namespaced_only = vec!["keep".to_owned(), "p:pdf".to_owned()];
    assert_eq!(compare(&resolved, namespaced_only).result, Outcome::Pass);
    let leaked = vec!["keep".to_owned(), "pdf".to_owned(), "pdf".to_owned()];
    let got = compare(&resolved, leaked);
    assert_eq!(got.result, Outcome::Mismatch);
    assert_eq!(got.unexpected, ["pdf"]);
}

fn write_transcript(dir: &Path, lines: &[&str]) -> std::path::PathBuf {
    let path = dir.join("session.jsonl");
    fs::write(&path, lines.join("\n") + "\n").unwrap();
    path
}

#[test]
fn a_claude_listing_is_read_from_the_attachment_record_or_a_bare_one() {
    let dir = tempfile::tempdir().unwrap();
    let nested = serde_json::json!({
        "type": "attachment",
        "attachment": {"type": "skill_listing", "content": "- a: x\n- b: y\n"},
    })
    .to_string();
    let bare = serde_json::json!({"type": "skill_listing", "content": "- c: x\n"}).to_string();
    let other = serde_json::json!({"type": "user", "message": "skill_listing"}).to_string();
    let nested_file = write_transcript(dir.path(), &[&other, &nested, &bare]);
    assert_eq!(
        listing(RowAgent::ClaudeCode, &nested_file).unwrap(),
        ["a", "b"]
    );
    let bare_file = write_transcript(dir.path(), &[&other, &bare]);
    assert_eq!(listing(RowAgent::ClaudeCode, &bare_file).unwrap(), ["c"]);
}

#[test]
fn a_codex_listing_is_read_wherever_host_skills_sits() {
    let dir = tempfile::tempdir().unwrap();
    let body =
        "### Available skills\n- one: (file: r0/one/SKILL.md)\n- two: (file: r0/two/SKILL.md)\n";
    let state = serde_json::json!({
        "type": "turn_context",
        "payload": {"state": {"host_skills": {"body": body, "includeInstructions": true}}},
    })
    .to_string();
    let file = write_transcript(dir.path(), &[&state]);
    assert_eq!(listing(RowAgent::Codex, &file).unwrap(), ["one", "two"]);
}

#[test]
fn a_transcript_without_a_listing_or_with_a_shape_we_do_not_know_is_unreadable() {
    let dir = tempfile::tempdir().unwrap();
    let file = write_transcript(
        dir.path(),
        &[
            r#"{"type":"user"}"#,
            r#"{"type":"attachment","attachment":{"type":"skill_listing","names":["x"]}}"#,
            "not json skill_listing",
        ],
    );
    let why = listing(RowAgent::ClaudeCode, &file).unwrap_err();
    assert!(why.contains("skill_listing"), "{why}");
    let why = listing(RowAgent::Codex, &file).unwrap_err();
    assert!(why.contains("host_skills"), "{why}");
    let missing = dir.path().join("gone.jsonl");
    assert!(listing(RowAgent::ClaudeCode, &missing)
        .unwrap_err()
        .contains("can't be read"));
}

fn resolved() -> Resolved {
    Resolved {
        loadout: "web".into(),
        agent: RowAgent::ClaudeCode,
        profile: "default".into(),
        on: vec!["keep-a".into(), "keep-b".into()],
        hidden: vec!["hide-a".into(), "hide-b".into()],
        visible: Vec::new(),
        missing: Vec::new(),
        bytes_before: 0,
        bytes_after: 0,
        hash: "h".into(),
        installed: Vec::new(),
        plugin_dir: None,
        unhide: Vec::new(),
    }
}

#[test]
fn compare_passes_when_every_kept_skill_is_listed_and_every_hidden_one_is_not() {
    let listed = vec![
        "keep-a".to_owned(),
        "keep-b".to_owned(),
        "plugin:x".to_owned(),
    ];
    let got = compare(&resolved(), listed.clone());
    assert_eq!(got.result, Outcome::Pass);
    assert_eq!(got.listed, listed);
    assert!(got.unexpected.is_empty() && got.absent.is_empty());
}

#[test]
fn compare_names_a_hidden_skill_that_was_listed_and_a_kept_one_that_was_not() {
    let got = compare(&resolved(), vec!["keep-a".to_owned(), "hide-b".to_owned()]);
    assert_eq!(got.result, Outcome::Mismatch);
    assert_eq!(got.unexpected, ["hide-b"]);
    assert_eq!(got.absent, ["keep-b"]);
}

fn installed_resolved() -> Resolved {
    Resolved {
        installed: vec!["feel".into(), "frontend".into()],
        plugin_dir: Some("/h/installed/loadouts/web/plugin".into()),
        ..resolved()
    }
}

#[test]
fn compare_reads_loadout_prefixed_names_as_the_installed_skills() {
    let listed = vec![
        "keep-a".to_owned(),
        "keep-b".to_owned(),
        "loadout-web:feel".to_owned(),
        "loadout-web:frontend".to_owned(),
        "cyber:status".to_owned(),
    ];
    let got = compare(&installed_resolved(), listed);
    assert_eq!(got.result, Outcome::Pass);
    assert!(got.unexpected.is_empty() && got.absent.is_empty());
}

#[test]
fn compare_names_an_installed_skill_that_is_missing_and_one_that_was_not_installed() {
    let listed = vec![
        "keep-a".to_owned(),
        "keep-b".to_owned(),
        "loadout-web:feel".to_owned(),
        "loadout-web:sneaky".to_owned(),
        "loadout-web:sneaky".to_owned(),
        "loadout-other:feel".to_owned(),
    ];
    let got = compare(&installed_resolved(), listed);
    assert_eq!(got.result, Outcome::Mismatch);
    assert_eq!(got.absent, ["loadout-web:frontend"]);
    assert_eq!(got.unexpected, ["loadout-other:feel", "loadout-web:sneaky"]);
}

#[test]
fn an_installed_skill_never_stands_in_for_a_hidden_personal_one_of_the_same_name() {
    let mut r = installed_resolved();
    r.hidden = vec!["feel".into()];
    let listed = vec![
        "keep-a".to_owned(),
        "keep-b".to_owned(),
        "loadout-web:feel".to_owned(),
        "loadout-web:frontend".to_owned(),
    ];
    assert_eq!(compare(&r, listed.clone()).result, Outcome::Pass);
    let mut with_personal = listed;
    with_personal.push("feel".to_owned());
    assert_eq!(compare(&r, with_personal).unexpected, ["feel"]);
}
