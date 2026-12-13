use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use clap::Parser;
use cyber_core::hooks::AgentDirs;
use cyber_core::skills::{Ctx, Lookup};

use super::*;

#[path = "../../../tests/installed_fixture/mod.rs"]
mod installed_fixture;

fn leaked(text: String) -> Files<'static> {
    let bytes: &'static [u8] = Box::leak(text.into_bytes().into_boxed_slice());
    Box::leak(Box::new([("index.toml", bytes)]))
}

#[derive(Parser)]
struct Cli {
    #[command(flatten)]
    args: Args,
}

fn args(words: &[&str]) -> Args {
    let mut all = vec!["cyber"];
    all.extend_from_slice(words);
    Cli::parse_from(all).args
}

fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn skill(name: &str) -> String {
    format!("---\nname: {name}\ndescription: About {name}\n---\n")
}

fn exe(path: &Path) {
    put(path, "#!/bin/sh\nexit 0\n");
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

struct Fixture {
    _dir: tempfile::TempDir,
    world: World,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let user = base.join("user");
    let home = base.join("cyber");
    let folder = base.join("project");
    fs::create_dir_all(&folder).unwrap();
    for name in ["design", "ops-tool"] {
        put(
            &user.join(format!(".claude/skills/{name}/SKILL.md")),
            &skill(name),
        );
    }
    for name in ["cx", "cx-extra", "qu\"ote\\d"] {
        put(
            &user.join(format!(".agents/skills/{name}/SKILL.md")),
            &skill(name),
        );
    }
    put(
        &home.join("loadouts/web.toml"),
        "protocol = \"CYBER_V1\"\ninstincts = [\"one\"]\n",
    );
    put(
        &home.join("instincts/one.toml"),
        "protocol = \"CYBER_V1\"\nskills = [\"design\", \"cx\"]\n",
    );
    exe(&base.join("bin/claude"));
    exe(&base.join("bin/codex"));
    let world = World {
        ctx: Ctx {
            home,
            dirs: AgentDirs {
                user_home: Some(user.clone()),
                claude_config_dir: None,
                codex_home: Some(user.join(".codex")),
            },
            lookup: Lookup::system(),
        },
        folder,
        path: base.join("bin").display().to_string(),
        own: None,
        pid: 4000,
        parent: 3999,
        launched: None,
        first_party: leaked(installed_fixture::index_text(&[])),
    };
    Fixture { _dir: dir, world }
}

fn strings(list: &[OsString]) -> Vec<String> {
    list.iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn claude_gets_one_settings_argument_before_the_persons_own() {
    let f = fixture();
    let got = plan(
        Which::Claude,
        &args(&["--loadout", "web", "-p", "hello"]),
        &f.world,
        false,
    )
    .unwrap();
    assert_eq!(got.program, PathBuf::from(&f.world.path).join("claude"));
    assert_eq!(
        strings(&got.args),
        [
            "--settings",
            r#"{"skillOverrides":{"ops-tool":"off"}}"#,
            "-p",
            "hello"
        ]
    );
    let var = |k: &str| {
        got.vars
            .iter()
            .find(|(n, _)| *n == k)
            .map(|(_, v)| v.clone())
    };
    assert_eq!(var("CYBER_LOADOUT").as_deref(), Some("web"));
    assert_eq!(var("CYBER_LOADOUT_VIA").as_deref(), Some("flag"));
    assert_eq!(var("CYBER_LAUNCHED").as_deref(), Some("4000"));
    assert_eq!(var("CYBER_LOADOUT_HASH").map(|h| h.len()), Some(64));
    assert_eq!(
        got.notice.as_deref(),
        Some("cyber: web: 1 skills on, 1 hidden, nothing visible")
    );
}

#[test]
fn codex_is_built_and_hides_by_skill_md_path_with_escaping_when_the_switch_is_on() {
    let f = fixture();
    let got = plan(
        Which::Codex,
        &args(&["--loadout", "web", "exec", "go"]),
        &f.world,
        true,
    )
    .unwrap();
    let user = f.world.ctx.dirs.user_home.clone().unwrap();
    let escaped = format!("{}/.agents/skills/qu\\\"ote\\\\d/SKILL.md", user.display());
    let extra = format!("{}/.agents/skills/cx-extra/SKILL.md", user.display());
    assert_eq!(got.args.len(), 4);
    assert_eq!(strings(&got.args)[0], "-c");
    assert_eq!(
        strings(&got.args)[1],
        format!(
            "skills.config=[{{path=\"{extra}\",enabled=false}},{{path=\"{escaped}\",enabled=false}}]"
        )
    );
    assert_eq!(strings(&got.args)[2..], ["exec", "go"]);
    assert_eq!(got.program, PathBuf::from(&f.world.path).join("codex"));
    assert!(got
        .vars
        .iter()
        .any(|(k, v)| *k == "CYBER_LOADOUT" && v == "web"));
    assert!(got
        .notice
        .as_deref()
        .unwrap()
        .starts_with("cyber: web: 1 skills on, 2 hidden"));
}

#[test]
fn codex_hides_nested_and_codex_home_skills_and_counts_plugin_skills_as_visible() {
    let f = fixture();
    let user = f.world.ctx.dirs.user_home.clone().unwrap();
    put(
        &user.join(".agents/skills/synced/abc/dup/SKILL.md"),
        &skill("dup"),
    );
    put(&user.join(".agents/skills/dup/SKILL.md"), &skill("dup"));
    put(
        &user.join(".codex/skills/home-made/SKILL.md"),
        &skill("home-made"),
    );
    put(
        &user.join(".codex/config.toml"),
        "[plugins.\"draft@market\"]\nenabled = true\n",
    );
    for name in ["write", "review"] {
        put(
            &user.join(format!(
                ".codex/plugins/cache/market/draft/1.0.0/skills/{name}/SKILL.md"
            )),
            &skill(name),
        );
    }
    let got = plan(Which::Codex, &args(&["--loadout", "web"]), &f.world, true).unwrap();
    let config = strings(&got.args)[1].clone();
    let user = user.display();
    for tail in [
        ".agents/skills/cx-extra",
        ".agents/skills/dup",
        ".agents/skills/synced/abc/dup",
        ".codex/skills/home-made",
    ] {
        let entry = format!("{{path=\"{user}/{tail}/SKILL.md\",enabled=false}}");
        assert!(config.contains(&entry), "{config}");
    }
    assert!(!config.contains("draft"), "{config}");
    assert_eq!(
        got.notice.as_deref(),
        Some("cyber: web: 1 skills on, 4 hidden, 2 visible (plugin: 2)")
    );
}

#[test]
fn codex_fails_open_with_the_release_reason_while_the_switch_is_off() {
    let f = fixture();
    let got = plan(
        Which::Codex,
        &args(&["--loadout", "web", "exec"]),
        &f.world,
        false,
    )
    .unwrap();
    assert_eq!(strings(&got.args), ["exec"]);
    assert!(got.vars.is_empty());
    assert_eq!(
        got.notice.as_deref(),
        Some("cyber: web not applied: codex loadouts come in 1.2.2; starting codex unchanged")
    );
    const { assert!(!CODEX_LOADOUTS) };
    assert_eq!(CODEX_LOADOUTS_REASON, "codex loadouts come in 1.2.2");
}

#[test]
fn codex_with_no_loadout_runs_the_agent_alone_in_both_states() {
    let f = fixture();
    for on in [false, true] {
        let got = plan(Which::Codex, &args(&["exec"]), &f.world, on).unwrap();
        assert_eq!(strings(&got.args), ["exec"]);
        assert!(got.vars.is_empty() && got.notice.is_none());
        let none = plan(
            Which::Codex,
            &args(&["--loadout", "none", "exec"]),
            &f.world,
            on,
        )
        .unwrap();
        assert!(none.vars.is_empty() && none.notice.is_none());
    }
}

#[test]
fn codex_fails_open_for_a_skill_path_it_cannot_take() {
    let f = fixture();
    let user = f.world.ctx.dirs.user_home.clone().unwrap();
    put(
        &user.join(".agents/skills/line\nbreak/SKILL.md"),
        &skill("line-break"),
    );
    let got = plan(Which::Codex, &args(&["--loadout", "web"]), &f.world, true).unwrap();
    assert!(got.args.is_empty() && got.vars.is_empty());
    assert_eq!(
        got.notice.as_deref(),
        Some("cyber: web not applied: a skill path Codex can't take; starting codex unchanged")
    );
}

#[test]
fn the_persons_own_settings_and_skills_config_are_passed_as_given() {
    let f = fixture();
    for words in [
        vec!["--loadout", "web", "--settings", "x.json"],
        vec!["--loadout", "web", "--settings=x.json"],
    ] {
        let got = plan(Which::Claude, &args(&words), &f.world, true).unwrap();
        assert!(got.vars.is_empty());
        assert_eq!(
            got.notice.as_deref(),
            Some("cyber: web not applied: your --settings is passed as given; starting claude unchanged")
        );
        assert_eq!(strings(&got.args), words[2..]);
    }
    for words in [
        vec!["-c", "skills.config=[]"],
        vec!["--config", "skills.config=[]"],
        vec!["--config=skills.config=[]"],
        vec!["-c=skills.config=[]"],
        vec!["-cskills.config=[]"],
        vec!["-c", "model=x", "-c", "skills.config=[]"],
    ] {
        let mut all = vec!["--loadout", "web"];
        all.extend(words.iter());
        let got = plan(Which::Codex, &args(&all), &f.world, true).unwrap();
        assert!(got.vars.is_empty(), "{words:?}");
        assert_eq!(
            got.notice.as_deref(),
            Some("cyber: web not applied: your skills config is passed as given; starting codex unchanged"),
            "{words:?}"
        );
    }
    let fine = plan(
        Which::Codex,
        &args(&["--loadout", "web", "-c", "model=\"x\"", "exec"]),
        &f.world,
        true,
    )
    .unwrap();
    assert!(fine.notice.as_deref().unwrap().starts_with("cyber: web: "));
}

#[test]
fn a_launcher_that_started_this_one_is_a_loop() {
    let mut f = fixture();
    for id in ["4000", "3999"] {
        f.world.launched = Some(id.to_owned());
        let refused = plan(Which::Claude, &args(&[]), &f.world, false).unwrap_err();
        assert_eq!(
            refused.0,
            "cyber: the claude on PATH runs cyber claude again; run the real claude by its path"
        );
    }
    f.world.launched = Some("1234".to_owned());
    assert!(plan(Which::Claude, &args(&[]), &f.world, false).is_ok());
    f.world.launched = Some("not a number".to_owned());
    assert!(plan(Which::Claude, &args(&[]), &f.world, false).is_ok());
}

#[test]
fn without_a_real_agent_on_path_the_launcher_says_so() {
    let mut f = fixture();
    f.world.path = String::new();
    let refused = plan(Which::Codex, &args(&["--loadout", "web"]), &f.world, true).unwrap_err();
    assert_eq!(refused.0, "cyber: no codex on PATH besides cyber");
}

#[test]
fn the_default_for_the_folder_or_profile_is_used_when_no_flag_is_given() {
    let f = fixture();
    let cfg = format!(
        "loadout_defaults = [\"project:{}=web\"]\n",
        f.world.folder.display()
    );
    put(&f.world.ctx.home.join("config.toml"), &cfg);
    let got = plan(Which::Claude, &args(&["-p", "x"]), &f.world, false).unwrap();
    assert!(got
        .vars
        .iter()
        .any(|(k, v)| *k == "CYBER_LOADOUT_VIA" && v == "project"));
    let none = plan(
        Which::Claude,
        &args(&["--loadout", "none", "-p", "x"]),
        &f.world,
        false,
    )
    .unwrap();
    assert!(none.vars.is_empty() && none.notice.is_none());
    assert_eq!(strings(&none.args), ["-p", "x"]);
}

#[test]
fn quiet_drops_the_line_but_not_the_loadout() {
    let f = fixture();
    let got = plan(
        Which::Claude,
        &args(&["--quiet", "--loadout", "web"]),
        &f.world,
        false,
    )
    .unwrap();
    assert!(got.notice.is_none());
    assert!(got.vars.iter().any(|(k, _)| *k == "CYBER_LOADOUT"));
}

#[test]
fn everything_from_the_first_other_argument_belongs_to_the_agent() {
    let a = args(&[
        "--quiet",
        "--loadout",
        "web",
        "--resume",
        "--loadout",
        "x",
        "--help",
    ]);
    assert_eq!(a.loadout.as_deref(), Some("web"));
    assert!(a.quiet);
    assert_eq!(strings(&a.rest), ["--resume", "--loadout", "x", "--help"]);
    let b = args(&["--loadout", "web", "--", "--quiet", "-h"]);
    assert_eq!(strings(&b.rest), ["--quiet", "-h"]);
    let c = args(&["hello", "--loadout", "web", "--version"]);
    assert_eq!(c.loadout, None);
    assert_eq!(strings(&c.rest), ["hello", "--loadout", "web", "--version"]);
}

const SHOP: &str = "shop";

fn installed(f: &Fixture) -> installed_fixture::Form {
    let user = f.world.ctx.dirs.user_home.clone().unwrap();
    installed_fixture::guard(&user.join(".claude"));
    installed_fixture::install(&f.world.ctx.home, SHOP, &["feel", "frontend"])
}

fn var(got: &Plan, key: &str) -> Option<String> {
    got.vars
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v.clone())
}

fn open_with(f: &Fixture, words: &[&str], reason: &str) {
    let got = plan(Which::Claude, &args(words), &f.world, true).unwrap();
    assert_eq!(
        got.notice.as_deref(),
        Some(format!("cyber: {SHOP} not applied: {reason}; starting claude unchanged").as_str()),
        "{words:?}"
    );
    assert!(got.vars.is_empty(), "{:?}", got.vars);
    assert!(
        !strings(&got.args).iter().any(|a| a == "--plugin-dir"),
        "{:?}",
        got.args
    );
}

const SHOP_CHANGED: &str = "installed loadout shop changed on disk; cyber add shop reinstalls it";

#[test]
fn an_installed_loadout_adds_its_plugin_folder_the_variable_and_the_installed_count() {
    let f = fixture();
    let form = installed(&f);
    let got = plan(
        Which::Claude,
        &args(&["--loadout", SHOP, "-p", "hello"]),
        &f.world,
        false,
    )
    .unwrap();
    let plugin = form.dir.join("plugin").display().to_string();
    assert_eq!(
        strings(&got.args),
        [
            "--plugin-dir",
            plugin.as_str(),
            "--settings",
            r#"{"skillOverrides":{"design":"off","ops-tool":"off"}}"#,
            "-p",
            "hello"
        ]
    );
    assert_eq!(var(&got, "CYBER_INSTALLED").as_deref(), Some(SHOP));
    assert_eq!(var(&got, "CYBER_LOADOUT").as_deref(), Some(SHOP));
    assert_eq!(var(&got, "CYBER_LOADOUT_VIA").as_deref(), Some("flag"));
    assert_eq!(var(&got, "CYBER_LAUNCHED").as_deref(), Some("4000"));
    assert_eq!(var(&got, "CYBER_LOADOUT_HASH").map(|h| h.len()), Some(64));
    assert_eq!(
        got.notice.as_deref(),
        Some("cyber: shop: 2 skills on (2 installed), 2 hidden, nothing visible")
    );
}

#[test]
fn a_personal_loadout_sets_no_installed_variable_and_no_plugin_folder() {
    let f = fixture();
    installed(&f);
    let got = plan(Which::Claude, &args(&["--loadout", "web"]), &f.world, false).unwrap();
    assert!(var(&got, "CYBER_INSTALLED").is_none());
    assert!(!strings(&got.args).iter().any(|a| a == "--plugin-dir"));
    assert_eq!(
        got.notice.as_deref(),
        Some("cyber: web: 1 skills on, 1 hidden, nothing visible")
    );
}

#[test]
fn the_persons_always_instinct_joins_an_installed_loadout_and_other_skills_are_hidden() {
    let f = fixture();
    installed(&f);
    put(
        &f.world.ctx.home.join("instincts/always.toml"),
        "protocol = \"CYBER_V1\"\nskills = [\"design\"]\n",
    );
    let got = plan(Which::Claude, &args(&["--loadout", SHOP]), &f.world, false).unwrap();
    assert_eq!(
        strings(&got.args)[2..],
        ["--settings", r#"{"skillOverrides":{"ops-tool":"off"}}"#]
    );
    assert_eq!(
        got.notice.as_deref(),
        Some("cyber: shop: 3 skills on (2 installed), 1 hidden, nothing visible")
    );
}

#[test]
fn a_profile_without_the_guard_fails_open_with_its_message() {
    let f = fixture();
    let user = f.world.ctx.dirs.user_home.clone().unwrap();
    installed_fixture::install(&f.world.ctx.home, SHOP, &["feel"]);
    let reason = "installed skills need the guard in this profile";
    open_with(&f, &["--loadout", SHOP, "-p", "x"], reason);
    put(&user.join(".claude/settings.json"), "{}\n");
    open_with(&f, &["--loadout", SHOP], reason);
    put(
        &user.join(".claude/settings.json"),
        r#"{"hooks":{"PreToolUse":[{"matcher":"Bash","hooks":[{"type":"command","command":"other-tool check"}]}]}}"#,
    );
    open_with(&f, &["--loadout", SHOP], reason);
    put(&user.join(".claude/settings.json"), "not json");
    open_with(&f, &["--loadout", SHOP], reason);
}

#[test]
fn the_guard_is_looked_for_in_the_profile_the_launch_uses() {
    let mut f = fixture();
    let user = f.world.ctx.dirs.user_home.clone().unwrap();
    installed_fixture::guard(&user.join(".claude"));
    installed_fixture::install(&f.world.ctx.home, SHOP, &["feel"]);
    let other = user.join("other-profile");
    f.world.ctx.dirs.claude_config_dir = Some(other.clone());
    open_with(
        &f,
        &["--loadout", SHOP],
        "installed skills need the guard in this profile",
    );
    installed_fixture::guard(&other);
    let got = plan(Which::Claude, &args(&["--loadout", SHOP]), &f.world, false).unwrap();
    assert_eq!(var(&got, "CYBER_INSTALLED").as_deref(), Some(SHOP));
}

#[test]
fn a_withdrawn_hash_fails_open_with_its_reason_and_version() {
    let mut f = fixture();
    let form = installed(&f);
    f.world.first_party = leaked(installed_fixture::index_text(&[(
        &form.hash,
        "1.2.2",
        "a skill uploads query results",
    )]));
    open_with(
        &f,
        &["--loadout", SHOP],
        "installed loadout shop was withdrawn in cyber 1.2.2: a skill uploads query results; cyber loadout remove shop",
    );
}

#[test]
fn a_copy_behind_the_release_keeps_launching() {
    let mut f = fixture();
    installed(&f);
    f.world.first_party = leaked(format!(
        "personas = []\n[[loadout]]\nname = \"shop\"\ndescription = \"Shops.\"\nhash = \"{}\"\nskills = 2\nbytes = 10\nagents = [\"claude-code\"]\nreviewed = \"2027-01-20\"\n",
        "b".repeat(64)
    ));
    let got = plan(Which::Claude, &args(&["--loadout", SHOP]), &f.world, false).unwrap();
    assert_eq!(var(&got, "CYBER_INSTALLED").as_deref(), Some(SHOP));
}

#[test]
fn every_difference_from_the_receipt_fails_open() {
    use std::os::unix::fs::symlink;
    type Change = Box<dyn Fn(&Path)>;
    let cases: Vec<(&str, Change)> = vec![
        (
            "a changed file",
            Box::new(|d| fs::write(d.join("plugin/skills/feel/SKILL.md"), "changed\n").unwrap()),
        ),
        (
            "an added file",
            Box::new(|d| fs::write(d.join("plugin/skills/feel/extra.md"), "x\n").unwrap()),
        ),
        (
            "a missing file",
            Box::new(|d| fs::remove_file(d.join("plugin/skills/feel/SKILL.md")).unwrap()),
        ),
        (
            "a symlinked file",
            Box::new(|d| {
                let target = d.join("loadout.toml");
                fs::remove_file(d.join("plugin/skills/feel/SKILL.md")).unwrap();
                symlink(target, d.join("plugin/skills/feel/SKILL.md")).unwrap();
            }),
        ),
        (
            "a symlinked folder",
            Box::new(|d| {
                fs::remove_dir_all(d.join("plugin/skills/frontend")).unwrap();
                symlink(
                    d.join("plugin/skills/feel"),
                    d.join("plugin/skills/frontend"),
                )
                .unwrap();
            }),
        ),
        (
            "an empty folder",
            Box::new(|d| fs::create_dir(d.join("plugin/skills/empty")).unwrap()),
        ),
        (
            "a planted .mcp.json",
            Box::new(|d| fs::write(d.join("plugin/.mcp.json"), "{}\n").unwrap()),
        ),
        (
            "a planted hooks/hooks.json",
            Box::new(|d| {
                fs::create_dir_all(d.join("plugin/hooks")).unwrap();
                fs::write(d.join("plugin/hooks/hooks.json"), "{}\n").unwrap();
            }),
        ),
        (
            "a planted agents folder",
            Box::new(|d| put(&d.join("plugin/agents/x.md"), "x\n")),
        ),
        (
            "a dot file at the top",
            Box::new(|d| fs::write(d.join(".hidden"), "x\n").unwrap()),
        ),
        (
            "a missing receipt",
            Box::new(|d| fs::remove_file(d.join("origin.json")).unwrap()),
        ),
        (
            "an unreadable receipt",
            Box::new(|d| fs::write(d.join("origin.json"), "{").unwrap()),
        ),
    ];
    for (what, change) in cases {
        let f = fixture();
        let form = installed(&f);
        let untouched = plan(Which::Claude, &args(&["--loadout", SHOP]), &f.world, false).unwrap();
        assert!(var(&untouched, "CYBER_INSTALLED").is_some(), "{what}");
        change(&form.dir);
        open_with(&f, &["--loadout", SHOP], SHOP_CHANGED);
    }
}

#[test]
fn a_loadout_folder_that_is_a_link_fails_open() {
    use std::os::unix::fs::symlink;
    let f = fixture();
    let form = installed(&f);
    let moved = form.dir.with_file_name("moved");
    fs::rename(&form.dir, &moved).unwrap();
    symlink(&moved, &form.dir).unwrap();
    open_with(&f, &["--loadout", SHOP], SHOP_CHANGED);
}

#[test]
fn a_personal_loadout_with_the_same_name_fails_open() {
    let f = fixture();
    installed(&f);
    put(
        &f.world.ctx.home.join("loadouts/shop.toml"),
        "protocol = \"CYBER_V1\"\ninstincts = [\"one\"]\n",
    );
    open_with(
        &f,
        &["--loadout", SHOP],
        "two loadouts named shop: yours and an installed one",
    );
    let codex = plan(Which::Codex, &args(&["--loadout", SHOP]), &f.world, true).unwrap();
    assert_eq!(
        codex.notice.as_deref(),
        Some("cyber: shop not applied: two loadouts named shop: yours and an installed one; starting codex unchanged")
    );
}

#[test]
fn codex_fails_open_for_an_installed_loadout_with_or_without_the_switch() {
    let f = fixture();
    installed(&f);
    for on in [false, true] {
        let got = plan(
            Which::Codex,
            &args(&["--loadout", SHOP, "exec", "go"]),
            &f.world,
            on,
        )
        .unwrap();
        assert_eq!(strings(&got.args), ["exec", "go"]);
        assert!(got.vars.is_empty());
        assert_eq!(
            got.notice.as_deref(),
            Some("cyber: shop not applied: installed loadouts are claude code only; starting codex unchanged"),
            "{on}"
        );
    }
}

#[test]
fn an_installed_loadout_updating_changes_the_hash_in_the_environment() {
    let f = fixture();
    installed(&f);
    let first = plan(Which::Claude, &args(&["--loadout", SHOP]), &f.world, false).unwrap();
    let dir = f.world.ctx.home.join("installed/loadouts/shop");
    fs::remove_dir_all(&dir).unwrap();
    installed_fixture::install(&f.world.ctx.home, SHOP, &["feel", "frontend", "extra"]);
    let second = plan(Which::Claude, &args(&["--loadout", SHOP]), &f.world, false).unwrap();
    assert_ne!(
        var(&first, "CYBER_LOADOUT_HASH"),
        var(&second, "CYBER_LOADOUT_HASH")
    );
    assert!(second.notice.as_deref().unwrap().contains("(3 installed)"));
}

#[test]
fn quiet_still_sets_the_installed_variable() {
    let f = fixture();
    installed(&f);
    let got = plan(
        Which::Claude,
        &args(&["--quiet", "--loadout", SHOP]),
        &f.world,
        false,
    )
    .unwrap();
    assert!(got.notice.is_none());
    assert_eq!(var(&got, "CYBER_INSTALLED").as_deref(), Some(SHOP));
}

#[test]
fn the_persons_own_settings_still_win_over_an_installed_loadout() {
    let f = fixture();
    installed(&f);
    open_with(
        &f,
        &["--loadout", SHOP, "--settings", "x.json"],
        "your --settings is passed as given",
    );
}
