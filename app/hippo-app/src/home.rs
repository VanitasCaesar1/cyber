//! Home: the bento grid of `docs/designs/desktop.md`, drawn from [`HomeData`].
//!
//! One lead tile (the status sentence, the coverage field, the repository cards), three small
//! tiles under it (Start block, Needs you, This week) and one tall tile on the right
//! (Learning from, Auto keep, Repeats avoided, the Hooks chip). The app only reads in this
//! stage, so every button that would change something copies the command that does it.

use rune::{El, Tx, col, el, row, text};
use rune_kit::Skeleton;

use crate::State;
use crate::data::{Fix, Headline, HomeData, Need, Tone};
use crate::tokens::{Tokens, space};
use crate::ui::coverage;
use crate::ui::{dotmatrix, gauge, glass, power, ty};

/// How many Needs-you items the tile shows.
const NEEDS_SHOWN: usize = 3;
/// How long a copy button says "Copied".
pub const COPIED_FOR: f64 = 2.0;

/// The command that turns auto keep to the other side, which the switch copies. `hippo config
/// set` only prints the change without `--yes`, so the command carries it.
pub fn auto_keep_command(on: bool) -> String {
    format!(
        "cyber config set auto_keep {} --yes",
        if on { "off" } else { "on" }
    )
}

/// A press that copies `command` and remembers it was this button, so it can say "Copied".
pub fn copier(key: &str, command: String) -> impl Fn(&mut State, &mut Tx) + 'static {
    let key = key.to_owned();
    move |s: &mut State, tx: &mut Tx| {
        tx.copy(command.clone());
        s.copied = Some((key.clone(), std::time::Instant::now()));
    }
}

/// Home's content: the loaded grid, or the grid's shape while it loads.
pub fn screen(t: &Tokens, s: &State) -> El {
    match &s.data {
        Some(d) => loaded(t, s, d),
        None => skeleton(t, s.skeleton),
    }
}

fn copied(s: &State, key: &str) -> bool {
    s.copied
        .as_ref()
        .is_some_and(|(k, at)| k == key && at.elapsed().as_secs_f64() < COPIED_FOR)
}

/// A copy button: "Copy command" (or "Copied"), named for what it copies.
pub(crate) fn copy_button(t: &Tokens, s: &State, key: &str, fix: &Fix, primary: bool) -> El {
    let label = if copied(s, key) {
        "Copied"
    } else {
        "Copy command"
    };
    glass::capsule_button(t, key, label, primary)
        .label(format!("{label}: {}", fix.label))
        .on_press(copier(key, fix.command.clone()))
}

fn loaded(t: &Tokens, s: &State, d: &HomeData) -> El {
    let small = row()
        .key("home/small")
        .w_full()
        .h(176.0)
        .gap(space::GAP)
        .child(start_block(t, d))
        .child(needs_you(t, s, d))
        .child(this_week(t, d));
    row()
        .key("home")
        .w_full()
        .h_full()
        .gap(space::GAP)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .gap(space::GAP)
                .child(lead(t, s, d))
                .child(small),
        )
        .child(tall(t, s, d))
}

// ---------------------------------------------------------------- lead tile

fn lead(t: &Tokens, s: &State, d: &HomeData) -> El {
    let status = &d.status;
    let working = status.headline == Headline::Working;
    let sentence = match (working, d.percent) {
        (true, Some(p)) => row()
            .gap(14.0)
            .center_y()
            .child(dotmatrix::dotmatrix(
                t,
                &format!("{p}%"),
                5.0,
                2.5,
                t.you_mark,
            ))
            .child(
                text("of sessions got their memory")
                    .font(ty::ITEM)
                    .color(t.text),
            ),
        _ => row().child(text(status.second.clone()).font(ty::ITEM).color(t.text)),
    }
    .key("home/sentence")
    .role("status")
    .label(status.second.clone());

    let field = coverage::field(t, &d.days, Some(d.today), 230.0, &d.field_name);
    let caption = if d.eligible == 0 {
        "Sessions show here as they start".to_owned()
    } else {
        let misses = d.eligible - d.covered;
        let sessions = format!(
            "{} session{} in {} days, one dot each.",
            d.eligible,
            plural(d.eligible),
            crate::data::WINDOW_DAYS
        );
        if misses == 0 {
            format!("{sessions} Every one got its memory.")
        } else {
            format!("{sessions} {misses} started without memory.")
        }
    };
    let field_col = col()
        .key("home/field")
        .grow(1.0)
        .min_w(0.0)
        .gap(8.0)
        .child(field)
        .child(text(caption).font(ty::BODY).color(t.muted));

    let mut middle = row().w_full().gap(18.0).items_start().child(field_col);
    if !d.repositories.is_empty() {
        middle = middle.child(repositories(t, d));
    }

    let mut notes = col().grow(1.0).min_w(0.0).gap(3.0);
    if !d.not_measured.is_empty() {
        notes = notes.child(
            text(format!("Not measured: {}", d.not_measured.join(", ")))
                .font(ty::LABEL)
                .color(t.muted),
        );
    }
    if let Some(fix) = &status.fix {
        notes = notes
            .child(text(fix.label.clone()).font(ty::BODY).color(t.text))
            .child(
                text(fix.command.clone())
                    .font(ty::MONO)
                    .color(t.muted)
                    .truncate(),
            );
    }
    let mut foot = row().w_full().gap(12.0).center_y().child(notes);
    if let Some(fix) = &status.fix {
        foot = foot.child(copy_button(t, s, "fix", fix, true));
    }

    glass::tile(t)
        .key("tile/lead")
        .grow(1.0)
        .gap(14.0)
        .child(glass::tile_title(t, &status.first, None, working))
        .child(sentence)
        .child(middle)
        .child(el().grow(1.0))
        .child(foot)
}

