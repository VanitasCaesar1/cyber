//! `hippo hook session-start|prompt|session-end`, run by the agents' hooks
//! with the hook's JSON on stdin (`session_id`, `cwd`, `source`, and
//! `prompt` for a prompt). A hook never harms the session: whatever goes
//! wrong, it prints nothing on stdout or stderr and exits 0, and it says
//! what happened in one line of the hook log,
//! `$HIPPO_HOME/logs/hooks-<yyyy-mm>.jsonl` (`docs/designs/coverage.md`).
//!
//! Every run checks, in order: `HIPPO_RUNNER` (a model run hippo started:
//! nothing at all), `config.toml` (none: `skipped`, `no-config`), the
//! home's `format.json` (newer than this engine: `engine-too-old`), on
//! Claude Code's path a call from cursor-agent (`skipped`,
//! `hooked-elsewhere`, under `cursor`), and whether the agent's whole
//! transcript folder is in `exclude_roots` (`skipped`, `excluded`). A start
//! then claims `hook-state/claims/<session>.start-<source>`, so two copies
//! of the hook answering one start give one block (the OpenCode and dsh
//! starts excepted, below), and resolves the
//! session's folder (`scope::resolve`, under a one-second deadline): the
//! workspace serves it when the folder, or its repository's main root, is
//! under the workspace's folder. A served start gets the workspace's block
//! and, for Claude Code, Codex and Gemini CLI, a session record; any other
//! gets the machine rules, or nothing.
//!
//! `--plugin` (hippo's Claude Code plugin) and `--rules-only` (the Claude
//! Code user hook) resolve first and stand down, before claiming, when the
//! session's own profile or a project settings file on the way up from its
//! folder runs the full hook, and `--rules-only` also when the profile
//! enables hippo's plugin.
//!
//! With `--agent codex` or `gemini` the output is the agent's JSON
//! (`hookSpecificOutput.additionalContext`), and the session is
//! `codex-<session_id>` or `gemini-<session_id>`, the id the adapter gives
//! it. `--agent cursor` answers Cursor's `sessionStart` with
//! `{"additional_context": …}`, from the first of the input's
//! `workspace_roots` the workspace serves. `--agent opencode` and `dsh` are
//! their plugins' start: the raw block, read-only, with no session record
//! and no start claim, since the plugin is the only copy and asks once per
//! start itself.
//!
//! A prompt passes over a sub-agent, resolves, and in a served workspace
//! claims the prompt (a keyed hash of its text), then, as before, records
//! the first prompt as the task with the relevant notes, and gives a later
//! prompt the notes and rules of a new topic. A session end ends the
//! record, if there is one.

use std::io::{self, Read, Write};
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant, SystemTime};

use hippo_core::config::{self, Config, Workspace};
use hippo_core::context::topic::{self, Topic};
use hippo_core::context::{self, Compiled, PartSelection};
use hippo_core::error::Error as CoreError;
use hippo_core::hook_log::{
    self, Claim, ClaimOf, Event, HookRun, IdSource, LoggedScope, Outcome, ScopeKind, Why,
};
use hippo_core::hooks::{self, AgentDirs, RowAgent};
use hippo_core::records::Tool;
use hippo_core::scope::{self, Resolved, Where};
use hippo_core::{adapters, guard, lessons, sessions};
use serde_json::Value;

use super::hooks::AgentArg;

#[derive(clap::Subcommand)]
pub enum Command {
    /// SessionStart: start the session and print the required context
    SessionStart {
        /// As the Claude Code plugin's hook: print the required context
        /// read-only, and nothing at all when a hook in the session's
        /// profile or folder already prints it
        #[arg(long, conflicts_with = "agent")]
        plugin: bool,
        /// Print only the kept rules (the Claude Code user hook): nothing
        /// when the full hook or hippo's plugin gives the session its block
        #[arg(long, conflicts_with = "plugin")]
        rules_only: bool,
        /// The agent running the hook: claude-code, codex, cursor, gemini,
        /// opencode or dsh
        #[arg(long, value_enum, default_value_t)]
        agent: AgentArg,
    },
    /// UserPromptSubmit: on the first prompt, record it as the task and print
    /// the relevant notes and the linter counts
    Prompt {
        /// The agent running the hook: claude-code, codex or gemini
        #[arg(long, value_enum, default_value_t)]
        agent: AgentArg,
    },
    /// SessionEnd: end the session (for Codex, with the last assistant
    /// message as a derived handoff)
    SessionEnd {
        /// The agent running the hook: claude-code, codex or gemini
        #[arg(long, value_enum, default_value_t)]
        agent: AgentArg,
    },
}

impl Command {
    fn agent(&self) -> AgentArg {
        match self {
            Command::SessionStart { agent, .. }
            | Command::Prompt { agent }
            | Command::SessionEnd { agent } => *agent,
        }
    }

    fn is_start(&self) -> bool {
        matches!(self, Command::SessionStart { .. })
    }

    /// The event a run logs until it knows better: the plugin's becomes
    /// `rules-only` outside a served workspace, a prompt's `topic` when it
    /// gives a new topic.
    fn event(&self) -> Event {
        match self {
            Command::SessionStart {
                rules_only: true, ..
            } => Event::RulesOnly,
            Command::SessionStart { .. } => Event::Start,
            Command::Prompt { .. } => Event::Prompt,
            Command::SessionEnd { .. } => Event::SessionEnd,
        }
    }
}

/// The most stdin a hook reads.
const INPUT_LIMIT: u64 = 1 << 20;

/// How long a hook waits for a read of the session's folder, or of the
/// workspace's path.
const DEADLINE: Duration = Duration::from_secs(1);

/// Why a run failed: one variant per `why` the log can hold, so the run
/// knows the category without reading a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HookError {
    /// stdin unreadable, unparseable or over 1 MiB, no usable folder, or a
    /// session id a record refuses.
    Input,
    /// `config.toml`, or a served run's `hippo.toml`, fails to load or
    /// refuses this hippo.
    Config,
    /// The home can't be read, or the claim can't be made.
    Home,
    /// The block is over its size budget.
    Budget,
    /// Reading the session's folder took over [`DEADLINE`].
    Timeout,
    /// Any other error from a record, the index or the workspace.
    Io,
}

