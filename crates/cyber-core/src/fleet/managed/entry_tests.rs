use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use super::tests::{fixture, Fixture};
use super::*;
use crate::config::Config;
use crate::hooks::{self, GuardAgent};
use crate::lessons::{self, Route};

const PROBE: &str = "fleet::managed::entry_tests::child_probe";
const PROBE_USER_HOME: &str = "ENTRY_PROBE_USER_HOME";
const PROBE_CYBER_HOME: &str = "ENTRY_PROBE_CYBER_HOME";

struct ByUid(BTreeMap<u32, PathBuf>);

impl AccountsByUid for ByUid {
    fn home_of(&self, uid: u32) -> Option<PathBuf> {
        self.0.get(&uid).cloned()
    }
}

fn accounts() -> ByUid {
    ByUid(BTreeMap::from([(1001, PathBuf::from("/home/agent"))]))
}

struct NoPlists;

impl PlistReader for NoPlists {
    fn read(&self, _: &Path) -> Option<Value> {
        None
    }
}

fn map_with(dir: &Path, cyber_home: &Path, unattended: bool) -> PathBuf {
    let mut map = NodeMap::new(1500);
    map.users.insert(
        1001,
        MappedUser {
            name: "agent".into(),
            home: cyber_home.display().to_string(),
            unattended,
        },
    );
    let path = dir.join("managed.toml");
    fs::write(&path, map.render()).unwrap();
    path
}

fn with_node(cyber_home: &Path) {
    fs::create_dir_all(cyber_home.join("fleet")).unwrap();
    fs::write(cyber_home.join("fleet/node.toml"), "").unwrap();
}

fn entry(path: &Path, uid: u32) -> Entry {
    resolve(path, uid, &accounts())
}

#[test]
fn the_production_path_is_one_constant_with_no_override() {
    assert_eq!(Paths::system().node_map, Path::new(NODE_MAP));
    assert_eq!(NODE_MAP, "/opt/cyber/managed.toml");
    let source = include_str!("entry.rs");
    let shipped = source.split("#[cfg(test)]").next().unwrap();
    assert!(!shipped.contains("env::var"), "the entry reads no variable");
    assert_eq!(shipped.matches("Paths::system()").count(), 1);
    assert_eq!(shipped.matches("production()").count(), 1);
}

#[test]
fn no_map_and_an_unmapped_uid_stand_down() {
    let dir = tempfile::tempdir().unwrap();
    let absent = dir.path().join("none/managed.toml");
    assert_eq!(entry(&absent, 1001), Entry::StandDown);
    let map = map_with(dir.path(), &dir.path().join("home"), true);
    assert_eq!(entry(&map, 4242), Entry::StandDown);
    for gate in [Gate::Hook, Gate::Guard] {
        assert_eq!(entry(&absent, 1001).course(gate, true), Course::Silent);
        assert_eq!(entry(&map, 4242).course(gate, true), Course::Silent);
        assert_eq!(entry(&absent, 1001).course(gate, false), Course::Run(None));
        assert_eq!(entry(&map, 4242).course(gate, false), Course::Run(None));
    }
}

#[test]
fn an_unreadable_map_blocks_the_guard_and_silences_the_hook() {
    let dir = tempfile::tempdir().unwrap();
    let bad = dir.path().join("managed.toml");
    fs::write(&bad, "format = [").unwrap();
    let folder = dir.path().join("folder.toml");
    fs::create_dir(&folder).unwrap();
    for path in [&bad, &folder] {
        assert!(matches!(entry(path, 1001), Entry::Broken(_)));
        assert_eq!(entry(path, 1001).course(Gate::Hook, true), Course::Silent);
        assert!(matches!(
            entry(path, 1001).course(Gate::Guard, true),
            Course::Refuse(_)
        ));
        assert_eq!(
            entry(path, 1001).course(Gate::Guard, false),
            Course::Run(None)
        );
        assert_eq!(
            entry(path, 1001).course(Gate::Hook, false),
            Course::Run(None)
        );
    }
}

