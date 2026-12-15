#![allow(clippy::disallowed_methods)]

use std::path::{Path, PathBuf};
use std::process::Command;

use cyber_app::activity::{self, Activity, Filter, Who};
use cyber_app::loadout_edit::Person;
use cyber_app::shell::Section;
use cyber_app::{State, data, scenes, view};
use cyber_core::changes;
use cyber_core::hooks::AgentDirs;
use cyber_core::lessons::{self, Lesson, Status};
use rune::{Env, Key, KeyEvent, Mods, Runtime};
use serde_json::{Value, json};
use time::format_description::well_known::Rfc3339;
use time::macros::format_description;
use time::{Date, Duration, OffsetDateTime};

const BIN_VAR: &str = "CYBER_E2E_BIN";

fn stamp(t: OffsetDateTime) -> String {
    t.format(&Rfc3339).unwrap()
}

fn lesson(n: u32, status: &str, at: OffsetDateTime, extra: Value) -> Lesson {
    let when = stamp(at);
    let mut record = json!({
        "id": format!("01JACT00000000000000000{n:03}"),
        "kind": "correction",
        "key": format!("k{n}"),
        "title": format!("Rule {n}"),
        "rule": format!("Do thing {n}."),
        "evidence": [],
        "seen": {"sessions": 2, "profiles": [], "first": when, "last": when},
        "status": status,
        "created": when,
        "updated": when,
    });
    for (key, value) in extra.as_object().cloned().unwrap_or_default() {
        record[key] = value;
    }
    serde_json::from_value(record).expect("a lesson record")
}

fn kept_by(by: &str, at: OffsetDateTime) -> Value {
    json!({"receipt": "01JACT00000000000000000999", "at": stamp(at), "edited": false, "by": by})
}

fn seed(home: &Path, now: OffsetDateTime) {
    let hour = Duration::hours(1);
    let day = Duration::days(1);
    let all = [
        lesson(
            1,
            "kept",
            now - hour,
            json!({"kept": kept_by("person", now - hour)}),
        ),
        lesson(
            2,
            "kept",
            now - 2 * hour,
            json!({"origin": "remember", "kept": kept_by("agent", now - 2 * hour)}),
        ),
        lesson(
            3,
            "kept",
            now - 30 * hour,
            json!({"kept": kept_by("auto", now - 30 * hour)}),
        ),
        lesson(
            4,
            "dismissed",
            now - 2 * day,
            json!({"kept": kept_by("person", now - 3 * day)}),
        ),
        lesson(5, "dismissed", now - 3 * day, json!({})),
        lesson(
            6,
            "retired",
            now - 4 * day,
            json!({"retired_reason": "its source file was retired"}),
        ),
        lesson(
            7,
            "rejected",
            now - 5 * day,
            json!({"why": "names a command the repository doesn't have"}),
        ),
        lesson(
            8,
            "dismissed",
            now - 3 * day,
            json!({"superseded_by": "01JACT00000000000000000001"}),
        ),
        lesson(
            9,
            "pending",
            now - 5 * hour,
            json!({"origin": "remember", "wait_reason": "names a host: deploy.example.com"}),
        ),
        lesson(10, "pending", now - 9 * hour, json!({})),
        lesson(11, "declined", now - 9 * hour, json!({})),
        lesson(
            12,
            "kept",
            now - 20 * day,
            json!({"kept": kept_by("person", now - 20 * day)}),
        ),
    ];
    for l in all {
        l.save(home).unwrap();
    }
}

fn scratch() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("config.toml"), "transcript_roots = []\n").unwrap();
    (tmp, home)
}

fn nodes(tree: &Value) -> Vec<&Value> {
    let mut out = vec![tree];
    for child in tree["children"].as_array().into_iter().flatten() {
        out.extend(nodes(child));
    }
    out
}

fn has_key(rt: &Runtime<State>, key: &str) -> bool {
    nodes(&rt.accessibility_json())
        .iter()
        .any(|n| n["key"] == key)
}

fn keys_with(rt: &Runtime<State>, prefix: &str) -> Vec<String> {
    nodes(&rt.accessibility_json())
        .iter()
        .filter_map(|n| n["key"].as_str())
        .filter(|k| k.starts_with(prefix))
        .map(str::to_owned)
        .collect()
}

