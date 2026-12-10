//! Hooks wherever a session can start (`docs/designs/coverage.md`,
//! Installing everywhere): every Claude Code profile's `settings.json`,
//! Codex's, Gemini CLI's and Cursor's user files, found or recorded.
//!
//! [`install_all`], [`uninstall_all`] and [`status_all`] work on the union
//! of the files they discover and the files recorded in
//! `$HIPPO_HOME/installed-hooks.json` ([`HookRecord`]), which also keeps
//! the person's no: to one agent (`by: agent`) or to everything
//! (`off_since`). OpenCode and dsh have no file: their plugins install
//! themselves, and the record holds only their no.
//!
//! Every path comes from [`AgentDirs`]: nothing here reads the process's
//! environment but the running binary's path.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use super::{
    claude_settings_path, codex_hooks_path, command_program, cursor_hooks_path,
    default_claude_profile, gemini_settings_path, hippo_commands, is_excluded, plan_claude_full,
    plan_install, read_bin_path, status_file, text_enables_plugin, write_bin_path, Agent,
    AgentDirs, GuardAgent, RowAgent, SettingsPlan,
};
use crate::config::Config;
use crate::error::{Error, Result};
use crate::index::Index;
use crate::names;
use crate::rollup::Rollup;

/// The record's file name in the hippo home.
pub const RECORD_FILE: &str = "installed-hooks.json";

/// The version of the record, the report objects and the status object.
const V: u32 = 1;

impl RowAgent {
    /// The files a row of this agent owns: Claude Code's full hook and its
    /// rules-only entry, one each for Codex, Cursor and Gemini CLI, none
    /// for OpenCode and dsh, whose rows are the record's alone.
    pub fn file_agents(self) -> &'static [Agent] {
        match self {
            RowAgent::ClaudeCode => &[Agent::ClaudeCode, Agent::ClaudeCodeUser],
            RowAgent::Codex => &[Agent::Codex],
            RowAgent::Cursor => &[Agent::Cursor],
            RowAgent::Gemini => &[Agent::Gemini],
            RowAgent::OpenCode | RowAgent::Dsh => &[],
        }
    }
}

impl From<GuardAgent> for RowAgent {
    fn from(agent: GuardAgent) -> RowAgent {
        match agent {
            GuardAgent::ClaudeCode => RowAgent::ClaudeCode,
            GuardAgent::Codex => RowAgent::Codex,
            GuardAgent::Gemini => RowAgent::Gemini,
            GuardAgent::Cursor => RowAgent::Cursor,
        }
    }
}

/// A Claude Code profile's name: `default` for `~/.claude`, the suffix for
/// `~/.claude-<name>`, else the folder's name.
pub fn profile_name(dir: &Path) -> String {
    crate::rollup::profile_of("claude-code", dir)
        .or_else(|| dir.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| dir.display().to_string())
}

// ---------------------------------------------------------------- binary

/// Something an install or a status wants the person to know.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Warning {
    /// The hooks name the binary's real path, which may sit in a versioned
    /// folder an upgrade removes.
    UnlinkedBinary { path: PathBuf },
    /// A settings file written through a link whose target is inside a git
    /// work tree: committing it carries hippo's absolute paths elsewhere.
    SharedSettings { file: PathBuf, repository: PathBuf },
    /// The installing home is not the one the home rule picks with no
    /// variable set, which user-level hooks serve unless the agent's
    /// environment sets `CYBER_HOME` or `HIPPO_HOME`.
    NonDefaultHome { home: PathBuf },
}

/// The folders searched, after `PATH`, for a stable `hippo`.
fn link_folders(home: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(home) = home {
        out.push(home.join(".local/bin"));
        out.push(home.join(".cargo/bin"));
    }
    out.push(PathBuf::from("/opt/homebrew/bin"));
    out.push(PathBuf::from("/usr/local/bin"));
    out
}

/// A stable path to the running binary: a `hippo` on `PATH` that resolves
/// to it (the real file itself included), else one in `~/.local/bin`,
/// `~/.cargo/bin`, `/opt/homebrew/bin` or `/usr/local/bin`, in that order,
/// else `None`.
pub fn linked_binary() -> io::Result<Option<PathBuf>> {
    let exe = std::env::current_exe()?;
    let real = fs::canonicalize(&exe).unwrap_or(exe);
    Ok(linked_binary_for(
        &real,
        std::env::var_os("PATH"),
        crate::config::user_home().as_deref(),
    ))
}

fn linked_binary_for(
    real: &Path,
    path_var: Option<OsString>,
    home: Option<&Path>,
) -> Option<PathBuf> {
    let resolves = |candidate: &Path| {
        candidate.is_absolute() && fs::canonicalize(candidate).ok().as_deref() == Some(real)
    };
    let on_path = path_var
        .iter()
        .flat_map(std::env::split_paths)
        .map(|dir| dir.join("hippo"));
    on_path
        .chain(link_folders(home).into_iter().map(|d| d.join("hippo")))
        .find(|c| resolves(c))
}

