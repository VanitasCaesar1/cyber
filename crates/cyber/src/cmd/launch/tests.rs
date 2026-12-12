use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use clap::Parser;
use cyber_core::hooks::AgentDirs;
use cyber_core::skills::{Ctx, Lookup};

use super::*;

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
