//! The auto-keep switch: a `Toggle` drawn as a round power button with an On/Off capsule.
//! The button and the capsule both toggle.
//!
//! Fallback if Rune could not draw it (desktop.md): the kit's `Switch`.

use rune::{El, LineCap, Shape, canvas_with, row, text};

use super::ty;
use crate::tokens::Tokens;

/// The power glyph: a broken ring with a stroke through its gap.
fn power_glyph(ink: rune::Color) -> El {
    canvas_with(move |_, _| {
        Shape::new()
            .stroke_svg("M12 3v8", 2.0, LineCap::Round, ink)
            .stroke_svg("M7.2 6.6a7.5 7.5 0 1 0 9.6 0", 2.0, LineCap::Round, ink)
            .view_box(24.0, 24.0)
    })
    .size(20.0, 20.0)
}

/// The switch, `on` or off. `press` is what a click on the button or the capsule does; the
/// caller gives both the same handler through `on_toggle`. The accessible name is
/// "Automatic keeping", a switch with a checked state, so a screen reader says "on" or "off".
pub fn auto_keep<S: 'static>(t: &Tokens, on: bool, on_toggle: fn(&mut S)) -> El {
    let (fill, ink) = if on {
        (t.you_fill, t.you_ink)
    } else {
        (t.glass_raised[0], t.muted)
    };
    let button = row()
        .key("auto-keep/button")
        .size(44.0, 44.0)
        .center()
        .radius(22.0)
        .fill(fill)
        .border(1.0, if on { t.you_fill } else { t.edge_strong })
        .child(power_glyph(ink))
        .press_scale(0.94);
    let capsule = row()
        .key("auto-keep/capsule")
        .h(28.0)
        .px(4.0)
        .gap(2.0)
        .center_y()
        .radius(14.0)
        .border(1.0, t.edge_strong)
        .child(segment(t, "On", on))
        .child(segment(t, "Off", !on));
    row()
        .key("auto-keep")
        .role("switch")
        .label("Automatic keeping")
        .checked(on)
        .focusable(true)
        .hit()
        .gap(10.0)
        .center_y()
        .focus_ring(2.0, 3.0, t.you_mark)
        .on_press(on_toggle)
        .child(button)
        .child(capsule)
}

fn segment(t: &Tokens, label: &str, active: bool) -> El {
    let (fill, ink) = if active {
        (t.you_fill, t.you_ink)
    } else {
        (rune::Color::TRANSPARENT, t.muted)
    };
    row()
        .h(20.0)
        .px(8.0)
        .center()
        .radius(10.0)
        .fill(fill)
        .child(text(label.to_uppercase()).font(ty::TITLE).color(ink))
}
