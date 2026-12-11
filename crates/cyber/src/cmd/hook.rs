//! `cyber hook session-start|prompt|session-end`, run by the agents' hooks
//! with the hook's JSON on stdin (`session_id`, `cwd`, `source`, and
//! `prompt` for a prompt). A hook never harms the session: whatever goes
//! wrong, it prints nothing on stdout or stderr and exits 0, and it says
//! what happened in one line of the hook log,
//! `$CYBER_HOME/logs/hooks-<yyyy-mm>.jsonl` (`docs/designs/coverage.md`).
//!
//! Every run checks, in order: `CYBER_RUNNER` (a model run cyber started:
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
//! `--plugin` (cyber's Claude Code plugin) and `--rules-only` (the Claude
//! Code user hook) resolve first and stand down, before claiming, when the
//! session's own profile or a project settings file on the way up from its
//! folder runs the full hook, and `--rules-only` also when the profile
//! enables cyber's plugin.
//!
//! With `--agent codex` or `gemini` the output is the agent's JSON
//! (`hookSpecificOutput.additionalContext`), and the session is
//! `codex-<session_id>` or `gemini-<session_id>`, the id the adapter gives
//! it. `--agent cursor` answers Cursor's `sessionStart` with
//! `{"additional_context": …}`, from the first of the input's
//! `workspace_roots` the workspace serves. `--agent opencode` and `dsh` are
//! their plugins' start: the raw block, read-only, with no session record
//! and no start claim, since the plugin is the only copy and asks once per
//! start itself. OpenCode's plugin also asks at a prompt whose first line is
//! a chip line, and gets the chip step alone ([`Run::opencode_prompt`]).
//!
//! A prompt passes over a sub-agent, resolves, and in a served workspace
//! claims the prompt (a keyed hash of its text), then, as before, records
//! the first prompt as the task with the relevant notes, and gives a later
//! prompt the notes and rules of a new topic. A session end ends the
//! record, if there is one.
//!
//! Chips (`docs/designs/chips.md`): while `$CYBER_HOME/chips/` exists, a
//! prompt whose first line is `chip: <name>` is claimed first, and gets that
//! chip (or one line saying why not) before today's output, before the
//! session's folder is resolved, so a slow or failing step after it still
//! leaves the chip; and a start with source `compact` or `resume` gets
//! back the chip the session had. Without the folder, a prompt costs one
//! `stat` and every output and log line is what it was.
//!
//! OpenCode (same design): `prompt --agent opencode` runs only the chip
//! step, for a first line `chip: <name>`, with no default, no holdout and no
//! prompt claim (the plugin is the only copy). It prints one JSON line,
//! `{"chip": …, "notice": …}`, and writes a log line; any other prompt, or
//! chips off, prints nothing and writes none. `session-start --agent
//! opencode` appends the chip the session's state names, so a session
//! continued in a new OpenCode process keeps it.
//!
//! The default chip (same design): while `chip_defaults` has an entry or
//! `CYBER_CHIP` is set, the first prompt of a session with a real id (no
//! state yet) settles its chip state whatever it brings, and one that names
//! no chip gets the session's default; a start whose source isn't `startup`
//! or `clear` and that finds no state settles it as `resumed`. With no default set, nothing differs.
//!
//! The Scorecard's holdout (`docs/designs/scorecard.md`): while
//! `scorecard_holdout` is on, a default pick on Claude Code or Codex (a new
//! session, a default whose chip would arrive, not a program's run) is
//! drawn into an arm by a hash of its session id. The chip arm gets the
//! chip; the holdout arm gets a one-line note in its place, and the state
//! keeps the withheld chip as `held_out`. A named chip is never held out.

use std::collections::BTreeSet;
use std::io::{self, Read, Write};
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant, SystemTime};

use cyber_core::chips::{self, Miss};
use cyber_core::config::{self, Config, Workspace};
use cyber_core::context::topic::{self, Topic};
use cyber_core::context::{self, Compiled, PartSelection};
use cyber_core::error::Error as CoreError;
use cyber_core::hook_log::{
    self, ChipVia, Claim, ClaimOf, Event, HookRun, IdSource, LoggedScope, Outcome, ScopeKind, Why,
};
use cyber_core::hooks::{self, AgentDirs, GuardAgent, RowAgent};
use cyber_core::records::Tool;
use cyber_core::scope::{self, Resolved, Where};
use cyber_core::scorecard::{self, Arm};
use cyber_core::{adapters, guard, lessons, sessions};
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
        /// when the full hook or cyber's plugin gives the session its block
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
        /// The agent running the hook: claude-code, codex, gemini or
        /// opencode (a chip line only)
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

/// The most characters Claude Code takes from one string of a hook's output
/// (`additionalContext` and `systemMessage` are measured one by one, and
/// plain stdout whole). A longer one is saved to a file and the agent gets
/// its path and the first 2 000 characters, so a chip past it would not
/// reach the model as a chip. It has no setting. Counted in bytes here,
/// which is at least as many. Source: Claude Code's hooks reference
/// (code.claude.com/docs/en/hooks), read 2026-12-10.
const CLAUDE_CONTEXT_LIMIT: usize = 10_000;

/// The variable Claude Code sets to say how it was started; one starting
/// `sdk-` is a program's run (`claude -p`, the Agent SDK).
const CLAUDE_ENTRYPOINT_ENV: &str = "CLAUDE_CODE_ENTRYPOINT";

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
    /// `config.toml`, or a served run's `cyber.toml`, fails to load or
    /// refuses this cyber.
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
    /// A step failed after a chip was composed: the chip alone, as it was
    /// printed, logged as delivered with the step's reason.
    Partial {
        out: String,
        bytes: usize,
        why: Why,
    },
}

/// What was composed for the chip, as the run prints it.
struct Printed {
    out: String,
    bytes: usize,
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
    /// Whether this run took the prompt claim.
    claimed: bool,
    /// The chip's output, set once the chip step or a restore has text: what
    /// a run prints alone when a later step fails.
    chip_out: Option<Printed>,
    /// The session's chip, saved once the run's output is printed.
    chip_state: Option<chips::State>,
    /// Whether the run writes no log line: an OpenCode prompt with nothing
    /// for the chip step, which costs the plugin nothing it can see.
    unlogged: bool,
    run: HookRun,
}

