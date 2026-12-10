//! The coverage report (`docs/designs/coverage.md`, "The coverage report"):
//! the share of sessions that got their memory, and why the others didn't.
//!
//! [`report`] joins four things over a window: the sessions the rollup
//! holds, the hook log, what is installed now and what was installed when.
//! [`classify`] decides one session, and `report` calls it for every
//! session, so a screen that shows one session can't disagree with the
//! totals. The open gaps (`gaps.rs`) are decided here too, so the CLI and
//! the app list the same ones.
//!
//! It reads and never writes.

mod gaps;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Serialize, Serializer};
use time::{Date, Duration, OffsetDateTime};

use crate::config::Config;
use crate::hook_log::{self, Event, HookRun, Outcome as Ran, Why};
use crate::hooks::{
    self, AgentDirs, HookRecord, RecordState, RowAgent, RowNote, RowState, StatusRow,
};
use crate::index::Index;
use crate::rollup::{Rollup, SessionFacts};
use crate::scope::{self, StoredScope};

/// The share below which `cyber doctor --coverage` fails, as a percentage.
pub const TARGET_PERCENT: usize = 99;
/// How many eligible sessions the window needs before its rate counts: under
/// this the doctor reads `measuring` and `--coverage` doesn't fail.
pub const MEASURED_FROM: usize = 20;
/// One rollup bucket: a session whose activity is all in the current bucket
/// is kept by reading one bucket past `now`.
const BUCKET: i64 = 900;
/// How many misses the report lists.
const MISSES_LISTED: usize = 10;
/// A failure counts only when no delivery of the same start sits this close.
const SAME_START: Duration = Duration::seconds(10);

// ----------------------------------------------------------------- types

/// Why a session missed its memory; the first that applies, in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    /// The row is off: the person said no.
    HooksOff,
    /// The row has no hook now, or the session began before it had one.
    NoHookInstalled,
    /// An OpenCode or dsh session with no start line: the plugin doesn't
    /// call the hook.
    PluginNotUpdated,
    /// A start ended in `error`.
    HookError,
    /// A start ended in `engine-too-old`.
    EngineTooOld,
    /// A start was skipped for want of a `config.toml`.
    NotConfigured,
    /// Only rules were given where the workspace's block was due.
    RulesOnly,
    /// A start was claimed and nothing was delivered.
    ClaimedNotDelivered,
    /// A hook was installed and nothing ran.
    NoHookRun,
}