fn says(rt: &Runtime<State>, words: &str) -> bool {
    nodes(&rt.accessibility_json()).iter().any(|n| {
        ["name", "label", "value"]
            .iter()
            .any(|f| n[*f].as_str().is_some_and(|t| t.contains(words)))
    })
}

fn text_of(rt: &Runtime<State>, key: &str) -> Option<String> {
    nodes(&rt.accessibility_json())
        .iter()
        .find(|n| n["key"] == key)
        .and_then(|n| {
            ["value", "name", "label"]
                .iter()
                .find_map(|f| n[*f].as_str().map(str::to_owned))
        })
}

fn button(rt: &Runtime<State>, name: &str) -> bool {
    nodes(&rt.accessibility_json())
        .iter()
        .any(|n| (n["role"] == "button" || n["role"] == "default-button") && n["name"] == name)
}

fn settle(rt: &mut Runtime<State>) {
    rt.invalidate();
    rt.frame(1.0 / 60.0);
    rt.frame(1.0);
}

fn click(rt: &mut Runtime<State>, key: &str) {
    rt.click(key);
    settle(rt);
}

fn open_all(rt: &mut Runtime<State>) {
    let toggles: Vec<String> = keys_with(rt, "activity/day/")
        .into_iter()
        .filter(|k| k.ends_with("/toggle"))
        .collect();
    for key in toggles {
        click(rt, &key);
    }
}

fn cmd(c: char) -> KeyEvent {
    KeyEvent {
        key: Key::Command(c),
        mods: Mods {
            cmd: true,
            ..Mods::default()
        },
    }
}

fn runtime(state: State, size: (f32, f32)) -> Runtime<State> {
    let mut rt = Runtime::new(
        state,
        view,
        size,
        Env {
            system_dark: true,
            scale: 1.0,
        },
    );
    rt.on_key = cyber_app::spec().on_key;
    rt.frame(0.0);
    rt
}

fn scene(build: impl FnOnce(&mut State)) -> Runtime<State> {
    let mut state = State {
        home: "/nonexistent-cyber-home".into(),
        dirs: AgentDirs::default(),
        ..State::default()
    };
    build(&mut state);
    runtime(state, (2400.0, 2400.0))
}

fn live(home: &Path, section: Section) -> Runtime<State> {
    let mut state = State {
        home: home.to_path_buf(),
        dirs: AgentDirs::default(),
        person: Person::present(),
        section,
        ..State::default()
    };
    state.load_now();
    runtime(state, (2400.0, 2400.0))
}

fn local_day(t: OffsetDateTime) -> Date {
    data::local_date(t)
}

fn date_text(d: Date) -> String {
    d.format(format_description!("[year]-[month]-[day]"))
        .unwrap()
}

fn engine() -> Option<PathBuf> {
    match std::env::var_os(BIN_VAR) {
        None => {
            eprintln!(
                "activity: the digest comparison is skipped, {BIN_VAR} is not set (build the engine with `cargo build -p cyber` at the repository root, then set {BIN_VAR} to target/debug/cyber)"
            );
            None
        }
        Some(path) => {
            let path = PathBuf::from(path);
            assert!(
                path.is_file(),
                "{BIN_VAR} is not a file: {}",
                path.display()
            );
            Some(path)
        }
    }
}

fn digest_json(bin: &Path, home: &Path, since: Date, until: Date) -> Value {
    let mut cmd = Command::new(bin);
    cmd.args([
        "digest",
        "--json",
        "--since",
        &date_text(since),
        "--until",
        &date_text(until),
    ])
    .env("CYBER_HOME", home)
    .env_remove("CYBER_RUNNER");
    for marker in [
        "CLAUDECODE",
        "CLAUDE_CODE_ENTRYPOINT",
        "CODEX_SANDBOX",
        "CODEX_THREAD_ID",
        "OPENCODE",
        "AI_AGENT",
        "AGENT",
        "GEMINI_CLI",
        "CURSOR_AGENT",
    ] {
        cmd.env_remove(marker);
    }
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "cyber digest failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("digest --json prints one object")
}