pub fn run(command: Command) -> ExitCode {
    // cyber's own model runs: nothing at all, not even a line.
    if std::env::var_os(cyber_core::model::RUNNER_ENV).is_some_and(|v| !v.is_empty()) {
        return ExitCode::SUCCESS;
    }
    // Only the start of dsh and Cursor goes through the hook, and for
    // OpenCode its start and a prompt (the chip step).
    let only_start = match command.agent() {
        AgentArg::Dsh | AgentArg::Cursor => true,
        AgentArg::Opencode => !matches!(
            command,
            Command::SessionStart { .. } | Command::Prompt { .. }
        ),
        _ => false,
    };
    if only_start && !command.is_start() {
        return ExitCode::SUCCESS;
    }
    panic::set_hook(Box::new(|_| {}));
    let begun = Instant::now();
    let mut draft = Draft {
        home: None,
        create_logs: true,
        sweep: false,
        claimed: false,
        chip_out: None,
        chip_state: None,
        unlogged: false,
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
    let result = keep_chip(result, draft.chip_out.take(), &mut draft.run);
    let (outcome, why, out) = ending(result);
    if out.is_none() {
        draft.run.rules.clear();
        draft.run.notes.clear();
        draft.run.bytes = 0;
        draft.run.chip = None;
        draft.run.chip_via = None;
        draft.run.arm = None;
    }
    // After the output is composed, never before: a run that prints
    // nothing leaves the chip to be delivered by a later prompt. A state
    // that only settles the session (no default applies, or a resume) has
    // nothing to print, so a run that ended with nothing to give still
    // writes it; a run that failed or stood down doesn't.
    let settles_quietly =
        draft.chip_state.as_ref().is_some_and(|s| s.chip.is_none()) && outcome == Outcome::Empty;
    if let (true, Some(state), Some(home)) = (
        out.is_some() || settles_quietly,
        &draft.chip_state,
        &draft.home,
    ) {
        let _ = state.save(home, &draft.run.session, &draft.run.id_source);
    }
    if let Some(out) = out {
        let mut stdout = io::stdout().lock();
        let _ = stdout.write_all(out.as_bytes());
        let _ = stdout.flush();
    }
    draft.run.outcome = outcome;
    draft.run.why = why;
    draft.run.ms = u64::try_from(begun.elapsed().as_millis()).unwrap_or(u64::MAX);
    if draft.unlogged {
        return;
    }
    if let Some(home) = &draft.home {
        hook_log::append(home, &draft.run, draft.create_logs);
        if draft.sweep {
            let _ = panic::catch_unwind(|| hook_log::sweep(home, SystemTime::now()));
        }
    }
}

/// A failed step after a chip was composed still gives the chip: the run
/// ends as [`Ending::Partial`], with no rules or notes. A panic prints
/// nothing, and a run that failed before any chip text is as it was.
fn keep_chip(
    result: std::thread::Result<Result<Ending, HookError>>,
    chip: Option<Printed>,
    run: &mut HookRun,
) -> std::thread::Result<Result<Ending, HookError>> {
    match (result, chip) {
        (Ok(Err(err)), Some(chip)) => {
            run.rules.clear();
            run.notes.clear();
            run.bytes = chip.bytes;
            Ok(Ok(Ending::Partial {
                out: chip.out,
                bytes: chip.bytes,
                why: err.why(),
            }))
        }
        (result, _) => result,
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
        Ok(Ok(Ending::Partial { out, why, .. })) => (Outcome::Delivered, Some(why), Some(out)),
        Ok(Err(err)) => (Outcome::Error, Some(err.why()), None),
        Err(_) => (Outcome::Error, Some(Why::Panic), None),
    }
}

/// The run: its checks, then its agent's path.
fn serve(command: &Command, d: &mut Draft) -> Result<Ending, HookError> {
    let dirs = AgentDirs::from_env();
    d.home = cyber_home(&dirs);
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
        AgentArg::Opencode => match command {
            Command::Prompt { .. } => run.opencode_prompt(d),
            _ => run.plugin_start(RowAgent::OpenCode, d),
        },
        AgentArg::Dsh => run.plugin_start(RowAgent::Dsh, d),
    }
}

