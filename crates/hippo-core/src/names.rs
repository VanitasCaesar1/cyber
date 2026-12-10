//! The names hippo answers to: one list, read by every detector.
//!
//! hippo is being renamed Cyber (`docs/designs/rename.md`). Transcripts
//! written before the rename never change, and the reports compare across
//! it, so a detector accepts both names for good. Every place that decides
//! "is this hippo?" asks this module, and none compares with a quoted name:
//! `tests/names_in_one_place.rs` fails on any that does.
//!
//! What this module does not decide: the home folder's rule (the design's
//! R2), and what hippo writes. Agent-facing text and the commands written
//! into settings say `hippo` through 1.x.

use std::ffi::{OsStr, OsString};
use std::path::Path;

/// The names of the program, the first the one hippo writes.
pub const PROGRAMS: [&str; 2] = ["hippo", "cyber"];

/// The folders under a person's home that can be hippo's home, in the order
/// they are looked at.
pub const HOME_DIRS: [&str; 2] = [".hippo", ".cyber"];

/// The variables that name the home, in the order the rule reads them
/// (design, The home).
pub const HOME_VARS: [&str; 2] = ["CYBER_HOME", "HIPPO_HOME"];

/// [`PROGRAMS`] as a regular expression group, for the detectors that match
/// text: `(?:hippo|cyber)`.
pub const PROGRAM_PATTERN: &str = "(?:hippo|cyber)";

/// Whether `base`, a program's base name (no folders), is hippo's.
pub fn is_program(base: &str) -> bool {
    PROGRAMS.contains(&base)
}

/// Whether the file name of `path` is hippo's: `/usr/local/bin/cyber`.
pub fn is_program_path(path: &str) -> bool {
    Path::new(path)
        .file_name()
        .and_then(OsStr::to_str)
        .is_some_and(is_program)
}

/// Whether `text` names hippo anywhere, in a word or inside one
/// (`/opt/hippo/bin/hippo`). A cheap first test before an exact one.
pub fn mentions_program(text: &str) -> bool {
    PROGRAMS.iter().any(|p| text.contains(p))
}

/// A bare tool's name without hippo's prefix: `hippo_ask` and `cyber_ask`
/// are `ask`. `None` for a name that has no such prefix, and for an MCP
/// tool (`mcp__hippo__hippo_ask`), which is not counted under either name.
pub fn tool_base(name: &str) -> Option<&str> {
    PROGRAMS
        .iter()
        .find_map(|p| name.strip_prefix(p)?.strip_prefix('_'))
        .filter(|rest| !rest.is_empty())
}

/// Whether `tool` is the tool that loads a chip, as an agent names it:
/// `hippo_chip` or `cyber_chip`, bare or from an MCP server
/// (`mcp__hippo__hippo_chip`).
pub fn is_chip_tool(tool: &str) -> bool {
    tool.rsplit("__").next().and_then(tool_base) == Some("chip")
}

/// Whether `line` is the first line of a chip loaded: `hippo chip: ` or
/// `cyber chip: ` and the chip's name. A miss (`hippo: …`) is not.
pub fn is_chip_line(line: &str) -> bool {
    PROGRAMS.iter().any(|p| {
        line.strip_prefix(p)
            .is_some_and(|rest| rest.starts_with(" chip: "))
    })
}

/// Whether `text` is a line hippo printed, read back: it starts with a
/// program's name as a word (`hippo has not read …`, `cyber: …`).
pub fn is_own_line(text: &str) -> bool {
    let text = text.trim_start();
    PROGRAMS.iter().any(|p| {
        text.strip_prefix(p).is_some_and(|rest| {
            rest.chars()
                .next()
                .is_none_or(|c| !(c.is_alphanumeric() || c == '_' || c == '-' || c == '.'))
        })
    })
}

/// Whether `name` is the `name` of a hook entry hippo writes: `hippo-<sub>`
/// or `hippo-guard` (Gemini CLI lists hooks by name), under either name.
pub fn is_entry_name(name: &str) -> bool {
    PROGRAMS.iter().any(|p| {
        name.strip_prefix(p)
            .and_then(|rest| rest.strip_prefix('-'))
            .is_some_and(|sub| !sub.is_empty())
    })
}

/// Whether `dir`, a folder's name under the person's home, is a possible
/// hippo home: `.hippo` or `.cyber`.
pub fn is_home_dir(dir: &str) -> bool {
    HOME_DIRS.contains(&dir)
}

/// The value of the variable that names the home, when it is set and not
/// empty. The one place a home variable is read; the design's R2 replaces
/// the body with the rule over [`HOME_VARS`].
pub fn home_override() -> Option<OsString> {
    std::env::var_os("HIPPO_HOME").filter(|dir| !dir.is_empty())
}

/// The name this process was run under, for messages that say how to run
/// something: `cyber` when the program's first argument is a file named
/// `cyber`, else `hippo`.
pub fn invoked() -> &'static str {
    invoked_as(std::env::args_os().next().as_deref())
}