/// One card per repository with a session in the window, side by side, scrolling sideways.
fn repositories(t: &Tokens, d: &HomeData) -> El {
    let cards = d.repositories.iter().enumerate().map(|(i, r)| {
        let share = (r.covered * 100)
            .checked_div(r.sessions)
            .map(|p| format!("{p}% covered"))
            .unwrap_or_default();
        glass::subcard(t)
            .key(format!("repo/{i}"))
            .w(170.0)
            .child(text(r.name.clone()).font(ty::LEAD).color(t.text).truncate())
            .child(
                text(format!("{} session{}", r.sessions, plural(r.sessions)))
                    .font(ty::NUMBER)
                    .color(t.muted),
            )
            .child(text(share).font(ty::NUMBER).color(t.muted))
    });
    row()
        .key("home/repositories")
        .role("list")
        .label("Repositories")
        .w(300.0)
        .gap(10.0)
        .scroll_x()
        .children(cards)
}

// -------------------------------------------------------------- small tiles

fn start_block(t: &Tokens, d: &HomeData) -> El {
    let mut tile = glass::tile(t)
        .key("tile/start-block")
        .grow(1.0)
        .min_w(0.0)
        .child(glass::tile_title(t, "Start block", None, false));
    match d.start_block {
        Some(b) => {
            tile = tile
                .child(
                    row().child(
                        glass::subcard(t)
                            .key("start-block/size")
                            .role("group")
                            .label(kb(b.bytes))
                            .child(
                                row()
                                    .gap(8.0)
                                    .items_end()
                                    .child(dotmatrix::dotmatrix(
                                        t,
                                        &format!("{:.1}", b.bytes as f64 / 1024.0),
                                        4.0,
                                        2.0,
                                        t.text,
                                    ))
                                    .child(text("KB").font(ty::ITEM).color(t.muted)),
                            ),
                    ),
                )
                .child(
                    text(format!("Budget {}", kb(b.budget)))
                        .font(ty::BODY)
                        .color(t.muted),
                );
        }
        None => {
            tile = tile.child(
                text(format!(
                    "No start block in {} days",
                    crate::data::WINDOW_DAYS
                ))
                .font(ty::BODY)
                .color(t.muted),
            );
        }
    }
    tile
}

/// "1.9 KB": bytes in kibibytes with one decimal.
pub fn kb(bytes: usize) -> String {
    format!("{:.1} KB", bytes as f64 / 1024.0)
}

fn needs_you(t: &Tokens, s: &State, d: &HomeData) -> El {
    let n = d.needs.len();
    let mut head = row()
        .w_full()
        .center_y()
        .child(glass::tile_title(t, "Needs you", None, false))
        .child(el().grow(1.0));
    if n > 0 {
        head = head
            .child(glass::chip(t, &n.to_string(), Some(t.you_mark)).label(format!("{n} waiting")));
    }
    let mut tile = glass::tile(t)
        .key("tile/needs-you")
        .grow(1.3)
        .min_w(0.0)
        .gap(8.0)
        .child(head);
    if d.needs.is_empty() {
        return tile.child(nothing_needs_you(t));
    }
    for need in d.needs.iter().take(NEEDS_SHOWN) {
        tile = tile.child(need_card(t, s, need));
    }
    if n > NEEDS_SHOWN {
        tile = tile.child(
            text(format!("{} more", n - NEEDS_SHOWN))
                .font(ty::LABEL)
                .color(t.muted),
        );
    }
    tile
}

fn need_card(t: &Tokens, s: &State, need: &Need) -> El {
    let key = format!("need/{}", need.key);
    let mut card = glass::subcard(t)
        .key(key.clone())
        .child(text(need.title.clone()).font(ty::BODY).color(t.text));
    if let Some(fix) = &need.fix {
        card = card.child(row().child(copy_button(t, s, &format!("{key}/copy"), fix, false)));
    }
    card
}

/// The empty tile keeps its frame and shows a faint preview of what would sit there.
fn nothing_needs_you(t: &Tokens) -> El {
    let bar = |w: f32| el().w(w).h(6.0).radius(3.0).fill(t.dot);
    col()
        .key("needs-you/empty")
        .w_full()
        .grow(1.0)
        .center()
        .gap(10.0)
        .child(
            el().w(150.0)
                .h(44.0)
                .radius(space::SUBCARD_RADIUS)
                .border(1.0, t.edge)
                .padding(10.0)
                .gap(6.0)
                .child(bar(96.0))
                .child(bar(60.0)),
        )
        .child(text("Nothing needs you").font(ty::LEAD).color(t.text))
}

