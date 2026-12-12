#![allow(clippy::disallowed_methods)]

use std::collections::HashMap;
use std::path::PathBuf;

use cyber_app::actions::restore_by_id;
use cyber_app::data::{
    self, Headline, Inputs, Overview, reason_words, repository_label, repository_labels,
};
use cyber_app::loadout_edit::Person;
use cyber_app::scenes;
use cyber_app::ui::error::{ActionKind, AppError, ErrorCode};
use cyber_app::{State, view};
use cyber_core::chips;
use cyber_core::config::Config;
use cyber_core::coverage::{self, Coverage, Measure, Miss, Rate, Reason, RepositoryRate};
use cyber_core::hooks::{AgentDirs, RowAgent};
use cyber_core::lessons::{self, Lesson, Status as LessonStatus};
use cyber_core::scope::StoredScope;
use rune::{Env, Runtime};
use serde_json::Value;
use time::macros::datetime;
use time::{Duration, OffsetDateTime};

fn now() -> OffsetDateTime {
    datetime!(2026-12-09 12:00 UTC)
}

fn base() -> Coverage {
    let Measure::NotMeasured { coverage, .. } = coverage::measure(
        &Config::defaults_in(std::path::Path::new("/nonexistent-cyber-home")),
        None,
        &AgentDirs::default(),
        Duration::days(14),
        now(),
    ) else {
        panic!("a home that is not there measures nothing");
    };
    coverage
}

fn nodes(tree: &Value) -> Vec<&Value> {
    let mut out = vec![tree];
    for child in tree["children"].as_array().into_iter().flatten() {
        out.extend(nodes(child));
    }
    out
}

fn has_key(tree: &Value, key: &str) -> bool {
    nodes(tree).iter().any(|n| n["key"] == key)
}

fn has_name(tree: &Value, name: &str) -> bool {
    nodes(tree).iter().any(|n| n["name"] == name)
}

type Build = fn(&mut State);

fn tree_of(build: Build, size: (f32, f32)) -> Value {
    let mut state = State {
        home: "/nonexistent-cyber-home".into(),
        dirs: AgentDirs::default(),
        ..State::default()
    };
    build(&mut state);
    let mut rt = Runtime::new(
        state,
        view,
        size,
        Env {
            system_dark: true,
            scale: 1.0,
        },
    );
    rt.frame(0.0);
    rt.accessibility_json()
}

fn lesson(id: &str, status: &str, session: &str, extra: Value) -> Lesson {
    let mut record = serde_json::json!({
        "id": id,
        "kind": "correction",
        "key": format!("k-{id}"),
        "title": "Run the formatter",
        "rule": "Run cargo fmt before every commit",
        "evidence": [{
            "session": session,
            "ordinal": 0,
            "project": "api",
            "at": "2026-12-08T10:00:00Z",
            "quote": "format it",
        }],
        "seen": {"sessions": 3, "profiles": [], "first": "2026-12-08T10:00:00Z", "last": "2026-12-08T10:00:00Z"},
        "status": status,
        "created": "2026-12-08T10:00:00Z",
        "updated": "2026-12-08T10:00:00Z",
    });
    for (k, v) in extra.as_object().cloned().unwrap_or_default() {
        record[k] = v;
    }
    serde_json::from_value(record).expect("a lesson record")
}

fn scope(kind: &str, key: &str, root: &str, at: OffsetDateTime) -> StoredScope {
    StoredScope {
        kind: kind.to_owned(),
        key: Some(key.to_owned()),
        folder: Some(PathBuf::from(root)),
        root: Some(PathBuf::from(root)),
        resolved_at: at,
    }
}

fn miss(session: &str, reason: Reason) -> Miss {
    Miss {
        session: session.to_owned(),
        agent: RowAgent::ClaudeCode,
        profile: Some("work".to_owned()),
        dir: None,
        client: None,
        folder: None,
        started: now() - Duration::hours(3),
        reason,
        why: Some("the hook timed out".to_owned()),
        source: None,
    }
}