impl HookError {
    fn why(self) -> Why {
        match self {
            HookError::Input => Why::Input,
            HookError::Config => Why::Config,
            HookError::Home => Why::Home,
            HookError::Budget => Why::Budget,
            HookError::Timeout => Why::Timeout,
            HookError::Io => Why::Io,
        }
    }
}

impl From<CoreError> for HookError {
    /// Where the variant tells the cause; a config load maps its errors to
    /// [`HookError::Config`] at the call.
    fn from(err: CoreError) -> Self {
        match err {
            CoreError::OverBudget { .. } => HookError::Budget,
            CoreError::InvalidSessionId(_) => HookError::Input,
            CoreError::Toml(_) | CoreError::Refused(_) => HookError::Config,
            _ => HookError::Io,
        }
    }
}

/// How a run that didn't fail ended.
#[derive(Debug, PartialEq, Eq)]
enum Ending {
    /// What to print on stdout; [`HookRun::bytes`] holds the block's size.
    Printed(String),
    /// Nothing in scope to give.
    Empty,
    Skipped(Why),
    EngineTooOld,
}

/// The log line as the run learns it: filled as the checks pass, so a run
/// that fails or panics half-way still logs what it knew.
struct Draft {
    /// The home the line goes to, once known.
    home: Option<PathBuf>,
    /// Whether the run may create `logs/`: not when there is no config.
    create_logs: bool,
    /// Whether a start passed the `format.json` check, and so sweeps.
    sweep: bool,
    run: HookRun,
}

pub fn run(command: Command) -> ExitCode {
    // hippo's own model runs: nothing at all, not even a line.
    if std::env::var_os(hippo_core::model::RUNNER_ENV).is_some_and(|v| !v.is_empty()) {
        return ExitCode::SUCCESS;
    }
    // Only the start of OpenCode, dsh and Cursor goes through the hook.
    if !command.is_start()
        && matches!(
            command.agent(),
            AgentArg::Opencode | AgentArg::Dsh | AgentArg::Cursor
        )
    {
        return ExitCode::SUCCESS;
    }
    panic::set_hook(Box::new(|_| {}));
    let begun = Instant::now();
    let mut draft = Draft {
        home: None,
        create_logs: true,
        sweep: false,
        run: HookRun::new(
            time::OffsetDateTime::now_utc(),
            RowAgent::from(command.agent()).as_str(),
            "",
            command.event(),
        ),
    };
    let result = panic::catch_unwind(AssertUnwindSafe(|| serve(&command, &mut draft)));
    finish(result, draft, begun);
    ExitCode::SUCCESS
}

/// Prints what a run gave, once, then writes its line and sweeps.
fn finish(
    result: std::thread::Result<Result<Ending, HookError>>,
    mut draft: Draft,
    begun: Instant,
) {
    let (outcome, why, out) = ending(result);
    if out.is_none() {
        draft.run.rules.clear();
        draft.run.notes.clear();
        draft.run.bytes = 0;
    }
    if let Some(out) = out {
        let mut stdout = io::stdout().lock();
        let _ = stdout.write_all(out.as_bytes());
        let _ = stdout.flush();
    }
    draft.run.outcome = outcome;
    draft.run.why = why;
    draft.run.ms = u64::try_from(begun.elapsed().as_millis()).unwrap_or(u64::MAX);
    if let Some(home) = &draft.home {
        hook_log::append(home, &draft.run, draft.create_logs);
        if draft.sweep {
            let _ = panic::catch_unwind(|| hook_log::sweep(home, SystemTime::now()));
        }
    }
}

/// The outcome, the reason and what to print, for a run's result.
fn ending(
    result: std::thread::Result<Result<Ending, HookError>>,
) -> (Outcome, Option<Why>, Option<String>) {
    match result {
        Ok(Ok(Ending::Printed(out))) => (Outcome::Delivered, None, Some(out)),
        Ok(Ok(Ending::Empty)) => (Outcome::Empty, None, None),
        Ok(Ok(Ending::Skipped(why))) => (Outcome::Skipped, Some(why), None),
        Ok(Ok(Ending::EngineTooOld)) => (Outcome::EngineTooOld, None, None),
        Ok(Err(err)) => (Outcome::Error, Some(err.why()), None),
        Err(_) => (Outcome::Error, Some(Why::Panic), None),
    }
}

/// The run: its checks, then its agent's path.
fn serve(command: &Command, d: &mut Draft) -> Result<Ending, HookError> {
    let dirs = AgentDirs::from_env();
    d.home = hippo_home(&dirs);
    let input = read_input();
    let agent = command.agent();
    name_session(agent, input.as_ref().ok(), d);
    if agent == AgentArg::ClaudeCode {
        d.run.profile = input
            .as_ref()
            .ok()
            .and_then(|i| claude_profile(i, &dirs))
            .map(|p| hooks::profile_name(&p));
    } else {
        d.run.profile = Some(RowAgent::from(agent).as_str().to_owned());
    }
    let home = d.home.clone().ok_or(HookError::Home)?;
    let cfg = match Config::load_quiet_in(&home) {
        Ok(cfg) => cfg,
        Err(CoreError::NotSetUp(_)) => {
            d.create_logs = false;
            return Ok(Ending::Skipped(Why::NoConfig));
        }
        Err(_) => return Err(HookError::Config),
    };
    let input = input?;
    if config::home_format(&home).format > config::HOME_FORMAT {
        return Ok(Ending::EngineTooOld);
    }
    d.sweep = command.is_start();
    let run = Run {
        cfg: &cfg,
        dirs: &dirs,
        input: &input,
    };
    match agent {
        AgentArg::ClaudeCode => run.claude_code(command, d),
        AgentArg::Codex => run.codex(command, Hooked::Codex, d),
        AgentArg::Gemini => run.codex(command, Hooked::Gemini, d),
        AgentArg::Cursor => run.cursor(d),
        AgentArg::Opencode => run.plugin_start(RowAgent::OpenCode, d),
        AgentArg::Dsh => run.plugin_start(RowAgent::Dsh, d),
    }
}

