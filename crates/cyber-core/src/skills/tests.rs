use std::fs;
use std::os::unix::fs::{symlink, MetadataExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::write::{lock, FAIL_RECORD};
use super::*;
use crate::accept::{Action, PersonConfirmed};
use crate::hooks::{AgentDirs, RowAgent};

mod apply;

struct World {
    _dir: tempfile::TempDir,
    user: PathBuf,
    ctx: Ctx,
}

const CLAUDE_OK: &str = "#!/bin/sh\necho \"2.1.340 (Claude Code)\"\n";

fn script(path: &Path, body: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        let user = base.join("user");
        let home = base.join("cyber");
        fs::create_dir_all(&home).unwrap();
        script(&user.join(".local/bin/claude"), CLAUDE_OK);
        let ctx = Ctx {
            home,
            dirs: AgentDirs {
                user_home: Some(user.clone()),
                claude_config_dir: None,
                codex_home: Some(user.join(".codex")),
            },
            lookup: Lookup {
                user_home: Some(user.clone()),
                fixed: Vec::new(),
                shell: None,
                timeout: Duration::from_millis(1500),
            },
        };
        let w = World {
            _dir: dir,
            user,
            ctx,
        };
        w.skill(".claude", "design", None);
        w
    }

    fn profile(&self, folder: &str) -> PathBuf {
        self.user.join(folder)
    }

    fn settings(&self) -> PathBuf {
        self.profile(".claude").join("settings.json")
    }

    fn skill(&self, profile: &str, folder: &str, name: Option<&str>) {
        let front = match name {
            Some(n) => format!("---\nname: {n}\ndescription: A skill\n---\nBody\n"),
            None => "---\ndescription: A skill\n---\nBody\n".to_owned(),
        };
        put(
            &self
                .profile(profile)
                .join("skills")
                .join(folder)
                .join("SKILL.md"),
            &front,
        );
    }

    fn write_settings(&self, text: &str) {
        put(&self.settings(), text);
    }

    fn read_settings(&self) -> String {
        fs::read_to_string(self.settings()).unwrap()
    }

    fn target(&self) -> Target {
        Target::claude_code("default")
    }

    fn expected(&self) -> Expected {
        read_settings(&self.ctx, &self.target()).unwrap().expected
    }

    fn set(&self, name: &str, value: SkillValue) -> Result<Set, SkillError> {
        set(
            &self.ctx,
            &self.target(),
            name,
            value,
            &self.expected(),
            proof_set(name, value),
        )
    }

    fn undo(&self) -> Result<Undone, SkillError> {
        let plan = plan_undo(&self.ctx, &self.target())?;
        let proof = PersonConfirmed::for_test(plan.action());
        undo(&self.ctx, &self.target(), &plan.expected, proof)
    }
}

fn proof_set(name: &str, value: SkillValue) -> PersonConfirmed {
    PersonConfirmed::for_test(Action::SkillSet {
        agent: RowAgent::ClaudeCode,
        profile: "default".into(),
        name: name.into(),
        value,
    })
}

fn json(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

#[test]
fn a_version_is_read_from_its_line_and_only_from_it() {
    let v = |l: &str| Version::parse_line(l).map(|v| v.to_string());
    assert_eq!(v("2.1.340 (Claude Code)").as_deref(), Some("2.1.340"));
    assert_eq!(v("  2.1.129 (Claude Code)  ").as_deref(), Some("2.1.129"));
    assert_eq!(v("2.1.340"), None);
    assert_eq!(v("2.1 (Claude Code)"), None);
    assert_eq!(v("2.1.3.4 (Claude Code)"), None);
    assert_eq!(v("x.1.3 (Claude Code)"), None);
    assert_eq!(v("2.1.340 (Something Else)"), None);
    assert!(Version::parse_line("2.1.128 (Claude Code)").unwrap() < MIN_VERSION);
    assert!(Version::parse_line("2.2.0 (Claude Code)").unwrap() > MIN_VERSION);
}

#[test]
fn claude_is_found_in_the_documented_order() {
    let w = World::new();
    let mut lookup = w.ctx.lookup.clone();
    let fixed = w.user.join("fixed/claude");
    let old_local = w.user.join(".claude/local/claude");
    lookup.fixed = vec![fixed.clone()];
    script(&fixed, CLAUDE_OK);
    script(&old_local, CLAUDE_OK);
    let local = w.user.join(".local/bin/claude");
    assert_eq!(claude_binary(&lookup), Some(local.clone()));
    fs::remove_file(&local).unwrap();
    assert_eq!(claude_binary(&lookup), Some(fixed.clone()));
    fs::remove_file(&fixed).unwrap();
    assert_eq!(claude_binary(&lookup), Some(old_local.clone()));
    fs::set_permissions(&old_local, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(claude_binary(&lookup), None);
}

#[test]
fn claude_is_found_only_through_the_login_shell() {
    let w = World::new();
    fs::remove_file(w.user.join(".local/bin/claude")).unwrap();
    let nvm = w.user.join("nvm/bin/claude");
    script(&nvm, CLAUDE_OK);
    let shell = w.user.join("fake-shell");
    script(
        &shell,
        &format!(
            "#!/bin/sh\necho \"rc file noise\"\necho {}\n",
            nvm.display()
        ),
    );
    let mut lookup = w.ctx.lookup.clone();
    lookup.shell = Some(shell.clone());
    assert_eq!(claude_binary(&lookup), Some(nvm.clone()));
    assert!(check(&lookup).ready());
    script(&shell, "#!/bin/sh\necho \"alias claude='x'\"\n");
    assert_eq!(claude_binary(&lookup), None);
    script(&shell, "#!/bin/sh\nexec sleep 5\n");
    lookup.timeout = Duration::from_millis(200);
    let start = std::time::Instant::now();
    assert_eq!(claude_binary(&lookup), None);
    assert!(start.elapsed() < Duration::from_secs(3));
}

#[test]
fn a_claude_below_the_first_version_with_the_key_is_not_ready() {
    let w = World::new();
    let claude = w.user.join(".local/bin/claude");
    script(&claude, "#!/bin/sh\necho \"2.1.128 (Claude Code)\"\n");
    let got = check(&w.ctx.lookup);
    assert!(matches!(got, Check::TooOld { .. }), "{got:?}");
    assert!(!got.ready());
    let why = got.why_read_only(Some(&w.user)).unwrap();
    assert!(why.contains("2.1.128") && why.contains("2.1.129"), "{why}");
    let err = w.set("design", SkillValue::Off).unwrap_err();
    assert!(matches!(err, SkillError::Version { .. }), "{err}");
    assert!(err.to_string().contains("Use /skills in Claude Code"));
    assert!(!w.settings().exists());
    script(&claude, "#!/bin/sh\necho \"2.1.129 (Claude Code)\"\n");
    assert!(check(&w.ctx.lookup).ready());
}

#[test]
fn no_claude_a_slow_claude_and_an_unreadable_one_leave_the_skills_read_only() {
    let w = World::new();
    let claude = w.user.join(".local/bin/claude");
    script(&claude, "#!/bin/sh\nexec sleep 5\n");
    let mut ctx = w.ctx.clone();
    ctx.lookup.timeout = Duration::from_millis(300);
    let start = std::time::Instant::now();
    let got = check(&ctx.lookup);
    assert!(start.elapsed() < Duration::from_secs(3));
    assert!(
        matches!(
            got,
            Check::Failed {
                why: Failure::Timeout,
                ..
            }
        ),
        "{got:?}"
    );
    script(&claude, "#!/bin/sh\necho hello\n");
    assert!(matches!(
        check(&ctx.lookup),
        Check::Failed {
            why: Failure::Unreadable,
            ..
        }
    ));
    script(&claude, "#!/bin/sh\nexit 3\n");
    assert!(matches!(
        check(&ctx.lookup),
        Check::Failed {
            why: Failure::Run(_),
            ..
        }
    ));
    fs::remove_file(&claude).unwrap();
    assert_eq!(check(&ctx.lookup), Check::NotFound);
    let err = plan_set(&ctx, &w.target(), "design", SkillValue::Off).unwrap_err();
    assert!(matches!(err, SkillError::Version { .. }), "{err}");
    assert!(!w.settings().exists());
    assert!(!w.ctx.home.join("skills-undo").exists());
}

#[test]
fn the_page_names_the_binary_it_checked() {
    let w = World::new();
    let got = check(&w.ctx.lookup);
    assert_eq!(
        got.found(Some(&w.user)).as_deref(),
        Some("Claude Code 2.1.340 at ~/.local/bin/claude")
    );
}

#[test]
fn frontmatter_gives_the_name_and_the_description_and_nothing_else() {
    let (n, d) = read::frontmatter_fields(
        "---\nname: design\ndescription: Make a UI\nallowed-tools: Bash\n---\nbody\nname: other\n",
    );
    assert_eq!(
        (n.as_deref(), d.as_deref()),
        (Some("design"), Some("Make a UI"))
    );
    let (n, d) = read::frontmatter_fields(
        "---\nname: \"quoted\"\ndescription: >-\n  folded across\n  two lines\nother: x\n---\n",
    );
    assert_eq!(n.as_deref(), Some("quoted"));
    assert_eq!(d.as_deref(), Some("folded across two lines"));
    let (n, _) = read::frontmatter_fields("---\nname: 'it''s'\n---\n");
    assert_eq!(n.as_deref(), Some("it's"));
    assert_eq!(read::frontmatter_fields("---\n  name: x\n---\n").0, None);
    assert_eq!(read::frontmatter_fields("name: x\n").0, None);
    assert_eq!(read::frontmatter_fields("---\nname: x\n").0, None);
}

fn profile_of<'a>(installed: &'a Installed, name: &str) -> &'a Profile {
    installed
        .claude_code
        .iter()
        .find(|p| p.name == name)
        .unwrap()
}