fn joined() -> Overview {
    let mut cov = base();
    cov.eligible = 30;
    cov.covered = 28;
    cov.by_repository = vec![
        RepositoryRate {
            name: "github.com/acme/api".to_owned(),
            key: Some("github.com/acme/api".to_owned()),
            repository: true,
            rate: Rate::of(20, 18),
        },
        RepositoryRate {
            name: "/Users/me/notes".to_owned(),
            key: Some("/Users/me/notes".to_owned()),
            repository: false,
            rate: Rate::of(4, 4),
        },
    ];
    cov.misses = vec![
        miss("s1", Reason::HookError),
        miss("s2", Reason::NoHookInstalled),
    ];
    let mut scopes = HashMap::new();
    scopes.insert(
        "s1".to_owned(),
        scope(
            "repository-remote",
            "github.com/acme/api",
            "/code/api-old",
            now() - Duration::days(5),
        ),
    );
    scopes.insert(
        "s2".to_owned(),
        scope(
            "repository-remote",
            "github.com/acme/api",
            "/code/api",
            now() - Duration::days(1),
        ),
    );
    scopes.insert(
        "s3".to_owned(),
        scope("folder", "/Users/me/notes", "/Users/me/notes", now()),
    );
    let lessons = [
        lesson(
            "01J00000000000000000000A01",
            "pending",
            "s1",
            serde_json::json!({}),
        ),
        lesson(
            "01J00000000000000000000A02",
            "pending",
            "s3",
            serde_json::json!({}),
        ),
        lesson(
            "01J00000000000000000000A03",
            "kept",
            "s2",
            serde_json::json!({"kept": {"receipt": "01J00000000000000000000B01", "at": "2026-12-08T11:00:00Z", "edited": false}}),
        ),
    ];
    let entries = chips::parse_entries(&["project:/code/api=craft".to_owned()], None);
    let mut i = Inputs::new(now(), &cov, &scopes);
    i.lessons = &lessons;
    i.chip_entries = &entries;
    i.build()
}

#[test]
fn a_session_joins_its_repository_through_the_stored_scope_and_nothing_else() {
    let o = joined();
    assert_eq!(o.repositories.len(), 1, "only real repositories are drawn");
    let api = &o.repositories[0];
    assert_eq!(api.label, "acme/api");
    assert_eq!(
        api.folder,
        Some(PathBuf::from("/code/api")),
        "the newest stored scope's root"
    );
    assert_eq!(api.misses.len(), 2);
    assert_eq!(
        o.other_folders, 4,
        "folders outside a repository are counted"
    );
    let key = api.key.clone().unwrap();
    let waiting: Vec<_> = o
        .rules
        .waiting_in(&key)
        .iter()
        .map(|r| r.id.clone())
        .collect();
    assert_eq!(
        waiting,
        ["01J00000000000000000000A01"],
        "by session, not by the folder's name"
    );
    let kept: Vec<_> = o.rules.kept_in(&key).iter().map(|r| r.id.clone()).collect();
    assert_eq!(kept, ["01J00000000000000000000A03"]);
    assert_eq!(
        o.rules.waiting.len(),
        2,
        "every rule waits in the strip, placed or not"
    );
}

#[test]
fn the_default_chip_is_computed_from_chip_defaults_and_cannot_be_set_here() {
    let o = joined();
    assert_eq!(o.repositories[0].default_chip.as_deref(), Some("craft"));
    let tree = tree_of(scenes::repository_panel, (1100.0, 720.0));
    assert!(has_name(&tree, "Default chip: craft"));
    let buttons: Vec<&str> = nodes(&tree)
        .into_iter()
        .filter(|n| n["role"] == "button")
        .filter_map(|n| n["name"].as_str())
        .collect();
    assert!(
        !buttons
            .iter()
            .any(|b| b.to_lowercase().contains("default chip")),
        "{buttons:?}"
    );
}

#[test]
fn names_are_the_last_two_segments_with_the_parent_folder_on_a_clash() {
    assert_eq!(
        repository_label("https://github.com/acme/api.git"),
        "acme/api"
    );
    assert_eq!(repository_label("git@github.com:acme/api.git"), "acme/api");
    assert_eq!(repository_label("github.com/acme/api"), "acme/api");
    assert_eq!(repository_label("/Users/me/code/web"), "web");
    let labels = repository_labels(&[
        (
            "/Users/me/a/web".to_owned(),
            Some("/Users/me/a/web".to_owned()),
        ),
        (
            "/Users/me/b/web".to_owned(),
            Some("/Users/me/b/web".to_owned()),
        ),
        ("/Users/me/api".to_owned(), Some("/Users/me/api".to_owned())),
    ]);
    assert_eq!(labels, ["a/web", "b/web", "api"]);
}

