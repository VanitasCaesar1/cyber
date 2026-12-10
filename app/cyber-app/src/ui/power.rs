//! The auto-keep switch: the console's square switch (`docs/designs/app-console.md`, Components)
//! named "Automatic keeping". The caller chains `on_press` on the result; the whole switch is the
//! press target.
//!
//! Fallback if Rune could not draw it (desktop.md): the kit's `Switch`.

use rune::El;

use super::console;
use crate::tokens::Tokens;

/// The switch, `on` or off. The accessible name is "Automatic keeping", a switch with a
/// checked state, so a screen reader says "on" or "off".
pub fn auto_keep(t: &Tokens, on: bool) -> El {
    console::square_switch(t, "auto-keep", "Automatic keeping", on, true)
}
