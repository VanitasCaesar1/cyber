use rune::El;

use super::console;
use crate::tokens::Tokens;

pub fn skill_switch(t: &Tokens, key: &str, label: &str, on: bool, enabled: bool) -> El {
    console::square_switch(t, key, label, on, enabled)
}
