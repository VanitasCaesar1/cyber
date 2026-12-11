use rune::El;

use super::console;
use crate::tokens::Tokens;

pub fn auto_keep(t: &Tokens, on: bool) -> El {
    console::square_switch(t, "auto-keep", "Automatic keeping", on, true)
}