/// The home by the rule (`names::home`), for the hook's own `$HOME`.
fn cyber_home(dirs: &AgentDirs) -> Option<PathBuf> {
    cyber_core::names::home_choice_from_env(dirs.user_home.as_deref()).map(|c| c.path)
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
    /// enables cyber's plugin).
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
/// whether a profile that enables cyber's plugin also stands the run down.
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
    /// A plugin's raw block, which stays raw when a chip is added: the
    /// plugin wraps it itself, and OpenCode limits no string's size.
    Plain,
    Codex(&'static str),
    /// Claude Code's JSON for an event, used when a chip or a restore adds
    /// text: `additionalContext` for the model, and a miss line also as
    /// `systemMessage` for the person.
    ClaudeJson(&'static str),
}

impl Printer {
    /// This path for a run that adds a chip: Claude Code's plain text
    /// becomes its JSON for `event`.
    fn with_chip(self, event: &'static str) -> Printer {
        match self {
            Printer::Raw => Printer::ClaudeJson(event),
            other => other,
        }
    }

    /// The most bytes of one string this agent takes, if it limits it.
    fn limit(self) -> Option<usize> {
        match self {
            Printer::Raw | Printer::ClaudeJson(_) => Some(CLAUDE_CONTEXT_LIMIT),
            Printer::Codex(_) | Printer::Plain => None,
        }
    }

    /// `text` as this path prints it, with `notice` for the person where
    /// the agent can show it.
    fn render(self, text: &str, notice: Option<&str>) -> String {
        match self {
            Printer::Raw | Printer::Plain => text.to_owned(),
            Printer::Codex(event) => codex_context(event, text),
            Printer::ClaudeJson(event) => claude_context(event, text, notice),
        }
    }

    fn print(self, d: &mut Draft, text: &str) -> Ending {
        self.print_notice(d, text, None)
    }

    fn print_notice(self, d: &mut Draft, text: &str, notice: Option<&str>) -> Ending {
        deliver(d, text, |t| self.render(t, notice))
    }
}

/// Claude Code's hook output for `event`: JSON with the model's context and,
/// for a miss, the same line as a `systemMessage` the person sees.
fn claude_context(event: &str, text: &str, notice: Option<&str>) -> String {
    let mut output = serde_json::json!({
        "hookSpecificOutput": {"hookEventName": event, "additionalContext": text}
    });
    if let Some(notice) = notice {
        output["systemMessage"] = Value::from(notice);
    }
    format!("{output}\n")
}

/// What the chip step or a restore adds to a run.
struct ChipOut {
    /// What the model gets: the chip's bytes, or a miss line.
    text: String,
    /// A miss line, for the person too.
    notice: Option<String>,
    /// The chip's bytes, which come off a budget; 0 for a miss line.
    cost: usize,
}

impl ChipOut {
    /// A budget less the chip's bytes and the blank line after them. With
    /// the agent's own output limit, the smaller of the two first: the
    /// chip's bytes come off what fits in one string. A run with no chip
    /// text (or only a miss line) keeps `budget`.
    fn room(chip: Option<&ChipOut>, printer: Printer, budget: usize) -> usize {
        match chip {
            Some(c) if c.cost > 0 => printer
                .limit()
                .map_or(budget, |l| budget.min(l))
                .saturating_sub(c.cost + 2),
            _ => budget,
        }
    }

    /// The chip before today's text: a blank line between.
    fn before(&self, notes: &str) -> String {
        if notes.trim().is_empty() {
            return self.text.clone();
        }
        format!("{}{}{notes}", self.text, gap(&self.text))
    }

    /// The chip after a block: a blank line between.
    fn after(&self, block: &str) -> String {
        if block.trim().is_empty() {
            return self.text.clone();
        }
        format!("{block}{}{}", gap(block), self.text)
    }
}

/// What separates `text` from a block that follows it: a blank line.
fn gap(text: &str) -> &'static str {
    if text.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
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

    fn guarded(&self, agent: RowAgent, folder: Option<&Path>) -> Guarded {
        let installed = match agent {
            RowAgent::ClaudeCode => claude_profile(self.input, self.dirs)
                .map(|p| (hooks::claude_settings_path(&p), GuardAgent::ClaudeCode)),
            RowAgent::Codex => self
                .dirs
                .codex_home
                .as_deref()
                .map(|h| (hooks::codex_hooks_path(h), GuardAgent::Codex)),
            RowAgent::Gemini => {
                hooks::gemini_settings_path(self.dirs).map(|p| (p, GuardAgent::Gemini))
            }
            RowAgent::Cursor => {
                hooks::cursor_hooks_path(self.dirs).map(|p| (p, GuardAgent::Cursor))
            }
            RowAgent::OpenCode | RowAgent::Dsh => None,
        };
        Guarded {
            installed,
            folder: folder.map(Path::to_path_buf),
        }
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
        let guard = self.guarded(RowAgent::ClaudeCode, Some(&folder));
        match command {
            Command::SessionStart { plugin: true, .. } => {
                self.plugin(profile.as_deref(), folder, &guard, d)
            }
            Command::SessionStart {
                rules_only: true, ..
            } => self.rules_only(profile.as_deref(), folder, &guard, d),
            Command::SessionStart { .. } => {
                if let Some(end) = start_claim(self.cfg, d)? {
                    return Ok(end);
                }
                let (printer, chip) = self.restore(
                    d,
                    Printer::Raw,
                    Some(&["compact", "resume"]),
                    "SessionStart",
                );
                let place = locate(self.cfg, self.dirs, folder, None)?;
                d.run.scope = Some(LoggedScope { kind: place.kind() });
                if !place.served() {
                    let text = machine_rules(self.cfg, &guard, d);
                    return Ok(start_output(printer, d, &text, chip.as_ref()));
                }
                self.start_record(Tool::ClaudeCode, true, printer, chip.as_ref(), &guard, d)
            }
            Command::Prompt { .. } => self.prompt(None, folder, Printer::Raw, d),
            Command::SessionEnd { .. } => self.end(None, folder, d),
        }
    }

    /// A served start of Claude Code, Codex or Gemini CLI: the workspace's
    /// required parts and rules (and the ask about pending rules, for a
    /// top-level session), and a session record unless the id is
    /// generated.
    ///
    /// A restored `chip` goes after the block. The required parts are
    /// never trimmed (a smaller budget would fail them), so the rules and
    /// the ask are given what the chip's bytes leave; the chip's bytes
    /// count in the record's `context_bytes_at_start`.
    fn start_record(
        &self,
        tool: Tool,
        ask: bool,
        printer: Printer,
        chip: Option<&ChipOut>,
        guard: &Guarded,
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
        let room = ChipOut::room(chip, printer, ws.budget_bytes);
        let view = lessons::rules_view(&self.cfg.home, true);
        let (rules, held) = add_rules(self.cfg, &view, &ws, &mut compiled, room, guard);
        if ask {
            add_ask(self.cfg, &view, &mut compiled, room);
        }
        let text = compiled.text();
        if let Some(pending) = pending {
            pending.finish(compiled.bytes + chip.map_or(0, |c| c.cost), &text)?;
            // The session's topic state begins with the rules it carries.
            let state = Topic {
                rules: rules.clone(),
                ..Topic::default()
            };
            let _ = state.save(&self.cfg.home, &d.run.session);
        }
        d.run.rules = ids(&rules);
        d.run.held = ids(&held);
        Ok(start_output(printer, d, &text, chip))
    }

    /// cyber's Claude Code plugin: the workspace's required parts with its
    /// rules where the workspace serves the session (`start`), the machine
    /// rules elsewhere (`rules-only`), read-only; it stands down for the
    /// full hook.
    fn plugin(
        &self,
        profile: Option<&Path>,
        folder: PathBuf,
        guard: &Guarded,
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
            let text = machine_rules(self.cfg, guard, d);
            return Ok(deliver(d, &text, raw));
        }
        let ws = load_workspace(self.cfg)?;
        let text = required_block(self.cfg, &ws, guard, d)?;
        Ok(deliver(d, &text, raw))
    }

    /// The Claude Code user hook: every kept rule where the workspace
    /// serves the session, the machine rules elsewhere; it stands down for
    /// the full hook and for cyber's plugin.
    fn rules_only(
        &self,
        profile: Option<&Path>,
        folder: PathBuf,
        guard: &Guarded,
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
        let text = if place.served() {
            let ws = load_workspace(self.cfg)?;
            let rules = lessons::rules_view(&self.cfg.home, true).rules(Some(&ws));
            let held = guard.held(&self.cfg.home, &rules);
            let refs: Vec<&lessons::Rule> =
                rules.iter().filter(|r| !held.contains(&r.id)).collect();
            let (t, given) = context::rules_text(&refs, self.cfg.remember.rules_budget());
            d.run.rules = ids(&given);
            d.run.held = ids(&held.into_iter().collect::<Vec<_>>());
            if t.is_empty() {
                t
            } else {
                t + "\n"
            }
        } else {
            machine_rules(self.cfg, guard, d)
        };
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
        let guard = self.guarded(agent.row(), Some(&folder));
        let top = !is_subagent(self.input);
        match command {
            Command::SessionStart { .. } => {
                if let Some(end) = start_claim(self.cfg, d)? {
                    return Ok(end);
                }
                let printer = Printer::Codex("SessionStart");
                // A resumed top-level session gets back its chip.
                let (printer, chip) = self.restore(d, printer, Some(&["resume"]), "SessionStart");
                let place = locate(self.cfg, self.dirs, folder, None)?;
                d.run.scope = Some(LoggedScope { kind: place.kind() });
                if place.served() {
                    return self.start_record(agent.tool(), top, printer, chip.as_ref(), &guard, d);
                }
                // Outside a served workspace: the machine rules, to a
                // top-level session.
                if !top {
                    return Ok(Ending::Empty);
                }
                let text = machine_rules(self.cfg, &guard, d);
                Ok(start_output(printer, d, &text, chip.as_ref()))
            }
            Command::Prompt { .. } => {
                self.prompt(Some(agent), folder, Printer::Codex(agent.prompt_event()), d)
            }
            Command::SessionEnd { .. } => self.end(Some(agent), folder, d),
        }
    }

    /// A prompt: passed over in a sub-agent. A first line `chip: <name>` is
    /// claimed and answered first, with the chip or a line saying why not
    /// ([`Run::chip_step`]). Nothing else outside a served workspace;
    /// inside it, claimed (once), then the first prompt records the task
    /// with the relevant notes, and a later one gives a new topic's notes
    /// and rules. The chip's bytes come off those notes' budget, so the
    /// notes give way and the chip is never cut; if a step after the chip
    /// fails, the chip is still printed (`finish`).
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
        let prompt = text(self.input, "prompt").unwrap_or_default();
        let chip = match self.chip_step(prompt, &folder, agent, false, d)? {
            ChipStep::Stop(end) => return Ok(end),
            ChipStep::None => None,
            ChipStep::Chip(chip) => Some(chip),
        };
        let Some(chip) = chip else {
            return Ok(
                match self.prompt_notes(agent, folder, prompt, printer, None, d)? {
                    Notes::Text(text) => printer.print(d, &text),
                    Notes::Stop(end) => end,
                    Notes::None => Ending::Empty,
                },
            );
        };
        let printer = printer.with_chip("UserPromptSubmit");
        d.chip_out = Some(Printed {
            out: printer.render(&chip.text, chip.notice.as_deref()),
            bytes: chip.text.len(),
        });
        let notes = self.prompt_notes(agent, folder, prompt, printer, Some(&chip), d)?;
        let text = match notes {
            Notes::Text(notes) => chip.before(&notes),
            // The chip step took the claim, so no run stops here.
            Notes::Stop(_) | Notes::None => chip.text.clone(),
        };
        Ok(printer.print_notice(d, &text, chip.notice.as_deref()))
    }

    /// Today's prompt steps: the text to give, or none (not served, no
    /// record, a derived session, or nothing new), or a stop when another
    /// copy of the hook holds the claim.
    fn prompt_notes(
        &self,
        agent: Option<Hooked>,
        folder: PathBuf,
        prompt: &str,
        printer: Printer,
        chip: Option<&ChipOut>,
        d: &mut Draft,
    ) -> Result<Notes, HookError> {
        let guard = self.guarded(
            agent.map_or(RowAgent::ClaudeCode, Hooked::row),
            Some(&folder),
        );
        let place = locate(self.cfg, self.dirs, folder, None)?;
        d.run.scope = Some(LoggedScope { kind: place.kind() });
        if !place.served() {
            return Ok(Notes::None);
        }
        if let Some(end) = self.prompt_claim(prompt, d)? {
            return Ok(Notes::Stop(end));
        }
        let ws = load_workspace(self.cfg)?;
        let id = d.run.session.clone();
        let Some(session) = sessions::get(&ws, &id)? else {
            return Ok(Notes::None);
        };
        if agent.is_some() && session.derived {
            return Ok(Notes::None);
        }
        // A later prompt: a new topic's notes and rules, if any. The first
        // prompt is told by the record's `task_seen`, not the topic state,
        // which is swept after 14 days.
        if session.task_seen {
            let budget = ChipOut::room(chip, printer, ws.budget_bytes);
            let Some(t) = topic::next(self.cfg, &ws, &id, prompt, budget, &guard.as_guard())?
            else {
                return Ok(Notes::None);
            };
            if chip.is_some() && t.rules.is_empty() && t.notes.is_empty() {
                return Ok(Notes::None);
            }
            d.run.event = Event::Topic;
            d.run.rules = ids(&t.rules);
            d.run.held = ids(&t.held);
            d.run.notes = t.notes;
            return Ok(Notes::Text(t.text));
        }
        // The first prompt: parts 5 and 6 within what is left of the
        // budget, then the prompt becomes the task.
        let budget = ChipOut::room(
            chip,
            printer,
            ws.budget_bytes
                .saturating_sub(session.context_bytes_at_start),
        );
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
        Ok(Notes::Text(text))
    }

    /// Takes the prompt claim unless this run already did: `Some` when
    /// another run holds it.
    fn prompt_claim(&self, prompt: &str, d: &mut Draft) -> Result<Option<Ending>, HookError> {
        if d.claimed {
            return Ok(None);
        }
        let end = claim(self.cfg, d, ClaimOf::Prompt(prompt))?;
        d.claimed = end.is_none();
        Ok(end)
    }

    /// The defaults in force: `chip_defaults`' entries that parse and
    /// `CYBER_CHIP` in this process's environment.
    fn defaults(&self) -> Defaults {
        Defaults {
            entries: chips::parse_entries(
                &self.cfg.remember.chip_defaults,
                self.dirs.user_home.as_deref(),
            ),
            env: chips::env_chip(std::env::var_os(chips::ENV_VAR)),
        }
    }

    /// The chip step of a prompt, by the design's table: nothing when the
    /// chips folder is missing, or when the first line isn't a chip line
    /// and no default is set (one `stat`, one environment read). While a
    /// default is set, a prompt with no chip line also reads the session's
    /// chip state and goes on only if there is none: a first prompt, which
    /// settles the state whatever it brings. Otherwise the prompt is
    /// claimed, then a chip, a refusal or a miss line is composed. The
    /// session's state is saved only once the run prints. For `plugin`
    /// (OpenCode's) there is no default, so no settling, and no claim: the
    /// plugin is the only copy, and a retry must still get its chip.
    fn chip_step(
        &self,
        prompt: &str,
        folder: &Path,
        agent: Option<Hooked>,
        plugin: bool,
        d: &mut Draft,
    ) -> Result<ChipStep, HookError> {
        let home = &self.cfg.home;
        if !chips::on(home) {
            return Ok(ChipStep::None);
        }
        let asked = chips::named_in(prompt);
        let defaults = if plugin {
            Defaults {
                entries: Vec::new(),
                env: None,
            }
        } else {
            self.defaults()
        };
        let settling = defaults.set() && d.run.id_source != IdSource::Generated;
        if asked.is_none() && (!settling || chips::State::load(home, &d.run.session).is_some()) {
            return Ok(ChipStep::None);
        }
        if !plugin {
            if let Some(end) = self.prompt_claim(prompt, d)? {
                return Ok(ChipStep::Stop(end));
            }
        }
        let before = chips::State::load(home, &d.run.session);
        let out = match (asked, before) {
            (
                Some(asked),
                Some(chips::State {
                    chip: Some(had), ..
                }),
            ) if had == asked => return Ok(ChipStep::None),
            (
                Some(asked),
                Some(chips::State {
                    chip: Some(had), ..
                }),
            ) => {
                let line = chips::refusal_line(&had, &asked);
                d.run.chip = Some(had);
                d.run.chip_via = Some(ChipVia::Refused);
                ChipOut {
                    text: line.clone(),
                    notice: Some(line),
                    cost: 0,
                }
            }
            // A chip line in a session with no chip yet: a first prompt,
            // or a settled session loading late.
            (Some(asked), before) => match chips::read(home, &asked) {
                Ok(chip) => {
                    // A held-out session that names a chip gets it (a
                    // crossover), and its state keeps what was withheld
                    // and its arm.
                    let (held_out, arm) = before
                        .as_ref()
                        .map_or((None, None), |b| (b.held_out.clone(), b.arm));
                    d.chip_state = Some(chips::State {
                        chip: Some(chip.name.clone()),
                        at: time::OffsetDateTime::now_utc(),
                        via: (settling || before.is_some()).then_some(chips::Via::Named),
                        from: None,
                        held_out,
                        arm,
                    });
                    self.chip_given(d, &chip, ChipVia::Named)
                }
                Err(miss) => {
                    // A first prompt's named miss settles the state; a
                    // settled one stays as it was.
                    if settling && before.is_none() {
                        d.chip_state = Some(settled(chips::Via::of_miss(miss), None));
                    }
                    self.chip_miss(d, &asked, miss)
                }
            },
            // No chip line, a first prompt, a default set: the default.
            (None, _) => {
                let profile = d.run.profile.clone().unwrap_or_default();
                let Some((name, from)) = chips::default_for(
                    &defaults.entries,
                    &profile,
                    folder,
                    defaults.env.as_deref(),
                ) else {
                    d.chip_state = Some(settled(chips::Via::None, None));
                    return Ok(ChipStep::None);
                };
                match chips::read(home, &name) {
                    Ok(chip) => self.default_given(d, agent, chip, from),
                    Err(miss) => {
                        d.chip_state = Some(settled(chips::Via::of_miss(miss), Some(from)));
                        self.chip_miss(d, &name, miss)
                    }
                }
            }
        };
        Ok(ChipStep::Chip(out))
    }

    /// A default chip that would arrive: given, or, when the holdout is on
    /// and the session is drawn into that arm, withheld for the note.
    fn default_given(
        &self,
        d: &mut Draft,
        agent: Option<Hooked>,
        chip: chips::Chip,
        from: chips::From,
    ) -> ChipOut {
        let arm = self
            .draws_an_arm(agent)
            .then(|| scorecard::arm(&d.run.session));
        let at = time::OffsetDateTime::now_utc();
        if arm == Some(Arm::Holdout) {
            d.chip_state = Some(chips::State {
                chip: None,
                at,
                via: Some(chips::Via::HeldOut),
                from: Some(from),
                held_out: Some(chip.name.clone()),
                arm,
            });
            return self.holdout_note(d, &chip.name, Arm::Holdout);
        }
        d.chip_state = Some(chips::State {
            chip: Some(chip.name.clone()),
            at,
            via: Some(chips::Via::Default),
            from: Some(from),
            held_out: None,
            arm,
        });
        let out = self.chip_given(d, &chip, ChipVia::Default);
        d.run.arm = arm.map(Into::into);
        out
    }

    /// Whether a default pick of this run gets an arm: the holdout is on
    /// and the agent is Claude Code or Codex. Gemini CLI shares Codex's
    /// path and isn't compared until its adapter is checked on real
    /// sessions. A Claude Code session started by a program (`claude -p`,
    /// the Agent SDK: an entrypoint starting `sdk-`) gets its default and
    /// no arm. The design's other conditions (a new session, a chip that
    /// would arrive, not a sub-agent or cyber's own run) hold where this
    /// is called.
    fn draws_an_arm(&self, agent: Option<Hooked>) -> bool {
        if !self.cfg.remember.scorecard_holdout {
            return false;
        }
        match agent {
            Some(Hooked::Codex) => true,
            Some(Hooked::Gemini) => false,
            None => !std::env::var_os(CLAUDE_ENTRYPOINT_ENV)
                .is_some_and(|v| v.to_string_lossy().starts_with("sdk-")),
        }
    }

    /// The holdout note, in a chip's place: for the model only, with no
    /// line for the person. The log names the withheld chip, `held-out`,
    /// and the arm. Its bytes don't come off a budget: the arm is the base
    /// and a note.
    fn holdout_note(&self, d: &mut Draft, withheld: &str, arm: Arm) -> ChipOut {
        d.run.chip = Some(withheld.to_owned());
        d.run.chip_via = Some(ChipVia::HeldOut);
        d.run.arm = Some(arm.into());
        ChipOut {
            text: scorecard::HOLDOUT_NOTE.to_owned(),
            notice: None,
            cost: 0,
        }
    }

    /// A chip delivered: its bytes, logged by name and `via`.
    fn chip_given(&self, d: &mut Draft, chip: &chips::Chip, via: ChipVia) -> ChipOut {
        d.run.chip = Some(chip.name.clone());
        d.run.chip_via = Some(via);
        let text = chip.delivered();
        ChipOut {
            cost: text.len(),
            text,
            notice: None,
        }
    }

    /// A chip that can't be delivered: its line for the model and the
    /// person. The log names the chip when it exists, never a typed name
    /// that isn't one.
    fn chip_miss(&self, d: &mut Draft, asked: &str, miss: Miss) -> ChipOut {
        let line = chips::miss_line(asked, miss, &chips::deliverable(&self.cfg.home));
        let (via, exists) = match miss {
            Miss::NoSuchChip => (ChipVia::NoSuchChip, false),
            Miss::OverCap { .. } => (ChipVia::OverCap, true),
            Miss::Unreadable(_) => (ChipVia::Unreadable, true),
        };
        d.run.chip = exists.then(|| chips::name(asked)).flatten();
        d.run.chip_via = Some(via);
        ChipOut {
            text: line.clone(),
            notice: Some(line),
            cost: 0,
        }
    }

    /// A start that restores the session's chip: one whose `source` is in
    /// `sources`, from a top-level session, with chips on and a chip the
    /// state names. The state is kept as it is, whatever the file now is.
    /// A default applies only at a session's real start (`startup` or
    /// `clear`), so a start with any other source (`resume`, `compact`, a
    /// fork, one this cyber doesn't know) that finds no state settles it as
    /// `resumed` while a default is set. `sources` is none for a plugin's
    /// start, which has no `source`: any start restores, since a plugin asks
    /// once per process and a new process means the session continues. The
    /// path's printer for the run, and the chip to add after its block.
    fn restore(
        &self,
        d: &mut Draft,
        printer: Printer,
        sources: Option<&[&str]>,
        event: &'static str,
    ) -> (Printer, Option<ChipOut>) {
        let home = &self.cfg.home;
        let source = d.run.source.as_deref();
        let wanted = sources.is_none_or(|sources| source.is_some_and(|s| sources.contains(&s)));
        let continued = source.is_some_and(|source| !matches!(source, "startup" | "clear"));
        if !(wanted || continued) || is_subagent(self.input) || !chips::on(home) {
            return (printer, None);
        }
        let Some(had) = chips::State::load(home, &d.run.session) else {
            // A session from before the default, or copied into a new id: it
            // gets no default at its next prompt.
            if continued && d.run.id_source != IdSource::Generated && self.defaults().set() {
                d.chip_state = Some(settled(chips::Via::Resumed, None));
            }
            return (printer, None);
        };
        // A start that restores nothing gives nothing.
        if !wanted {
            return (printer, None);
        }
        let chip = match (&had.chip, &had.held_out, had.arm) {
            (Some(name), ..) => {
                let chip = match chips::read(home, name) {
                    Ok(chip) => self.chip_given(d, &chip, ChipVia::Restored),
                    Err(miss) => self.chip_miss(d, name, miss),
                };
                // Every restore line of a session with an arm carries it.
                d.run.arm = had.arm.map(Into::into);
                chip
            }
            // Held out and no crossover: the note again, with the arm.
            (None, Some(withheld), Some(Arm::Holdout)) => {
                self.holdout_note(d, withheld, Arm::Holdout)
            }
            // A session settled with no chip has none to give back.
            _ => return (printer, None),
        };
        let printer = printer.with_chip(event);
        d.chip_out = Some(Printed {
            out: printer.render(&chip.text, chip.notice.as_deref()),
            bytes: chip.text.len(),
        });
        (printer, Some(chip))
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
        let guard = self.guarded(RowAgent::Cursor, roots.first().map(PathBuf::as_path));
        let place = locate_roots(self.cfg, self.dirs, roots)?;
        d.run.scope = Some(LoggedScope { kind: place.kind() });
        let text = if place.served() {
            let ws = load_workspace(self.cfg)?;
            required_block(self.cfg, &ws, &guard, d)?
        } else {
            machine_rules(self.cfg, &guard, d)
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
        // OpenCode's session gets back the chip its state names, after the
        // block; dsh has no chips.
        let (printer, chip) = if agent == RowAgent::OpenCode {
            self.restore(d, Printer::Plain, None, "SessionStart")
        } else {
            (Printer::Raw, None)
        };
        let folder = session_folder(self.input)?;
        let guard = self.guarded(agent, Some(&folder));
        // No start claim: these agents have only cyber's plugin, which asks
        // once per session start, and a retry within the claim's window (a
        // cancelled call, a quick restart) must still get its block
        // (coverage.md, amended 2026-12-08).
        let place = locate(self.cfg, self.dirs, folder, None)?;
        d.run.scope = Some(LoggedScope { kind: place.kind() });
        let text = if place.served() {
            let ws = load_workspace(self.cfg)?;
            required_block(self.cfg, &ws, &guard, d)?
        } else {
            machine_rules(self.cfg, &guard, d)
        };
        Ok(start_output(printer, d, &text, chip.as_ref()))
    }

    /// OpenCode's prompt: the chip step alone, for a first line `chip:
    /// <name>`. Nothing is printed or logged for any other prompt, with
    /// chips off, or in a sub-agent (the plugin skips those itself); no
    /// default, no holdout and no claim, since the plugin is the only copy.
    /// It prints `{"chip": <the chip's bytes or null>, "notice": <a miss or
    /// refusal line or null>}`. A session that already has the chip named
    /// gets nothing, and its state is as it was.
    fn opencode_prompt(&self, d: &mut Draft) -> Result<Ending, HookError> {
        let prompt = text(self.input, "prompt").unwrap_or_default();
        if is_subagent(self.input)
            || chips::named_in(prompt).is_none()
            || !chips::on(&self.cfg.home)
        {
            d.unlogged = true;
            return Ok(Ending::Empty);
        }
        if self.excluded(RowAgent::OpenCode, None) {
            return Ok(Ending::Skipped(Why::Excluded));
        }
        let folder = session_folder(self.input)?;
        let chip = match self.chip_step(prompt, &folder, None, true, d)? {
            ChipStep::Chip(chip) => chip,
            ChipStep::None => return Ok(Ending::Empty),
            ChipStep::Stop(end) => return Ok(end),
        };
        let out = format!(
            "{}\n",
            serde_json::json!({
                "chip": chip.notice.is_none().then_some(&chip.text),
                "notice": chip.notice,
            })
        );
        d.run.bytes = chip.text.len();
        Ok(Ending::Printed(out))
    }
}