#[test]
fn every_reason_has_its_words_and_the_action_the_design_names() {
    let all = [
        Reason::HooksOff,
        Reason::NoHookInstalled,
        Reason::PluginNotUpdated,
        Reason::HookError,
        Reason::EngineTooOld,
        Reason::NotConfigured,
        Reason::RulesOnly,
        Reason::ClaimedNotDelivered,
        Reason::NoHookRun,
    ];
    let mut seen = Vec::new();
    for r in all {
        let (words, action) = reason_words(r);
        assert!(!words.is_empty());
        seen.push((words, action));
    }
    assert_eq!(seen[0].1, None, "hooks off: the reason is the answer");
    assert_eq!(seen[1].1, Some(ActionKind::SetUpHooks));
    assert_eq!(seen[5].1, Some(ActionKind::SetUpCyber));
    assert_eq!(seen[3].1, Some(ActionKind::CheckHooks));
    let words: std::collections::HashSet<_> = seen.iter().map(|s| s.0).collect();
    assert_eq!(words.len(), all.len(), "no two reasons share their words");
}

#[test]
fn the_worst_code_speaks_and_the_next_adds_one_sentence() {
    let health = vec![
        AppError::new(
            ErrorCode::HookFailing {
                count: 3,
                hook: "session start".to_owned(),
            },
            "raw",
        ),
        AppError::new(ErrorCode::NightlyFailed, "the model exited 1"),
    ];
    let s = data::problem_status(&health, now(), "03:30").unwrap();
    assert_eq!(s.headline, Headline::Problem);
    assert_eq!(s.first, "Last night's run failed");
    assert!(
        s.second.ends_with("The hook also failed 3 times today."),
        "{}",
        s.second
    );
    assert_eq!(s.action.map(|a| a.kind), Some(ActionKind::RunAgain));
    assert_eq!(s.error.map(|e| e.code), Some(ErrorCode::NightlyFailed));
}

#[test]
fn a_hook_that_fails_alone_sends_the_person_to_check_hooks() {
    let health = vec![AppError::new(
        ErrorCode::HookFailing {
            count: 1,
            hook: "prompt".to_owned(),
        },
        "raw",
    )];
    let s = data::problem_status(&health, now(), "03:30").unwrap();
    assert_eq!(s.action.map(|a| a.kind), Some(ActionKind::CheckHooks));
}

#[test]
fn each_health_code_has_its_own_scene() {
    let names: Vec<&str> = cyber_app::spec().scenes.iter().map(|s| s.0).collect();
    for scene in [
        "home-empty",
        "home-repository",
        "home-checks",
        "home-rules",
        "home-hooks-missing",
        "home-nightly-missed",
        "home-nightly-failed",
        "home-usage-limit",
        "home-hook-failing",
        "home-nightly-late",
    ] {
        assert!(names.contains(&scene), "{scene}");
    }
}

#[test]
fn the_first_open_has_one_headline_and_one_action_on_the_map() {
    let tree = tree_of(scenes::empty, (1100.0, 720.0));
    assert!(has_key(&tree, "state/home/map"));
    assert!(has_name(
        &tree,
        "Your repositories appear here. Each block is a repository your agents work in."
    ));
    let primaries: Vec<&str> = nodes(&tree)
        .into_iter()
        .filter_map(|n| n["key"].as_str())
        .filter(|k| {
            matches!(
                *k,
                "home/empty/primary" | "top-bar/next" | "home/status/primary"
            )
        })
        .collect();
    assert_eq!(primaries, ["home/empty/primary"]);
    assert!(!has_key(&tree, "home/status"), "no second headline");
}

#[test]
fn the_panel_lists_needs_here_learned_here_and_the_default_chip() {
    let tree = tree_of(scenes::repository_panel, (1100.0, 720.0));
    for key in [
        "home/detail",
        "detail/needs",
        "detail/learned",
        "detail/chip",
        "miss/01SAMPLEMISS0000000000001/act",
        "here/rule/01SAMPLERULE000000000000A/keep",
        "here/rule/01SAMPLERULE000000000000A/dismiss",
    ] {
        assert!(has_key(&tree, key), "{key}");
    }
}

fn scratch_home() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("config.toml"), "transcript_roots = []\n").unwrap();
    let l = lesson(
        "01J00000000000000000000C01",
        "pending",
        "s1",
        serde_json::json!({}),
    );
    l.save(&home).unwrap();
    (tmp, home)
}

fn status_of(home: &std::path::Path) -> LessonStatus {
    lessons::list(home)
        .unwrap()
        .into_iter()
        .find(|l| l.id.to_string() == "01J00000000000000000000C01")
        .unwrap()
        .status
}

fn failing_restore(_: &Config, _: &str, _: OffsetDateTime) -> Result<(), String> {
    Err("the lesson file is locked".to_owned())
}

