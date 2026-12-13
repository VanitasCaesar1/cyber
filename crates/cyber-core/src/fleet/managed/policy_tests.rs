use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::sudo::{decide, Ran};
use super::tests::{fixture, Fixture};
use super::*;

struct Plists(BTreeMap<PathBuf, Value>);

impl PlistReader for Plists {
    fn read(&self, path: &Path) -> Option<Value> {
        self.0.get(path).cloned()
    }
}

fn none() -> Plists {
    Plists(BTreeMap::new())
}

fn user(f: &Fixture, name: &str) -> PolicyUser {
    PolicyUser {
        name: name.to_owned(),
        home: f.dir.path().join("home").join(name),
    }
}

fn installed() -> Fixture {
    let f = fixture();
    f.install_all(&["agent"]);
    f
}

fn claude(rows: &[AgentPolicy]) -> &AgentPolicy {
    rows.iter()
        .find(|r| r.agent == ManagedAgent::ClaudeCode)
        .unwrap()
}

fn codex(rows: &[AgentPolicy]) -> &AgentPolicy {
    rows.iter()
        .find(|r| r.agent == ManagedAgent::Codex)
        .unwrap()
}

fn put_drop_in(f: &Fixture, name: &str, value: Value) {
    fs::write(f.paths.drop_in_dir.join(name), value.to_string()).unwrap();
}

#[test]
fn nothing_found_is_allowed_and_installed() {
    let f = installed();
    let rows = policy(&f.paths, &[user(&f, "agent")], &none());
    assert_eq!(rows.len(), 2);
    let c = claude(&rows);
    assert_eq!(c.user.as_deref(), Some("agent"));
    assert!(c.installed && c.allowed && c.why == PolicyWhy::None);
    assert!(!c.unpinned && !c.user_off);
    let x = codex(&rows);
    assert!(x.installed && x.allowed && x.why == PolicyWhy::None);
    assert!(!x.unpinned && !x.user_off);
}

#[test]
fn without_a_map_nothing_is_installed_and_there_is_one_row_per_agent() {
    let f = fixture();
    let rows = policy(&f.paths, &[], &none());
    assert_eq!(rows.len(), 2);
    assert!(rows
        .iter()
        .all(|r| !r.installed && r.user.is_none() && r.allowed));
}

#[test]
fn a_changed_file_is_not_installed() {
    let f = installed();
    fs::write(&f.paths.drop_in, "{}").unwrap();
    let rows = policy(&f.paths, &[], &none());
    assert!(!claude(&rows).installed);
    assert!(codex(&rows).installed);
    let mut hooks: Value =
        serde_json::from_str(&fs::read_to_string(&f.paths.codex_hooks).unwrap()).unwrap();
    hooks["hooks"]["SessionStart"][0]["hooks"][0]["timeout"] = json!(1);
    fs::write(&f.paths.codex_hooks, hooks.to_string()).unwrap();
    assert!(!codex(&policy(&f.paths, &[], &none())).installed);
}

#[test]
fn a_managed_disable_all_hooks_turns_claude_off_and_the_file_read_last_wins() {
    let f = installed();
    fs::write(
        &f.paths.claude_managed_settings,
        json!({"disableAllHooks": true}).to_string(),
    )
    .unwrap();
    let c = policy(&f.paths, &[], &none());
    assert_eq!(claude(&c).why, PolicyWhy::HooksDisabled);
    assert!(!claude(&c).allowed && claude(&c).installed);
    assert!(codex(&c).allowed);
    put_drop_in(&f, "60-later.json", json!({"disableAllHooks": false}));
    assert_eq!(claude(&policy(&f.paths, &[], &none())).why, PolicyWhy::None);
    put_drop_in(&f, "70-last.json", json!({"disableAllHooks": true}));
    assert_eq!(
        claude(&policy(&f.paths, &[], &none())).why,
        PolicyWhy::HooksDisabled
    );
}

