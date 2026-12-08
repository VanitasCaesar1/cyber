#![allow(clippy::disallowed_methods)] // tests build temporary workspaces

mod common;

use hippo_core::dream::{self};
use hippo_core::records::Verdict;
use hippo_view::dreaming;
use time::macros::date;

// 2026-11-08 12:00 UTC, in milliseconds; a day is 86,400,000.
const NOON: u64 = 1_794_139_200_000;
const DAY: u64 = 86_400_000;

#[test]
fn runs_from_two_reports_with_a_missing_id() {
    let env = common::env();
    common::note(&env, "brain/a.md", "# A\n");
    let ws = common::workspace(&env);
    let a = common::ulid_at(NOON, 1);
    let b = common::ulid_at(NOON + 1000, 2);
    let c = common::ulid_at(NOON - DAY, 3); // 7 Nov, named by the older report
    let ghost = common::ulid_at(NOON - DAY + 1000, 4); // named, no file
    for id in [a, b, c] {
        common::proposal(&ws, id, "brain/a.md", "old", "new", &[]);
    }
    common::receipt(
        &ws,
        common::ulid_at(NOON + 2000, 9),
        a,
        Verdict::Reject,
        None,
    );
    common::report(&ws, "2026-11-08", &[a, b]);
    common::report(&ws, "2026-11-07", &[c, ghost]);

    let history = dream::history(&ws).unwrap();
    let got = dreaming::load(&ws, &history).unwrap();

    assert_eq!(got.runs.len(), 2);
    let newest = &got.runs[0];
    assert_eq!(
        newest.report.record.as_ref().unwrap().status.date,
        date!(2026 - 11 - 08)
    );
    let ids = |changes: &[dream::Change]| changes.iter().map(|c| c.proposal_id).collect::<Vec<_>>();
    assert_eq!(ids(&newest.changes), [a, b]);
    assert_eq!(newest.changes[0].receipts.len(), 1);
    // An id with no proposal file is left out.
    assert_eq!(ids(&got.runs[1].changes), [c]);
}

#[test]
fn no_reports_no_changes() {
    let env = common::env();
    let ws = common::workspace(&env);
    let got = dreaming::load(&ws, &dream::history(&ws).unwrap()).unwrap();
    assert!(got.runs.is_empty());
}