/// The chips a session may start with: what `chip_defaults` and
/// `CYBER_CHIP` give.
struct Defaults {
    entries: Vec<chips::Entry>,
    env: Option<String>,
}

impl Defaults {
    /// Whether any default is set: the first prompt of a session then
    /// settles its chip state.
    fn set(&self) -> bool {
        self.env.is_some() || !self.entries.is_empty()
    }
}

/// A state that only settles the session: no chip was delivered, and `via`
/// says why.
fn settled(via: chips::Via, from: Option<chips::From>) -> chips::State {
    chips::State {
        chip: None,
        at: time::OffsetDateTime::now_utc(),
        via: Some(via),
        from,
        held_out: None,
        arm: None,
    }
}

/// What the chip step of a prompt decided.
enum ChipStep {
    /// No chip line, chips off, or the session already has that chip.
    None,
    /// Another copy of the hook holds the prompt's claim.
    Stop(Ending),
    Chip(ChipOut),
}

/// What today's prompt steps came to.
enum Notes {
    None,
    Text(String),
    Stop(Ending),
}

/// A start's output: `block`, then a restored `chip` if there is one, by
/// `printer`.
fn start_output(printer: Printer, d: &mut Draft, block: &str, chip: Option<&ChipOut>) -> Ending {
    match chip {
        None => printer.print(d, block),
        Some(chip) => printer.print_notice(d, &chip.after(block), chip.notice.as_deref()),
    }
}

