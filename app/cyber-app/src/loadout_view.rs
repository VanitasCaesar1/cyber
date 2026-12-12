use rune::{El, PointerPress, PopupItem, PopupMenu, TextEdit, Tx, col, el, row, text, text_input};

use crate::State;
use crate::data::Tone;
use crate::loadout::{
    ChipRow, Health, LoadoutData, State as ChipState, default_words, grouped, socket_state,
};
use crate::loadout_edit::{self, Editor, Mode, NewChip};
use crate::tokens::{Tokens, space};
use crate::ui::button::{Button, Tier};
use crate::ui::error::field_error;
use crate::ui::state::{self, BlockSize, EmptyKind, Preview};
use crate::ui::{chip, glyph};
use crate::ui::{console, ty};

const SOCKET_W: f32 = 228.0;
const DETAIL_W: f32 = 460.0;
const SOCKET_H: f32 = 112.0;
const SOCKET_CHIP: f32 = 64.0;
const TITLE_CHIP: f32 = 56.0;
const PREVIEW_CHIP: f32 = 88.0;
const LAMP: f32 = 7.0;
const LED_GLOW: f32 = 6.0;
const NAME_LINE: f32 = 18.0;
const PRESS_SINK: f32 = 1.0;
const ACTIONS_H: f32 = space::L + space::CONTROL_COMPACT + space::M + space::CONTROL;

pub fn toast_lift(s: &State) -> f32 {
    if s.new_chip.is_some() {
        return 0.0;
    }
    let Some(data) = s.home_data().and_then(|d| d.loadout()) else {
        return 0.0;
    };
    let names = || {
        data.chips.iter().map(|r| r.name.as_str()).chain(
            s.editors
                .iter()
                .filter(|e| e.is_new())
                .map(|e| e.name.as_str()),
        )
    };
    let chosen = s
        .chip
        .as_deref()
        .filter(|c| names().any(|n| n == *c))
        .or_else(|| names().min());
    let editing = chosen
        .and_then(|name| s.editor(name))
        .is_some_and(Editor::is_edit);
    if editing { ACTIONS_H + space::L } else { 0.0 }
}
const EMPTY_SENTENCE: &str = "A chip holds the instructions for one kind of work.";
const OFF_SENTENCE: &str = "Turn them on to give each session the chip for its work.";

pub(crate) fn edit_access<F: for<'a> Fn(&'a mut State) -> Option<&'a mut TextEdit> + 'static>(
    f: F,
) -> F {
    f
}

pub fn screen(t: &Tokens, s: &State) -> El {
    state::view(
        t,
        "loadout",
        &s.data,
        std::time::Instant::now(),
        || skeleton(t, s.skeleton),
        |_| el(),
        crate::ui::error::failure_action(t, "loadout/failure"),
        |d| {
            state::part(
                t,
                "loadout/data",
                &d.loadout,
                crate::ui::error::failure_action(t, "loadout/data/failure"),
                |data| loaded(t, s, data),
            )
        },
    )
}

fn loaded(t: &Tokens, s: &State, data: &LoadoutData) -> El {
    let rows = s.board();
    if rows.is_empty() && s.new_chip.is_none() {
        return empty(t, s, data);
    }
    let at = selected(s, &rows);
    let detail = match (&s.new_chip, rows.get(at)) {
        (Some(new), _) => new_chip_form(t, new, &rows),
        (None, Some(chip)) => detail(t, s, chip),
        (None, None) => skeleton(t, false),
    };
    row()
        .key("loadout")
        .w_full()
        .h_full()
        .gap(space::L)
        .child(board(t, s, &rows, at))
        .child(detail)
}

pub fn selected(s: &State, rows: &[ChipRow]) -> usize {
    s.chip
        .as_ref()
        .and_then(|name| rows.iter().position(|c| &c.name == name))
        .unwrap_or(0)
}

