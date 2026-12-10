//! The Loadout: the person's chips on a socket board, and the chosen chip's editor
//! (`docs/designs/chips.md`, `docs/designs/desktop.md`, Loadout). The editor is Rune's multi-line
//! text input; a chip it can't hold (over 64 KiB, not a plain file) shows the read-only view with
//! **Open in editor**, which is also what the Loadout falls back to if the editor were not there.
//! Nothing in this file writes: Save and Undo open the confirmation sheets (`loadout_sheet.rs`).
//!
//! Chips are told apart by name, glyph and letter, never by colour, and the bright accent is not used here
//! except on the screen's one primary button.

use rune::{El, TextEdit, Tx, col, el, row, text, text_input};

use crate::State;
use crate::home::copy_button;
use crate::loadout::{ChipRow, Health, LoadoutData, State as ChipState, grouped, socket_state};
use crate::loadout_edit::{self, Editor, Mode, NewChip};
use crate::tokens::{Tokens, space};
use crate::ui::chip_mark;
use crate::ui::{console, ty};

/// A socket's width: two or three across as the board allows.
const SOCKET_W: f32 = 210.0;
/// The editor's width: room for a chip's lines and its three buttons.
const DETAIL_W: f32 = 460.0;

/// Pins the closure type `El::on_edit_opt` needs, so Rust ties the returned borrow to the state.
fn edit_access<F: for<'a> Fn(&'a mut State) -> Option<&'a mut TextEdit> + 'static>(f: F) -> F {
    f
}

/// The Loadout's content: the board and the detail, the empty state, or the shape while the
/// first read is on its way.
pub fn screen(t: &Tokens, s: &State) -> El {
    let Some(data) = s.data.as_ref().map(|d| &d.loadout) else {
        return skeleton(t, s.skeleton);
    };
    let rows = s.board();
    if rows.is_empty() && s.new_chip.is_none() {
        return empty(t, s, data);
    }
    let at = selected(s, &rows);
    let detail = match (&s.new_chip, rows.get(at)) {
        (Some(new), _) => new_chip_form(t, s, new),
        (None, Some(chip)) => detail(t, s, chip),
        (None, None) => skeleton(t, false),
    };
    row()
        .key("loadout")
        .w_full()
        .h_full()
        .gap(space::GAP)
        .child(board(t, s, &rows, at))
        .child(detail)
}

/// The index of the chip on show: the one the person chose, else the first.
pub fn selected(s: &State, rows: &[ChipRow]) -> usize {
    s.chip
        .as_ref()
        .and_then(|name| rows.iter().position(|c| &c.name == name))
        .unwrap_or(0)
}

// ------------------------------------------------------------------- board

fn board(t: &Tokens, s: &State, rows: &[ChipRow], selected: usize) -> El {
    let n = rows.len();
    let naming = s.new_chip.is_some();
    let sockets = rows
        .iter()
        .enumerate()
        .map(|(i, c)| socket(t, c, s.editor(&c.name), i == selected && !naming));
    console::panel(t)
        .key("tile/loadout/board")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .gap(14.0)
        .child(console::panel_title(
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
                        .children(sockets)
                        .child(new_socket(t, naming)),
                ),
        )
}

/// The empty socket that makes a new chip: a dashed edge, nothing written until Save.
fn new_socket(t: &Tokens, naming: bool) -> El {
    let mut e = row()
        .key("loadout/new")
        .role("button")
        .label("New chip")
        .focusable(true)
        .hit()
        .w(SOCKET_W)
        .h(112.0)
        .center()
        .gap(8.0)
        .border(1.0, t.edge_strong)
        .border_dash(5.0, 4.0)
        .hover_fill(t.raised.alpha(0.35))
        .press_scale(0.99)
        .focus_ring(2.0, 0.0, t.bright)
        .on_press(|s: &mut State| s.start_new_chip())
        .child(text("+").font(ty::ITEM).color(t.muted).a11y_hidden())
        .child(
            text("NEW CHIP")
                .font(ty::TITLE)
                .color(t.muted)
                .a11y_hidden(),
        );
    if naming {
        e = e.fill(t.raised);
    }
    e
}