#[test]
fn undoing_a_keep_that_half_lands_says_so_and_try_again_finishes_it() {
    let (_tmp, home) = scratch_home();
    let mut s = State {
        home: home.clone(),
        dirs: AgentDirs::default(),
        person: Person::present(),
        ..State::default()
    };
    s.load_now();
    let id = "01J00000000000000000000C01";
    let row = s.overview().unwrap().rules.waiting[0].clone();
    s.keep_rule(id);
    assert_eq!(status_of(&home), LessonStatus::Kept);
    let receipt = lessons::list(&home)
        .unwrap()
        .into_iter()
        .find_map(|l| l.kept.map(|k| k.receipt.to_string()))
        .unwrap();

    s.undo_keep(id, "01JWRONG0000000000000000", None, failing_restore);
    assert_eq!(
        status_of(&home),
        LessonStatus::Kept,
        "a different keep is not undone"
    );

    s.undo_keep(id, &receipt, Some("Auth"), failing_restore);
    assert_eq!(
        status_of(&home),
        LessonStatus::Dismissed,
        "the keep is out, the rule is not back"
    );
    let titles: Vec<String> = s
        .toasts
        .visible()
        .iter()
        .map(|e| e.options.title.clone())
        .collect();
    assert!(
        titles.contains(&"Taken out of the Auth note".to_owned()),
        "{titles:?}"
    );

    let week = s.overview().unwrap().week;
    s.restore_rule(id, Some(row), restore_by_id);
    assert_eq!(status_of(&home), LessonStatus::Pending);
    let o = s.overview().unwrap();
    assert!(
        o.rules.waiting.iter().any(|r| r.id == id),
        "Try again puts the row back at once"
    );
    assert_eq!(o.week.waiting, week.waiting + 1);
    assert_eq!(o.week.dismissed, week.dismissed.saturating_sub(1));
}

#[test]
fn keep_and_dismiss_move_the_week_counts_at_once() {
    let (_tmp, home) = scratch_home();
    let mut s = State {
        home: home.clone(),
        dirs: AgentDirs::default(),
        person: Person::present(),
        ..State::default()
    };
    s.load_now();
    let before = s.overview().unwrap().week;
    let id = "01J00000000000000000000C01";
    s.keep_rule(id);
    let week = s.overview().unwrap().week;
    assert_eq!(week.kept_by_you, before.kept_by_you + 1);
    assert_eq!(week.waiting, before.waiting - 1);
    let by_an_agent = cyber_core::accept::agent_marker(|k| std::env::var(k).ok()).is_some();
    s.load_now();
    if !by_an_agent {
        assert_eq!(s.overview().unwrap().week, week, "a read agrees");
    }

    let row = s.overview().unwrap().rules.kept[0].clone();
    let receipt = row.receipt.clone().unwrap();
    s.undo_keep(id, &receipt, None, restore_by_id);
    assert_eq!(s.overview().unwrap().week, before);
    s.load_now();
    assert_eq!(s.overview().unwrap().week, before, "a read agrees");

    s.dismiss_rule(id);
    let week = s.overview().unwrap().week;
    assert_eq!(week.dismissed, before.dismissed + 1);
    assert_eq!(week.waiting, before.waiting - 1);
    s.load_now();
    assert_eq!(s.overview().unwrap().week, week, "a read agrees");
}

#[test]
fn dismissing_can_be_undone_only_while_it_is_unchanged() {
    let (_tmp, home) = scratch_home();
    let mut s = State {
        home: home.clone(),
        dirs: AgentDirs::default(),
        person: Person::present(),
        ..State::default()
    };
    s.load_now();
    let id = "01J00000000000000000000C01";
    let row = s.overview().unwrap().rules.waiting[0].clone();
    s.dismiss_rule(id);
    assert_eq!(status_of(&home), LessonStatus::Dismissed);
    s.undo_dismiss(&row, datetime!(2000-01-01 0:00 UTC));
    assert_eq!(
        status_of(&home),
        LessonStatus::Dismissed,
        "a stale undo does nothing"
    );
    let stamp = lessons::list(&home)
        .unwrap()
        .into_iter()
        .find(|l| l.id.to_string() == id)
        .unwrap()
        .updated;
    s.undo_dismiss(&row, stamp);
    assert_eq!(status_of(&home), LessonStatus::Pending);
    assert!(
        s.overview()
            .unwrap()
            .rules
            .waiting
            .iter()
            .any(|r| r.id == id),
        "the rule is back in the list at once"
    );
}

