//! The names hippo answers to: one list, read by every detector.
//!
//! hippo is being renamed Cyber (`docs/designs/rename.md`). Transcripts
//! written before the rename never change, and the reports compare across
//! it, so a detector accepts both names for good. Every place that decides
//! "is this hippo?" asks this module, and none compares with a quoted name:
//! `tests/names_in_one_place.rs` fails on any that does.
//!
//! It also owns the home rule ([`home`]): which folder is hippo's home, the
//! same answer in every place that asks. What this module does not decide
//! is what hippo writes: agent-facing text and the commands written into
//! settings say `hippo` through 1.x.

use std::borrow::Cow;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};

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

/// Whether the file name of `path` is the second name, `cyber`: what 1.0
/// never writes into an agent's settings, and `doctor` lists
/// (`rename.md`, Rollback, step 1).
pub fn is_second_program_path(path: &str) -> bool {
    Path::new(path)
        .file_name()
        .and_then(OsStr::to_str)
        .is_some_and(|base| base == PROGRAMS[1])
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

/// The value of the variable that names the home, when one is set and not
/// empty: `CYBER_HOME`, else `HIPPO_HOME` (steps 1 and 2 of [`home`]). The
/// one place a home variable is read.
pub fn home_override() -> Option<OsString> {
    let (cyber, hippo) = home_vars();
    cyber.or(hippo)
}

/// The two home variables as set, `CYBER_HOME` then `HIPPO_HOME`, each
/// `None` when unset or empty.
pub fn home_vars() -> (Option<OsString>, Option<OsString>) {
    let read = |name: &str| std::env::var_os(name).filter(|dir| !dir.is_empty());
    (read(HOME_VARS[0]), read(HOME_VARS[1]))
}

/// What chose the home (design, The home).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeRule {
    /// `CYBER_HOME` is set.
    CyberHome,
    /// `HIPPO_HOME` is set, and `CYBER_HOME` is not.
    HippoHome,
    /// Neither is set, and `~/.hippo` is set up: an upgrader keeps it.
    SetUpHippo,
    /// Neither is set and `~/.hippo` is not set up: a new install.
    NewInstall,
}

/// The chosen home and the rule that chose it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeChoice {
    pub path: PathBuf,
    pub rule: HomeRule,
}

/// Whether `dir` is a *set up* home (design, Terms): it holds `config.toml`,
/// or the person's own guard rules, `guard/machine.toml`. `index.sqlite`, a
/// guard check's `guard/compiled.json` and `accepted/`, chips and an empty
/// folder do not count, so nothing but a person's own setup moves a home.
/// At most two `stat` calls.
pub fn is_set_up(dir: &Path) -> bool {
    dir.join("config.toml").is_file() || dir.join("guard").join("machine.toml").is_file()
}

/// The home rule, with its reason. `cyber_home` and `hippo_home` are the
/// variables' values (an empty one counts as unset), `user_home` the
/// person's home folder.
///
/// 1.  `CYBER_HOME`.
/// 2.  Otherwise `HIPPO_HOME`.
/// 3.  Otherwise `~/.hippo`, if it is [set up](is_set_up).
/// 4.  Otherwise `~/.cyber`.
///
/// `None` only when neither variable is set and there is no `user_home`.
pub fn home_choice(
    cyber_home: Option<&OsStr>,
    hippo_home: Option<&OsStr>,
    user_home: Option<&Path>,
) -> Option<HomeChoice> {
    let set = |v: Option<&OsStr>| v.filter(|dir| !dir.is_empty()).map(PathBuf::from);
    if let Some(path) = set(cyber_home) {
        return Some(HomeChoice {
            path,
            rule: HomeRule::CyberHome,
        });
    }
    if let Some(path) = set(hippo_home) {
        return Some(HomeChoice {
            path,
            rule: HomeRule::HippoHome,
        });
    }
    let user_home = user_home?;
    let old = user_home.join(HOME_DIRS[0]);
    Some(if is_set_up(&old) {
        HomeChoice {
            path: old,
            rule: HomeRule::SetUpHippo,
        }
    } else {
        HomeChoice {
            path: user_home.join(HOME_DIRS[1]),
            rule: HomeRule::NewInstall,
        }
    })
}

/// [`home_choice`]'s folder.
pub fn home(
    cyber_home: Option<&OsStr>,
    hippo_home: Option<&OsStr>,
    user_home: Option<&Path>,
) -> Option<PathBuf> {
    home_choice(cyber_home, hippo_home, user_home).map(|c| c.path)
}

/// The home this process finds: the rule over the real variables.
pub fn home_choice_from_env(user_home: Option<&Path>) -> Option<HomeChoice> {
    let (cyber, hippo) = home_vars();
    home_choice(cyber.as_deref(), hippo.as_deref(), user_home)
}

