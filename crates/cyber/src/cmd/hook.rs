use std::collections::BTreeSet;
use std::io::{self, Read, Write};
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant, SystemTime};

use cyber_core::changes;
use cyber_core::chips::{self, Miss};
use cyber_core::config::{self, Config, Workspace};
use cyber_core::context::topic::{self, Topic};
use cyber_core::context::{self, Compiled, PartSelection};
use cyber_core::error::Error as CoreError;
use cyber_core::fleet::managed::{self, Course, Gate};
use cyber_core::hook_log::{
    self, ChipVia, Claim, ClaimOf, Delivery, Event, HookRun, IdSource, LoggedLoadoutVia,
    LoggedScope, Outcome, ScopeKind, Why,
};
use cyber_core::hooks::{self, AgentDirs, GuardAgent, RowAgent};
use cyber_core::records::Tool;
use cyber_core::scope::{self, Resolved, Where};
use cyber_core::scorecard::{self, Arm};
use cyber_core::session_meta;
use cyber_core::{adapters, guard, lessons, sessions};
use serde_json::Value;

use super::hooks::AgentArg;

#[derive(clap::Args)]
pub struct Args {
    #[arg(
        help = "As a managed hook on a shared machine: act only for a user in the node map, with that user's home, and print nothing for anyone else"
    )]
    #[arg(long, global = true)]
    managed: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(clap::Subcommand)]
