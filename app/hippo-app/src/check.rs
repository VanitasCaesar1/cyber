//! The Rune check: one screen that draws every custom component of `desktop.md`'s
//! Components table once, on synthetic data, in the real window.
//!
//! The first pull request of the app checks each of them against Rune's drawing API.
//! This screen is that check made repeatable: CI renders it headless in both appearances
//! and a person can open it. The Home screen replaces it when the real data comes.

use rune::{El, col, row, text};

use crate::State;
use crate::tokens::{Tokens, space};
use crate::ui::coverage::{self, Day};
use crate::ui::{dotmatrix, gauge, glass, power, ty};

/// Fourteen days of synthetic sessions: mostly delivered, a few misses, a rule kept on two days.
pub fn synthetic_days() -> Vec<Day> {
    // Sessions per day, and the number of misses among them (placed first, so they show).
    const DAYS: [(usize, usize, bool); 14] = [
        (5, 0, false),
        (7, 0, true),
        (3, 0, false),
        (0, 0, false),
        (9, 1, false),
        (12, 0, false),
        (4, 0, true),
        (6, 0, false),
        (18, 1, false),
        (8, 0, false),
        (2, 0, false),
        (11, 0, true),
        (9, 0, false),
        (6, 0, false),
    ];
    DAYS.iter()
        .map(|&(n, misses, kept_rule)| Day {
            sessions: (0..n).map(|i| i >= misses).collect(),
            kept_rule,
        })
        .collect()
}

/// The check sheet: the lead tile with the coverage field, the tall tile with the gauge and the
/// switch, and a row of small tiles.
pub fn sheet(t: &Tokens, s: &State) -> El {
    let days = synthetic_days();
    let today = days.len() - 1;
    let lead = glass::tile(t)
        .key("tile/coverage")
        .grow(2.0)
        .child(glass::tile_title(
            t,
            "Coverage field",
            Some("14 days"),
            true,
        ))
        .child(coverage::field(
            t,
            &days,
            Some(today),
            230.0,
            "Coverage, 14 days: 99% of sessions got their memory",
        ));
    let tall =
        glass::tile(t)
            .key("tile/gauge")
            .w(260.0)
            .child(glass::tile_title(t, "Repeats avoided", None, false))
            .child(row().w_full().center().child(gauge::gauge(
                t,
                11.0 / 13.0,
                150.0,
                "Repeats avoided, 11 of 13",
            )))
            .child(row().w_full().center().child(power::auto_keep(
                t,
                s.auto_keep,
                |s: &mut State| s.auto_keep = !s.auto_keep,
            )))
            .child(
                row()
                    .w_full()
                    .center()
                    .gap(8.0)
                    .child(glass::chip(t, "Hooks 6 agents", Some(t.ok)))
                    .child(glass::chip(t, "Backup 9 days", Some(t.warn))),
            );
    let numerals = glass::tile(t)
        .key("tile/numerals")
        .grow(1.0)
        .child(glass::tile_title(t, "Dot-matrix", None, false))
        .child(dotmatrix::dotmatrix(t, "212", 5.0, 2.5, t.you_mark))
        .child(dotmatrix::dotmatrix(t, "1.9 KB", 3.0, 1.6, t.text));
    let cards = glass::tile(t)
        .key("tile/cards")
        .grow(1.0)
        .child(glass::tile_title(t, "Sub-card", None, false))
        .child(
            glass::subcard(t)
                .child(
                    text("2 proposed edits to CLAUDE.md")
                        .font(ty::BODY)
                        .color(t.text),
                )
                .child(
                    row()
                        .gap(8.0)
                        .child(glass::capsule_button(t, "review", "Review", true))
                        .child(glass::capsule_button(t, "later", "Not now", false)),
                ),
        );
    let type_ = glass::tile(t)
        .key("tile/type")
        .grow(1.0)
        .child(glass::tile_title(t, "Type", None, false))
        .child(
            text("Run migrations before tests")
                .font(ty::ITEM)
                .color(t.text),
        )
        .child(
            text("1 240 sessions · 99.2%")
                .font(ty::NUMBER)
                .color(t.muted),
        )
        .child(
            text("hippo lessons undo 01JEXAMPLE")
                .font(ty::MONO)
                .color(t.muted),
        );
    col()
        .key("check")
        .w_full()
        .h_full()
        .gap(space::GAP)
        .child(
            row()
                .w_full()
                .grow(1.0)
                .gap(space::GAP)
                .child(lead)
                .child(tall),
        )
        .child(
            row()
                .w_full()
                .h(170.0)
                .gap(space::GAP)
                .child(numerals)
                .child(cards)
                .child(type_),
        )
}
