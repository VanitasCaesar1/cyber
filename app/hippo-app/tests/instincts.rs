//! Settings › Instincts, chips and skills, headless over a scratch user folder and home: the
//! page's rows, the commands it copies, the switch and the version check that offers it, and
//! that no write happens without the confirmation sheet's confirm button.

// A test builds a scratch user folder and home, and reads back what the app wrote, which writes.
#![allow(clippy::disallowed_methods)]

use std::fs;
use std::path::{Path, PathBuf};

use hippo_app::instincts::{self, Control};
use hippo_app::loadout_edit::{Person, Sheet};
use hippo_app::settings_view::Pane;
use hippo_app::shell::Section;
use hippo_app::skill_edit;
use hippo_app::{State, view};
use hippo_core::hooks::AgentDirs;
use hippo_core::skills::{Lookup, SkillValue};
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
    /// Looks only under the scratch user folder: no fixed path, no login shell.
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

/// A user folder with Claude Code's default profile (skills of each kind, a plugin's skill, a
/// settings file with an `env` block that must never be shown), Codex's skill and base, and a
/// fake `claude` saying `version` when there is one; a hippo home with two chips, the holdout on
/// and three defaults.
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
    let data = hippo_app::data::load(
        &w.home,
        &dirs,
        time::macros::datetime!(2026-12-10 12:00 UTC),
    );
    let mut s = State {
        section: Section::Settings,
        pane: Pane::Instincts,
        data: Some(data),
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
    rt.on_key = hippo_app::spec().on_key;
    rt.frame(0.0);
    rt
}