/// `$HIPPO_HOME` when set and not empty, else `~/.hippo`.
fn hippo_home(dirs: &AgentDirs) -> Option<PathBuf> {
    match std::env::var_os("HIPPO_HOME") {
        Some(dir) if !dir.is_empty() => Some(PathBuf::from(dir)),
        _ => dirs.user_home.as_ref().map(|h| h.join(".hippo")),
    }
}

/// stdin, read to its end, as JSON: up to [`INPUT_LIMIT`] bytes.
fn read_input() -> Result<Value, HookError> {
    let mut bytes = Vec::new();
    io::stdin()
        .take(INPUT_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| HookError::Input)?;
    if bytes.len() as u64 > INPUT_LIMIT {
        return Err(HookError::Input);
    }
    serde_json::from_slice(&bytes).map_err(|_| HookError::Input)
}

fn text<'a>(input: &'a Value, key: &str) -> Option<&'a str> {
    input
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

/// A random id for an input with none: it joins nothing, takes no claim
/// and begins no record.
fn generated() -> String {
    ulid::Ulid::generate().to_string().to_lowercase()
}

/// Fills the line's session, its source and the input's `source`, as the
/// agent's adapter names the session.
fn name_session(agent: AgentArg, input: Option<&Value>, d: &mut Draft) {
    let raw = input.and_then(|i| text(i, "session_id"));
    d.run.source = input.and_then(|i| text(i, "source")).map(str::to_owned);
    let (session, source) = match agent {
        AgentArg::ClaudeCode => match raw {
            Some(raw) => (raw.to_owned(), IdSource::Input),
            None => (generated(), IdSource::Generated),
        },
        AgentArg::Cursor => cursor_id(input),
        _ => {
            let name = RowAgent::from(agent).as_str();
            match raw.and_then(|raw| adapters::session_id(name, raw)) {
                Some(id) => (id, IdSource::Input),
                None => (generated(), IdSource::Generated),
            }
        }
    };
    d.run.session = session;
    d.run.id_source = source;
}

/// Cursor's session: its `session_id`, else its `conversation_id`, as
/// `cursor-<id>`.
fn cursor_id(input: Option<&Value>) -> (String, IdSource) {
    let named = |key: &str| {
        input
            .and_then(|i| text(i, key))
            .and_then(|raw| adapters::session_id("cursor", raw))
    };
    if let Some(id) = named("session_id") {
        (id, IdSource::Input)
    } else if let Some(id) = named("conversation_id") {
        (id, IdSource::ConversationId)
    } else {
        (generated(), IdSource::Generated)
    }
}

/// The Claude Code profile a session runs in: the folder above the
/// `projects` folder its `transcript_path` is in, else `$CLAUDE_CONFIG_DIR`,
/// else `~/.claude`.
fn claude_profile(input: &Value, dirs: &AgentDirs) -> Option<PathBuf> {
    text(input, "transcript_path")
        .and_then(|t| hooks::claude_profile_dir(Path::new(t)))
        .or_else(|| hooks::default_claude_profile(dirs))
}

/// The session's folder: the input's `cwd`, else `CLAUDE_PROJECT_DIR`,
/// else this process's folder.
fn session_folder(input: &Value) -> Result<PathBuf, HookError> {
    text(input, "cwd")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("CLAUDE_PROJECT_DIR")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        })
        .or_else(|| std::env::current_dir().ok())
        .ok_or(HookError::Input)
}

/// Where a session is, and whether a hook nearer to it already gives its
/// block.
struct Place {
    resolved: Resolved,
    /// Set by the stand-down walk: the profile or a project settings file
    /// on the way up runs the full hook (or, for rules-only, the profile
    /// enables hippo's plugin).
    hooked: bool,
}

impl Place {
    fn served(&self) -> bool {
        self.resolved.workspace.is_some()
    }

    fn kind(&self) -> ScopeKind {
        match self.resolved.at {
            Where::Repository(_) => ScopeKind::Repository,
            Where::Workspace => ScopeKind::Workspace,
            Where::Person => ScopeKind::Person,
        }
    }

    /// The repository the first prompt names: the main root's folder name,
    /// or none when it is the workspace's own folder.
    fn repo(&self) -> Option<String> {
        let root = self.resolved.main_root.as_deref()?;
        if self.resolved.workspace.as_deref() == Some(root) {
            return None;
        }
        root.file_name().map(|n| n.to_string_lossy().into_owned())
    }
}

/// What the stand-down walk checks: the profile's settings file, and
/// whether a profile that enables hippo's plugin also stands the run down.
struct Walk {
    profile_settings: Option<PathBuf>,
    plugin_too: bool,
}

impl Walk {
    fn hooked(&self, resolved: &Resolved, workspace: Option<&Path>, home: Option<&Path>) -> bool {
        let reads = |f: &Path, plugin: bool| {
            scope::read_small(f).is_some_and(|t| {
                hooks::text_runs_session_start(&t) || (plugin && hooks::text_enables_plugin(&t))
            })
        };
        if let Some(f) = &self.profile_settings {
            if reads(f, self.plugin_too) {
                return true;
            }
        }
        project_settings(resolved, workspace, home)
            .iter()
            .any(|f| reads(f, false))
    }
}

