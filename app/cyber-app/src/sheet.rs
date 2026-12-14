use std::time::Instant;

use rune::{El, col, el, row, text, text_input};

use crate::State;
use crate::search::{Group, Item, Results};
use crate::tokens::{Tokens, space};
use crate::ui::button::{Button, Tier};
use crate::ui::icons::{self, Icon};
use crate::ui::state::{self, BlockSize, EmptyKind, Loadable, Preview};
use crate::ui::{console, ty};

const TALL: f32 = 560.0;
const STATE_HEIGHT: f32 = 360.0;
const LIST_AFTER: usize = 6;
const SKELETON_ROWS: usize = 3;
const BLOCK_HEIGHT: f32 = 270.0;

pub fn build(t: &Tokens, s: &State, layer: &mut Vec<El>) {
    if !s.search.open {
        return;
    }
    let now = Instant::now();
    let rows = s.shown_rows().len();
    let height = match state::stage(&s.search.results, now) {
        state::Stage::Ready | state::Stage::Stale if rows > LIST_AFTER => {
            console::ModalHeight::Fixed(TALL)
        }
        state::Stage::Ready | state::Stage::Stale => console::ModalHeight::Fit,
        _ => console::ModalHeight::Fixed(STATE_HEIGHT),
    };
    let modal = console::Modal::new("search", "Search", body(t, s, now))
        .header(field(t, s))
        .height(height)
        .at_top()
        .focus_return("search");
    let modal = if has_body(&s.search.results, now) {
        modal
    } else {
        modal.without_body()
    };
    let verb = s
        .shown_rows()
        .get(s.search.selected)
        .map(|item| match item.action {
            crate::search::Action::Copy(_) => "Copy",
            crate::search::Action::Open(_) => "Open in editor",
            crate::search::Action::Go(_) => "Go",
            crate::search::Action::OpenRule(_) => "Open in Memory",
        });
    let modal = match verb {
        Some(verb) => modal.footer(return_hint(t, verb)),
        None => modal,
    };
    modal.build(t, layer, |s: &mut State| s.search.open = false);
}

fn return_hint(t: &Tokens, verb: &str) -> El {
    row()
        .key("search/hint")
        .gap(space::S)
        .center_y()
        .a11y_hidden()
        .child(text(verb.to_owned()).font(ty::CAPTION).color(t.muted))
        .child(
            text("↩")
                .font(ty::PILL)
                .color(t.muted)
                .h(space::COUNT_H)
                .px(space::XS)
                .center()
                .radius(space::XS)
                .continuous_corners()
                .border(space::HAIRLINE, t.edge_strong),
        )
}

fn has_body(results: &Loadable<Results>, now: Instant) -> bool {
    match results {
        Loadable::Ready(r) => !r.query.is_empty(),
        Loadable::Loading { .. } => results.skeleton_at(now),
        _ => true,
    }
}

fn field(t: &Tokens, s: &State) -> El {
    let input = text_input(&s.search.query, ty::FIELD)
        .key("search/input")
        .color(t.text)
        .label("Search")
        .placeholder("Search memory, notes and sessions", t.faint)
        .autofocus()
        .w_full()
        .on_edit(|s: &mut State| &mut s.search.query)
        .on_input_change(|s: &mut State, _| s.ask())
        .on_key_preview(|s: &mut State, ev: &rune::KeyEvent, tx: &mut rune::Tx| {
            let moved = s.arrows(ev);
            if moved {
                s.reveal(tx);
            }
            moved
        })
        .on_submit(|s: &mut State, tx| s.activate_selected(tx));
    row()
        .key("search/field")
        .w_full()
        .h(space::CONTROL + space::XL)
        .px(space::L + space::XS)
        .gap(space::M)
        .center_y()
        .child(console::search_glyph(t))
        .child(input.grow(1.0).min_w(0.0))
}