#[test]
fn no_rule_is_written_without_a_person_present() {
    let (_tmp, home) = scratch_home();
    let mut s = State {
        home: home.clone(),
        dirs: AgentDirs::default(),
        person: Person {
            agent: Some(("CLAUDECODE", "Claude Code")),
            headless: false,
        },
        ..State::default()
    };
    s.load_now();
    s.keep_rule("01J00000000000000000000C01");
    s.dismiss_rule("01J00000000000000000000C01");
    assert_eq!(status_of(&home), LessonStatus::Pending);
}

#[test]
fn the_sidebar_shows_read_again_after_a_load_and_in_every_home_scene() {
    let loaded = tree_of(State::load_now, (1100.0, 720.0));
    assert!(has_key(&loaded, "sidebar/read"), "a load shows READ");
    let scenes: [(&str, Build); 4] = [
        ("empty", scenes::empty),
        ("repository", scenes::repository_panel),
        ("usage-limit", |s| scenes::code(s, "usage-limit")),
        ("hooks-missing", |s| scenes::code(s, "hooks-missing")),
    ];
    for (name, build) in scenes {
        let tree = tree_of(build, (1100.0, 720.0));
        assert!(has_key(&tree, "sidebar/read"), "{name} shows READ");
    }
}

#[test]
fn an_empty_home_shows_one_waiting_block_instead_of_zero_cards() {
    let tree = tree_of(
        |s| {
            scenes::empty(s);
            s.home_view.tab = Some(cyber_app::home::Tab::ThisWeek);
        },
        (1100.0, 720.0),
    );
    assert!(has_key(&tree, "state/home/week"));
    assert!(!has_key(&tree, "week/kept-by-cyber"));
}

#[test]
fn the_sidebar_lists_repositories_busiest_first_and_a_press_selects_its_block() {
    let mut state = State {
        home: "/nonexistent-cyber-home".into(),
        dirs: AgentDirs::default(),
        ..State::default()
    };
    scenes::repository_panel(&mut state);
    state.section = cyber_app::shell::Section::Settings;
    state.deselect_block();
    let mut rt = Runtime::new(
        state,
        view,
        (1280.0, 760.0),
        Env {
            system_dark: true,
            scale: 1.0,
        },
    );
    rt.frame(0.0);
    let blocks = rt.state.map_blocks();
    assert!(!blocks.is_empty());
    let order = cyber_app::sidebar::busiest_first(&blocks);
    assert!(
        order.windows(2).all(|w| w[0].sessions >= w[1].sessions),
        "busiest first"
    );
    let tree = rt.accessibility_json();
    for b in &order {
        assert!(
            has_key(&tree, &format!("sidebar/repo/{}", b.index)),
            "{} has a row",
            b.label
        );
    }
    let last = order.last().unwrap().index;
    rt.click(&format!("sidebar/repo/{last}"));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.section, cyber_app::shell::Section::Home);
    assert_eq!(
        rt.state.selected_index(&rt.state.map_blocks()),
        Some(last),
        "the press selects its block"
    );
}

#[test]
fn an_empty_home_keeps_the_repositories_title_and_says_what_fills_it() {
    let tree = tree_of(scenes::empty, (1280.0, 760.0));
    assert!(has_key(&tree, "sidebar/repos/empty"));
    assert!(has_name(&tree, "Repositories"));
}

#[test]
fn the_fitted_map_stays_clear_of_the_coverage_card_and_its_key() {
    use cyber_app::ui::map;
    for size in [(1280.0, 760.0), (1440.0, 900.0), (1100.0, 720.0)] {
        let mut state = State {
            home: "/nonexistent-cyber-home".into(),
            dirs: AgentDirs::default(),
            ..State::default()
        };
        scenes::repository_panel(&mut state);
        let mut rt = Runtime::new(
            state,
            view,
            size,
            Env {
                system_dark: true,
                scale: 1.0,
            },
        );
        rt.frame(0.0);
        rt.frame(1.0 / 60.0);
        let blocks = rt.state.map_blocks();
        let cam = rt.state.camera(&blocks);
        let b = map::bounds(&blocks).unwrap();
        let section = rt.state.home_view.section;
        let corner = map::corner(section);
        let drawn = [
            cam.pan[0] + b[0] * cam.zoom,
            cam.pan[1] + b[1] * cam.zoom,
            cam.pan[0] + b[2] * cam.zoom,
            cam.pan[1] + b[3] * cam.zoom,
        ];
        let overlap = drawn[0] < corner[2]
            && corner[0] < drawn[2]
            && drawn[1] < corner[3]
            && corner[1] < drawn[3];
        assert!(!overlap, "{size:?}: blocks {drawn:?} under {corner:?}");
    }
}