/// The project settings files Claude Code reads for a session:
/// `.claude/settings.json` and `.claude/settings.local.json` of each folder
/// from the session's up to its checkout's top (the folder itself outside a
/// repository), on to the workspace's folder when that is an ancestor of
/// it, and never at or above `$HOME`.
fn project_settings(
    resolved: &Resolved,
    workspace: Option<&Path>,
    home: Option<&Path>,
) -> Vec<PathBuf> {
    let Some(folder) = resolved.folder.as_deref() else {
        return Vec::new();
    };
    let mut top = resolved
        .checkout
        .as_deref()
        .filter(|c| folder.starts_with(c))
        .unwrap_or(folder);
    if let Some(ws) = workspace {
        if folder.starts_with(ws) && top.starts_with(ws) {
            top = ws;
        }
    }
    let home = home.map(|h| h.canonicalize().unwrap_or_else(|_| h.to_path_buf()));
    let mut files = Vec::new();
    for at in folder.ancestors() {
        if home.as_deref().is_some_and(|h| h.starts_with(at)) {
            break;
        }
        files.push(at.join(".claude/settings.json"));
        files.push(at.join(".claude/settings.local.json"));
        if at == top {
            break;
        }
    }
    files
}

/// The configured workspace's canonical folder, read under the deadline:
/// none when it is missing, can't be read in time, or isn't configured.
fn workspace_path(cfg: &Config) -> Option<PathBuf> {
    let cfg = cfg.clone();
    scope::within(move || scope::canonical_workspace(&cfg), DEADLINE)
        .ok()
        .flatten()
}

/// Resolves the session's folder, and walks for a nearer hook when asked,
/// all under the deadline.
fn locate(
    cfg: &Config,
    dirs: &AgentDirs,
    folder: PathBuf,
    walk: Option<Walk>,
) -> Result<Place, HookError> {
    locate_with(cfg, dirs, walk, move |ws, home| {
        scope::resolve(ws, &folder, home)
    })
}

/// [`locate`] for Cursor's several roots.
fn locate_roots(cfg: &Config, dirs: &AgentDirs, roots: Vec<PathBuf>) -> Result<Place, HookError> {
    locate_with(cfg, dirs, None, move |ws, home| {
        scope::resolve_roots(ws, &roots, home)
    })
}

fn locate_with(
    cfg: &Config,
    dirs: &AgentDirs,
    walk: Option<Walk>,
    resolve: impl FnOnce(Option<&Path>, Option<&Path>) -> Resolved + Send + 'static,
) -> Result<Place, HookError> {
    let workspace = workspace_path(cfg);
    let home = dirs.user_home.clone();
    deadline(DEADLINE, move || {
        let resolved = resolve(workspace.as_deref(), home.as_deref());
        let hooked =
            walk.is_some_and(|w| w.hooked(&resolved, workspace.as_deref(), home.as_deref()));
        Place { resolved, hooked }
    })
}

/// `f` on a second thread, or [`HookError::Timeout`] past `limit`.
fn deadline<T: Send + 'static>(
    limit: Duration,
    f: impl FnOnce() -> T + Send + 'static,
) -> Result<T, HookError> {
    scope::within(f, limit).map_err(|_| HookError::Timeout)
}

/// The served workspace, loaded only once a run is found served.
fn load_workspace(cfg: &Config) -> Result<Workspace, HookError> {
    Workspace::load(cfg).map_err(|_| HookError::Config)
}

/// Takes the claim of `of`, unless the session's id is generated: `Some`
/// when another run took it within the window, and the run stops.
fn claim(cfg: &Config, d: &Draft, of: ClaimOf) -> Result<Option<Ending>, HookError> {
    if d.run.id_source == IdSource::Generated {
        return Ok(None);
    }
    match hook_log::claim(&cfg.home, &d.run.session, of, SystemTime::now()) {
        Ok(Claim::New) => Ok(None),
        Ok(Claim::Taken) => Ok(Some(Ending::Skipped(Why::Claimed))),
        Err(_) => Err(HookError::Home),
    }
}

fn start_claim(cfg: &Config, d: &Draft) -> Result<Option<Ending>, HookError> {
    claim(
        cfg,
        d,
        ClaimOf::Start(hook_log::source_token(d.run.source.as_deref())),
    )
}

/// A sub-agent's input carries `agent_id`.
fn is_subagent(input: &Value) -> bool {
    input.get("agent_id").is_some_and(|v| !v.is_null())
}

/// `out` to print for a block of `text`, or nothing when the block is
/// empty; the line's size is the block's.
fn deliver(d: &mut Draft, text: &str, out: impl FnOnce(&str) -> String) -> Ending {
    if text.trim().is_empty() {
        return Ending::Empty;
    }
    d.run.bytes = text.len();
    Ending::Printed(out(text))
}

fn raw(text: &str) -> String {
    text.to_owned()
}

/// An agent whose hooks work as Codex's do: JSON on stdin with
/// `session_id`, `cwd`, `prompt` and `transcript_path`, and
/// `hookSpecificOutput.additionalContext` on stdout.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hooked {
    Codex,
    /// Gemini CLI: the same fields; its prompt event is `BeforeAgent`.
    Gemini,
}

impl Hooked {
    fn tool(self) -> Tool {
        match self {
            Hooked::Codex => Tool::Codex,
            Hooked::Gemini => Tool::Gemini,
        }
    }

    fn row(self) -> RowAgent {
        match self {
            Hooked::Codex => RowAgent::Codex,
            Hooked::Gemini => RowAgent::Gemini,
        }
    }

    fn prompt_event(self) -> &'static str {
        match self {
            Hooked::Codex => "UserPromptSubmit",
            Hooked::Gemini => "BeforeAgent",
        }
    }
}

/// How a path prints a block: raw (Claude Code), or as Codex's JSON for
/// an event.
#[derive(Clone, Copy)]
enum Printer {
    Raw,
    Codex(&'static str),
}

impl Printer {
    fn print(self, d: &mut Draft, text: &str) -> Ending {
        match self {
            Printer::Raw => deliver(d, text, raw),
            Printer::Codex(event) => deliver(d, text, |t| codex_context(event, t)),
        }
    }
}

/// Codex's hook output for `event`: JSON, so a block that starts with `[`
/// or `{` is not mistaken for broken JSON output.
fn codex_context(event: &str, text: &str) -> String {
    let output = serde_json::json!({
        "hookSpecificOutput": {"hookEventName": event, "additionalContext": text}
    });
    format!("{output}\n")
}

/// The checks passed: what every path reads.
struct Run<'a> {
    cfg: &'a Config,
    dirs: &'a AgentDirs,
    input: &'a Value,
}