fn socket(t: &Tokens, c: &ChipRow, editor: Option<&Editor>, selected: bool) -> El {
    let name = c.name.clone();
    let state = socket_state(&c.state, editor);
    let fraction = fraction_text(c.bytes, crate::loadout::CAP_BYTES, "B");
    let mut e = col()
        .key(format!("loadout/socket/{}", c.name))
        .role("button")
        .label(format!("{}: {fraction}, {}", c.name, state.words()))
        .a11y_selected(selected)
        .focusable(true)
        .hit()
        .w(SOCKET_W)
        .padding(14.0)
        .gap(6.0)
        .border(1.0, t.edge)
        .hover_fill(t.raised.alpha(0.5))
        .press_scale(0.99)
        .focus_ring(2.0, 0.0, t.bright)
        .on_press(move |s: &mut State| s.select_chip(&name))
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(chip_mark::mark(t, &c.name, c.letter))
                .child(text(c.name.clone()).font(ty::LEAD).color(t.text).truncate()),
        )
        .child(
            text(c.heading.clone().unwrap_or_default())
                .font(ty::BODY)
                .color(t.muted)
                .truncate()
                .min_h(18.0),
        )
        .child(size_meter(t, c))
        .child(state_line(t, c, &state));
    if selected {
        // Selection is never a fill alone: the bar on the leading edge says it.
        e = e
            .fill(t.raised)
            .border(1.0, t.edge_strong)
            .child(console::leading_bar(t));
    }
    e
}

/// A socket's size against the cap: a tick meter with its number beside it ("8 963 B"), and a warn
/// dot after the number when the chip is past the cap, where the scale becomes the size
/// (`console::Ticks::of`). The full "8 963 / 9 000 B" is the socket's accessible name.
fn size_meter(t: &Tokens, c: &ChipRow) -> El {
    let ticks = console::Ticks::of(c.bytes as f64, crate::loadout::CAP_BYTES as f64);
    console::meter_row(
        t,
        &format!("loadout/socket/{}/meter", c.name),
        &format!(
            "Size, {}",
            fraction_text(c.bytes, crate::loadout::CAP_BYTES, "B")
        ),
        &format!("{} B", grouped(c.bytes)),
        ticks,
    )
}

/// The state in words, with its dot: ok for a chip that fits, warn near the cap or when the file
/// changed under unsaved text, none for unsaved, bad for one no agent is given.
fn state_line(t: &Tokens, c: &ChipRow, state: &ChipState) -> El {
    let dot = match (state, c.cap_health()) {
        (ChipState::Fits, Health::Near) => Some(t.warn),
        (ChipState::Fits, _) => Some(t.ok),
        (ChipState::Unsaved, _) => None,
        (ChipState::ChangedOnDisk, _) => Some(t.warn),
        _ => Some(t.bad),
    };
    let mut line = row().gap(6.0).center_y();
    if let Some(d) = dot {
        line = line.child(el().size(6.0, 6.0).radius(3.0).fill(d));
    }
    line.child(
        text(state.words().to_uppercase())
            .font(ty::TITLE)
            .color(t.muted),
    )
}

// ------------------------------------------------------------------ detail

/// The chosen chip: its editor, or the read-only view when the editor can't hold it.
fn detail(t: &Tokens, s: &State, c: &ChipRow) -> El {
    match s.editor(&c.name) {
        Some(ed) if ed.is_edit() => editor(t, s, c, ed),
        other => read_only(t, s, c, other.and_then(|e| why_read_only(e))),
    }
}

fn why_read_only(e: &Editor) -> Option<&str> {
    match &e.mode {
        Mode::ReadOnly(why) => Some(why),
        Mode::Edit => None,
    }
}