fn frame(rt: &mut Runtime<State>) {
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

// ----------------------------------------------------------------------- the rows

#[test]
fn the_page_has_every_part_and_is_listed_among_the_sections() {
    let w = world(Some("2.1.340"));
    let rt = runtime(state(&w, Person::present()));
    assert!(has_name(&rt, "Instincts, chips and skills"), "the title");
    assert!(
        has_name(&rt, "Instincts, chips and skills"),
        "the section's button and the tile's heading"
    );
    for part in ["Instincts", "Chips, 2", "Default chips, 3", "Skills, 8"] {
        assert!(has_name(&rt, part), "no part {part}");
    }
    // The base of each agent, with its size.
    assert!(has_name(
        &rt,
        "Base, Claude Code (default): ~/.claude/CLAUDE.md, 17 B"
    ));
    assert!(has_name(&rt, "Base, Codex: ~/.codex/AGENTS.md, 8 B"));
    // The holdout, as the config has it, and the command that turns it the other way.
    assert!(name_starting(&rt, "Holdout on: ").is_some());
    assert!(has_name(
        &rt,
        "Copy off command: cyber config set scorecard_holdout off --yes"
    ));
    // Each chip, against the cap, with the way to its editor.
    assert!(has_name(&rt, "craft: 30 / 9 000 B, Fits"));
    assert!(has_name(&rt, "Open craft in Loadout"));
    // Each default: its chip, and the commands that change it.
    assert!(name_starting(&rt, "Default, Profile default: craft").is_some());
    assert!(name_starting(&rt, "Default, ~/code/site: ops").is_some());
    let missing = name_starting(&rt, "Default, Profile work: crafts").unwrap();
    assert!(
        missing.contains("No chip named crafts. Chips: craft, ops (cyber chip list)."),
        "a default naming no chip says chips.md's words: {missing}"
    );
    assert!(has_name(
        &rt,
        "Copy remove command: cyber config remove chip_defaults profile:default=craft --yes"
    ));
    assert!(has_name(
        &rt,
        "Copy command: cyber config add chip_defaults profile:<profile>=<chip> --yes"
    ));
    assert!(has_name(&rt, "Read about defaults"));
    // The launcher's variable and the holdout warning.
    assert!(
        name_starting(&rt, "A launcher can set one default").is_some()
            || rt.find("instincts/defaults/launcher").is_some()
    );
    assert!(has_name(
        &rt,
        "The holdout is on: changing a default alters the Scorecard's window."
    ));
}

#[test]
fn with_the_holdout_off_the_warning_goes_and_the_command_turns_it_on() {
    let w = world(Some("2.1.340"));
    put(
        &w.home.join("config.toml"),
        "chip_defaults = [\"profile:default=craft\"]\n",
    );
    let rt = runtime(state(&w, Person::present()));
    assert!(name_starting(&rt, "Holdout off: ").is_some());
    assert!(has_name(
        &rt,
        "Copy on command: cyber config set scorecard_holdout on --yes"
    ));
    assert!(!has_name(
        &rt,
        "The holdout is on: changing a default alters the Scorecard's window."
    ));
}

#[test]
fn each_skill_shows_its_source_who_sees_it_and_the_four_values() {
    let w = world(Some("2.1.340"));
    let rt = runtime(state(&w, Person::present()));
    let rows = &rt.state.data.as_ref().unwrap().settings.instincts.skills;
    let control = |name: &str| {
        rows.iter()
            .find(|r| r.name == name)
            .unwrap()
            .control
            .clone()
    };
    assert_eq!(control("design"), Control::Switch { on: true });
    assert_eq!(control("review"), Control::Switch { on: false });
    assert!(matches!(control("wiki"), Control::Words { ref words, .. } if words == "Name only"));
    assert!(matches!(control("legacy"), Control::Words { ref words, .. } if words == "You only"));
    assert!(matches!(control("odd"), Control::Words { ref words, .. } if words == "Unknown value"));
    assert!(
        matches!(control("tidy-up"), Control::Words { ref words, .. } if words == "Named differently")
    );
    assert!(
        matches!(control("audit"), Control::Plugin { ref command } if command == "claude plugin disable review-kit@market")
    );
    assert!(matches!(control("release"), Control::ReadOnly { .. }));
    // OpenCode reads ~/.claude/skills and ~/.agents/skills, and the switch doesn't reach it.
    assert!(
        name_starting(
            &rt,
            "design: On. Your skills folder \u{b7} Claude Code (default) and OpenCode"
        )
        .is_some()
    );
    assert!(name_starting(&rt, "release: Read only.").is_some());
    // A switch only where the key can be written; the others say why in words.
    for (words, count) in [("Name only", 1), ("You only", 1), ("Unknown value", 1)] {
        assert_eq!(
            nodes(&rt.accessibility_json())
                .iter()
                .filter(|n| n["name"].as_str().is_some_and(|s| s.contains(words)))
                .count()
                .min(count),
            count,
            "{words}"
        );
    }
    assert_eq!(role_count(&rt, "switch"), 2, "design and review only");
    assert!(has_name(
        &rt,
        "Copy command: claude plugin disable review-kit@market"
    ));
    // Disabled switches never show: the page shows no switch for the other values.
    assert!(!has_name(
        &rt,
        "wiki for Claude Code (default) and OpenCode"
    ));
}

#[test]
fn the_page_names_the_binary_it_checked() {
    let w = world(Some("2.1.340"));
    let rt = runtime(state(&w, Person::present()));
    assert!(
        has_name(
            &rt,
            &format!(
                "Claude Code 2.1.340 at {}/.local/bin/claude",
                w.user.display()
            )
        ) || name_starting(&rt, "Claude Code 2.1.340 at ").is_some()
    );
}

// ------------------------------------------------------------- the version check

#[test]
fn without_a_claude_that_says_2_1_129_or_later_the_skills_are_read_only() {
    for version in [None, Some("2.1.128"), Some("garbage")] {
        let w = world(version);
        let mut rt = runtime(state(&w, Person::present()));
        assert_eq!(
            role_count(&rt, "switch"),
            0,
            "no switch for {version:?}: the check fails safe"
        );
        let said = name_starting(&rt, "Cyber found no Claude Code")
            .or_else(|| name_starting(&rt, "Claude Code 2.1.128"))
            .or_else(|| name_starting(&rt, "/"))
            .unwrap_or_default();
        assert!(
            nodes(&rt.accessibility_json()).iter().any(|n| n["name"]
                .as_str()
                .is_some_and(|s| s.ends_with("Use /skills in Claude Code."))),
            "{version:?}: {said}"
        );
        assert!(has_name(&rt, "Copy /skills: /skills"), "{version:?}");
        // The state is still shown, in words, with nothing to press that writes.
        assert!(name_starting(&rt, "design: On.").is_some());
        click(&mut rt, "instincts/skills/check/copy");
        assert!(rt.state.confirm.is_none());
        assert_eq!(
            read(&w.settings()),
            SETTINGS,
            "{version:?}: nothing written"
        );
        // And the state refuses on its own if a press somehow came.
        rt.state.open_skill_sheet("default", "design", true);
        assert!(rt.state.confirm.is_none(), "{version:?}: no sheet either");
    }
}

#[test]
fn the_check_runs_in_the_background_only_while_the_page_is_open() {
    let w = world(Some("2.1.340"));
    let mut s = state(&w, Person::present());
    s.claude = None;
    s.pane = Pane::General;
    s.check_claude();
    assert!(
        s.claude.is_none() && !s.check_loader.is_pending(),
        "page closed"
    );
    s.pane = Pane::Instincts;
    s.check_claude();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while s.claude.is_none() {
        assert!(std::time::Instant::now() < until, "the check never landed");
        std::thread::sleep(std::time::Duration::from_millis(20));
        s.check_claude();
    }
    assert!(s.switch_offered());
}

// -------------------------------------------------------------- the switch's sheet

#[test]
fn pressing_the_switch_opens_a_sheet_and_only_its_confirm_button_writes() {
    let w = world(Some("2.1.340"));
    let mut rt = runtime(state(&w, Person::present()));
    assert!(has_state(
        &rt,
        "design for Claude Code (default) and OpenCode",
        "checked"
    ));
    click(&mut rt, DESIGN_SWITCH);
    assert!(
        matches!(
            rt.state.confirm.as_ref().map(|c| &c.sheet),
            Some(Sheet::SkillSet(_))
        ),
        "the switch opens its sheet"
    );
    assert_eq!(
        read(&w.settings()),
        SETTINGS,
        "opening the sheet writes nothing"
    );
    // The sheet names the one key and the file, never the rest of the file.
    let lead = name_starting(&rt, "Turn off design for Claude Code (default) sets").unwrap();
    assert!(
        lead.contains("sets skillOverrides.design to \"off\""),
        "{lead}"
    );
    assert!(lead.contains(".claude/settings.json"), "{lead}");
    let shown = format!("{:?}", rt.accessibility_json());
    assert!(
        !shown.contains("secret-not-shown"),
        "the env block is never shown"
    );
    assert!(
        has_name(
            &rt,
            "New Claude Code sessions in default use this. A running session may not; restart it to be sure."
        ),
        "the sheet says only what is documented about sessions"
    );
    assert!(has_name(&rt, "Turn skill off") && has_name(&rt, "Not now"));
    // Return presses Not now, never the button that writes.
    rt.key(KeyEvent {
        key: Key::Enter,
        mods: Mods::default(),
    });
    frame(&mut rt);
    assert!(rt.state.confirm.is_none(), "Return pressed Not now");
    assert_eq!(read(&w.settings()), SETTINGS);
    // Open again, and confirm with a click.
    click(&mut rt, DESIGN_SWITCH);
    click(&mut rt, "chip-sheet/confirm");
    assert!(rt.state.confirm.is_none());
    let tree: Value = serde_json::from_str(&read(&w.settings())).unwrap();
    assert_eq!(tree["skillOverrides"]["design"], "off");
    assert_eq!(tree["env"]["TOKEN"], "secret-not-shown", "the rest is kept");
    assert_eq!(tree["skillOverrides"]["review"], "off");
    // The page now reads what landed, and a toast offers Undo with the sessions line.
    assert!(
        has_name(&rt, "Turned off design"),
        "{:?}",
        name_starting(&rt, "Turned")
    );
    assert!(has_name(&rt, "Undo"), "the toast offers Undo");
    assert!(
        has_name(&rt, "Undo the last switch of design"),
        "and so does the row"
    );
    let rows = &rt.state.data.as_ref().unwrap().settings.instincts.skills;
    assert_eq!(
        rows.iter().find(|r| r.name == "design").unwrap().control,
        Control::Switch { on: false }
    );
    // The write log says the app made it.
    let log = person_log(&w.home);
    assert_eq!(log.len(), 1, "{log:?}");
    assert_eq!(log[0]["action"], "skill-set");
    assert_eq!(log[0]["via"], "app");
}

#[test]
fn undo_puts_the_key_back_through_its_own_sheet() {
    let w = world(Some("2.1.340"));
    let mut rt = runtime(state(&w, Person::present()));
    click(&mut rt, DESIGN_SWITCH);
    click(&mut rt, "chip-sheet/confirm");
    let after_set = read(&w.settings());
    click(&mut rt, "instincts/skill/claude/default/design/undo");
    assert!(matches!(
        rt.state.confirm.as_ref().map(|c| &c.sheet),
        Some(Sheet::SkillUndo(_))
    ));
    assert_eq!(
        read(&w.settings()),
        after_set,
        "opening the undo sheet writes nothing"
    );
    let q = name_starting(&rt, "Put back skillOverrides.design").unwrap();
    assert!(q.contains("\"off\" -> absent"), "{q}");
    click(&mut rt, "chip-sheet/confirm");
    assert!(rt.state.confirm.is_none());
    let tree: Value = serde_json::from_str(&read(&w.settings())).unwrap();
    assert!(tree["skillOverrides"].get("design").is_none());
    assert!(has_name(&rt, "Undone"));
    assert!(
        !has_name(&rt, "Undo the last switch of design"),
        "the record is spent, so the row offers no Undo"
    );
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
    // The person adds a rule with /permissions while the sheet waits.
    let changed = SETTINGS.replace(
        "\"env\"",
        "\"permissions\": {\"deny\": [\"Bash(rm:*)\"]},\n  \"env\"",
    );
    put(&w.settings(), &changed);
    click(&mut rt, "chip-sheet/confirm");
    assert!(rt.state.confirm.is_some(), "the sheet stays, saying why");
    let problem = name_starting(&rt, "chip-sheet/problem")
        .or_else(|| rt.state.confirm.as_ref().and_then(|c| c.problem.clone()));
    assert!(
        problem
            .as_deref()
            .is_some_and(|p| p.contains("changed since it was read")),
        "{problem:?}"
    );
    assert_eq!(read(&w.settings()), changed, "never overwritten");
    assert!(person_log(&w.home).is_empty());
}

#[test]
fn under_an_agent_marker_or_headless_the_switch_cannot_be_pressed_and_the_confirm_path_refuses() {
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
        assert!(
            is_disabled(&rt, "design for Claude Code (default) and OpenCode"),
            "{person:?}"
        );
        click(&mut rt, DESIGN_SWITCH);
        assert!(rt.state.confirm.is_none(), "no sheet opens: {person:?}");
        rt.state.open_skill_sheet("default", "design", true);
        assert!(rt.state.confirm.is_none(), "not even from code: {person:?}");
        // The proof itself is refused, if a sheet were somehow open.
        let plan = hippo_core::skills::plan_set(
            &rt.state.skill_ctx(),
            &hippo_core::skills::Target::claude_code("default"),
            "design",
            SkillValue::Off,
        )
        .unwrap();
        let refused = skill_edit::confirm_set(&rt.state.skill_ctx(), &plan, &person).unwrap_err();
        assert!(
            matches!(refused, skill_edit::Failure::Refused(_)),
            "{refused:?}"
        );
        assert_eq!(read(&w.settings()), SETTINGS, "{person:?}");
        assert!(person_log(&w.home).is_empty());
    }
}

