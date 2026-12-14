use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

pub const PROGRAM: &str = "cyber";

pub const SYNC_PROGRAM: &str = "cyber-sync";

pub fn is_sync_program(base: &str) -> bool {
    base == SYNC_PROGRAM
}

pub const HOME_DIR: &str = ".cyber";

pub const HOME_VAR: &str = "CYBER_HOME";

pub const PROGRAM_PATTERN: &str = "cyber";

pub fn is_program(base: &str) -> bool {
    base == PROGRAM
}

pub fn is_program_path(path: &str) -> bool {
    Path::new(path)
        .file_name()
        .and_then(OsStr::to_str)
        .is_some_and(is_program)
}

pub fn mentions_program(text: &str) -> bool {
    text.contains(PROGRAM)
}

pub fn tool_base(name: &str) -> Option<&str> {
    name.strip_prefix(PROGRAM)?
        .strip_prefix('_')
        .filter(|rest| !rest.is_empty())
}

pub fn is_chip_tool(tool: &str) -> bool {
    tool.rsplit("__").next().and_then(tool_base) == Some("chip")
}

pub fn is_chip_line(line: &str) -> bool {
    line.strip_prefix(PROGRAM)
        .is_some_and(|rest| rest.starts_with(" chip: "))
}

pub fn is_own_line(text: &str) -> bool {
    text.trim_start().strip_prefix(PROGRAM).is_some_and(|rest| {
        rest.chars()
            .next()
            .is_none_or(|c| !(c.is_alphanumeric() || c == '_' || c == '-' || c == '.'))
    })
}

pub fn is_entry_name(name: &str) -> bool {
    name.strip_prefix(PROGRAM)
        .and_then(|rest| rest.strip_prefix('-'))
        .is_some_and(|sub| !sub.is_empty())
}

pub fn is_home_dir(dir: &str) -> bool {
    dir == HOME_DIR
}

pub fn home_override() -> Option<OsString> {
    std::env::var_os(HOME_VAR).filter(|dir| !dir.is_empty())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeRule {
    Var,
    Default,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeChoice {
    pub path: PathBuf,
    pub rule: HomeRule,
}

pub fn home_choice(var: Option<&OsStr>, user_home: Option<&Path>) -> Option<HomeChoice> {
    if let Some(path) = var.filter(|dir| !dir.is_empty()).map(PathBuf::from) {
        return Some(HomeChoice {
            path,
            rule: HomeRule::Var,
        });
    }
    Some(HomeChoice {
        path: user_home?.join(HOME_DIR),
        rule: HomeRule::Default,
    })
}

pub fn home(var: Option<&OsStr>, user_home: Option<&Path>) -> Option<PathBuf> {
    home_choice(var, user_home).map(|c| c.path)
}

pub fn home_choice_from_env(user_home: Option<&Path>) -> Option<HomeChoice> {
    home_choice(home_override().as_deref(), user_home)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_is_a_program() {
        assert!(is_program("cyber"));
        assert!(!is_program("cyber-guard") && !is_program("cyberpunk") && !is_program(""));
        assert!(is_program_path("/usr/local/bin/cyber"));
        assert!(is_program_path("cyber"));
        assert!(!is_program_path("/usr/local/bin/cyber.away"));
    }

    #[test]
    fn mentions_the_name_anywhere() {
        assert!(mentions_program("/opt/cyber/bin/cyber hook prompt"));
        assert!(mentions_program("cyber hook prompt"));
        assert!(!mentions_program("team-tool start"));
    }

    #[test]
    fn a_bare_tool_loses_its_prefix() {
        assert_eq!(tool_base("cyber_ask"), Some("ask"));
        assert_eq!(tool_base("cyber_chip"), Some("chip"));
        assert_eq!(tool_base("mcp__cyber__cyber_ask"), None);
        assert_eq!(tool_base("ask"), None);
        assert_eq!(tool_base("cyber_"), None);
        assert_eq!(tool_base("cyber"), None);
        assert_eq!(tool_base("cyberpunk_ask"), None);
    }

    #[test]
    fn chips_are_asked_for_and_loaded() {
        for tool in ["cyber_chip", "mcp__cyber__cyber_chip"] {
            assert!(is_chip_tool(tool), "{tool}");
        }
        for tool in [
            "chip",
            "cyber_ask",
            "mcp__cyber__cyber_ask",
            "other_chip",
            "",
        ] {
            assert!(!is_chip_tool(tool), "{tool}");
        }
        assert!(is_chip_line("cyber chip: craft"));
        for line in [
            "cyber: no chip named craft",
            "cyber: no chip",
            "cyber chip craft",
            "the cyber chip: x",
        ] {
            assert!(!is_chip_line(line), "{line}");
        }
    }

    #[test]
    fn own_lines_start_with_the_name_as_a_word() {
        for line in [
            "cyber has not read this session",
            "  cyber: chip craft",
            "cyber",
        ] {
            assert!(is_own_line(line), "{line}");
        }
        for line in [
            "hippopotamus has not read",
            "cyber-guard says",
            "cyber_ask",
            "the cyber has not read",
            "",
        ] {
            assert!(!is_own_line(line), "{line}");
        }
    }

    #[test]
    fn entry_names_are_a_name_and_a_sub() {
        for name in ["cyber-prompt", "cyber-guard", "cyber-session-start"] {
            assert!(is_entry_name(name), "{name}");
        }
        for name in ["cyber", "cyber-", "cyber_guard", "other-guard", ""] {
            assert!(!is_entry_name(name), "{name}");
        }
    }

    #[test]
    fn the_home_is_the_variable_else_the_dot_folder() {
        assert!(is_home_dir(".cyber"));
        assert!(!is_home_dir(".claude") && !is_home_dir("cyber"));
        let user = Path::new("/u");
        assert_eq!(
            home(Some(OsStr::new("/h")), Some(user)),
            Some(PathBuf::from("/h"))
        );
        assert_eq!(
            home(Some(OsStr::new("")), Some(user)),
            Some(PathBuf::from("/u/.cyber"))
        );
        assert_eq!(home(None, Some(user)), Some(PathBuf::from("/u/.cyber")));
        assert_eq!(home(None, None), None);
        assert_eq!(
            home(Some(OsStr::new("/h")), None),
            Some(PathBuf::from("/h"))
        );
    }
}