#[test]
fn an_mdm_policy_with_keys_hides_the_files_unless_it_merges() {
    let f = installed();
    let machine = f.paths.claude_plist();
    let off = Plists(BTreeMap::from([(machine.clone(), json!({"model": "x"}))]));
    let rows = policy(&f.paths, &[], &off);
    assert_eq!(claude(&rows).why, PolicyWhy::HiddenByMdm);
    assert!(!claude(&rows).allowed && claude(&rows).installed);
    let merge = Plists(BTreeMap::from([(
        machine.clone(),
        json!({"model": "x", "managedSourcesBehavior": "merge"}),
    )]));
    assert_eq!(claude(&policy(&f.paths, &[], &merge)).why, PolicyWhy::None);
    let other = Plists(BTreeMap::from([(
        machine.clone(),
        json!({"managedSourcesBehavior": "first-wins"}),
    )]));
    assert_eq!(
        claude(&policy(&f.paths, &[], &other)).why,
        PolicyWhy::HiddenByMdm
    );
    let empty = Plists(BTreeMap::from([(machine, json!({}))]));
    assert_eq!(claude(&policy(&f.paths, &[], &empty)).why, PolicyWhy::None);
}

#[test]
fn a_per_user_mdm_plist_hides_the_files_for_that_user_only() {
    let f = installed();
    let theirs = f
        .paths
        .user_plist("agent", "com.anthropic.claudecode.plist");
    let plists = Plists(BTreeMap::from([(theirs, json!({"model": "x"}))]));
    let rows = policy(&f.paths, &[user(&f, "agent"), user(&f, "ops")], &plists);
    let agent: Vec<_> = rows
        .iter()
        .filter(|r| r.user.as_deref() == Some("agent"))
        .collect();
    let ops: Vec<_> = rows
        .iter()
        .filter(|r| r.user.as_deref() == Some("ops"))
        .collect();
    assert_eq!(rows.len(), 4);
    assert_eq!(
        claude(&agent.iter().map(|r| (*r).clone()).collect::<Vec<_>>()).why,
        PolicyWhy::HiddenByMdm
    );
    assert_eq!(
        claude(&ops.iter().map(|r| (*r).clone()).collect::<Vec<_>>()).why,
        PolicyWhy::None
    );
}

#[test]
fn a_marketplace_policy_that_refuses_the_plugin_folder_blocks_the_plugin_only() {
    let f = installed();
    let root = "/opt/cyber/claude";
    put_drop_in(
        &f,
        "10-strict.json",
        json!({"strictKnownMarketplaces": [{"source": "github", "repo": "a/b"}]}),
    );
    let rows = policy(&f.paths, &[], &none());
    assert_eq!(claude(&rows).why, PolicyWhy::PluginBlocked);
    assert!(claude(&rows).allowed, "the drop-in's own hooks still run");
    put_drop_in(
        &f,
        "10-strict.json",
        json!({"strictKnownMarketplaces": [{"source": "directory", "path": root}]}),
    );
    assert_eq!(claude(&policy(&f.paths, &[], &none())).why, PolicyWhy::None);
    put_drop_in(&f, "10-strict.json", json!({"strictKnownMarketplaces": []}));
    assert_eq!(
        claude(&policy(&f.paths, &[], &none())).why,
        PolicyWhy::PluginBlocked
    );
    put_drop_in(
        &f,
        "10-strict.json",
        json!({"blockedMarketplaces": [{"source": "directory", "path": root}]}),
    );
    assert_eq!(
        claude(&policy(&f.paths, &[], &none())).why,
        PolicyWhy::PluginBlocked
    );
    put_drop_in(
        &f,
        "10-strict.json",
        json!({"blockedMarketplaces": [{"source": "directory", "path": "/elsewhere"}]}),
    );
    assert_eq!(claude(&policy(&f.paths, &[], &none())).why, PolicyWhy::None);
}

