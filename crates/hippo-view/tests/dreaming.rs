#![allow(clippy::disallowed_methods)] // tests build temporary workspaces

mod common;

use std::fs;

use hippo_core::dream::{self};
use hippo_core::records::Verdict;
use hippo_view::dreaming;
use time::macros::date;

// 2026-11-08 12:00 UTC, in milliseconds; a day is 86,400,000.
const NOON: u64 = 1_794_139_200_000;
const DAY: u64 = 86_400_000;

#[test]
fn runs_from_two_reports_with_missing_ids_and_earlier_changes_by_day() {
    let env = common::env();
    common::note(&env, "brain/a.md", "# A\n");
    let ws = common::workspace(&env);
    let a = common::ulid_at(NOON, 1);
    let b = common::ulid_at(NOON + 1000, 2);
    let c = common::ulid_at(NOON - DAY, 3); // 7 Nov, named by the older report
    let ghost = common::ulid_at(NOON - DAY + 1000, 4); // named, no file
    let early1 = common::ulid_at(NOON - 3 * DAY + 5000, 5); // 5 Nov
    let early2 = common::ulid_at(NOON - 3 * DAY, 6); // 5 Nov, earlier id
    let early3 = common::ulid_at(NOON - 2 * DAY, 7); // 6 Nov
    for id in [a, b, c, early1, early2, early3] {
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
    fs::write(ws.hippo_dir().join("receipts/junk.json"), "{").unwrap();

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
    assert!(newest.missing.is_empty());
    let older = &got.runs[1];
    assert_eq!(ids(&older.changes), [c]);
    assert_eq!(older.missing, [ghost]);

    let days: Vec<_> = got.earlier.iter().map(|(d, _)| *d).collect();
    assert_eq!(days, [date!(2026 - 11 - 06), date!(2026 - 11 - 05)]);
    assert_eq!(ids(&got.earlier[0].1), [early3]);
    assert_eq!(ids(&got.earlier[1].1), [early2, early1]);

    assert_eq!(got.unreadable.len(), 1);
    assert!(got.unreadable[0].0.ends_with("junk.json"));
}

#[test]
fn no_reports_no_changes() {
    let env = common::env();
    let ws = common::workspace(&env);
    let got = dreaming::load(&ws, &dream::history(&ws).unwrap()).unwrap();
    assert!(got.runs.is_empty() && got.earlier.is_empty() && got.unreadable.is_empty());
}