fn body(t: &Tokens, s: &State, now: Instant) -> El {
    let results = state::view(
        t,
        "search/results",
        &s.search.results,
        now,
        || skeleton(t),
        |kind| empty(t, kind, s.search.query.text.trim()),
        |p| try_again(t, p),
        |r| ready(t, s, r),
    );
    let shell = col().key("search").w_full();
    match state::stage(&s.search.results, now) {
        state::Stage::Ready | state::Stage::Stale => shell.child(results),
        _ => shell.min_h(BLOCK_HEIGHT).child(results),
    }
}

fn empty(t: &Tokens, kind: EmptyKind, query: &str) -> El {
    let headline = if query.is_empty() {
        "No match for these words".to_owned()
    } else {
        format!(
            "No match for \u{201c}{}\u{201d}",
            crate::ui::rows::middle_truncate(query, QUERY_SHOWN)
        )
    };
    state::block(
        t,
        "search/empty",
        kind,
        Some(Preview::Results),
        &headline,
        Some("Try fewer words, or one word you remember from the rule, note or session."),
        None,
        BlockSize::Full,
    )
}

const QUERY_SHOWN: usize = 32;

fn try_again(t: &Tokens, p: &crate::ui::error::Presentation) -> Option<El> {
    let action = p.action.as_ref()?;
    Some(
        Button::new(t, "search/try-again", action.label, Tier::Secondary)
            .build()
            .on_press(|s: &mut State| s.ask()),
    )
}

fn skeleton(t: &Tokens) -> El {
    let kit = t.kit();
    let mut out = col().key("search/skeleton").w_full().gap(space::M);
    for i in 0..SKELETON_ROWS {
        let step = i as f32 * space::XL;
        out = out.child(
            col()
                .w_full()
                .h(space::ROW_TALL)
                .px(space::M)
                .gap(space::S)
                .justify_center()
                .child(console::skeleton_bar(
                    t,
                    &kit,
                    space::SKELETON_HIT - step,
                    13.0,
                ))
                .child(console::skeleton_bar(
                    t,
                    &kit,
                    space::SKELETON_SNIPPET - step,
                    11.0,
                )),
        );
    }
    out
}

fn ready(t: &Tokens, s: &State, r: &Results) -> El {
    let mut out = col().key("search/found").w_full().gap(space::L);
    let mut index = 0;
    if r.go.total > 0 {
        let mut list = col().key("search/go").role("list").label("Go to");
        for item in &r.go.items {
            list = list.child(place_row(t, s, item, index));
            index += 1;
        }
        out = out.child(
            col()
                .gap(space::S)
                .child(
                    text("Go to")
                        .font(ty::HEADING)
                        .color(t.text)
                        .role("heading")
                        .level(3),
                )
                .child(list),
        );
    }
    for (n, (label, group, glyph)) in [
        ("Memory", &r.memory, Icon::Memory),
        ("Notes", &r.notes, Icon::Notes),
        ("Sessions", &r.sessions, Icon::Sessions),
    ]
    .into_iter()
    .enumerate()
    {
        if group.total == 0 {
            continue;
        }
        out = out.child(group_view(t, s, n, label, group, glyph, &mut index));
    }
    if let Some(copied) = copied_line(t, s) {
        out = out.child(copied);
    }
    out
}

fn copied_line(t: &Tokens, s: &State) -> Option<El> {
    let (what, at) = s
        .copied
        .as_ref()
        .filter(|(k, _)| k.starts_with("search/"))?;
    (at.elapsed().as_secs_f64() < crate::home::COPIED_FOR).then(|| {
        let path = what.strip_prefix("search/copy/").unwrap_or("").to_owned();
        console::appear(
            text(format!("Copied: {path}"))
                .key("search/copied")
                .font(ty::MONO)
                .color(t.muted)
                .truncate_middle()
                .help(path)
                .w_full(),
            rune::Edge::Bottom,
            s.home_view.reduce_motion.get(),
        )
    })
}