/// The path hooks and `bin-path` name: [`linked_binary`] when there is
/// one; else the home's recorded `bin-path` when it is a link to the
/// running binary (absolute, present, not its own canonical path); else
/// the running binary's canonical path, with [`Warning::UnlinkedBinary`].
pub fn chosen_binary(home: &Path) -> io::Result<(PathBuf, Option<Warning>)> {
    if let Some(linked) = linked_binary()? {
        return Ok((linked, None));
    }
    let exe = std::env::current_exe()?;
    let real = fs::canonicalize(&exe).unwrap_or(exe);
    Ok(chosen_from(&real, read_bin_path(home)))
}

fn chosen_from(real: &Path, recorded: Option<PathBuf>) -> (PathBuf, Option<Warning>) {
    if let Some(link) = recorded {
        let canonical = fs::canonicalize(&link).ok();
        if link.is_absolute()
            && canonical.as_deref() != Some(link.as_path())
            && canonical.as_deref() == Some(real)
        {
            return (link, None);
        }
    }
    (
        real.to_path_buf(),
        Some(Warning::UnlinkedBinary {
            path: real.to_path_buf(),
        }),
    )
}

// ---------------------------------------------------------------- record

/// A row's recorded state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RecordState {
    On,
    Off,
}

/// One file hippo manages, or an OpenCode or dsh row (no file), with its
/// state and when that state began.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecordRow {
    /// A string, so a row of an agent this engine doesn't know is kept.
    pub agent: String,
    #[serde(default)]
    pub profile: Option<String>,
    #[serde(default)]
    pub file: Option<PathBuf>,
    pub state: RecordState,
    /// `agent` when an uninstall narrowed to the agent turned it off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    /// Keys a newer engine wrote, kept as they were.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

/// `$HIPPO_HOME/installed-hooks.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HookRecord {
    pub v: u32,
    /// When a plain `uninstall --all` said no to everything; cleared by the
    /// next plain `install --all`.
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub off_since: Option<OffsetDateTime>,
    #[serde(default)]
    pub rows: Vec<RecordRow>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl Default for HookRecord {
    fn default() -> HookRecord {
        HookRecord {
            v: V,
            off_since: None,
            rows: Vec::new(),
            extra: BTreeMap::new(),
        }
    }
}

/// Whether `a` and `b` name the same file: by canonical path when both
/// resolve, else as written.
fn same_path(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

impl HookRecord {
    /// The row for `agent`'s `file` (`None` for OpenCode and dsh).
    pub fn row(&self, agent: RowAgent, file: Option<&Path>) -> Option<&RecordRow> {
        self.rows.iter().find(|r| {
            r.agent == agent.as_str()
                && match (file, r.file.as_deref()) {
                    (Some(a), Some(b)) => same_path(a, b),
                    (None, None) => true,
                    _ => false,
                }
        })
    }

    fn row_mut(&mut self, agent: RowAgent, file: Option<&Path>) -> Option<&mut RecordRow> {
        self.rows.iter_mut().find(|r| {
            r.agent == agent.as_str()
                && match (file, r.file.as_deref()) {
                    (Some(a), Some(b)) => same_path(a, b),
                    (None, None) => true,
                    _ => false,
                }
        })
    }

    fn has_on(&self, agent: RowAgent) -> bool {
        self.rows
            .iter()
            .any(|r| r.agent == agent.as_str() && r.state == RecordState::On)
    }

    /// Whether the person said no to `agent` alone: an `off` row with
    /// `by: agent` and no `on` row.
    pub fn agent_said_no(&self, agent: RowAgent) -> bool {
        !self.has_on(agent)
            && self.rows.iter().any(|r| {
                r.agent == agent.as_str()
                    && r.state == RecordState::Off
                    && r.by.as_deref() == Some("agent")
            })
    }

    /// Whether a file of `agent` the record doesn't hold reads `off`: the
    /// person said no to the agent, or to everything while the agent has
    /// no `on` row.
    pub fn new_file_off(&self, agent: RowAgent) -> bool {
        self.agent_said_no(agent) || (self.off_since.is_some() && !self.has_on(agent))
    }

    /// Records `agent`'s `file` in `state`. A row already in that state
    /// keeps its `at`; `by` is set as given.
    fn set(
        &mut self,
        agent: RowAgent,
        profile: Option<String>,
        file: Option<&Path>,
        state: RecordState,
        by: Option<String>,
        now: OffsetDateTime,
    ) {
        match self.row_mut(agent, file) {
            Some(row) => {
                if row.state != state {
                    row.at = now;
                }
                row.state = state;
                row.by = by;
                if profile.is_some() {
                    row.profile = profile;
                }
            }
            None => self.rows.push(RecordRow {
                agent: agent.as_str().to_owned(),
                profile,
                file: file.map(Path::to_path_buf),
                state,
                by,
                at: now,
                extra: BTreeMap::new(),
            }),
        }
    }

    /// Drops `agent`'s row for `file`.
    fn clear(&mut self, agent: RowAgent, file: Option<&Path>) -> bool {
        let before = self.rows.len();
        self.rows.retain(|r| {
            !(r.agent == agent.as_str()
                && match (file, r.file.as_deref()) {
                    (Some(a), Some(b)) => same_path(a, b),
                    (None, None) => true,
                    _ => false,
                })
        });
        self.rows.len() != before
    }
}

/// The record in `home`; a missing or unreadable one is an empty record.
pub fn read_installed(home: &Path) -> HookRecord {
    fs::read_to_string(home.join(RECORD_FILE))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn write_installed(home: &Path, record: &HookRecord) -> Result<()> {
    crate::perms::create_private_dir(home)?;
    let mut text = serde_json::to_string_pretty(record)?;
    text.push('\n');
    crate::util::write_atomic(&home.join(RECORD_FILE), text.as_bytes())
}

// ---------------------------------------------------------------- status

/// A row's state, in `status --all`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RowState {
    Installed,
    RulesOnly,
    Plugin,
    Broken,
    Missing,
    Off,
    Excluded,
    NotAProfile,
    /// An OpenCode or dsh row with sessions and no plugin start: the
    /// coverage report's alone.
    NoPluginHook,
}

/// What a row's state leaves out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum RowNote {
    /// Some of hippo's entries are there, not all.
    PartlyInstalled,
    /// An `off` or `excluded` profile still enables hippo's plugin.
    PluginStillOn,
    /// An `off` or `excluded` row's file still holds hippo's entries.
    HookStillInstalled,
    /// A hippo entry names a program that doesn't exist.
    MissingProgram { path: PathBuf },
}