fn switch_of(installed: &Installed, profile: &str, skill: &str) -> Switch {
    profile_of(installed, profile)
        .skills
        .iter()
        .find(|s| s.name == skill)
        .unwrap()
        .switch
        .clone()
}

#[test]
fn each_of_the_four_values_is_shown_as_the_table_says() {
    let w = World::new();
    for n in ["a", "b", "c", "d", "e", "f"] {
        w.skill(".claude", n, None);
    }
    w.write_settings(
        r#"{"skillOverrides": {"a": "on", "b": "off", "c": "name-only", "d": "user-invocable-only", "e": "sometimes", "f": 3}}"#,
    );
    let got = installed(&w.ctx.dirs);
    let s = |n: &str| switch_of(&got, "default", n);
    assert_eq!(s("design"), Switch::On, "absent is on");
    assert_eq!(s("a"), Switch::On);
    assert_eq!(s("b"), Switch::Off);
    assert_eq!(s("c"), Switch::Words(Override::NameOnly));
    assert_eq!(s("d"), Switch::Words(Override::UserInvocableOnly));
    assert_eq!(
        s("e"),
        Switch::Words(Override::Unknown("\"sometimes\"".into()))
    );
    assert_eq!(s("f"), Switch::Words(Override::Unknown("3".into())));
    assert_eq!(Override::NameOnly.words(), "Name only");
    assert_eq!(Override::UserInvocableOnly.words(), "You only");
    assert_eq!(Override::Unknown(String::new()).words(), "Unknown value");
    for name in ["c", "d", "e", "f"] {
        let err = plan_set(&w.ctx, &w.target(), name, SkillValue::Off).unwrap_err();
        assert!(matches!(err, SkillError::Fixed { .. }), "{name}: {err}");
        let err = plan_set(&w.ctx, &w.target(), name, SkillValue::On).unwrap_err();
        assert!(matches!(err, SkillError::Fixed { .. }), "{name}: {err}");
        assert!(err.to_string().contains("/skills menu"), "{err}");
    }
}

#[test]
fn a_skill_whose_frontmatter_name_differs_from_its_folder_is_read_only() {
    let w = World::new();
    w.skill(".claude", "ui", Some("design-system"));
    let got = installed(&w.ctx.dirs);
    assert_eq!(
        switch_of(&got, "default", "design-system"),
        Switch::NameDiffers {
            frontmatter: "design-system".into()
        }
    );
    for name in ["ui", "design-system"] {
        let err = w.set(name, SkillValue::Off).unwrap_err();
        assert!(
            matches!(err, SkillError::NameDiffers { .. }),
            "{name}: {err}"
        );
    }
    assert!(!w.settings().exists());
    w.skill(".claude", "same", Some("same"));
    assert_eq!(
        switch_of(&installed(&w.ctx.dirs), "default", "same"),
        Switch::On
    );
}