fn group_view(
    t: &Tokens,
    s: &State,
    n: usize,
    label: &str,
    group: &Group,
    glyph: Icon,
    index: &mut usize,
) -> El {
    let expanded = s.search.expanded[n];
    let key = label.to_lowercase();
    let mut head = row()
        .gap(space::S)
        .center_y()
        .child(text(label.to_owned()).font(ty::HEADING).color(t.text))
        .child(
            text(group.total.to_string())
                .font(ty::READING)
                .color(t.muted),
        )
        .role("heading")
        .level(3)
        .label(format!("{label}, {}", group.total));
    let more = group.more(expanded);
    if more > 0 {
        head = head.child(el().grow(1.0)).child(
            Button::new(
                t,
                format!("search/{key}/more"),
                format!("{more} more"),
                Tier::Quiet,
            )
            .compact()
            .build()
            .on_press(move |s: &mut State| s.show_more(n)),
        );
    }
    let mut list = col()
        .key(format!("search/{key}"))
        .role("list")
        .label(label.to_owned());
    for item in group.shown(expanded) {
        list = list.child(row_view(t, s, item, *index, glyph));
        *index += 1;
    }
    col().gap(space::S).child(head).child(list)
}

fn marked(t: &Tokens, item: &Item) -> El {
    let spans = item
        .marks
        .iter()
        .filter(|(start, end)| start < end && *end <= item.detail.len())
        .map(|(start, end)| {
            rune::Span::new(*start, *end)
                .weight(ty::ROW.weight)
                .color(t.text)
        })
        .collect();
    rune::rich(item.detail.clone(), spans)
        .font(ty::BODY)
        .color(t.muted)
        .truncate()
        .w_full()
}

fn result_row(t: &Tokens, s: &State, item: &Item, index: usize, glyph: Icon, base: El) -> El {
    let selected = s.search.selected == index;
    let action = item.action.clone();
    let key = item.key.clone();
    let r = row()
        .key(format!("search/row/{index}"))
        .role("button")
        .label(format!("{}: {}", item.title, item.detail))
        .a11y_selected(selected)
        .focusable(true)
        .hit()
        .w_full()
        .px(space::M)
        .gap(space::M)
        .center_y()
        .radius(space::CORNER)
        .continuous_corners()
        .hover_fill(t.raised)
        .press_fill(t.edge)
        .focus_ring(space::FOCUS_WEIGHT, space::FOCUS_OFFSET, t.text)
        .children(selected.then(|| console::selection_fill_quick(t, "search")))
        .child(
            icons::icon(
                glyph,
                if selected { t.text } else { t.muted },
                space::LIST_ICON,
            )
            .key("icon"),
        )
        .child(base.key("content").grow(1.0).min_w(0.0))
        .on_press(move |s: &mut State, tx: &mut rune::Tx| s.activate(tx, &key, &action));
    console::quick(r)
}

fn place_row(t: &Tokens, s: &State, item: &Item, index: usize) -> El {
    let (keys, glyph) = match item.action {
        crate::search::Action::Go(place) => (place.keys(), place.icon()),
        _ => (None, Icon::Search),
    };
    let mut line = row()
        .h(space::ROW_COMPACT)
        .gap(space::S)
        .center_y()
        .child(
            text(item.title.clone())
                .font(ty::ROW)
                .color(t.text)
                .truncate()
                .a11y_hidden(),
        )
        .child(
            text(item.detail.clone())
                .font(ty::BODY)
                .color(t.muted)
                .a11y_hidden(),
        )
        .child(el().grow(1.0));
    if let Some(keys) = keys {
        line = line.child(text(keys).font(ty::PILL).color(t.faint).a11y_hidden());
    }
    result_row(t, s, item, index, glyph, line)
}

fn row_view(t: &Tokens, s: &State, item: &Item, index: usize, glyph: Icon) -> El {
    let r = col()
        .h(space::ROW_TALL)
        .justify_center()
        .gap(space::XS)
        .child(
            text(item.title.clone())
                .font(ty::ROW)
                .color(t.text)
                .truncate(),
        )
        .child(marked(t, item).key(format!("search/row/{index}/detail")));
    result_row(t, s, item, index, glyph, r)
}