/// One profile's or agent's row.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StatusRow {
    pub agent: RowAgent,
    /// A Claude Code profile's name; none for the other agents.
    pub profile: Option<String>,
    /// The canonical folder holding the row's file: a Claude Code profile
    /// (for a not-a-profile row, the folder itself) or the Codex home;
    /// none for the other agents.
    pub dir: Option<PathBuf>,
    /// None for OpenCode, dsh and a not-a-profile folder.
    pub file: Option<PathBuf>,
    pub state: RowState,
    pub notes: Vec<RowNote>,
    /// When the record's `on` began, while it is `on`.
    #[serde(with = "time::serde::rfc3339::option")]
    pub on_at: Option<OffsetDateTime>,
}

fn canonical(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn is_dash_folder(dir: &Path) -> bool {
    dir.file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with(".claude-"))
}

/// Whether the Claude Code profile at `dir` enables hippo's plugin.
fn enables_plugin(dir: &Path) -> bool {
    fs::read_to_string(claude_settings_path(dir)).is_ok_and(|t| text_enables_plugin(&t))
}

/// The state of `agent`'s `file` and its notes: `Excluded`, `Off`,
/// `Broken`, `Installed`, `Plugin`, `RulesOnly`, `Missing`, the first that
/// fits.
fn file_state(
    agent: RowAgent,
    file: &Path,
    dir: Option<&Path>,
    cfg: &Config,
    dirs: &AgentDirs,
    record: &HookRecord,
) -> (RowState, Vec<RowNote>) {
    let commands: Vec<String> = agent
        .file_agents()
        .iter()
        .flat_map(|a| hippo_commands(file, *a))
        .collect();
    let plugin = agent == RowAgent::ClaudeCode && dir.is_some_and(enables_plugin);
    let off = match record.row(agent, Some(file)) {
        Some(row) => row.state == RecordState::Off,
        None => record.new_file_off(agent),
    };
    let excluded = is_excluded(cfg, dirs, agent, dir);
    if excluded || off {
        let mut notes = Vec::new();
        if !commands.is_empty() {
            notes.push(RowNote::HookStillInstalled);
        }
        if plugin {
            notes.push(RowNote::PluginStillOn);
        }
        let state = if excluded {
            RowState::Excluded
        } else {
            RowState::Off
        };
        return (state, notes);
    }
    let missing: Vec<RowNote> = commands
        .iter()
        .filter_map(|c| command_program(c))
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && !p.exists())
        .map(|path| RowNote::MissingProgram { path })
        .collect();
    if !missing.is_empty() {
        let mut notes = missing;
        notes.dedup();
        return (RowState::Broken, notes);
    }
    let Some(&main) = agent.file_agents().first() else {
        return (RowState::Missing, Vec::new());
    };
    let events = status_file(file, main).unwrap_or_default();
    let full = !events.is_empty() && events.iter().all(|(_, has)| *has);
    if full {
        return (RowState::Installed, Vec::new());
    }
    if plugin {
        return (RowState::Plugin, Vec::new());
    }
    if agent == RowAgent::ClaudeCode {
        let user = status_file(file, Agent::ClaudeCodeUser).unwrap_or_default();
        if !user.is_empty() && user.iter().all(|(_, has)| *has) {
            return (RowState::RulesOnly, Vec::new());
        }
    }
    let partly = events.iter().any(|(_, has)| *has);
    (
        RowState::Missing,
        if partly {
            vec![RowNote::PartlyInstalled]
        } else {
            Vec::new()
        },
    )
}

