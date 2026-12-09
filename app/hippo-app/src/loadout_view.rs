//! The Loadout: the person's chips on a socket board, and the chosen chip's size against the
//! limits (`docs/designs/chips.md`, `docs/designs/desktop.md`, Loadout). Read-only in this
//! stage: a chip is listed, shown and opened in the person's editor, and nothing here writes.
//!
//! Chips are told apart by name and letter, never by colour, and lime is not used here except
//! on the screen's one primary button.

use rune::{El, Tx, col, el, row, text};

use crate::State;
use crate::home::copy_button;
use crate::loadout::{
    CLAUDE_CODE_LIMIT, ChipRow, Health, LoadoutData, State as ChipState, grouped,
};
use crate::tokens::{Tokens, space};
use crate::ui::{glass, ty};

/// A socket's width: two or three across as the board allows.
const SOCKET_W: f32 = 210.0;

/// The Loadout's content: the board and the detail, the empty state, or the shape while the
/// first read is on its way.
pub fn screen(t: &Tokens, s: &State) -> El {
    let Some(data) = s.data.as_ref().map(|d| &d.loadout) else {
        return skeleton(t, s.skeleton);
    };
    if data.chips.is_empty() {
        return empty(t, s, data);
    }
    let selected = selected(s, data);
    row()
        .key("loadout")
        .w_full()
        .h_full()
        .gap(space::GAP)
        .child(board(t, data, selected))
        .child(detail(t, s, &data.chips[selected]))
}

/// The index of the chip on show: the one the person chose, else the first.
pub fn selected(s: &State, data: &LoadoutData) -> usize {
    s.chip
        .as_ref()
        .and_then(|name| data.chips.iter().position(|c| &c.name == name))
        .unwrap_or(0)
}

// ------------------------------------------------------------------- board

fn board(t: &Tokens, data: &LoadoutData, selected: usize) -> El {
    let n = data.chips.len();
    let sockets = data
        .chips
        .iter()
        .enumerate()
        .map(|(i, c)| socket(t, c, i == selected));
    glass::tile(t)
        .key("tile/loadout/board")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .gap(14.0)
        .child(glass::tile_title(
            t,
            &format!("{n} chip{}", if n == 1 { "" } else { "s" }),
            None,
            false,
        ))
        .child(
            // The sockets wrap inside a scrolling column, so a wrapped line is as tall as its
            // sockets and a long board scrolls.
            col()
                .key("loadout/scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec::default())
                .child(
                    row()
                        .key("loadout/sockets")
                        .role("list")
                        .label("Chips")
                        .w_full()
                        .gap(12.0)
                        .items_start()
                        .flex_wrap()
                        .children(sockets),
                ),
        )
}

/// The letter in an outlined mark, in the text colour: a chip is known by its letter and name.
fn mark(t: &Tokens, letter: char) -> El {
    row()
        .size(26.0, 26.0)
        .center()
        .radius(8.0)
        .border(1.0, t.edge_strong)
        .a11y_hidden()
        .child(text(letter.to_string()).font(ty::LEAD).color(t.text))
}

fn socket(t: &Tokens, c: &ChipRow, selected: bool) -> El {
    let name = c.name.clone();
    let fraction = fraction_text(c.bytes, crate::loadout::CAP_BYTES, "B");
    let mut e = col()
        .key(format!("loadout/socket/{}", c.name))
        .role("button")
        .label(format!("{}: {fraction}, {}", c.name, c.state.words()))
        .a11y_selected(selected)
        .focusable(true)
        .hit()
        .w(SOCKET_W)
        .padding(14.0)
        .gap(6.0)
        .radius(space::SUBCARD_RADIUS)
        .continuous_corners()
        .border(1.0, t.edge)
        .hover_fill(t.glass_raised[0].alpha(0.5))
        .press_scale(0.99)
        .focus_ring(2.0, 0.0, t.you_mark)
        .on_press(move |s: &mut State| s.chip = Some(name.clone()))
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(mark(t, c.letter))
                .child(text(c.name.clone()).font(ty::LEAD).color(t.text).truncate()),
        )
        .child(
            text(c.heading.clone().unwrap_or_default())
                .font(ty::BODY)
                .color(t.muted)
                .truncate()
                .min_h(18.0),
        )
        .child(text(fraction).font(ty::NUMBER).color(t.text))
        .child(state_line(t, c));
    if selected {
        e = e.fill(t.glass_raised[0]).border(1.0, t.edge_strong);
    }
    e
}

