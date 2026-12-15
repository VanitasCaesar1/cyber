use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use cyber_core::fleet::hooks_cli::{
    self, Deep, InstallRequest, StatusInputs, HIDDEN_BY_MDM, REFUSED,
};
use cyber_core::fleet::local_apply;
use cyber_core::fleet::managed::{
    Account, Accounts, AccountsByUid, Env, ManagedAgent, NodeMap, Paths, PlistReader, UserArg,
};
use cyber_core::fleet::Node;
use cyber_core::org::common::{Time, Ulid};
use serde_json::{json, Value};
use time::OffsetDateTime;

fn me() -> u32 {
    let out = Command::new("id").arg("-u").output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse().unwrap()
}

struct Directory {
    by_name: BTreeMap<String, Account>,
}

impl Accounts for Directory {
    fn lookup(&self, name: &str) -> Option<Account> {
        self.by_name.get(name).cloned()
    }
}

impl AccountsByUid for Directory {
    fn home_of(&self, uid: u32) -> Option<PathBuf> {
        self.by_name
            .values()
            .find(|a| a.uid == uid)
            .map(|a| a.home.clone())
    }
}

struct Plists(BTreeMap<PathBuf, Value>);

impl PlistReader for Plists {
    fn read(&self, path: &Path) -> Option<Value> {
        self.0.get(path).cloned()
    }
}

struct Fixture {
    dir: tempfile::TempDir,
    paths: Paths,
    env: Env,
    bin: PathBuf,
    accounts: Directory,
}

fn node() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(dir.path()).unwrap();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o755)).unwrap();
    let bin = root.join("opt/cyber/bin/cyber");
    fs::create_dir_all(bin.parent().unwrap()).unwrap();
    fs::write(&bin, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
    let mut by_name = BTreeMap::new();
    for (name, uid) in [("agent", me()), ("ops", me() + 1)] {
        let home = root.join("home").join(name);
        fs::create_dir_all(&home).unwrap();
        by_name.insert(name.to_owned(), Account { uid, home });
    }
    Fixture {
        paths: Paths::under_for(&root, false),
        env: Env {
            euid: me(),
            trusted_owner: me(),
        },
        bin,
        accounts: Directory { by_name },
        dir,
    }
}

fn none() -> Plists {
    Plists(BTreeMap::new())
}

fn users(names: &[&str]) -> Vec<UserArg> {
    names
        .iter()
        .map(|name| UserArg {
            name: (*name).to_owned(),
            home: None,
        })
        .collect()
}

impl Fixture {
    fn install(&self, plist: &Plists, names: &[&str], check: bool) -> hooks_cli::Out {
        hooks_cli::install(
            &self.paths,
            self.env,
            &self.accounts,
            plist,
            &self.bin,
            &InstallRequest {
                users: &users(names),
                agents: &[],
                guard_timeout_ms: 2000,
                check,
            },
        )
    }

    fn status(&self, plist: &Plists, user: Option<&str>) -> hooks_cli::HooksStatus {
        self.status_with(plist, user, &self.bin, None)
    }

    fn status_with(
        &self,
        plist: &Plists,
        user: Option<&str>,
        bin: &Path,
        deep: Option<Deep<'_>>,
    ) -> hooks_cli::HooksStatus {
        hooks_cli::read_status(&StatusInputs {
            paths: &self.paths,
            accounts: &self.accounts,
            by_uid: &self.accounts,
            plist,
            bin,
            user,
            deep,
        })
        .unwrap()
    }
}