pub enum Command {
    #[command(about = "SessionStart: start the session and print the required context")]
    SessionStart {
        #[arg(
            help = "As the Claude Code plugin's hook: print the required context read-only, and nothing at all when a hook in the session's profile or folder already prints it"
        )]
        #[arg(long, conflicts_with_all = ["agent", "managed"])]
        plugin: bool,
        #[arg(
            help = "Print only the kept rules (the Claude Code user hook): nothing when the full hook or cyber's plugin gives the session its block"
        )]
        #[arg(long, conflicts_with = "plugin")]
        rules_only: bool,
        #[arg(
            help = "The agent running the hook: claude-code, codex, cursor, gemini, opencode or dsh"
        )]
        #[arg(long, value_enum, default_value_t)]
        agent: AgentArg,
    },
    #[command(
        about = "UserPromptSubmit: on the first prompt, record it as the task and print the relevant notes and the linter counts"
    )]
    Prompt {
        #[arg(
            help = "The agent running the hook: claude-code, codex, gemini or opencode (a chip line only)"
        )]
        #[arg(long, value_enum, default_value_t)]
        agent: AgentArg,
    },
    #[command(
        about = "SessionEnd: end the session (for Codex, with the last assistant message as a derived handoff)"
    )]
    SessionEnd {
        #[arg(help = "The agent running the hook: claude-code, codex or gemini")]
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

const INPUT_LIMIT: u64 = 1 << 20;

const CLAUDE_CONTEXT_LIMIT: usize = 10_000;

const CLAUDE_ENTRYPOINT_ENV: &str = "CLAUDE_CODE_ENTRYPOINT";

const DEADLINE: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HookError {
    Input,
    Config,
    Home,
    Budget,
    Timeout,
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
    fn from(err: CoreError) -> Self {
        match err {
            CoreError::OverBudget { .. } => HookError::Budget,
            CoreError::InvalidSessionId(_) => HookError::Input,
            CoreError::Toml(_) | CoreError::Refused(_) => HookError::Config,
            _ => HookError::Io,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Ending {
    Printed(String),
    Empty,
    Skipped(Why),
    EngineTooOld,
    Partial { out: String, bytes: usize, why: Why },
}

struct Printed {
    out: String,
    bytes: usize,
}

struct Draft {
    home: Option<PathBuf>,
    create_logs: bool,
    sweep: bool,
    claimed: bool,
    held: usize,
    chip_out: Option<Printed>,
    chip_state: Option<chips::State>,
    unlogged: bool,
    run: HookRun,
}

pub fn run(args: Args) -> ExitCode {
    let Args { command, managed } = args;
    if std::env::var_os(cyber_core::model::RUNNER_ENV).is_some_and(|v| !v.is_empty()) {
        return ExitCode::SUCCESS;
    }
    match managed::production().course(Gate::Hook, managed) {
        Course::Silent | Course::Refuse(_) => return ExitCode::SUCCESS,
        Course::Run(Some(mapped)) => mapped.apply_env(),
        Course::Run(None) => {}
    }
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
        held: 0,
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
    if draft.run.event == Event::Start {
        draft.run.via = Some(if managed {
            Delivery::Managed
        } else {
            Delivery::User
        });
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| serve(&command, &mut draft)));
    finish(result, draft, begun);
    ExitCode::SUCCESS
}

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
    if command.is_start() {
        name_loadout(&mut d.run, d.home.as_deref(), agent == AgentArg::ClaudeCode);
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

fn name_loadout(run: &mut HookRun, home: Option<&Path>, claude_code: bool) {
    if launched_loadout(run) || !claude_code {
        return;
    }
    let (Some(home), Some(profile)) = (home, run.profile.as_deref()) else {
        return;
    };
    if let Some(applied) = cyber_core::skills::applied_loadout(home, profile) {
        run.loadout = Some(applied.loadout);
        run.loadout_hash = Some(applied.hash);
        run.loadout_via = Some(LoggedLoadoutVia::Apply);
    }
}

#[cfg(unix)]
fn launched_loadout(run: &mut HookRun) -> bool {
    use cyber_core::loadouts;
    if std::env::var_os(loadouts::LAUNCHED_VAR).is_none() {
        return false;
    }
    let parent = std::os::unix::process::parent_id();
    let found = loadouts::launched_from_env(
        |key| std::env::var(key).ok(),
        Some(parent),
        || loadouts::parent_of(parent),
    );
    match found {
        Some(found) => {
            run.loadout = Some(found.loadout);
            run.loadout_hash = Some(found.hash);
            run.loadout_via = Some(found.via);
            true
        }
        None => false,
    }
}

#[cfg(not(unix))]
fn launched_loadout(_: &mut HookRun) -> bool {
    false
}

fn cyber_home(dirs: &AgentDirs) -> Option<PathBuf> {
    cyber_core::names::home_choice_from_env(dirs.user_home.as_deref()).map(|c| c.path)
}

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

fn generated() -> String {
    ulid::Ulid::generate().to_string().to_lowercase()
}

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

fn claude_profile(input: &Value, dirs: &AgentDirs) -> Option<PathBuf> {
    text(input, "transcript_path")
        .and_then(|t| hooks::claude_profile_dir(Path::new(t)))
        .or_else(|| hooks::default_claude_profile(dirs))
}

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

struct Place {
    resolved: Resolved,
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

    fn reach(&self, cfg: &Config, ws: Option<&Workspace>) -> lessons::SessionScope {
        let repository = match &self.resolved.at {
            Where::Repository(key) => Some(key.key()),
            _ => None,
        };
        lessons::SessionScope::new(cfg, ws, repository)
    }

    fn repo(&self) -> Option<String> {
        let root = self.resolved.main_root.as_deref()?;
        if self.resolved.workspace.as_deref() == Some(root) {
            return None;
        }
        root.file_name().map(|n| n.to_string_lossy().into_owned())
    }
}

struct Walk {
    profile_settings: Option<PathBuf>,
    plugin_too: bool,
}

impl Walk {
    fn hooked(&self, resolved: &Resolved, home: Option<&Path>) -> bool {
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
        project_settings(resolved, home)
            .iter()
            .any(|f| reads(f, false))
    }
}

fn project_settings(resolved: &Resolved, home: Option<&Path>) -> Vec<PathBuf> {
    let Some(folder) = resolved.folder.as_deref() else {
        return Vec::new();
    };
    let mut top = resolved
        .checkout
        .as_deref()
        .filter(|c| folder.starts_with(c))
        .unwrap_or(folder);
    if let Some(ws) = resolved.workspace.as_deref() {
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

fn locate(
    cfg: &Config,
    dirs: &AgentDirs,
    folder: PathBuf,
    walk: Option<Walk>,
) -> Result<Place, HookError> {
    locate_with(cfg, dirs, walk, move |entries, home| {
        scope::resolve(entries, &folder, home)
    })
}

fn locate_roots(cfg: &Config, dirs: &AgentDirs, roots: Vec<PathBuf>) -> Result<Place, HookError> {
    locate_with(cfg, dirs, None, move |entries, home| {
        scope::resolve_roots(entries, &roots, home)
    })
}

fn locate_with(
    cfg: &Config,
    dirs: &AgentDirs,
    walk: Option<Walk>,
    resolve: impl FnOnce(&[config::Entry], Option<&Path>) -> Resolved + Send + 'static,
) -> Result<Place, HookError> {
    let entries = cfg.workspaces.clone();
    let home = dirs.user_home.clone();
    deadline(DEADLINE, move || {
        let resolved = resolve(&entries, home.as_deref());
        let hooked = walk.is_some_and(|w| w.hooked(&resolved, home.as_deref()));
        Place { resolved, hooked }
    })
}

fn deadline<T: Send + 'static>(
    limit: Duration,
    f: impl FnOnce() -> T + Send + 'static,
) -> Result<T, HookError> {
    scope::within(f, limit).map_err(|_| HookError::Timeout)
}

fn load_workspace(cfg: &Config, place: &Place) -> Result<Workspace, HookError> {
    let serving = place
        .resolved
        .workspace
        .as_deref()
        .ok_or(HookError::Config)?;
    let entry = cfg
        .workspaces
        .iter()
        .find(|e| e.path == serving)
        .ok_or(HookError::Config)?;
    Workspace::load_entry(cfg, entry).map_err(|_| HookError::Config)
}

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

fn is_subagent(input: &Value) -> bool {
    input.get("agent_id").is_some_and(|v| !v.is_null())
}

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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hooked {
    Codex,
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

#[derive(Clone, Copy)]
enum Printer {
    Raw,
    Plain,
    Codex(&'static str),
    ClaudeJson(&'static str),
}

impl Printer {
    fn with_chip(self, event: &'static str) -> Printer {
        match self {
            Printer::Raw => Printer::ClaudeJson(event),
            other => other,
        }
    }

    fn limit(self) -> Option<usize> {
        match self {
            Printer::Raw | Printer::ClaudeJson(_) => Some(CLAUDE_CONTEXT_LIMIT),
            Printer::Codex(_) | Printer::Plain => None,
        }
    }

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

fn claude_context(event: &str, text: &str, notice: Option<&str>) -> String {
    let mut output = serde_json::json!({
        "hookSpecificOutput": {"hookEventName": event, "additionalContext": text}
    });
    if let Some(notice) = notice {
        output["systemMessage"] = Value::from(notice);
    }
    format!("{output}\n")
}

struct ChipOut {
    text: String,
    notice: Option<String>,
    cost: usize,
}

impl ChipOut {
    fn room(chip: Option<&ChipOut>, printer: Printer, budget: usize) -> usize {
        match chip {
            Some(c) if c.cost > 0 => printer
                .limit()
                .map_or(budget, |l| budget.min(l))
                .saturating_sub(c.cost + 2),
            _ => budget,
        }
    }

    fn before(&self, notes: &str) -> String {
        if notes.trim().is_empty() {
            return self.text.clone();
        }
        format!("{}{}{notes}", self.text, gap(&self.text))
    }

    fn after(&self, block: &str) -> String {
        if block.trim().is_empty() {
            return self.text.clone();
        }
        format!("{block}{}{}", gap(block), self.text)
    }
}

fn gap(text: &str) -> &'static str {
    if text.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    }
}

fn codex_context(event: &str, text: &str) -> String {
    let output = serde_json::json!({
        "hookSpecificOutput": {"hookEventName": event, "additionalContext": text}
    });
    format!("{output}\n")
}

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
        let managed_agent = match agent {
            RowAgent::ClaudeCode => Some(GuardAgent::ClaudeCode),
            RowAgent::Codex => Some(GuardAgent::Codex),
            _ => None,
        };
        let managed = managed_agent.and_then(|a| {
            let paths = managed::Paths::system();
            matches!(hooks::guard_installed_managed(&paths, a), Ok(Some(_)))
                .then(|| hooks::managed_guard_file(&paths, a))
                .flatten()
                .map(|file| (file, a))
        });
        Guarded {
            installed: installed.into_iter().chain(managed).collect(),
            folder: folder.map(Path::to_path_buf),
        }
    }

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
                    let text = session_rules(self.cfg, &guard, &place, d);
                    return Ok(start_output(printer, d, &text, chip.as_ref()));
                }
                self.start_record(
                    Tool::ClaudeCode,
                    false,
                    printer,
                    chip.as_ref(),
                    &guard,
                    &place,
                    d,
                )
            }
            Command::Prompt { .. } => self.prompt(None, folder, Printer::Raw, d),
            Command::SessionEnd { .. } => self.end(None, folder, d),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn start_record(
        &self,
        tool: Tool,
        ask: bool,
        printer: Printer,
        chip: Option<&ChipOut>,
        guard: &Guarded,
        place: &Place,
        d: &mut Draft,
    ) -> Result<Ending, HookError> {
        let ws = load_workspace(self.cfg, place)?;
        let generated = d.run.id_source == IdSource::Generated;
        let pending = if generated {
            None
        } else {
            Some(sessions::begin(&ws, tool, &d.run.session, None)?)
        };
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
        let remember = tells_remember(tool);
        let reach = place.reach(self.cfg, Some(&ws));
        let (rules, held) = add_rules(
            self.cfg,
            &view,
            &reach,
            &ws,
            &mut compiled,
            room,
            guard,
            remember,
        );
        if remember {
            compiled.add_remember(room);
        }
        if ask {
            add_ask(self.cfg, &view, &reach, &mut compiled, room);
        }
        let text = compiled.text();
        if let Some(pending) = pending {
            pending.finish(compiled.bytes + chip.map_or(0, |c| c.cost), &text)?;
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
            let text = session_rules(self.cfg, guard, &place, d);
            return Ok(deliver(d, &text, raw));
        }
        let ws = load_workspace(self.cfg, &place)?;
        let text = required_block(self.cfg, &ws, &place, guard, true, d)?;
        Ok(deliver(d, &text, raw))
    }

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
            let ws = load_workspace(self.cfg, &place)?;
            let reach = place.reach(self.cfg, Some(&ws));
            let rules = lessons::rules_view(&self.cfg.home, true).rules(Some(&ws), &reach);
            let held = guard.held(&self.cfg.home, &rules);
            let refs: Vec<&lessons::Rule> =
                rules.iter().filter(|r| !held.contains(&r.id)).collect();
            let fleet = context::fleet_lessons(&self.cfg.home);
            let (t, given) =
                context::rules_text_with(&refs, &fleet, self.cfg.remember.rules_budget());
            d.run.rules = ids(&given);
            d.run.held = ids(&held.into_iter().collect::<Vec<_>>());
            if t.is_empty() {
                t
            } else {
                t + "\n"
            }
        } else {
            session_rules(self.cfg, guard, &place, d)
        };
        Ok(deliver(d, &text, raw))
    }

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
                let (printer, chip) = self.restore(d, printer, Some(&["resume"]), "SessionStart");
                let place = locate(self.cfg, self.dirs, folder, None)?;
                d.run.scope = Some(LoggedScope { kind: place.kind() });
                if place.served() {
                    return self.start_record(
                        agent.tool(),
                        false,
                        printer,
                        chip.as_ref(),
                        &guard,
                        &place,
                        d,
                    );
                }
                if !top {
                    return Ok(Ending::Empty);
                }
                let text = session_rules(self.cfg, &guard, &place, d);
                Ok(start_output(printer, d, &text, chip.as_ref()))
            }
            Command::Prompt { .. } => {
                self.prompt(Some(agent), folder, Printer::Codex(agent.prompt_event()), d)
            }
            Command::SessionEnd { .. } => self.end(Some(agent), folder, d),
        }
    }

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
        let automated = self.automated(agent, &folder);
        if !automated && agent != Some(Hooked::Gemini) && d.run.id_source != IdSource::Generated {
            let _ = cyber_core::prompts::record(
                &self.cfg.home,
                &d.run.session,
                prompt,
                time::OffsetDateTime::now_utc(),
            );
        }
        let summary = match self.daily_summary(automated, prompt, &folder, printer, d)? {
            Daily::Stop(end) => return Ok(end),
            Daily::None => None,
            Daily::Text(text) => Some(text),
        };
        d.held = summary.as_ref().map_or(0, |s| s.len() + 2);
        let chip = match self.chip_step(prompt, &folder, agent, false, d)? {
            ChipStep::Stop(end) => return Ok(end),
            ChipStep::None => None,
            ChipStep::Chip(chip) => Some(chip),
        };
        let Some(chip) = chip else {
            let notes = self.prompt_notes(agent, folder, prompt, printer, None, d)?;
            return Ok(match (notes, summary) {
                (Notes::Stop(end), _) => end,
                (Notes::Text(text), Some(summary)) => {
                    printer.print(d, &format!("{summary}{}{text}", gap(&summary)))
                }
                (Notes::Text(text), None) => printer.print(d, &text),
                (Notes::None, Some(summary)) => printer.print(d, &summary),
                (Notes::None, None) => Ending::Empty,
            });
        };
        let printer = printer.with_chip("UserPromptSubmit");
        d.chip_out = Some(Printed {
            out: printer.render(&chip.text, chip.notice.as_deref()),
            bytes: chip.text.len(),
        });
        let notes = self.prompt_notes(agent, folder, prompt, printer, Some(&chip), d)?;
        let after = match (notes, summary) {
            (Notes::Text(notes), Some(summary)) => {
                format!("{summary}{}{notes}", gap(&summary))
            }
            (Notes::Text(notes), None) => notes,
            (Notes::Stop(_) | Notes::None, Some(summary)) => summary,
            (Notes::Stop(_) | Notes::None, None) => String::new(),
        };
        let text = chip.before(&after);
        Ok(printer.print_notice(d, &text, chip.notice.as_deref()))
    }

    fn automated(&self, agent: Option<Hooked>, folder: &Path) -> bool {
        let (tool, entrypoint) = match agent {
            None => (
                "claude-code",
                std::env::var(CLAUDE_ENTRYPOINT_ENV)
                    .ok()
                    .filter(|v| !v.is_empty()),
            ),
            Some(Hooked::Codex) => ("codex", None),
            Some(Hooked::Gemini) => ("gemini", None),
        };
        let transcript = text(self.input, "transcript_path").map(PathBuf::from);
        session_meta::automated_at_hook(
            tool,
            entrypoint.as_deref(),
            transcript.as_deref(),
            Some(folder),
        )
    }

    fn daily_summary(
        &self,
        automated: bool,
        prompt: &str,
        folder: &Path,
        printer: Printer,
        d: &mut Draft,
    ) -> Result<Daily, HookError> {
        let home = &self.cfg.home;
        let now = time::OffsetDateTime::now_utc();
        let day = summary_day(now);
        if hook_log::claimed_once(home, &day) || automated {
            return Ok(Daily::None);
        }
        let view = lessons::rules_view(home, true);
        let health = changes::read_health(home);
        let last = changes::last_summary(home);
        let reach = if view.has_waiting() {
            self.reach_of(folder)
        } else {
            lessons::SessionScope::person()
        };
        let Some(summary) = changes::summary(home, &view, &reach, health.as_ref(), last, now)
        else {
            return Ok(Daily::None);
        };
        if let Some(end) = self.prompt_claim(prompt, d)? {
            return Ok(Daily::Stop(end));
        }
        match hook_log::claim_once(home, &day, SystemTime::now()) {
            Ok(Claim::New) => {}
            Ok(Claim::Taken) | Err(_) => return Ok(Daily::None),
        }
        let _ = changes::summarised(home, now);
        let budget = Workspace::load(self.cfg)
            .map_or(cyber_core::DEFAULT_CONTEXT_BUDGET, |ws| ws.budget_bytes);
        let budget = printer.limit().map_or(budget, |l| budget.min(l));
        let mut compiled = Compiled::default();
        if !compiled.add_ask(&summary.text, budget) {
            return Ok(Daily::None);
        }
        if !summary.asked.is_empty() {
            lessons::mark_asked(home, &summary.asked, now);
        }
        Ok(Daily::Text(compiled.text()))
    }

    fn reach_of(&self, folder: &Path) -> lessons::SessionScope {
        let Ok(place) = locate(self.cfg, self.dirs, folder.to_path_buf(), None) else {
            return lessons::SessionScope::person();
        };
        let ws = place
            .served()
            .then(|| load_workspace(self.cfg, &place).ok())
            .flatten();
        place.reach(self.cfg, ws.as_ref())
    }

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
        let ws = load_workspace(self.cfg, &place)?;
        let id = d.run.session.clone();
        let Some(session) = sessions::get(&ws, &id)? else {
            return Ok(Notes::None);
        };
        if agent.is_some() && session.derived {
            return Ok(Notes::None);
        }
        if session.task_seen {
            let budget = ChipOut::room(chip, printer, ws.budget_bytes).saturating_sub(d.held);
            let reach = place.reach(self.cfg, Some(&ws));
            let Some(t) = topic::next(
                self.cfg,
                &ws,
                &reach,
                &id,
                prompt,
                budget,
                &guard.as_guard(),
            )?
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
        let budget = ChipOut::room(
            chip,
            printer,
            ws.budget_bytes
                .saturating_sub(session.context_bytes_at_start),
        )
        .saturating_sub(d.held);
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

    fn prompt_claim(&self, prompt: &str, d: &mut Draft) -> Result<Option<Ending>, HookError> {
        if d.claimed {
            return Ok(None);
        }
        let end = claim(self.cfg, d, ClaimOf::Prompt(prompt))?;
        d.claimed = end.is_none();
        Ok(end)
    }

    fn defaults(&self) -> Defaults {
        Defaults {
            entries: chips::parse_entries(
                &self.cfg.remember.chip_defaults,
                self.dirs.user_home.as_deref(),
            ),
            env: chips::env_chip(std::env::var_os(chips::ENV_VAR)),
        }
    }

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
            (Some(asked), before) => match chips::read(home, &asked) {
                Ok(chip) => {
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
                    if settling && before.is_none() {
                        d.chip_state = Some(settled(chips::Via::of_miss(miss), None));
                    }
                    self.chip_miss(d, &asked, miss)
                }
            },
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
            if continued && d.run.id_source != IdSource::Generated && self.defaults().set() {
                d.chip_state = Some(settled(chips::Via::Resumed, None));
            }
            return (printer, None);
        };
        if !wanted {
            return (printer, None);
        }
        let chip = match (&had.chip, &had.held_out, had.arm) {
            (Some(name), ..) => {
                let chip = match chips::read(home, name) {
                    Ok(chip) => self.chip_given(d, &chip, ChipVia::Restored),
                    Err(miss) => self.chip_miss(d, name, miss),
                };
                d.run.arm = had.arm.map(Into::into);
                chip
            }
            (None, Some(withheld), Some(Arm::Holdout)) => {
                self.holdout_note(d, withheld, Arm::Holdout)
            }
            _ => return (printer, None),
        };
        let printer = printer.with_chip(event);
        d.chip_out = Some(Printed {
            out: printer.render(&chip.text, chip.notice.as_deref()),
            bytes: chip.text.len(),
        });
        (printer, Some(chip))
    }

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
        let ws = load_workspace(self.cfg, &place)?;
        let id = d.run.session.clone();
        let Some(session) = sessions::get(&ws, &id)? else {
            return Ok(Ending::Empty);
        };
        if let Some(end) = claim(self.cfg, d, ClaimOf::End)? {
            return Ok(end);
        }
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
            let ws = load_workspace(self.cfg, &place)?;
            required_block(self.cfg, &ws, &place, &guard, false, d)?
        } else {
            session_rules(self.cfg, &guard, &place, d)
        };
        Ok(deliver(d, &text, |t| {
            format!("{}\n", serde_json::json!({ "additional_context": t }))
        }))
    }

    fn plugin_start(&self, agent: RowAgent, d: &mut Draft) -> Result<Ending, HookError> {
        if self.excluded(agent, None) {
            return Ok(Ending::Skipped(Why::Excluded));
        }
        let (printer, chip) = if agent == RowAgent::OpenCode {
            self.restore(d, Printer::Plain, None, "SessionStart")
        } else {
            (Printer::Raw, None)
        };
        let folder = session_folder(self.input)?;
        let guard = self.guarded(agent, Some(&folder));
        let place = locate(self.cfg, self.dirs, folder, None)?;
        d.run.scope = Some(LoggedScope { kind: place.kind() });
        let text = if place.served() {
            let ws = load_workspace(self.cfg, &place)?;
            required_block(self.cfg, &ws, &place, &guard, false, d)?
        } else {
            session_rules(self.cfg, &guard, &place, d)
        };
        Ok(start_output(printer, d, &text, chip.as_ref()))
    }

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