#[test]
fn the_apps_model_equals_cyber_digest_json_for_a_range() {
    let Some(bin) = engine() else { return };
    let (_tmp, home) = scratch();
    let now = OffsetDateTime::now_utc();
    seed(&home, now);
    let a = Activity::read(&home, now);
    let today = local_day(now);
    for (first, until) in [
        (today - Duration::days(6), today + Duration::days(1)),
        (today - Duration::days(40), today + Duration::days(1)),
        (today - Duration::days(4), today - Duration::days(1)),
    ] {
        let theirs = digest_json(&bin, &home, first, until);
        let ours = serde_json::to_value(activity::within(
            &a.changes,
            activity::local_midnight(first),
            activity::local_midnight(until),
        ))
        .unwrap();
        assert_eq!(ours, theirs, "{first} to {until}");
    }
}

#[test]
fn the_model_over_the_same_lessons_is_changes_build() {
    let (_tmp, home) = scratch();
    let now = OffsetDateTime::now_utc();
    seed(&home, now);
    let a = Activity::read(&home, now);
    let all = lessons::list(&home).unwrap();
    let today = local_day(now);
    let (since, until) = (
        activity::local_midnight(today - Duration::days(6)),
        activity::local_midnight(today + Duration::days(1)),
    );
    let built = changes::Changes::build(&all, None, since, until, now);
    assert_eq!(a.shown(7), built);
    assert_eq!(built.kept.len(), 3);
    assert_eq!(built.undone.len(), 1);
    assert_eq!(built.replaced.len(), 1);
    assert_eq!(built.dismissed.len(), 1);
    assert_eq!(built.retired.len(), 1);
    assert_eq!(built.declined.len(), 1);
    assert_eq!(built.waiting.len(), 2);
    assert!(
        a.shown(40).kept.len() > built.kept.len(),
        "older changes come with a longer range"
    );
}

#[test]
fn showing_home_moves_last_seen_once_per_showing_and_never_for_an_agent() {
    let (_tmp, home) = scratch();
    assert_eq!(changes::last_seen(&home), None);
    let mut rt = live(&home, Section::Home);
    assert!(rt.state.data.data().is_some());

    rt.state.see_home();
    let first = changes::last_seen(&home).expect("Home moved last seen");
    rt.state.see_home();
    assert_eq!(
        changes::last_seen(&home),
        Some(first),
        "once for as long as Home stays shown"
    );

    rt.state.go(Section::Memory);
    rt.state.see_home();
    assert_eq!(changes::last_seen(&home), Some(first), "Memory does not");

    std::thread::sleep(std::time::Duration::from_millis(20));
    rt.state.go(Section::Home);
    rt.state.see_home();
    let second = changes::last_seen(&home).unwrap();
    assert!(second > first, "showing Home again moves it again");

    let (_other, quiet) = scratch();
    let mut agent = live(&quiet, Section::Home);
    agent.state.person = Person {
        agent: Some(("CLAUDECODE", "Claude Code")),
        headless: false,
    };
    agent.state.see_home();
    assert_eq!(
        changes::last_seen(&quiet),
        None,
        "an agent's window writes nothing"
    );
}

#[test]
fn loading_the_home_data_leaves_last_seen_alone() {
    let (_tmp, home) = scratch();
    let _ = live(&home, Section::Home);
    assert_eq!(changes::last_seen(&home), None);
    assert!(!home.join("state").exists());
}

#[test]
fn command_5_opens_activity_and_it_sits_between_chips_and_settings() {
    let (_tmp, home) = scratch();
    let mut rt = live(&home, Section::Home);
    rt.key(cmd('5'));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.section, Section::Activity);
    assert_eq!(
        cyber_app::shell::Section::ALL,
        [
            Section::Home,
            Section::Memory,
            Section::Loadout,
            Section::Activity,
            Section::Settings,
        ]
    );
    assert!(has_key(&rt, "sidebar/section/activity"));
}