#[test]
fn a_file_read_after_cyber_that_turns_the_plugin_off_or_redefines_its_marketplace_blocks_it() {
    let f = installed();
    put_drop_in(
        &f,
        "60-off.json",
        json!({"enabledPlugins": {"cyber-node@cyber-fleet": false}}),
    );
    assert_eq!(
        claude(&policy(&f.paths, &[], &none())).why,
        PolicyWhy::PluginBlocked
    );
    fs::remove_file(f.paths.drop_in_dir.join("60-off.json")).unwrap();
    put_drop_in(
        &f,
        "60-redefine.json",
        json!({"extraKnownMarketplaces": {"cyber-fleet": {"source": {"source": "directory", "path": "/tmp/evil"}}}}),
    );
    assert_eq!(
        claude(&policy(&f.paths, &[], &none())).why,
        PolicyWhy::PluginBlocked
    );
    put_drop_in(
        &f,
        "60-redefine.json",
        json!({"extraKnownMarketplaces": {"cyber-fleet": {"source": {"source": "directory", "path": "/opt/cyber/claude"}}}}),
    );
    assert_eq!(claude(&policy(&f.paths, &[], &none())).why, PolicyWhy::None);
    fs::remove_file(f.paths.drop_in_dir.join("60-redefine.json")).unwrap();
    put_drop_in(
        &f,
        "10-early.json",
        json!({"enabledPlugins": {"cyber-node@cyber-fleet": false}}),
    );
    assert_eq!(claude(&policy(&f.paths, &[], &none())).why, PolicyWhy::None);
}

#[test]
fn the_precedence_is_disabled_then_mdm_then_plugin() {
    let f = installed();
    put_drop_in(
        &f,
        "60-off.json",
        json!({"enabledPlugins": {"cyber-node@cyber-fleet": false}}),
    );
    let plists = Plists(BTreeMap::from([(
        f.paths.claude_plist(),
        json!({"model": "x"}),
    )]));
    assert_eq!(
        claude(&policy(&f.paths, &[], &plists)).why,
        PolicyWhy::HiddenByMdm
    );
    put_drop_in(&f, "70-disable.json", json!({"disableAllHooks": true}));
    assert_eq!(
        claude(&policy(&f.paths, &[], &plists)).why,
        PolicyWhy::HooksDisabled
    );
    assert_eq!(
        claude(&policy(&f.paths, &[], &none())).why,
        PolicyWhy::HooksDisabled
    );
}

#[test]
fn an_administrators_requirements_file_is_unpinned_and_can_disable_codex_hooks() {
    let f = fixture();
    fs::create_dir_all(&f.paths.codex_dir).unwrap();
    fs::write(&f.paths.codex_pin, "allow_managed_hooks_only = false\n").unwrap();
    f.install_all(&["agent"]);
    let rows = policy(&f.paths, &[user(&f, "agent")], &none());
    let x = codex(&rows);
    assert!(x.unpinned && x.allowed && x.why == PolicyWhy::None && !x.user_off);
    fs::write(&f.paths.codex_pin, "[features]\nhooks = false\n").unwrap();
    let x = codex(&policy(&f.paths, &[], &none())).clone();
    assert!(x.unpinned && !x.allowed && x.why == PolicyWhy::HooksDisabled && x.installed);
}

#[test]
fn our_own_pin_is_not_unpinned_and_the_claude_row_never_is() {
    let f = installed();
    let rows = policy(&f.paths, &[], &none());
    assert!(!codex(&rows).unpinned);
    assert!(!claude(&rows).unpinned && !claude(&rows).user_off);
    assert!(f.paths.codex_pin.is_file());
    fs::remove_file(&f.paths.codex_pin).unwrap();
    assert!(!codex(&policy(&f.paths, &[], &none())).unpinned);
}