/// The workspace's required parts with its rules, read-only: what the
/// plugins and Cursor give a served session.
fn required_block(
    cfg: &Config,
    ws: &Workspace,
    guard: &Guarded,
    d: &mut Draft,
) -> Result<String, HookError> {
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
    let (rules, held) = add_rules(cfg, &view, ws, &mut compiled, ws.budget_bytes, guard);
    d.run.rules = ids(&rules);
    d.run.held = ids(&held);
    Ok(compiled.text())
}

/// The last assistant message of the Codex or Gemini CLI transcript at
/// `path`, redacted, as ingest would derive the handoff; `None` when the
/// file cannot be read or has none.
fn last_assistant_text(agent: Hooked, path: &Path) -> Option<String> {
    use cyber_core::adapters::{codex::Codex, gemini::Gemini, Adapter, Role};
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
    Some(cyber_core::redact::redact(&turn.text).as_str().to_owned())
}

// ---------------------------------------------------------------------------
// Rules and topics

fn ids(rules: &[ulid::Ulid]) -> Vec<String> {
    rules.iter().map(ToString::to_string).collect()
}

/// Adds the kept rules the guard does not hold to a workspace start block;
/// the ids it carries and the ids it left out.
fn add_rules(
    cfg: &Config,
    view: &lessons::RulesView,
    ws: &Workspace,
    compiled: &mut Compiled,
    budget: usize,
    guard: &Guarded,
) -> (Vec<ulid::Ulid>, Vec<ulid::Ulid>) {
    let mut rules = view.rules(Some(ws));
    let held = guard.held(&cfg.home, &rules);
    rules.retain(|r| !held.contains(&r.id));
    let given = compiled.add_rules(&rules, true, cfg.remember.rules_budget(), budget);
    (given, held.into_iter().collect())
}