/// The state in words, with its dot: ok for a chip that fits, bad for one no agent is given.
fn state_line(t: &Tokens, c: &ChipRow) -> El {
    let dot = match (&c.state, c.cap_health(), c.claude_health()) {
        (ChipState::Fits, Health::Near, _) | (ChipState::Fits, _, Some(Health::Near)) => t.warn,
        (ChipState::Fits, _, _) => t.ok,
        _ => t.bad,
    };
    row()
        .gap(6.0)
        .center_y()
        .child(el().size(6.0, 6.0).radius(3.0).fill(dot))
        .child(
            text(c.state.words().to_uppercase())
                .font(ty::TITLE)
                .color(t.muted),
        )
}

// ------------------------------------------------------------------ detail

fn detail(t: &Tokens, s: &State, c: &ChipRow) -> El {
    let open_path = c.path.clone();
    let open = glass::capsule_button(t, "loadout/open", "Open in editor", true).on_press(
        move |s: &mut State, tx: &mut Tx| {
            // Looked at again now: the file may have been swapped for a link since the read.
            s.loadout_problem = if crate::loadout::is_regular_file(&open_path) {
                tx.open_path(&open_path)
                    .err()
                    .map(|e| format!("Can't open the chip: {e}"))
            } else {
                Some("Not opened: the chip is not a plain file.".to_owned())
            };
        },
    );
    let mut limits = col().key("loadout/limits").w_full().gap(10.0).child(limit(
        t,
        "loadout/limit/cap",
        "Cap",
        c.bytes,
        crate::loadout::CAP_BYTES,
        "B",
        c.cap_health(),
    ));
    if let (Some(chars), Some(health)) = (c.delivered_chars, c.claude_health()) {
        limits = limits.child(limit(
            t,
            "loadout/limit/claude-code",
            "Claude Code, hook output",
            chars as u64,
            CLAUDE_CODE_LIMIT as u64,
            "characters",
            health,
        ));
    }
    let mut tile = glass::tile(t)
        .key(format!("tile/loadout/{}", c.name))
        .w(340.0)
        .h_full()
        .gap(14.0)
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(mark(t, c.letter))
                .child(
                    text(c.name.clone())
                        .font(ty::ITEM)
                        .color(t.text)
                        .truncate()
                        .role("heading")
                        .level(2),
                ),
        );
    if let Some(h) = &c.heading {
        tile = tile.child(text(h.clone()).font(ty::BODY).color(t.muted));
    }
    tile = tile.child(limits).child(
        row()
            .key("loadout/state")
            .role("status")
            .label(c.state.words())
            .gap(6.0)
            .child(text(c.state.words()).font(ty::LEAD).color(t.text)),
    );
    if let Some(why) = state_help(&c.state) {
        tile = tile.child(text(why).font(ty::BODY).color(t.muted));
    }
    tile = tile.child(el().grow(1.0));
    if c.can_open {
        tile = tile.child(row().w_full().child(open));
    }
    if let Some(p) = &s.loadout_problem {
        tile = tile.child(
            text(p.clone())
                .font(ty::BODY)
                .color(t.bad)
                .key("loadout/problem"),
        );
    }
    tile
}

/// One line on what to do about a chip no agent is given, naming the file to fix.
fn state_help(state: &ChipState) -> Option<&'static str> {
    match state {
        ChipState::Fits => None,
        ChipState::OverCap => Some("hippo delivers it to no agent. Shorten the file."),
        ChipState::Empty => Some("Write the chip into the file."),
        ChipState::Unreadable(_) => Some("Make it a plain UTF-8 text file you can read."),
        ChipState::BadName => Some(
            "Rename it: lower case letters, digits and hyphens, starting with a letter, at most 32.",
        ),
    }
}

