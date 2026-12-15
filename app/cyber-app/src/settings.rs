use std::path::{Path, PathBuf};

use cyber_core::config::Config;
use cyber_core::coverage::Coverage;
use cyber_core::hooks::{self, AgentDirs, RowAgent, RowState};
use cyber_core::lessons::memory::{self, Source, State as SourceState};
use time::OffsetDateTime;
use time::macros::format_description;

use crate::data::{Fix, Tone, agent_name};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentRow {
    pub agent: String,
    pub profile: Option<String>,
    pub name: String,
    pub folder: Option<String>,
    pub state: String,
    pub tone: Tone,
    pub last_at: Option<OffsetDateTime>,
    pub fix: Option<Fix>,
    pub include: Vec<String>,
}

impl AgentRow {
    pub fn last_words(&self) -> Option<String> {
        self.last_at.map(short_date)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentSummary {
    pub name: String,
    pub profiles: usize,
    pub hook: String,
    pub tone: Tone,
    pub last_at: Option<OffsetDateTime>,
    pub fixable: bool,
    pub verb: &'static str,
    pub include: Vec<String>,
}

impl AgentSummary {
    pub fn mark(&self) -> Option<Tone> {
        (self.tone != Tone::Ok).then_some(self.tone)
    }

    pub fn profiles_words(&self) -> String {
        format!(
            "{} profile{}",
            self.profiles,
            if self.profiles == 1 { "" } else { "s" }
        )
    }

    pub fn last_words(&self) -> String {
        self.last_at
            .map_or_else(|| "None yet".to_owned(), short_date)
    }
}

fn severity(tone: Tone) -> u8 {
    match tone {
        Tone::Ok => 0,
        Tone::Warn => 1,
        Tone::Bad => 2,
    }
}

pub fn summarize(rows: &[AgentRow]) -> Vec<AgentSummary> {
    let mut out: Vec<(&str, Vec<&AgentRow>)> = Vec::new();
    for r in rows {
        match out.iter_mut().find(|(name, _)| *name == r.agent) {
            Some((_, list)) => list.push(r),
            None => out.push((&r.agent, vec![r])),
        }
    }
    out.into_iter()
        .map(|(name, list)| {
            let worst = list
                .iter()
                .copied()
                .reduce(|a, b| {
                    if severity(b.tone) > severity(a.tone) {
                        b
                    } else {
                        a
                    }
                })
                .unwrap_or(list[0]);
            let same = list.iter().all(|r| r.state == worst.state);
            let hook = match (&worst.profile, same) {
                (Some(p), false) => format!("{} in {p}", worst.state),
                _ => worst.state.clone(),
            };
            AgentSummary {
                name: name.to_owned(),
                profiles: list.len(),
                hook,
                tone: worst.tone,
                last_at: list.iter().filter_map(|r| r.last_at).max(),
                fixable: list.iter().any(|r| r.fix.is_some()),
                verb: if list
                    .iter()
                    .filter(|r| r.fix.is_some())
                    .all(|r| r.state == "No hook" || r.state == "Rules only")
                {
                    "Install"
                } else {
                    "Repair"
                },
                include: list.iter().flat_map(|r| r.include.iter().cloned()).fold(
                    Vec::new(),
                    |mut all, e| {
                        if !all.contains(&e) {
                            all.push(e);
                        }
                        all
                    },
                ),
            }
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceRow {
    pub id: String,
    pub name: String,
    pub on: bool,
    pub state: String,
    pub fix: Fix,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsData {
    pub agents: Vec<AgentRow>,
    pub sources: Vec<SourceRow>,
    pub auto_keep: bool,
    pub model_command: String,
    pub dream_at: String,
    pub ingest_minutes: u64,
    pub home: String,
    pub config_path: PathBuf,
    pub config_exists: bool,
    pub free: Option<u64>,
    pub instincts: crate::instincts::InstinctsData,
    pub workspaces: Vec<crate::data::WorkspaceRow>,
}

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
        RowState::Off => ("Off", Tone::Ok, None),
        RowState::Excluded => ("Left out", Tone::Ok, None),
        RowState::NotAProfile => return None,
    };
    let agent_words = agent_name(agent.as_str());
    let name = match profile {
        Some(p) => format!("{agent_words}, {p}"),
        None => agent_words.clone(),
    };
    let fix = repair.filter(|_| installable).map(|verb| Fix {
        label: format!("{verb} hook for {name}"),
        command: format!("cyber hooks install --agent {}", agent.as_str()),
    });
    Some(AgentRow {
        agent: agent_words,
        profile: profile.map(str::to_owned),
        name,
        folder,
        state: text.to_owned(),
        tone,
        last_at: last_covered,
        fix,
        include: Vec::new(),
    })
}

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

pub fn load(cov: &Coverage, cfg: &Config, dirs: &AgentDirs, now: OffsetDateTime) -> SettingsData {
    let home = &cfg.home;
    let config_path = home.join("config.toml");
    let mut agents = agent_rows(cov, dirs.user_home.as_deref());
    for row in cov
        .rows
        .iter()
        .filter(|r| r.state == Some(RowState::Excluded))
    {
        let shown = row
            .dir
            .as_deref()
            .map(|d| hooks::shorten(d, dirs.user_home.as_deref()));
        let entries = covering(cfg, dirs, row.agent, row.dir.as_deref());
        if let Some(a) = agents.iter_mut().find(|a| {
            a.agent == agent_name(row.agent.as_str())
                && a.profile.as_deref() == row.profile.as_deref()
                && a.folder == shown
        }) {
            a.include = entries;
        }
    }
    SettingsData {
        agents,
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
        workspaces: Vec::new(),
    }
}

fn covering(cfg: &Config, dirs: &AgentDirs, agent: RowAgent, dir: Option<&Path>) -> Vec<String> {
    cfg.exclude_roots
        .iter()
        .filter(|entry| {
            let mut one = cfg.clone();
            one.exclude_roots = vec![(*entry).clone()];
            hooks::is_excluded(&one, dirs, agent, dir)
        })
        .cloned()
        .collect()
}

pub fn short_date(t: OffsetDateTime) -> String {
    let local = t.to_offset(cyber_core::usage::local_offset_at(t));
    local
        .format(format_description!("[day padding:none] [month repr:short]"))
        .unwrap_or_default()
}

const WALK_LIMIT: usize = 200_000;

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

#[cfg(test)]
mod tests {
    use super::*;
    use cyber_core::coverage::{self, Measure};
    use time::Duration;
    use time::macros::datetime;

    fn base() -> Coverage {
        let Measure::NotMeasured { coverage, .. } = coverage::measure(
            &Config::defaults_in(Path::new("/nonexistent-cyber-home")),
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
            "a folder cyber cannot reach has no command"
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
        assert_eq!(ok.last_words().as_deref(), Some("9 Dec"));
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
        assert_eq!(dir_size(Path::new("/nonexistent-cyber-home")), Some(0));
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