fn agent_person() -> Person {
    Person {
        agent: Some(("CLAUDECODE", "Claude Code")),
        headless: false,
    }
}

fn waiting_state(home: &std::path::Path, person: Person) -> State {
    let mut s = State {
        home: home.to_path_buf(),
        dirs: AgentDirs::default(),
        person,
        ..State::default()
    };
    s.load_now();
    s
}

fn live(s: State) -> Runtime<State> {
    let mut rt = Runtime::new(
        s,
        view,
        (1100.0, 720.0),
        Env {
            system_dark: true,
            scale: 1.0,
        },
    );
    rt.on_key = cyber_app::spec().on_key;
    rt.frame(0.0);
    rt
}

fn button<'a>(tree: &'a Value, name: &str) -> Option<&'a Value> {
    nodes(tree)
        .into_iter()
        .find(|n| (n["role"] == "button" || n["role"] == "default-button") && n["name"] == name)
}

fn disabled(node: &Value) -> bool {
    node["states"]
        .as_array()
        .is_some_and(|s| s.iter().any(|v| v == "disabled"))
}

#[test]
fn an_agent_started_app_says_so_once_and_disables_every_rule_write() {
    let (_tmp, home) = scratch_home();
    let mut s = waiting_state(&home, agent_person());
    s.open_rules("need/waiting");
    let notice = "Opened by Claude Code, so changes are off. Quit Cyber and open it from the Dock or Finder.";
    let mut closed = waiting_state(&home, agent_person());
    closed.acts.sheet = None;
    let behind = live(closed).accessibility_json();
    let notices: Vec<&Value> = nodes(&behind)
        .into_iter()
        .filter(|n| n["key"] == "chrome/agent-notice")
        .collect();
    assert_eq!(notices.len(), 1, "one persistent notice");
    assert!(
        notices[0]["name"] == notice || notices[0]["label"] == notice,
        "{:?}",
        notices[0]
    );
    let tree = live(s).accessibility_json();
    for name in ["Keep", "Dismiss"] {
        let b = button(&tree, name).unwrap_or_else(|| panic!("{name} is shown"));
        assert!(disabled(b), "{name} is disabled");
        assert_eq!(b["description"], notice, "{name} says why");
    }
}

#[test]
fn a_person_started_app_shows_no_notice_and_keeps_its_buttons_enabled() {
    let (_tmp, home) = scratch_home();
    let mut s = waiting_state(&home, Person::present());
    s.open_rules("need/waiting");
    let tree = live(s).accessibility_json();
    assert!(!has_key(&tree, "chrome/agent-notice"));
    assert!(!disabled(button(&tree, "Keep").unwrap()));
}

#[test]
fn a_refused_write_is_a_warning_with_a_headline_and_the_fix_never_the_success_check() {
    use cyber_app::ui::toast::Kind;
    let (_tmp, home) = scratch_home();
    let mut s = waiting_state(&home, agent_person());
    s.keep_rule("01J00000000000000000000C01");
    s.dismiss_rule("01J00000000000000000000C01");
    let shown = s.toasts.visible();
    assert!(!shown.is_empty());
    for e in shown {
        assert_eq!(e.options.kind, Kind::Warning);
        assert_eq!(e.options.title, "Changes are off");
        assert_eq!(
            e.options.detail.as_deref(),
            Some("Claude Code opened Cyber. Quit it and open it from the Dock or Finder.")
        );
    }
    assert_eq!(status_of(&home), LessonStatus::Pending);
}

#[test]
fn a_rule_rows_body_does_not_repeat_its_title() {
    let (_tmp, home) = scratch_home();
    let l = lesson(
        "01J00000000000000000000C02",
        "pending",
        "s1",
        serde_json::json!({
            "title": "Run the migrations before the tests, then seed the data and check the",
            "rule": "Run the migrations before the tests, then seed the data and check the schema. Skipping the migrations makes the suite fail in ways that look unrelated.",
        }),
    );
    l.save(&home).unwrap();
    let mut s = waiting_state(&home, Person::present());
    s.open_rules_at("need/waiting", "01J00000000000000000000C02");
    let tree = live(s).accessibility_json();
    let text_of = |key: &str| {
        nodes(&tree)
            .into_iter()
            .find(|n| n["key"] == key)
            .and_then(|n| {
                n["name"]
                    .as_str()
                    .or(n["label"].as_str())
                    .map(str::to_owned)
            })
    };
    let title = text_of("rule/01J00000000000000000000C02/title");
    let body = text_of("rule/01J00000000000000000000C02/body");
    assert!(title.is_some() && body.is_some(), "{title:?} {body:?}");
    let (title, body) = (title.unwrap(), body.unwrap());
    assert_eq!(
        title,
        "Run the migrations before the tests, then seed the data and check the schema"
    );
    assert!(body.starts_with("Skipping the migrations"), "{body}");
    assert!(!body.contains(&title));
    assert!(
        !tree
            .to_string()
            .contains("rule/01J00000000000000000000C01/body"),
        "a one-sentence rule has no body line"
    );
}