impl Reason {
    /// The reason's name, as the text form shows it.
    pub fn name(self) -> &'static str {
        match self {
            Reason::HooksOff => "hooks off",
            Reason::NoHookInstalled => "no hook installed",
            Reason::PluginNotUpdated => "plugin not updated",
            Reason::HookError => "hook error",
            Reason::EngineTooOld => "engine too old",
            Reason::NotConfigured => "not configured",
            Reason::RulesOnly => "rules only",
            Reason::ClaimedNotDelivered => "claimed, not delivered",
            Reason::NoHookRun => "no hook run",
        }
    }

    /// The name inside a gap's sentence: `plugin not updated` reads `the
    /// plugin doesn't call cyber`.
    pub fn gap_name(self) -> &'static str {
        match self {
            Reason::PluginNotUpdated => "the plugin doesn't call cyber",
            other => other.name(),
        }
    }

    /// What to do about a miss of this reason, and the cyber arguments that
    /// do it (without the leading `cyber`; none when the fix is a thing to
    /// check). `why` is the failing line's `why` for a hook error; the
    /// engine version a home needs comes from `ctx`.
    pub fn fix(self, ctx: &Context, row: &Row, why: Option<&str>) -> (String, Option<Vec<String>>) {
        let agent = row.agent.as_str();
        if row.state.is_none() {
            match row.agent {
                RowAgent::ClaudeCode => {
                    return (
                        "cyber can't tell which profile ran this session; its transcript is outside any profile's `projects` folder".to_owned(),
                        None,
                    );
                }
                RowAgent::Codex => {
                    return (
                        "cyber can't tell which Codex home ran this session; its transcript is outside any home's `sessions` folder".to_owned(),
                        None,
                    );
                }
                _ => {}
            }
        }
        let install = || {
            Some(
                ["hooks", "install", "--agent", agent]
                    .map(String::from)
                    .to_vec(),
            )
        };
        let shell = format!("run cyber hooks install --agent {agent}");
        match self {
            Reason::NoHookInstalled | Reason::RulesOnly => {
                if row.installable || row.agent != RowAgent::ClaudeCode {
                    (shell, install())
                } else {
                    let folder = row
                        .dir
                        .as_deref()
                        .map(|d| hooks::shorten(d, ctx.user_home.as_deref()))
                        .unwrap_or_default();
                    (
                        format!("{shell} from a shell where CLAUDE_CONFIG_DIR is {folder}"),
                        None,
                    )
                }
            }
            Reason::HooksOff => (
                format!("hooks are off for {agent}; run cyber hooks install --agent {agent} to turn them on"),
                None,
            ),
            Reason::PluginNotUpdated => (
                format!(
                    "install or update the cyber plugin for {agent}, or update cyber if the plugin is current"
                ),
                None,
            ),
            Reason::HookError => (
                match why {
                    Some(why) => format!("the hook failed ({why}); the hook log has the line"),
                    None => "the hook failed; the hook log has the line".to_owned(),
                },
                None,
            ),
            Reason::EngineTooOld => (
                match &ctx.engine {
                    Some(engine) => {
                        format!("update cyber: this home needs version {engine} or later")
                    }
                    None => "update cyber: this home was upgraded by a newer version".to_owned(),
                },
                None,
            ),
            Reason::NotConfigured => (
                "cyber isn't set up for this home: run `cyber setup` in a project".to_owned(),
                None,
            ),
            Reason::ClaimedNotDelivered => (
                "another copy of the hook took this start and never delivered; check the hook log for an error beside it".to_owned(),
                None,
            ),
            Reason::NoHookRun => (
                match (row.agent, &row.file) {
                    (RowAgent::Codex, _) => {
                        "trust cyber's hooks in Codex with /hooks, then start a new session"
                            .to_owned()
                    }
                    (_, Some(file)) => format!(
                        "check that {agent} loads {} and wasn't started with settings of its own",
                        hooks::shorten(file, ctx.user_home.as_deref())
                    ),
                    (RowAgent::OpenCode | RowAgent::Dsh, None) => {
                        format!("check that {agent} loads the cyber plugin")
                    }
                    (_, None) => format!(
                        "check that {agent} loads cyber's hook and wasn't started with settings of its own"
                    ),
                },
                None,
            ),
        }
    }
}

/// How a gap's fix reads on one line: its command with `cyber` in front, or
/// the `fix` text when it has no command.
pub fn command_or_fix(command: Option<&[String]>, fix: &str) -> String {
    match command {
        Some(args) => format!("cyber {}", args.join(" ")),
        None => fix.to_owned(),
    }
}

/// One miss: a session that didn't get its memory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Miss {
    pub session: String,
    pub agent: RowAgent,
    pub profile: Option<String>,
    /// The row's canonical folder.
    pub dir: Option<PathBuf>,
    /// The client the transcript names, read for the listed misses only.
    pub client: Option<String>,
    /// The session's folder, `~` for the home folder and under it.
    pub folder: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub started: OffsetDateTime,
    pub reason: Reason,
    /// The failing line's `why`, when the reason came from a line.
    pub why: Option<String>,
    /// The failing line's `source`.
    pub source: Option<String>,
}

/// What one session came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Covered,
    Miss(Miss),
    /// Every start line was `skipped` (`excluded`): the person kept the
    /// profile or agent out of cyber, so the session is neither covered nor
    /// a miss.
    Excluded,
    /// The session's tool is outside the target (Cursor, Muse, Command
    /// Code): it has no hook to measure.
    OutsideTarget,
    /// It began before the window, or the window has not opened.
    BeforeWindow,
}

/// One session's start lines and what they came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionCoverage {
    pub lines: Vec<HookRun>,
    pub outcome: Outcome,
}

/// A share: how many of the eligible sessions were covered.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Rate {
    pub eligible: usize,
    pub covered: usize,
    /// 0 to 1; none with no eligible session.
    pub rate: Option<f64>,
}

impl Rate {
    pub fn of(eligible: usize, covered: usize) -> Rate {
        Rate {
            eligible,
            covered,
            rate: (eligible > 0).then(|| covered as f64 / eligible as f64),
        }
    }

    /// The share as shown: a whole percent, floored, so 98.6% reads 98%
    /// and never passes for 99.
    pub fn percent(&self) -> Option<usize> {
        (self.eligible > 0).then(|| self.covered * 100 / self.eligible)
    }

    /// Whether the exact ratio is under the 99% target.
    pub fn below_target(&self) -> bool {
        self.eligible > 0 && self.covered * 100 < self.eligible * TARGET_PERCENT
    }
}

