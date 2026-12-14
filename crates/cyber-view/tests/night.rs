#![allow(clippy::disallowed_methods)]

mod common;

use std::cell::Cell;

use cyber_core::lessons::repeats::Report;
use cyber_view::delivery::Delivery;
use cyber_view::night;
use time::macros::datetime;
use time::UtcOffset;

fn report() -> Report {
    Report {
        weeks: Vec::new(),
        breakdown: Vec::new(),
        covered_from: None,
        backfilled: true,
    }
}

#[test]
fn loading_night_does_not_compute_the_repeats() {
    let env = common::env();
    let ws = common::workspace(&env);
    let cfg = cyber_core::config::Config::load_in(&env.home).unwrap();
    let now = datetime!(2026-11-08 12:00 UTC);
    let index = cyber_core::index::Index::open(&env.home, true).unwrap();
    cyber_core::rollup::refresh(&env.home, Some(&ws), &index).unwrap();
    drop(index);
    assert!(night::repeats(&cfg, &ws, now).is_some());

    let calls = Cell::new(0);
    let compute = || {
        calls.set(calls.get() + 1);
        Some(report())
    };

    let quick = night::load(&cfg, &ws, now, UtcOffset::UTC, &Delivery::default()).unwrap();
    assert!(quick.morning.repeats.is_none());

    let none =
        night::load_with(&cfg, &ws, now, UtcOffset::UTC, &Delivery::default(), None).unwrap();
    assert!(none.morning.repeats.is_none());
    assert_eq!(calls.get(), 0, "load_with without a computation asked");

    let full = night::load_with(
        &cfg,
        &ws,
        now,
        UtcOffset::UTC,
        &Delivery::default(),
        Some(&compute),
    )
    .unwrap();
    assert_eq!(calls.get(), 1);
    assert!(full.morning.repeats.is_some());

    let mut late = quick;
    late.set_repeats(Some(&report()));
    assert_eq!(late.morning, full.morning);
    late.set_repeats(None);
    assert!(late.morning.repeats.is_none());
}

#[test]
fn a_report_that_cannot_be_computed_shows_no_figure() {
    let env = common::env();
    let ws = common::workspace(&env);
    let cfg = cyber_core::config::Config::load_in(&env.home).unwrap();
    assert!(night::repeats(&cfg, &ws, datetime!(2026-11-08 12:00 UTC)).is_none());
}

#[test]
fn an_empty_workspace_says_no_pass_has_run() {
    let env = common::env();
    common::note(
        &env,
        "brain/START HERE.md",
        "# Start here\n\nRead [[Other]].\n",
    );
    common::note(&env, "brain/Other.md", "# Other\n\nThe other note.\n");
    let ws = common::workspace(&env);
    let cfg = cyber_core::config::Config::load_in(&env.home).unwrap();
    let now = datetime!(2026-11-08 12:00 UTC);
    let night = night::load(&cfg, &ws, now, UtcOffset::UTC, &Delivery::default()).unwrap();

    let m = serde_json::to_value(&night.morning).unwrap();
    assert_eq!(m["headline"], "cyber has not run a night pass yet");
    assert!(m["pass"].is_null());
    assert_eq!(m["figures"]["rules_waiting"], 0);

    let map = serde_json::to_value(&night.map).unwrap();
    assert_eq!(map["notes"].as_array().unwrap().len(), 2);
    assert_eq!(map["edges"].as_array().unwrap().len(), 1);
    assert_eq!(map["mid"]["cards"].as_array().unwrap().len(), 2);
    let focus = map["mid"]["focus"].as_array().unwrap();
    assert_eq!(focus.len(), 2);
    assert!(focus.iter().all(|f| f[1].as_array().unwrap().len() == 1));

    let history = cyber_core::dream::history(&ws).unwrap();
    let panel = night::note::build(
        &night::note::Inputs {
            ws: &ws,
            map: &night.map,
            history: Some(&history),
            lessons: &[],
            rollup: None,
            now,
            offset: UtcOffset::UTC,
        },
        std::path::Path::new("brain/Other.md"),
    )
    .unwrap();
    let panel = serde_json::to_value(&panel).unwrap();
    assert_eq!(panel["title"], "Other");
    assert_eq!(panel["links_in"][0][1], "Start here");

    let g = night.guard(&|_| false, now, UtcOffset::UTC);
    assert_eq!(
        serde_json::to_value(&g).unwrap()["headline"],
        "Nothing to look at"
    );
}

fn kept_machine_lesson(home: &std::path::Path, text: &str) -> ulid::Ulid {
    let id = ulid::Ulid::generate();
    let lesson: cyber_core::lessons::Lesson = serde_json::from_value(serde_json::json!({
        "id": id.to_string(),
        "kind": "correction",
        "key": "k",
        "title": "Use pnpm",
        "rule": text,
        "target": null,
        "evidence": [],
        "seen": {"sessions": 3, "profiles": [], "first": "2026-11-10T10:00:00Z", "last": "2026-11-10T10:00:00Z"},
        "status": "kept",
        "closed_sessions": 0,
        "created": "2026-11-10T10:00:00Z",
        "updated": "2026-11-10T10:00:00Z",
        "scope": "machine"
    }))
    .unwrap();
    lesson.save(home).unwrap();
    id
}

#[test]
fn the_morning_lists_rules_waiting_for_a_fleet_answer_and_is_unchanged_without_marks() {
    use cyber_core::fleet::marks;
    let env = common::env();
    let ws = common::workspace(&env);
    let cfg = cyber_core::config::Config::load_in(&env.home).unwrap();
    let now = datetime!(2026-12-12 12:00 UTC);
    drop(cyber_core::index::Index::open(&env.home, true).unwrap());

    let plain = night::load(&cfg, &ws, now, UtcOffset::UTC, &Delivery::default()).unwrap();
    assert!(plain.morning.pending.is_empty());
    assert!(plain.morning.pending_note.is_none());

    let id = kept_machine_lesson(&env.home, "Use pnpm, never npm.");
    marks::Marks::minted().save(&env.home).unwrap();
    marks::record_undecided(
        &env.home,
        &marks::lesson_key(id),
        now - time::Duration::days(3),
    )
    .unwrap();
    let waiting = night::load(&cfg, &ws, now, UtcOffset::UTC, &Delivery::default()).unwrap();
    let pending = &waiting.morning.pending;
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].key, marks::lesson_key(id));
    assert_eq!(pending[0].days_waited, 3);
    assert_eq!(pending[0].unattended_matches, None);
    assert_eq!(pending[0].words, "waiting 3 days");
    assert_eq!(
        waiting.morning.pending_note.as_deref(),
        Some("These stay on this machine until you decide. Run cyber fleet mark <id> --fleet to send one to the fleet, or --this-machine to keep it here.")
    );
}