/// One Claude Code profile's state and notes: `NotAProfile` for a
/// `~/.claude-*` folder with neither `settings.json` nor `projects/`,
/// `Excluded` when its `projects` folder is in `exclude_roots`, then as
/// for any file.
pub fn claude_profile_state(
    profile_dir: &Path,
    cfg: &Config,
    dirs: &AgentDirs,
    installed: &HookRecord,
) -> (RowState, Vec<RowNote>) {
    if is_dash_folder(profile_dir)
        && profile_dir.is_dir()
        && !crate::guard::install::is_profile(profile_dir)
    {
        return (RowState::NotAProfile, Vec::new());
    }
    file_state(
        RowAgent::ClaudeCode,
        &claude_settings_path(profile_dir),
        Some(profile_dir),
        cfg,
        dirs,
        installed,
    )
}

/// The files a row's agent has on this machine, found and recorded, with
/// the folder each is in (a Claude Code profile, the Codex home): one
/// entry per canonical file.
fn files_of(
    agent: RowAgent,
    dirs: &AgentDirs,
    record: &HookRecord,
) -> Vec<(Option<PathBuf>, PathBuf)> {
    let mut out: Vec<(Option<PathBuf>, PathBuf)> = Vec::new();
    let mut push = |dir: Option<PathBuf>, file: PathBuf| {
        if !out.iter().any(|(_, f)| same_path(f, &file)) {
            out.push((dir, file));
        }
    };
    let guard = match agent {
        RowAgent::ClaudeCode => Some(GuardAgent::ClaudeCode),
        RowAgent::Codex => Some(GuardAgent::Codex),
        RowAgent::Gemini => Some(GuardAgent::Gemini),
        RowAgent::Cursor => Some(GuardAgent::Cursor),
        RowAgent::OpenCode | RowAgent::Dsh => None,
    };
    if let Some(guard) = guard {
        for (_, file) in crate::guard::install::targets(dirs, &[guard]) {
            let dir = matches!(agent, RowAgent::ClaudeCode | RowAgent::Codex)
                .then(|| file.parent().map(Path::to_path_buf))
                .flatten();
            push(dir, file);
        }
    }
    for row in &record.rows {
        if row.agent != agent.as_str() {
            continue;
        }
        if let Some(file) = &row.file {
            let dir = matches!(agent, RowAgent::ClaudeCode | RowAgent::Codex)
                .then(|| file.parent().map(Path::to_path_buf))
                .flatten();
            push(dir, file.clone());
        }
    }
    out
}

/// Every profile's and agent's row, discovered and recorded, in
/// [`RowAgent`] order, then by canonical folder (then file).
pub fn status_all(home: &Path, dirs: &AgentDirs, cfg: &Config) -> Vec<StatusRow> {
    let record = read_installed(home);
    status_with(dirs, cfg, &record)
}