#[test]
fn home_counts_the_week_from_the_model_and_each_number_opens_activity_filtered() {
    let (_tmp, home) = scratch();
    seed(&home, OffsetDateTime::now_utc());
    let mut rt = live(&home, Section::Home);
    click(&mut rt, "home/tab/this-week");
    for (key, words) in [
        ("week/kept-by-you", "Kept by you: 1"),
        ("week/kept-by-agent", "Kept by an agent: 1"),
        ("week/kept-automatically", "Kept automatically: 1"),
        ("week/undone", "Undone: 1"),
        ("week/dismissed", "Dismissed: 1"),
        ("week/retired", "Retired: 1"),
        ("week/waiting", "Waiting: 2"),
    ] {
        assert!(has_key(&rt, key), "{key}");
        assert!(says(&rt, words), "{words}");
    }
    assert!(!has_key(&rt, "week/kept-by-cyber"));

    click(&mut rt, "week/kept-by-agent");
    assert_eq!(rt.state.section, Section::Activity);
    assert_eq!(rt.state.activity_view.filter, Filter::Kept);
    assert_eq!(rt.state.activity_view.who, Who::Agent);
    assert_eq!(rt.state.activity_view.days, activity::WEEK_DAYS);
    let rows = keys_with(&rt, "activity/row/");
    assert_eq!(rows, ["activity/row/01JACT00000000000000000002"]);

    rt.state.go(Section::Home);
    settle(&mut rt);
    click(&mut rt, "home/tab/this-week");
    click(&mut rt, "week/waiting");
    assert_eq!(rt.state.activity_view.filter, Filter::Waiting);
    assert_eq!(keys_with(&rt, "activity/waiting/0").len(), 2);
}

#[test]
fn activity_lists_each_category_by_day_with_the_models_undo() {
    let (_tmp, home) = scratch();
    let now = OffsetDateTime::now_utc();
    seed(&home, now);
    let mut rt = live(&home, Section::Activity);
    open_all(&mut rt);
    let a = Activity::read(&home, now);
    let model = a.shown(7);

    let rows = keys_with(&rt, "activity/row/");
    assert_eq!(rows.len(), model.change_count(), "{rows:?}");
    assert!(!keys_with(&rt, "activity/day/").is_empty());
    for kept in &model.kept {
        assert!(has_key(&rt, &format!("activity/undo/{}", kept.id)));
        assert!(
            !has_key(&rt, &format!("activity/command/{}", kept.id)),
            "a kept rule's undo is its button, not the command again"
        );
    }
    for other in model
        .undone
        .iter()
        .chain(&model.replaced)
        .chain(&model.dismissed)
    {
        let command = text_of(&rt, &format!("activity/command/{}", other.id)).unwrap();
        assert_eq!(Some(command), other.reverse);
        assert!(!has_key(&rt, &format!("activity/undo/{}", other.id)));
    }
    for none in model.retired.iter().chain(&model.declined) {
        assert!(!has_key(&rt, &format!("activity/command/{}", none.id)));
    }
    assert!(says(&rt, "its source file was retired"));
    assert!(says(&rt, "names a command the repository doesn't have"));
    assert!(says(&rt, "Declined by the reviewer"));
    assert!(says(&rt, "Kept by an agent, from your words"));
    assert!(says(&rt, "Kept by you"));
    assert!(says(&rt, "Kept automatically"));
    assert!(says(
        &rt,
        "Waiting because: names a host: deploy.example.com"
    ));
    assert!(has_key(&rt, "activity/waiting/01JACT00000000000000000009"));
    assert!(has_key(&rt, "activity/waiting/01JACT00000000000000000010"));
    assert!(
        !says(&rt, "Notes changed"),
        "dreaming's notes are not in group A"
    );
    assert!(
        !says(&rt, "nightly run failed"),
        "failed nights are not in group A"
    );
    assert!(
        has_key(&rt, "activity/more"),
        "an older change is one press away"
    );
    assert!(
        !rows
            .iter()
            .any(|k| k.ends_with("01JACT00000000000000000012")),
        "20 days ago is outside 7 days"
    );
    click(&mut rt, "activity/more");
    assert_eq!(rt.state.activity_view.days, 21);
    open_all(&mut rt);
    assert!(has_key(&rt, "activity/row/01JACT00000000000000000012"));
    assert!(!has_key(&rt, "activity/more"));
}

