//! What Settings shows, read through `hippo-core` (desktop.md, Settings): each agent and
//! profile's hook, the memory sources, what learning and the schedule are set to, and the
//! home's path, size and free space.
//!
//! Settings is read-only in this stage. A control that would write a key or run a command
//! gives the command that does it instead, which the person copies. The design's commands are
//! the CLI's today (`hippo config set`, `hippo hooks install`); where the design names one
//! that does not exist yet (`hippo settings set`, `hippo lessons auto`), the existing one is used.
//!
//! Left out because nothing backs it: Launch at login and the menu-bar item (the app's own
//! preferences arrive with the preferences file), Appearance (it follows the system), the
//! Backup section (no backup exists), a source's `Read` and `Propose` levels (a source is on or
//! off), the model CLIs found, and the nightly call budget (no such key).

use std::path::{Path, PathBuf};

use hippo_core::config::Config;
use hippo_core::coverage::Coverage;
use hippo_core::hooks::{self, AgentDirs, RowAgent, RowState};
use hippo_core::lessons::memory::{self, Source, State as SourceState};
use time::OffsetDateTime;
use time::macros::format_description;

use crate::data::{Fix, Tone, agent_name};

/// One agent or profile and its hook.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentRow {
    /// "Claude Code", or "Claude Code, work" for a profile.
    pub name: String,
    /// Where its files are, with `~` for the user's folder; none for an agent with one place.
    pub folder: Option<String>,
    /// "Hook installed", "No hook".
    pub state: String,
    pub tone: Tone,
    /// "Last delivered 9 Dec", or none when no session has been covered.
    pub last: Option<String>,
    /// Install or Repair: the command that does it.
    pub fix: Option<Fix>,
}

/// One source of rules from an agent's memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceRow {
    pub id: String,
    pub name: String,
    pub on: bool,
    /// "On", "Off" or "Not asked".
    pub state: String,
    /// The command that turns it the other way.
    pub fix: Fix,
}

/// Everything Settings draws.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsData {
    pub agents: Vec<AgentRow>,
    pub sources: Vec<SourceRow>,
    pub auto_keep: bool,
    pub model_command: String,
    pub dream_at: String,
    pub ingest_minutes: u64,
    /// The home's path with the user's folder written as `~`.
    pub home: String,
    pub config_path: PathBuf,
    pub config_exists: bool,
    pub free: Option<u64>,
    /// The Instincts, chips and skills page (`instincts.rs`); the chips are the Loadout's data.
    pub instincts: crate::instincts::InstinctsData,
}

/// The hook of each row the coverage report found, in its order. A folder that is no profile
/// is not a row.
pub fn agent_rows(cov: &Coverage, user_home: Option<&Path>) -> Vec<AgentRow> {
    cov.rows
        .iter()
        .filter_map(|row| {
            let folder = row.dir.as_deref().map(|d| hooks::shorten(d, user_home));
            agent_row(
                row.agent,
                row.profile.as_deref(),
                folder,
                row.state?,
                row.last_covered,
                row.installable,
            )
        })
        .collect()
}

/// One row: its hook's words and colour, and the command that installs or repairs it.
pub fn agent_row(
    agent: RowAgent,
    profile: Option<&str>,
    folder: Option<String>,
    state: RowState,
    last_covered: Option<OffsetDateTime>,
    installable: bool,
) -> Option<AgentRow> {
    let (text, tone, repair) = match state {
        RowState::Installed => ("Hook installed", Tone::Ok, None),
        RowState::Plugin => ("Plugin on", Tone::Ok, None),
        RowState::RulesOnly => ("Rules only", Tone::Warn, Some("Install")),
        RowState::Missing => ("No hook", Tone::Warn, Some("Install")),
        RowState::NoPluginHook => ("Plugin not started", Tone::Warn, Some("Repair")),
        RowState::Broken => ("Hook broken", Tone::Bad, Some("Repair")),
        // Off and left out are the person's choice, not a fault: no fix, no warning colour.
        RowState::Off => ("Off", Tone::Ok, None),
        RowState::Excluded => ("Left out", Tone::Ok, None),
        RowState::NotAProfile => return None,
    };
    let name = match profile {
        Some(p) => format!("{}, {p}", agent_name(agent.as_str())),
        None => agent_name(agent.as_str()),
    };
    let fix = repair.filter(|_| installable).map(|verb| Fix {
        label: format!("{verb} hook for {name}"),
        command: format!("cyber hooks install --agent {}", agent.as_str()),
    });
    Some(AgentRow {
        name,
        folder,
        state: text.to_owned(),
        tone,
        last: last_covered.map(|t| format!("Last delivered {}", short_date(t))),
        fix,
    })
}