#[test]
fn plugin_skills_are_listed_for_the_profiles_that_enable_them_and_have_no_switch() {
    let w = World::new();
    let plugin = w.user.join("plugin-cache/review-kit");
    put(
        &plugin.join("skills/review/SKILL.md"),
        "---\ndescription: R\n---\n",
    );
    put(
        &w.profile(".claude").join("plugins/installed_plugins.json"),
        &format!(
            r#"{{"version": 2, "plugins": {{"review-kit@market": [{{"scope": "user", "installPath": "{}"}}]}}}}"#,
            plugin.display()
        ),
    );
    w.write_settings("{}");
    assert!(profile_of(&installed(&w.ctx.dirs), "default")
        .skills
        .iter()
        .all(|s| s.name != "review"));
    w.write_settings(r#"{"enabledPlugins": {"review-kit@market": true}}"#);
    let got = installed(&w.ctx.dirs);
    let row = profile_of(&got, "default")
        .skills
        .iter()
        .find(|s| s.name == "review")
        .unwrap();
    assert_eq!(
        row.source,
        Source::Plugin {
            plugin: "review-kit@market".into()
        }
    );
    assert_eq!(
        row.switch,
        Switch::Plugin {
            command: "claude plugin disable review-kit@market".into()
        }
    );
    let err = w.set("review", SkillValue::Off).unwrap_err();
    assert!(
        matches!(&err, SkillError::PluginSkill { plugin, .. } if plugin == "review-kit@market"),
        "{err}"
    );
    assert!(err.to_string().contains("claude plugin disable"));
}

#[test]
fn a_name_found_nowhere_is_refused() {
    let w = World::new();
    let err = w.set("nothing", SkillValue::Off).unwrap_err();
    assert!(matches!(err, SkillError::NotFound { .. }), "{err}");
    let err = w.set("../../etc", SkillValue::Off).unwrap_err();
    assert!(matches!(err, SkillError::NotFound { .. }), "{err}");
    assert!(!w.settings().exists());
}

#[test]
fn a_linked_skill_folder_is_followed_once_and_a_codex_skill_is_read_only() {
    let w = World::new();
    let elsewhere = w.user.join("dotfiles/skills/linked");
    put(&elsewhere.join("SKILL.md"), "---\ndescription: L\n---\n");
    symlink(&elsewhere, w.profile(".claude").join("skills/linked")).unwrap();
    fs::create_dir_all(w.profile(".claude").join("skills/empty")).unwrap();
    fs::create_dir_all(w.profile(".claude").join("skills/.hidden")).unwrap();
    put(
        &w.user.join(".agents/skills/release/SKILL.md"),
        "---\nname: release\n---\n",
    );
    let got = installed(&w.ctx.dirs);
    let p = profile_of(&got, "default");
    let linked = p.skills.iter().find(|s| s.name == "linked").unwrap();
    assert_eq!(linked.comes_from, Some(elsewhere.canonicalize().unwrap()));
    assert!(p
        .skills
        .iter()
        .all(|s| s.folder != "empty" && s.folder != ".hidden"));
    assert_eq!(got.codex.len(), 1);
    assert_eq!(got.codex[0].source, Source::CodexUser);
    assert!(matches!(got.codex[0].switch, Switch::Unavailable(_)));
}

#[test]
fn profiles_are_named_as_hooks_status_names_them() {
    let w = World::new();
    w.skill(".claude-work", "design", None);
    put(&w.profile(".claude-work").join("settings.json"), "{}");
    let got = installed(&w.ctx.dirs);
    let names: Vec<&str> = got.claude_code.iter().map(|p| p.name.as_str()).collect();
    assert!(
        names.contains(&"default") && names.contains(&"work"),
        "{names:?}"
    );
    assert_eq!(
        profile_dir(&w.ctx.dirs, "work"),
        Some(w.profile(".claude-work"))
    );
    assert_eq!(
        profile_dir(&w.ctx.dirs, "default"),
        Some(w.profile(".claude"))
    );
    assert_eq!(profile_dir(&w.ctx.dirs, "nope"), None);
    let err = plan_set(
        &w.ctx,
        &Target::claude_code("nope"),
        "design",
        SkillValue::Off,
    )
    .unwrap_err();
    assert!(matches!(err, SkillError::NoProfile(_)), "{err}");
}

#[test]
fn off_writes_the_one_key_and_keeps_the_rest_in_order() {
    let w = World::new();
    w.write_settings(
        "{\n  \"env\": {\"TOKEN\": \"secret\"},\n  \"permissions\": {\"allow\": [\"Bash(ls:*)\"], \"deny\": []},\n  \"model\": \"opus\"\n}\n",
    );
    let plan = plan_set(&w.ctx, &w.target(), "design", SkillValue::Off).unwrap();
    assert_eq!(plan.before, None);
    assert!(plan
        .shown
        .contains("skillOverrides.design: (absent, so on) -> \"off\""));
    assert!(!plan.shown.contains("secret"), "never the rest of the file");
    assert_eq!(
        plan.question,
        "Turn off skill design for Claude Code (default)? [y/N] "
    );
    let done = w.set("design", SkillValue::Off).unwrap();
    assert_eq!(done.before, None);
    assert_eq!(done.after, Some(SkillValue::Off));
    let text = w.read_settings();
    let new = json(&text);
    let old = json(
        "{\"env\": {\"TOKEN\": \"secret\"}, \"permissions\": {\"allow\": [\"Bash(ls:*)\"], \"deny\": []}, \"model\": \"opus\"}",
    );
    assert_eq!(new["skillOverrides"], json("{\"design\": \"off\"}"));
    assert_eq!(new["permissions"], old["permissions"]);
    assert_eq!(new["env"], old["env"]);
    assert_eq!(new["model"], old["model"]);
    let at = |k: &str| text.find(&format!("\"{k}\"")).unwrap();
    assert!(at("env") < at("permissions") && at("permissions") < at("model"));
    assert!(at("model") < at("skillOverrides"));
    assert!(text.ends_with("}\n"));
    assert!(text.contains("\n  \"model\": \"opus\",\n"));
}

#[test]
fn on_removes_the_key_and_leaves_an_emptied_object_as_it_is() {
    let w = World::new();
    w.write_settings("{\"skillOverrides\": {\"design\": \"off\", \"other\": \"off\"}}");
    w.set("design", SkillValue::On).unwrap();
    assert_eq!(
        json(&w.read_settings()),
        json("{\"skillOverrides\": {\"other\": \"off\"}}")
    );
    w.write_settings("{\"skillOverrides\": {\"design\": \"off\"}}");
    let done = w.set("design", SkillValue::On).unwrap();
    assert_eq!(done.before, Some(SkillValue::Off));
    assert_eq!(done.after, None);
    assert_eq!(json(&w.read_settings()), json("{\"skillOverrides\": {}}"));
    assert!(w.read_settings().contains("\"skillOverrides\": {}"));
}

#[test]
fn an_explicit_on_is_replaced_in_place_by_an_off() {
    let w = World::new();
    w.write_settings("{\"skillOverrides\": {\"design\": \"on\", \"z\": \"off\"}}");
    let done = w.set("design", SkillValue::Off).unwrap();
    assert_eq!(done.before, Some(SkillValue::On));
    let text = w.read_settings();
    assert!(text.find("design").unwrap() < text.find("\"z\"").unwrap());
    assert_eq!(
        json(&text)["skillOverrides"],
        json("{\"design\": \"off\", \"z\": \"off\"}")
    );
}

#[test]
fn a_switch_already_in_the_state_asked_for_writes_nothing_and_keeps_no_record() {
    let w = World::new();
    w.write_settings("{\"skillOverrides\": {\"design\": \"off\"}}");
    let err = plan_set(&w.ctx, &w.target(), "design", SkillValue::Off).unwrap_err();
    assert_eq!(
        err.to_string(),
        "cyber: design is already off for Claude Code (default)."
    );
    assert!(w.set("design", SkillValue::Off).is_err());
    w.write_settings("{}");
    let err = w.set("design", SkillValue::On).unwrap_err();
    assert_eq!(
        err.to_string(),
        "cyber: design is already on for Claude Code (default)."
    );
    w.write_settings("{\"skillOverrides\": {\"design\": \"on\"}}");
    assert!(matches!(
        w.set("design", SkillValue::On).unwrap_err(),
        SkillError::Already { .. }
    ));
    assert_eq!(
        w.read_settings(),
        "{\"skillOverrides\": {\"design\": \"on\"}}"
    );
    assert!(!record_path(&w.ctx.home, "default").exists());
    assert!(!w.ctx.home.join("logs").exists());
}

#[test]
fn a_missing_file_is_created_0600_with_the_one_key() {
    let w = World::new();
    let plan = plan_set(&w.ctx, &w.target(), "design", SkillValue::Off).unwrap();
    assert_eq!(plan.expected, Expected::Absent);
    assert!(plan.shown.contains("doesn't exist yet"));
    w.set("design", SkillValue::Off).unwrap();
    assert_eq!(
        json(&w.read_settings()),
        json("{\"skillOverrides\": {\"design\": \"off\"}}")
    );
    assert_eq!(fs::metadata(w.settings()).unwrap().mode() & 0o777, 0o600);
}

#[test]
fn a_symlinked_settings_file_is_written_through_and_the_link_kept() {
    let w = World::new();
    let target = w.user.join("dotfiles/claude/settings.json");
    put(&target, "{\"model\": \"opus\"}\n");
    symlink(&target, w.settings()).unwrap();
    let plan = plan_set(&w.ctx, &w.target(), "design", SkillValue::Off).unwrap();
    assert_eq!(plan.file, target, "the file it lands in, after the link");
    w.set("design", SkillValue::Off).unwrap();
    assert!(fs::symlink_metadata(w.settings())
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(fs::read_link(w.settings()).unwrap(), target);
    assert_eq!(
        json(&fs::read_to_string(&target).unwrap())["skillOverrides"],
        json("{\"design\": \"off\"}")
    );
    fs::remove_file(w.settings()).unwrap();
    let relative = w.profile(".claude").join("rel");
    put(&relative.join("real.json"), "{}");
    symlink("rel/real.json", w.settings()).unwrap();
    w.set("design", SkillValue::Off).unwrap();
    assert!(fs::read_to_string(relative.join("real.json"))
        .unwrap()
        .contains("skillOverrides"));
}

#[test]
fn a_link_to_a_missing_folder_or_file_is_refused_and_nothing_is_created() {
    let w = World::new();
    let missing = w.user.join("gone/claude");
    symlink(missing.join("settings.json"), w.settings()).unwrap();
    for round in 0..2 {
        let err = plan_set(&w.ctx, &w.target(), "design", SkillValue::Off).unwrap_err();
        assert!(matches!(err, SkillError::BrokenLink { .. }), "{err}");
        let got = set(
            &w.ctx,
            &w.target(),
            "design",
            SkillValue::Off,
            &Expected::Absent,
            proof_set("design", SkillValue::Off),
        );
        assert!(got.is_err());
        assert_eq!(missing.exists(), round == 1, "no folder is created");
        fs::create_dir_all(&missing).unwrap();
    }
    assert!(!missing.join("settings.json").exists());
    assert!(!w.ctx.home.join("skills-undo").exists());
}

#[test]
fn a_fifo_or_a_folder_where_the_file_should_be_is_refused_without_blocking() {
    let w = World::new();
    let path = std::ffi::CString::new(w.settings().to_str().unwrap()).unwrap();
    // SAFETY: `path` is a valid NUL-terminated path.
    assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0);
    let err = plan_set(&w.ctx, &w.target(), "design", SkillValue::Off).unwrap_err();
    assert!(matches!(err, SkillError::NotRegular { .. }), "{err}");
    fs::remove_file(w.settings()).unwrap();
    fs::create_dir(w.settings()).unwrap();
    let err = plan_set(&w.ctx, &w.target(), "design", SkillValue::Off).unwrap_err();
    assert!(matches!(err, SkillError::NotRegular { .. }), "{err}");
}

#[test]
fn a_file_that_is_not_strict_json_is_refused_and_left_alone() {
    let w = World::new();
    let cases = [
        ("{\n // a comment\n \"a\": 1}", "has a comment"),
        ("{\"a\": 1, /* x */ \"b\": 2}", "has a comment"),
        ("{\"a\": [1, 2,], \"b\": 1}", "has a trailing comma"),
        ("{\"a\": 1,}", "has a trailing comma"),
        (
            "{\"env\": 1, \"x\": {\"env\": 2, \"env\": 3}}",
            "has a duplicate key \"env\"",
        ),
        ("{\"env\": 1, \"env\": 2}", "has a duplicate key \"env\""),
        ("[1, 2]", "is not a JSON object"),
        ("\"x\"", "is not a JSON object"),
        ("{\"a\": ", "is not valid JSON"),
    ];
    for (text, says) in cases {
        w.write_settings(text);
        let err = plan_set(&w.ctx, &w.target(), "design", SkillValue::Off).unwrap_err();
        assert!(
            matches!(err, SkillError::NotStrict { .. }) && err.to_string().contains(says),
            "{text}: {err}"
        );
        assert_eq!(w.read_settings(), text, "left alone");
    }
    w.write_settings("{\"env\": 1, \"env\": 2}");
    let err = plan_set(&w.ctx, &w.target(), "design", SkillValue::Off).unwrap_err();
    assert_eq!(
        err.to_string(),
        format!(
            "cyber: {} has a duplicate key \"env\"; nothing written.",
            w.settings().display()
        )
    );
    w.write_settings("{\"url\": \"https://example.org/*x*/\"}");
    assert!(plan_set(&w.ctx, &w.target(), "design", SkillValue::Off).is_ok());
    w.write_settings("{\"skillOverrides\": [1]}");
    let err = plan_set(&w.ctx, &w.target(), "design", SkillValue::Off).unwrap_err();
    assert!(matches!(err, SkillError::BadOverrides { .. }), "{err}");
}

#[test]
fn a_file_changed_since_it_was_read_is_never_overwritten() {
    let w = World::new();
    w.write_settings("{\"model\": \"opus\"}\n");
    let plan = plan_set(&w.ctx, &w.target(), "design", SkillValue::Off).unwrap();
    let edited = "{\"model\": \"opus\", \"permissions\": {\"deny\": [\"Bash(rm:*)\"]}}\n";
    w.write_settings(edited);
    let err = set(
        &w.ctx,
        &w.target(),
        "design",
        SkillValue::Off,
        &plan.expected,
        proof_set("design", SkillValue::Off),
    )
    .unwrap_err();
    assert!(matches!(err, SkillError::Changed { .. }), "{err}");
    assert_eq!(
        err.to_string(),
        format!(
            "cyber: {} changed since it was read; nothing written. Run the command again.",
            w.settings().display()
        )
    );
    assert_eq!(w.read_settings(), edited);
    assert!(!record_path(&w.ctx.home, "default").exists());
    fs::remove_file(w.settings()).unwrap();
    assert!(matches!(
        set(
            &w.ctx,
            &w.target(),
            "design",
            SkillValue::Off,
            &plan.expected,
            proof_set("design", SkillValue::Off)
        ),
        Err(SkillError::Changed { .. })
    ));
    assert!(!w.settings().exists());
    let plan = plan_set(&w.ctx, &w.target(), "design", SkillValue::Off).unwrap();
    w.write_settings("{}");
    assert!(matches!(
        set(
            &w.ctx,
            &w.target(),
            "design",
            SkillValue::Off,
            &plan.expected,
            proof_set("design", SkillValue::Off)
        ),
        Err(SkillError::Changed { .. })
    ));
}

#[test]
fn reformatting_is_reported_and_a_formatted_file_is_not() {
    let w = World::new();
    w.write_settings("{\n  \"model\": \"opus\"\n}\n");
    assert!(
        !plan_set(&w.ctx, &w.target(), "design", SkillValue::Off)
            .unwrap()
            .reformats
    );
    w.write_settings("{\"model\":\"opus\"}");
    let plan = plan_set(&w.ctx, &w.target(), "design", SkillValue::Off).unwrap();
    assert!(plan.reformats);
    assert!(plan.shown.contains("This also reformats the file.\n"));
    w.write_settings("{\n    \"n\": 1.0\n}\n");
    assert!(
        plan_set(&w.ctx, &w.target(), "design", SkillValue::Off)
            .unwrap()
            .reformats
    );
    w.set("design", SkillValue::Off).unwrap();
    let new = json(&w.read_settings());
    assert_eq!(new["n"], json("1.0"));
}

#[test]
fn the_question_names_the_file_it_lands_in_and_says_only_what_is_documented() {
    let w = World::new();
    let plan = plan_set(&w.ctx, &w.target(), "design", SkillValue::Off).unwrap();
    assert!(plan.shown.starts_with(&format!(
        "Claude Code (default): {}\n",
        w.settings().display()
    )));
    assert!(plan.shown.ends_with(
        "New Claude Code sessions in default use this. A running session may not; restart it to be sure.\n"
    ));
}

#[test]
fn text_from_outside_is_escaped_in_what_is_shown() {
    let w = World::new();
    w.skill(".claude", "a\u{1b}[2Jb", None);
    let plan = plan_set(&w.ctx, &w.target(), "a\u{1b}[2Jb", SkillValue::Off).unwrap();
    assert!(!plan.shown.contains('\u{1b}') && !plan.question.contains('\u{1b}'));
    assert!(plan.shown.contains("a\\u{1b}[2Jb"));
    let err = plan_set(&w.ctx, &w.target(), "x\u{202e}y", SkillValue::Off).unwrap_err();
    assert!(!err.to_string().contains('\u{202e}'), "{err}");
}

#[test]
fn only_claude_codes_switch_is_written() {
    let w = World::new();
    for agent in [RowAgent::Codex, RowAgent::OpenCode, RowAgent::Cursor] {
        let target = Target {
            agent,
            profile: "default".into(),
        };
        let err = plan_set(&w.ctx, &target, "design", SkillValue::Off).unwrap_err();
        assert_eq!(err, SkillError::Unsupported(agent));
    }
    let err = SkillError::Unsupported(RowAgent::Codex).to_string();
    assert!(
        err.contains("Codex") && err.contains("later release"),
        "{err}"
    );
    let err = SkillError::Unsupported(RowAgent::OpenCode).to_string();
    assert!(err.contains("permissions"), "{err}");
}

#[test]
fn a_proof_for_another_skill_profile_value_or_action_is_refused() {
    let w = World::new();
    w.skill(".claude", "other", None);
    let expected = w.expected();
    let try_with = |proof: PersonConfirmed| {
        set(
            &w.ctx,
            &w.target(),
            "design",
            SkillValue::Off,
            &expected,
            proof,
        )
    };
    let proofs = [
        proof_set("other", SkillValue::Off),
        proof_set("design", SkillValue::On),
        PersonConfirmed::for_test(Action::SkillSet {
            agent: RowAgent::ClaudeCode,
            profile: "work".into(),
            name: "design".into(),
            value: SkillValue::Off,
        }),
        PersonConfirmed::for_test(Action::ChipWrite {
            name: "design".into(),
            after_sha256: "0".repeat(64),
        }),
        PersonConfirmed::for_test(Action::SkillUndo {
            agent: RowAgent::ClaudeCode,
            profile: "default".into(),
            skill: "design".into(),
            before: None,
            after: Some(SkillValue::Off),
        }),
    ];
    for proof in proofs {
        assert_eq!(try_with(proof).unwrap_err(), SkillError::WrongProof);
    }
    assert!(!w.settings().exists());
    assert!(try_with(proof_set("design", SkillValue::Off)).is_ok());
}

#[test]
fn a_set_keeps_one_short_record_and_one_log_line() {
    let w = World::new();
    w.write_settings("{\"env\": {\"TOKEN\": \"secret\"}}");
    let done = w.set("design", SkillValue::Off).unwrap();
    assert_eq!(done.undo, UndoStatus::Recorded);
    assert_eq!(done.log_error, None);
    let path = record_path(&w.ctx.home, "default");
    assert_eq!(path.file_name().unwrap(), "claude-code-default.json");
    let text = fs::read_to_string(&path).unwrap();
    let record = json(&text);
    assert_eq!(record["agent"], "claude-code");
    assert_eq!(record["profile"], "default");
    assert_eq!(record["skill"], "design");
    assert!(record["before"].is_null());
    assert_eq!(record["after"], "off");
    assert_eq!(record["added_parent"], true);
    assert!(
        !text.contains("secret") && !text.contains("settings.json"),
        "{text}"
    );
    assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
    let dir = undo_dir(&w.ctx.home);
    assert_eq!(fs::metadata(&dir).unwrap().mode() & 0o777, 0o700);
    assert!(lock_path(&w.ctx.home, "default").is_file());
    let lines = crate::person_log::read(&w.ctx.home);
    assert_eq!(lines.len(), 1);
    assert_eq!(
        lines[0].entry,
        crate::person_log::Entry::SkillSet {
            profile: "default".into(),
            skill: "design".into(),
            before: None,
            after: Some(SkillValue::Off)
        }
    );
    assert_eq!(lines[0].entry.target(), "claude-code/default/design");
}

#[test]
fn undo_of_an_absent_key_removes_it_and_the_object_the_set_added() {
    let w = World::new();
    w.write_settings("{\"model\": \"opus\"}\n");
    w.set("design", SkillValue::Off).unwrap();
    let plan = plan_undo(&w.ctx, &w.target()).unwrap();
    assert!(plan
        .question
        .starts_with("Put back skillOverrides.design (\"off\" -> absent) in "));
    assert!(plan.question.contains("as before cyber skills set on "));
    assert!(plan.question.ends_with(" UTC? [y/N] "));
    let done = w.undo().unwrap();
    assert_eq!(done.before, Some(SkillValue::Off));
    assert_eq!(done.after, None);
    assert_eq!(json(&w.read_settings()), json("{\"model\": \"opus\"}"));
    assert!(!record_path(&w.ctx.home, "default").exists());
    let lines = crate::person_log::read(&w.ctx.home);
    assert_eq!(lines.len(), 2);
    assert_eq!(
        lines[1].entry,
        crate::person_log::Entry::SkillUndo {
            profile: "default".into(),
            skill: "design".into(),
            before: Some(SkillValue::Off),
            after: None
        }
    );
    let err = w.undo().unwrap_err();
    assert_eq!(
        err.to_string(),
        "cyber: nothing to undo for Claude Code (default)."
    );
}

#[test]
fn undo_keeps_an_object_that_was_there_before_the_set() {
    let w = World::new();
    w.write_settings("{\"skillOverrides\": {\"other\": \"off\"}}");
    w.set("design", SkillValue::Off).unwrap();
    w.undo().unwrap();
    assert_eq!(
        json(&w.read_settings()),
        json("{\"skillOverrides\": {\"other\": \"off\"}}")
    );
    w.write_settings("{\"skillOverrides\": {}}");
    w.set("design", SkillValue::Off).unwrap();
    w.undo().unwrap();
    assert_eq!(json(&w.read_settings()), json("{\"skillOverrides\": {}}"));
}

#[test]
fn undo_puts_back_on_and_off() {
    let w = World::new();
    w.write_settings("{\"skillOverrides\": {\"design\": \"on\"}}");
    w.set("design", SkillValue::Off).unwrap();
    w.undo().unwrap();
    assert_eq!(
        json(&w.read_settings()),
        json("{\"skillOverrides\": {\"design\": \"on\"}}")
    );
    w.write_settings("{\"skillOverrides\": {\"design\": \"off\"}}");
    w.set("design", SkillValue::On).unwrap();
    assert_eq!(json(&w.read_settings()), json("{\"skillOverrides\": {}}"));
    w.undo().unwrap();
    assert_eq!(
        json(&w.read_settings()),
        json("{\"skillOverrides\": {\"design\": \"off\"}}")
    );
}

fn write_record(w: &World, body: &str) {
    put(&record_path(&w.ctx.home, "default"), body);
}

fn record_body(skill: &str, before: &str, after: &str, profile: &str) -> String {
    format!(
        "{{\"at\": \"2026-12-10T14:02:30Z\", \"agent\": \"claude-code\", \"profile\": \"{profile}\", \"skill\": \"{skill}\", \"before\": {before}, \"after\": {after}, \"added_parent\": false}}"
    )
}

#[test]
fn undo_record_reads_a_record_as_an_undo_would_and_nothing_else() {
    let w = World::new();
    assert_eq!(undo_record(&w.ctx.home, &w.target()), Ok(None));
    write_record(&w, &record_body("design", "null", "\"off\"", "default"));
    let Some(StoredRecord::One(record)) = undo_record(&w.ctx.home, &w.target()).unwrap() else {
        panic!("a first-form record");
    };
    assert_eq!(record.skill, "design");
    assert_eq!((record.before, record.after), (None, Some(SkillValue::Off)));
    write_record(&w, &record_body("design", "null", "\"off\"", "work"));
    assert!(matches!(
        undo_record(&w.ctx.home, &w.target()),
        Err(SkillError::BadRecord { .. })
    ));
}

#[test]
fn undo_refuses_a_record_that_was_edited() {
    let w = World::new();
    w.write_settings("{\"skillOverrides\": {\"design\": \"off\"}}");
    let bad = [
        record_body("design", "null", "\"off\"", "work"),
        record_body("design", "\"name-only\"", "\"off\"", "default"),
        record_body("design", "null", "\"user-invocable-only\"", "default"),
        record_body("design", "\"off\"", "\"off\"", "default"),
        record_body("design", "null", "null", "default"),
        record_body("design", "\"on\"", "null", "default"),
        record_body("design", "null", "\"off\"", "default").replace("claude-code", "codex"),
        record_body("design", "null", "\"off\"", "default").replace("}", ", \"path\": \"/etc/x\"}"),
        record_body("design", "null", "\"off\"", "default").replace("\"before\": null, ", ""),
        record_body("design", "null", "\"off\"", "default")
            .replace("\"added_parent\": false", "\"added_parent\": true")
            .replace("\"before\": null", "\"before\": \"off\""),
        "not json".to_owned(),
        "[]".to_owned(),
    ];
    for body in bad {
        write_record(&w, &body);
        let err = plan_undo(&w.ctx, &w.target()).unwrap_err();
        assert!(matches!(err, SkillError::BadRecord { .. }), "{body}: {err}");
        assert_eq!(
            err.to_string(),
            "cyber: the undo record for Claude Code (default) is not one cyber skills set made; nothing undone."
        );
        assert_eq!(
            json(&w.read_settings()),
            json("{\"skillOverrides\": {\"design\": \"off\"}}")
        );
    }
}

#[test]
fn undo_refuses_a_record_for_a_skill_that_fails_the_name_check() {
    let w = World::new();
    w.write_settings("{\"skillOverrides\": {\"gone\": \"off\"}}");
    write_record(&w, &record_body("gone", "null", "\"off\"", "default"));
    let err = plan_undo(&w.ctx, &w.target()).unwrap_err();
    assert!(matches!(err, SkillError::NotFound { .. }), "{err}");
}

#[test]
fn undo_refuses_a_record_replaced_after_the_question() {
    let w = World::new();
    w.skill(".claude", "other", None);
    w.write_settings("{\"skillOverrides\": {\"design\": \"off\", \"other\": \"off\"}}");
    write_record(&w, &record_body("design", "null", "\"off\"", "default"));
    let plan = plan_undo(&w.ctx, &w.target()).unwrap();
    write_record(&w, &record_body("other", "null", "\"off\"", "default"));
    let err = undo(
        &w.ctx,
        &w.target(),
        &plan.expected,
        PersonConfirmed::for_test(plan.action()),
    )
    .unwrap_err();
    assert_eq!(
        err.to_string(),
        "cyber: the undo record for Claude Code (default) changed since you were asked; nothing undone."
    );
    write_record(&w, &record_body("design", "\"on\"", "\"off\"", "default"));
    assert!(matches!(
        undo(
            &w.ctx,
            &w.target(),
            &plan.expected,
            PersonConfirmed::for_test(plan.action())
        ),
        Err(SkillError::RecordChanged { .. })
    ));
    assert_eq!(
        json(&w.read_settings()),
        json("{\"skillOverrides\": {\"design\": \"off\", \"other\": \"off\"}}")
    );
}

#[test]
fn undo_refuses_when_the_key_changed_after_the_set() {
    let w = World::new();
    w.set("design", SkillValue::Off).unwrap();
    w.write_settings("{\"skillOverrides\": {\"design\": \"name-only\"}}");
    let err = plan_undo(&w.ctx, &w.target()).unwrap_err();
    assert_eq!(
        err.to_string(),
        "cyber: skillOverrides.design changed after cyber skills set; nothing undone."
    );
    w.write_settings("{}");
    assert!(matches!(
        plan_undo(&w.ctx, &w.target()).unwrap_err(),
        SkillError::ChangedAfterSet { .. }
    ));
    assert_eq!(w.read_settings(), "{}");
}

#[test]
fn undo_with_a_changed_file_or_the_wrong_proof_writes_nothing() {
    let w = World::new();
    w.set("design", SkillValue::Off).unwrap();
    let plan = plan_undo(&w.ctx, &w.target()).unwrap();
    let wrong = [
        Action::SkillUndo {
            agent: RowAgent::ClaudeCode,
            profile: "default".into(),
            skill: "other".into(),
            before: plan.record.before,
            after: plan.record.after,
        },
        Action::SkillUndo {
            agent: RowAgent::ClaudeCode,
            profile: "work".into(),
            skill: "design".into(),
            before: plan.record.before,
            after: plan.record.after,
        },
        Action::SkillSet {
            agent: RowAgent::ClaudeCode,
            profile: "default".into(),
            name: "design".into(),
            value: SkillValue::On,
        },
    ];
    let before = w.read_settings();
    for action in wrong {
        let got = undo(
            &w.ctx,
            &w.target(),
            &plan.expected,
            PersonConfirmed::for_test(action),
        );
        assert!(
            matches!(
                got,
                Err(SkillError::WrongProof | SkillError::RecordChanged { .. })
            ),
            "{got:?}"
        );
    }
    let edited = format!("{}\n", before.trim_end());
    w.write_settings(&format!("{edited}\n"));
    let err = undo(
        &w.ctx,
        &w.target(),
        &plan.expected,
        PersonConfirmed::for_test(plan.action()),
    )
    .unwrap_err();
    assert!(matches!(err, SkillError::Changed { .. }), "{err}");
    assert!(
        record_path(&w.ctx.home, "default").exists(),
        "the record stays"
    );
}

#[test]
fn a_later_set_replaces_the_record_and_a_failed_record_is_removed() {
    let w = World::new();
    w.skill(".claude", "other", None);
    w.set("design", SkillValue::Off).unwrap();
    w.set("other", SkillValue::Off).unwrap();
    let record = json(&fs::read_to_string(record_path(&w.ctx.home, "default")).unwrap());
    assert_eq!(
        record["skill"], "other",
        "no redo: the later set replaced it"
    );
    FAIL_RECORD.with(|f| f.set(true));
    w.write_settings("{}");
    let done = w.set("design", SkillValue::Off).unwrap();
    assert!(matches!(done.undo, UndoStatus::Failed(_)), "{done:?}");
    assert!(!record_path(&w.ctx.home, "default").exists());
    assert_eq!(
        json(&w.read_settings()),
        json("{\"skillOverrides\": {\"design\": \"off\"}}")
    );
}

#[test]
fn a_write_while_another_holds_the_profile_lock_waits_then_is_busy() {
    let w = World::new();
    let held = lock(&w.ctx.home, "default", Duration::from_secs(1)).unwrap();
    let expected = w.expected();
    let start = std::time::Instant::now();
    let err = write::set_waiting(
        &w.ctx,
        &w.target(),
        "design",
        SkillValue::Off,
        &expected,
        proof_set("design", SkillValue::Off),
        Duration::from_millis(300),
    )
    .unwrap_err();
    assert!(start.elapsed() >= Duration::from_millis(250));
    assert!(matches!(err, SkillError::Busy { .. }), "{err}");
    assert!(!w.settings().exists());
    drop(held);
    assert!(w.set("design", SkillValue::Off).is_ok());
}

#[test]
fn a_crashed_writes_leftover_is_removed_by_the_next_write_and_named_for_doctor() {
    let w = World::new();
    w.write_settings("{}");
    let dir = w.profile(".claude");
    put(&dir.join(".settings.json.0123456789abcdef.tmp"), "x");
    put(&dir.join(".settings.json.tmp"), "x");
    put(&dir.join(".settings.json.0123456789abcde.tmp"), "x");
    put(&dir.join(".other.json.0123456789abcdef.tmp"), "x");
    assert_eq!(
        leftovers(&w.ctx.dirs),
        vec![dir.join(".settings.json.0123456789abcdef.tmp")]
    );
    w.set("design", SkillValue::Off).unwrap();
    assert!(leftovers(&w.ctx.dirs).is_empty());
    for kept in [
        ".settings.json.tmp",
        ".settings.json.0123456789abcde.tmp",
        ".other.json.0123456789abcdef.tmp",
    ] {
        assert!(dir.join(kept).exists(), "{kept}");
    }
}

pub(super) fn swept_soon(record: &Path, sweep: impl Fn()) -> bool {
    for _ in 0..200 {
        sweep();
        if !record.exists() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

#[test]
fn the_sweep_deletes_old_records_and_never_a_lock() {
    let w = World::new();
    w.set("design", SkillValue::Off).unwrap();
    let record = record_path(&w.ctx.home, "default");
    let lock = lock_path(&w.ctx.home, "default");
    assert!(record.is_file() && lock.is_file());
    sweep(&w.ctx.home, SystemTime::now());
    assert!(record.exists());
    sweep(
        &w.ctx.home,
        SystemTime::now() + Duration::from_secs(89 * 86_400),
    );
    assert!(record.exists());
    let held = write::lock(&w.ctx.home, "default", Duration::from_secs(1)).unwrap();
    sweep(
        &w.ctx.home,
        SystemTime::now() + Duration::from_secs(91 * 86_400),
    );
    assert!(record.exists(), "its lock is held");
    drop(held);
    assert!(swept_soon(&record, || sweep(
        &w.ctx.home,
        SystemTime::now() + Duration::from_secs(91 * 86_400),
    )));
    assert!(lock.exists(), "a lock is never deleted");
    let bare = tempfile::tempdir().unwrap();
    sweep(bare.path(), SystemTime::now());
    assert!(!undo_dir(bare.path()).exists());
}

#[test]
fn hook_logs_sweep_calls_the_skills_sweep() {
    let w = World::new();
    w.set("design", SkillValue::Off).unwrap();
    let record = record_path(&w.ctx.home, "default");
    assert!(swept_soon(&record, || crate::hook_log::sweep(
        &w.ctx.home,
        SystemTime::now() + Duration::from_secs(100 * 86_400),
    )));
    assert!(lock_path(&w.ctx.home, "default").exists());
}

#[test]
fn only_a_claude_code_profiles_settings_file_takes_the_lock() {
    let w = World::new();
    let home = &w.ctx.home;
    let dirs = &w.ctx.dirs;
    let take = |p: &Path| write::lock_for_write_in(p, dirs, Some(home)).unwrap();
    assert!(take(&w.settings()).is_some());
    assert!(take(&w.user.join(".claude-work/settings.json")).is_some());
    assert!(take(&w.user.join("project/.claude/settings.json")).is_none());
    assert!(take(&w.user.join("project/.claude/settings.local.json")).is_none());
    assert!(take(&w.profile(".claude").join("settings.local.json")).is_none());
    assert!(take(&w.user.join(".codex/hooks.json")).is_none());
    assert!(take(&w.user.join(".gemini/settings.json")).is_none());
    let mut dirs = w.ctx.dirs.clone();
    dirs.claude_config_dir = Some(w.user.join("elsewhere"));
    let held = write::lock_for_write_in(&w.user.join("elsewhere/settings.json"), &dirs, Some(home))
        .unwrap();
    assert!(held.is_some());
    assert!(lock_path(home, "elsewhere").is_file());
    assert!(write::lock_for_write_in(&w.settings(), &w.ctx.dirs, None)
        .unwrap()
        .is_none());
}

#[test]
fn lock_files_never_share_a_name_across_profiles() {
    let home = Path::new("/h");
    assert_ne!(lock_path(home, "a b"), lock_path(home, "a%20b"));
    assert_ne!(lock_path(home, "a/b"), lock_path(home, "a-b"));
    assert_eq!(
        lock_path(home, "../x").file_name().unwrap(),
        "claude-code-%2E%2E%2Fx.lock"
    );
    assert_eq!(
        record_path(home, "default"),
        Path::new("/h/skills-undo/claude-code-default.json")
    );
}

#[test]
fn a_hook_install_or_removal_waits_for_a_toggle_holding_the_lock() {
    use crate::hooks::{install_file_locked, uninstall_file_locked, Agent};
    let w = World::new();
    let dirs = w.ctx.dirs.clone();
    let home = w.ctx.home.clone();
    let path = w.settings();
    w.write_settings("{\"model\": \"opus\"}\n");
    let held = lock(&home, "default", Duration::from_secs(1)).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let handle = {
        let (dirs, home, path) = (dirs.clone(), home.clone(), path.clone());
        std::thread::spawn(move || {
            let take = |p: &Path| write::lock_for_write_in(p, &dirs, Some(&home));
            let got = install_file_locked(&path, Agent::ClaudeCode, "cyber", &take);
            tx.send(()).unwrap();
            got.map(|_| ())
        })
    };
    assert!(rx.recv_timeout(Duration::from_millis(400)).is_err());
    assert_eq!(w.read_settings(), "{\"model\": \"opus\"}\n");
    drop(held);
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    handle.join().unwrap().unwrap();
    assert!(w.read_settings().contains("hooks"));
    let held = lock(&home, "default", Duration::from_secs(1)).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let handle = {
        let (dirs, home, path) = (dirs.clone(), home.clone(), path.clone());
        std::thread::spawn(move || {
            let take = |p: &Path| write::lock_for_write_in(p, &dirs, Some(&home));
            let got = uninstall_file_locked(&path, Agent::ClaudeCode, &take);
            tx.send(()).unwrap();
            got.map(|_| ())
        })
    };
    assert!(rx.recv_timeout(Duration::from_millis(400)).is_err());
    assert!(w.read_settings().contains("hooks"));
    drop(held);
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    handle.join().unwrap().unwrap();
    assert!(!w.read_settings().contains("\"cyber"));
    w.set("design", SkillValue::Off).unwrap();
    install_file_locked(&path, Agent::ClaudeCode, "cyber", &|p| {
        write::lock_for_write_in(p, &dirs, Some(&home))
    })
    .unwrap();
    let both = w.read_settings();
    assert!(both.contains("skillOverrides") && both.contains("hooks"));
}

fn with_every_source(w: &World) -> PathBuf {
    let plugin = w.user.join("plugin-cache/review-kit");
    put(
        &plugin.join("skills/review/SKILL.md"),
        "---\ndescription: R\n---\n",
    );
    put(
        &w.profile(".claude").join("plugins/installed_plugins.json"),
        &format!(
            r#"{{"version": 2, "plugins": {{"review-kit@market": [{{"scope": "user", "installPath": "{}"}}]}}}}"#,
            plugin.display()
        ),
    );
    w.write_settings(
        r#"{"enabledPlugins": {"review-kit@market": true}, "skillOverrides": {"quiet": "off", "wordy": "name-only"}}"#,
    );
    w.skill(".claude", "quiet", None);
    w.skill(".claude", "wordy", None);
    w.skill(".claude", "folder-name", Some("other-name"));
    let project = w.user.join("proj");
    put(
        &project.join(".claude/skills/pk/SKILL.md"),
        "---\ndescription: Proj\n---\n",
    );
    put(
        &project.join(".agents/skills/cxp/SKILL.md"),
        "---\ndescription: CP\n---\n",
    );
    put(
        &w.user.join(".agents/skills/cx/SKILL.md"),
        "---\ndescription: X\n---\n",
    );
    put(
        &w.user.join(".codex/skills/.system/sys/SKILL.md"),
        "---\ndescription: S\n---\n",
    );
    project
}

fn hideable_of(got: &Installed, folder: &str) -> Result<(), Why> {
    let found = got
        .claude_code
        .iter()
        .flat_map(|p| p.skills.iter().map(|s| (RowAgent::ClaudeCode, s)))
        .chain(got.codex.iter().map(|s| (RowAgent::Codex, s)))
        .find(|(_, s)| s.folder == folder)
        .unwrap_or_else(|| panic!("no skill {folder}"));
    hideable(found.0, found.1)
}

#[test]
fn each_row_of_the_hideable_table_gives_its_answer() {
    let w = World::new();
    let project = with_every_source(&w);
    let got = installed_in(&w.ctx.dirs, &project);
    assert_eq!(hideable_of(&got, "design"), Ok(()));
    assert_eq!(hideable_of(&got, "quiet"), Ok(()));
    assert_eq!(hideable_of(&got, "wordy"), Err(Why::Value));
    assert_eq!(hideable_of(&got, "folder-name"), Err(Why::NameDiffers));
    assert_eq!(hideable_of(&got, "review"), Err(Why::Plugin));
    assert_eq!(hideable_of(&got, "pk"), Err(Why::Project));
    assert_eq!(hideable_of(&got, "cx"), Ok(()));
    assert_eq!(hideable_of(&got, "cxp"), Err(Why::Project));
    assert_eq!(hideable_of(&got, "sys"), Err(Why::System));
}

#[test]
fn a_profile_whose_settings_cannot_be_read_hides_nothing() {
    let w = World::new();
    w.write_settings("{not json");
    let got = installed(&w.ctx.dirs);
    assert_eq!(hideable_of(&got, "design"), Err(Why::Settings));
}

#[test]
fn a_skill_is_not_hideable_for_an_agent_that_does_not_own_its_source() {
    let w = World::new();
    let project = with_every_source(&w);
    let got = installed_in(&w.ctx.dirs, &project);
    let design = &profile_of(&got, "default")
        .skills
        .iter()
        .find(|s| s.folder == "design")
        .unwrap();
    assert_eq!(hideable(RowAgent::Codex, design), Err(Why::OtherAgent));
}

#[test]
fn project_and_system_skills_are_read_only_for_the_folder_asked_about() {
    let w = World::new();
    let project = with_every_source(&w);
    let elsewhere = installed_in(&w.ctx.dirs, &w.user);
    assert!(!profile_of(&elsewhere, "default")
        .skills
        .iter()
        .any(|s| s.folder == "pk"));
    assert!(!elsewhere.codex.iter().any(|s| s.folder == "cxp"));
    assert!(elsewhere.codex.iter().any(|s| s.folder == "sys"));
    let here = installed_in(&w.ctx.dirs, &project);
    let pk = profile_of(&here, "default")
        .skills
        .iter()
        .find(|s| s.folder == "pk")
        .unwrap();
    assert_eq!(pk.source, Source::Project);
    assert_eq!(installed(&w.ctx.dirs), {
        let mut plain = here.clone();
        plain.claude_code[0].skills.retain(|s| s.folder != "pk");
        plain.codex.retain(|s| s.folder == "cx");
        plain
    });
}

#[test]
fn the_cost_of_a_folder_is_counted_by_reason_and_in_full() {
    let w = World::new();
    let project = with_every_source(&w);
    let long = "x".repeat(1500);
    put(
        &w.profile(".claude").join("skills/longer/SKILL.md"),
        &format!("---\nname: longer\ndescription: {long}\n---\nBody\n"),
    );
    assert_eq!(
        installed(&w.ctx.dirs).claude_code[0]
            .skills
            .iter()
            .find(|s| s.folder == "longer")
            .unwrap()
            .description
            .as_ref()
            .unwrap()
            .len(),
        1024
    );
    let measured = cost(&w.ctx.dirs, &project);
    assert_eq!(measured.not_counted, vec![BUILT_IN_NOT_COUNTED.to_owned()]);
    assert_eq!(measured.profiles.len(), 2);

    let claude = &measured.profiles[0];
    assert_eq!(
        (claude.agent, claude.profile.as_str()),
        (RowAgent::ClaudeCode, "default")
    );
    assert_eq!(claude.skill_count(), 6);
    let design = 6 + 7;
    let longer = 6 + 1500;
    let wordy = 5 + 7;
    let folder_name = 10 + 7;
    let review = 6 + 1;
    let pk = 2 + 4;
    assert_eq!(
        claude.bytes(),
        design + longer + wordy + folder_name + review + pk
    );
    assert_eq!(claude.hideable_bytes(), design + longer);
    assert_eq!(
        claude.visible(),
        vec![
            Bucket {
                why: Why::Plugin,
                skills: 1,
                bytes: review
            },
            Bucket {
                why: Why::Project,
                skills: 1,
                bytes: pk
            },
            Bucket {
                why: Why::NameDiffers,
                skills: 1,
                bytes: folder_name
            },
            Bucket {
                why: Why::Value,
                skills: 1,
                bytes: wordy
            },
        ]
    );

    let codex = &measured.profiles[1];
    assert_eq!(
        (codex.agent, codex.profile.as_str()),
        (RowAgent::Codex, "codex")
    );
    assert_eq!(codex.skill_count(), 3);
    assert_eq!(codex.bytes(), (2 + 1) + (3 + 2) + (3 + 1));
    assert_eq!(codex.hideable_bytes(), 2 + 1);
    assert_eq!(
        codex.visible(),
        vec![
            Bucket {
                why: Why::Project,
                skills: 1,
                bytes: 3 + 2
            },
            Bucket {
                why: Why::System,
                skills: 1,
                bytes: 3 + 1
            },
        ]
    );
}

#[test]
fn a_skill_switched_off_in_its_profile_is_not_in_the_count() {
    let w = World::new();
    w.write_settings(r#"{"skillOverrides": {"design": "off"}}"#);
    let measured = cost(&w.ctx.dirs, &w.user);
    let claude = &measured.profiles[0];
    assert_eq!((claude.skill_count(), claude.bytes()), (0, 0));
    assert_eq!(claude.skills.len(), 1);
}

#[test]
fn a_folded_description_is_counted_as_the_host_would_read_it() {
    let w = World::new();
    put(
        &w.profile(".claude").join("skills/design/SKILL.md"),
        "---\nname: design\ndescription: >\n  one two\n  three\n---\nBody\n",
    );
    let measured = cost(&w.ctx.dirs, &w.user);
    assert_eq!(
        measured.profiles[0].bytes(),
        6 + "one two three".len() as u64
    );
}

#[test]
fn a_home_with_no_codex_skills_has_no_codex_row() {
    let w = World::new();
    let measured = cost(&w.ctx.dirs, &w.user);
    assert_eq!(measured.profiles.len(), 1);
}

#[test]
fn a_folder_that_is_the_profiles_own_skills_folder_adds_no_project_skills() {
    let w = World::new();
    put(
        &w.user.join(".agents/skills/cx/SKILL.md"),
        "---\ndescription: X\n---\n",
    );
    let got = installed_in(&w.ctx.dirs, &w.user);
    assert_eq!(got, installed(&w.ctx.dirs));
    assert_eq!(profile_of(&got, "default").skills.len(), 1);
    assert_eq!(got.codex.len(), 1);
}

fn codex_skill(w: &World, relative: &str, name: &str) {
    put(
        &w.user.join(relative).join("SKILL.md"),
        &format!("---\nname: {name}\ndescription: About {name}\n---\n"),
    );
}

fn codex_paths(w: &World, got: &Installed) -> Vec<String> {
    let mut paths: Vec<String> = got
        .codex
        .iter()
        .map(|s| s.path.strip_prefix(&w.user).unwrap().display().to_string())
        .collect();
    paths.sort();
    paths
}

#[test]
fn codex_reads_nested_agents_skills_and_codex_home_skills_as_user_skills() {
    let w = World::new();
    codex_skill(&w, ".agents/skills/top", "top");
    codex_skill(&w, ".agents/skills/synced/abc_def/deep", "deep");
    codex_skill(&w, ".agents/skills/synced/abc_def/deeper/still", "still");
    codex_skill(&w, ".agents/skills/.trash/old/gone", "gone");
    codex_skill(&w, ".agents/skills/synced/.bucket/hidden-dir", "hidden-dir");
    codex_skill(&w, ".codex/skills/mine", "mine");
    codex_skill(&w, ".codex/skills/.system/sys", "sys");
    let got = installed(&w.ctx.dirs);
    assert_eq!(
        codex_paths(&w, &got),
        [
            ".agents/skills/synced/abc_def/deep/SKILL.md",
            ".agents/skills/synced/abc_def/deeper/still/SKILL.md",
            ".agents/skills/top/SKILL.md",
            ".codex/skills/mine/SKILL.md",
        ]
    );
    for s in &got.codex {
        assert_eq!(s.source, Source::CodexUser);
        assert_eq!(hideable(RowAgent::Codex, s), Ok(()));
    }
    let deep = got.codex.iter().find(|s| s.name == "deep").unwrap();
    assert_eq!(deep.folder, "deep");
    let own = installed_in(&w.ctx.dirs, &w.user.join("proj"));
    let sys = own.codex.iter().find(|s| s.folder == "sys").unwrap();
    assert_eq!(sys.source, Source::CodexSystem);
    assert_eq!(hideable(RowAgent::Codex, sys), Err(Why::System));
}

#[test]
fn codex_follows_links_stops_at_six_levels_and_survives_a_link_loop() {
    let w = World::new();
    codex_skill(&w, ".agents/skills/a/b/c/d/e/f", "six");
    codex_skill(&w, ".agents/skills/a/b/c/d/e/f/g", "seven");
    let outside = w.user.join("elsewhere/linked");
    put(&outside.join("SKILL.md"), "---\nname: linked\n---\n");
    symlink(&outside, w.user.join(".agents/skills/linked")).unwrap();
    symlink(
        w.user.join(".agents/skills"),
        w.user.join(".agents/skills/a/loop"),
    )
    .unwrap();
    let got = installed(&w.ctx.dirs);
    let mut names: Vec<&str> = got.codex.iter().map(|s| s.name.as_str()).collect();
    names.sort();
    assert_eq!(names, ["linked", "six"]);
    let linked = got.codex.iter().find(|s| s.name == "linked").unwrap();
    assert_eq!(linked.comes_from, Some(outside.canonicalize().unwrap()));
}

#[test]
fn one_skill_reached_through_two_codex_roots_is_read_once() {
    let w = World::new();
    codex_skill(&w, ".agents/skills/shared", "shared");
    fs::create_dir_all(w.user.join(".codex")).unwrap();
    symlink(w.user.join(".agents/skills"), w.user.join(".codex/skills")).unwrap();
    let got = installed(&w.ctx.dirs);
    assert_eq!(got.codex.len(), 1);
}

fn plugin_files(w: &World, market: &str, plugin: &str, version: &str, skills: &[&str]) {
    let root = format!(".codex/plugins/cache/{market}/{plugin}/{version}");
    put(
        &w.user.join(&root).join(".codex-plugin/plugin.json"),
        &format!(r#"{{"name": "{plugin}", "version": "{version}", "skills": "./skills/"}}"#),
    );
    for skill in skills {
        codex_skill(w, &format!("{root}/skills/{skill}"), skill);
    }
}

#[test]
fn codex_plugin_skills_are_read_for_enabled_plugins_at_their_current_version_and_cannot_be_hidden()
{
    let w = World::new();
    put(
        &w.user.join(".codex/config.toml"),
        "[plugins.\"draft@market\"]\nenabled = true\n\n[plugins.\"off@market\"]\nenabled = false\n\n[plugins.\"bare@market\"]\n",
    );
    plugin_files(&w, "market", "draft", "0.1.0", &["old-only"]);
    plugin_files(&w, "market", "draft", "0.2.0", &["write", "review"]);
    plugin_files(&w, "market", "off", "1.0.0", &["quiet"]);
    plugin_files(&w, "market", "bare", "1.0.0", &["plain"]);
    plugin_files(&w, "market", "unlisted", "1.0.0", &["stray"]);
    plugin_files(&w, "market", "plugin-install-x1", "1.0.0", &["partial"]);
    let got = installed(&w.ctx.dirs);
    let mut names: Vec<&str> = got.codex.iter().map(|s| s.name.as_str()).collect();
    names.sort();
    assert_eq!(names, ["bare:plain", "draft:review", "draft:write"]);
    for s in &got.codex {
        assert_eq!(
            s.source,
            Source::CodexPlugin {
                plugin: s.name.split(':').next().unwrap().to_owned()
            }
        );
        assert_eq!(hideable(RowAgent::Codex, s), Err(Why::Plugin));
        assert_eq!(s.folder, s.name);
    }
}

#[test]
fn a_local_plugin_version_wins_and_the_remote_marketplace_needs_no_config_entry() {
    let w = World::new();
    put(&w.user.join(".codex/config.toml"), "[features]\nx = true\n");
    plugin_files(&w, "openai-curated-remote", "remote", "9.0.0", &["alpha"]);
    plugin_files(
        &w,
        "openai-curated-remote",
        "plugin-tools",
        "1.0.0",
        &["beta"],
    );
    plugin_files(
        &w,
        "openai-curated-remote",
        "plugin-install-ab12",
        "1.0.0",
        &["tmp"],
    );
    plugin_files(
        &w,
        "openai-curated-remote",
        "plugin-backup-ab12",
        "1.0.0",
        &["tmp2"],
    );
    plugin_files(&w, "market", "unlisted", "1.0.0", &["stray"]);
    let got = installed(&w.ctx.dirs);
    let mut names: Vec<&str> = got.codex.iter().map(|s| s.name.as_str()).collect();
    names.sort();
    assert_eq!(names, ["plugin-tools:beta", "remote:alpha"]);

    let w = World::new();
    put(
        &w.user.join(".codex/config.toml"),
        "[plugins.\"p@market\"]\nenabled = true\n",
    );
    plugin_files(&w, "market", "p", "local", &["from-local"]);
    plugin_files(&w, "market", "p", "2.0.0", &["from-two"]);
    let got = installed(&w.ctx.dirs);
    assert_eq!(got.codex.len(), 1);
    assert_eq!(got.codex[0].name, "p:from-local");
}

#[test]
fn the_highest_plugin_version_wins_by_number_not_by_text() {
    let w = World::new();
    put(
        &w.user.join(".codex/config.toml"),
        "[plugins.\"p@market\"]\nenabled = true\n",
    );
    plugin_files(&w, "market", "p", "1.9.0", &["from-nine"]);
    plugin_files(&w, "market", "p", "1.10.0", &["from-ten"]);
    plugin_files(&w, "market", "p", "1.2.0", &["from-two"]);
    let got = installed(&w.ctx.dirs);
    assert_eq!(got.codex.len(), 1);
    assert_eq!(got.codex[0].name, "p:from-ten");
}

#[test]
fn a_plugin_manifest_names_the_namespace_and_points_at_its_skills_folder() {
    let w = World::new();
    put(
        &w.user.join(".codex/config.toml"),
        "[plugins.\"dir-name@market\"]\nenabled = true\n\n[plugins.\"escape@market\"]\nenabled = true\n",
    );
    let root = ".codex/plugins/cache/market/dir-name/1.0.0";
    put(
        &w.user.join(root).join(".claude-plugin/plugin.json"),
        r#"{"name": "shown", "skills": "./custom/"}"#,
    );
    codex_skill(&w, &format!("{root}/custom/one"), "one");
    codex_skill(&w, &format!("{root}/skills/ignored"), "ignored");
    let root = ".codex/plugins/cache/market/escape/1.0.0";
    put(
        &w.user.join(root).join(".codex-plugin/plugin.json"),
        r#"{"name": "../up", "skills": "../../outside"}"#,
    );
    codex_skill(&w, &format!("{root}/skills/inside"), "inside");
    let got = installed(&w.ctx.dirs);
    let mut names: Vec<&str> = got.codex.iter().map(|s| s.name.as_str()).collect();
    names.sort();
    assert_eq!(names, ["escape:inside", "shown:one"]);
}

#[test]
fn an_unreadable_codex_config_leaves_user_skills_and_no_plugin_skills() {
    let w = World::new();
    codex_skill(&w, ".agents/skills/mine", "mine");
    put(&w.user.join(".codex/config.toml"), "[plugins\nbroken");
    plugin_files(&w, "market", "p", "1.0.0", &["s"]);
    let got = installed(&w.ctx.dirs);
    assert_eq!(got.codex.len(), 1);
    assert_eq!(got.codex[0].name, "mine");
}

#[test]
fn codex_skills_codex_leaves_out_of_its_listing_are_not_counted() {
    let w = World::new();
    codex_skill(&w, ".agents/skills/mine", "mine");
    codex_skill(&w, ".agents/skills/switched-off", "switched-off");
    codex_skill(&w, ".agents/skills/by-name-only", "by-name-only");
    put(
        &w.user
            .join(".agents/skills/by-name-only/agents/openai.yaml"),
        "interface:\n  display_name: By name\npolicy:\n  allow_implicit_invocation: false\n",
    );
    codex_skill(&w, ".codex/skills/.system/shown", "shown");
    codex_skill(&w, ".codex/skills/.system/asked-for", "asked-for");
    put(
        &w.user
            .join(".codex/skills/.system/asked-for/agents/openai.yaml"),
        "policy:\n  allow_implicit_invocation: false\n",
    );
    codex_skill(&w, ".codex/skills/.system/allowed", "allowed");
    put(
        &w.user
            .join(".codex/skills/.system/allowed/agents/openai.yaml"),
        "policy:\n  allow_implicit_invocation: true\n",
    );
    put(
        &w.user.join(".codex/config.toml"),
        "[[skills.config]]\npath = \"~/.agents/skills/switched-off/SKILL.md\"\nenabled = false\n\n[[skills.config]]\npath = \"~/.agents/skills/mine\"\nenabled = true\n",
    );
    let got = cost(&w.ctx.dirs, &w.user.join("proj"));
    let codex = got
        .profiles
        .iter()
        .find(|p| p.agent == RowAgent::Codex)
        .unwrap();
    let mut listed: Vec<&str> = codex
        .skills
        .iter()
        .filter(|c| c.listed)
        .map(|c| c.skill.folder.as_str())
        .collect();
    listed.sort();
    assert_eq!(listed, ["allowed", "mine", "shown"]);
    assert_eq!(codex.skill_count(), 3);
    assert_eq!(codex.skills.len(), 6);
    assert_eq!(
        codex.visible(),
        vec![Bucket {
            why: Why::System,
            skills: 2,
            bytes: ("allowed".len() + "About allowed".len() + "shown".len() + "About shown".len())
                as u64
        }]
    );
}

#[test]
fn codex_plugin_skills_count_with_their_namespace_in_the_cost() {
    let w = World::new();
    put(
        &w.user.join(".codex/config.toml"),
        "[plugins.\"draft@market\"]\nenabled = true\n",
    );
    plugin_files(&w, "market", "draft", "0.2.0", &["write"]);
    codex_skill(&w, ".agents/skills/mine", "mine");
    let got = cost(&w.ctx.dirs, &w.user.join("proj"));
    let codex = got
        .profiles
        .iter()
        .find(|p| p.agent == RowAgent::Codex)
        .unwrap();
    assert_eq!(codex.skill_count(), 2);
    let plugin = codex
        .skills
        .iter()
        .find(|c| matches!(c.skill.source, Source::CodexPlugin { .. }))
        .unwrap();
    assert_eq!(
        plugin.bytes,
        ("draft:write".len() + "About write".len()) as u64
    );
    assert_eq!(
        codex.visible(),
        vec![Bucket {
            why: Why::Plugin,
            skills: 1,
            bytes: plugin.bytes
        }]
    );
}