/// The tile's top row: the mark, the name, and what is unsaved.
fn title_row(t: &Tokens, c: &ChipRow, status: Option<&ChipState>) -> El {
    let mut head = row()
        .w_full()
        .gap(10.0)
        .center_y()
        .child(chip_mark::mark(t, &c.name, c.letter))
        .child(
            text(c.name.clone())
                .font(ty::ITEM)
                .color(t.text)
                .truncate()
                .role("heading")
                .level(2),
        )
        .child(el().grow(1.0));
    if let Some(state) = status {
        head = head.child(
            text(state.words().to_uppercase())
                .key("loadout/editor/status")
                .font(ty::TITLE)
                .color(t.muted),
        );
    }
    head
}

fn detail_tile(t: &Tokens, c: &ChipRow) -> El {
    console::panel(t)
        .key(format!("tile/loadout/{}", c.name))
        .w(DETAIL_W)
        .h_full()
        .gap(12.0)
}

/// The links under the buttons: the file in the person's editor, the folder in Finder.
fn file_links(t: &Tokens, c: &ChipRow, folder: &std::path::Path) -> El {
    let mut links = row().w_full().gap(8.0);
    if c.can_open {
        let open_path = c.path.clone();
        links = links.child(
            console::button(t, "loadout/open", "Open in editor", false).on_press(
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
            ),
        );
    }
    let folder = folder.to_path_buf();
    links.child(
        console::button(t, "loadout/finder", "Show in Finder", false).on_press(
            move |s: &mut State, tx: &mut Tx| {
                s.loadout_problem = tx
                    .open_path(&folder)
                    .err()
                    .map(|e| format!("Can't open the folder: {e}"));
            },
        ),
    )
}

fn problem_line(t: &Tokens, s: &State) -> Option<El> {
    s.loadout_problem.as_ref().map(|p| {
        text(p.clone())
            .font(ty::BODY)
            .color(t.bad)
            .key("loadout/problem")
    })
}

/// The editor: the text's own size against the cap, the text, and the buttons.
fn editor(t: &Tokens, s: &State, c: &ChipRow, ed: &Editor) -> El {
    let name = c.name.clone();
    let state = socket_state(&c.state, Some(ed));
    let size = ed.size();
    let verdict = ed.verdict();
    let refused = s.person.why_not();
    // What stops Save, in a sentence: an agent or no window, a text that can't be written (over
    // the cap, with or without a change), or nothing yet to save in a new chip.
    let why = refused
        .clone()
        .or_else(|| ed.fit().why())
        .or_else(|| verdict.why().filter(|_| ed.is_new()));
    let can_save =
        refused.is_none() && verdict == loadout_edit::Verdict::Ready && !ed.changed_on_disk;

    let status = matches!(state, ChipState::Unsaved | ChipState::ChangedOnDisk).then_some(&state);
    let mut tile = detail_tile(t, c)
        .child(title_row(t, c, status))
        .child(limit(
            t,
            "loadout/limit/cap",
            "Cap",
            size,
            crate::loadout::CAP_BYTES,
            "B",
            crate::loadout::health(size, crate::loadout::CAP_BYTES),
        ));

    if ed.changed_on_disk {
        let mine = ed.edit.text.clone();
        tile = tile.child(
            col()
                .key("loadout/editor/changed")
                .role("alert")
                .w_full()
                .gap(8.0)
                .padding(12.0)
                .border(1.0, t.edge_strong)
                .child(
                    text(format!(
                        "{} changed on disk since you opened it. Saving is off until you reload; nothing is merged.",
                        ed.name
                    ))
                    .font(ty::BODY)
                    .color(t.text)
                    .wrap()
                    .w_full(),
                )
                .child(
                    row()
                        .gap(8.0)
                        .child(
                            console::button(t, "loadout/editor/reload", "Reload", false)
                                .on_press(|s: &mut State| s.reload_editor()),
                        )
                        .child(
                            console::button(
                                t,
                                "loadout/editor/copy-mine",
                                "Copy my text",
                                false,
                            )
                            .on_press(move |tx: &mut Tx| tx.copy(mine.clone())),
                        ),
                ),
        );
    }

    let field = text_input(&ed.edit, ty::MONO)
        .key("loadout/editor/input")
        .label(format!("Chip text: {}", ed.name))
        .color(t.text)
        .placeholder("The instructions for this kind of work", t.faint)
        .return_inserts_newline(true)
        .w_full()
        .min_h(240.0)
        .on_edit_opt(edit_access(move |s: &mut State| {
            s.editor_mut(&name).map(|e| &mut e.edit)
        }));
    tile = tile.child(
        col()
            .key("loadout/editor/box")
            .w_full()
            .grow(1.0)
            .min_h(120.0)
            .padding(12.0)
            .border(1.0, t.edge)
            .fill(t.well)
            .scroll(rune::ScrollSpec::default())
            .child(field),
    );

    if let Some(why) = why {
        tile = tile.child(
            text(why)
                .key("loadout/editor/why")
                .font(ty::BODY)
                .color(t.muted)
                .wrap()
                .w_full(),
        );
    }
    if let Some(note) = &ed.note {
        tile = tile.child(
            text(note.clone())
                .key("loadout/editor/note")
                .font(ty::BODY)
                .color(t.bad)
                .wrap()
                .w_full(),
        );
    }

    let mut buttons = row().key("loadout/editor/buttons").w_full().gap(8.0);
    if ed.undo.is_some() && refused.is_none() {
        let undo_name = ed.name.clone();
        buttons = buttons.child(
            console::button(t, "loadout/editor/undo", "Undo last save", false)
                .on_press(move |s: &mut State| s.open_undo_sheet(&undo_name)),
        );
    }
    if ed.dirty() || ed.is_new() {
        buttons = buttons.child(
            console::button(t, "loadout/editor/revert", "Revert", false)
                .on_press(|s: &mut State| s.revert()),
        );
    }
    let mut save =
        console::button_enabled(t, "loadout/editor/save", "Save ⌘S", true, can_save).label("Save");
    if can_save {
        save = save.on_press(|s: &mut State| s.open_save_sheet());
    }
    tile = tile
        .child(
            row()
                .w_full()
                .child(el().grow(1.0))
                .child(buttons.child(save)),
        )
        .child(file_links(t, c, &folder_of(c)));
    if let Some(p) = problem_line(t, s) {
        tile = tile.child(p);
    }
    tile
}