/// What the home rule leaves for a person to look at (design, The home, "the
/// cases that remain"). `doctor` prints each; hooks print none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HomeWarning {
    /// `~/.hippo` and `~/.cyber` are each set up, and are not one folder.
    BothSetUp { hippo: PathBuf, cyber: PathBuf },
    /// One of the two folders is not the home and is not empty: what it
    /// holds (chips, notes) is not read.
    UnusedNotEmpty { folder: PathBuf },
    /// Both variables are set, to different folders. `CYBER_HOME` wins.
    VarsDiffer { cyber: PathBuf, hippo: PathBuf },
}

/// The warnings for `used`, the home the rule chose. Reads the two folders
/// under `user_home`, and nothing else.
pub fn home_warnings(
    cyber_home: Option<&OsStr>,
    hippo_home: Option<&OsStr>,
    user_home: Option<&Path>,
    used: &Path,
) -> Vec<HomeWarning> {
    let mut out = Vec::new();
    let set = |v: Option<&OsStr>| v.filter(|dir| !dir.is_empty()).map(PathBuf::from);
    if let (Some(cyber), Some(hippo)) = (set(cyber_home), set(hippo_home)) {
        if !same_folder(&cyber, &hippo) {
            out.push(HomeWarning::VarsDiffer { cyber, hippo });
        }
    }
    let Some(user_home) = user_home else {
        return out;
    };
    let hippo = user_home.join(HOME_DIRS[0]);
    let cyber = user_home.join(HOME_DIRS[1]);
    if same_folder(&hippo, &cyber) {
        return out;
    }
    let both = is_set_up(&hippo) && is_set_up(&cyber);
    if both {
        out.push(HomeWarning::BothSetUp {
            hippo: hippo.clone(),
            cyber: cyber.clone(),
        });
    }
    for folder in [hippo, cyber] {
        if !both && !same_folder(&folder, used) && has_entries(&folder) {
            out.push(HomeWarning::UnusedNotEmpty { folder });
        }
    }
    out
}

/// The same folder: by canonical path when both resolve, else as given. A
/// link to a folder and the folder are one (`~/.hippo` linked to
/// `~/.cyber`, the new-install rollback's state).
fn same_folder(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

/// Whether `dir` is a folder with anything in it.
fn has_entries(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_some())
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

/// `text` as a person reads it from the program that was run: every word
/// `hippo` that names the program becomes [`invoked`]'s name, so
/// `cyber doctor` says `run cyber hooks install` and `hippo doctor` says
/// `run hippo hooks install`. Only for person-facing text: agent-facing
/// text says `hippo` through 1.x whatever the name
/// (`docs/designs/rename.md`, Text).
pub fn say(text: &str) -> Cow<'_, str> {
    say_as(invoked(), text)
}

/// [`say`] for a given program name.
///
/// A word is the program's name when it stands alone: not inside a path
/// (`~/.hippo`, `/bin/hippo`, `.hippo/hippo.toml`), a file name
/// (`hippo.toml`), a longer name (`hippo-guard`, `hippo_ask`,
/// `min_hippo_version`) or an id (`hippo@hippo`). `Hippo` and `HIPPO_HOME`
/// are different words.
pub fn say_as<'a>(program: &str, text: &'a str) -> Cow<'a, str> {
    let name = PROGRAMS[0];
    if program == name || !text.contains(name) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + 8);
    let mut copied = 0;
    for (at, _) in text.match_indices(name) {
        let end = at + name.len();
        let before = text[..at].chars().next_back();
        let mut after = text[end..].chars();
        let next = after.next();
        let joins_before = before.is_some_and(|c| {
            c.is_alphanumeric() || matches!(c, '_' | '.' | '/' | '~' | '@' | '-' | '\\')
        });
        let joins_after = next
            .is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '@' | '/'))
            || (next == Some('.') && after.next().is_some_and(char::is_alphanumeric));
        if joins_before || joins_after {
            continue;
        }
        out.push_str(&text[copied..at]);
        out.push_str(program);
        copied = end;
    }
    out.push_str(&text[copied..]);
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use regex::Regex;

    #[test]
    fn say_renames_the_program_and_nothing_inside_a_path_or_a_longer_name() {
        let say = |t: &str| say_as("cyber", t).into_owned();
        assert_eq!(
            say("run hippo hooks install --agent codex; hippo's hooks (`hippo doctor`)."),
            "run cyber hooks install --agent codex; cyber's hooks (`cyber doctor`)."
        );
        for same in [
            "~/.hippo and ~/.cyber",
            "/usr/local/bin/hippo hook session-start",
            ".hippo/hippo.toml",
            "hippo-guard hippo_ask min_hippo_version hippo@hippo",
            "$HIPPO_HOME/config.toml, Hippo.app, github.com/VanitasCaesar1/hippo",
            "dev.hippo.ingest.log",
        ] {
            assert_eq!(say(same), same);
        }
        assert_eq!(say("by hippo."), "by cyber.");
        assert_eq!(say("hippo"), "cyber");
        assert_eq!(say("as hippo hook: hippo"), "as cyber hook: cyber");
        // Run as hippo, nothing changes, and nothing is copied.
        assert!(matches!(
            say_as("hippo", "run hippo ingest"),
            Cow::Borrowed(_)
        ));
    }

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
