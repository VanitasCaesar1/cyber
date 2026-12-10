//! The name a person reads. The engine's messages say `hippo`, which agents and their allow
//! rules still see through 1.x (`docs/designs/rename.md`, Text); the window says Cyber.

/// The subcommands a message may tell a person to run, so `hippo chip list` becomes
/// `cyber chip list` and a bare `hippo` becomes the product's name.
const SUBCOMMANDS: &[&str] = &[
    "ask", "chip", "config", "context", "doctor", "dream", "hooks", "init", "lessons", "recall",
    "schedule", "setup", "show", "skills", "stats",
];

/// `line` as a person reads it: the CLI's `hippo: ` prefix gone, a command it names run as
/// `cyber …` and the product called Cyber. Paths and files (`.hippo`, `hippo.toml`,
/// `$HIPPO_HOME`) are the file contract and stay as they are.
pub fn plain(line: &str) -> String {
    let [old, new] = hippo_core::names::PROGRAMS;
    let line = line
        .strip_prefix(old)
        .and_then(|rest| rest.strip_prefix(": "))
        .unwrap_or(line);
    let mut out = String::with_capacity(line.len());
    let mut skip = 0;
    for (at, c) in line.char_indices() {
        if skip > 0 {
            skip -= 1;
            continue;
        }
        let starts = line[at..].starts_with(old)
            && !line[..at].chars().next_back().is_some_and(is_name_char)
            && ends_the_word(&line[at + old.len()..]);
        if starts {
            let next = line[at + old.len()..].strip_prefix(' ').unwrap_or("");
            let word: String = next.chars().take_while(char::is_ascii_lowercase).collect();
            out.push_str(if SUBCOMMANDS.contains(&word.as_str()) {
                new
            } else {
                "Cyber"
            });
            skip = old.len() - 1;
        } else {
            out.push(c);
        }
    }
    out
}

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | '/' | '~' | '$')
}

/// After `hippo`: the word ends, and a `.` ends it only at the end of a sentence.
fn ends_the_word(rest: &str) -> bool {
    match rest.chars().next() {
        None => true,
        Some('.') => rest[1..].chars().next().is_none_or(char::is_whitespace),
        Some(c) => !is_name_char(c),
    }
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn the_product_and_its_commands_say_cyber() {
        assert_eq!(
            plain("hippo: no chip named crafts."),
            "no chip named crafts."
        );
        assert_eq!(
            plain("Chips: craft (cyber chip list)."),
            "Chips: craft (cyber chip list)."
        );
        assert_eq!(
            plain("is being written by another Cyber."),
            "is being written by another Cyber."
        );
        assert_eq!(plain("Cyber can't read it"), "Cyber can't read it");
    }

    #[test]
    fn files_and_paths_keep_their_names() {
        let kept = "see ~/.hippo/config.toml, hippo.toml, $HIPPO_HOME and .hippo/chips, hippo-core";
        assert_eq!(plain(kept), kept);
    }
}