/// `used / limit unit` with a dot for how full it is; the words say it too.
fn limit(
    t: &Tokens,
    key: &str,
    name: &str,
    used: u64,
    limit: u64,
    unit: &str,
    health: Health,
) -> El {
    let (dot, word) = match health {
        Health::Ok => (None, ""),
        Health::Near => (Some(t.warn), "near"),
        Health::Over => (Some(t.bad), "over"),
    };
    let fraction = fraction_text(used, limit, unit);
    let label = if word.is_empty() {
        format!("{name}: {fraction}")
    } else {
        format!("{name}: {fraction}, {word}")
    };
    let mut value = row().gap(8.0).center_y();
    if let Some(d) = dot {
        value = value.child(el().size(6.0, 6.0).radius(3.0).fill(d));
    }
    value = value.child(text(fraction).font(ty::NUMBER).color(t.text));
    if !word.is_empty() {
        value = value.child(text(word.to_owned()).font(ty::LABEL).color(t.muted));
    }
    col()
        .key(key.to_owned())
        .role("group")
        .label(label)
        .gap(2.0)
        .child(text(name.to_owned()).font(ty::BODY).color(t.muted))
        .child(value)
}

/// `3 412 / 9 000 B`.
pub fn fraction_text(used: u64, limit: u64, unit: &str) -> String {
    format!("{} / {} {unit}", grouped(used), grouped(limit))
}

// ------------------------------------------------------------- empty, loading

/// No chips folder, or no chip in it: the board keeps its frame and shows three faint sockets,
/// a headline that invites, one sentence and the one action that does the job.
fn empty(t: &Tokens, s: &State, data: &LoadoutData) -> El {
    let faint = |name: &str, letter: char, key: &str| {
        row()
            .key(key.to_owned())
            .a11y_hidden()
            .w(150.0)
            .gap(10.0)
            .padding(12.0)
            .center_y()
            .radius(space::SUBCARD_RADIUS)
            .continuous_corners()
            .border(1.0, t.edge)
            .child(
                row()
                    .size(22.0, 22.0)
                    .center()
                    .radius(7.0)
                    .border(1.0, t.edge)
                    .child(text(letter.to_string()).font(ty::LABEL).color(t.faint)),
            )
            .child(text(name.to_owned()).font(ty::BODY).color(t.faint))
    };
    let mut body = col()
        .key("loadout/empty")
        .w_full()
        .grow(1.0)
        .center()
        .gap(12.0)
        .child(
            row()
                .gap(12.0)
                .child(faint("craft", 'C', "loadout/faint/1"))
                .child(faint("architect", 'A', "loadout/faint/2"))
                .child(faint("ops", 'O', "loadout/faint/3")),
        )
        .child(
            text("Split your instructions by work")
                .font(ty::ITEM)
                .color(t.text)
                .role("heading")
                .level(2),
        )
        .child(
            text("A chip holds the instructions for one kind of work; each session gets one.")
                .font(ty::BODY)
                .color(t.muted),
        );
    body = match &data.create {
        Some(fix) => body.child(copy_button(t, s, "loadout/empty/copy", fix, true)),
        None => body.child(row().child(open_folder(t, &data.folder))),
    };
    glass::tile(t)
        .key("tile/loadout/empty")
        .w_full()
        .h_full()
        .gap(14.0)
        .child(glass::tile_title(t, "0 chips", None, false))
        .child(body)
}

/// The folder exists and holds no chip: the action is to open it and add one.
fn open_folder(t: &Tokens, folder: &std::path::Path) -> El {
    let path = folder.to_path_buf();
    glass::capsule_button(t, "loadout/open-folder", "Open the chips folder", true).on_press(
        move |s: &mut State, tx: &mut Tx| {
            s.loadout_problem = tx
                .open_path(&path)
                .err()
                .map(|e| format!("Can't open the folder: {e}"));
        },
    )
}

/// The board's frame while the home is read; bars only after the delay.
fn skeleton(t: &Tokens, show: bool) -> El {
    let kit = t.kit();
    let mut tile = glass::tile(t)
        .key("loadout/loading")
        .w_full()
        .h_full()
        .gap(14.0);
    if show {
        let bar = |w: f32, h: f32| {
            rune_kit::Skeleton::new()
                .height(h)
                .radius((h / 2.0).min(12.0))
                .width(w)
                .build(&kit)
        };
        tile = tile.child(bar(90.0, 12.0)).child(
            row()
                .gap(12.0)
                .child(bar(SOCKET_W, 110.0))
                .child(bar(SOCKET_W, 110.0)),
        );
    }
    tile
}