/// [`invoked`] for a given first argument.
pub fn invoked_as(arg0: Option<&OsStr>) -> &'static str {
    let named = arg0
        .and_then(|a| Path::new(a).file_name())
        .and_then(OsStr::to_str);
    PROGRAMS
        .iter()
        .skip(1)
        .find(|p| named == Some(**p))
        .copied()
        .unwrap_or(PROGRAMS[0])
}

#[cfg(test)]
mod tests {
    use super::*;
    use regex::Regex;

    #[test]
    fn both_names_are_programs() {
        assert!(is_program("hippo") && is_program("cyber"));
        assert!(!is_program("hippo-guard") && !is_program("cyberpunk") && !is_program(""));
        assert!(is_program_path("/usr/local/bin/cyber"));
        assert!(is_program_path("hippo"));
        assert!(!is_program_path("/usr/local/bin/hippo.away"));
    }

    #[test]
    fn the_pattern_is_the_list() {
        let re = Regex::new(&format!("^{PROGRAM_PATTERN}$")).unwrap();
        for p in PROGRAMS {
            assert!(re.is_match(p));
        }
        assert!(!re.is_match("hippos") && !re.is_match("other"));
        assert_eq!(
            PROGRAM_PATTERN,
            format!("(?:{})", PROGRAMS.join("|")),
            "PROGRAM_PATTERN lists every program"
        );
    }

    #[test]
    fn mentions_either_name_anywhere() {
        assert!(mentions_program("/opt/hippo/bin/hippo hook prompt"));
        assert!(mentions_program("cyber hook prompt"));
        assert!(!mentions_program("team-tool start"));
    }

    #[test]
    fn a_bare_tool_loses_its_prefix_under_either_name() {
        assert_eq!(tool_base("hippo_ask"), Some("ask"));
        assert_eq!(tool_base("cyber_ask"), Some("ask"));
        assert_eq!(tool_base("cyber_chip"), Some("chip"));
        // MCP tools are not bare, and are not counted under either name.
        assert_eq!(tool_base("mcp__hippo__hippo_ask"), None);
        assert_eq!(tool_base("mcp__cyber__cyber_ask"), None);
        assert_eq!(tool_base("ask"), None);
        assert_eq!(tool_base("hippo_"), None);
        assert_eq!(tool_base("hippo"), None);
        assert_eq!(tool_base("cyberpunk_ask"), None);
    }

    #[test]
    fn chips_are_asked_for_and_loaded_under_either_name() {
        for tool in [
            "hippo_chip",
            "cyber_chip",
            "mcp__hippo__hippo_chip",
            "mcp__cyber__cyber_chip",
        ] {
            assert!(is_chip_tool(tool), "{tool}");
        }
        for tool in [
            "chip",
            "hippo_ask",
            "mcp__hippo__hippo_ask",
            "other_chip",
            "",
        ] {
            assert!(!is_chip_tool(tool), "{tool}");
        }
        assert!(is_chip_line("hippo chip: craft"));
        assert!(is_chip_line("cyber chip: craft"));
        for line in [
            "hippo: no chip named craft",
            "cyber: no chip",
            "hippo chip craft",
            "the hippo chip: x",
        ] {
            assert!(!is_chip_line(line), "{line}");
        }
    }

    #[test]
    fn own_lines_start_with_a_name_as_a_word() {
        for line in [
            "hippo has not read this session",
            "cyber has not read this session",
            "  hippo: chip craft",
            "cyber",
        ] {
            assert!(is_own_line(line), "{line}");
        }
        for line in [
            "hippopotamus has not read",
            "cyber-guard says",
            "hippo_ask",
            "the hippo has not read",
            "",
        ] {
            assert!(!is_own_line(line), "{line}");
        }
    }

    #[test]
    fn entry_names_are_a_name_and_a_sub() {
        for name in [
            "hippo-prompt",
            "cyber-prompt",
            "hippo-guard",
            "cyber-guard",
            "hippo-session-start",
        ] {
            assert!(is_entry_name(name), "{name}");
        }
        for name in ["hippo", "cyber", "hippo-", "hippo_guard", "other-guard", ""] {
            assert!(!is_entry_name(name), "{name}");
        }
    }

    #[test]
    fn homes_are_the_two_dot_folders() {
        assert!(is_home_dir(".hippo") && is_home_dir(".cyber"));
        assert!(!is_home_dir(".claude") && !is_home_dir("hippo"));
    }

    #[test]
    fn the_name_run_under_is_cyber_only_for_a_cyber_file() {
        let name = |s: &str| invoked_as(Some(OsStr::new(s)));
        assert_eq!(name("cyber"), "cyber");
        assert_eq!(name("/Users/me/.local/bin/cyber"), "cyber");
        assert_eq!(name("hippo"), "hippo");
        assert_eq!(name("/Users/me/.local/bin/hippo"), "hippo");
        assert_eq!(name("cargo-test-4f2a"), "hippo");
        assert_eq!(invoked_as(None), "hippo");
    }
}
