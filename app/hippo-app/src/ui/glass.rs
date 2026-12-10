//! Glass: the tile, the sub-card, the tile title, the chip, and the capsule and
//! round buttons.
//!
//! "Glass is drawn, not blurred" (desktop.md): a gradient fill, a 1-point
//! highlight along the top edge, a soft border and a shadow, so it looks the same
//! on every GPU and in headless renders.

use rune::{Color, El, Shadow, canvas_with, col, el, row, text};

use super::ty;
use crate::tokens::{Tokens, space};

fn glass_surface(e: El, fill: [Color; 2], t: &Tokens, radius: f32) -> El {
    e.radius(radius)
        .continuous_corners()
        .gradient(fill[0], fill[1])
        .border(1.0, t.edge)
        // The 1-point line along the top edge.
        .box_shadow(Shadow {
            y: 1.0,
            blur: 0.0,
            color: t.highlight,
            inset: true,
            ..Shadow::default()
        })
}

/// A bento tile: tinted glass with 22-point corners, a soft border, a highlight and a shadow.
pub fn tile(t: &Tokens) -> El {
    let (y, blur, color) = t.shadow;
    glass_surface(
        col().padding(20.0).gap(10.0),
        t.glass,
        t,
        space::TILE_RADIUS,
    )
    .shadow(y, blur, color)
}

/// A glass sub-card: 16-point corners, raised glass. Repository cards, needs-you items, evidence.
pub fn subcard(t: &Tokens) -> El {
    glass_surface(
        col().padding(14.0).gap(6.0),
        t.glass_raised,
        t,
        space::SUBCARD_RADIUS,
    )
}

/// A tile's title: at most two uppercase lines, the lead tile's first line in lime.
/// Its accessible name is the sentence-case words, so a screen reader reads words, not letters.
pub fn tile_title(t: &Tokens, first: &str, second: Option<&str>, lead: bool) -> El {
    let first_colour = if lead { t.you_mark } else { t.muted };
    let mut name = first.to_string();
    let mut lines = col().gap(2.0).child(
        text(first.to_uppercase())
            .font(ty::TITLE)
            .color(first_colour),
    );
    if let Some(second) = second {
        name.push_str(": ");
        name.push_str(second);
        lines = lines.child(text(second.to_uppercase()).font(ty::TITLE).color(t.muted));
    }
    lines.role("heading").level(2).label(sentence_case(&name))
}

/// "HIPPO IS WORKING" is read as "Hippo is working": the first letter up, the rest as written.
fn sentence_case(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// A chip: a capsule badge with an optional dot, for tile footers, kinds and agents.
pub fn chip(t: &Tokens, label: &str, dot: Option<Color>) -> El {
    let mut r = row()
        .h(24.0)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .radius(12.0)
        .gradient(t.glass_raised[0], t.glass_raised[1])
        .border(1.0, t.edge);
    if let Some(c) = dot {
        r = r.child(el().size(6.0, 6.0).radius(3.0).fill(c));
    }
    r.child(text(label).font(ty::LABEL).color(t.text))
}

/// A capsule button: fully round, uppercase label. Lime when it is the screen's one primary
/// action. Its accessible name is the label in sentence case.
pub fn capsule_button(t: &Tokens, key: &str, label: &str, primary: bool) -> El {
    let (fill, ink) = if primary {
        (t.you_fill, t.you_ink)
    } else {
        (t.glass_raised[0], t.text)
    };
    let mut b = row()
        .key(key.to_string())
        .role("button")
        .label(label.to_string())
        .focusable(true)
        .hit()
        .h(32.0)
        .px(16.0)
        .center()
        .radius(16.0)
        .fill(fill)
        .child(text(label.to_uppercase()).font(ty::TITLE).color(ink))
        .press_scale(0.97)
        .focus_ring(2.0, 2.0, t.you_mark);
    b = if primary {
        b.hover_brightness(1.06).press_brightness(0.94)
    } else {
        b.border(1.0, t.edge_strong)
            .hover_fill(t.glass_raised[0].alpha(0.22))
            .press_fill(t.glass_raised[1])
    };
    b
}

/// A round icon button with an optional lime dot, as the top bar's search and bell. An
/// icon-only control needs an accessible name, so the name is not optional.
pub fn round_button(t: &Tokens, key: &str, name: &str, glyph: El, dot: bool) -> El {
    let mut b = row()
        .key(key.to_string())
        .role("button")
        .label(name.to_string())
        .focusable(true)
        .hit()
        .size(36.0, 36.0)
        .center()
        .radius(18.0)
        .gradient(t.glass_raised[0], t.glass_raised[1])
        .border(1.0, t.edge_strong)
        .hover_border(t.muted)
        .press_scale(0.94)
        .focus_ring(2.0, 2.0, t.you_mark)
        .child(glyph);
    if dot {
        // Drawn from real state only: the caller passes `dot` when something needs the person.
        b = b.child(
            el().key(format!("{key}/dot"))
                .absolute(24.0, 4.0)
                .size(8.0, 8.0)
                .radius(4.0)
                .fill(t.you_mark),
        );
    }
    b
}

/// The search glyph: a lens and its handle.
pub fn search_glyph(t: &Tokens) -> El {
    let ink = t.text;
    canvas_with(move |[w, h], _| {
        let s = w.min(h) / 24.0;
        let (cx, cy, r) = (10.5 * s, 10.5 * s, 6.5 * s);
        let ring: Vec<[f32; 2]> = (0..48)
            .map(|i| {
                let a = i as f32 / 48.0 * std::f32::consts::TAU;
                [cx + r * a.cos(), cy + r * a.sin()]
            })
            .collect();
        rune::Shape::new()
            .stroke_with(ring, true, 1.8, rune::LineCap::Round, ink)
            .line(
                [15.5 * s, 15.5 * s],
                [20.0 * s, 20.0 * s],
                1.8,
                rune::LineCap::Round,
                ink,
            )
    })
    .size(18.0, 18.0)
}

/// The bell glyph.
pub fn bell_glyph(t: &Tokens) -> El {
    let ink = t.text;
    // Stroke widths stay in points when a view box stretches the path.
    canvas_with(move |_, _| {
        rune::Shape::new()
            .stroke_svg("M6 17V11a6 6 0 0 1 12 0v6", 1.8, rune::LineCap::Round, ink)
            .stroke_svg("M4 17h16", 1.8, rune::LineCap::Round, ink)
            .stroke_svg("M10 20.5a2 2 0 0 0 4 0", 1.8, rune::LineCap::Round, ink)
            .view_box(24.0, 24.0)
    })
    .size(18.0, 18.0)
}