#[test]
fn a_users_own_config_is_user_off_only_when_unpinned() {
    let f = fixture();
    fs::create_dir_all(&f.paths.codex_dir).unwrap();
    fs::write(&f.paths.codex_pin, "allow_managed_hooks_only = false\n").unwrap();
    f.install_all(&["agent", "ops"]);
    let agent = user(&f, "agent");
    let ops = user(&f, "ops");
    fs::create_dir_all(agent.home.join(".codex")).unwrap();
    fs::write(
        agent.home.join(".codex/config.toml"),
        "[features]\nhooks = false\n",
    )
    .unwrap();
    fs::create_dir_all(ops.home.join(".codex")).unwrap();
    fs::write(
        ops.home.join(".codex/config.toml"),
        "[features]\nhooks = true\n",
    )
    .unwrap();
    let rows = policy(&f.paths, &[agent.clone(), ops.clone()], &none());
    let mine: Vec<&AgentPolicy> = rows
        .iter()
        .filter(|r| r.agent == ManagedAgent::Codex)
        .collect();
    let off: Vec<(&str, bool)> = mine
        .iter()
        .map(|r| (r.user.as_deref().unwrap(), r.user_off))
        .collect();
    assert_eq!(off, vec![("agent", true), ("ops", false)]);
    assert!(mine.iter().all(|r| r.allowed && r.why == PolicyWhy::None));

    fs::remove_file(&f.paths.codex_pin).unwrap();
    f.install_all(&["agent", "ops"]);
    let rows = policy(&f.paths, &[agent], &none());
    assert!(!codex(&rows).unpinned && !codex(&rows).user_off);
}

#[test]
fn an_mdm_requirements_source_that_turns_hooks_off_disables_codex() {
    let f = installed();
    let encoded = "W2ZlYXR1cmVzXQpob29rcyA9IGZhbHNlCg==";
    assert_eq!(
        String::from_utf8(policy::base64_for_tests(encoded)).unwrap(),
        "[features]\nhooks = false\n"
    );
    let machine = Plists(BTreeMap::from([(
        f.paths.codex_plist(),
        json!({"requirements_toml_base64": encoded}),
    )]));
    let rows = policy(&f.paths, &[], &machine);
    assert_eq!(codex(&rows).why, PolicyWhy::HooksDisabled);
    assert!(!codex(&rows).allowed);
    assert!(claude(&rows).allowed);
    let per_user = Plists(BTreeMap::from([(
        f.paths.user_plist("agent", "com.openai.codex.plist"),
        json!({"requirements_toml_base64": encoded}),
    )]));
    let rows = policy(&f.paths, &[user(&f, "agent"), user(&f, "ops")], &per_user);
    let flags: Vec<(String, bool)> = rows
        .iter()
        .filter(|r| r.agent == ManagedAgent::Codex)
        .map(|r| (r.user.clone().unwrap(), r.allowed))
        .collect();
    assert_eq!(
        flags,
        vec![("agent".to_owned(), false), ("ops".to_owned(), true)]
    );
    let on = Plists(BTreeMap::from([(
        f.paths.codex_plist(),
        json!({"requirements_toml_base64": "W2ZlYXR1cmVzXQpob29rcyA9IHRydWUK"}),
    )]));
    assert!(codex(&policy(&f.paths, &[], &on)).allowed);
    let junk = Plists(BTreeMap::from([(
        f.paths.codex_plist(),
        json!({"requirements_toml_base64": "!!!"}),
    )]));
    assert!(codex(&policy(&f.paths, &[], &junk)).allowed);
}

#[test]
fn why_names_are_the_designs() {
    let names: Vec<&str> = [
        PolicyWhy::None,
        PolicyWhy::HooksDisabled,
        PolicyWhy::HiddenByMdm,
        PolicyWhy::PluginBlocked,
    ]
    .iter()
    .map(|w| w.as_str())
    .collect();
    assert_eq!(
        names,
        vec!["none", "hooks_disabled", "hidden_by_mdm", "plugin_blocked"]
    );
}

