#![allow(clippy::disallowed_methods)]

use std::fs;
use std::path::{Path, PathBuf};

use cyber_app::instincts::Control;
use cyber_app::loadout_edit::{Person, Sheet};
use cyber_app::settings_view::Pane;
use cyber_app::shell::Section;
use cyber_app::{State, view};
use cyber_core::hooks::AgentDirs;
use cyber_core::skills::Lookup;
use rune::{Env, Key, KeyEvent, Mods, Runtime};
use serde_json::Value;

const SETTINGS: &str = "{\n  \"env\": {\"TOKEN\": \"secret-not-shown\"},\n  \"skillOverrides\": {\n    \"review\": \"off\",\n    \"wiki\": \"name-only\",\n    \"legacy\": \"user-invocable-only\",\n    \"odd\": \"maybe\"\n  },\n  \"enabledPlugins\": {\"review-kit@market\": true}\n}\n";

struct World {
    _tmp: tempfile::TempDir,
    user: PathBuf,
    home: PathBuf,
}

impl World {
    fn settings(&self) -> PathBuf {
        self.user.join(".claude/settings.json")
    }
    fn dirs(&self) -> AgentDirs {
        AgentDirs {
            user_home: Some(self.user.clone()),
            claude_config_dir: None,
            codex_home: Some(self.user.join(".codex")),
        }
    }
    fn lookup(&self) -> Lookup {
        Lookup {
            user_home: Some(self.user.clone()),
            fixed: Vec::new(),
            shell: None,
            timeout: std::time::Duration::from_secs(2),
        }
    }
}

fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn skill(base: &Path, folder: &str, name: Option<&str>) {
    let front = match name {
        Some(n) => format!("---\nname: {n}\ndescription: The {folder} skill.\n---\nBody.\n"),
        None => format!("---\ndescription: The {folder} skill.\n---\nBody.\n"),
    };
    put(&base.join(folder).join("SKILL.md"), &front);
}

fn world(version: Option<&str>) -> World {
    let tmp = tempfile::tempdir().unwrap();
    let user = tmp.path().join("user");
    let home = tmp.path().join("home");
    let claude = user.join(".claude");
    put(&claude.join("CLAUDE.md"), "# Base\nBe brief.\n");
    for folder in ["design", "review", "wiki", "legacy", "odd"] {
        skill(&claude.join("skills"), folder, None);
    }
    skill(&claude.join("skills"), "tidy", Some("tidy-up"));
    let plugin = tmp.path().join("plugin-store/review-kit");
    skill(&plugin.join("skills"), "audit", None);
    put(
        &claude.join("plugins/installed_plugins.json"),
        &format!(
            "{{\"plugins\": {{\"review-kit@market\": [{{\"installPath\": \"{}\"}}]}}}}",
            plugin.display()
        ),
    );
    put(&claude.join("settings.json"), SETTINGS);
    skill(&user.join(".agents/skills"), "release", None);
    put(&user.join(".codex/AGENTS.md"), "# Codex\n");
    if let Some(v) = version {
        let bin = user.join(".local/bin/claude");
        put(&bin, &format!("#!/bin/sh\necho '{v} (Claude Code)'\n"));
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
    }
    put(
        &home.join("chips/craft.md"),
        "# Craft\nUI work: native feel.\n",
    );
    put(&home.join("chips/ops.md"), "# Ops\nRunbooks.\n");
    put(
        &home.join("config.toml"),
        "scorecard_holdout = true\nchip_defaults = [\"profile:default=craft\", \"project:~/code/site=ops\", \"profile:work=crafts\"]\n",
    );
    World {
        _tmp: tmp,
        user,
        home,
    }
}

fn state(w: &World, person: Person) -> State {
    let dirs = w.dirs();
    let data = cyber_app::data::load(
        &w.home,
        &dirs,
        time::macros::datetime!(2026-12-10 12:00 UTC),
    )
    .unwrap();
    let mut s = State {
        section: Section::Settings,
        pane: Pane::Instincts,
        data: cyber_app::ui::state::Loadable::Ready(data),
        home: w.home.clone(),
        dirs,
        person,
        lookup: w.lookup(),
        ..State::default()
    };
    s.check_claude_now();
    s
}