fn cyber(args: &[&str]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cyber"));
    for (marker, _) in cyber_core::accept::AGENT_MARKERS {
        cmd.env_remove(marker);
    }
    cmd.args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn install_as_a_user_other_than_root_exits_2_with_the_not_root_message() {
    if local_apply::is_root() {
        return;
    }
    let out = cyber(&["fleet", "hooks", "install", "--user", "nobody"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("must run as root"));
    let check = cyber(&["fleet", "hooks", "install", "--user", "nobody", "--check"]);
    assert_eq!(check.status.code(), Some(2));
    let uninstall = cyber(&["fleet", "hooks", "uninstall", "--user", "nobody"]);
    assert_eq!(uninstall.status.code(), Some(2));
    assert!(text(&uninstall.stderr).contains("must run as root"));
}

#[test]
fn a_home_that_no_user_lists_exits_2() {
    let out = cyber(&[
        "fleet", "hooks", "install", "--user", "a", "--home", "b=/x", "--check",
    ]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("no --user lists"));
    let bad = cyber(&["fleet", "hooks", "install", "--user", "a", "--home", "nope"]);
    assert_eq!(bad.status.code(), Some(2));
}

#[test]
fn check_exits_1_on_a_change_and_0_when_nothing_would_change() {
    let n = node();
    let before = n.install(&none(), &["agent"], true);
    assert_eq!(before.code, 1, "{}", before.stderr);
    assert!(before.stdout.contains("--- /dev/null"));
    assert!(before
        .stdout
        .contains(&n.paths.drop_in.display().to_string()));
    assert!(!n.paths.node_map.exists());
    let wrote = n.install(&none(), &["agent"], false);
    assert_eq!(wrote.code, 0, "{}", wrote.stderr);
    for path in [&n.paths.drop_in, &n.paths.codex_hooks, &n.paths.node_map] {
        assert!(
            wrote.stdout.contains(&format!("Wrote {}", path.display())),
            "{}",
            wrote.stdout
        );
    }
    let after = n.install(&none(), &["agent"], true);
    assert_eq!(after.code, 0, "{}", after.stdout);
    assert!(after.stdout.is_empty());
    let again = n.install(&none(), &["agent"], false);
    assert!(again.stdout.contains("Nothing to write"));
}

#[test]
fn a_refusal_exits_2_and_names_the_path() {
    let n = node();
    fs::create_dir_all(n.paths.drop_in.parent().unwrap()).unwrap();
    fs::write(&n.paths.drop_in, "{\"someone\": \"else\"}\n").unwrap();
    let out = n.install(&none(), &["agent"], false);
    assert_eq!(out.code, REFUSED);
    assert!(out.stderr.contains(&n.paths.drop_in.display().to_string()));
    let unknown = n.install(&none(), &["nobody"], false);
    assert_eq!(unknown.code, REFUSED);
    assert!(unknown.stderr.contains("nobody"));
    let not_root = hooks_cli::install(
        &n.paths,
        Env {
            euid: me() + 1,
            trusted_owner: me(),
        },
        &n.accounts,
        &none(),
        &n.bin,
        &InstallRequest {
            users: &users(&["agent"]),
            agents: &[],
            guard_timeout_ms: 2000,
            check: false,
        },
    );
    assert_eq!(not_root.code, REFUSED);
    assert!(not_root.stderr.contains("must run as root"));
}

#[test]
fn status_json_has_the_fields_the_design_names() {
    let n = node();
    n.install(&none(), &["agent"], false);
    let status = n.status(&none(), None);
    let value = serde_json::to_value(&status).unwrap();
    for key in [
        "mapped",
        "users",
        "agents",
        "rerun",
        "disagreements",
        "sudo_without_password",
        "unmapped_users",
        "ok",
    ] {
        assert!(value.get(key).is_some(), "{key} in {value}");
    }
    let agents = value["agents"].as_array().unwrap();
    assert_eq!(agents.len(), 2);
    for row in agents {
        for key in [
            "agent",
            "installed",
            "allowed",
            "why",
            "unpinned",
            "user_off",
        ] {
            assert!(row.get(key).is_some(), "{key} in {row}");
        }
    }
    assert_eq!(value["users"], json!(["agent"]));
    assert_eq!(value["ok"], json!(true));
    let out = hooks_cli::render_status(&status, &n.paths);
    assert_eq!(out.code, 0, "{}", out.stdout);
    assert!(out.stdout.contains("claude-code"));
    assert!(out.stdout.contains("installed yes, allowed yes, why none"));
}

#[test]
fn status_through_the_binary_prints_json_with_the_same_fields() {
    let out = cyber(&["fleet", "hooks", "status", "--json"]);
    assert!(matches!(out.status.code(), Some(0) | Some(1)));
    let value: Value = serde_json::from_str(text(&out.stdout).trim()).unwrap();
    for key in ["mapped", "agents", "rerun", "disagreements", "ok"] {
        assert!(value.get(key).is_some(), "{key} in {value}");
    }
}

#[test]
fn status_on_a_machine_without_a_node_map_exits_1() {
    let n = node();
    let status = n.status(&none(), None);
    assert!(!status.mapped);
    let out = hooks_cli::render_status(&status, &n.paths);
    assert_eq!(out.code, 1);
    assert!(out.stdout.contains("No managed hooks"));
    assert!(hooks_cli::summary(&status).is_empty());
}

fn mdm(n: &Fixture, merge: bool) -> Plists {
    let mut policy = json!({"permissions": {"deny": []}});
    if merge {
        policy["managedSourcesBehavior"] = json!("merge");
    }
    Plists(BTreeMap::from([(n.paths.claude_plist(), policy)]))
}

#[test]
fn a_hidden_by_mdm_fixture_prints_cuj_4s_message_and_status_exits_1() {
    let n = node();
    let hidden = mdm(&n, false);
    let out = n.install(&hidden, &["agent"], false);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(out.stdout.contains(HIDDEN_BY_MDM), "{}", out.stdout);
    assert_eq!(
        HIDDEN_BY_MDM,
        "Claude Code reads an MDM policy on this Mac instead of Cyber's drop-in. Ask its administrator to set managedSourcesBehavior to \"merge\", or to add Cyber's hooks to it."
    );
    let status = n.status(&hidden, None);
    let claude = status
        .agents
        .iter()
        .find(|r| r.agent == "claude-code")
        .unwrap();
    assert!(claude.installed && !claude.allowed);
    assert_eq!(claude.why, "hidden_by_mdm");
    assert!(!status.ok);
    let rendered = hooks_cli::render_status(&status, &n.paths);
    assert_eq!(rendered.code, 1);
    assert!(rendered.stdout.contains("why hidden_by_mdm"));
    assert!(rendered.stdout.contains(HIDDEN_BY_MDM));
    let summary = hooks_cli::summary(&status).join("\n");
    assert!(summary.contains("installed, not allowed (hidden_by_mdm)"));

    let merged = n.install(&mdm(&n, true), &["agent"], false);
    assert!(!merged.stdout.contains(HIDDEN_BY_MDM));
    assert!(n.status(&mdm(&n, true), None).ok);
}

#[test]
fn status_exits_1_when_an_agent_is_not_installed_and_a_user_filter_must_be_mapped() {
    let n = node();
    n.install(&none(), &["agent"], false);
    fs::write(&n.paths.drop_in, "{}\n").unwrap();
    let status = n.status(&none(), None);
    assert!(!status.ok);
    assert_eq!(hooks_cli::render_status(&status, &n.paths).code, 1);
    let refused = hooks_cli::read_status(&StatusInputs {
        paths: &n.paths,
        accounts: &n.accounts,
        by_uid: &n.accounts,
        plist: &none(),
        bin: &n.bin,
        user: Some("ops"),
        deep: None,
    });
    assert!(refused.is_err());
}

#[test]
fn an_agent_chosen_with_the_flag_is_the_only_one_status_demands() {
    let n = node();
    let out = hooks_cli::install(
        &n.paths,
        n.env,
        &n.accounts,
        &none(),
        &n.bin,
        &InstallRequest {
            users: &users(&["agent"]),
            agents: &[ManagedAgent::ClaudeCode],
            guard_timeout_ms: 2000,
            check: false,
        },
    );
    assert_eq!(out.code, 0);
    let status = n.status(&none(), None);
    assert_eq!(status.agents.len(), 1);
    assert!(status.ok);
}

#[test]
fn hooks_this_release_would_write_differently_mean_the_root_step_must_run_again() {
    let n = node();
    n.install(&none(), &["agent"], false);
    assert!(!n.status(&none(), None).rerun);
    let mut map = NodeMap::read(&n.paths.node_map).unwrap().unwrap();
    let recorded = n.paths.drop_in.to_string_lossy().into_owned();
    map.installed.insert(recorded, "0".repeat(64));
    std::fs::write(&n.paths.node_map, map.render()).unwrap();
    let status = n.status(&none(), None);
    assert!(status.rerun);
    let out = hooks_cli::render_status(&status, &n.paths);
    assert!(out.stdout.contains("The root step must run again"));
    assert!(hooks_cli::summary(&status)
        .join("\n")
        .contains("The root step must run again"));
}

#[test]
fn status_run_from_another_binary_compares_with_the_program_the_hooks_name() {
    let n = node();
    n.install(&none(), &["agent"], false);
    let other = n.dir.path().join("usr/local/bin/cyber");
    assert!(!n.status_with(&none(), None, &other, None).rerun);
}

fn attended_node_toml(home: &Path) {
    let node = Node {
        node_id: Ulid::try_from("01J000000000000000000000A1".to_owned()).unwrap(),
        attended: true,
        org_id: None,
        hub: None,
        keyset_fingerprint: None,
        joined_at: Time::try_from(OffsetDateTime::now_utc()).unwrap(),
    };
    node.write(home).unwrap();
}

#[test]
fn a_node_toml_that_says_attended_disagrees_with_the_pin() {
    let n = node();
    n.install(&none(), &["agent"], false);
    let map = NodeMap::read(&n.paths.node_map).unwrap().unwrap();
    let home = PathBuf::from(&map.users[&me()].home);
    fs::create_dir_all(&home).unwrap();
    attended_node_toml(&home);
    let status = n.status(&none(), None);
    assert_eq!(status.disagreements.len(), 1);
    assert_eq!(status.disagreements[0].user, "agent");
    assert!(hooks_cli::render_status(&status, &n.paths)
        .stdout
        .contains("Disagreement"));
}

#[test]
fn the_deep_status_warns_about_sudo_and_names_unmapped_users_with_agent_folders() {
    let n = node();
    n.install(&none(), &["agent"], false);
    let ops_home = n.accounts.by_name["ops"].home.clone();
    fs::create_dir_all(ops_home.join(".claude")).unwrap();
    let roots = vec![n.dir.path().join("home")];
    let yes = |_: &str| Some(true);
    let status = n.status_with(
        &none(),
        None,
        &n.bin,
        Some(Deep {
            sudo: &yes,
            home_roots: &roots,
            root: true,
        }),
    );
    assert_eq!(status.sudo_without_password, vec!["agent".to_owned()]);
    assert_eq!(status.unmapped_users, vec!["ops".to_owned()]);
    let out = hooks_cli::render_status(&status, &n.paths);
    assert!(out.stdout.contains("can run sudo without a password"));
    assert!(out.stdout.contains("not mapped: ops"));

    let not_root = n.status_with(
        &none(),
        None,
        &n.bin,
        Some(Deep {
            sudo: &yes,
            home_roots: &roots,
            root: false,
        }),
    );
    assert!(not_root.unmapped_users.is_empty());
    let no = |_: &str| Some(false);
    let quiet = n.status_with(
        &none(),
        Some("agent"),
        &n.bin,
        Some(Deep {
            sudo: &no,
            home_roots: &roots,
            root: true,
        }),
    );
    assert!(quiet.sudo_without_password.is_empty());
    assert!(quiet.unmapped_users.is_empty());
}

#[test]
fn uninstall_removes_the_files_when_no_user_is_left_and_prints_each_path() {
    let n = node();
    n.install(&none(), &["agent", "ops"], false);
    let names = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let first = hooks_cli::uninstall(&n.paths, n.env, &n.accounts, &none(), &names(&["agent"]));
    assert_eq!(first.code, 0, "{}", first.stderr);
    assert!(first.stdout.contains("Removed agent from the node map."));
    assert!(first.stdout.contains("1 user is still mapped"));
    assert!(n.paths.drop_in.exists());
    let last = hooks_cli::uninstall(&n.paths, n.env, &n.accounts, &none(), &names(&["ops"]));
    assert!(
        last.stdout
            .contains(&format!("Removed {}", n.paths.drop_in.display())),
        "{}",
        last.stdout
    );
    assert!(!n.paths.drop_in.exists());
    assert!(!n.paths.node_map.exists());
    let nothing = hooks_cli::uninstall(&n.paths, n.env, &n.accounts, &none(), &names(&["ops"]));
    assert!(nothing.stdout.contains("no node map"));
}

#[test]
fn uninstall_names_a_file_it_left_because_someone_changed_it() {
    let n = node();
    n.install(&none(), &["agent"], false);
    fs::write(&n.paths.drop_in, "{\"edited\": true}\n").unwrap();
    let out = hooks_cli::uninstall(&n.paths, n.env, &n.accounts, &none(), &["agent".to_owned()]);
    assert!(
        out.stdout
            .contains(&format!("Left {}", n.paths.drop_in.display())),
        "{}",
        out.stdout
    );
    assert!(n.paths.node_map.exists());
}

#[test]
fn apply_attended_is_refused_for_a_mapped_uid() {
    let n = node();
    assert_eq!(
        local_apply::attended_refusal(&n.paths.node_map, me(), Some(true)),
        None
    );
    n.install(&none(), &["agent"], false);
    let why = local_apply::attended_refusal(&n.paths.node_map, me(), Some(true)).unwrap();
    assert!(why.contains("agent"), "{why}");
    assert!(why.contains("--attended"));
    assert_eq!(
        local_apply::attended_refusal(&n.paths.node_map, me(), Some(false)),
        None
    );
    assert_eq!(
        local_apply::attended_refusal(&n.paths.node_map, me() + 7, Some(true)),
        None
    );
    assert_eq!(
        local_apply::mapped_user(&n.paths.node_map, me())
            .unwrap()
            .name,
        "agent"
    );
}

#[test]
fn every_subcommand_has_help_text() {
    let group = text(&cyber(&["fleet", "hooks", "--help"]).stdout);
    for word in ["install", "uninstall", "status"] {
        assert!(group.contains(word), "{group}");
    }
    let install = text(&cyber(&["fleet", "hooks", "install", "--help"]).stdout);
    for flag in [
        "--user",
        "--home",
        "--agent",
        "--guard-timeout",
        "--check",
        "claude-code",
        "codex",
    ] {
        assert!(install.contains(flag), "{flag} in {install}");
    }
    let uninstall = text(&cyber(&["fleet", "hooks", "uninstall", "--help"]).stdout);
    assert!(uninstall.contains("--user"));
    let status = text(&cyber(&["fleet", "hooks", "status", "--help"]).stdout);
    assert!(status.contains("--user") && status.contains("--json"));
    let fleet = text(&cyber(&["fleet", "--help"]).stdout);
    assert!(fleet.contains("hooks"));
}

#[test]
fn the_managed_guard_counts_as_installed_and_its_on_failure_is_read_from_the_drop_in() {
    use cyber_core::hooks::{managed_guard_entry, GuardAgent};
    let n = node();
    assert_eq!(
        managed_guard_entry(&n.paths, GuardAgent::ClaudeCode).unwrap(),
        None
    );
    n.install(&none(), &["agent"], false);
    let claude = managed_guard_entry(&n.paths, GuardAgent::ClaudeCode)
        .unwrap()
        .unwrap();
    assert_eq!(claude.on_failure.as_deref(), Some("block"));
    assert!(claude.fail_closed);
    assert!(claude
        .command
        .ends_with("guard check --agent claude-code --managed"));
    let codex = managed_guard_entry(&n.paths, GuardAgent::Codex)
        .unwrap()
        .unwrap();
    assert!(!codex.fail_closed);
}