fn this_week(t: &Tokens, d: &HomeData) -> El {
    let w = d.week;
    let line = |label: &str, n: usize| {
        row()
            .w_full()
            .center_y()
            .child(text(label.to_owned()).font(ty::BODY).color(t.muted))
            .child(el().grow(1.0))
            .child(text(n.to_string()).font(ty::NUMBER).color(t.text))
            .role("group")
            .label(format!("{label}: {n}"))
    };
    glass::tile(t)
        .key("tile/week")
        .grow(1.0)
        .min_w(0.0)
        .gap(8.0)
        .child(glass::tile_title(t, "This week", None, false))
        .child(line("Kept by Cyber", w.kept_by_hippo))
        .child(line("Kept by you", w.kept_by_you))
        .child(line("Dismissed", w.dismissed))
        .child(line("Waiting", w.waiting))
}

// ---------------------------------------------------------------- tall tile

fn tall(t: &Tokens, s: &State, d: &HomeData) -> El {
    let agents = format!("{} agent{}", d.agents_seen, plural(d.agents_seen));
    let repos = format!(
        "{} repositor{}",
        d.repositories_seen,
        if d.repositories_seen == 1 { "y" } else { "ies" }
    );
    let command = auto_keep_command(d.auto_keep);
    let switch = power::auto_keep(t, d.auto_keep).on_press(copier("auto-keep", command.clone()));
    let hint = if copied(s, "auto-keep") {
        text(format!("Copied: {command}"))
            .font(ty::MONO)
            .color(t.muted)
            .key("auto-keep/copied")
    } else {
        text("").font(ty::MONO)
    };
    let hooks = &d.hooks;
    let (hooks_label, hooks_dot) = match (hooks.found, hooks.tone) {
        (0, _) => ("Hooks: no agent found".to_owned(), t.faint),
        (_, Tone::Ok) => (format!("Hooks {}", count(hooks.with_hook, "agent")), t.ok),
        (_, tone) => (
            format!("Hooks {} of {}", hooks.with_hook, hooks.found),
            if tone == Tone::Warn { t.warn } else { t.bad },
        ),
    };
    glass::tile(t)
        .key("tile/tall")
        .w(260.0)
        .h_full()
        .gap(14.0)
        .child(glass::tile_title(
            t,
            "Learning from",
            Some(&format!("{agents} · {repos}")),
            false,
        ))
        .child(el().grow(1.0))
        .child(row().w_full().center().child(switch))
        .child(row().w_full().center().min_h(16.0).child(hint))
        .child(
            col()
                .w_full()
                .items_center()
                .gap(10.0)
                .child(glass::tile_title(t, "Repeats avoided", None, false))
                .child(gauge::gauge(
                    t,
                    0.0,
                    150.0,
                    "Repeats avoided: not measured yet",
                ))
                .child(text("Not measured yet").font(ty::BODY).color(t.muted)),
        )
        .child(el().grow(1.0))
        .child(
            row()
                .w_full()
                .center()
                .child(glass::chip(t, &hooks_label, Some(hooks_dot))),
        )
}

fn count(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", plural(n))
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

// ----------------------------------------------------------------- loading

/// The grid's shape while the home is read. Bars only show after [`crate::tokens::motion::SKELETON_AFTER`],
/// so a quick read never flashes one; before that the tiles are empty frames.
fn skeleton(t: &Tokens, show: bool) -> El {
    let kit = t.kit();
    let bar = |w: Option<f32>, h: f32| {
        let mut b = Skeleton::new().height(h).radius((h / 2.0).min(12.0));
        if let Some(w) = w {
            b = b.width(w);
        }
        b.build(&kit)
    };
    let tile = |key: &str| glass::tile(t).key(key.to_owned());
    let fill = |tile: El, bars: Vec<El>| {
        if show { tile.children(bars) } else { tile }
    };
    let lead = fill(
        tile("skeleton/lead").grow(1.0),
        vec![
            bar(Some(150.0), 12.0),
            bar(Some(360.0), 26.0),
            bar(None, 150.0),
        ],
    );
    let small = |key: &str| {
        fill(
            tile(key).grow(1.0).min_w(0.0),
            vec![bar(Some(90.0), 12.0), bar(None, 44.0)],
        )
    };
    let tall = fill(
        tile("skeleton/tall").w(260.0).h_full(),
        vec![bar(Some(120.0), 12.0), bar(None, 120.0)],
    );
    row()
        .key("home/loading")
        .w_full()
        .h_full()
        .gap(space::GAP)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .gap(space::GAP)
                .child(lead)
                .child(
                    row()
                        .w_full()
                        .h(176.0)
                        .gap(space::GAP)
                        .child(small("skeleton/a"))
                        .child(small("skeleton/b"))
                        .child(small("skeleton/c")),
                ),
        )
        .child(tall)
}