/// A [`Rate`] per agent.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AgentRate {
    pub name: String,
    #[serde(flatten)]
    pub rate: Rate,
}

/// A [`Rate`] per Claude Code profile.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProfileRate {
    pub name: String,
    pub dir: Option<PathBuf>,
    #[serde(flatten)]
    pub rate: Rate,
}

/// A [`Rate`] per repository: a remote, or a folder shown by its name with
/// its key beside it, so two folders of one name stay apart.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RepositoryRate {
    pub name: String,
    pub key: Option<String>,
    #[serde(flatten)]
    pub rate: Rate,
}

/// Sessions of an agent the target leaves out.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Outside {
    pub agent: String,
    pub sessions: usize,
    /// Cursor only: the share of its hook ids that match an indexed
    /// session.
    pub id_match: Option<f64>,
}

/// A profile whose hook and whose indexed sessions don't add up (Goal 4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Unmatched {
    pub profile: String,
    /// It has a hook installed.
    pub hooked: bool,
    /// How many sessions of it the index holds in the window.
    pub indexed: usize,
}

/// One day's eligible and covered sessions, a local date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Day {
    #[serde(serialize_with = "date_text")]
    pub date: Date,
    pub eligible: usize,
    pub covered: usize,
}

fn date_text<S: Serializer>(date: &Date, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    ))
}

/// One row: an agent and, for Claude Code, a profile.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Row {
    pub agent: RowAgent,
    pub profile: Option<String>,
    /// The canonical folder holding the row's file: a Claude Code profile or
    /// the Codex home; none for the other agents and the unknown rows.
    pub dir: Option<PathBuf>,
    /// None for OpenCode, dsh and the unknown rows.
    pub file: Option<PathBuf>,
    /// The `status --all` state; none for a row sessions name that no hook
    /// state can be read for (the unknown profile, the unknown Codex home).
    pub state: Option<RowState>,
    /// What `status --all` notes about the row; none for OpenCode, dsh and
    /// the unknown rows, which it has no row for.
    pub notes: Option<Vec<RowNote>>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub on_at: Option<OffsetDateTime>,
    /// None for Cursor, which is outside the target.
    pub eligible: Option<usize>,
    pub covered: Option<usize>,
    /// The last time a hook run covered one of the row's sessions.
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_covered: Option<OffsetDateTime>,
    /// Whether `cyber hooks install --agent` can reach the row: false for a
    /// folder only sessions name and for the unknown rows.
    #[serde(skip)]
    pub installable: bool,
    /// The folder the row's file was found in, before links were resolved.
    #[serde(skip)]
    found: Option<PathBuf>,
}

impl Row {
    fn from_status(s: &StatusRow) -> Row {
        let counted = s.agent != RowAgent::Cursor;
        Row {
            agent: s.agent,
            profile: s.profile.clone(),
            dir: s.dir.clone(),
            file: s.file.clone(),
            state: Some(s.state),
            notes: Some(s.notes.clone()),
            on_at: s.on_at,
            eligible: counted.then_some(0),
            covered: counted.then_some(0),
            last_covered: None,
            installable: true,
            found: hooks::found_dir(s).map(Path::to_path_buf),
        }
    }

    /// A row no `status_all` row stands for: sessions name it alone.
    fn named_by_sessions(agent: RowAgent) -> Row {
        let counted = agent != RowAgent::Cursor;
        Row {
            agent,
            profile: None,
            dir: None,
            file: None,
            state: None,
            notes: None,
            on_at: None,
            eligible: counted.then_some(0),
            covered: counted.then_some(0),
            last_covered: None,
            installable: false,
            found: None,
        }
    }

    /// The folder the row's file was found in, before links were resolved
    /// (`hooks::found_dir`): where an agent's reader names its transcript
    /// folder from.
    pub fn found_dir(&self) -> Option<&Path> {
        self.found.as_deref()
    }

    /// The row's key: `<agent>`, or `<agent>:<canonical folder>` for a
    /// Claude Code profile and a Codex home.
    pub fn key(&self) -> String {
        match (self.agent, &self.dir) {
            (RowAgent::ClaudeCode | RowAgent::Codex, Some(dir)) => {
                format!("{}:{}", self.agent.as_str(), dir.display())
            }
            _ => self.agent.as_str().to_owned(),
        }
    }

    /// The row as `status_all` gives it; none for a row with no state.
    fn status(&self) -> Option<StatusRow> {
        Some(StatusRow {
            agent: self.agent,
            profile: self.profile.clone(),
            dir: self.dir.clone(),
            file: self.file.clone(),
            state: self.state?,
            notes: self.notes.clone().unwrap_or_default(),
            on_at: self.on_at,
        })
    }