fn status_with(dirs: &AgentDirs, cfg: &Config, record: &HookRecord) -> Vec<StatusRow> {
    let mut out = Vec::new();
    for agent in RowAgent::ALL {
        let mut rows: Vec<StatusRow> = Vec::new();
        if agent.file_agents().is_empty() {
            for row in &record.rows {
                if row.agent == agent.as_str()
                    && row.file.is_none()
                    && row.state == RecordState::Off
                {
                    rows.push(StatusRow {
                        agent,
                        profile: None,
                        dir: None,
                        file: None,
                        state: RowState::Off,
                        notes: Vec::new(),
                        on_at: None,
                    });
                }
            }
            out.extend(rows);
            continue;
        }
        for (dir, file) in files_of(agent, dirs, record) {
            let (state, notes) = match (agent, dir.as_deref()) {
                (RowAgent::ClaudeCode, Some(d)) => claude_profile_state(d, cfg, dirs, record),
                _ => file_state(agent, &file, dir.as_deref(), cfg, dirs, record),
            };
            let on_at = record
                .row(agent, Some(&file))
                .filter(|r| r.state == RecordState::On)
                .map(|r| r.at);
            rows.push(StatusRow {
                agent,
                profile: (agent == RowAgent::ClaudeCode)
                    .then(|| dir.as_deref().map(profile_name))
                    .flatten(),
                dir: dir.as_deref().map(canonical),
                file: Some(file),
                state,
                notes,
                on_at,
            });
        }
        if agent == RowAgent::ClaudeCode {
            for folder in crate::guard::install::claude_folders_skipped(dirs) {
                if rows
                    .iter()
                    .any(|r| r.dir.as_deref() == Some(canonical(&folder).as_path()))
                {
                    continue;
                }
                rows.push(StatusRow {
                    agent,
                    profile: Some(profile_name(&folder)),
                    dir: Some(canonical(&folder)),
                    file: None,
                    state: RowState::NotAProfile,
                    notes: Vec::new(),
                    on_at: None,
                });
            }
        }
        rows.sort_by(|a, b| (&a.dir, &a.file).cmp(&(&b.dir, &b.file)));
        out.extend(rows);
    }
    out
}

/// The warnings `status --all` and an install give beside the rows: a
/// settings file written through a link into a git work tree, and a home
/// that isn't the one the rule picks with no variable set.
pub fn status_warnings(dirs: &AgentDirs, rows: &[StatusRow], home: &Path) -> Vec<Warning> {
    let mut out = Vec::new();
    for row in rows {
        let Some(file) = &row.file else {
            continue;
        };
        let target = super::write_target(file);
        if target == *file {
            continue;
        }
        let Some(dir) = target.parent() else {
            continue;
        };
        if let Some((repository, _)) = crate::scope::repository(dir, None) {
            let warning = Warning::SharedSettings {
                file: target.clone(),
                repository,
            };
            if !out.contains(&warning) {
                out.push(warning);
            }
        }
    }
    if let Some(user_home) = &dirs.user_home {
        let default = names::home(None, None, Some(user_home)).unwrap_or_default();
        if !same_path(&default, home) {
            out.push(Warning::NonDefaultHome {
                home: home.to_path_buf(),
            });
        }
    }
    out
}

// ---------------------------------------------------------------- install

/// Which agents a run covers; empty means every agent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AllOptions {
    pub agents: Vec<RowAgent>,
    pub yes: bool,
    pub dry_run: bool,
}

impl AllOptions {
    fn covers(&self, agent: RowAgent) -> bool {
        self.agents.is_empty() || self.agents.contains(&agent)
    }

    fn names(&self, agent: RowAgent) -> bool {
        self.agents.contains(&agent)
    }
}

/// A row in a report's lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RowRef {
    pub agent: RowAgent,
    pub profile: Option<String>,
    pub file: Option<PathBuf>,
}

/// Why a folder or file was passed over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SkipWhy {
    NotAProfile,
    /// An excluded profile or agent whose file held no hippo entry.
    Excluded,
    NoFolder,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Skipped {
    pub file: PathBuf,
    pub why: SkipWhy,
}

/// A hippo entry in a project's `.claude/settings*.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProjectCopy {
    pub file: PathBuf,
    pub event: String,
    pub command: String,
}

/// Why a project copy is left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum KeptWhy {
    OtherHome,
    PinnedHome,
    OtherBinary,
    Edited,
    Elsewhere,
    ProfileOff,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeptCopy {
    pub file: PathBuf,
    pub event: String,
    pub command: String,
    pub why: Option<KeptWhy>,
    /// An exact copy in the workspace's `settings.local.json`: an install
    /// that covers Claude Code removes it once confirmed (`--yes`).
    pub removable: bool,
}

/// What an install or uninstall did, or with `dry_run` would do. Each file
/// is in one list, but `plugin_profiles` repeats profiles.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AllReport {
    pub v: u32,
    pub written: Vec<PathBuf>,
    pub replaced: Vec<PathBuf>,
    pub unchanged: Vec<PathBuf>,
    pub removed: Vec<PathBuf>,
    pub kept_off: Vec<RowRef>,
    pub off: Vec<RowRef>,
    pub turned_on: Vec<RowRef>,
    pub plugin_profiles: Vec<PathBuf>,
    pub removed_copies: Vec<ProjectCopy>,
    pub kept_copies: Vec<KeptCopy>,
    pub skipped: Vec<Skipped>,
    pub copies_unreadable: Vec<PathBuf>,
    pub copies_unfinished: bool,
    pub warnings: Vec<Warning>,
}