#[test]
fn a_mapped_home_with_no_node_file_blocks_the_guard_and_silences_the_hook() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home/.cyber");
    let map = map_with(dir.path(), &home, true);
    assert_eq!(entry(&map, 1001).course(Gate::Hook, true), Course::Silent);
    assert!(matches!(
        entry(&map, 1001).course(Gate::Guard, true),
        Course::Refuse(why) if why.contains("node.toml")
    ));
    assert!(matches!(
        entry(&map, 1001).course(Gate::Guard, false),
        Course::Run(Some(_))
    ));
}

#[test]
fn a_mapped_uid_runs_with_the_mapped_home_and_the_password_homes_folder() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home/.cyber");
    with_node(&home);
    let map = map_with(dir.path(), &home, true);
    let expected = Mapped {
        uid: 1001,
        user_home: PathBuf::from("/home/agent"),
        cyber_home: home.clone(),
        unattended: true,
        guard_timeout_ms: 1500,
        node_present: true,
    };
    for gate in [Gate::Hook, Gate::Guard] {
        for managed in [true, false] {
            assert_eq!(
                entry(&map, 1001).course(gate, managed),
                Course::Run(Some(expected.clone()))
            );
        }
    }
    let no_passwd = resolve(&map, 1001, &ByUid(BTreeMap::new()));
    assert!(matches!(no_passwd, Entry::Broken(_)));
}

#[test]
fn the_system_lookup_finds_this_users_home() {
    let found = SystemAccounts.home_of(rule::getuid());
    assert!(found.is_some_and(|h| h.is_absolute()));
    assert_eq!(SystemAccounts.home_of(987_654_321), None);
}

#[test]
fn child_probe() {
    let (Some(user_home), Some(cyber_home)) = (
        std::env::var_os(PROBE_USER_HOME),
        std::env::var_os(PROBE_CYBER_HOME),
    ) else {
        return;
    };
    let (user_home, cyber_home) = (PathBuf::from(user_home), PathBuf::from(cyber_home));
    let mapped = Mapped {
        uid: 1001,
        user_home: user_home.clone(),
        cyber_home: cyber_home.clone(),
        unattended: true,
        guard_timeout_ms: 1500,
        node_present: true,
    };
    mapped.apply_env();
    assert_eq!(crate::config::user_home(), Some(user_home.clone()));
    assert_eq!(crate::config::home(), cyber_home);
    assert!(std::env::var_os("CODEX_HOME").is_none());
    assert_eq!(
        hooks::AgentDirs::from_env().codex_home,
        Some(user_home.join(".codex"))
    );
    fs::create_dir_all(&cyber_home).unwrap();
    let compiled = crate::guard::compile(&Config::defaults_in(&cyber_home), None).unwrap();
    let hits = |path: &Path| {
        let call = crate::guard::parse_call(
            "claude-code",
            &serde_json::json!({
                "tool_name": "Bash",
                "tool_input": {"command": format!("touch {}", path.display())},
                "cwd": user_home,
            }),
        )
        .unwrap();
        crate::guard::evaluate(&compiled, &call)
            .iter()
            .any(|h| h.self_protection)
    };
    assert!(hits(&user_home.join(".cyber/config.toml")));
    assert!(!hits(Path::new("/tmp/x/.cyber/config.toml")));
    let call = crate::guard::parse_call(
        "claude-code",
        &serde_json::json!({
            "tool_name": "Bash",
            "tool_input": {"command": "touch ~/.cyber/config.toml"},
            "cwd": user_home,
        }),
    )
    .unwrap();
    assert!(crate::guard::evaluate(&compiled, &call)
        .iter()
        .any(|h| h.self_protection));
}

#[test]
fn a_mapped_uid_ignores_the_variables_an_agent_can_set() {
    let dir = tempfile::tempdir().unwrap();
    let user_home = fs::canonicalize(dir.path()).unwrap().join("user");
    let cyber_home = fs::canonicalize(dir.path()).unwrap().join("rules");
    fs::create_dir_all(&user_home).unwrap();
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", PROBE, "--nocapture", "--test-threads=1"])
        .env(PROBE_USER_HOME, &user_home)
        .env(PROBE_CYBER_HOME, &cyber_home)
        .env("HOME", "/tmp/x")
        .env("CYBER_HOME", "/tmp/x")
        .env("CLAUDE_CONFIG_DIR", "/tmp/x")
        .env("CODEX_HOME", "/tmp/x")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("1 passed"));
}