    /// Whether the row is the Claude Code profile at `folder` (as a
    /// transcript's path names it).
    fn is_profile_at(&self, folder: &Path, canonical: Option<&Path>) -> bool {
        self.agent == RowAgent::ClaudeCode
            && self.dir.is_some()
            && (self.found.as_deref() == Some(folder)
                || self.dir.as_deref() == Some(folder)
                || (canonical.is_some() && self.dir.as_deref() == canonical))
    }

    /// Whether the transcript at `path` is under the Codex row's `sessions`.
    fn holds_codex(&self, path: &Path) -> bool {
        self.agent == RowAgent::Codex
            && self.dir.is_some()
            && [self.found.as_deref(), self.dir.as_deref()]
                .into_iter()
                .flatten()
                .any(|d| path.starts_with(d.join("sessions")))
    }

    fn hooked(&self) -> bool {
        matches!(
            self.state,
            Some(RowState::Installed | RowState::RulesOnly | RowState::Plugin)
        )
    }
}

/// What kind of gap, one of the four in Open gaps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum OpenKind {
    HookMissing,
    HookedNotRead,
    MissedSinceInstall,
    KeepMissing,
}

/// One open gap, with the three texts a screen shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Open {
    pub agent: RowAgent,
    pub profile: Option<String>,
    pub dir: Option<PathBuf>,
    /// The row's key ([`Row::key`]).
    pub row: String,
    pub kind: OpenKind,
    /// The miss reason it carries; none for hook missing and hooked, not
    /// read.
    pub reason: Option<Reason>,
    pub sentence: String,
    pub menu: String,
    pub fix: String,
    /// The cyber arguments that fix it, without the leading `cyber`; none
    /// when the fix is a thing to check.
    pub command: Option<Vec<String>>,
}

/// The report.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Coverage {
    pub window_days: i64,
    /// None until the window opens: before cyber logged a hook run or
    /// recorded an install.
    #[serde(with = "time::serde::rfc3339::option")]
    pub window_start: Option<OffsetDateTime>,
    pub eligible: usize,
    pub covered: usize,
    /// None with no eligible session.
    pub rate: Option<f64>,
    pub by_agent: Vec<AgentRate>,
    pub by_profile: Vec<ProfileRate>,
    pub by_repository: Vec<RepositoryRate>,
    /// Automated sessions, rated apart from the target.
    pub automated: Rate,
    pub outside_target: Vec<Outside>,
    pub unmatched_profiles: Vec<Unmatched>,
    pub rows: Vec<Row>,
    pub open: Vec<Open>,
    pub misses: Vec<Miss>,
    pub days: Vec<Day>,
    /// The 95th percentile of `ms` over the window's start runs, by nearest
    /// rank.
    pub p95_start_ms: Option<u64>,
    /// Claude Code profiles whose hooks can't name a chip, because they run
    /// only cyber's plugin or its `--rules-only` user hook, which register
    /// session start alone (`docs/designs/chips.md`). Filled only while
    /// `$CYBER_HOME/chips/` exists, and left out of the JSON when empty, so
    /// the report without the folder is as it was.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub chips_ask_only: Vec<String>,
}

impl Coverage {
    /// The report of a home with nothing to measure from (no rollup, no
    /// index): every count 0 and every list empty but the rows `status_all`
    /// gave and the gaps that need no session.
    fn unmeasured(window: Duration, rows: &[StatusRow], gaps: &[hooks::HookGap]) -> Coverage {
        let open = gaps
            .iter()
            .map(|g| Open {
                agent: g.agent,
                profile: rows
                    .iter()
                    .find(|r| hooks::row_key(r) == g.row)
                    .and_then(|r| r.profile.clone()),
                dir: g.dir.clone(),
                row: g.row.clone(),
                kind: if g.command.is_some() {
                    OpenKind::HookMissing
                } else {
                    OpenKind::HookedNotRead
                },
                reason: None,
                sentence: g.sentence.clone(),
                menu: g.menu.clone(),
                fix: g.fix.clone(),
                command: g.command.clone(),
            })
            .collect();
        Coverage {
            window_days: window.whole_days(),
            window_start: None,
            eligible: 0,
            covered: 0,
            rate: None,
            by_agent: Vec::new(),
            by_profile: Vec::new(),
            by_repository: Vec::new(),
            automated: Rate::of(0, 0),
            outside_target: Vec::new(),
            unmatched_profiles: Vec::new(),
            rows: rows.iter().map(Row::from_status).collect(),
            open,
            misses: Vec::new(),
            days: Vec::new(),
            p95_start_ms: None,
            chips_ask_only: Vec::new(),
        }
    }

