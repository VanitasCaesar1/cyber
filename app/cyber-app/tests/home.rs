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
        "map/key",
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
        titles.contains(&"Taken out of the Auth note, but still dismissed".to_owned()),
        "{titles:?}"
    );

    s.restore_rule(id, restore_by_id);
    assert_eq!(status_of(&home), LessonStatus::Pending);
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
    s.dismiss_rule(id);
    assert_eq!(status_of(&home), LessonStatus::Dismissed);
    s.undo_dismiss(id, datetime!(2000-01-01 0:00 UTC));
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
    s.undo_dismiss(id, stamp);
    assert_eq!(status_of(&home), LessonStatus::Pending);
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
fn a_repository_bar_marks_its_misses_and_never_hides_one() {
    use cyber_app::sidebar::bar_split;
    assert_eq!(bar_split(0, 0), (0.0, 0.0));
    assert_eq!(bar_split(10, 10), (22.0, 0.0));
    let (lit, missed) = bar_split(100, 99);
    assert!(missed >= 3.0, "one miss in a hundred still shows");
    assert_eq!(lit + missed, 22.0);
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