fn lesson_for(key: &str) -> lessons::Rule {
    lessons::Rule {
        id: ulid::Ulid::generate(),
        kind: lessons::Kind::Correction,
        text: "A rule.".into(),
        scope: crate::lessons::RuleScope::Person,
        sessions: 2,
        terms: Vec::new(),
        route: Some(Route::Guard),
        applied_rule: Some(key.to_owned()),
    }
}

fn held_with(f: &Fixture, installed: &[(PathBuf, GuardAgent)]) -> usize {
    let home = f.dir.path().join("cyber");
    fs::create_dir_all(home.join("guard")).unwrap();
    fs::write(
        home.join("guard/machine.toml"),
        "[[rule]]\nkind = \"remote-script\"\naction = \"block\"\n",
    )
    .unwrap();
    let compiled = crate::guard::accept(&Config::defaults_in(&home), None).unwrap();
    let rule = compiled.in_force.rules.first().expect("a rule in force");
    let rules = [lesson_for(&crate::guard::measure_key(rule))];
    lessons::route::held_by_guard(&home, installed, None, &rules).len()
}

#[test]
fn a_managed_guard_alone_counts_as_installed_for_held_by_guard() {
    let f = fixture();
    let nothing = f.paths.drop_in.clone();
    assert_eq!(held_with(&f, &[(nothing, GuardAgent::ClaudeCode)]), 0);
    assert_eq!(held_with(&f, &[]), 0);
    f.install_all(&["agent"]);
    assert_eq!(
        held_with(&f, &[(f.paths.drop_in.clone(), GuardAgent::ClaudeCode)]),
        1
    );
    assert_eq!(
        held_with(&f, &[(f.paths.codex_hooks.clone(), GuardAgent::Codex)]),
        1
    );
    let user_only = f.dir.path().join("settings.json");
    assert_eq!(held_with(&f, &[(user_only, GuardAgent::ClaudeCode)]), 0);
}

#[test]
fn guard_installed_managed_reads_the_drop_in_and_codexs_system_file() {
    let f = fixture();
    for agent in [GuardAgent::ClaudeCode, GuardAgent::Codex] {
        assert_eq!(
            hooks::guard_installed_managed(&f.paths, agent).unwrap(),
            None
        );
    }
    f.install_all(&["agent"]);
    let claude = hooks::guard_installed_managed(&f.paths, GuardAgent::ClaudeCode)
        .unwrap()
        .unwrap();
    assert!(claude.ends_with("guard check --agent claude-code --managed"));
    let codex = hooks::guard_installed_managed(&f.paths, GuardAgent::Codex)
        .unwrap()
        .unwrap();
    assert!(codex.ends_with("guard check --agent codex --managed"));
    for agent in [GuardAgent::Gemini, GuardAgent::Cursor] {
        assert_eq!(
            hooks::guard_installed_managed(&f.paths, agent).unwrap(),
            None
        );
    }
    assert!(!matches!(
        hooks::guard_installed(&f.paths.drop_in, GuardAgent::ClaudeCode),
        Ok(Some(_))
    ));
}

#[test]
fn the_status_rows_say_installed_or_not_with_the_policy_reason_and_write_nothing() {
    let f = fixture();
    let by_uid = ByUid(BTreeMap::from([(1001, f.dir.path().join("home/agent"))]));
    assert!(hooks::managed_rows(&f.paths, &by_uid, &NoPlists).is_empty());
    f.install_all(&["agent"]);
    let before: Vec<Vec<u8>> = f.all_files().iter().map(|p| fs::read(p).unwrap()).collect();
    let rows = hooks::managed_rows(&f.paths, &by_uid, &NoPlists);
    assert_eq!(rows.len(), 2);
    for row in &rows {
        assert!(row.installed && row.allowed, "{row:?}");
        assert_eq!(row.why, "none");
    }
    assert_eq!(rows[0].agent, "claude-code");
    assert_eq!(rows[1].agent, "codex");
    let after: Vec<Vec<u8>> = f.all_files().iter().map(|p| fs::read(p).unwrap()).collect();
    assert_eq!(before, after);
    fs::remove_file(&f.paths.drop_in).unwrap();
    let rows = hooks::managed_rows(&f.paths, &by_uid, &NoPlists);
    assert!(!rows[0].installed);
    assert!(rows[1].installed);
}
