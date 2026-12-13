#![allow(clippy::disallowed_methods)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use cyber_app::loadout_edit::Person;
use cyber_app::login::{self, LoginItem, Status};
use cyber_app::prefs::{self, Appearance, Preferences};
use cyber_app::settings_edit::{CLOCK_SENTENCE, Mac, SAVED_NOT_MOVED};
use cyber_app::settings_view::Pane;
use cyber_app::shell::Section;
use cyber_app::{State, view};
use cyber_core::hooks::AgentDirs;
use rune::{Env, Runtime};
use serde_json::Value;

struct World {
    _tmp: tempfile::TempDir,
    user: PathBuf,
    home: PathBuf,
}

impl World {
    fn config(&self) -> String {
        fs::read_to_string(self.home.join("config.toml")).unwrap()
    }

    fn cyber(&self, body: &str) {
        let bin = self.user.join(".local/bin/cyber");
        fs::create_dir_all(bin.parent().unwrap()).unwrap();
        fs::write(&bin, body).unwrap();
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn installs(&self) -> String {
        fs::read_to_string(self.user.join("installs")).unwrap_or_default()
    }
}

fn world() -> World {
    let tmp = tempfile::tempdir().unwrap();
    let user = tmp.path().join("user");
    let home = tmp.path().join("home");
    fs::create_dir_all(&user).unwrap();
    fs::create_dir_all(home.join("chips")).unwrap();
    fs::write(
        home.join("config.toml"),
        "model_command = [\"claude\", \"-p\"]\ndream_at = \"03:30\"\n",
    )
    .unwrap();
    World {
        _tmp: tmp,
        user,
        home,
    }
}

fn state(w: &World, pane: Pane, person: Person) -> State {
    let mut s = State {
        section: Section::Settings,
        pane,
        home: w.home.clone(),
        dirs: AgentDirs {
            user_home: Some(w.user.clone()),
            claude_config_dir: None,
            codex_home: Some(w.user.join(".codex")),
        },
        person,
        ..State::default()
    };
    s.use_mac(Mac::fake());
    s.load_now();
    s.sync_fields();
    s
}

fn runtime(s: State, dark: bool) -> Runtime<State> {
    let mut rt = Runtime::new(
        s,
        view,
        (1100.0, 720.0),
        Env {
            system_dark: dark,
            scale: 2.0,
        },
    );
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

fn wait_for(rt: &mut Runtime<State>, what: &str, mut landed: impl FnMut(&mut State) -> bool) {
    let until = Instant::now() + Duration::from_secs(10);
    while !landed(&mut rt.state) {
        assert!(Instant::now() < until, "{what} never landed");
        std::thread::sleep(Duration::from_millis(10));
    }
    frame(rt);
}

fn type_into(rt: &mut Runtime<State>, field: &str, text: &str) {
    let edit = match field {
        "model" => &mut rt.state.fields.model.edit,
        _ => &mut rt.state.fields.dream.edit,
    };
    *edit = rune::TextEdit::new(text.to_owned());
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

fn named<'a>(tree: &'a Value, role: &str, name: &str) -> Option<&'a Value> {
    nodes(tree)
        .into_iter()
        .find(|n| n["role"] == role && n["name"] == name)
}

fn has_name(tree: &Value, name: &str) -> bool {
    nodes(tree).iter().any(|n| n["name"] == name)
}

fn checked(tree: &Value, role: &str, name: &str) -> bool {
    named(tree, role, name).is_some_and(|n| {
        n["states"]
            .as_array()
            .is_some_and(|s| s.iter().any(|v| v == "checked" || v == "selected"))
    })
}

fn present(w: &World, pane: Pane) -> Runtime<State> {
    runtime(state(w, pane, Person::present()), true)
}

#[test]
fn the_list_names_every_section_and_marks_the_one_on_show() {
    let w = world();
    let tree = present(&w, Pane::General).accessibility_json();
    for p in Pane::ALL {
        let n =
            named(&tree, "button", p.label()).unwrap_or_else(|| panic!("no {} button", p.label()));
        let selected = n["states"]
            .as_array()
            .is_some_and(|s| s.iter().any(|v| v == "selected"));
        assert_eq!(selected, p == Pane::General, "{}", p.label());
    }
    assert!(!has_name(&tree, "Memory sources"), "sources are hidden");
    assert!(!has_name(&tree, "Backup"));
}

#[test]
fn pressing_a_section_shows_it() {
    let w = world();
    let mut rt = present(&w, Pane::General);
    click(&mut rt, "settings/section/learning");
    assert_eq!(rt.state.pane, Pane::Learning);
    assert!(named(&rt.accessibility_json(), "group", "Learning").is_some());
}

#[test]
fn every_control_in_every_pane_has_a_name() {
    let w = world();
    for pane in Pane::ALL {
        for dark in [true, false] {
            let tree = runtime(state(&w, pane, Person::present()), dark).accessibility_json();
            for n in nodes(&tree) {
                let role = n["role"].as_str().unwrap_or("");
                if ["button", "switch", "link", "text-input"].contains(&role) {
                    assert!(
                        !n["name"].as_str().unwrap_or("").is_empty(),
                        "a {role} has no name in {pane:?}: {n}"
                    );
                }
            }
        }
    }
}

#[test]
fn appearance_is_three_choices_applied_at_once_and_kept() {
    let w = world();
    let memory = Arc::new(prefs::Memory::default());
    let mut s = state(&w, Pane::General, Person::present());
    s.use_mac(Mac {
        prefs: memory.clone(),
        login: Arc::new(login::Memory::new(Status::Off)),
    });
    let mut rt = runtime(s, false);
    let tree = rt.accessibility_json();
    for a in Appearance::ALL {
        assert!(named(&tree, "button", a.label()).is_some(), "{}", a.label());
    }
    assert!(checked(&tree, "button", "System"));
    click(&mut rt, "settings/appearance/choice/dark");
    assert_eq!(rt.state.appearance, Appearance::Dark);
    assert_eq!(memory.appearance(), Appearance::Dark, "kept");
    assert!(checked(&rt.accessibility_json(), "button", "Dark"));
    click(&mut rt, "settings/appearance/choice/system");
    assert_eq!(memory.appearance(), Appearance::System);
}

#[test]
fn appearance_words_parse_and_choose_the_dark_theme() {
    assert!(Appearance::Dark.dark(false));
    assert!(!Appearance::Light.dark(true));
    assert!(Appearance::System.dark(true) && !Appearance::System.dark(false));
    for a in Appearance::ALL {
        assert_eq!(Appearance::parse(a.word()), a);
    }
    assert_eq!(Appearance::parse("neon"), Appearance::System);
}

fn with_login(w: &World, item: Arc<login::Memory>) -> Runtime<State> {
    let mut s = state(w, Pane::General, Person::present());
    s.use_mac(Mac {
        prefs: Arc::new(prefs::Memory::default()),
        login: item,
    });
    runtime(s, true)
}

const LOGIN: &str = "Open at login";

#[test]
fn open_at_login_reads_the_service_and_the_knob_moves_at_once_and_runs_until_the_write_lands() {
    let w = world();
    let item = Arc::new(login::Memory::new(Status::Off).slow(Duration::from_millis(150)));
    let mut rt = with_login(&w, item.clone());
    assert!(!checked(&rt.accessibility_json(), "switch", LOGIN));
    click(&mut rt, "settings/login/switch");
    assert!(
        checked(&rt.accessibility_json(), "switch", LOGIN),
        "at once"
    );
    assert!(rt.state.login.sw.running(), "shows running until it lands");
    wait_for(&mut rt, "the login write", |s| s.land_login());
    assert!(!rt.state.login.sw.running());
    assert!(checked(&rt.accessibility_json(), "switch", LOGIN));
    assert_eq!(item.status(), Status::On);
}

#[test]
fn a_refused_login_write_puts_the_knob_back_says_why_and_try_again_works() {
    let w = world();
    let item = Arc::new(login::Memory::new(Status::Off).refusing("Not allowed"));
    let mut rt = with_login(&w, item.clone());
    click(&mut rt, "settings/login/switch");
    wait_for(&mut rt, "the failed write", |s| s.land_login());
    let tree = rt.accessibility_json();
    assert!(!checked(&tree, "switch", LOGIN), "the knob went back");
    let said = named(
        &tree,
        "alert",
        "Couldn't change Open at login: Not allowed.",
    );
    assert!(
        said.is_some(),
        "one sentence: {:?}",
        rt.find("settings/login/error")
    );
    assert!(named(&tree, "button", "Try again").is_some());
    item.allow();
    click(&mut rt, "settings/login/retry");
    wait_for(&mut rt, "the retry", |s| s.land_login());
    let tree = rt.accessibility_json();
    assert!(checked(&tree, "switch", LOGIN));
    assert!(
        named(
            &tree,
            "alert",
            "Couldn't change Open at login: Not allowed."
        )
        .is_none()
    );
}

#[test]
fn login_needing_approval_says_where_to_give_it() {
    let w = world();
    let rt = with_login(&w, Arc::new(login::Memory::new(Status::NeedsApproval)));
    assert!(has_name(
        &rt.accessibility_json(),
        "Approve Cyber in System Settings, under Login Items."
    ));
}

#[test]
fn under_an_agent_the_login_switch_is_off_limits_and_writes_nothing() {
    let w = world();
    let item = Arc::new(login::Memory::new(Status::Off));
    let mut s = state(
        &w,
        Pane::General,
        Person {
            agent: Some(("CLAUDECODE", "Claude Code")),
            headless: false,
        },
    );
    s.use_mac(Mac {
        prefs: Arc::new(prefs::Memory::default()),
        login: item.clone(),
    });
    let mut rt = runtime(s, true);
    click(&mut rt, "settings/login/switch");
    assert!(!rt.state.login.sw.running());
    assert_eq!(item.status(), Status::Off);
}

#[test]
fn agents_are_one_table_and_setup_is_offered_while_a_hook_is_missing() {
    let w = world();
    fs::create_dir_all(w.user.join(".claude")).unwrap();
    fs::create_dir_all(w.user.join(".codex")).unwrap();
    let rt = present(&w, Pane::Agents);
    let tree = rt.accessibility_json();
    for column in ["Agent", "Profiles", "Hook", "Last session"] {
        assert!(has_name(&tree, column), "no column {column}");
    }
    assert!(has_name(&tree, "Claude Code") && has_name(&tree, "Codex"));
    assert!(has_name(&tree, "No hook"));
    assert!(rt.find("settings/agents/table").is_some());
    assert!(named(&tree, "button", "Install").is_some());
    assert!(rt.find("settings/agent/0/fix").is_some() || rt.find("settings/agent/1/fix").is_some());
}

#[test]
fn only_a_missing_or_failing_hook_gets_a_mark_and_a_fine_one_gets_none() {
    use cyber_app::data::Tone;
    use cyber_app::settings::{AgentRow, summarize};
    let row = |agent: &str, profile: Option<&str>, tone| AgentRow {
        agent: agent.into(),
        profile: profile.map(Into::into),
        name: agent.into(),
        folder: None,
        state: String::new(),
        tone,
        last_at: None,
        fix: None,
        include: Vec::new(),
    };
    let rows = [
        row("Claude Code", None, Tone::Ok),
        row("Codex", None, Tone::Warn),
        row("OpenCode", None, Tone::Bad),
        row("Gemini", Some("work"), Tone::Ok),
        row("Gemini", Some("home"), Tone::Warn),
    ];
    let summary = summarize(&rows);
    let marks: Vec<_> = summary
        .iter()
        .map(|a| (a.name.as_str(), a.mark()))
        .collect();
    assert_eq!(
        marks,
        [
            ("Claude Code", None),
            ("Codex", Some(Tone::Warn)),
            ("OpenCode", Some(Tone::Bad)),
            ("Gemini", Some(Tone::Warn)),
        ]
    );
    assert_eq!(summary[3].profiles_words(), "2 profiles");
    assert_eq!(summary[0].last_words(), "None yet");
}

#[test]
fn a_home_with_no_agents_keeps_the_frame_and_says_what_will_fill_it() {
    let w = world();
    let rt = present(&w, Pane::Agents);
    let tree = rt.accessibility_json();
    assert!(named(&tree, "group", "Agents").is_some(), "the frame stays");
    assert!(has_name(
        &tree,
        "Agents appear here. Cyber adds its hook to each agent it finds."
    ));
    assert!(!has_name(&tree, "Agent"), "no table over nothing");
}

#[test]
fn the_model_field_saves_on_return_and_a_refused_value_is_a_field_error() {
    let w = world();
    let mut rt = present(&w, Pane::Learning);
    assert!(rt.find("settings/model/input").is_some());
    assert_eq!(rt.state.fields.model.edit.text, "claude -p");
    assert!(
        !has_name(&rt.accessibility_json(), "Automatic keeping"),
        "auto-keep is hidden"
    );
    type_into(&mut rt, "model", "codex exec");
    assert!(rt.state.commit_model());
    assert!(w.config().contains("\"codex\""), "{}", w.config());
    assert!(w.config().contains("\"exec\""), "{}", w.config());
    assert!(rt.state.fields.model.error.is_none());
    type_into(&mut rt, "model", "   ");
    assert!(!rt.state.commit_model());
    frame(&mut rt);
    assert!(rt.find("settings/model/error").is_some());
    assert!(
        w.config().contains("\"codex\""),
        "a refused value writes nothing"
    );
}

#[test]
fn leaving_the_model_field_unchanged_writes_nothing() {
    let w = world();
    let before = w.config();
    let mut rt = present(&w, Pane::Learning);
    assert!(!rt.state.commit_model());
    assert_eq!(w.config(), before);
}

#[test]
fn a_person_is_needed_to_change_the_model() {
    let w = world();
    let before = w.config();
    let s = state(&w, Pane::Learning, Person::present());
    let mut rt = runtime(
        State {
            person: Person {
                agent: None,
                headless: true,
            },
            ..s
        },
        true,
    );
    type_into(&mut rt, "model", "other -p");
    assert!(!rt.state.commit_model());
    assert_eq!(w.config(), before);
    assert!(rt.state.fields.model.error.is_some());
}

#[test]
fn only_a_24_hour_time_is_accepted() {
    use cyber_app::settings_edit::clock_valid;
    for ok in ["00:00", "02:00", "23:59"] {
        assert!(clock_valid(ok), "{ok}");
    }
    for bad in [
        "", "2:00", "24:00", "12:60", "12-00", "1200", "ab:cd", "02:0", "02:000", "+2:00",
    ] {
        assert!(!clock_valid(bad), "{bad}");
    }
}

#[test]
fn a_bad_time_is_a_field_error_and_writes_nothing() {
    let w = world();
    let before = w.config();
    w.cyber("#!/bin/sh\necho x >> \"$(dirname \"$0\")/../../installs\"\n");
    let mut rt = present(&w, Pane::Schedule);
    type_into(&mut rt, "dream", "25:00");
    assert!(!rt.state.commit_dream());
    frame(&mut rt);
    assert_eq!(rt.state.fields.dream.error.as_deref(), Some(CLOCK_SENTENCE));
    assert!(has_name(&rt.accessibility_json(), CLOCK_SENTENCE));
    assert_eq!(w.config(), before);
    assert_eq!(w.installs(), "", "no reinstall for a refused time");
}

#[test]
fn a_good_time_is_written_and_then_the_schedule_is_reinstalled() {
    let w = world();
    w.cyber("#!/bin/sh\necho \"$@\" >> \"$(dirname \"$0\")/../../installs\"\n");
    let mut rt = present(&w, Pane::Schedule);
    type_into(&mut rt, "dream", "02:00");
    assert!(rt.state.commit_dream());
    assert!(
        w.config().contains("dream_at = \"02:00\""),
        "{}",
        w.config()
    );
    wait_for(&mut rt, "the reinstall", |s| s.land_runs());
    assert_eq!(w.installs().trim(), "schedule install");
    assert!(rt.state.schedule.failed.is_none());
    assert!(!has_name(&rt.accessibility_json(), SAVED_NOT_MOVED));
}

#[test]
fn a_failed_reinstall_says_the_time_is_saved_and_try_again_runs_it_again() {
    let w = world();
    w.cyber("#!/bin/sh\necho nope >&2\nexit 3\n");
    let mut rt = present(&w, Pane::Schedule);
    type_into(&mut rt, "dream", "02:00");
    assert!(rt.state.commit_dream());
    wait_for(&mut rt, "the failed reinstall", |s| s.land_runs());
    assert!(w.config().contains("02:00"), "the time is saved");
    let tree = rt.accessibility_json();
    assert!(has_name(&tree, SAVED_NOT_MOVED));
    assert!(named(&tree, "button", "Try again").is_some());
    w.cyber("#!/bin/sh\necho \"$@\" >> \"$(dirname \"$0\")/../../installs\"\n");
    click(&mut rt, "settings/dream/retry");
    wait_for(&mut rt, "the retry", |s| s.land_runs());
    assert_eq!(w.installs().trim(), "schedule install");
    assert!(!has_name(&rt.accessibility_json(), SAVED_NOT_MOVED));
}

#[test]
fn the_same_time_again_does_not_reinstall() {
    let w = world();
    w.cyber("#!/bin/sh\necho x >> \"$(dirname \"$0\")/../../installs\"\n");
    let mut rt = present(&w, Pane::Schedule);
    assert!(!rt.state.commit_dream());
    assert_eq!(w.installs(), "");
}

#[test]
fn advanced_is_a_grid_of_values_and_run_checks_opens_the_checks_sheet() {
    let w = world();
    let mut rt = present(&w, Pane::Advanced);
    let tree = rt.accessibility_json();
    for label in ["Location", "Size", "Free space", "Settings file", "Checks"] {
        assert!(has_name(&tree, label), "no row {label}");
    }
    assert!(named(&tree, "button", "Run checks").is_some());
    click(&mut rt, "settings/checks");
    assert!(
        matches!(
            rt.state.acts.sheet,
            Some(cyber_app::actions::Sheet::Checks { .. })
        ),
        "the Checks sheet is open"
    );
}