impl Run<'_> {
    fn excluded(&self, agent: RowAgent, dir: Option<&Path>) -> bool {
        hooks::is_excluded(self.cfg, self.dirs, agent, dir)
    }

    /// The Claude Code path: the full hook, the plugin and rules-only.
    fn claude_code(&self, command: &Command, d: &mut Draft) -> Result<Ending, HookError> {
        if guard::payload_agent("claude-code", self.input) == "cursor" {
            let (session, source) = cursor_id(Some(self.input));
            d.run.agent = RowAgent::Cursor.as_str().to_owned();
            d.run.profile = Some(RowAgent::Cursor.as_str().to_owned());
            d.run.session = session;
            d.run.id_source = source;
            return Ok(Ending::Skipped(Why::HookedElsewhere));
        }
        let profile = claude_profile(self.input, self.dirs);
        if self.excluded(RowAgent::ClaudeCode, profile.as_deref()) {
            return Ok(Ending::Skipped(Why::Excluded));
        }
        let folder = session_folder(self.input)?;
        match command {
            Command::SessionStart { plugin: true, .. } => {
                self.plugin(profile.as_deref(), folder, d)
            }
            Command::SessionStart {
                rules_only: true, ..
            } => self.rules_only(profile.as_deref(), folder, d),
            Command::SessionStart { .. } => {
                if let Some(end) = start_claim(self.cfg, d)? {
                    return Ok(end);
                }
                let place = locate(self.cfg, self.dirs, folder, None)?;
                d.run.scope = Some(LoggedScope { kind: place.kind() });
                if !place.served() {
                    let (text, rules) = machine_rules(self.cfg);
                    d.run.rules = ids(&rules);
                    return Ok(deliver(d, &text, raw));
                }
                self.start_record(Tool::ClaudeCode, true, Printer::Raw, d)
            }
            Command::Prompt { .. } => self.prompt(None, folder, Printer::Raw, d),
            Command::SessionEnd { .. } => self.end(None, folder, d),
        }
    }

    /// A served start of Claude Code, Codex or Gemini CLI: the workspace's
    /// required parts and rules (and the ask about pending rules, for a
    /// top-level session), and a session record unless the id is
    /// generated.
    fn start_record(
        &self,
        tool: Tool,
        ask: bool,
        printer: Printer,
        d: &mut Draft,
    ) -> Result<Ending, HookError> {
        let ws = load_workspace(self.cfg)?;
        let generated = d.run.id_source == IdSource::Generated;
        let pending = if generated {
            None
        } else {
            Some(sessions::begin(&ws, tool, &d.run.session, None)?)
        };
        // One write of the record, after the compile; a compile error
        // still leaves the started record.
        let compiled = context::compile(
            &ws,
            None,
            None,
            None,
            pending.as_ref().map(|p| p.session()),
            ws.budget_bytes,
            PartSelection::Required,
        );
        let mut compiled = match compiled {
            Ok(compiled) => compiled,
            Err(err) => {
                if let Some(pending) = pending {
                    pending.save_started()?;
                }
                return Err(err.into());
            }
        };
        let view = lessons::rules_view(&self.cfg.home, true);
        let rules = add_rules(self.cfg, &view, &ws, &mut compiled);
        if ask {
            add_ask(self.cfg, &view, &ws, &mut compiled);
        }
        let text = compiled.text();
        if let Some(pending) = pending {
            pending.finish(compiled.bytes, &text)?;
            // The session's topic state begins with the rules it carries.
            let state = Topic {
                rules: rules.clone(),
                ..Topic::default()
            };
            let _ = state.save(&self.cfg.home, &d.run.session);
        }
        d.run.rules = ids(&rules);
        Ok(printer.print(d, &text))
    }

    /// hippo's Claude Code plugin: the workspace's required parts with its
    /// rules where the workspace serves the session (`start`), the machine
    /// rules elsewhere (`rules-only`), read-only; it stands down for the
    /// full hook.
    fn plugin(
        &self,
        profile: Option<&Path>,
        folder: PathBuf,
        d: &mut Draft,
    ) -> Result<Ending, HookError> {
        let walk = Walk {
            profile_settings: profile.map(hooks::claude_settings_path),
            plugin_too: false,
        };
        let place = locate(self.cfg, self.dirs, folder, Some(walk))?;
        d.run.scope = Some(LoggedScope { kind: place.kind() });
        d.run.event = if place.served() {
            Event::Start
        } else {
            Event::RulesOnly
        };
        if place.hooked {
            return Ok(Ending::Skipped(Why::HookedElsewhere));
        }
        if let Some(end) = start_claim(self.cfg, d)? {
            return Ok(end);
        }
        if !place.served() {
            let (text, rules) = machine_rules(self.cfg);
            d.run.rules = ids(&rules);
            return Ok(deliver(d, &text, raw));
        }
        let ws = load_workspace(self.cfg)?;
        let text = required_block(self.cfg, &ws, d)?;
        Ok(deliver(d, &text, raw))
    }

    /// The Claude Code user hook: every kept rule where the workspace
    /// serves the session, the machine rules elsewhere; it stands down for
    /// the full hook and for hippo's plugin.
    fn rules_only(
        &self,
        profile: Option<&Path>,
        folder: PathBuf,
        d: &mut Draft,
    ) -> Result<Ending, HookError> {
        let walk = Walk {
            profile_settings: profile.map(hooks::claude_settings_path),
            plugin_too: true,
        };
        let place = locate(self.cfg, self.dirs, folder, Some(walk))?;
        d.run.scope = Some(LoggedScope { kind: place.kind() });
        if place.hooked {
            return Ok(Ending::Skipped(Why::HookedElsewhere));
        }
        if let Some(end) = start_claim(self.cfg, d)? {
            return Ok(end);
        }
        let (text, rules) = if place.served() {
            let ws = load_workspace(self.cfg)?;
            let rules = lessons::rules_view(&self.cfg.home, true).rules(Some(&ws));
            let refs: Vec<&lessons::Rule> = rules.iter().collect();
            let (t, ids) = context::rules_text(&refs, self.cfg.remember.rules_budget());
            (if t.is_empty() { t } else { t + "\n" }, ids)
        } else {
            machine_rules(self.cfg)
        };
        d.run.rules = ids(&rules);
        Ok(deliver(d, &text, raw))
    }

    /// A Codex or Gemini CLI hook.
    fn codex(&self, command: &Command, agent: Hooked, d: &mut Draft) -> Result<Ending, HookError> {
        let home = match agent {
            Hooked::Codex => self.dirs.codex_home.as_deref(),
            Hooked::Gemini => None,
        };
        if self.excluded(agent.row(), home) {
            return Ok(Ending::Skipped(Why::Excluded));
        }
        let folder = session_folder(self.input)?;
        let top = !is_subagent(self.input);
        match command {
            Command::SessionStart { .. } => {
                if let Some(end) = start_claim(self.cfg, d)? {
                    return Ok(end);
                }
                let place = locate(self.cfg, self.dirs, folder, None)?;
                d.run.scope = Some(LoggedScope { kind: place.kind() });
                let printer = Printer::Codex("SessionStart");
                if place.served() {
                    return self.start_record(agent.tool(), top, printer, d);
                }
                // Outside a served workspace: the machine rules, to a
                // top-level session.
                if !top {
                    return Ok(Ending::Empty);
                }
                let (text, rules) = machine_rules(self.cfg);
                d.run.rules = ids(&rules);
                Ok(printer.print(d, &text))
            }
            Command::Prompt { .. } => {
                self.prompt(Some(agent), folder, Printer::Codex(agent.prompt_event()), d)
            }
            Command::SessionEnd { .. } => self.end(Some(agent), folder, d),
        }
    }

    /// A prompt: passed over in a sub-agent, nothing outside a served
    /// workspace; inside it, claimed, then the first prompt records the
    /// task with the relevant notes, and a later one gives a new topic's
    /// notes and rules.
    fn prompt(
        &self,
        agent: Option<Hooked>,
        folder: PathBuf,
        printer: Printer,
        d: &mut Draft,
    ) -> Result<Ending, HookError> {
        if is_subagent(self.input) {
            return Ok(Ending::Empty);
        }
        let place = locate(self.cfg, self.dirs, folder, None)?;
        d.run.scope = Some(LoggedScope { kind: place.kind() });
        if !place.served() {
            return Ok(Ending::Empty);
        }
        let prompt = text(self.input, "prompt").unwrap_or_default();
        if let Some(end) = claim(self.cfg, d, ClaimOf::Prompt(prompt))? {
            return Ok(end);
        }
        let ws = load_workspace(self.cfg)?;
        let id = d.run.session.clone();
        let Some(session) = sessions::get(&ws, &id)? else {
            return Ok(Ending::Empty);
        };
        if agent.is_some() && session.derived {
            return Ok(Ending::Empty);
        }
        // A later prompt: a new topic's notes and rules, if any. The first
        // prompt is told by the record's `task_seen`, not the topic state,
        // which is swept after 14 days.
        if session.task_seen {
            let Some(t) = topic::next(self.cfg, &ws, &id, prompt)? else {
                return Ok(Ending::Empty);
            };
            d.run.event = Event::Topic;
            d.run.rules = ids(&t.rules);
            d.run.notes = t.notes;
            return Ok(printer.print(d, &t.text));
        }
        // The first prompt: parts 5 and 6 within what is left of the
        // budget, then the prompt becomes the task.
        let budget = ws
            .budget_bytes
            .saturating_sub(session.context_bytes_at_start);
        let repo = place.repo();
        let compiled = context::compile(
            &ws,
            None,
            Some(prompt),
            repo.as_deref(),
            None,
            budget,
            PartSelection::Optional,
        )?;
        let text = compiled.text();
        sessions::set_task_seen_and_context(&ws, &id, prompt, Some(&text))?;
        first_prompt(self.cfg, &id, prompt, &compiled);
        d.run.notes.clone_from(&compiled.relevant);
        Ok(printer.print(d, &text))
    }

    /// A session end: the record ends, if there is one (for Codex and
    /// Gemini CLI, with the last assistant message as a derived handoff).
    fn end(
        &self,
        agent: Option<Hooked>,
        folder: PathBuf,
        d: &mut Draft,
    ) -> Result<Ending, HookError> {
        let place = locate(self.cfg, self.dirs, folder, None)?;
        d.run.scope = Some(LoggedScope { kind: place.kind() });
        if !place.served() {
            return Ok(Ending::Empty);
        }
        let ws = load_workspace(self.cfg)?;
        let id = d.run.session.clone();
        let Some(session) = sessions::get(&ws, &id)? else {
            return Ok(Ending::Empty);
        };
        match agent {
            None => {
                sessions::end(&ws, &id, &[], None, None)?;
            }
            Some(agent) => {
                if session.derived {
                    return Ok(Ending::Empty);
                }
                let handoff = text(self.input, "transcript_path")
                    .and_then(|path| last_assistant_text(agent, Path::new(path)));
                sessions::end_with_derived_handoff(&ws, &id, handoff.as_deref())?;
            }
        }
        Ok(Ending::Empty)
    }

    /// Cursor's `sessionStart`: the workspace's required parts and rules
    /// for the first of its roots the workspace serves, the machine rules
    /// otherwise; read-only.
    fn cursor(&self, d: &mut Draft) -> Result<Ending, HookError> {
        if self.excluded(RowAgent::Cursor, None) {
            return Ok(Ending::Skipped(Why::Excluded));
        }
        if let Some(end) = start_claim(self.cfg, d)? {
            return Ok(end);
        }
        let roots: Vec<PathBuf> = self
            .input
            .get("workspace_roots")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(PathBuf::from)
            .collect();
        let place = locate_roots(self.cfg, self.dirs, roots)?;
        d.run.scope = Some(LoggedScope { kind: place.kind() });
        let text = if place.served() {
            let ws = load_workspace(self.cfg)?;
            required_block(self.cfg, &ws, d)?
        } else {
            let (text, rules) = machine_rules(self.cfg);
            d.run.rules = ids(&rules);
            text
        };
        Ok(deliver(d, &text, |t| {
            format!("{}\n", serde_json::json!({ "additional_context": t }))
        }))
    }

    /// The OpenCode and dsh plugins' start: the workspace's required parts
    /// and rules where it serves the session, the machine rules elsewhere,
    /// raw; no record and no ask, since those plugins send no prompt or
    /// session end, and no start claim, since the plugin is the only copy.
    fn plugin_start(&self, agent: RowAgent, d: &mut Draft) -> Result<Ending, HookError> {
        if self.excluded(agent, None) {
            return Ok(Ending::Skipped(Why::Excluded));
        }
        let folder = session_folder(self.input)?;
        // No start claim: these agents have only hippo's plugin, which asks
        // once per session start, and a retry within the claim's window (a
        // cancelled call, a quick restart) must still get its block
        // (coverage.md, amended 2026-12-08).
        let place = locate(self.cfg, self.dirs, folder, None)?;
        d.run.scope = Some(LoggedScope { kind: place.kind() });
        let text = if place.served() {
            let ws = load_workspace(self.cfg)?;
            required_block(self.cfg, &ws, d)?
        } else {
            let (text, rules) = machine_rules(self.cfg);
            d.run.rules = ids(&rules);
            text
        };
        Ok(deliver(d, &text, raw))
    }
}