#[test]
fn the_filters_pick_a_category_and_kept_picks_who() {
    let (_tmp, home) = scratch();
    seed(&home, OffsetDateTime::now_utc());
    let mut rt = live(&home, Section::Activity);
    click(&mut rt, "activity/filter/kept");
    assert_eq!(keys_with(&rt, "activity/row/").len(), 3);
    assert!(has_key(&rt, "activity/who/agent"));
    click(&mut rt, "activity/who/auto");
    assert_eq!(
        keys_with(&rt, "activity/row/"),
        ["activity/row/01JACT00000000000000000003"]
    );
    click(&mut rt, "activity/filter/retired");
    assert!(!has_key(&rt, "activity/who/agent"));
    assert_eq!(keys_with(&rt, "activity/row/").len(), 1);
    click(&mut rt, "activity/filter/waiting");
    assert!(keys_with(&rt, "activity/row/").is_empty());
    assert_eq!(keys_with(&rt, "activity/waiting/0").len(), 2);
}

#[test]
fn undoing_a_kept_rule_runs_the_apps_own_undo() {
    let (_tmp, home) = scratch();
    seed(&home, OffsetDateTime::now_utc());
    let mut rt = live(&home, Section::Activity);
    open_all(&mut rt);
    let id = "01JACT00000000000000000001";
    click(&mut rt, &format!("activity/undo/{id}"));
    let after = lessons::list(&home)
        .unwrap()
        .into_iter()
        .find(|l| l.id.to_string() == id)
        .unwrap();
    assert_eq!(after.status, Status::Dismissed);
    rt.state.load_now();
    settle(&mut rt);
    open_all(&mut rt);
    assert!(
        !has_key(&rt, &format!("activity/undo/{id}")),
        "it is undone now, so it has no undo"
    );
    assert!(says(&rt, "Undone"));
}

#[test]
fn an_agents_window_refuses_the_undo() {
    let (_tmp, home) = scratch();
    seed(&home, OffsetDateTime::now_utc());
    let mut rt = live(&home, Section::Activity);
    rt.state.person = Person {
        agent: Some(("CLAUDECODE", "Claude Code")),
        headless: false,
    };
    let id = "01JACT00000000000000000001";
    rt.state.undo_rule(id);
    let after = lessons::list(&home)
        .unwrap()
        .into_iter()
        .find(|l| l.id.to_string() == id)
        .unwrap();
    assert_eq!(after.status, Status::Kept);
}

#[test]
fn the_health_line_is_the_models_and_shows_only_when_health_is_off() {
    let mut rt = scene(scenes::activity_health);
    assert!(has_key(&rt, "activity/health"));
    assert!(says(&rt, "below 99%"));
    assert!(!says(&rt, "`"), "the line reads as words, not markdown");
    rt.state.data = scene(|s| scenes::activity(s, Filter::All, Who::Anyone))
        .state
        .data;
    settle(&mut rt);
    assert!(!has_key(&rt, "activity/health"));
}

#[test]
fn a_remember_rule_waits_with_its_reason() {
    let rt = scene(|s| scenes::activity(s, Filter::Waiting, Who::Anyone));
    assert!(says(&rt, "from your words"));
    assert!(says(
        &rt,
        "Waiting because: names a host: deploy.example.com"
    ));
    assert!(says(&rt, "1 more waiting from instruction files."));
    assert!(says(&rt, "cyber lessons retire-sources"));
    assert!(button(&rt, "Review"));
}

#[test]
fn the_empty_states_keep_the_frame_and_offer_one_way_on() {
    let mut first = scene(scenes::activity_empty);
    assert!(has_key(&first, "state/activity/empty"));
    assert!(has_key(&first, "activity/filters"), "the frame stays");
    assert!(says(&first, "Changes appear here"));
    assert!(button(&first, "Run now"));
    first.frame(0.0);

    let mut quiet = scene(scenes::activity_quiet);
    assert!(has_key(&quiet, "state/activity/empty"));
    assert!(has_key(&quiet, "activity/filters"));
    assert!(says(&quiet, "No changes in 7 days"));
    click(&mut quiet, "activity/empty/more");
    assert_eq!(quiet.state.activity_view.days, 21);

    let mut none = scene(|s| scenes::activity_none(s, Filter::Dismissed));
    assert!(has_key(&none, "state/activity/empty"));
    assert!(has_key(&none, "activity/filters"));
    assert!(says(&none, "No dismissed rules"));
    click(&mut none, "activity/empty/all");
    assert_eq!(none.state.activity_view.filter, Filter::All);
    assert!(!has_key(&none, "state/activity/empty"));

    let waiting = scene(|s| {
        scenes::activity_none(s, Filter::Waiting);
    });
    assert!(says(&waiting, "No rules wait for you"));
}