/// The file a named agent's hook goes into when its folder is missing.
fn default_file(agent: RowAgent, dirs: &AgentDirs) -> Option<(Option<PathBuf>, PathBuf)> {
    match agent {
        RowAgent::ClaudeCode => default_claude_profile(dirs).map(|d| {
            let file = claude_settings_path(&d);
            (Some(d), file)
        }),
        RowAgent::Codex => dirs
            .codex_home
            .clone()
            .map(|d| (Some(d.clone()), codex_hooks_path(&d))),
        RowAgent::Gemini => gemini_settings_path(dirs).map(|f| (None, f)),
        RowAgent::Cursor => cursor_hooks_path(dirs).map(|f| (None, f)),
        RowAgent::OpenCode | RowAgent::Dsh => None,
    }
}

/// A file a run failed to write, kept to fail the run after every other
/// file was tried.
struct Failure {
    file: PathBuf,
    err: Error,
}

fn failed(failures: Vec<Failure>) -> Result<()> {
    let mut it = failures.into_iter();
    let Some(first) = it.next() else {
        return Ok(());
    };
    let more: Vec<String> = it
        .map(|f| format!("{}: {}", f.file.display(), f.err))
        .collect();
    let mut message = format!("{}: {}", first.file.display(), first.err);
    for m in more {
        message.push_str("; ");
        message.push_str(&m);
    }
    Err(Error::Io(io::Error::other(message)))
}

/// Applies `plan` unless this is a dry run.
fn apply(plan: &SettingsPlan, dry_run: bool) -> Result<()> {
    if dry_run {
        Ok(())
    } else {
        plan.apply()
    }
}

/// Removes every hippo entry of `agent` from `file`, as one plan.
fn plan_remove_all(file: &Path, agent: RowAgent) -> Result<SettingsPlan> {
    super::plan_uninstall_all(file, agent.file_agents())
}

/// Installs hippo's hooks for every profile and agent `opts` covers.
///
/// A Claude Code profile gets the full hook (its rules-only entry
/// replaced); Codex, Gemini CLI and Cursor their user-level hooks. An
/// excluded profile or agent has hippo's entries removed and its record
/// left as it was. A row the person said no to (`by: agent`, or a new file
/// while `off_since` holds and its agent has no `on` row) is kept off
/// unless `opts` names its agent. A named agent whose folder is missing
/// gets it created. Every file is tried before a failure fails the run;
/// the record changes only for the files written. `bin-path` is rewritten
/// from [`chosen_binary`]. When the run covers Claude Code, wrote or
/// confirmed an `on` Claude Code row and every Claude Code write
/// succeeded, the workspace's exact project copies are removed with
/// `opts.yes` (listed in `removed_copies`; a dry run lists them there too),
/// and every other copy is listed in `kept_copies` with why
/// ([`super::project_copies`]). A dry run writes nothing.
pub fn install_all(
    home: &Path,
    dirs: &AgentDirs,
    cfg: &Config,
    rollup: Option<&Rollup>,
    index: Option<&Index>,
    opts: &AllOptions,
) -> Result<AllReport> {
    let (bin, bin_warning) = chosen_binary(home).map_err(|e| Error::io_at(home, e))?;
    install_with(
        home,
        dirs,
        cfg,
        Sources { rollup, index },
        opts,
        &bin,
        bin_warning,
        OffsetDateTime::now_utc(),
    )
}

/// Where the project-copy scan finds the folders sessions ran in.
#[derive(Clone, Copy, Default)]
pub(super) struct Sources<'a> {
    pub rollup: Option<&'a Rollup>,
    pub index: Option<&'a Index>,
}

