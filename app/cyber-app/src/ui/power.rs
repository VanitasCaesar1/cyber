use rune::El;

use super::console;
use crate::tokens::Tokens;

pub fn auto_keep(t: &Tokens, on: bool) -> El {
    console::toggle(t, "auto-keep", "Automatic keeping", on, true)
}