struct Defaults {
    entries: Vec<chips::Entry>,
    env: Option<String>,
}

impl Defaults {
    fn set(&self) -> bool {
        self.env.is_some() || !self.entries.is_empty()
    }
}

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

enum ChipStep {
    None,
    Stop(Ending),
    Chip(ChipOut),
}

enum Daily {
    None,
    Text(String),
    Stop(Ending),
}

fn summary_day(now: time::OffsetDateTime) -> String {
    let local = now.to_offset(cyber_core::usage::local_offset_at(now));
    format!(
        "summary-{:04}-{:02}-{:02}",
        local.year(),
        u8::from(local.month()),
        local.day()
    )
}

enum Notes {
    None,
    Text(String),
    Stop(Ending),
}

fn start_output(printer: Printer, d: &mut Draft, block: &str, chip: Option<&ChipOut>) -> Ending {
    match chip {
        None => printer.print(d, block),
        Some(chip) => printer.print_notice(d, &chip.after(block), chip.notice.as_deref()),
    }
}

fn required_block(
    cfg: &Config,
    ws: &Workspace,
    place: &Place,
    guard: &Guarded,
    remember: bool,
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
    let reach = place.reach(cfg, Some(ws));
    let (rules, held) = add_rules(
        cfg,
        &view,
        &reach,
        ws,
        &mut compiled,
        ws.budget_bytes,
        guard,
        remember,
    );
    if remember {
        compiled.add_remember(ws.budget_bytes);
    }
    d.run.rules = ids(&rules);
    d.run.held = ids(&held);
    Ok(compiled.text())
}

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