/// The sources on this machine and what the configuration says of each.
pub fn source_rows(sources: &[Source], cfg: &Config) -> Vec<SourceRow> {
    sources
        .iter()
        .map(|s| {
            let state = memory::state(cfg, &s.id);
            let on = state == SourceState::On;
            let file = s.id.split_once('/').map_or(s.id.as_str(), |(_, f)| f);
            let name = match &s.account {
                Some(a) => format!("{}, {a}: {file}", agent_name(s.tool)),
                None => format!(
                    "{}: {}",
                    agent_name(s.tool),
                    s.id.split_once(':').map_or(s.id.as_str(), |(_, f)| f)
                ),
            };
            // `hippo lessons sources` is the command that turns a source on or off; the
            // configuration keys behind it are not meant to be edited by hand.
            let (verb, flag) = if on {
                ("Turn off", "--off")
            } else {
                ("Turn on", "--on")
            };
            SourceRow {
                id: s.id.clone(),
                name: name.clone(),
                on,
                state: match state {
                    SourceState::On => "On",
                    SourceState::Off => "Off",
                    SourceState::NotAsked => "Not asked",
                }
                .to_owned(),
                fix: Fix {
                    label: format!("{verb} {name}"),
                    command: format!("cyber lessons sources {flag} {}", hooks::shell_quote(&s.id)),
                },
            }
        })
        .collect()
}

/// Reads Settings' own parts: the configuration, the sources and the free space. The home's
/// size is not read here: [`dir_size`] walks the whole home, so the window asks for it only
/// while the Advanced pane is open, and at most once a minute.
pub fn load(cov: &Coverage, cfg: &Config, dirs: &AgentDirs, now: OffsetDateTime) -> SettingsData {
    let home = &cfg.home;
    let config_path = home.join("config.toml");
    SettingsData {
        agents: agent_rows(cov, dirs.user_home.as_deref()),
        sources: source_rows(&memory::discover(dirs), cfg),
        auto_keep: cfg.remember.auto_keep,
        model_command: cfg.model_command.join(" "),
        dream_at: if cfg.dream_at.is_empty() {
            crate::data::DEFAULT_DREAM_AT.to_owned()
        } else {
            cfg.dream_at.clone()
        },
        ingest_minutes: cfg.ingest_interval_minutes,
        home: hooks::shorten(home, dirs.user_home.as_deref()),
        config_exists: config_path.exists(),
        config_path,
        free: free_bytes(home),
        instincts: crate::instincts::load(home, cfg, dirs, now),
    }
}

/// "9 Dec": a time as the local day.
pub fn short_date(t: OffsetDateTime) -> String {
    let local = t.to_offset(hippo_core::usage::local_offset_at(t));
    local
        .format(format_description!("[day padding:none] [month repr:short]"))
        .unwrap_or_default()
}

/// The most entries a size walk looks at, so a home with millions of files cannot stall a read.
const WALK_LIMIT: usize = 200_000;

/// The total size of the files under `dir`, links not followed; none when the walk hit its limit.
pub fn dir_size(dir: &Path) -> Option<u64> {
    let mut total = 0u64;
    let mut seen = 0usize;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > WALK_LIMIT {
                return None;
            }
            let Ok(meta) = entry.path().symlink_metadata() else {
                continue;
            };
            if meta.is_dir() {
                stack.push(entry.path());
            } else if meta.is_file() {
                total += meta.len();
            }
        }
    }
    Some(total)
}

/// Free bytes for an unprivileged writer on the filesystem holding `dir`.
pub fn free_bytes(dir: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    // SAFETY: an all-zero `statvfs` is a valid value for the call to overwrite.
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `c` is a valid C string and `stat` a valid out pointer.
    if unsafe { libc::statvfs(c.as_ptr(), &mut stat) } != 0 {
        return None;
    }
    #[allow(clippy::unnecessary_cast)]
    Some((stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64))
}

/// "1.2 GB", "340 MB", "12 KB": decimal units, one decimal above a gigabyte.
pub fn bytes_text(bytes: u64) -> String {
    const UNITS: [(&str, f64); 3] = [("GB", 1e9), ("MB", 1e6), ("KB", 1e3)];
    for (unit, size) in UNITS {
        if bytes as f64 >= size {
            let n = bytes as f64 / size;
            return if unit == "GB" {
                format!("{n:.1} GB")
            } else {
                format!("{n:.0} {unit}")
            };
        }
    }
    format!("{bytes} B")
}

#[cfg(test)]
mod tests {
    use super::*;
    use hippo_core::coverage::{self, Measure};
    use time::Duration;
    use time::macros::datetime;

    fn base() -> Coverage {
        let Measure::NotMeasured { coverage, .. } = coverage::measure(
            &Config::defaults_in(Path::new("/nonexistent-hippo-home")),
            None,
            &AgentDirs::default(),
            Duration::days(14),
            datetime!(2026-12-09 12:00 UTC),
        ) else {
            panic!("nothing to measure from");
        };
        coverage
    }