pub fn socket_width(row_w: f32) -> f32 {
    if row_w < SOCKET_W {
        return SOCKET_W;
    }
    let across = ((row_w + space::M) / (SOCKET_W + space::M))
        .floor()
        .max(1.0);
    ((row_w - space::M * (across - 1.0)) / across * 2.0).floor() / 2.0
}

fn board(t: &Tokens, s: &State, rows: &[ChipRow], selected: usize) -> El {
    let naming = s.new_chip.is_some();
    let w = socket_width(s.sockets_w.get());
    let sockets = rows
        .iter()
        .enumerate()
        .map(|(i, c)| socket(t, c, s.editor(&c.name), i == selected && !naming, w));
    console::panel(t)
        .key("tile/loadout/board")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .gap(space::M)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(space::M)
                .child(console::panel_title(t, "Chips", None))
                .child(el().grow(1.0))
                .child(lamp_legend(t, rows)),
        )
        .child(
            col()
                .key("loadout/scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec::default())
                .scroll_edge_fade(space::SCROLL_FADE)
                .child(
                    row()
                        .key("loadout/sockets")
                        .role("list")
                        .label("Chips")
                        .w_full()
                        .gap(space::M)
                        .items_start()
                        .flex_wrap()
                        .children(sockets)
                        .child(new_socket(t, naming, w)),
                ),
        )
}

fn new_socket(t: &Tokens, naming: bool, w: f32) -> El {
    let e = col()
        .key("loadout/new")
        .role("button")
        .label("New chip")
        .focusable(true)
        .hit()
        .w(w)
        .h(SOCKET_H)
        .padding(space::M)
        .gap(space::S)
        .radius(space::CORNER_PANEL)
        .continuous_corners()
        .border(1.0, if naming { t.text } else { t.edge_strong })
        .border_dash(5.0, 4.0)
        .hover_fill(t.raised)
        .press_fill(t.edge)
        .hover_group()
        .press_offset(0.0, PRESS_SINK)
        .focus_ring(space::FOCUS_WEIGHT, space::FOCUS_OFFSET, t.text)
        .on_press(|s: &mut State| s.start_new_chip());
    let e = if naming { e.fill(t.raised) } else { e };
    let e = e
        .child(
            row()
                .w_full()
                .gap(space::M)
                .items_start()
                .child(
                    row()
                        .size(SOCKET_CHIP, SOCKET_CHIP)
                        .center()
                        .child(chip::empty_seat(t, SOCKET_CHIP).absolute(0.0, 0.0))
                        .child(
                            crate::ui::icons::icon(
                                crate::ui::icons::Icon::Plus,
                                if naming { t.text } else { t.muted },
                                space::MARK,
                            )
                            .group_color(t.text)
                            .group_scale(chip::LIFT),
                        ),
                )
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .pt(space::S)
                        .gap(space::XS)
                        .child(
                            text("New chip")
                                .font(ty::HEADING)
                                .color(t.text)
                                .a11y_hidden(),
                        )
                        .child(
                            text("Instructions for one kind of work")
                                .font(ty::BODY)
                                .color(t.muted)
                                .wrap()
                                .max_lines(2)
                                .w_full()
                                .a11y_hidden(),
                        ),
                ),
        )
        .child(el().grow(1.0))
        .child(
            row().w_full().child(el().grow(1.0)).child(
                text("\u{2318}N")
                    .font(ty::CAPTION)
                    .color(t.faint)
                    .a11y_hidden(),
            ),
        );
    console::quick(e)
}

pub fn mark_of(state: &ChipState) -> Option<Tone> {
    match state {
        ChipState::ChangedOnDisk => Some(Tone::Warn),
        other if other.is_problem() => Some(Tone::Bad),
        _ => None,
    }
}

pub fn words_of(c: &ChipRow, state: &ChipState) -> String {
    state
        .line()
        .or_else(|| (*state == ChipState::Unsaved).then(|| state.words()))
        .or_else(|| default_words(&c.defaults))
        .or_else(|| c.heading.clone().filter(|h| !same_words(h, &c.name)))
        .unwrap_or_default()
}