/// The workspace's required parts with its rules, read-only: what the
/// plugins and Cursor give a served session.
fn required_block(cfg: &Config, ws: &Workspace, d: &mut Draft) -> Result<String, HookError> {
    let mut compiled = context::compile(
        ws,
        None,
        None,
        None,
        None,
        ws.budget_bytes,
        PartSelection::Required,
    )?;
    let view = lessons::rules_view(&cfg.home, true);
    let rules = add_rules(cfg, &view, ws, &mut compiled);
    d.run.rules = ids(&rules);
    Ok(compiled.text())
}

/// The last assistant message of the Codex or Gemini CLI transcript at
/// `path`, redacted, as ingest would derive the handoff; `None` when the
/// file cannot be read or has none.
fn last_assistant_text(agent: Hooked, path: &Path) -> Option<String> {
    use hippo_core::adapters::{codex::Codex, gemini::Gemini, Adapter, Role};
    let root = path.parent().unwrap_or(path);
    let parsed = match agent {
        Hooked::Codex => Codex.parse(root, path).ok()?,
        Hooked::Gemini => Gemini.parse(root, path).ok()?,
    };
    let turn = parsed
        .turns
        .iter()
        .rev()
        .find(|turn| turn.role == Role::Assistant)?;
    Some(hippo_core::redact::redact(&turn.text).as_str().to_owned())
}