    #[test]
    fn sizes_read_in_decimal_units() {
        assert_eq!(bytes_text(12), "12 B");
        assert_eq!(bytes_text(12_345), "12 KB");
        assert_eq!(bytes_text(340_000_000), "340 MB");
        assert_eq!(bytes_text(1_234_000_000), "1.2 GB");
    }

    #[test]
    fn a_hook_that_is_missing_or_broken_gets_the_command_that_fixes_it() {
        let missing =
            agent_row(RowAgent::Codex, None, None, RowState::Missing, None, true).unwrap();
        assert_eq!(missing.state, "No hook");
        assert_eq!(missing.tone, Tone::Warn);
        assert_eq!(
            missing.fix.unwrap().command,
            "cyber hooks install --agent codex"
        );
        let broken = agent_row(
            RowAgent::ClaudeCode,
            Some("work"),
            Some("~/.claude-work".into()),
            RowState::Broken,
            None,
            true,
        )
        .unwrap();
        assert_eq!(broken.name, "Claude Code, work");
        assert_eq!(broken.folder.as_deref(), Some("~/.claude-work"));
        assert_eq!(broken.tone, Tone::Bad);
        assert!(broken.fix.unwrap().label.starts_with("Repair hook"));
        let found =
            agent_row(RowAgent::Gemini, None, None, RowState::Missing, None, false).unwrap();
        assert!(
            found.fix.is_none(),
            "a folder hippo cannot reach has no command"
        );
    }

    #[test]
    fn an_installed_hook_has_no_fix_and_says_when_it_last_delivered() {
        let when = Some(datetime!(2026-12-09 12:00 UTC));
        let ok = agent_row(
            RowAgent::ClaudeCode,
            None,
            None,
            RowState::Installed,
            when,
            true,
        )
        .unwrap();
        assert_eq!((ok.state.as_str(), ok.tone), ("Hook installed", Tone::Ok));
        assert!(ok.fix.is_none());
        assert!(ok.last.unwrap().starts_with("Last delivered "));
    }

    #[test]
    fn off_and_left_out_are_a_choice_not_a_fault() {
        for s in [RowState::Off, RowState::Excluded] {
            let r = agent_row(RowAgent::Cursor, None, None, s, None, true).unwrap();
            assert_eq!(r.tone, Tone::Ok);
            assert!(r.fix.is_none());
        }
        assert!(
            agent_row(
                RowAgent::Codex,
                None,
                None,
                RowState::NotAProfile,
                None,
                true
            )
            .is_none()
        );
    }

    #[test]
    fn a_report_with_no_rows_has_no_agents() {
        assert!(agent_rows(&base(), None).is_empty());
    }

    #[test]
    fn the_size_of_a_folder_counts_its_files_and_a_missing_one_is_nothing() {
        assert_eq!(dir_size(Path::new("/nonexistent-hippo-home")), Some(0));
        let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts");
        assert!(
            dir_size(&here).is_some_and(|n| n > 100_000),
            "the fonts are in it"
        );
    }

    #[test]
    fn free_space_of_a_real_folder_is_known() {
        assert!(free_bytes(Path::new(env!("CARGO_MANIFEST_DIR"))).is_some());
    }

    #[test]
    fn sources_say_their_state_and_the_command_that_turns_them_the_other_way() {
        let cfg: Config = {
            let mut c = Config::defaults_in(Path::new("/h"));
            c.remember.memory_sources = vec!["codex:AGENTS.md".to_owned()];
            c.remember.memory_sources_off = vec!["gemini:GEMINI.md".to_owned()];
            c
        };
        let src = |id: &str, tool: &'static str, account: Option<&str>| Source {
            id: id.to_owned(),
            tool,
            account: account.map(str::to_owned),
            root: PathBuf::from("/x"),
            files: Vec::new(),
            kind: memory::Kind::Rules,
        };
        let rows = source_rows(
            &[
                src("codex:AGENTS.md", "codex", None),
                src("gemini:GEMINI.md", "gemini", None),
                src("claude-code:work/CLAUDE.md", "claude-code", Some("work")),
            ],
            &cfg,
        );
        assert_eq!(rows[0].state, "On");
        assert_eq!(
            rows[0].fix.command,
            "cyber lessons sources --off codex:AGENTS.md"
        );
        assert_eq!(rows[1].state, "Off");
        assert_eq!(
            rows[1].fix.command,
            "cyber lessons sources --on gemini:GEMINI.md"
        );
        assert_eq!(rows[2].state, "Not asked");
        assert_eq!(rows[2].name, "Claude Code, work: CLAUDE.md");
    }
}