fn ids(rules: &[ulid::Ulid]) -> Vec<String> {
    rules.iter().map(ToString::to_string).collect()
}

fn tells_remember(tool: Tool) -> bool {
    matches!(tool, Tool::ClaudeCode | Tool::Codex)
}

fn rules_cap(cfg: &Config, remember: bool) -> usize {
    let cap = cfg.remember.rules_budget();
    if remember {
        context::rules_cap_with_remember(cap)
    } else {
        cap
    }
}

#[allow(clippy::too_many_arguments)]
fn add_rules(
    cfg: &Config,
    view: &lessons::RulesView,
    reach: &lessons::SessionScope,
    ws: &Workspace,
    compiled: &mut Compiled,
    budget: usize,
    guard: &Guarded,
    remember: bool,
) -> (Vec<ulid::Ulid>, Vec<ulid::Ulid>) {
    let mut rules = view.rules(Some(ws), reach);
    let held = guard.held(&cfg.home, &rules);
    rules.retain(|r| !held.contains(&r.id));
    let fleet = context::fleet_lessons(&cfg.home);
    let given = compiled.add_rules_with(&rules, &fleet, rules_cap(cfg, remember), budget);
    (given, held.into_iter().collect())
}

fn add_ask(
    cfg: &Config,
    view: &lessons::RulesView,
    reach: &lessons::SessionScope,
    compiled: &mut Compiled,
    budget: usize,
) {
    let now = time::OffsetDateTime::now_utc();
    if let Some((text, ids)) = view.ask(&cfg.home, now, reach) {
        if compiled.add_ask(&text, budget) {
            lessons::mark_asked(&cfg.home, &ids, now);
        }
    }
}