// ---------------------------------------------------------------------------
// Rules and topics

fn ids(rules: &[ulid::Ulid]) -> Vec<String> {
    rules.iter().map(ToString::to_string).collect()
}

/// Adds the kept rules to a workspace start block; their ids.
fn add_rules(
    cfg: &Config,
    view: &lessons::RulesView,
    ws: &Workspace,
    compiled: &mut Compiled,
) -> Vec<ulid::Ulid> {
    let rules = view.rules(Some(ws));
    compiled.add_rules(&rules, true, cfg.remember.rules_budget(), ws.budget_bytes)
}

/// Adds the ask about pending rules to a top-level session's start block,
/// when there are rules to ask about and it fits.
fn add_ask(cfg: &Config, view: &lessons::RulesView, ws: &Workspace, compiled: &mut Compiled) {
    let now = time::OffsetDateTime::now_utc();
    if let Some((text, ids)) = view.ask(&cfg.home, now) {
        if compiled.add_ask(&text, ws.budget_bytes) {
            lessons::mark_asked(&cfg.home, &ids, now);
        }
    }
}

/// The machine rules alone, as a block, and their ids; empty when there
/// are none.
fn machine_rules(cfg: &Config) -> (String, Vec<ulid::Ulid>) {
    let rules = lessons::rules_view(&cfg.home, true).rules(None);
    let refs: Vec<&lessons::Rule> = rules.iter().filter(|r| r.machine).collect();
    let (text, ids) = context::rules_text(&refs, cfg.remember.rules_budget());
    if text.is_empty() {
        return (text, ids);
    }
    (text + "\n", ids)
}

