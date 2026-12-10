//! A skill's switch: the console's square switch (`docs/designs/app-console.md`, Components) with
//! the word ON or OFF beside it (`docs/designs/desktop.md`, Settings › Skills). It only shows the
//! state the file holds; pressing it opens the confirmation sheet, and the knob moves when the
//! write has landed, never before.
//!
//! Fallback if Rune could not draw it (desktop.md): the kit's `Switch`.

use rune::El;

use super::console;
use crate::tokens::Tokens;

/// The switch for the skill `label` as `who` sees it, `on` or off. `enabled` is false when the
/// switch can't be pressed (no confirming person); its accessible name still says the state.
pub fn skill_switch(t: &Tokens, key: &str, label: &str, on: bool, enabled: bool) -> El {
    console::square_switch(t, key, label, on, enabled)
}