fn session_rules(cfg: &Config, guard: &Guarded, place: &Place, d: &mut Draft) -> String {
    let rules = lessons::rules_view(&cfg.home, true).rules(None, &place.reach(cfg, None));
    let held = guard.held(&cfg.home, &rules);
    let refs: Vec<&lessons::Rule> = rules.iter().filter(|r| !held.contains(&r.id)).collect();
    let fleet = context::fleet_lessons(&cfg.home);
    let (text, given) = context::rules_text_with(&refs, &fleet, cfg.remember.rules_budget());
    d.run.rules = ids(&given);
    d.run.held = ids(&held.into_iter().collect::<Vec<_>>());
    if text.is_empty() {
        return text;
    }
    text + "\n"
}

struct Guarded {
    installed: Vec<(PathBuf, GuardAgent)>,
    folder: Option<PathBuf>,
}

impl Guarded {
    fn as_guard(&self) -> topic::Guard<'_> {
        topic::Guard {
            installed: &self.installed,
            folder: self.folder.as_deref(),
        }
    }

    fn held(&self, home: &Path, rules: &[lessons::Rule]) -> BTreeSet<ulid::Ulid> {
        self.as_guard().held(home, rules)
    }
}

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
            held: 0,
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
        assert_eq!(ChipOut::room(None, Printer::Raw, 25_600), 25_600);
        assert_eq!(
            ChipOut::room(Some(&chip_out(0)), Printer::Raw, 25_600),
            25_600
        );
        let chip = chip_out(9_020);
        assert_eq!(
            ChipOut::room(Some(&chip), Printer::Codex("UserPromptSubmit"), 25_600),
            25_600 - 9_022
        );
        for printer in [Printer::Raw, Printer::ClaudeJson("SessionStart")] {
            assert_eq!(ChipOut::room(Some(&chip), printer, 25_600), 10_000 - 9_022);
            assert_eq!(ChipOut::room(Some(&chip_out(100)), printer, 500), 398);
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
        let bare = ChipOut {
            text: "cyber: no chip named b.".into(),
            ..chip
        };
        assert_eq!(bare.before("notes\n"), "cyber: no chip named b.\n\nnotes\n");
        assert_eq!(bare.after("block"), "block\n\ncyber: no chip named b.");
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
        let resolved_in =
            |folder: &str, checkout: Option<&str>, workspace: Option<&str>| Resolved {
                at: Where::Person,
                workspace: workspace.map(PathBuf::from),
                folder: Some(PathBuf::from(folder)),
                main_root: None,
                checkout: checkout.map(PathBuf::from),
            };
        let resolved = |folder: &str, checkout: Option<&str>| resolved_in(folder, checkout, None);
        let folders = |files: Vec<PathBuf>| {
            let mut f: Vec<PathBuf> = files
                .into_iter()
                .map(|p| p.parent().unwrap().parent().unwrap().to_path_buf())
                .collect();
            f.dedup();
            f
        };
        let p = |s: &str| PathBuf::from(s);
        let r = resolved("/w/repo/src/a", Some("/w/repo"));
        assert_eq!(
            folders(project_settings(&r, None)),
            [p("/w/repo/src/a"), p("/w/repo/src"), p("/w/repo")]
        );
        let served = resolved_in("/w/repo/src/a", Some("/w/repo"), Some("/w"));
        assert_eq!(
            folders(project_settings(&served, None)),
            [p("/w/repo/src/a"), p("/w/repo/src"), p("/w/repo"), p("/w")]
        );
        let t = resolved_in("/t/wt/x", Some("/t/wt"), Some("/w"));
        assert_eq!(
            folders(project_settings(&t, None)),
            [p("/t/wt/x"), p("/t/wt")]
        );
        let n = resolved("/w/notes/a", None);
        assert_eq!(folders(project_settings(&n, None)), [p("/w/notes/a")]);
        let h = resolved("/home/me", None);
        assert!(project_settings(&h, Some(Path::new("/home/me"))).is_empty());
        let under = resolved_in("/home/me/repo/a", Some("/home/me/repo"), Some("/home"));
        assert_eq!(
            folders(project_settings(&under, Some(Path::new("/home/me")))),
            [p("/home/me/repo/a"), p("/home/me/repo")]
        );
        let inner = resolved_in("/w/inner/repo", Some("/w/inner/repo"), Some("/w/inner"));
        assert_eq!(
            folders(project_settings(&inner, None)),
            [p("/w/inner/repo"), p("/w/inner")]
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