#[test]
fn splitting_a_rule_cuts_the_title_at_a_word_and_carries_the_rest_into_the_body() {
    let row = |rule: &str| {
        let mut o = joined();
        let mut r = o
            .rules
            .waiting
            .pop()
            .unwrap_or_else(|| o.rules.kept.pop().unwrap());
        r.title = rule.chars().take(20).collect();
        r.rule = rule.to_owned();
        r
    };
    let r = row("Run cargo fmt before every commit");
    assert_eq!(
        r.heading_and_rest(80),
        ("Run cargo fmt before every commit".to_owned(), None)
    );
    let r =
        row("Run cargo fmt before every commit. It keeps diffs small.\nAnd review stays quick.");
    assert_eq!(
        r.heading_and_rest(80),
        (
            "Run cargo fmt before every commit".to_owned(),
            Some("It keeps diffs small. And review stays quick.".to_owned())
        )
    );
    let (head, rest) =
        row("Run cargo fmt before every single commit you make").heading_and_rest(24);
    assert_eq!(head, "Run cargo fmt before\u{2026}");
    assert_eq!(rest.as_deref(), Some("every single commit you make"));
    let r = row("Compare with other apps (e.g. \"compare splashes\") first. Then build.");
    assert_eq!(
        r.heading_and_rest(80),
        (
            "Compare with other apps (e.g. \"compare splashes\") first".to_owned(),
            Some("Then build.".to_owned())
        )
    );
}

#[test]
fn keeping_a_waiting_rule_removes_its_row_at_once_and_offers_undo() {
    use cyber_app::ui::toast::Kind;
    let (_tmp, home) = scratch_home();
    let mut s = waiting_state(&home, Person::present());
    let id = "01J00000000000000000000C01";
    assert!(
        s.overview()
            .unwrap()
            .rules
            .waiting
            .iter()
            .any(|r| r.id == id)
    );
    s.open_rules("need/waiting");
    s.keep_rule(id);
    assert_eq!(status_of(&home), LessonStatus::Kept);
    let rules = &s.overview().unwrap().rules;
    assert!(
        rules.waiting.iter().all(|r| r.id != id),
        "gone from waiting"
    );
    assert!(rules.kept.iter().any(|r| r.id == id), "and kept");
    let toast = s.toasts.visible().last().unwrap();
    assert_eq!(toast.options.kind, Kind::Undo);
    let tree = live(s).accessibility_json();
    assert!(
        !has_key(&tree, &format!("rule/{id}")),
        "the row left the sheet"
    );
}

fn needs_keys(o: &Overview) -> Vec<&'static str> {
    o.needs().iter().map(|n| n.key).collect()
}

fn first_run_overview(skipped: bool, missing: Option<Vec<String>>, lessons: &[Lesson]) -> Overview {
    let cov = base();
    let scopes = HashMap::new();
    let mut i = Inputs::new(now(), &cov, &scopes);
    i.drafting_skipped = skipped;
    i.model_missing = missing;
    i.lessons = lessons;
    i.build()
}

#[test]
fn a_skipped_draft_with_a_model_lists_draft_rules_in_needs_you() {
    let o = first_run_overview(true, None, &[]);
    assert_eq!(needs_keys(&o), ["draft-rules"]);
    assert_eq!(o.needs_count(), 1);
    assert!(o.needs_you());
    let need = &o.needs()[0];
    assert_eq!(need.title, "Draft rules");
    assert_eq!(need.action, data::NeedAction::DraftRules);
}

#[test]
fn a_skipped_draft_with_no_model_lists_add_a_model_instead() {
    let o = first_run_overview(true, Some(vec!["claude".to_owned()]), &[]);
    assert_eq!(needs_keys(&o), ["add-model"]);
    let need = &o.needs()[0];
    assert_eq!(need.title, "Add a model to draft rules");
    assert_eq!(need.action, data::NeedAction::AddModel);
    assert_eq!(
        need.detail,
        "Cyber looked for claude on this Mac and found none."
    );
}