#[test]
fn loading_and_failing_draw_their_own_states_not_an_empty_one() {
    let loading = scene(|s| {
        s.section = Section::Activity;
        s.paused = true;
        s.skeleton = true;
        s.data = cyber_app::ui::state::Loadable::Loading {
            since: std::time::Instant::now() - std::time::Duration::from_secs(1),
        };
    });
    assert!(has_key(&loading, "activity/loading"));
    assert!(!has_key(&loading, "state/activity/empty"));

    let failed = scene(|s| {
        s.section = Section::Activity;
        s.paused = true;
        s.data = cyber_app::ui::state::Loadable::Failed(cyber_app::ui::error::AppError::new(
            cyber_app::ui::error::ErrorCode::IndexUnreadable,
            "The index can't be opened: database is locked",
        ));
    });
    assert!(has_key(&failed, "state/activity"));
    assert!(!has_key(&failed, "state/activity/empty"));
}

#[test]
fn it_draws_at_the_least_window_size_with_the_sidebar_open() {
    let mut state = State {
        home: "/nonexistent-cyber-home".into(),
        dirs: AgentDirs::default(),
        ..State::default()
    };
    scenes::activity(&mut state, Filter::All, Who::Anyone);
    state.sidebar_peek = true;
    let rt = runtime(state, (880.0, 600.0));
    assert!(has_key(&rt, "tile/activity"));
    assert!(has_key(&rt, "activity/filters"));
}

#[test]
fn every_change_row_is_a_list_item_with_a_name_and_its_buttons_have_names() {
    let mut rt = scene(|s| scenes::activity(s, Filter::All, Who::Anyone));
    open_all(&mut rt);
    let tree = rt.accessibility_json();
    let items: Vec<&Value> = nodes(&tree)
        .into_iter()
        .filter(|n| {
            n["key"].as_str().is_some_and(|k| {
                k.starts_with("activity/row/") || k.starts_with("activity/waiting/0")
            })
        })
        .collect();
    assert!(items.len() >= 8);
    for item in items {
        assert_eq!(item["role"], "list-item");
        assert!(item["name"].as_str().is_some_and(|n| !n.is_empty()));
    }
    for n in nodes(&tree) {
        if n["role"] == "button" {
            assert!(
                n["name"].as_str().is_some_and(|name| !name.is_empty()),
                "{n}"
            );
        }
    }
}

#[test]
fn under_all_each_day_is_one_collapsed_row_with_its_tally() {
    let (_tmp, home) = scratch();
    let now = OffsetDateTime::now_utc();
    seed(&home, now);
    let rt = live(&home, Section::Activity);
    let model = Activity::read(&home, now).shown(7);
    let by_day = activity::days(&model, Filter::All, Who::Anyone);
    assert!(by_day.len() >= 2);
    assert!(keys_with(&rt, "activity/row/").is_empty());
    assert!(
        keys_with(&rt, "activity/day/")
            .iter()
            .all(|k| k.ends_with("/toggle") || k.ends_with("/title") || !k.contains("/rows"))
    );
    for day in &by_day {
        let key = format!("activity/day/{}/toggle", day.date);
        assert!(has_key(&rt, &key), "{key}");
        let name = text_of(&rt, &key).unwrap();
        assert!(name.contains(&day.summary()), "{name}");
        assert!(name.ends_with("Show the changes"), "{name}");
        assert!(!has_key(&rt, &format!("activity/day/{}/rows", day.date)));
    }
    let tally: Vec<String> = by_day.iter().map(|d| d.summary()).collect();
    let kept: usize = tally
        .iter()
        .filter_map(|t| t.split(" · ").find_map(|part| part.strip_prefix("kept ")))
        .map(|n| n.parse::<usize>().unwrap())
        .sum();
    assert_eq!(kept, model.kept.len(), "{tally:?}");
    assert!(tally.iter().all(|t| !t.contains(" 0")), "{tally:?}");
    assert!(
        has_key(&rt, "activity/waiting/01JACT00000000000000000009"),
        "the waiting block stays"
    );
    assert!(has_key(&rt, "activity/more"));
}

