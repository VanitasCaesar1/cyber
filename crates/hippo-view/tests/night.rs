#![allow(clippy::disallowed_methods)] // tests build temporary workspaces

mod common;

use std::cell::Cell;

use hippo_core::lessons::repeats::Report;
use hippo_view::night;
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
    let cfg = hippo_core::config::Config::load_in(&env.home).unwrap();
    let now = datetime!(2026-11-08 12:00 UTC);
    // An index and a rollup, so the real computation succeeds: were `load`
    // to run it, the figure would be there.
    let index = hippo_core::index::Index::open(&env.home, true).unwrap();
    hippo_core::rollup::refresh(&env.home, Some(&ws), &index).unwrap();
    drop(index);
    assert!(night::repeats(&cfg, &ws, now).is_some());

    let calls = Cell::new(0);
    let compute = || {
        calls.set(calls.get() + 1);
        Some(report())
    };

    let quick = night::load(&cfg, &ws, now, UtcOffset::UTC).unwrap();
    assert!(quick.morning.repeats.is_none());

    let none = night::load_with(&cfg, &ws, now, UtcOffset::UTC, None).unwrap();
    assert!(none.morning.repeats.is_none());
    assert_eq!(calls.get(), 0, "load_with without a computation asked");

    let full = night::load_with(&cfg, &ws, now, UtcOffset::UTC, Some(&compute)).unwrap();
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
    let cfg = hippo_core::config::Config::load_in(&env.home).unwrap();
    assert!(night::repeats(&cfg, &ws, datetime!(2026-11-08 12:00 UTC)).is_none());
}
