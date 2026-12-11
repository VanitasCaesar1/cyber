use rune::El;

use super::console;
use crate::tokens::Tokens;

pub fn skill_switch(t: &Tokens, key: &str, label: &str, on: bool, enabled: bool) -> El {
    console::toggle(t, key, label, on, enabled)
}