#[test]
fn pressing_a_day_opens_and_closes_its_changes_and_several_can_be_open() {
    let (_tmp, home) = scratch();
    let now = OffsetDateTime::now_utc();
    seed(&home, now);
    let mut rt = live(&home, Section::Activity);
    let model = Activity::read(&home, now).shown(7);
    let by_day = activity::days(&model, Filter::All, Who::Anyone);
    let first = &by_day[0];
    let second = &by_day[1];
    let toggle = |d: &activity::Day| format!("activity/day/{}/toggle", d.date);

    click(&mut rt, &toggle(first));
    assert!(says(&rt, "Hide the changes"));
    assert_eq!(keys_with(&rt, "activity/row/").len(), first.rows.len());
    for r in &first.rows {
        assert!(has_key(&rt, &format!("activity/row/{}", r.id)));
    }

    click(&mut rt, &toggle(second));
    assert_eq!(
        keys_with(&rt, "activity/row/").len(),
        first.rows.len() + second.rows.len()
    );

    click(&mut rt, &toggle(first));
    assert_eq!(keys_with(&rt, "activity/row/").len(), second.rows.len());
    assert!(!has_key(&rt, &format!("activity/day/{}/rows", first.date)));

    rt.state.load_now();
    settle(&mut rt);
    assert_eq!(
        keys_with(&rt, "activity/row/").len(),
        second.rows.len(),
        "a reload keeps the open days"
    );
}

#[test]
fn a_day_opens_and_closes_from_the_keyboard() {
    let (_tmp, home) = scratch();
    let now = OffsetDateTime::now_utc();
    seed(&home, now);
    let mut rt = live(&home, Section::Activity);
    let model = Activity::read(&home, now).shown(7);
    let day = activity::days(&model, Filter::All, Who::Anyone)[0].date;
    let toggle = format!("activity/day/{day}/toggle");
    let press = |rt: &mut Runtime<State>, key: Key| {
        rt.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        settle(rt);
    };
    for _ in 0..60 {
        if rt.presented_focus_key() == Some(toggle.as_str()) {
            break;
        }
        press(&mut rt, Key::Tab);
    }
    assert_eq!(rt.presented_focus_key(), Some(toggle.as_str()));
    press(&mut rt, Key::Enter);
    assert!(has_key(&rt, &format!("activity/day/{day}/rows")));
    press(&mut rt, Key::Text(" ".into()));
    assert!(!has_key(&rt, &format!("activity/day/{day}/rows")));
}

#[test]
fn under_another_filter_the_matching_days_are_open_and_still_close() {
    let (_tmp, home) = scratch();
    let now = OffsetDateTime::now_utc();
    seed(&home, now);
    let mut rt = live(&home, Section::Activity);
    let model = Activity::read(&home, now).shown(7);
    click(&mut rt, "activity/filter/kept");
    let by_day = activity::days(&model, Filter::Kept, Who::Anyone);
    assert_eq!(keys_with(&rt, "activity/row/").len(), model.kept.len());
    let day = by_day[0].date;
    click(&mut rt, &format!("activity/day/{day}/toggle"));
    assert!(!has_key(&rt, &format!("activity/day/{day}/rows")));
    assert_eq!(
        keys_with(&rt, "activity/row/").len(),
        model.kept.len() - by_day[0].rows.len()
    );
}

#[test]
fn changing_the_filter_resets_which_days_are_open() {
    let (_tmp, home) = scratch();
    let now = OffsetDateTime::now_utc();
    seed(&home, now);
    let mut rt = live(&home, Section::Activity);
    open_all(&mut rt);
    assert!(!rt.state.activity_view.flipped.is_empty());
    assert!(!keys_with(&rt, "activity/row/").is_empty());
    click(&mut rt, "activity/filter/kept");
    assert!(rt.state.activity_view.flipped.is_empty());
    click(&mut rt, "activity/filter/all");
    assert!(keys_with(&rt, "activity/row/").is_empty());
    assert!(rt.state.activity_view.flipped.is_empty());
}

#[test]
fn the_open_scene_shows_one_day_open() {
    let rt = scene(scenes::activity_open);
    assert_eq!(
        keys_with(&rt, "activity/day/")
            .iter()
            .filter(|k| k.ends_with("/rows"))
            .count(),
        1
    );
    assert!(says(&rt, "Hide the changes"));
    assert!(says(&rt, "Show the changes"));
}