    /// The target agents' share, as [`Rate`].
    pub fn share(&self) -> Rate {
        Rate::of(self.eligible, self.covered)
    }

    /// Whether the window holds enough eligible sessions for its rate to
    /// count.
    pub fn measured(&self) -> bool {
        self.eligible >= MEASURED_FROM
    }

    /// Whether the measured rate is under the target: `cyber doctor
    /// --coverage` exits 1.
    pub fn below_target(&self) -> bool {
        self.measured() && self.share().below_target()
    }
}

// --------------------------------------------------------------- context

/// What [`report`] loads once and [`classify`] reads: the window, the rows,
/// the sessions in it, the stored scopes and the hook log's lines by id.
#[derive(Debug, Clone)]
pub struct Context {
    /// None while the window has not opened.
    pub window_start: Option<OffsetDateTime>,
    pub now: OffsetDateTime,
    pub rows: Vec<Row>,
    /// The sessions whose first turn is in the window, oldest first.
    pub sessions: Vec<SessionFacts>,
    /// The `engine` of the home's `format.json`, for `engine too old`.
    pub(crate) engine: Option<String>,
    pub(crate) user_home: Option<PathBuf>,
    workspace: Option<PathBuf>,
    scopes: HashMap<String, StoredScope>,
    /// `start` and `rules-only` lines, by session, oldest first.
    lines: HashMap<String, Vec<HookRun>>,
    /// Every session id the rollup returned, in or out of the window.
    indexed: HashSet<String>,
    /// Each window session's row key.
    assigned: HashMap<String, String>,
}

impl Context {
    /// The row with `key`.
    pub fn row(&self, key: &str) -> Option<&Row> {
        self.rows.iter().find(|r| r.key() == key)
    }

    /// The row `session` belongs to.
    pub fn row_of(&self, session: &SessionFacts) -> Option<&Row> {
        let key = match self.assigned.get(&session.id) {
            Some(key) => Some(key.clone()),
            None => find_row(&self.rows, session, self.lines_of(&session.id)),
        }?;
        self.row(&key)
    }

    /// The session's `start` and `rules-only` lines, oldest first.
    pub fn lines_of(&self, id: &str) -> &[HookRun] {
        self.lines.get(id).map(Vec::as_slice).unwrap_or(&[])
    }

    /// The stored scope's repository key and name, as the report groups by.
    fn scope_of(&self, id: &str) -> Option<&StoredScope> {
        self.scopes.get(id)
    }

    /// Whether the workspace serves the session's stored scope. A session
    /// with no stored scope is not served.
    fn serves(&self, id: &str) -> bool {
        self.scopes.get(id).is_some_and(|s| {
            scope::from_stored(self.workspace.as_deref(), s)
                .workspace
                .is_some()
        })
    }

    /// Whether `line` is a run that covers the session: a `start` that
    /// delivered or had nothing to give, or a `rules-only` one where no
    /// workspace serves the session.
    fn covers(&self, id: &str, line: &HookRun) -> bool {
        if !matches!(line.outcome, Ran::Delivered | Ran::Empty) {
            return false;
        }
        match line.event {
            Event::Start => true,
            Event::RulesOnly => !self.serves(id),
            _ => false,
        }
    }
}

/// The agent a tool or log name stands for.
fn agent_of(name: &str) -> Option<RowAgent> {
    RowAgent::ALL.into_iter().find(|a| a.as_str() == name)
}

/// Where the window starts: the later of `now - window` and the earlier of
/// the first monthly hook-log line and the first `on` time in the record;
/// none when neither exists, so the window has not opened.
fn window_start(
    home: &Path,
    installed: &HookRecord,
    window: Duration,
    now: OffsetDateTime,
) -> Option<OffsetDateTime> {
    let first_on = installed
        .rows
        .iter()
        .filter(|r| r.state == RecordState::On)
        .map(|r| r.at)
        .min();
    let began = match (hook_log::first_monthly_line_at(home), first_on) {
        (Some(a), Some(b)) => a.min(b),
        (a, b) => a.or(b)?,
    };
    Some(began.max(now - window).min(now))
}