/// The chips folder: the one a chip's file is in.
fn folder_of(c: &ChipRow) -> std::path::PathBuf {
    c.path
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_default()
}

/// The read-only view: the chip's size and state, with **Open in editor**. What a chip the editor
/// can't hold shows (over 64 KiB, not a plain file, a bad name), and what the Loadout falls back
/// to when the editor is not there.
fn read_only(t: &Tokens, s: &State, c: &ChipRow, why: Option<&str>) -> El {
    let limits = col().key("loadout/limits").w_full().gap(10.0).child(limit(
        t,
        "loadout/limit/cap",
        "Cap",
        c.bytes,
        crate::loadout::CAP_BYTES,
        "B",
        c.cap_health(),
    ));
    let mut tile = detail_tile(t, c).child(title_row(t, c, None));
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
    if let Some(why) = why {
        tile = tile.child(
            text(why.to_owned())
                .key("loadout/readonly")
                .font(ty::BODY)
                .color(t.muted)
                .wrap()
                .w_full(),
        );
    }
    if let Some(help) = state_help(&c.state) {
        tile = tile.child(text(help).font(ty::BODY).color(t.muted));
    }
    tile = tile.child(el().grow(1.0));
    tile = tile.child(file_links(t, c, &folder_of(c)));
    if let Some(p) = problem_line(t, s) {
        tile = tile.child(p);
    }
    tile
}

// --------------------------------------------------------------- new chip