/// After the first prompt's notes: they join the topic state, with the
/// prompt's terms.
fn first_prompt(cfg: &Config, session: &str, prompt: &str, compiled: &Compiled) {
    let mut state = Topic::load(&cfg.home, session).unwrap_or_default();
    state.changed(
        &lessons::detect::key_terms(prompt),
        cfg.remember.reinject_every(),
    );
    state.notes.extend(compiled.relevant.iter().cloned());
    let _ = state.save(&cfg.home, session);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft() -> Draft {
        Draft {
            home: None,
            create_logs: true,
            sweep: false,
            run: HookRun::new(
                time::OffsetDateTime::now_utc(),
                "codex",
                "codex-s",
                Event::Start,
            ),
        }
    }

    #[test]
    fn a_read_past_the_deadline_is_a_timeout_logged_with_nothing_printed() {
        let slow = deadline(Duration::from_millis(20), || {
            std::thread::sleep(Duration::from_millis(400));
            1
        });
        assert_eq!(slow, Err(HookError::Timeout));
        let quick = deadline(Duration::from_secs(5), || 2);
        assert_eq!(quick, Ok(2));
        let (outcome, why, out) = ending(Ok(slow.map(|_| Ending::Empty)));
        assert_eq!(outcome, Outcome::Error);
        assert_eq!(why, Some(Why::Timeout));
        assert_eq!(out, None);
    }

    #[test]
    fn a_missing_workspace_path_is_no_workspace_not_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let mut cfg: Config = toml::from_str("").unwrap();
        cfg.workspace = Some(dir.path().join("gone"));
        assert_eq!(workspace_path(&cfg), None);
        cfg.workspace = None;
        assert_eq!(workspace_path(&cfg), None);
        cfg.workspace = Some(dir.path().to_path_buf());
        assert_eq!(
            workspace_path(&cfg),
            Some(dir.path().canonicalize().unwrap())
        );
    }

    #[test]
    fn every_ending_logs_its_outcome_and_only_a_delivery_prints() {
        let cases = [
            (
                Ok(Ok(Ending::Printed("block".into()))),
                Outcome::Delivered,
                None,
                true,
            ),
            (Ok(Ok(Ending::Empty)), Outcome::Empty, None, false),
            (
                Ok(Ok(Ending::Skipped(Why::Claimed))),
                Outcome::Skipped,
                Some(Why::Claimed),
                false,
            ),
            (
                Ok(Ok(Ending::EngineTooOld)),
                Outcome::EngineTooOld,
                None,
                false,
            ),
            (
                Ok(Err(HookError::Budget)),
                Outcome::Error,
                Some(Why::Budget),
                false,
            ),
        ];
        for (result, outcome, why, prints) in cases {
            let (o, w, out) = ending(result);
            assert_eq!((o, w, out.is_some()), (outcome, why, prints));
        }
        let panicked = panic::catch_unwind(|| -> Result<Ending, HookError> { panic!("boom") });
        assert_eq!(ending(panicked).1, Some(Why::Panic));
    }

    #[test]
    fn core_errors_map_to_their_reason() {
        let over = CoreError::OverBudget {
            required_bytes: 2,
            budget: 1,
        };
        assert_eq!(HookError::from(over), HookError::Budget);
        assert_eq!(
            HookError::from(CoreError::InvalidSessionId("../x".into())),
            HookError::Input
        );
        assert_eq!(
            HookError::from(CoreError::Refused("newer".into())),
            HookError::Config
        );
        assert_eq!(HookError::from(CoreError::MissingIndex), HookError::Io);
        assert_eq!(
            HookError::from(CoreError::Io(io::Error::other("x"))),
            HookError::Io
        );
    }

    #[test]
    fn an_empty_block_is_empty_and_a_delivery_records_its_size() {
        let mut d = draft();
        assert_eq!(deliver(&mut d, "  \n", raw), Ending::Empty);
        assert_eq!(d.run.bytes, 0);
        let out = Printer::Codex("SessionStart").print(&mut d, "[rules]");
        assert_eq!(d.run.bytes, 7);
        let Ending::Printed(out) = out else {
            panic!("{out:?}")
        };
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["hookSpecificOutput"]["additionalContext"], "[rules]");
    }

    #[test]
    fn the_walk_climbs_to_the_checkout_then_the_workspace_and_never_reaches_home() {
        let resolved = |folder: &str, checkout: Option<&str>| Resolved {
            at: Where::Person,
            workspace: None,
            folder: Some(PathBuf::from(folder)),
            main_root: None,
            checkout: checkout.map(PathBuf::from),
        };
        let folders = |files: Vec<PathBuf>| {
            let mut f: Vec<PathBuf> = files
                .into_iter()
                .map(|p| p.parent().unwrap().parent().unwrap().to_path_buf())
                .collect();
            f.dedup();
            f
        };
        let p = |s: &str| PathBuf::from(s);
        // In a repository: up to its top.
        let r = resolved("/w/repo/src/a", Some("/w/repo"));
        assert_eq!(
            folders(project_settings(&r, None, None)),
            [p("/w/repo/src/a"), p("/w/repo/src"), p("/w/repo")]
        );
        // On to the workspace's folder when it is an ancestor.
        assert_eq!(
            folders(project_settings(&r, Some(Path::new("/w")), None)),
            [p("/w/repo/src/a"), p("/w/repo/src"), p("/w/repo"), p("/w")]
        );
        // A worktree outside the workspace stops at its own top.
        let t = resolved("/t/wt/x", Some("/t/wt"));
        assert_eq!(
            folders(project_settings(&t, Some(Path::new("/w")), None)),
            [p("/t/wt/x"), p("/t/wt")]
        );
        // No repository: the folder alone.
        let n = resolved("/w/notes/a", None);
        assert_eq!(folders(project_settings(&n, None, None)), [p("/w/notes/a")]);
        // Never at or above $HOME.
        let h = resolved("/home/me", None);
        assert!(project_settings(&h, None, Some(Path::new("/home/me"))).is_empty());
        let under = resolved("/home/me/repo/a", Some("/home/me/repo"));
        assert_eq!(
            folders(project_settings(
                &under,
                Some(Path::new("/home")),
                Some(Path::new("/home/me"))
            )),
            [p("/home/me/repo/a"), p("/home/me/repo")]
        );
    }

    #[test]
    fn the_first_prompt_names_the_main_root_unless_it_is_the_workspace() {
        let place = |main: Option<&str>, ws: Option<&str>| Place {
            resolved: Resolved {
                at: Where::Workspace,
                workspace: ws.map(PathBuf::from),
                folder: None,
                main_root: main.map(PathBuf::from),
                checkout: None,
            },
            hooked: false,
        };
        assert_eq!(
            place(Some("/w/app"), Some("/w")).repo().as_deref(),
            Some("app")
        );
        assert_eq!(place(Some("/w"), Some("/w")).repo(), None);
        assert_eq!(place(None, Some("/w")).repo(), None);
    }

    #[test]
    fn a_profile_is_named_as_the_rollup_names_it() {
        assert_eq!(hooks::profile_name(Path::new("/u/.claude")), "default");
        assert_eq!(hooks::profile_name(Path::new("/u/.claude-work")), "work");
        assert_eq!(hooks::profile_name(Path::new("/u/profiles/alt")), "alt");
    }
}