/// The row a session belongs to, by key, when one exists.
fn find_row(rows: &[Row], session: &SessionFacts, lines: &[HookRun]) -> Option<String> {
    let agent = agent_of(&session.tool)?;
    let path = session.transcript_path.as_path();
    let found = match agent {
        RowAgent::ClaudeCode => match hooks::claude_profile_dir(path) {
            Some(folder) => rows
                .iter()
                .find(|r| r.is_profile_at(&folder, None))
                .or_else(|| {
                    let canonical = std::fs::canonicalize(&folder).ok()?;
                    rows.iter()
                        .find(|r| r.is_profile_at(&folder, Some(&canonical)))
                }),
            // No profile folder: the profile the session's own line names,
            // judged on the finished table, else the unknown profile.
            None => by_logged_name(rows, lines).or_else(|| {
                rows.iter()
                    .find(|r| r.agent == agent && r.state.is_none() && r.dir.is_none())
            }),
        },
        RowAgent::Codex => rows.iter().find(|r| r.holds_codex(path)).or_else(|| {
            rows.iter()
                .find(|r| r.agent == agent && r.state.is_none() && r.dir.is_none())
        }),
        _ => rows.iter().find(|r| r.agent == agent),
    };
    found.map(Row::key)
}

/// The Claude Code row a session's own start line names, when exactly one
/// row has that profile name (two folders can share one).
fn by_logged_name<'a>(rows: &'a [Row], lines: &[HookRun]) -> Option<&'a Row> {
    let name = lines
        .iter()
        .filter(|l| l.agent == RowAgent::ClaudeCode.as_str())
        .find_map(|l| l.profile.as_deref())?;
    let mut named = rows.iter().filter(|r| {
        r.agent == RowAgent::ClaudeCode && r.dir.is_some() && r.profile.as_deref() == Some(name)
    });
    match (named.next(), named.next()) {
        (Some(only), None) => Some(only),
        _ => None,
    }
}

/// Adds the row `session` needs and `find_row` didn't find: a Claude Code
/// profile folder only sessions name, the unknown profile, an unknown Codex
/// home, an OpenCode or dsh row, or a row for an agent with none.
#[allow(clippy::too_many_arguments)]
fn add_row(
    rows: &mut Vec<Row>,
    session: &SessionFacts,
    dirs: &AgentDirs,
    installed: &HookRecord,
    cfg: &Config,
    plugin_seen: &HashSet<RowAgent>,
) -> Option<String> {
    let agent = agent_of(&session.tool)?;
    let row = match agent {
        RowAgent::ClaudeCode => match hooks::claude_profile_dir(&session.transcript_path) {
            Some(folder) => {
                let canonical = std::fs::canonicalize(&folder).unwrap_or_else(|_| folder.clone());
                let file = hooks::claude_settings_path(&canonical);
                let (state, notes) = hooks::claude_profile_state(&canonical, cfg, dirs, installed);
                let on_at = installed
                    .row(agent, Some(&file))
                    .filter(|r| r.state == RecordState::On)
                    .map(|r| r.at);
                Row {
                    profile: Some(hooks::profile_name(&folder)),
                    dir: Some(canonical),
                    file: Some(file),
                    state: Some(state),
                    notes: Some(notes),
                    on_at,
                    found: Some(folder),
                    ..Row::named_by_sessions(agent)
                }
            }
            None => Row::named_by_sessions(agent),
        },
        RowAgent::Codex | RowAgent::Gemini | RowAgent::Cursor => Row::named_by_sessions(agent),
        RowAgent::OpenCode | RowAgent::Dsh => {
            let state = if hooks::is_excluded(cfg, dirs, agent, None) {
                RowState::Excluded
            } else if plugin_seen.contains(&agent) {
                RowState::Plugin
            } else {
                RowState::NoPluginHook
            };
            Row {
                state: Some(state),
                installable: true,
                ..Row::named_by_sessions(agent)
            }
        }
    };
    let key = row.key();
    rows.push(row);
    Some(key)
}