fn runtime(s: State) -> Runtime<State> {
    let mut rt = Runtime::new(
        s,
        view,
        (1100.0, 2400.0),
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    rt.on_key = cyber_app::spec().on_key;
    rt.frame(0.0);
    rt
}

fn frame(rt: &mut Runtime<State>) {
    rt.state.settle_io();
    rt.invalidate();
    rt.frame(1.0 / 60.0);
}

fn click(rt: &mut Runtime<State>, key: &str) {
    rt.click(key);
    frame(rt);
}

fn nodes(tree: &Value) -> Vec<&Value> {
    let mut out = vec![tree];
    if let Some(children) = tree["children"].as_array() {
        for child in children {
            out.extend(nodes(child));
        }
    }
    out
}

fn has_name(rt: &Runtime<State>, name: &str) -> bool {
    nodes(&rt.accessibility_json())
        .iter()
        .any(|n| n["name"] == name)
}

fn name_starting(rt: &Runtime<State>, prefix: &str) -> Option<String> {
    nodes(&rt.accessibility_json())
        .iter()
        .filter_map(|n| n["name"].as_str())
        .find(|n| n.starts_with(prefix))
        .map(str::to_owned)
}

fn role_count(rt: &Runtime<State>, role: &str) -> usize {
    nodes(&rt.accessibility_json())
        .iter()
        .filter(|n| n["role"] == role)
        .count()
}

fn has_state(rt: &Runtime<State>, name: &str, state: &str) -> bool {
    nodes(&rt.accessibility_json()).iter().any(|n| {
        n["name"] == name
            && n["states"]
                .as_array()
                .is_some_and(|s| s.iter().any(|v| v == state))
    })
}

fn is_disabled(rt: &Runtime<State>, name: &str) -> bool {
    has_state(rt, name, "disabled")
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

fn person_log(home: &Path) -> Vec<Value> {
    let Ok(dir) = fs::read_dir(home.join("logs")) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in dir.flatten() {
        if e.file_name().to_string_lossy().starts_with("person-") {
            for l in read(&e.path()).lines() {
                out.push(serde_json::from_str(l).unwrap());
            }
        }
    }
    out
}

const DESIGN_SWITCH: &str = "instincts/skill/claude/default/design/switch";

#[test]
fn the_page_has_its_title_and_three_groups() {
    let w = world(Some("2.1.340"));
    let rt = runtime(state(&w, Person::present()));
    assert!(has_name(&rt, "Session start and skills"));
    for group in [
        "Instructions every session gets",
        "Chips",
        "Skills for Claude Code (default) and OpenCode",
    ] {
        assert!(has_name(&rt, group), "no group {group}");
    }
    assert_eq!(
        role_count(&rt, "heading"),
        11,
        "the window's own (Cyber, the section and Repositories), the pane's title and one per group"
    );
}

#[test]
fn instructions_are_a_table_of_file_agent_and_size_and_each_row_opens_its_file() {
    let w = world(Some("2.1.340"));
    let rt = runtime(state(&w, Person::present()));
    for column in ["File", "Agent", "Size"] {
        assert!(has_name(&rt, column), "no column {column}");
    }
    assert!(has_name(
        &rt,
        "~/.claude/CLAUDE.md, Claude Code (default), 17 B"
    ));
    assert!(has_name(&rt, "~/.codex/AGENTS.md, Codex, 8 B"));
    for key in ["instincts/base/0", "instincts/base/1"] {
        let tree = rt.accessibility_json();
        let row = nodes(&tree)
            .into_iter()
            .find(|n| n["role"] == "button" && n["name"].as_str().is_some_and(|s| s.contains("B")))
            .is_some();
        assert!(row, "{key} is a pressable row");
    }
}

#[test]
fn a_chip_row_opens_the_loadout() {
    let w = world(Some("2.1.340"));
    let mut rt = runtime(state(&w, Person::present()));
    assert!(has_name(
        &rt,
        "craft, Default for the default profile, 30 B"
    ));
    click(&mut rt, "instincts/chip/craft");
    assert_eq!(rt.state.section, Section::Loadout);
}

#[test]
fn the_holdout_and_the_defaults_that_name_no_chip_read_in_plain_words() {
    let w = world(Some("2.1.340"));
    let rt = runtime(state(&w, Person::present()));
    assert!(has_name(&rt, "Compare with and without chips"));
    assert!(has_name(&rt, "On"));
    assert!(has_name(&rt, "Defaults to fix"));
    assert!(has_name(&rt, "Profile work"));
    let tree = rt.accessibility_json();
    let shown: Vec<&str> = nodes(&tree)
        .iter()
        .filter(|n| n["role"] == "label")
        .filter_map(|n| n["name"].as_str())
        .collect();
    assert!(
        shown.iter().all(|l| !l.contains("(cyber ")),
        "a command in brackets is not drawn: {shown:?}"
    );
}

#[test]
fn a_home_with_no_chips_folder_offers_the_loadout_and_hides_the_chip_table() {
    let w = world(Some("2.1.340"));
    fs::remove_dir_all(w.home.join("chips")).unwrap();
    fs::write(w.home.join("config.toml"), "").unwrap();
    let mut rt = runtime(state(&w, Person::present()));
    assert!(!has_name(&rt, "Chip"));
    click(&mut rt, "instincts/chips/open");
    assert_eq!(rt.state.section, Section::Loadout);
}

#[test]
fn skills_are_grouped_by_who_sees_them_and_each_switch_is_named() {
    let w = world(Some("2.1.340"));
    let rt = runtime(state(&w, Person::present()));
    assert!(has_name(&rt, "Skills for Claude Code (default)"));
    assert!(has_name(&rt, "Skills for Codex and OpenCode"));
    assert!(has_state(
        &rt,
        "design for Claude Code (default) and OpenCode",
        "checked"
    ));
    assert!(has_state(
        &rt,
        "review for Claude Code (default) and OpenCode",
        "unchecked"
    ));
    assert_eq!(
        role_count(&rt, "switch"),
        2,
        "only a personal skill has one"
    );
    assert!(has_name(&rt, "Unknown value"));
    assert!(has_name(&rt, "Name only"));
    assert!(has_name(&rt, "Plugin"));
    assert!(has_name(&rt, "Read only"));
}

#[test]
fn codex_plugin_skills_and_a_second_skill_of_the_same_name_get_their_own_rows() {
    let w = world(Some("2.1.340"));
    let codex = w.user.join(".codex");
    put(
        &codex.join("config.toml"),
        "[plugins.\"kit@market\"]\nenabled = true\n",
    );
    let kit = codex.join("plugins/cache/market/kit/1.0.0");
    put(
        &kit.join(".codex-plugin/plugin.json"),
        "{\"name\": \"kit\", \"skills\": \"./skills/\"}",
    );
    skill(&kit.join("skills"), "lint", None);
    skill(&w.user.join(".agents/skills/synced/copy"), "release", None);
    let rt = runtime(state(&w, Person::present()));
    assert!(has_name(&rt, "Skills for Codex"));
    assert!(has_name(&rt, "kit:lint"));
    assert!(has_name(&rt, "Codex plugin skills have no switch"));
    let releases = nodes(&rt.accessibility_json())
        .iter()
        .filter(|n| n["name"] == "release")
        .count();
    assert_eq!(releases, 2);
}

#[test]
fn the_page_names_the_binary_it_checked() {
    let w = world(Some("2.1.340"));
    let rt = runtime(state(&w, Person::present()));
    assert!(has_name(&rt, "Claude Code 2.1.340 at ~/.local/bin/claude"));
}

#[test]
fn without_a_claude_that_says_2_1_129_or_later_the_skills_are_read_only() {
    for version in [None, Some("2.1.100")] {
        let w = world(version);
        let rt = runtime(state(&w, Person::present()));
        assert_eq!(role_count(&rt, "switch"), 0, "{version:?}");
        assert_eq!(read(&w.settings()), SETTINGS);
    }
}

#[test]
fn no_skills_keeps_the_frame_and_says_what_will_fill_it() {
    let w = world(Some("2.1.340"));
    fs::remove_dir_all(w.user.join(".claude/skills")).unwrap();
    fs::remove_dir_all(w.user.join(".agents")).unwrap();
    fs::remove_dir_all(w.user.join(".claude/plugins")).unwrap();
    let rt = runtime(state(&w, Person::present()));
    assert!(has_name(&rt, "Instructions every session gets"));
    assert_eq!(role_count(&rt, "switch"), 0);
}

fn press_return(rt: &mut Runtime<State>) {
    rt.key(KeyEvent {
        key: Key::Enter,
        mods: Mods::default(),
    });
    frame(rt);
}

#[test]
fn the_sheet_asks_in_one_sentence_with_the_file_behind_details() {
    let w = world(Some("2.1.340"));
    let mut rt = runtime(state(&w, Person::present()));
    click(&mut rt, DESIGN_SWITCH);
    assert!(matches!(
        rt.state.confirm.as_ref().map(|c| &c.sheet),
        Some(Sheet::SkillSet(_))
    ));
    assert!(has_name(&rt, "Turn off design for Claude Code"));
    assert!(has_name(&rt, "New Claude Code sessions won't load it."));
    assert!(has_name(&rt, "Turn off") && has_name(&rt, "Cancel") && has_name(&rt, "Details"));
    assert!(name_starting(&rt, "It sets skillOverrides").is_none());
    click(&mut rt, "chip-sheet/details");
    assert!(
        name_starting(&rt, "It sets skillOverrides.design to \"off\" in")
            .is_some_and(|l| l.contains(".claude/settings.json"))
    );
    assert!(!format!("{:?}", rt.accessibility_json()).contains("secret-not-shown"));
    assert_eq!(read(&w.settings()), SETTINGS, "opening writes nothing");
}

#[test]
fn the_knob_moves_only_after_the_confirm_and_return_presses_cancel() {
    let w = world(Some("2.1.340"));
    let mut rt = runtime(state(&w, Person::present()));
    let name = "design for Claude Code (default) and OpenCode";
    click(&mut rt, DESIGN_SWITCH);
    assert!(rt.state.confirm.is_some());
    press_return(&mut rt);
    assert!(rt.state.confirm.is_none(), "Return pressed Cancel");
    assert!(
        has_state(&rt, name, "checked"),
        "the knob stays until a confirm"
    );
    assert_eq!(read(&w.settings()), SETTINGS);
    click(&mut rt, DESIGN_SWITCH);
    click(&mut rt, "chip-sheet/confirm");
    assert!(rt.state.confirm.is_none());
    assert!(has_state(&rt, name, "unchecked"));
    let tree: Value = serde_json::from_str(&read(&w.settings())).unwrap();
    assert_eq!(tree["skillOverrides"]["design"], "off");
    assert_eq!(tree["env"]["TOKEN"], "secret-not-shown", "the rest is kept");
    let rows = &rt
        .state
        .home_data()
        .unwrap()
        .settings()
        .unwrap()
        .instincts
        .skills;
    assert_eq!(
        rows.iter().find(|r| r.name == "design").unwrap().control,
        Control::Switch { on: false }
    );
    let log = person_log(&w.home);
    assert_eq!(log.len(), 1, "{log:?}");
    assert_eq!(log[0]["action"], "skill-set");
    assert_eq!(log[0]["via"], "app");
}

#[test]
fn the_toast_offers_undo_which_opens_the_undo_sheet() {
    let w = world(Some("2.1.340"));
    let mut rt = runtime(state(&w, Person::present()));
    click(&mut rt, DESIGN_SWITCH);
    click(&mut rt, "chip-sheet/confirm");
    assert!(has_name(&rt, "Turned off design"));
    assert!(has_name(&rt, "Undo"), "the toast offers Undo");
    let after_set = read(&w.settings());
    let id = rt
        .state
        .toasts
        .visible()
        .iter()
        .find(|t| t.options.undo.is_some())
        .map(|t| t.id)
        .expect("a toast with Undo");
    click(&mut rt, &format!("toast/{id}/undo"));
    assert!(matches!(
        rt.state.confirm.as_ref().map(|c| &c.sheet),
        Some(Sheet::SkillUndo(_))
    ));
    assert_eq!(
        read(&w.settings()),
        after_set,
        "the undo sheet writes nothing"
    );
    click(&mut rt, "chip-sheet/confirm");
    assert!(rt.state.confirm.is_none());
    let tree: Value = serde_json::from_str(&read(&w.settings())).unwrap();
    assert!(tree["skillOverrides"].get("design").is_none());
    let log = person_log(&w.home);
    assert_eq!(
        log.iter()
            .map(|l| l["action"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["skill-set", "skill-undo"]
    );
}

#[test]
fn a_file_changed_while_the_sheet_was_open_is_refused_and_left_as_it_is() {
    let w = world(Some("2.1.340"));
    let mut rt = runtime(state(&w, Person::present()));
    click(&mut rt, DESIGN_SWITCH);
    let changed = SETTINGS.replace(
        "\"env\"",
        "\"permissions\": {\"deny\": [\"Bash(rm:*)\"]},\n  \"env\"",
    );
    put(&w.settings(), &changed);
    click(&mut rt, "chip-sheet/confirm");
    assert!(rt.state.confirm.is_some(), "the sheet stays, saying why");
    assert_eq!(
        read(&w.settings()),
        changed,
        "the file is as the person left it"
    );
    assert!(person_log(&w.home).is_empty());
}

#[test]
fn under_an_agent_marker_or_headless_the_switch_cannot_be_pressed() {
    for person in [
        Person {
            agent: Some(("CLAUDECODE", "Claude Code")),
            headless: false,
        },
        Person {
            agent: None,
            headless: true,
        },
    ] {
        let w = world(Some("2.1.340"));
        let mut rt = runtime(state(&w, person));
        assert!(is_disabled(
            &rt,
            "design for Claude Code (default) and OpenCode"
        ));
        click(&mut rt, DESIGN_SWITCH);
        assert!(rt.state.confirm.is_none());
        assert_eq!(read(&w.settings()), SETTINGS);
    }
}

#[test]
fn every_switch_and_button_on_the_page_has_a_name() {
    let w = world(Some("2.1.340"));
    let rt = runtime(state(&w, Person::present()));
    for n in nodes(&rt.accessibility_json()) {
        let role = n["role"].as_str().unwrap_or("");
        if ["button", "switch", "link"].contains(&role) {
            assert!(!n["name"].as_str().unwrap_or("").is_empty(), "{n}");
        }
    }
}

const APPLIED_LINE: &str = "Loadout web is applied in Claude Code (default); undo it with cyber loadout apply --undo first.";

fn apply_record(w: &World) {
    put(
        &w.home.join("skills-undo/claude-code-default.json"),
        &serde_json::json!({
            "v": 2,
            "at": "2026-12-13T09:30:00Z",
            "agent": "claude-code",
            "profile": "default",
            "loadout": "web",
            "hash": "a".repeat(64),
            "skills": [{"skill": "design", "before": null, "after": "off"}],
            "added_parent": false,
        })
        .to_string(),
    );
}

#[test]
fn a_profile_with_a_loadout_applied_says_so_and_refuses_the_switch() {
    let w = world(Some("2.1.340"));
    apply_record(&w);
    let mut rt = runtime(state(&w, Person::present()));
    assert!(
        has_name(&rt, APPLIED_LINE),
        "the page names the applied loadout"
    );
    let before = read(&w.settings());
    click(&mut rt, DESIGN_SWITCH);
    assert!(rt.state.confirm.is_none(), "no sheet opens");
    assert_eq!(rt.state.skill_problem.as_deref(), Some(APPLIED_LINE));
    assert_eq!(read(&w.settings()), before);
    assert!(person_log(&w.home).is_empty());
}

#[test]
fn a_profile_with_no_loadout_applied_shows_no_such_line() {
    let w = world(Some("2.1.340"));
    let rt = runtime(state(&w, Person::present()));
    assert!(name_starting(&rt, "Loadout ").is_none());
    let mut rt = rt;
    click(&mut rt, DESIGN_SWITCH);
    assert!(matches!(
        rt.state.confirm.as_ref().map(|c| &c.sheet),
        Some(Sheet::SkillSet(_))
    ));
}