// ------------------------------------------------------------------ the empty states

#[test]
fn a_home_with_no_chips_folder_says_how_to_turn_chips_on_and_hides_the_chips_part() {
    let w = world(Some("2.1.340"));
    fs::remove_dir_all(w.home.join("chips")).unwrap();
    let rt = runtime(state(&w, Person::present()));
    assert!(rt.find("instincts/chips-off").is_some());
    assert!(
        name_starting(&rt, "Chips are off. Create ")
            .is_some_and(|n| n.contains("to turn chips on"))
    );
    assert!(
        name_starting(&rt, "Copy command: Create the chips folder").is_some(),
        "the folder is the person's to make"
    );
    assert!(has_name(&rt, "Read how chips work"));
    assert!(rt.find("instincts/chips/off").is_some(), "no Chips part");
}

#[test]
fn a_chips_folder_with_no_chips_keeps_the_frame_and_offers_the_loadout() {
    let w = world(Some("2.1.340"));
    fs::remove_file(w.home.join("chips/craft.md")).unwrap();
    fs::remove_file(w.home.join("chips/ops.md")).unwrap();
    put(&w.home.join("config.toml"), "");
    let mut rt = runtime(state(&w, Person::present()));
    assert!(rt.find("instincts/chips/empty").is_some());
    assert!(has_name(&rt, "Chips, 0"), "the frame stays");
    assert!(has_name(&rt, "Open in Loadout"));
    assert!(rt.find("instincts/defaults/none").is_some(), "no defaults");
    click(&mut rt, "instincts/chips/empty/open");
    assert_eq!(rt.state.section, Section::Loadout);
}

