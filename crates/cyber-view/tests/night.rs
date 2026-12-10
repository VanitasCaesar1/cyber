#![allow(clippy::disallowed_methods)] // tests build temporary workspaces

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

/// Loading Night leaves Morning's repeats figure out and never asks for it:
/// the scan behind it reads every turn in the index. It is filled in by a
/// second step, and only that step runs the computation.
#[test]
fn loading_night_does_not_compute_the_repeats() {
    let env = common::env();
    let ws = common::workspace(&env);
    let cfg = cyber_core::config::Config::load_in(&env.home).unwrap();
    let now = datetime!(2026-11-08 12:00 UTC);
    // An index and a rollup, so the real computation succeeds: were `load`
    // to run it, the figure would be there.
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

    // The second step gives the same Morning as asking up front.
    let mut late = quick;
    late.set_repeats(Some(&report()));
    assert_eq!(late.morning, full.morning);
    late.set_repeats(None);
    assert!(late.morning.repeats.is_none());
}

#[test]
fn a_report_that_cannot_be_computed_shows_no_figure() {
    // A home with no index: the computation fails, and so does nothing show.
    let env = common::env();
    let ws = common::workspace(&env);
    let cfg = cyber_core::config::Config::load_in(&env.home).unwrap();
    assert!(night::repeats(&cfg, &ws, datetime!(2026-11-08 12:00 UTC)).is_none());
}

/// A workspace with two linked notes and no night pass: every model says so
/// plainly. No binary and no demo home, so this runs on every OS.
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
    // No line at rest; each of the two notes has the one link as its own.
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