#[allow(clippy::too_many_arguments)]
fn install_with(
    home: &Path,
    dirs: &AgentDirs,
    cfg: &Config,
    sources: Sources<'_>,
    opts: &AllOptions,
    bin: &Path,
    bin_warning: Option<Warning>,
    now: OffsetDateTime,
) -> Result<AllReport> {
    let mut record = read_installed(home);
    let start = record.clone();
    let rows = status_with(dirs, cfg, &start);
    let bin_text = bin.to_string_lossy().into_owned();
    let mut report = AllReport {
        v: V,
        ..AllReport::default()
    };
    let mut failures = Vec::new();
    // Whether this run wrote or confirmed an `on` Claude Code row, and
    // whether a Claude Code write failed: project copies go only when the
    // first holds and the second doesn't.
    let mut claude_on = false;
    let mut claude_failed = false;
    for agent in RowAgent::ALL {
        if !opts.covers(agent) {
            continue;
        }
        let named = opts.names(agent);
        if agent.file_agents().is_empty() {
            // OpenCode and dsh: the plugin installs itself; only the
            // person's no is recorded.
            let Some(row) = start
                .row(agent, None)
                .filter(|r| r.state == RecordState::Off)
            else {
                continue;
            };
            let reference = RowRef {
                agent,
                profile: None,
                file: None,
            };
            if named || row.by.is_none() {
                record.clear(agent, None);
                report.turned_on.push(reference);
            } else {
                report.kept_off.push(reference);
            }
            continue;
        }
        let mut mine: Vec<&StatusRow> = rows.iter().filter(|r| r.agent == agent).collect();
        let extra;
        // A named agent always gets its default file (`$CLAUDE_CONFIG_DIR`
        // or `~/.claude`, `$CODEX_HOME` or `~/.codex`, …), created when
        // missing, even beside recorded files elsewhere.
        let has_default = |file: &Path| {
            mine.iter()
                .any(|r| r.file.as_deref().is_some_and(|f| same_path(f, file)))
        };
        let default = default_file(agent, dirs).filter(|(_, file)| !has_default(file));
        if named || mine.iter().all(|r| r.state == RowState::NotAProfile) {
            match default {
                Some((dir, file)) if named => {
                    extra = StatusRow {
                        agent,
                        profile: (agent == RowAgent::ClaudeCode)
                            .then(|| dir.as_deref().map(profile_name))
                            .flatten(),
                        dir,
                        file: Some(file),
                        state: RowState::Missing,
                        notes: Vec::new(),
                        on_at: None,
                    };
                    mine.push(&extra);
                }
                Some((Some(dir), _)) if agent == RowAgent::ClaudeCode => {
                    report.skipped.push(Skipped {
                        file: dir,
                        why: SkipWhy::NoFolder,
                    });
                }
                _ => {}
            }
        }
        for row in mine {
            if agent == RowAgent::ClaudeCode {
                if let Some(dir) = &row.dir {
                    if row.state != RowState::NotAProfile && enables_plugin(dir) {
                        report.plugin_profiles.push(dir.clone());
                    }
                }
            }
            let Some(file) = row.file.clone() else {
                if row.state == RowState::NotAProfile {
                    if let Some(dir) = &row.dir {
                        report.skipped.push(Skipped {
                            file: dir.clone(),
                            why: SkipWhy::NotAProfile,
                        });
                    }
                }
                continue;
            };
            let reference = RowRef {
                agent,
                profile: row.profile.clone(),
                file: Some(file.clone()),
            };
            if row.state == RowState::Excluded {
                match plan_remove_all(&file, agent) {
                    Ok(plan) if plan.change == "none" => report.skipped.push(Skipped {
                        file,
                        why: SkipWhy::Excluded,
                    }),
                    Ok(plan) => match apply(&plan, opts.dry_run) {
                        Ok(()) => report.removed.push(file),
                        Err(err) => failures.push(Failure { file, err }),
                    },
                    Err(err) => failures.push(Failure { file, err }),
                }
                continue;
            }
            if row.state == RowState::Off {
                let by_agent = start
                    .row(agent, Some(&file))
                    .map_or(start.agent_said_no(agent), |r| {
                        r.by.as_deref() == Some("agent")
                    });
                let kept_by_off_since = start.row(agent, Some(&file)).is_none()
                    && start.off_since.is_some()
                    && !start.has_on(agent);
                if !named && (by_agent || kept_by_off_since) {
                    report.kept_off.push(reference);
                    continue;
                }
            }
            let plan = match agent {
                RowAgent::ClaudeCode => plan_claude_full(&file, &bin_text),
                _ => plan_install(&file, agent.file_agents()[0], &bin_text),
            };
            let plan = match plan {
                Ok(plan) => plan,
                Err(err) => {
                    claude_failed |= agent == RowAgent::ClaudeCode;
                    failures.push(Failure { file, err });
                    continue;
                }
            };
            if let Err(err) = apply(&plan, opts.dry_run) {
                claude_failed |= agent == RowAgent::ClaudeCode;
                failures.push(Failure { file, err });
                continue;
            }
            claude_on |= agent == RowAgent::ClaudeCode;
            if !plan.removed.is_empty() {
                report.replaced.push(file.clone());
            } else if plan.change != "none" {
                report.written.push(file.clone());
            } else {
                report.unchanged.push(file.clone());
            }
            record.set(
                agent,
                row.profile.clone(),
                Some(&file),
                RecordState::On,
                None,
                now,
            );
        }
    }
    if opts.agents.is_empty() {
        record.off_since = None;
    }
    // Claude Code's failed excluded-profile cleanups count too.
    claude_failed |= failures.iter().any(|f| {
        rows.iter()
            .any(|r| r.agent == RowAgent::ClaudeCode && r.file.as_ref() == Some(&f.file))
    });
    if opts.covers(RowAgent::ClaudeCode) && claude_on && !claude_failed {
        let copies = super::remove_project_copies(
            home,
            dirs,
            cfg,
            sources.rollup,
            sources.index,
            &rows,
            bin,
            opts.yes,
            opts.dry_run,
        );
        match copies {
            Ok(copies) => {
                let removes = !copies.unfinished && (opts.dry_run || opts.yes);
                if removes {
                    report.removed_copies = copies.removable.clone();
                } else {
                    report.kept_copies = copies.removable_as_kept();
                }
                report.kept_copies.extend(copies.kept);
                report.copies_unreadable = copies.unreadable;
                report.copies_unfinished = copies.unfinished;
            }
            Err(err) => failures.push(Failure {
                file: cfg
                    .workspace
                    .as_deref()
                    .map(super::settings_path)
                    .unwrap_or_default(),
                err,
            }),
        }
    }
    let mut warnings: Vec<Warning> = bin_warning.into_iter().collect();
    let after = status_with(dirs, cfg, &record);
    warnings.extend(status_warnings(dirs, &after, home));
    report.warnings = warnings;
    if !opts.dry_run {
        write_bin_path(home, bin)?;
        if record != start {
            write_installed(home, &record)?;
        }
    }
    failed(failures)?;
    Ok(report)
}