#[test]
fn no_skills_keeps_the_frame_and_says_what_will_fill_it() {
    let w = world(Some("2.1.340"));
    for folder in [w.user.join(".claude/skills"), w.user.join(".agents/skills")] {
        fs::remove_dir_all(folder).unwrap();
    }
    fs::remove_dir_all(w.user.join(".claude/plugins")).unwrap();
    let rt = runtime(state(&w, Person::present()));
    assert!(rt.find("instincts/skills/empty").is_some());
    assert!(has_name(&rt, "Skills, 0"));
    assert_eq!(role_count(&rt, "switch"), 0);
}

#[test]
fn an_empty_home_shows_loading_free_rows_not_numbers() {
    // A home with nothing: no agent folders, no chips folder. The page still draws.
    let tmp = tempfile::tempdir().unwrap();
    let w = World {
        user: tmp.path().join("user"),
        home: tmp.path().join("home"),
        _tmp: tmp,
    };
    fs::create_dir_all(&w.user).unwrap();
    let rt = runtime(state(&w, Person::present()));
    assert!(rt.find("instincts/base/none").is_some());
    assert!(rt.find("instincts/chips-off").is_some());
    assert!(rt.find("instincts/skills/empty").is_some());
}

// ----------------------------------------------------------------- the CLI's commands