/// Loads what [`report`] and [`classify`] read, once.
#[allow(clippy::too_many_arguments)]
pub fn context(
    rollup: &Rollup,
    index: &Index,
    home: &Path,
    dirs: &AgentDirs,
    rows: &[StatusRow],
    installed: &HookRecord,
    cfg: &Config,
    window: Duration,
    now: OffsetDateTime,
) -> Context {
    let start = window_start(home, installed, window, now);
    let mut sessions: Vec<SessionFacts> = Vec::new();
    let mut indexed = HashSet::new();
    let mut lines: HashMap<String, Vec<HookRun>> = HashMap::new();
    if let Some(start) = start {
        if let Ok(found) = rollup.sessions_in(start, now + Duration::seconds(BUCKET)) {
            for in_range in found {
                indexed.insert(in_range.facts.id.clone());
                if in_range
                    .facts
                    .first_turn
                    .is_some_and(|t| t >= start && t <= now)
                {
                    sessions.push(in_range.facts);
                }
            }
        }
        sessions.sort_by(|a, b| (a.first_turn, &a.id).cmp(&(b.first_turn, &b.id)));
        // A day either side of the window, for sessions near its edges.
        let runs = hook_log::read(
            home,
            start - Duration::days(1),
            &[Event::Start, Event::RulesOnly],
        );
        for run in runs {
            lines.entry(run.session.clone()).or_default().push(run);
        }
        for list in lines.values_mut() {
            list.sort_by_key(|l| l.at);
        }
    }
    let plugin_seen: HashSet<RowAgent> = lines
        .values()
        .flatten()
        .filter(|l| l.event == Event::Start && start.is_some_and(|s| l.at >= s && l.at <= now))
        .filter_map(|l| agent_of(&l.agent))
        .collect();

    let mut table: Vec<Row> = rows.iter().map(Row::from_status).collect();
    // Only a person's top-level sessions of an agent in the target make a
    // row or are assigned to one: an automated run with a scratch profile
    // folder, or a sub-agent, counts only where the report rates it.
    let eligible: Vec<&SessionFacts> = sessions
        .iter()
        .filter(|s| matches!(kind_of(s), Kind::Eligible))
        .collect();
    // First every row, found by folder; a Claude Code session with no
    // profile folder waits for the second pass, which names it from its
    // own line against the finished table, so the order of the sessions
    // can't change the answer.
    for session in &eligible {
        let folderless = session.tool == RowAgent::ClaudeCode.as_str()
            && hooks::claude_profile_dir(&session.transcript_path).is_none();
        if !folderless && find_row(&table, session, &[]).is_none() {
            add_row(&mut table, session, dirs, installed, cfg, &plugin_seen);
        }
    }
    let mut assigned = HashMap::new();
    for session in eligible {
        let own = lines.get(&session.id).map(Vec::as_slice).unwrap_or(&[]);
        let key = find_row(&table, session, own)
            .or_else(|| add_row(&mut table, session, dirs, installed, cfg, &plugin_seen));
        if let Some(key) = key {
            assigned.insert(session.id.clone(), key);
        }
    }
    // Claude Code and Codex rows by folder (a row with no folder last), then
    // as `status_all` orders them.
    table.sort_by(|a, b| {
        (a.agent, a.dir.is_none(), &a.dir, &a.file).cmp(&(
            b.agent,
            b.dir.is_none(),
            &b.dir,
            &b.file,
        ))
    });

    Context {
        window_start: start,
        now,
        rows: table,
        sessions,
        engine: crate::config::home_format(home).engine,
        user_home: dirs.user_home.clone(),
        workspace: scope::canonical_workspace(cfg),
        scopes: index.scopes().unwrap_or_default(),
        lines,
        indexed,
        assigned,
    }
}

// -------------------------------------------------------------- classify

/// The start lines that count as failures: an `error` or `engine-too-old`
/// line, unless a delivered or empty line with the same `source` lies within
/// 10 seconds of it, which means another copy of the hook answered that
/// start (a plugin run whose resolve timed out beside a full start's
/// delivery).
fn failures(lines: &[HookRun]) -> Vec<&HookRun> {
    lines
        .iter()
        .filter(|l| matches!(l.outcome, Ran::Error | Ran::EngineTooOld))
        .filter(|l| {
            !lines.iter().any(|d| {
                matches!(d.outcome, Ran::Delivered | Ran::Empty)
                    && d.source == l.source
                    && (d.at - l.at).abs() <= SAME_START
            })
        })
        .collect()
}

/// Whether every line was `skipped` (`excluded`).
fn all_excluded(lines: &[HookRun]) -> bool {
    !lines.is_empty()
        && lines
            .iter()
            .all(|l| l.outcome == Ran::Skipped && l.why == Some(Why::Excluded))
}

/// The folder the session ran in, `~`-shortened.
fn folder_of(ctx: &Context, id: &str) -> Option<String> {
    let folder = ctx.scope_of(id)?.folder.as_deref()?;
    Some(hooks::shorten(folder, ctx.user_home.as_deref()))
}