/// Adds the ask about pending rules to a top-level session's start block,
/// when there are rules to ask about and it fits.
fn add_ask(cfg: &Config, view: &lessons::RulesView, compiled: &mut Compiled, budget: usize) {
    let now = time::OffsetDateTime::now_utc();
    if let Some((text, ids)) = view.ask(&cfg.home, now) {
        if compiled.add_ask(&text, budget) {
            lessons::mark_asked(&cfg.home, &ids, now);
        }
    }
}

/// The machine rules the guard does not hold, as a block, empty when there
/// are none; the run logs the ids it carries and the ids it left out.
fn machine_rules(cfg: &Config, guard: &Guarded, d: &mut Draft) -> String {
    let rules: Vec<lessons::Rule> = lessons::rules_view(&cfg.home, true)
        .rules(None)
        .into_iter()
        .filter(|r| r.machine)
        .collect();
    let held = guard.held(&cfg.home, &rules);
    let refs: Vec<&lessons::Rule> = rules.iter().filter(|r| !held.contains(&r.id)).collect();
    let (text, given) = context::rules_text(&refs, cfg.remember.rules_budget());
    d.run.rules = ids(&given);
    d.run.held = ids(&held.into_iter().collect::<Vec<_>>());
    if text.is_empty() {
        return text;
    }
    text + "\n"
}