fn same_words(heading: &str, name: &str) -> bool {
    let words = |s: &str| {
        s.split(|ch: char| !ch.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_lowercase)
            .collect::<Vec<_>>()
    };
    words(heading) == words(name)
}

fn socket_menu(can_open: bool) -> PopupMenu {
    PopupMenu::new()
        .item(
            PopupItem::new("open", "Open in Editor")
                .symbol("pencil")
                .enabled(can_open),
        )
        .item(PopupItem::new("finder", "Show in Finder").symbol("folder"))
        .separator()
        .item(PopupItem::new("new", "New Chip").symbol("plus"))
}

fn socket_menu_press(c: &ChipRow) -> impl Fn(&mut State, PointerPress, &mut Tx) + 'static {
    let (path, can_open) = (c.path.clone(), c.can_open);
    move |_: &mut State, at: PointerPress, tx: &mut Tx| {
        let path = path.clone();
        tx.popup_menu(
            socket_menu(can_open),
            at,
            move |s: &mut State, picked, tx: &mut Tx| match picked {
                Some("open") if crate::loadout::is_regular_file(&path) => {
                    s.loadout_problem = tx
                        .open_path(&path)
                        .err()
                        .map(|e| format!("Can't open the chip: {e}"));
                }
                Some("finder") => {
                    if let Some(folder) = path.parent() {
                        s.loadout_problem = tx
                            .open_path(folder)
                            .err()
                            .map(|e| format!("Can't open the folder: {e}"));
                    }
                }
                Some("new") => s.start_new_chip(),
                _ => {}
            },
        );
    }
}

