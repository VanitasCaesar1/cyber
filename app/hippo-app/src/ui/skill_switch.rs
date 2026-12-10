//! A skill's switch: a small track with a knob and the word On or Off beside it
//! (`docs/designs/desktop.md`, Settings › Skills). It only shows the state the file holds; pressing
//! it opens the confirmation sheet, and the knob moves when the write has landed, never before.
//!
//! Fallback if Rune could not draw it (desktop.md): the kit's `Switch`.

use rune::{El, el, row, text};

use super::ty;
use crate::tokens::Tokens;

/// The switch for the skill `name` as `who` sees it, `on` or off. `enabled` is false when the
/// switch can't be pressed (no confirming person); its accessible name still says the state.
pub fn skill_switch(t: &Tokens, key: &str, label: &str, on: bool, enabled: bool) -> El {
    let (track, knob, border) = if on {
        (t.you_fill, t.you_ink, t.you_fill)
    } else {
        (t.glass_raised[0], t.muted, t.edge_strong)
    };
    // The knob sits at the end the state names: a spacer takes the rest of the track.
    let mut inner = row().w_full().h_full().center_y().px(3.0);
    if on {
        inner = inner.child(el().grow(1.0));
    }
    inner = inner.child(el().size(14.0, 14.0).radius(7.0).fill(knob));
    if !on {
        inner = inner.child(el().grow(1.0));
    }
    let mut r = row()
        .key(key.to_owned())
        .role("switch")
        .label(label.to_owned())
        .checked(on)
        .focusable(true)
        .hit()
        .h(28.0)
        .gap(8.0)
        .center_y()
        .focus_ring(2.0, 3.0, t.you_mark)
        .child(
            el().key(format!("{key}/track"))
                .size(38.0, 22.0)
                .radius(11.0)
                .fill(track)
                .border(1.0, border)
                .child(inner),
        )
        .child(
            text(if on { "ON" } else { "OFF" })
                .font(ty::TITLE)
                .color(if on { t.text } else { t.muted }),
        );
    if enabled {
        r = r
            .hover_brightness(1.08)
            .press_brightness(0.92)
            .press_scale(0.97);
    } else {
        r = r.disabled(true).opacity(0.5);
    }
    r
}