struct Guarded {
    installed: Option<(PathBuf, GuardAgent)>,
    folder: Option<PathBuf>,
}

impl Guarded {
    fn as_guard(&self) -> topic::Guard<'_> {
        topic::Guard {
            installed: self.installed.as_ref().map(|(p, a)| (p.as_path(), *a)),
            folder: self.folder.as_deref(),
        }
    }

    fn held(&self, home: &Path, rules: &[lessons::Rule]) -> BTreeSet<ulid::Ulid> {
        self.as_guard().held(home, rules)
    }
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
            claimed: false,
            chip_out: None,
            chip_state: None,
            unlogged: false,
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

    fn chip_out(cost: usize) -> ChipOut {
        ChipOut {
            text: "x".repeat(cost),
            notice: None,
            cost,
        }
    }

    #[test]
    fn a_chip_takes_its_bytes_off_a_budget_and_claude_codes_limit_caps_it_first() {
        // No chip, or only a miss line: the budget as it was.
        assert_eq!(ChipOut::room(None, Printer::Raw, 25_600), 25_600);
        assert_eq!(
            ChipOut::room(Some(&chip_out(0)), Printer::Raw, 25_600),
            25_600
        );
        // Codex has no limit: the chip's bytes and the blank line after.
        let chip = chip_out(9_020);
        assert_eq!(
            ChipOut::room(Some(&chip), Printer::Codex("UserPromptSubmit"), 25_600),
            25_600 - 9_022
        );
        // Claude Code takes at most 10 000 characters of one string.
        for printer in [Printer::Raw, Printer::ClaudeJson("SessionStart")] {
            assert_eq!(ChipOut::room(Some(&chip), printer, 25_600), 10_000 - 9_022);
            // A budget under the limit is the one that counts.
            assert_eq!(ChipOut::room(Some(&chip_out(100)), printer, 500), 398);
            // Never below nothing.
            assert_eq!(ChipOut::room(Some(&chip_out(9_020)), printer, 500), 0);
        }
    }

    #[test]
    fn the_chip_joins_a_block_with_a_blank_line_whichever_comes_first() {
        let chip = ChipOut {
            text: "cyber chip: a\n\nbody\n".into(),
            notice: None,
            cost: 0,
        };
        assert_eq!(chip.before("notes\n"), "cyber chip: a\n\nbody\n\nnotes\n");
        assert_eq!(chip.after("block\n"), "block\n\ncyber chip: a\n\nbody\n");
        // No newline at the end of the chip's text: still a blank line.
        let bare = ChipOut {
            text: "cyber: no chip named b.".into(),
            ..chip
        };
        assert_eq!(bare.before("notes\n"), "cyber: no chip named b.\n\nnotes\n");
        assert_eq!(bare.after("block"), "block\n\ncyber: no chip named b.");
        // Nothing to join: the chip alone, exactly as it is.
        assert_eq!(bare.before(" \n"), bare.text);
        assert_eq!(bare.after(""), bare.text);
    }

    #[test]
    fn claude_json_carries_a_miss_line_as_the_system_message_and_codex_never_does() {
        let v: Value =
            serde_json::from_str(&claude_context("UserPromptSubmit", "line", Some("line")))
                .unwrap();
        assert_eq!(v["hookSpecificOutput"]["hookEventName"], "UserPromptSubmit");
        assert_eq!(v["hookSpecificOutput"]["additionalContext"], "line");
        assert_eq!(v["systemMessage"], "line");
        let v: Value = serde_json::from_str(&claude_context("SessionStart", "chip", None)).unwrap();
        assert!(v.get("systemMessage").is_none());
        let codex = Printer::Codex("UserPromptSubmit").render("line", Some("line"));
        assert!(!codex.contains("systemMessage"));
        // Raw text is raw until a chip is added.
        assert_eq!(Printer::Raw.render("text", None), "text");
        assert!(matches!(
            Printer::Raw.with_chip("SessionStart"),
            Printer::ClaudeJson("SessionStart")
        ));
        assert!(matches!(
            Printer::Codex("SessionStart").with_chip("SessionStart"),
            Printer::Codex("SessionStart")
        ));
    }

    #[test]
    fn a_failed_step_after_a_chip_prints_the_chip_alone_with_the_steps_reason() {
        for (err, why) in [
            (HookError::Timeout, Why::Timeout),
            (HookError::Config, Why::Config),
            (HookError::Budget, Why::Budget),
        ] {
            let mut d = draft();
            d.run.rules = vec!["r".into()];
            d.run.notes = vec!["n.md".into()];
            let chip = Printed {
                out: "chip".into(),
                bytes: 4,
            };
            let result = keep_chip(Ok(Err(err)), Some(chip), &mut d.run);
            assert!(d.run.rules.is_empty() && d.run.notes.is_empty());
            assert_eq!(d.run.bytes, 4);
            let (outcome, got, out) = ending(result);
            assert_eq!(
                (outcome, got, out.as_deref()),
                (Outcome::Delivered, Some(why), Some("chip"))
            );
        }
        // No chip composed, or a panic: as before.
        let mut d = draft();
        let result = keep_chip(Ok(Err(HookError::Io)), None, &mut d.run);
        assert_eq!(ending(result).2, None);
        let panicked = panic::catch_unwind(|| -> Result<Ending, HookError> { panic!("boom") });
        let chip = Printed {
            out: "chip".into(),
            bytes: 4,
        };
        let result = keep_chip(panicked, Some(chip), &mut d.run);
        assert_eq!(ending(result), (Outcome::Error, Some(Why::Panic), None));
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