/// Removes hippo's `hook` entries for every profile and agent `opts`
/// covers, never the guard's, and records each row `off`: with
/// `by: agent` when `opts` names agents, else keeping an existing `by` and
/// setting `off_since`. OpenCode and dsh rows are recorded alone. A dry
/// run writes nothing.
pub fn uninstall_all(
    home: &Path,
    dirs: &AgentDirs,
    cfg: &Config,
    rollup: Option<&Rollup>,
    index: Option<&Index>,
    opts: &AllOptions,
) -> Result<AllReport> {
    uninstall_with(
        home,
        dirs,
        cfg,
        Sources { rollup, index },
        opts,
        OffsetDateTime::now_utc(),
    )
}

fn uninstall_with(
    home: &Path,
    dirs: &AgentDirs,
    cfg: &Config,
    sources: Sources<'_>,
    opts: &AllOptions,
    now: OffsetDateTime,
) -> Result<AllReport> {
    let mut record = read_installed(home);
    let start = record.clone();
    let rows = status_with(dirs, cfg, &start);
    let mut report = AllReport {
        v: V,
        ..AllReport::default()
    };
    let mut failures = Vec::new();
    let narrowed = !opts.agents.is_empty();
    let by_for = |existing: Option<&RecordRow>| {
        if narrowed {
            Some("agent".to_owned())
        } else {
            existing.and_then(|r| r.by.clone())
        }
    };
    for agent in RowAgent::ALL {
        if !opts.covers(agent) {
            continue;
        }
        if agent.file_agents().is_empty() {
            let by = by_for(start.row(agent, None));
            record.set(agent, None, None, RecordState::Off, by, now);
            report.off.push(RowRef {
                agent,
                profile: None,
                file: None,
            });
            continue;
        }
        for row in rows.iter().filter(|r| r.agent == agent) {
            if agent == RowAgent::ClaudeCode {
                if let Some(dir) = &row.dir {
                    if row.state != RowState::NotAProfile && enables_plugin(dir) {
                        report.plugin_profiles.push(dir.clone());
                    }
                }
            }
            let Some(file) = row.file.clone() else {
                continue;
            };
            match plan_remove_all(&file, agent) {
                Ok(plan) if plan.change == "none" => report.unchanged.push(file.clone()),
                Ok(plan) => match apply(&plan, opts.dry_run) {
                    Ok(()) => report.removed.push(file.clone()),
                    Err(err) => {
                        failures.push(Failure { file, err });
                        continue;
                    }
                },
                Err(err) => {
                    failures.push(Failure { file, err });
                    continue;
                }
            }
            let by = by_for(start.row(agent, Some(&file)));
            record.set(
                agent,
                row.profile.clone(),
                Some(&file),
                RecordState::Off,
                by,
                now,
            );
        }
    }
    if !narrowed {
        record.off_since = Some(now);
    }
    // An uninstall never removes a project copy; it lists the ones it
    // leaves.
    if opts.covers(RowAgent::ClaudeCode) {
        let bin = chosen_binary(home).map(|(b, _)| b).unwrap_or_default();
        let copies =
            super::project_copies(home, dirs, cfg, sources.rollup, sources.index, &rows, &bin);
        report.kept_copies = copies.removable_as_kept();
        report.kept_copies.extend(copies.kept);
        report.copies_unreadable = copies.unreadable;
        report.copies_unfinished = copies.unfinished;
    }
    report.warnings = status_warnings(dirs, &rows, home)
        .into_iter()
        .filter(|w| matches!(w, Warning::NonDefaultHome { .. }))
        .collect();
    if !opts.dry_run && record != start {
        write_installed(home, &record)?;
    }
    failed(failures)?;
    Ok(report)
}

#[cfg(test)]
#[path = "all_tests.rs"]
mod tests;