/// Decides one session. The caller has already decided it is a session the
/// report counts (a top-level session of an agent in the target); this says
/// whether it got its memory, and if not, why.
pub fn classify(ctx: &Context, session: &SessionFacts) -> SessionCoverage {
    let lines = ctx.lines_of(&session.id).to_vec();
    if matches!(kind_of(session), Kind::Outside) {
        return SessionCoverage {
            lines,
            outcome: Outcome::OutsideTarget,
        };
    }
    let started = match (session.first_turn, ctx.window_start) {
        (Some(t), Some(start)) if t >= start => t,
        _ => {
            return SessionCoverage {
                lines,
                outcome: Outcome::BeforeWindow,
            }
        }
    };
    let outcome = decide(ctx, session, started, &lines);
    SessionCoverage { lines, outcome }
}

fn decide(
    ctx: &Context,
    session: &SessionFacts,
    started: OffsetDateTime,
    lines: &[HookRun],
) -> Outcome {
    if all_excluded(lines) {
        return Outcome::Excluded;
    }
    let failed = failures(lines);
    let covering = lines.iter().any(|l| ctx.covers(&session.id, l));
    if covering && failed.is_empty() {
        return Outcome::Covered;
    }
    let Some(agent) = agent_of(&session.tool) else {
        return Outcome::OutsideTarget;
    };
    let row = ctx.row_of(session);
    let state = row.and_then(|r| r.state);
    let on_at = row.and_then(|r| r.on_at);
    let line_of = |outcome: Ran, why: Option<Why>| {
        lines
            .iter()
            .find(|l| l.outcome == outcome && (why.is_none() || l.why == why))
    };

    // A row sessions name that no hook state can be read for (the unknown
    // profile, an unknown Codex home) has nothing to classify against.
    let unknown = row.is_some_and(|r| r.state.is_none())
        && matches!(agent, RowAgent::ClaudeCode | RowAgent::Codex);
    let (reason, line): (Reason, Option<&HookRun>) = if unknown {
        (Reason::NoHookRun, None)
    } else if state == Some(RowState::Off) {
        (Reason::HooksOff, None)
    } else if matches!(state, Some(RowState::Missing | RowState::Broken))
        || on_at.is_some_and(|on| started < on)
    {
        (Reason::NoHookInstalled, None)
    } else if matches!(agent, RowAgent::OpenCode | RowAgent::Dsh) && lines.is_empty() {
        (Reason::PluginNotUpdated, None)
    } else if let Some(l) = failed.iter().find(|l| l.outcome == Ran::Error) {
        (Reason::HookError, Some(*l))
    } else if let Some(l) = failed.first() {
        (Reason::EngineTooOld, Some(*l))
    } else if let Some(l) = line_of(Ran::Skipped, Some(Why::NoConfig)) {
        (Reason::NotConfigured, Some(l))
    } else if let Some(l) = lines
        .iter()
        .find(|l| l.event == Event::RulesOnly && matches!(l.outcome, Ran::Delivered | Ran::Empty))
    {
        (Reason::RulesOnly, Some(l))
    } else if let Some(l) = line_of(Ran::Skipped, Some(Why::Claimed)) {
        (Reason::ClaimedNotDelivered, Some(l))
    } else {
        (Reason::NoHookRun, None)
    };
    Outcome::Miss(Miss {
        session: session.id.clone(),
        agent,
        profile: row.and_then(|r| r.profile.clone()),
        dir: row.and_then(|r| r.dir.clone()),
        client: None,
        folder: folder_of(ctx, &session.id),
        started,
        reason,
        why: line
            .and_then(|l| l.why.as_ref())
            .map(|w| w.as_str().to_owned()),
        source: line.and_then(|l| l.source.clone()),
    })
}

/// What kind of session the report counts it as.
pub(crate) enum Kind {
    /// A person's top-level session of an agent in the target.
    Eligible,
    /// The same, started by a program: rated apart.
    Automated,
    /// A sub-agent's: counted nowhere.
    Subagent,
    /// An agent outside the target, counted.
    Outside,
}

pub(crate) fn kind_of(session: &SessionFacts) -> Kind {
    if session.parent.is_some() {
        return Kind::Subagent;
    }
    match session.tool.as_str() {
        "claude-code" | "codex" | "gemini" | "opencode" | "dsh" => {
            if session.automated {
                Kind::Automated
            } else {
                Kind::Eligible
            }
        }
        _ => Kind::Outside,
    }
}

mod measure;
mod report;
pub use measure::{measure, measure_with, Absent, Measure};
pub use report::report;

#[cfg(test)]
mod tests;