fn socket(t: &Tokens, c: &ChipRow, editor: Option<&Editor>, selected: bool, w: f32) -> El {
    let name = c.name.clone();
    let state = socket_state(&c.state, editor);
    let fraction = fraction_text(c.bytes, crate::loadout::CAP_BYTES, "B");
    let e = col()
        .key(format!("loadout/socket/{}", c.name))
        .role("button")
        .label(match Lamp::of(c) {
            Lamp::Default => format!(
                "{}: {fraction}, {}, delivered by default",
                c.name,
                state.words()
            ),
            _ => format!("{}: {fraction}, {}", c.name, state.words()),
        })
        .a11y_selected(selected)
        .focusable(true)
        .hit()
        .w(w)
        .h(SOCKET_H)
        .padding(space::M)
        .gap(space::S)
        .radius(space::CORNER_PANEL)
        .continuous_corners()
        .fill(if t.dark { t.well } else { t.canvas })
        .hover_fill(t.raised)
        .press_fill(t.edge)
        .focus_ring(space::FOCUS_WEIGHT, space::FOCUS_OFFSET, t.text)
        .hover_group()
        .press_offset(0.0, PRESS_SINK)
        .on_press(move |s: &mut State| s.select_chip(&name))
        .on_secondary_press(socket_menu_press(c));
    let e = if selected {
        e.child(console::selection_plate(t, "loadout", space::CORNER_PANEL))
    } else {
        e
    };
    let e = if Lamp::of(c) == Lamp::Default {
        e.child(led(t).absolute(
            w - space::M - LAMP,
            space::M + space::S + (NAME_LINE - LAMP) / 2.0,
        ))
    } else {
        e
    };
    console::quick(
        e.child(
            row()
                .w_full()
                .gap(space::M)
                .items_start()
                .child(chip::seated(
                    t,
                    &c.name,
                    c.letter,
                    glyph::for_name(&c.name),
                    mark_of(&state),
                    SOCKET_CHIP,
                ))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .pt(space::S)
                        .pr(LAMP + space::S)
                        .gap(space::XS)
                        .child(
                            text(c.name.clone())
                                .font(ty::HEADING)
                                .color(t.text)
                                .truncate()
                                .w_full(),
                        )
                        .child({
                            let words = words_of(c, &state);
                            text(words.clone())
                                .key(format!("loadout/socket/{}/words", c.name))
                                .font(ty::BODY)
                                .color(t.muted)
                                .wrap()
                                .max_lines(2)
                                .help_when_truncated(words)
                                .w_full()
                                .a11y_hidden()
                        }),
                ),
        )
        .child(el().grow(1.0))
        .child(size_meter(t, c)),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lamp {
    Default,
    OnRequest,
    NotDelivered,
}

impl Lamp {
    pub fn of(c: &ChipRow) -> Lamp {
        if c.state.is_problem() {
            Lamp::NotDelivered
        } else if c.defaults.is_empty() {
            Lamp::OnRequest
        } else {
            Lamp::Default
        }
    }

    fn words(self, n: usize) -> String {
        match self {
            Lamp::Default => format!("{n} default"),
            Lamp::OnRequest => format!("{n} on request"),
            Lamp::NotDelivered => format!("{n} not delivered"),
        }
    }
}

fn led(t: &Tokens) -> El {
    let l = crate::tokens::led(t);
    el().size(LAMP, LAMP)
        .radius(LAMP / 2.0)
        .fill(l.fill)
        .radial_gradient([0.36, 0.3], LAMP * 0.6, [(0.0, l.shine), (1.0, l.fade)])
        .shadow(0.0, LED_GLOW, l.glow)
        .a11y_hidden()
}

fn lamp_legend(t: &Tokens, rows: &[ChipRow]) -> El {
    let count = |l: Lamp| rows.iter().filter(|c| Lamp::of(c) == l).count();
    let mut out = row()
        .key("loadout/legend")
        .role("group")
        .label("Delivery")
        .gap(space::L)
        .center_y();
    let defaults = count(Lamp::Default);
    if defaults > 0 {
        out = out.child(
            row().gap(space::S).center_y().child(led(t)).child(
                text(Lamp::Default.words(defaults))
                    .font(ty::CAPTION)
                    .color(t.muted),
            ),
        );
    }
    let missing = count(Lamp::NotDelivered);
    if missing > 0 {
        out = out.child(
            row()
                .gap(space::S)
                .center_y()
                .child(state::dot(t, Tone::Bad))
                .child(
                    text(Lamp::NotDelivered.words(missing))
                        .font(ty::CAPTION)
                        .color(t.muted),
                ),
        );
    }
    out
}

fn size_meter(t: &Tokens, c: &ChipRow) -> El {
    let m = console::Meter::of(c.bytes as f64, crate::loadout::CAP_BYTES as f64);
    row()
        .key(format!("loadout/socket/{}/meter", c.name))
        .role("group")
        .label(format!(
            "Size, {}",
            fraction_text(c.bytes, crate::loadout::CAP_BYTES, "B")
        ))
        .gap(space::M)
        .center_y()
        .child(console::meter(t, m))
        .child(
            text(format!("{} B", grouped(c.bytes)))
                .font(ty::READING)
                .color(t.text)
                .a11y_hidden(),
        )
}

fn detail(t: &Tokens, s: &State, c: &ChipRow) -> El {
    let reading = s.opening.as_deref() == Some(c.name.as_str()) && s.open_loader.is_pending();
    if reading && s.editor(&c.name).is_none() {
        return console::panel(t)
            .key("loadout/detail/loading")
            .w(DETAIL_W)
            .h_full();
    }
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

fn title_row(t: &Tokens, c: &ChipRow, mark: Option<Tone>, status: Option<&ChipState>) -> El {
    let mut head = row()
        .w_full()
        .gap(space::M)
        .center_y()
        .child(chip::seated(
            t,
            &c.name,
            c.letter,
            glyph::for_name(&c.name),
            mark,
            TITLE_CHIP,
        ))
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
            text(state.words().to_owned())
                .key("loadout/editor/status")
                .font(ty::CAPTION)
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
        .gap(space::M)
}

fn file_links(t: &Tokens, c: &ChipRow, folder: &std::path::Path) -> El {
    let mut links = row().w_full().gap(space::S);
    if c.can_open {
        let open_path = c.path.clone();
        links = links.child(
            Button::new(t, "loadout/open", "Open in editor", Tier::Quiet)
                .compact()
                .flush()
                .build()
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    s.loadout_problem = if crate::loadout::is_regular_file(&open_path) {
                        tx.open_path(&open_path)
                            .err()
                            .map(|e| format!("Can't open the chip: {e}"))
                    } else {
                        Some("Not opened: the chip is not a plain file.".to_owned())
                    };
                }),
        );
    }
    let folder = folder.to_path_buf();
    let finder = Button::new(t, "loadout/finder", "Show in Finder", Tier::Quiet).compact();
    let finder = if c.can_open { finder } else { finder.flush() };
    links.child(finder.build().on_press(move |s: &mut State, tx: &mut Tx| {
        s.loadout_problem = tx
            .open_path(&folder)
            .err()
            .map(|e| format!("Can't open the folder: {e}"));
    }))
}

