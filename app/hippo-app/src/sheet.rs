//! The search sheet (desktop.md, Search): a field over three groups of results, opened by ⌘K
//! or the top bar's search button and closed by Esc.

use rune::{El, col, el, row, text, text_input};

use crate::State;
use crate::search::{Group, Item, PER_GROUP, Results};
use crate::tokens::Tokens;
use crate::ui::{console, ty};

/// Adds the sheet to `layer` when it is open: a floating card with brackets over the canvas at
/// 60%, Escape and a press outside closing it and the focus going back to the rail's search
/// button.
pub fn build(t: &Tokens, s: &State, layer: &mut Vec<El>) {
    if !s.search.open {
        return;
    }
    // A short list takes the room it needs; a long one scrolls inside a fixed height.
    let height = if row_count(&s.search.results) > 6 {
        console::ModalHeight::Fixed(560.0)
    } else {
        console::ModalHeight::Fit
    };
    console::Modal::new("search", "Search", body(t, s))
        .width(640.0)
        .height(height)
        .focus_return("search")
        .build(t, layer, |s: &mut State| s.search.open = false);
}

fn body(t: &Tokens, s: &State) -> El {
    let input = text_input(&s.search.query, ty::ITEM)
        .key("search/input")
        .color(t.text)
        .label("Search")
        .placeholder("Search memory, notes and sessions", t.faint)
        .autofocus()
        .w_full()
        .on_edit(|s: &mut State| &mut s.search.query)
        .on_input_change(|s: &mut State, _| s.ask())
        .on_key_preview(|s: &mut State, ev: &rune::KeyEvent, _: &mut rune::Tx| s.arrows(ev))
        .on_submit(|s: &mut State, tx| s.activate_selected(tx));
    // The field is square: the well with an edge-strong edge.
    let field = col()
        .key("search/field")
        .w_full()
        .px(12.0)
        .py(8.0)
        .fill(t.well)
        .border(1.0, t.edge_strong)
        .child(input);
    let mut out = col().key("search").w_full().gap(14.0).child(field);
    let r = &s.search.results;
    if r.query.is_empty() {
        return out;
    }
    if r.is_empty() && r.problem.is_none() {
        return out.child(nothing_found(t, &r.query));
    }
    let mut index = 0;
    for (label, group) in [
        ("Memory", &r.memory),
        ("Notes", &r.notes),
        ("Sessions", &r.sessions),
    ] {
        if group.total == 0 {
            continue;
        }
        out = out.child(group_view(t, s, label, group, &mut index));
    }
    if let Some(problem) = &r.problem {
        out = out.child(text(problem.clone()).font(ty::BODY).color(t.bad));
    }
    if let Some(copied) = copied_line(t, s) {
        out = out.child(copied);
    }
    out
}

fn nothing_found(t: &Tokens, query: &str) -> El {
    col()
        .key("search/empty")
        .w_full()
        .items_center()
        .gap(4.0)
        .py(20.0)
        .child(text("Nothing found").font(ty::LEAD).color(t.text))
        .child(text(format!("“{query}”")).font(ty::BODY).color(t.muted))
}

fn copied_line(t: &Tokens, s: &State) -> Option<El> {
    let (what, at) = s
        .copied
        .as_ref()
        .filter(|(k, _)| k.starts_with("search/"))?;
    (at.elapsed().as_secs_f64() < crate::home::COPIED_FOR).then(|| {
        text(format!(
            "Copied: {}",
            what.strip_prefix("search/copy/").unwrap_or("")
        ))
        .key("search/copied")
        .font(ty::MONO)
        .color(t.muted)
    })
}

fn group_view(t: &Tokens, s: &State, label: &str, group: &Group, index: &mut usize) -> El {
    let mut head = row()
        .gap(8.0)
        .center_y()
        .child(text(label.to_uppercase()).font(ty::TITLE).color(t.muted))
        .child(
            text(group.total.to_string())
                .font(ty::NUMBER)
                .color(t.faint),
        )
        .role("heading")
        .level(3)
        .label(format!("{label}, {}", group.total));
    if group.total > group.items.len() {
        head = head.child(el().grow(1.0)).child(
            text(format!("{} more", group.total - PER_GROUP))
                .font(ty::LABEL)
                .color(t.faint),
        );
    }
    let mut list = col()
        .key(format!("search/{}", label.to_lowercase()))
        .role("list")
        .label(label.to_owned())
        .gap(2.0);
    for item in &group.items {
        list = list.child(row_view(t, s, item, *index));
        *index += 1;
    }
    col().gap(6.0).child(head).child(list)
}

fn row_view(t: &Tokens, s: &State, item: &Item, index: usize) -> El {
    let selected = s.search.selected == index;
    let action = item.action.clone();
    let key = item.key.clone();
    let mut r = col()
        .key(format!("search/row/{index}"))
        .role("button")
        .label(format!("{}: {}", item.title, item.detail))
        .a11y_selected(selected)
        .focusable(true)
        .hit()
        .w_full()
        .px(12.0)
        .py(8.0)
        .gap(2.0)
        .hover_fill(t.raised.alpha(0.5))
        .press_scale(0.99)
        .focus_ring(2.0, 0.0, t.bright)
        .on_press(move |s: &mut State, tx: &mut rune::Tx| s.activate(tx, &key, &action))
        .child(
            text(item.title.clone())
                .font(ty::LEAD)
                .color(t.text)
                .truncate(),
        )
        .child(
            text(item.detail.clone())
                .font(ty::BODY)
                .color(t.muted)
                .truncate(),
        );
    if selected {
        r = r
            .fill(t.raised)
            .border(1.0, t.edge_strong)
            .child(console::leading_bar(t));
    }
    r
}

/// The sheet's rows, flattened, for the arrow keys.
pub fn row_count(r: &Results) -> usize {
    r.rows().len()
}