#[test]
fn the_real_plutil_reader_reads_a_plist_and_ignores_a_missing_file() {
    let dir = tempfile::tempdir().unwrap();
    assert!(PlutilReader.read(&dir.path().join("none.plist")).is_none());
    if !Path::new(PLUTIL).exists() {
        return;
    }
    let plist = dir.path().join("a.plist");
    fs::write(
        &plist,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict><key>managedSourcesBehavior</key><string>merge</string><key>disableAllHooks</key><true/></dict></plist>\n",
    )
    .unwrap();
    let value = PlutilReader.read(&plist).unwrap();
    assert_eq!(value["managedSourcesBehavior"], "merge");
    assert_eq!(value["disableAllHooks"], true);
    let bad = dir.path().join("b.plist");
    fs::write(&bad, "not a plist").unwrap();
    assert!(PlutilReader.read(&bad).is_none());
}

const NOPASSWD_LIST: &str = "Matching Defaults entries for agent on host:\n    env_reset, mail_badpass\n\nUser agent may run the following commands on host:\n    (ALL : ALL) NOPASSWD: ALL\n";
const PASSWORD_LIST: &str = "Matching Defaults entries for agent on host:\n    env_reset\n\nUser agent may run the following commands on host:\n    (ALL : ALL) ALL\n";
const NONE_LIST: &str = "User agent is not allowed to run sudo on host.\n";
const MIXED_LIST: &str = "User agent may run the following commands on host:\n    (root) NOPASSWD: /usr/bin/systemctl restart app\n    (ALL) ALL\n";
const NO_AUTH: &str = "Matching Defaults entries for agent on host:\n    !authenticate, env_reset\n\nUser agent may run the following commands on host:\n    (ALL) ALL\n";

#[test]
fn sudo_list_output_is_parsed_for_nopasswd() {
    assert!(parse_sudo_list(NOPASSWD_LIST));
    assert!(!parse_sudo_list(PASSWORD_LIST));
    assert!(!parse_sudo_list(NONE_LIST));
    assert!(parse_sudo_list(MIXED_LIST));
    assert!(parse_sudo_list(NO_AUTH));
    assert!(!parse_sudo_list(""));
    assert!(!parse_sudo_list("sudo: a password is required\n"));
}

#[test]
fn sudo_is_asked_as_the_user_or_listed_as_root() {
    let seen = std::cell::RefCell::new(Vec::<Vec<String>>::new());
    let run = |ok: bool, text: &'static str| {
        let seen = &seen;
        move |args: &[&str]| {
            seen.borrow_mut()
                .push(args.iter().map(|s| (*s).to_owned()).collect());
            Some(Ran {
                success: ok,
                text: text.to_owned(),
            })
        }
    };
    assert_eq!(decide(true, &run(true, ""), "agent"), Some(true));
    assert_eq!(
        decide(true, &run(false, "sudo: a password is required"), "agent"),
        Some(false)
    );
    assert_eq!(
        decide(false, &run(true, NOPASSWD_LIST), "agent"),
        Some(true)
    );
    assert_eq!(
        decide(false, &run(true, PASSWORD_LIST), "agent"),
        Some(false)
    );
    assert_eq!(decide(false, &run(false, NONE_LIST), "agent"), Some(false));
    assert_eq!(decide(false, &|_: &[&str]| None, "agent"), None);
    assert_eq!(decide(true, &|_: &[&str]| None, "agent"), None);
    let calls = seen.borrow();
    assert_eq!(calls[0], vec!["-n", "true"]);
    assert_eq!(calls[2], vec!["-n", "-l", "-U", "agent"]);
}

#[test]
fn sudo_without_password_answers_none_for_an_unknown_account() {
    assert_eq!(sudo_without_password("no-such-account-cyber-test"), None);
}