fn problem_line(t: &Tokens, s: &State) -> Option<El> {
    s.loadout_problem
        .as_ref()
        .map(|p| field_error(t, "loadout/problem", p))
}

fn undo_button(t: &Tokens, ed: &Editor, person: Option<String>) -> El {
    let why = person.or_else(|| {
        if ed.undo.is_none() {
            Some("No save to undo".to_owned())
        } else if ed.dirty() {
            Some("Edited since the last save; undo would lose that edit".to_owned())
        } else {
            None
        }
    });
    let name = ed.name.clone();
    let mut b = Button::new(t, "loadout/editor/undo", "Undo save", Tier::Secondary);
    if let Some(why) = &why {
        b = b.because(why.clone());
    }
    let b = b.build();
    if why.is_some() {
        b
    } else {
        b.on_press(move |s: &mut State| s.open_undo_sheet(&name))
    }
}

pub(crate) fn save_why(refused: Option<String>, ed: &Editor) -> Option<String> {
    refused
        .or_else(|| {
            ed.changed_on_disk
                .then(|| format!("{} changed on disk; reload it to save", ed.name))
        })
        .or_else(|| ed.verdict().why())
}

fn editor(t: &Tokens, s: &State, c: &ChipRow, ed: &Editor) -> El {
    let name = c.name.clone();
    let state = socket_state(&c.state, Some(ed));
    let size = ed.size();
    let verdict = ed.verdict();
    let refused = s.person.why_not();
    let why = refused
        .clone()
        .or_else(|| ed.fit().why())
        .or_else(|| verdict.why().filter(|_| ed.is_new()));
    let can_save =
        refused.is_none() && verdict == loadout_edit::Verdict::Ready && !ed.changed_on_disk;

    let status = matches!(state, ChipState::Unsaved | ChipState::ChangedOnDisk).then_some(&state);
    let mut tile = detail_tile(t, c)
        .child(title_row(t, c, mark_of(&state), status))
        .child(file_links(t, c, &folder_of(c)))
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
                .gap(space::S)
                .padding(space::M)
                .radius(space::CORNER)
                .continuous_corners()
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
                        .gap(space::S)
                        .child(
                            Button::new(t, "loadout/editor/reload", "Reload", Tier::Secondary)
                                .build()
                                .on_press(|s: &mut State| s.reload_editor()),
                        )
                        .child(
                            Button::new(t, "loadout/editor/copy-mine", "Copy my text", Tier::Quiet)
                                .build()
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
        .wrap_anywhere()
        .w_full()
        .min_w(0.0)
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
            .padding(space::M)
            .radius(space::CORNER)
            .continuous_corners()
            .border(1.0, t.edge)
            .fill(t.well)
            .focus_within_ring(space::FOCUS_WEIGHT, space::FOCUS_OFFSET, t.text)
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
        tile = tile.child(field_error(t, "loadout/editor/note", note));
    }

    let mut buttons = row().key("loadout/editor/buttons").gap(space::S);
    if ed.undo.is_some() {
        buttons = buttons.child(undo_button(t, ed, refused.clone()));
    }
    if ed.dirty() || ed.is_new() {
        buttons = buttons.child(
            Button::new(t, "loadout/editor/revert", "Revert", Tier::Quiet)
                .build()
                .on_press(|s: &mut State| s.revert()),
        );
    }
    let mut save = crate::ui::button::screen_primary(t, "loadout/editor/save", "Save chip");
    save = match save_why(refused, ed).filter(|_| !can_save) {
        Some(why) => save.because(why),
        None => save.tip("Save the chip"),
    };
    let mut save = save.build();
    if can_save {
        save = save
            .help_keys([rune::HelpKey::cmd(), rune::HelpKey::text("S")])
            .on_press(|s: &mut State| s.open_save_sheet());
    }
    tile = tile.child(
        row()
            .w_full()
            .child(el().grow(1.0))
            .child(buttons.child(save)),
    );
    if let Some(p) = problem_line(t, s) {
        tile = tile.child(p);
    }
    tile
}

