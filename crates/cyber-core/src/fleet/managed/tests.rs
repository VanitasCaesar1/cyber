use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::{symlink, MetadataExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::*;
use crate::hooks::{Agent, GuardAgent};
use crate::perms;

pub(super) struct Fake(pub BTreeMap<String, Account>);

impl Accounts for Fake {
    fn lookup(&self, name: &str) -> Option<Account> {
        self.0.get(name).cloned()
    }
}

pub(super) fn accounts() -> Fake {
    let mut map = BTreeMap::new();
    for (name, uid) in [("agent", 1001), ("ops", 1002)] {
        map.insert(
            name.to_owned(),
            Account {
                uid,
                home: PathBuf::from(format!("/home/{name}")),
            },
        );
    }
    Fake(map)
}

pub(super) fn me() -> u32 {
    // SAFETY: getuid has no preconditions and cannot fail.
    unsafe { libc::getuid() }
}

pub(super) struct Fixture {
    pub dir: tempfile::TempDir,
    pub paths: Paths,
    pub env: Env,
    pub bin: PathBuf,
}

pub(super) fn fixture_for(macos: bool) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("opt/cyber/bin/cyber");
    fs::create_dir_all(bin.parent().unwrap()).unwrap();
    fs::write(&bin, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).unwrap();
    let paths = Paths::under_for(dir.path(), macos);
    Fixture {
        dir,
        paths,
        env: Env {
            euid: me(),
            trusted_owner: me(),
        },
        bin,
    }
}

pub(super) fn fixture() -> Fixture {
    fixture_for(false)
}

pub(super) fn arg(name: &str) -> UserArg {
    UserArg {
        name: name.to_owned(),
        home: None,
    }
}

impl Fixture {
    pub fn plan_for(
        &self,
        users: &[&str],
        agents: &[ManagedAgent],
    ) -> Result<ManagedPlan, Refusal> {
        let users: Vec<UserArg> = users.iter().map(|u| arg(u)).collect();
        plan(
            &self.paths,
            self.env,
            &accounts(),
            &users,
            agents,
            &self.bin,
            2000,
        )
    }

    pub fn install_for(&self, users: &[&str], agents: &[ManagedAgent]) -> Installed {
        install(&self.plan_for(users, agents).unwrap()).unwrap()
    }

    pub fn install_all(&self, users: &[&str]) -> Installed {
        self.install_for(users, &ManagedAgent::ALL)
    }

    pub fn uninstall(&self, users: &[&str]) -> Uninstalled {
        let users: Vec<String> = users.iter().map(|u| (*u).to_owned()).collect();
        uninstall(&self.paths, self.env, &accounts(), &users).unwrap()
    }

    pub fn all_files(&self) -> Vec<PathBuf> {
        let p = &self.paths;
        vec![
            p.marketplace.clone(),
            p.plugin_json.clone(),
            p.plugin_hooks.clone(),
            p.drop_in.clone(),
            p.codex_hooks.clone(),
            p.codex_pin.clone(),
            p.node_map.clone(),
        ]
    }
}