#[test]
fn nothing_is_listed_when_drafting_was_not_skipped_or_rules_exist() {
    assert!(first_run_overview(false, None, &[]).needs().is_empty());
    assert!(
        first_run_overview(false, Some(vec!["claude".to_owned()]), &[])
            .needs()
            .is_empty()
    );
    let drafted = [lesson(
        "01J00000000000000000000D01",
        "dismissed",
        "s1",
        serde_json::json!({}),
    )];
    assert!(
        first_run_overview(true, None, &drafted)
            .needs()
            .iter()
            .all(|n| n.key != "draft-rules")
    );
    assert!(
        first_run_overview(true, Some(vec!["claude".to_owned()]), &drafted)
            .needs()
            .iter()
            .all(|n| n.key != "add-model")
    );
}

fn first_run_home(model: &str, state: &str) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join("config.toml"),
        format!("transcript_roots = []\nmodel_command = [\"{model}\"]\n"),
    )
    .unwrap();
    std::fs::write(home.join("onboard-state.json"), state).unwrap();
    (tmp, home)
}

const SKIPPED_STATE: &str =
    "{\"step\":\"schedule\",\"skipped\":false,\"done\":true,\"drafting_skipped\":true}\n";

fn loaded_needs(home: &std::path::Path) -> Vec<&'static str> {
    let data = data::load(home, &AgentDirs::default(), now()).unwrap();
    needs_keys(data.overview().unwrap())
}

#[test]
fn home_reads_the_recorded_skip_and_the_model_from_the_home() {
    let (_tmp, home) = first_run_home("sh", SKIPPED_STATE);
    assert_eq!(loaded_needs(&home), ["draft-rules"]);
    let (_tmp, home) = first_run_home("no-such-model-here", SKIPPED_STATE);
    assert_eq!(loaded_needs(&home), ["add-model"]);
}

#[test]
fn each_item_clears_when_its_cause_clears() {
    let (_tmp, home) = first_run_home("no-such-model-here", SKIPPED_STATE);
    assert_eq!(loaded_needs(&home), ["add-model"]);
    std::fs::write(
        home.join("config.toml"),
        "transcript_roots = []\nmodel_command = [\"sh\"]\n",
    )
    .unwrap();
    assert_eq!(loaded_needs(&home), ["draft-rules"]);
    lesson(
        "01J00000000000000000000D03",
        "pending",
        "s1",
        serde_json::json!({}),
    )
    .save(&home)
    .unwrap();
    assert_eq!(loaded_needs(&home), ["waiting"]);

    let (_tmp, home) = first_run_home("sh", SKIPPED_STATE);
    assert_eq!(loaded_needs(&home), ["draft-rules"]);
    cyber_core::onboard::reach(&home, cyber_core::onboard::Step::Draft).unwrap();
    assert!(loaded_needs(&home).is_empty());
}

#[test]
fn a_home_that_never_skipped_drafting_lists_neither_item() {
    let (_tmp, home) = first_run_home(
        "no-such-model-here",
        "{\"step\":\"schedule\",\"skipped\":false,\"done\":true}\n",
    );
    assert!(loaded_needs(&home).is_empty());
}

#[test]
fn the_two_needs_have_their_own_scenes_and_cards() {
    let names: Vec<&str> = cyber_app::spec().scenes.iter().map(|s| s.0).collect();
    assert!(names.contains(&"home-needs-draft"));
    assert!(names.contains(&"home-needs-model"));
    let draft = tree_of(|s| scenes::needs(s, "draft"), (1100.0, 720.0));
    assert!(has_key(&draft, "need/draft-rules"));
    assert!(has_key(&draft, "need/draft-rules/act"));
    assert!(has_name(&draft, "Draft rules"));
    let model = tree_of(|s| scenes::needs(s, "model"), (1100.0, 720.0));
    assert!(has_key(&model, "need/add-model"));
    assert!(has_name(&model, "Add a model to draft rules"));
    assert!(has_name(&model, "Set model command"));
}

#[test]
fn the_add_a_model_action_opens_settings_on_learning() {
    let mut state = State {
        home: "/nonexistent-cyber-home".into(),
        dirs: AgentDirs::default(),
        ..State::default()
    };
    scenes::needs(&mut state, "model");
    let mut rt = live(state);
    rt.click("need/add-model/act");
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.section, cyber_app::shell::Section::Settings);
    assert_eq!(rt.state.pane, cyber_app::settings_view::Pane::Learning);
}