fn folder_of(c: &ChipRow) -> std::path::PathBuf {
    c.path
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_default()
}

fn read_only(t: &Tokens, s: &State, c: &ChipRow, why: Option<&str>) -> El {
    let limits = col()
        .key("loadout/limits")
        .w_full()
        .gap(space::M)
        .child(limit(
            t,
            "loadout/limit/cap",
            "Cap",
            c.bytes,
            crate::loadout::CAP_BYTES,
            "B",
            c.cap_health(),
        ));
    let mut tile = detail_tile(t, c)
        .child(title_row(t, c, mark_of(&c.state), None))
        .child(file_links(t, c, &folder_of(c)));
    if let Some(h) = &c.heading {
        tile = tile.child(text(h.clone()).font(ty::BODY).color(t.muted));
    }
    tile = tile.child(limits).child(
        row()
            .key("loadout/state")
            .role("status")
            .label(c.state.words())
            .gap(space::S)
            .child(text(c.state.words()).font(ty::HEADING).color(t.text)),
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
    if let Some(p) = problem_line(t, s) {
        tile = tile.child(p);
    }
    tile
}

fn new_chip_form(t: &Tokens, new: &NewChip, rows: &[ChipRow]) -> El {
    let taken: Vec<String> = rows.iter().map(|r| r.name.clone()).collect();
    let typed = new.name.text.trim().to_owned();
    let problem = loadout_edit::name_problem(&typed, &taken);
    let ready = problem.is_none();
    let rule = "Lower case letters, digits and hyphens, starting with a letter, at most 32.";
    let field = text_input(&new.name, ty::BODY)
        .key("loadout/new/name")
        .label("Chip name")
        .color(t.text)
        .placeholder("craft", t.faint)
        .single_line()
        .w_full()
        .on_edit_opt(edit_access(|s: &mut State| {
            s.new_chip.as_mut().map(|n| &mut n.name)
        }))
        .on_submit(|s: &mut State, _: &mut Tx| s.submit_new_chip());
    let mut start = crate::ui::button::screen_primary(t, "loadout/new/start", "Start chip");
    if let Some(why) = &problem {
        start = start.because(why.clone());
    }
    let mut start = start.build();
    if ready {
        start = start.on_press(|s: &mut State| s.submit_new_chip());
    }
    let mut form = console::panel(t)
        .key("tile/loadout/new")
        .on_escape(|s: &mut State, _: &mut Tx| s.cancel_new_chip())
        .w(DETAIL_W)
        .h_full()
        .gap(space::M)
        .child(
            text("New chip")
                .font(ty::ITEM)
                .color(t.text)
                .role("heading")
                .level(2),
        )
        .child(new_chip_preview(t, &typed, ready))
        .child(
            col()
                .w_full()
                .padding(space::M)
                .radius(space::CORNER)
                .continuous_corners()
                .border(1.0, t.edge)
                .fill(t.well)
                .focus_within_ring(space::FOCUS_WEIGHT, space::FOCUS_OFFSET, t.text)
                .child(field),
        );
    form = match problem.filter(|_| !typed.is_empty()) {
        Some(p) => form.child(field_error(t, "loadout/new/check", &p)),
        None => form.child(text(rule).font(ty::BODY).color(t.muted).wrap().w_full()),
    };
    form.child(
        row()
            .w_full()
            .gap(space::S)
            .child(el().grow(1.0))
            .child(
                Button::new(t, "loadout/new/cancel", "Cancel", Tier::Secondary)
                    .build()
                    .on_press(|s: &mut State| s.cancel_new_chip()),
            )
            .child(start),
    )
}

fn new_chip_preview(t: &Tokens, typed: &str, ready: bool) -> El {
    let shown = if typed.is_empty() { "craft" } else { typed };
    let letter = crate::loadout::letter_for(shown);
    let g = glyph::for_name(shown);
    let ink = if typed.is_empty() { t.faint } else { t.text };
    let pic = if ready || typed.is_empty() {
        chip::seated(t, "loadout/new/preview", letter, g, None, PREVIEW_CHIP)
    } else {
        chip::seated(
            t,
            "loadout/new/preview",
            letter,
            g,
            Some(Tone::Bad),
            PREVIEW_CHIP,
        )
    };
    col()
        .key("loadout/new/preview")
        .a11y_hidden()
        .w_full()
        .py(space::XL)
        .gap(space::M)
        .center()
        .radius(space::CORNER)
        .continuous_corners()
        .fill(if t.dark { t.well } else { t.canvas })
        .child(if typed.is_empty() {
            pic.opacity(state::PREVIEW_INK)
        } else {
            pic
        })
        .child(
            text(format!("{shown}.md"))
                .font(ty::MONO)
                .color(ink)
                .truncate(),
        )
}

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

fn limit(
    t: &Tokens,
    key: &str,
    name: &str,
    used: u64,
    limit: u64,
    unit: &str,
    health: Health,
) -> El {
    let (word, shown, tone) = match health {
        Health::Ok => ("", "", None),
        Health::Near => ("near", "Near the cap", Some(Tone::Warn)),
        Health::Over => ("over", "Over the cap", Some(Tone::Bad)),
    };
    let fraction = fraction_text(used, limit, unit);
    let label = if word.is_empty() {
        format!("{name}: {fraction}")
    } else {
        format!("{name}: {fraction}, {word}")
    };
    let m = console::Meter::of(used as f64, limit as f64);
    let mut value = row()
        .key(key.to_owned())
        .role("group")
        .label(label)
        .gap(space::M)
        .center_y()
        .child(console::meter(t, m).a11y_hidden())
        .child(text(fraction).font(ty::NUMBER).color(t.text).a11y_hidden());
    if let Some(tone) = tone {
        value = value.child(
            row()
                .gap(space::SNUG)
                .center_y()
                .child(state::mark(t, tone))
                .child(text(shown).font(ty::BODY).color(t.text).a11y_hidden()),
        );
    }
    value
}

pub fn fraction_text(used: u64, limit: u64, unit: &str) -> String {
    format!("{} / {} {unit}", grouped(used), grouped(limit))
}

fn empty(t: &Tokens, s: &State, data: &LoadoutData) -> El {
    let action = if data.on {
        new_chip_button(t)
    } else {
        turn_on_button(t, s)
    };
    let (headline, sentence) = if data.on {
        ("Make your first chip", EMPTY_SENTENCE)
    } else {
        ("Chips are off", OFF_SENTENCE)
    };
    let block = state::block(
        t,
        "loadout/empty",
        EmptyKind::FirstUse,
        Some(Preview::Chips),
        headline,
        Some(sentence),
        Some(action),
        BlockSize::Full,
    );
    console::panel(t)
        .key("tile/loadout/empty")
        .w_full()
        .h_full()
        .gap(space::M)
        .child(console::panel_title(t, "Chips", None))
        .child(block)
}

fn turn_on_button(t: &Tokens, s: &State) -> El {
    let mut b = crate::ui::button::screen_primary(t, "loadout/empty/action", "Turn on chips");
    let why = s.person.why_not_to("Turning on chips");
    if let Some(why) = &why {
        b = b.because(why.clone());
    }
    let b = b.build();
    if why.is_some() {
        b
    } else {
        b.on_press(|s: &mut State| s.open_turn_on_sheet())
    }
}

fn new_chip_button(t: &Tokens) -> El {
    crate::ui::button::screen_primary(t, "loadout/empty/action", "New chip")
        .build()
        .on_press(|s: &mut State| s.start_new_chip())
}

fn skeleton(t: &Tokens, show: bool) -> El {
    let kit = t.kit();
    let mut board = console::panel(t)
        .key("loadout/loading")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .gap(space::M);
    let mut detail = console::panel(t).w(DETAIL_W).h_full().gap(space::M);
    if show {
        let bar = |w: f32, h: f32| console::skeleton_bar(t, &kit, w, h);
        board = board.child(bar(90.0, 12.0)).child(
            row()
                .gap(space::M)
                .child(bar(SOCKET_W, SOCKET_H))
                .child(bar(SOCKET_W, SOCKET_H)),
        );
        detail = detail
            .child(bar(140.0, 20.0))
            .child(bar(DETAIL_W - 2.0 * space::L, 240.0));
    }
    row()
        .key("loadout/skeleton")
        .w_full()
        .h_full()
        .gap(space::L)
        .child(board)
        .child(detail)
}

#[cfg(test)]
mod socket_width_tests {
    use super::*;

    fn chip(state: ChipState, defaults: &[&str]) -> ChipRow {
        ChipRow {
            name: "ops".to_owned(),
            letter: 'O',
            heading: None,
            bytes: 10,
            state,
            path: std::path::PathBuf::from("/chips/ops.md"),
            defaults: defaults.iter().map(|d| d.to_string()).collect(),
            can_open: true,
        }
    }

    #[test]
    fn a_socket_s_lamp_says_how_its_chip_is_delivered() {
        assert_eq!(
            Lamp::of(&chip(ChipState::Fits, &["the work profile"])),
            Lamp::Default
        );
        assert_eq!(Lamp::of(&chip(ChipState::Fits, &[])), Lamp::OnRequest);
        assert_eq!(
            Lamp::of(&chip(ChipState::OverCap, &["the work profile"])),
            Lamp::NotDelivered
        );
        assert_eq!(Lamp::of(&chip(ChipState::Empty, &[])), Lamp::NotDelivered);
        assert_eq!(Lamp::OnRequest.words(3), "3 on request");
    }

    #[test]
    fn a_heading_that_only_spells_the_name_is_not_repeated() {
        assert!(same_words("On call", "on-call"));
        assert!(same_words("Rust style", "rust_style"));
        assert!(!same_words("Release checklist", "release"));
    }

    #[test]
    fn sockets_stretch_to_fill_their_row() {
        for row_w in [0.0, 200.0, 228.0, 460.0, 500.0, 700.0, 980.0] {
            let w = socket_width(row_w);
            assert!(w >= SOCKET_W, "{row_w}: {w}");
            if row_w >= SOCKET_W {
                let across = ((row_w + space::M) / (w + space::M)).floor();
                let used = across * w + (across - 1.0) * space::M;
                assert!(used <= row_w + 0.01, "{row_w}: {used}");
                assert!(row_w - used < 1.0, "{row_w}: leaves {}", row_w - used);
            }
        }
    }
}