fn json_of(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn the_paths_follow_the_table_under_any_root() {
    let linux = Paths::under_for(Path::new("/r"), false);
    assert_eq!(linux.node_map, Path::new("/r/opt/cyber/managed.toml"));
    assert_eq!(linux.plugin_root, Path::new("/r/opt/cyber/claude"));
    assert_eq!(
        linux.marketplace,
        Path::new("/r/opt/cyber/claude/.claude-plugin/marketplace.json")
    );
    assert_eq!(
        linux.plugin_json,
        Path::new("/r/opt/cyber/claude/cyber-node/.claude-plugin/plugin.json")
    );
    assert_eq!(
        linux.plugin_hooks,
        Path::new("/r/opt/cyber/claude/cyber-node/hooks/hooks.json")
    );
    assert_eq!(
        linux.drop_in,
        Path::new("/r/etc/claude-code/managed-settings.d/50-cyber-fleet.json")
    );
    assert_eq!(linux.codex_hooks, Path::new("/r/etc/codex/hooks.json"));
    assert_eq!(linux.codex_pin, Path::new("/r/etc/codex/requirements.toml"));
    assert!(!linux.system_links);
    let mac = Paths::under_for(Path::new("/r"), true);
    assert_eq!(
        mac.drop_in,
        Path::new(
            "/r/Library/Application Support/ClaudeCode/managed-settings.d/50-cyber-fleet.json"
        )
    );
    assert!(mac.system_links);
    let system = Paths::system();
    assert_eq!(system.node_map, Path::new(NODE_MAP));
    assert_eq!(system.root, Path::new("/"));
    assert_eq!(system.codex_hooks, Path::new("/etc/codex/hooks.json"));
}

#[test]
fn the_production_env_trusts_only_root() {
    let env = Env::production();
    assert_eq!(env.trusted_owner, 0);
}

#[test]
fn not_root_is_refused() {
    let f = fixture();
    let env = Env {
        euid: me() + 1,
        trusted_owner: me(),
    };
    let result = plan(
        &f.paths,
        env,
        &accounts(),
        &[arg("agent")],
        &ManagedAgent::ALL,
        &f.bin,
        2000,
    );
    assert_eq!(result.unwrap_err(), Refusal::NotRoot);
    let users = vec!["agent".to_owned()];
    assert!(matches!(
        uninstall(&f.paths, env, &accounts(), &users),
        Err(InstallError::Refused(Refusal::NotRoot))
    ));
}

#[test]
fn an_unknown_user_is_refused_by_name() {
    let f = fixture();
    assert_eq!(
        f.plan_for(&["nobody-here"], &ManagedAgent::ALL)
            .unwrap_err(),
        Refusal::UnknownUser("nobody-here".to_owned())
    );
}

#[test]
fn a_binary_others_can_write_is_refused() {
    let f = fixture();
    fs::set_permissions(&f.bin, fs::Permissions::from_mode(0o775)).unwrap();
    assert_eq!(
        f.plan_for(&["agent"], &ManagedAgent::ALL).unwrap_err(),
        Refusal::WritableBinary(f.bin.clone())
    );
    fs::set_permissions(&f.bin, fs::Permissions::from_mode(0o755)).unwrap();
    let outside = f.paths.root.join("opt/cyber/bin/missing");
    let result = plan(
        &f.paths,
        f.env,
        &accounts(),
        &[arg("agent")],
        &ManagedAgent::ALL,
        &outside,
        2000,
    );
    assert_eq!(result.unwrap_err(), Refusal::WritableBinary(outside));
    let elsewhere = tempfile::tempdir().unwrap();
    let foreign = elsewhere.path().join("cyber");
    fs::write(&foreign, "x").unwrap();
    let result = plan(
        &f.paths,
        f.env,
        &accounts(),
        &[arg("agent")],
        &ManagedAgent::ALL,
        &foreign,
        2000,
    );
    assert_eq!(result.unwrap_err(), Refusal::WritableBinary(foreign));
}

#[test]
fn a_binary_behind_a_symlink_is_refused() {
    let f = fixture();
    let real = f.paths.root.join("opt/cyber/bin/real");
    fs::rename(&f.bin, &real).unwrap();
    symlink(&real, &f.bin).unwrap();
    assert_eq!(
        f.plan_for(&["agent"], &ManagedAgent::ALL).unwrap_err(),
        Refusal::Symlink(f.bin.clone())
    );
}

#[test]
fn a_folder_others_can_write_is_refused() {
    let f = fixture();
    let etc = f.paths.root.join("etc");
    fs::create_dir_all(&etc).unwrap();
    fs::set_permissions(&etc, fs::Permissions::from_mode(0o775)).unwrap();
    assert_eq!(
        f.plan_for(&["agent"], &[ManagedAgent::Codex]).unwrap_err(),
        Refusal::WritableFolder(etc.clone())
    );
    fs::set_permissions(&etc, fs::Permissions::from_mode(0o757)).unwrap();
    assert_eq!(
        f.plan_for(&["agent"], &[ManagedAgent::Codex]).unwrap_err(),
        Refusal::WritableFolder(etc)
    );
}

#[test]
fn a_folder_owned_by_someone_else_is_refused() {
    let f = fixture();
    let env = Env {
        euid: me(),
        trusted_owner: me() + 1,
    };
    let result = plan(
        &f.paths,
        env,
        &accounts(),
        &[arg("agent")],
        &ManagedAgent::ALL,
        &f.bin,
        2000,
    );
    assert_eq!(result.unwrap_err(), Refusal::NotRoot);
    let env = Env {
        euid: me() + 1,
        trusted_owner: me() + 1,
    };
    let result = plan(
        &f.paths,
        env,
        &accounts(),
        &[arg("agent")],
        &ManagedAgent::ALL,
        &f.bin,
        2000,
    );
    assert_eq!(
        result.unwrap_err(),
        Refusal::WritableFolder(f.paths.root.clone())
    );
}

#[test]
fn a_target_that_is_a_symlink_is_refused_and_never_followed() {
    let f = fixture();
    let victim = f.dir.path().join("victim");
    fs::write(&victim, "keep").unwrap();
    fs::create_dir_all(&f.paths.codex_dir).unwrap();
    symlink(&victim, &f.paths.codex_hooks).unwrap();
    assert_eq!(
        f.plan_for(&["agent"], &[ManagedAgent::Codex]).unwrap_err(),
        Refusal::Symlink(f.paths.codex_hooks.clone())
    );
    assert_eq!(fs::read_to_string(&victim).unwrap(), "keep");
}

#[test]
fn a_folder_that_is_a_symlink_is_refused() {
    let f = fixture();
    let real = f.dir.path().join("real");
    fs::create_dir(&real).unwrap();
    symlink(&real, f.paths.root.join("etc")).unwrap();
    assert_eq!(
        f.plan_for(&["agent"], &[ManagedAgent::Codex]).unwrap_err(),
        Refusal::Symlink(f.paths.root.join("etc"))
    );
}

#[test]
fn a_file_cyber_would_own_with_foreign_bytes_is_refused() {
    let f = fixture();
    fs::create_dir_all(&f.paths.drop_in_dir).unwrap();
    fs::write(&f.paths.drop_in, "{\"hooks\":{}}").unwrap();
    assert_eq!(
        f.plan_for(&["agent"], &[ManagedAgent::ClaudeCode])
            .unwrap_err(),
        Refusal::ForeignFile(f.paths.drop_in.clone())
    );
    assert_eq!(
        fs::read_to_string(&f.paths.drop_in).unwrap(),
        "{\"hooks\":{}}"
    );
}

#[test]
fn a_hooks_file_that_is_not_json_is_refused_not_replaced() {
    let f = fixture();
    fs::create_dir_all(&f.paths.codex_dir).unwrap();
    fs::write(&f.paths.codex_hooks, "not json").unwrap();
    assert_eq!(
        f.plan_for(&["agent"], &[ManagedAgent::Codex]).unwrap_err(),
        Refusal::ForeignFile(f.paths.codex_hooks.clone())
    );
}

#[test]
fn a_node_map_that_does_not_parse_is_refused() {
    let f = fixture();
    fs::write(&f.paths.node_map, "format = 7\nguard_timeout_ms = 1\n").unwrap();
    assert_eq!(
        f.plan_for(&["agent"], &ManagedAgent::ALL).unwrap_err(),
        Refusal::ForeignFile(f.paths.node_map.clone())
    );
}

#[test]
fn the_macos_system_links_are_followed_when_the_link_and_folders_are_trusted() {
    let f = fixture_for(true);
    fs::create_dir_all(f.dir.path().join("private/etc")).unwrap();
    symlink("private/etc", f.dir.path().join("etc")).unwrap();
    f.install_for(&["agent"], &[ManagedAgent::Codex]);
    assert!(f.dir.path().join("private/etc/codex/hooks.json").is_file());
    assert!(fs::symlink_metadata(f.dir.path().join("etc"))
        .unwrap()
        .is_symlink());
    assert!(f.paths.codex_hooks.is_file());
    f.uninstall(&["agent"]);
    assert!(!f.dir.path().join("private/etc/codex").exists());
}

#[test]
fn the_system_link_rule_is_narrow() {
    let off = fixture_for(false);
    fs::create_dir_all(off.dir.path().join("private/etc")).unwrap();
    symlink("private/etc", off.dir.path().join("etc")).unwrap();
    assert_eq!(
        off.plan_for(&["agent"], &[ManagedAgent::Codex])
            .unwrap_err(),
        Refusal::Symlink(off.dir.path().join("etc"))
    );

    let elsewhere = fixture_for(true);
    fs::create_dir_all(elsewhere.dir.path().join("other/etc")).unwrap();
    symlink("other/etc", elsewhere.dir.path().join("etc")).unwrap();
    assert_eq!(
        elsewhere
            .plan_for(&["agent"], &[ManagedAgent::Codex])
            .unwrap_err(),
        Refusal::Symlink(elsewhere.dir.path().join("etc"))
    );

    let opt = fixture_for(true);
    fs::create_dir_all(opt.dir.path().join("private/opt2")).unwrap();
    let real = opt.dir.path().join("opt");
    let moved = opt.dir.path().join("private/opt");
    fs::rename(&real, &moved).unwrap();
    symlink("private/opt", &real).unwrap();
    assert_eq!(
        opt.plan_for(&["agent"], &[ManagedAgent::Codex])
            .unwrap_err(),
        Refusal::Symlink(real)
    );

    let untrusted = fixture_for(true);
    fs::create_dir_all(untrusted.dir.path().join("private/etc")).unwrap();
    fs::set_permissions(
        untrusted.dir.path().join("private/etc"),
        fs::Permissions::from_mode(0o777),
    )
    .unwrap();
    symlink("private/etc", untrusted.dir.path().join("etc")).unwrap();
    assert_eq!(
        untrusted
            .plan_for(&["agent"], &[ManagedAgent::Codex])
            .unwrap_err(),
        Refusal::WritableFolder(untrusted.dir.path().join("private/etc"))
    );
}

#[test]
fn files_and_folders_get_0644_and_0755_under_umask_077() {
    let f = fixture();
    let plan = f.plan_for(&["agent"], &ManagedAgent::ALL).unwrap();
    let old = perms::private_umask();
    let result = install(&plan);
    perms::restore_umask(old);
    result.unwrap();
    for file in f.all_files() {
        let mode = fs::metadata(&file).unwrap().mode() & 0o7777;
        assert_eq!(mode, 0o644, "{}", file.display());
    }
    for folder in &plan.folders {
        let mode = fs::metadata(folder).unwrap().mode() & 0o7777;
        assert_eq!(mode, 0o755, "{}", folder.display());
    }
    assert!(!plan.folders.is_empty());
    let map = NodeMap::read(&f.paths.node_map).unwrap().unwrap();
    assert_eq!(
        map.created.folders.len(),
        plan.folders.len(),
        "{:?}",
        map.created
    );
}

#[test]
fn install_writes_what_the_design_lists_and_the_map_records_it() {
    let f = fixture();
    let done = f.install_all(&["agent"]);
    assert_eq!(done.written.last(), Some(&f.paths.node_map));
    let map = NodeMap::read(&f.paths.node_map).unwrap().unwrap();
    assert_eq!(map.format, 1);
    assert_eq!(map.guard_timeout_ms, 2000);
    assert_eq!(map.users[&1001].name, "agent");
    assert_eq!(map.users[&1001].home, "/home/agent/.cyber");
    assert!(map.users[&1001].unattended);
    for file in f.all_files().iter().filter(|p| **p != f.paths.node_map) {
        assert!(
            map.recorded(file).is_some_and(|h| h.len() == 64),
            "{}",
            file.display()
        );
    }
    let on_disk = fs::read(&f.paths.drop_in).unwrap();
    assert_eq!(
        map.recorded(&f.paths.drop_in),
        Some(files::hash_bytes(&on_disk).as_str())
    );
    assert_eq!(
        fs::read_to_string(&f.paths.codex_pin).unwrap(),
        "[features]\nhooks = true\n"
    );
    let text = fs::read_to_string(&f.paths.node_map).unwrap();
    assert!(text.contains("[users.1001]"), "{text}");
}

#[test]
fn a_home_flag_overrides_the_default_cyber_home() {
    let f = fixture();
    let users = [UserArg {
        name: "agent".to_owned(),
        home: Some(PathBuf::from("/srv/agent-cyber")),
    }];
    let planned = plan(
        &f.paths,
        f.env,
        &accounts(),
        &users,
        &ManagedAgent::ALL,
        &f.bin,
        2000,
    )
    .unwrap();
    assert_eq!(planned.map().users[&1001].home, "/srv/agent-cyber");
}

#[test]
fn plan_reads_nothing_in_a_users_home() {
    let f = fixture();
    let home = f.dir.path().join("home/agent");
    assert!(!home.exists());
    f.plan_for(&["agent"], &ManagedAgent::ALL).unwrap();
    assert!(!home.exists());
}

#[test]
fn plan_writes_nothing_and_diff_lists_every_file_until_installed() {
    let f = fixture();
    let planned = f.plan_for(&["agent"], &ManagedAgent::ALL).unwrap();
    assert!(!f.paths.node_map.exists());
    assert!(!f.paths.drop_in.exists());
    let changes = planned.diff();
    assert_eq!(changes.len(), 7);
    assert!(changes.iter().all(|c| c.old.is_none()));
    assert!(changes[0].render().starts_with("--- /dev/null\n+++ "));
    assert!(changes[0].render().contains("\n+"));
    assert!(!planned.is_noop());
    install(&planned).unwrap();
    assert!(f
        .plan_for(&["agent"], &ManagedAgent::ALL)
        .unwrap()
        .is_noop());
    assert!(f
        .plan_for(&["agent"], &ManagedAgent::ALL)
        .unwrap()
        .diff()
        .is_empty());
}

#[test]
fn a_changed_unit_shows_as_a_line_diff() {
    let f = fixture();
    f.install_all(&["agent"]);
    let again = plan(
        &f.paths,
        f.env,
        &accounts(),
        &[arg("agent")],
        &ManagedAgent::ALL,
        &f.bin,
        3000,
    )
    .unwrap();
    let changes = again.diff();
    let drop_in = changes.iter().find(|c| c.path == f.paths.drop_in).unwrap();
    let text = drop_in.render();
    let minus = text.find("-            \"timeout\": 3,").expect(&text);
    let plus = text.find("+            \"timeout\": 4,").expect(&text);
    assert!(minus < plus, "{text}");
    assert!(changes.iter().any(|c| c.path == f.paths.node_map));
}

#[test]
fn a_second_install_writes_identical_bytes() {
    let f = fixture();
    f.install_all(&["agent"]);
    let before: Vec<Vec<u8>> = f.all_files().iter().map(|p| fs::read(p).unwrap()).collect();
    let again = f.install_all(&["agent"]);
    assert!(again.written.is_empty(), "{:?}", again.written);
    assert!(again.folders.is_empty());
    let after: Vec<Vec<u8>> = f.all_files().iter().map(|p| fs::read(p).unwrap()).collect();
    assert_eq!(before, after);
}

#[test]
fn a_second_install_repairs_a_file_with_the_wrong_mode() {
    let f = fixture();
    f.install_all(&["agent"]);
    fs::set_permissions(&f.paths.drop_in, fs::Permissions::from_mode(0o666)).unwrap();
    let again = f.install_all(&["agent"]);
    assert_eq!(again.written, vec![f.paths.drop_in.clone()]);
    assert_eq!(
        fs::metadata(&f.paths.drop_in).unwrap().mode() & 0o7777,
        0o644
    );
}

#[test]
fn an_interrupted_install_is_completed_by_the_next_one() {
    let f = fixture();
    f.install_all(&["agent"]);
    let expected: Vec<Vec<u8>> = f.all_files().iter().map(|p| fs::read(p).unwrap()).collect();
    fs::remove_file(&f.paths.node_map).unwrap();
    fs::remove_file(&f.paths.codex_hooks).unwrap();
    let done = f.install_all(&["agent"]);
    assert!(done.written.contains(&f.paths.node_map));
    assert!(done.written.contains(&f.paths.codex_hooks));
    assert!(!done.written.contains(&f.paths.drop_in));
    let after: Vec<Vec<u8>> = f.all_files().iter().map(|p| fs::read(p).unwrap()).collect();
    let last = expected.len() - 1;
    assert_eq!(expected[..last], after[..last]);
    let mut first = NodeMap::parse(&String::from_utf8(expected[last].clone()).unwrap()).unwrap();
    let second = NodeMap::read(&f.paths.node_map).unwrap().unwrap();
    assert!(second.created.folders.is_empty());
    first.created = second.created.clone();
    assert_eq!(first, second);
}

#[test]
fn an_install_with_files_present_and_no_map_adopts_them() {
    let f = fixture();
    f.install_all(&["agent"]);
    fs::remove_file(&f.paths.node_map).unwrap();
    let planned = f.plan_for(&["agent"], &ManagedAgent::ALL).unwrap();
    assert!(planned.map().recorded(&f.paths.drop_in).is_some());
    assert_eq!(planned.diff().len(), 1);
}

#[test]
fn the_node_map_is_not_written_when_an_earlier_write_fails() {
    if me() == 0 {
        return;
    }
    let f = fixture();
    fs::create_dir_all(&f.paths.codex_dir).unwrap();
    fs::set_permissions(&f.paths.codex_dir, fs::Permissions::from_mode(0o555)).unwrap();
    let planned = f.plan_for(&["agent"], &ManagedAgent::ALL).unwrap();
    let result = install(&planned);
    fs::set_permissions(&f.paths.codex_dir, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(matches!(result, Err(InstallError::Io { .. })), "{result:?}");
    assert!(!f.paths.node_map.exists());
    assert!(f.paths.drop_in.is_file());
    assert!(!f.paths.codex_dir.join(".hooks.json.tmp").exists());
}

#[test]
fn install_keeps_users_already_mapped_and_files_of_agents_not_named() {
    let f = fixture();
    f.install_for(&["agent"], &[ManagedAgent::ClaudeCode]);
    assert!(!f.paths.codex_hooks.exists());
    f.install_for(&["ops"], &[ManagedAgent::Codex]);
    let map = NodeMap::read(&f.paths.node_map).unwrap().unwrap();
    assert_eq!(map.users.len(), 2);
    assert!(map.recorded(&f.paths.drop_in).is_some());
    assert!(map.recorded(&f.paths.codex_hooks).is_some());
    assert!(f.paths.drop_in.is_file());
}

fn user_codex_hooks() -> Value {
    json!({
        "version": 3,
        "hooks": {
            "SessionStart": [
                {"hooks": [{"type": "command", "command": "/usr/bin/other start", "timeout": 5}]}
            ],
            "Stop": [
                {"matcher": "x", "hooks": [{"type": "command", "command": "/usr/bin/audit"}]}
            ],
            "PreToolUse": []
        }
    })
}

#[test]
fn a_foreign_codex_entry_stays_semantically_equal() {
    let f = fixture();
    fs::create_dir_all(&f.paths.codex_dir).unwrap();
    fs::write(&f.paths.codex_hooks, user_codex_hooks().to_string()).unwrap();
    f.install_all(&["agent"]);
    let merged = json_of(&f.paths.codex_hooks);
    let original = user_codex_hooks();
    assert_eq!(merged["version"], original["version"]);
    assert_eq!(merged["hooks"]["Stop"], original["hooks"]["Stop"]);
    assert_eq!(
        merged["hooks"]["SessionStart"][0],
        original["hooks"]["SessionStart"][0]
    );
    for event in [
        "SessionStart",
        "UserPromptSubmit",
        "SessionEnd",
        "PreToolUse",
    ] {
        let ours = merged["hooks"][event]
            .as_array()
            .unwrap()
            .iter()
            .filter(|g| g.to_string().contains("--managed"))
            .count();
        assert_eq!(ours, 1, "{event}");
    }
    assert_eq!(merged["hooks"]["SessionStart"].as_array().unwrap().len(), 2);
}

#[test]
fn an_older_managed_command_is_replaced() {
    let f = fixture();
    fs::create_dir_all(&f.paths.codex_dir).unwrap();
    let old = json!({"hooks": {
        "SessionStart": [
            {"hooks": [{"type": "command", "command": "/old/place/cyber hook session-start --agent codex --managed"}]},
            {"hooks": [
                {"type": "command", "command": "/usr/bin/other"},
                {"type": "command", "command": "/old/place/cyber hook prompt --agent codex --managed"}
            ]}
        ]
    }});
    fs::write(&f.paths.codex_hooks, old.to_string()).unwrap();
    f.install_all(&["agent"]);
    let text = fs::read_to_string(&f.paths.codex_hooks).unwrap();
    assert!(!text.contains("/old/place"), "{text}");
    let merged = json_of(&f.paths.codex_hooks);
    assert_eq!(
        merged["hooks"]["SessionStart"][0]["hooks"][0]["command"],
        "/usr/bin/other"
    );
    let own = f.bin.to_string_lossy().into_owned();
    assert!(text.contains(&format!("{own} hook session-start --agent codex --managed")));
}

#[test]
fn merging_twice_gives_the_same_text() {
    let entries = codex_entries("/opt/cyber/bin/cyber", 2000);
    let once = codex_merge(&user_codex_hooks().to_string(), &entries).unwrap();
    assert_eq!(codex_merge(&once, &entries).unwrap(), once);
    assert_eq!(
        codex_merge("", &entries).unwrap(),
        codex_merge("{}", &entries).unwrap()
    );
    assert!(codex_merge("[1]", &entries).is_none());
    assert!(codex_merge("{\"hooks\": 3}", &entries).is_none());
    assert!(codex_merge("{\"hooks\": {\"Stop\": 3}, \"x\": 1}", &entries).is_some());
    assert!(codex_merge("{\"hooks\": {\"SessionStart\": 3}}", &entries).is_none());
}

#[test]
fn removing_leaves_foreign_entries_and_empties_to_nothing() {
    let entries = codex_entries("/opt/cyber/bin/cyber", 2000);
    let merged = codex_merge(&user_codex_hooks().to_string(), &entries).unwrap();
    let removed = codex_remove(&merged).unwrap();
    let after: Value = serde_json::from_str(&removed).unwrap();
    let mut expect = user_codex_hooks();
    expect["hooks"]
        .as_object_mut()
        .unwrap()
        .remove("PreToolUse");
    let mut got = after.clone();
    got["hooks"].as_object_mut().unwrap().remove("PreToolUse");
    assert_eq!(got, expect);
    let alone = codex_merge("", &entries).unwrap();
    assert_eq!(codex_remove(&alone).unwrap(), "");
}

#[test]
fn uninstall_of_one_of_two_users_keeps_the_files() {
    let f = fixture();
    f.install_all(&["agent", "ops"]);
    let out = f.uninstall(&["agent"]);
    assert_eq!(out.removed_users, vec!["agent".to_owned()]);
    assert_eq!(out.remaining_users, 1);
    assert!(out.removed.is_empty() && out.left.is_empty() && !out.map_removed);
    for file in f.all_files() {
        assert!(file.is_file(), "{}", file.display());
    }
    let map = NodeMap::read(&f.paths.node_map).unwrap().unwrap();
    assert_eq!(map.users.keys().copied().collect::<Vec<_>>(), vec![1002]);
}

#[test]
fn uninstall_of_the_last_user_removes_the_files_then_the_map() {
    let f = fixture();
    f.install_all(&["agent", "ops"]);
    f.uninstall(&["agent"]);
    let out = f.uninstall(&["ops"]);
    assert!(out.map_removed && out.left.is_empty());
    assert_eq!(out.removed.last(), Some(&f.paths.root.join("etc")));
    let map_at = out
        .removed
        .iter()
        .position(|p| *p == f.paths.node_map)
        .unwrap();
    let hooks_at = out
        .removed
        .iter()
        .position(|p| *p == f.paths.drop_in)
        .unwrap();
    assert!(hooks_at < map_at);
    for file in f.all_files() {
        assert!(!file.exists(), "{}", file.display());
    }
    assert!(!f.paths.plugin_root.exists());
    assert!(!f.paths.codex_dir.exists());
    assert!(!f.paths.drop_in_dir.exists());
    assert!(f.bin.is_file());
}

#[test]
fn uninstall_removes_only_cyber_entries_from_a_shared_codex_file() {
    let f = fixture();
    fs::create_dir_all(&f.paths.codex_dir).unwrap();
    fs::write(&f.paths.codex_hooks, user_codex_hooks().to_string()).unwrap();
    f.install_all(&["agent"]);
    let out = f.uninstall(&["agent"]);
    assert!(out.removed.contains(&f.paths.codex_hooks));
    let left = json_of(&f.paths.codex_hooks);
    assert_eq!(left["hooks"]["Stop"], user_codex_hooks()["hooks"]["Stop"]);
    assert!(!left.to_string().contains("--managed"));
    assert!(f.paths.codex_dir.is_dir());
}

#[test]
fn a_foreign_edit_next_to_cyber_entries_does_not_stop_their_removal() {
    let f = fixture();
    f.install_all(&["agent"]);
    let mut hooks = json_of(&f.paths.codex_hooks);
    hooks["hooks"]["Stop"] = json!([{"hooks": [{"type": "command", "command": "/usr/bin/later"}]}]);
    fs::write(&f.paths.codex_hooks, hooks.to_string()).unwrap();
    let out = f.uninstall(&["agent"]);
    assert!(out.left.is_empty(), "{:?}", out.left);
    assert!(out.map_removed);
    assert!(fs::read_to_string(&f.paths.codex_hooks)
        .unwrap()
        .contains("/usr/bin/later"));
}

#[test]
fn a_changed_file_is_left_and_listed_and_the_map_stays() {
    let f = fixture();
    f.install_all(&["agent"]);
    fs::write(&f.paths.drop_in, "{\"hooks\":{},\"edited\":true}").unwrap();
    let mut hooks = json_of(&f.paths.codex_hooks);
    hooks["hooks"]["SessionStart"][0]["hooks"][0]["timeout"] = json!(99);
    fs::write(&f.paths.codex_hooks, hooks.to_string()).unwrap();
    let out = f.uninstall(&["agent"]);
    let mut left = out.left.clone();
    left.sort();
    let mut expected = vec![f.paths.codex_hooks.clone(), f.paths.drop_in.clone()];
    expected.sort();
    assert_eq!(left, expected);
    assert!(!out.map_removed);
    assert!(
        f.paths.drop_in.is_file() && f.paths.codex_hooks.is_file() && f.paths.node_map.is_file()
    );
    assert!(!f.paths.marketplace.exists());
    assert!(!f.paths.codex_pin.exists());
    let map = NodeMap::read(&f.paths.node_map).unwrap().unwrap();
    assert!(map.users.is_empty());
    assert!(map.recorded(&f.paths.drop_in).is_some());
    assert!(map.recorded(&f.paths.marketplace).is_none());
    assert!(f.paths.drop_in_dir.is_dir());
}

#[test]
fn an_administrators_requirements_file_is_never_written_or_removed() {
    let f = fixture();
    fs::create_dir_all(&f.paths.codex_dir).unwrap();
    fs::write(&f.paths.codex_pin, "allow_managed_hooks_only = false\n").unwrap();
    let planned = f.plan_for(&["agent"], &ManagedAgent::ALL).unwrap();
    assert!(planned.map().recorded(&f.paths.codex_pin).is_none());
    install(&planned).unwrap();
    assert_eq!(
        fs::read_to_string(&f.paths.codex_pin).unwrap(),
        "allow_managed_hooks_only = false\n"
    );
    let out = f.uninstall(&["agent"]);
    assert!(!out.removed.contains(&f.paths.codex_pin));
    assert!(f.paths.codex_pin.is_file());
    assert!(f.paths.codex_dir.is_dir());
}

#[test]
fn a_pin_that_someone_edited_is_left() {
    let f = fixture();
    f.install_all(&["agent"]);
    fs::write(&f.paths.codex_pin, "[features]\nhooks = true\nother = 1\n").unwrap();
    let out = f.uninstall(&["agent"]);
    assert!(out.left.contains(&f.paths.codex_pin));
    assert!(!out.map_removed);
}

#[test]
fn uninstall_with_no_map_does_nothing_and_an_unknown_user_is_named() {
    let f = fixture();
    assert_eq!(f.uninstall(&["agent"]), Uninstalled::default());
    f.install_all(&["agent"]);
    let users = vec!["ghost".to_owned()];
    assert!(matches!(
        uninstall(&f.paths, f.env, &accounts(), &users),
        Err(InstallError::Refused(Refusal::UnknownUser(name))) if name == "ghost"
    ));
}

#[test]
fn uninstall_finds_a_user_by_the_name_in_the_map_when_the_account_is_gone() {
    let f = fixture();
    f.install_all(&["agent"]);
    let gone = Fake(BTreeMap::new());
    let users = vec!["agent".to_owned()];
    let out = uninstall(&f.paths, f.env, &gone, &users).unwrap();
    assert!(out.map_removed);
}

#[test]
fn a_stale_temporary_file_does_not_block_a_write() {
    let f = fixture();
    fs::create_dir_all(&f.paths.codex_dir).unwrap();
    let victim = f.dir.path().join("victim");
    fs::write(&victim, "keep").unwrap();
    symlink(&victim, f.paths.codex_dir.join(".hooks.json.tmp")).unwrap();
    f.install_all(&["agent"]);
    assert_eq!(fs::read_to_string(&victim).unwrap(), "keep");
    assert!(f.paths.codex_hooks.is_file());
}

#[test]
fn the_node_map_round_trips_in_the_designs_shape() {
    let mut map = NodeMap::new(2000);
    map.users.insert(
        1001,
        MappedUser {
            name: "agent".to_owned(),
            home: "/home/agent/.cyber".to_owned(),
            unattended: true,
        },
    );
    map.installed
        .insert("/etc/codex/hooks.json".to_owned(), "ab".repeat(32));
    map.created.folders = vec!["/opt/cyber/claude".to_owned(), "/etc/codex".to_owned()];
    let text = map.render();
    assert!(
        text.starts_with("format = 1\nguard_timeout_ms = 2000\n"),
        "{text}"
    );
    assert!(
        text.contains(
            "[users.1001]\nname = \"agent\"\nhome = \"/home/agent/.cyber\"\nunattended = true\n"
        ),
        "{text}"
    );
    assert!(text.contains("[installed]"), "{text}");
    assert!(text.contains("[created]\nfolders = ["), "{text}");
    assert_eq!(NodeMap::parse(&text).unwrap(), map);
    assert!(map.is_unattended(1001) && !map.is_unattended(1002));
    assert!(NodeMap::parse("format = 2\nguard_timeout_ms = 1\n").is_err());
    assert!(NodeMap::parse("format = 1\nguard_timeout_ms = 1\nextra = 1\n").is_err());
    assert!(NodeMap::parse("format = 1\nguard_timeout_ms = 1\n[users.agent]\nname = \"x\"\nhome = \"y\"\nunattended = true\n").is_err());
}

#[test]
fn managed_commands_end_with_managed_for_both_agents() {
    let bin = "/opt/cyber/bin/cyber";
    for (sub, _) in Agent::ClaudeCode.events() {
        assert_eq!(
            Agent::ClaudeCode.command_via(bin, sub, true),
            format!("{bin} hook {sub} --agent claude-code --managed")
        );
        assert_eq!(
            Agent::Codex.command_via(bin, sub, true),
            format!("{bin} hook {sub} --agent codex --managed")
        );
    }
    assert_eq!(
        GuardAgent::ClaudeCode.command_via(bin, true),
        format!("{bin} guard check --agent claude-code --managed")
    );
    assert_eq!(
        GuardAgent::Codex.command_via(bin, true),
        format!("{bin} guard check --agent codex --managed")
    );
    assert_eq!(
        Agent::ClaudeCode.command_via("/a b/cyber", "prompt", true),
        "'/a b/cyber' hook prompt --agent claude-code --managed"
    );
}

#[test]
fn user_level_output_is_unchanged_byte_for_byte() {
    let bin = "/usr/local/bin/cyber";
    let render = |j: &crate::hooks::J| {
        let mut out = String::new();
        j.write(&mut out, 0);
        out
    };
    assert_eq!(
        Agent::ClaudeCode.command(bin, "session-start"),
        "/usr/local/bin/cyber hook session-start"
    );
    assert_eq!(
        Agent::Codex.command(bin, "prompt"),
        "/usr/local/bin/cyber hook prompt --agent codex"
    );
    assert_eq!(
        GuardAgent::ClaudeCode.command(bin),
        "/usr/local/bin/cyber guard check --agent claude-code"
    );
    assert_eq!(
        render(&Agent::ClaudeCode.entry(bin, "session-start")),
        "{\n  \"hooks\": [\n    {\n      \"type\": \"command\",\n      \"command\": \"/usr/local/bin/cyber hook session-start\"\n    }\n  ]\n}"
    );
    assert_eq!(
        render(&Agent::Codex.entry(bin, "session-end")),
        "{\n  \"hooks\": [\n    {\n      \"type\": \"command\",\n      \"command\": \"/usr/local/bin/cyber hook session-end --agent codex\",\n      \"timeout\": 3\n    }\n  ]\n}"
    );
    assert_eq!(
        render(&Agent::Codex.entry(bin, "prompt")),
        "{\n  \"hooks\": [\n    {\n      \"type\": \"command\",\n      \"command\": \"/usr/local/bin/cyber hook prompt --agent codex\",\n      \"additionalContextLimit\": 0\n    }\n  ]\n}"
    );
    assert_eq!(
        render(&GuardAgent::ClaudeCode.entry(bin, 2000, true)),
        "{\n  \"matcher\": \"Bash|Read|Write|Edit|MultiEdit|WebFetch|mcp__.*\",\n  \"hooks\": [\n    {\n      \"type\": \"command\",\n      \"command\": \"/usr/local/bin/cyber guard check --agent claude-code\",\n      \"timeout\": 3,\n      \"onFailure\": \"block\"\n    }\n  ]\n}"
    );
    assert_eq!(
        render(&GuardAgent::Codex.entry(bin, 2000, false)),
        "{\n  \"matcher\": \"^(Bash|apply_patch|mcp__.*)$\",\n  \"hooks\": [\n    {\n      \"type\": \"command\",\n      \"command\": \"/usr/local/bin/cyber guard check --agent codex\",\n      \"timeout\": 3\n    }\n  ]\n}"
    );
    for agent in [
        Agent::ClaudeCode,
        Agent::ClaudeCodeUser,
        Agent::Codex,
        Agent::Cursor,
        Agent::Gemini,
    ] {
        for (_, sub) in agent.events() {
            assert_eq!(agent.entry(bin, sub), agent.entry_via(bin, sub, false));
        }
    }
    for agent in GuardAgent::ALL {
        assert_eq!(
            agent.entry(bin, 2000, true),
            agent.entry_via(bin, 2000, true, false)
        );
        assert_eq!(agent.command(bin), agent.command_via(bin, false));
    }
}

#[test]
fn guard_entries_time_out_after_the_guard_does_for_both_agents() {
    let timeout = |entry: &str| -> u64 {
        let v: Value = serde_json::from_str(entry).unwrap();
        v["hooks"]["PreToolUse"][0]["hooks"][0]["timeout"]
            .as_u64()
            .unwrap()
    };
    for ms in [500u64, 1000, 2000, 2001, 9500] {
        let claude = timeout(&claude_drop_in("/b/cyber", ms));
        let plugin = timeout(&claude_plugin_tree("/b/cyber", ms).hooks_json);
        let codex = codex_merge("", &codex_entries("/b/cyber", ms)).unwrap();
        let codex = timeout(&codex);
        for t in [claude, plugin, codex] {
            assert!(t * 1000 >= ms + 1000, "{t}s vs {ms}ms");
            assert!(t * 1000 > ms);
        }
        assert_eq!(claude, ms.div_ceil(1000) + 1);
    }
}

#[test]
fn the_claude_drop_in_has_the_shape_the_spike_ran() {
    let bin = "/opt/cyber/bin/cyber";
    let drop_in: Value = serde_json::from_str(&claude_drop_in(bin, 2000)).unwrap();
    let session = |sub: &str| {
        json!({"hooks": [{
            "type": "command",
            "command": format!("{bin} hook {sub} --agent claude-code --managed"),
            "timeout": 10
        }]})
    };
    let expected = json!({
        "hooks": {
            "SessionStart": [session("session-start")],
            "UserPromptSubmit": [session("prompt")],
            "SessionEnd": [session("session-end")],
            "PreToolUse": [{
                "matcher": GuardAgent::ClaudeCode.matcher(),
                "hooks": [{
                    "type": "command",
                    "command": format!("{bin} guard check --agent claude-code --managed"),
                    "timeout": 3,
                    "onFailure": "block"
                }]
            }]
        },
        "extraKnownMarketplaces": {
            "cyber-fleet": {"source": {"source": "directory", "path": "/opt/cyber/claude"}}
        },
        "enabledPlugins": {"cyber-node@cyber-fleet": true}
    });
    assert_eq!(drop_in, expected);
    assert!(drop_in.get("env").is_none());
    assert!(claude_drop_in(bin, 2000).ends_with("}\n"));
    assert_eq!(claude_drop_in(bin, 2000), claude_drop_in(bin, 2000));
}

#[test]
fn the_plugin_tree_has_the_spikes_files_and_the_same_hooks_as_the_drop_in() {
    let bin = "/opt/cyber/bin/cyber";
    let tree = claude_plugin_tree(bin, 2000);
    let market: Value = serde_json::from_str(&tree.marketplace).unwrap();
    assert_eq!(market["name"], "cyber-fleet");
    assert_eq!(market["plugins"].as_array().unwrap().len(), 1);
    assert_eq!(market["plugins"][0]["name"], "cyber-node");
    assert_eq!(market["plugins"][0]["source"], "./cyber-node");
    let plugin: Value = serde_json::from_str(&tree.plugin_json).unwrap();
    assert_eq!(plugin["name"], "cyber-node");
    assert_eq!(plugin["version"], "1");
    let hooks: Value = serde_json::from_str(&tree.hooks_json).unwrap();
    let drop_in: Value = serde_json::from_str(&claude_drop_in(bin, 2000)).unwrap();
    assert_eq!(hooks["hooks"], drop_in["hooks"]);
    assert_eq!(
        claude_plugin_tree("/other/cyber", 9000).plugin_json,
        tree.plugin_json
    );
    assert_eq!(
        claude_plugin_tree("/other/cyber", 9000).marketplace,
        tree.marketplace
    );
}

#[test]
fn the_codex_entries_use_the_user_level_shapes_with_the_managed_commands() {
    let bin = "/opt/cyber/bin/cyber";
    let merged: Value =
        serde_json::from_str(&codex_merge("", &codex_entries(bin, 2000)).unwrap()).unwrap();
    assert_eq!(
        merged["hooks"]["PreToolUse"][0],
        json!({
            "matcher": "^(Bash|apply_patch|mcp__.*)$",
            "hooks": [{
                "type": "command",
                "command": format!("{bin} guard check --agent codex --managed"),
                "timeout": 3
            }]
        })
    );
    assert_eq!(
        merged["hooks"]["SessionEnd"][0]["hooks"][0],
        json!({
            "type": "command",
            "command": format!("{bin} hook session-end --agent codex --managed"),
            "timeout": 3
        })
    );
    assert_eq!(
        merged["hooks"]["SessionStart"][0]["hooks"][0]["additionalContextLimit"],
        json!(0)
    );
    assert_eq!(merged["hooks"].as_object().unwrap().len(), 4);
}

#[test]
fn managed_ours_needs_the_program_and_the_flag() {
    assert!(is_managed_ours(
        "/opt/cyber/bin/cyber hook prompt --agent codex --managed"
    ));
    assert!(is_managed_ours(
        "'/opt/my bin/cyber' guard check --agent codex --managed"
    ));
    assert!(!is_managed_ours(
        "/opt/cyber/bin/cyber hook prompt --agent codex"
    ));
    assert!(!is_managed_ours("/usr/bin/other hook prompt --managed"));
    assert!(!is_managed_ours(
        "/opt/cyber/bin/cyber-old hook prompt --managed"
    ));
    assert!(!is_managed_ours(
        "/opt/cyber/bin/cyber hook prompt --managed-not"
    ));
    assert!(!is_managed_ours(""));
}

#[test]
fn the_codex_hash_covers_only_cyber_entries_and_is_order_free() {
    let entries = codex_entries("/b/cyber", 2000);
    let alone = codex_merge("", &entries).unwrap();
    let shared = codex_merge(&user_codex_hooks().to_string(), &entries).unwrap();
    assert_eq!(
        files::codex_hash_of_text(&alone),
        files::codex_hash_of_text(&shared)
    );
    assert_eq!(
        files::codex_hash_of_text(&alone),
        Some(files::codex_hash_of_entries(&entries))
    );
    let other = codex_entries("/b/cyber", 3000);
    assert_ne!(
        files::codex_hash_of_entries(&entries),
        files::codex_hash_of_entries(&other)
    );
}
