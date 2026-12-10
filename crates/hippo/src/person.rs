//! Which name a command's messages say (`docs/designs/rename.md`, Text).
//!
//! What a person reads says the name the program was run under: run as
//! `cyber doctor`, its rows and the commands it suggests say `cyber …`; run
//! as `hippo doctor`, `hippo …`. What an agent reads says `hippo`, whatever
//! the name: People's allow rules and Codex's prefix rules name `hippo`, and
//! an agent told to run `cyber ask` would be prompted, or refused headless.
//!
//! Each command has one [`Voice`], set once in `main`:
//!
//! * [`Voice::Person`]: the command's own messages. Its `println!`,
//!   `print!`, `eprintln!` and `eprint!` go through [`hippo_core::names::say`],
//!   because this module's macros shadow std's for the whole binary.
//! * [`Voice::Reader`]: a command that prints what agents and the index
//!   hold (transcript turns, a rule's text, a start block). Its output is
//!   data and stays as it is; only its errors say the name, and the few hints
//!   it prints to a person call [`say`] by hand.
//! * [`Voice::Agent`]: hooks, the guard, the MCP server and the commands an
//!   agent runs for its start block and searches. Nothing is renamed.
//!
//! Run as `hippo`, [`say`] changes nothing.

use std::borrow::Cow;
use std::sync::atomic::{AtomicU8, Ordering};

/// Who a command's messages are for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Voice {
    /// An agent: `hippo`, whatever the name.
    Agent = 0,
    /// A person reading the command's own messages: the name it was run as.
    Person = 1,
    /// A person reading errors, with data on stdout that stays as it is.
    Reader = 2,
}

static VOICE: AtomicU8 = AtomicU8::new(Voice::Agent as u8);

/// Sets the voice of the command that is about to run.
pub fn set(voice: Voice) {
    VOICE.store(voice as u8, Ordering::Relaxed);
}

fn voice() -> Voice {
    match VOICE.load(Ordering::Relaxed) {
        1 => Voice::Person,
        2 => Voice::Reader,
        _ => Voice::Agent,
    }
}

/// `text` in the name the program was run as, when the command speaks to a
/// person. For a hint a [`Voice::Reader`] command prints by hand.
pub fn say(text: &str) -> Cow<'_, str> {
    hippo_core::names::say(text)
}

/// Standard output's text for the current command.
pub fn out(text: &str) -> Cow<'_, str> {
    if voice() == Voice::Person {
        say(text)
    } else {
        Cow::Borrowed(text)
    }
}

/// Standard error's text for the current command.
pub fn err(text: &str) -> Cow<'_, str> {
    if voice() == Voice::Agent {
        Cow::Borrowed(text)
    } else {
        say(text)
    }
}

// The macros shadow std's through the binary: textual scope beats the
// prelude. Each formats first, so a `{x}` in the string is still captured.
macro_rules! println {
    () => { ::std::println!() };
    ($($arg:tt)*) => { ::std::println!("{}", $crate::person::out(&format!($($arg)*))) };
}
macro_rules! print {
    ($($arg:tt)*) => { ::std::print!("{}", $crate::person::out(&format!($($arg)*))) };
}
macro_rules! eprintln {
    () => { ::std::eprintln!() };
    ($($arg:tt)*) => { ::std::eprintln!("{}", $crate::person::err(&format!($($arg)*))) };
}