/// The name of a new chip, checked against chips.md's pattern as the person types. Nothing is
/// written until Save.
fn new_chip_form(t: &Tokens, s: &State, new: &NewChip) -> El {
    let taken: Vec<String> = s.board().iter().map(|r| r.name.clone()).collect();
    let typed = new.name.text.trim().to_owned();
    let problem = loadout_edit::name_problem(&typed, &taken);
    let ready = problem.is_none();
    let (dot, line) = match (&problem, typed.is_empty()) {
        (None, _) => (Some(t.ok), "That name is free.".to_owned()),
        (Some(p), true) => (None, p.clone()),
        (Some(p), false) => (Some(t.bad), p.clone()),
    };
    let rule = "Lower case letters, digits and hyphens, starting with a letter, at most 32.";
    let field = text_input(&new.name, ty::LEAD)
        .key("loadout/new/name")
        .label("Chip name")
        .color(t.text)
        .placeholder("craft", t.faint)
        .single_line()
        .autofocus()
        .w_full()
        .on_edit_opt(edit_access(|s: &mut State| {
            s.new_chip.as_mut().map(|n| &mut n.name)
        }))
        .on_submit(|s: &mut State, _: &mut Tx| s.submit_new_chip());
    let mut state_row = row().key("loadout/new/check").gap(6.0).center_y();
    if let Some(d) = dot {
        state_row = state_row.child(el().size(6.0, 6.0).radius(3.0).fill(d));
    }
    state_row = state_row.child(text(line).font(ty::BODY).color(t.muted).wrap());
    let mut start = console::button_enabled(t, "loadout/new/start", "Start chip", true, ready);
    if ready {
        start = start.on_press(|s: &mut State| s.submit_new_chip());
    }
    console::panel(t)
        .key("tile/loadout/new")
        .w(DETAIL_W)
        .h_full()
        .gap(12.0)
        .child(console::panel_title(t, "New chip", None, false))
        .child(text(rule).font(ty::BODY).color(t.muted).wrap().w_full())
        .child(
            col()
                .w_full()
                .padding(12.0)
                .border(1.0, t.edge)
                .fill(t.well)
                .child(field),
        )
        .child(state_row)
        .child(
            text("Nothing is written until you save.")
                .font(ty::BODY)
                .color(t.muted),
        )
        .child(el().grow(1.0))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(el().grow(1.0))
                .child(
                    console::button(t, "loadout/new/cancel", "Cancel", false)
                        .on_press(|s: &mut State| s.cancel_new_chip()),
                )
                .child(start),
        )
}

/// One line on what to do about a chip no agent is given, naming the file to fix.
fn state_help(state: &ChipState) -> Option<&'static str> {
    match state {
        ChipState::Fits | ChipState::Unsaved | ChipState::ChangedOnDisk => None,
        ChipState::OverCap => Some("Cyber delivers it to no agent. Shorten the file."),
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
    // The meter's own warn dot says "past the cap"; a chip near the cap has the dot with no cursor.
    let ticks = console::Ticks::of(used as f64, limit as f64);
    let mut value = row()
        .gap(10.0)
        .center_y()
        .child(console::tick_meter(t, ticks))
        .child(text(fraction).font(ty::NUMBER).color(t.text));
    if let Some(d) = dot.filter(|_| !ticks.over).or(ticks.over.then_some(t.warn)) {
        value = value.child(el().size(6.0, 6.0).radius(3.0).fill(d));
    }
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
            .border(1.0, t.edge)
            .child(
                row()
                    .size(22.0, 22.0)
                    .center()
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
        None => body.child(row().child(new_chip_button(t))),
    };
    console::panel(t)
        .key("tile/loadout/empty")
        .w_full()
        .h_full()
        .gap(14.0)
        .child(console::panel_title(t, "0 chips", None, false))
        .child(body)
}

/// The folder exists and holds no chip: the action is **New chip**, which asks for a name.
/// Nothing is written until Save.
fn new_chip_button(t: &Tokens) -> El {
    console::button(t, "loadout/empty/new", "New chip", true)
        .on_press(|s: &mut State| s.start_new_chip())
}

/// The board's frame while the home is read; bars only after the delay.
fn skeleton(t: &Tokens, show: bool) -> El {
    let kit = t.kit();
    let mut tile = console::panel(t)
        .key("loadout/loading")
        .w_full()
        .h_full()
        .gap(14.0);
    if show {
        let bar = |w: f32, h: f32| console::skeleton_bar(t, &kit, w, h);
        tile = tile.child(bar(90.0, 12.0)).child(
            row()
                .gap(12.0)
                .child(bar(SOCKET_W, 110.0))
                .child(bar(SOCKET_W, 110.0)),
        );
    }
    tile
}