fn cli(file: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/hippo/src/cmd")
        .join(file);
    read(&path)
}

/// What follows the program name. The CLI's subcommands are the same under `cyber` and `hippo`
/// (`cyber` is a link to `hippo`), so either name is stripped.
fn after_program(command: &str) -> &str {
    command
        .strip_prefix("cyber ")
        .or_else(|| command.strip_prefix("hippo "))
        .unwrap_or_else(|| panic!("a command starts with cyber or hippo: {command}"))
}

#[test]
fn every_command_the_page_copies_exists_in_the_cli() {
    let settings = cli("settings.rs");
    for variant in ["Set {", "Add {", "Remove {"] {
        assert!(
            settings.contains(variant),
            "the CLI has no config {variant}"
        );
    }
    // The two keys are the person's own keys, which the CLI takes with --yes.
    for key in ["chip_defaults", "scorecard_holdout"] {
        assert!(hippo_core::settings::PERSON_KEYS.contains(&key), "{key}");
        assert!(hippo_core::settings::keys().any(|k| k == key), "{key}");
    }
    assert!(settings.contains("yes"), "the CLI's config takes --yes");
    for command in [
        instincts::holdout_command(true),
        instincts::holdout_command(false),
        instincts::remove_default_command("profile:default=craft"),
        instincts::ADD_DEFAULT_COMMAND.to_owned(),
    ] {
        assert!(after_program(&command).starts_with("config "), "{command}");
        assert!(command.ends_with(" --yes"), "{command}");
        let verb = after_program(&command).split_whitespace().nth(1).unwrap();
        assert!(["set", "add", "remove"].contains(&verb), "{command}");
    }
    // The switch's own commands, which its toast says it is the same as.
    let skills = cli("skills.rs");
    assert!(skills.contains("Set {") && skills.contains("Undo {"));
    for command in [
        skill_edit::set_command("design", SkillValue::Off, "default"),
        skill_edit::undo_command("default"),
    ] {
        assert!(after_program(&command).starts_with("skills "), "{command}");
        assert!(
            command.contains("--agent claude-code --profile default"),
            "{command}"
        );
    }
}

// ----------------------------------------------------------------------- the write path

#[test]
fn the_app_writes_a_skill_only_through_the_two_skill_functions() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut writers = Vec::new();
    for entry in fs::read_dir(&src).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "rs") {
            let text = read(&path);
            for call in ["skills::set(", "skills::undo("] {
                for _ in 0..text.matches(call).count() {
                    writers.push((
                        path.file_name().unwrap().to_string_lossy().into_owned(),
                        call,
                    ));
                }
            }
        }
    }
    writers.sort();
    assert_eq!(
        writers,
        [
            ("skill_edit.rs".to_owned(), "skills::set("),
            ("skill_edit.rs".to_owned(), "skills::undo(")
        ]
    );
}

#[test]
fn every_switch_and_button_on_the_page_has_a_name() {
    for dark in [true, false] {
        let w = world(Some("2.1.340"));
        let mut rt = Runtime::new(
            state(&w, Person::present()),
            view,
            (1100.0, 2400.0),
            Env {
                system_dark: dark,
                scale: 2.0,
            },
        );
        rt.frame(0.0);
        for n in nodes(&rt.accessibility_json()) {
            let role = n["role"].as_str().unwrap_or("");
            if ["button", "switch", "link"].contains(&role) {
                assert!(!n["name"].as_str().unwrap_or("").is_empty(), "{role}: {n}");
            }
        }
    }
}
