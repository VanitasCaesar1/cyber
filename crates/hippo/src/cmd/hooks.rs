//! `hippo hooks install|uninstall|status [--all] [--agent <agent>] [--user]
//! [--dry-run] [--json]`, and `--workspace <dir>` for a project copy.
//!
//! Anything but `--workspace` means `--all`: hippo's hooks in every agent's
//! user-level settings, narrowed by `--agent` when one is named. For Claude
//! Code that is each profile's `settings.json` (`~/.claude`,
//! `$CLAUDE_CONFIG_DIR`, each `~/.claude-*` profile); for Codex,
//! `$CODEX_HOME/hooks.json`; for Cursor, `~/.cursor/hooks.json`; for Gemini
//! CLI, `~/.gemini/settings.json`. OpenCode and dsh have no file: their
//! plugins install themselves, and only the person's no is recorded.
//! `--user` is `--all --agent claude-code`. The work is
//! `hippo_core::hooks::{install_all, uninstall_all, status_all}`; this
//! module prints it, and asks before removing a project copy.
//!
//! `--workspace <dir>` keeps the project copy in
//! `<dir>/.claude/settings.local.json`, for Claude Code only, as before.
//!
//! Every hook runs hippo by a stable absolute path
//! ([`hooks::chosen_binary`]), which `install` also writes to
//! `$HIPPO_HOME/bin-path` for the plugins.
//!
//! Design: docs/designs/coverage.md, "Installing everywhere".

use std::collections::BTreeMap;
use std::io::{self, BufRead as _, IsTerminal as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{anyhow, bail, Context as _, Result};
use hippo_core::config::Config;
use hippo_core::hooks::{
    self, Agent, AgentDirs, AllOptions, AllReport, KeptCopy, KeptWhy, ProjectCopy, RowAgent,
    RowNote, RowRef, RowState, SkipWhy, StatusRow, Warning,
};
use hippo_core::index::Index;
use hippo_core::rollup::Rollup;
use serde::Serialize;

/// The agent whose hooks a command means.
#[derive(clap::ValueEnum, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AgentArg {
    /// Claude Code: every profile's settings.json (~/.claude, ~/.claude-*)
    #[default]
    ClaudeCode,
    /// Codex: $CODEX_HOME/hooks.json (~/.codex/hooks.json)
    Codex,
    /// Cursor: ~/.cursor/hooks.json, the session-start hook only
    Cursor,
    /// Gemini CLI: ~/.gemini/settings.json
    Gemini,
    /// OpenCode: its plugin runs `hippo hook session-start --agent opencode`
    Opencode,
    /// dsh: its plugin runs `hippo hook session-start --agent dsh`
    Dsh,
}

impl From<AgentArg> for hooks::RowAgent {
    fn from(agent: AgentArg) -> Self {
        match agent {
            AgentArg::ClaudeCode => hooks::RowAgent::ClaudeCode,
            AgentArg::Codex => hooks::RowAgent::Codex,
            AgentArg::Cursor => hooks::RowAgent::Cursor,
            AgentArg::Gemini => hooks::RowAgent::Gemini,
            AgentArg::Opencode => hooks::RowAgent::OpenCode,
            AgentArg::Dsh => hooks::RowAgent::Dsh,
        }
    }
}

#[derive(clap::Args)]
pub struct Target {
    /// Every profile and agent: what any form but --workspace means
    #[arg(long, conflicts_with = "workspace")]
    all: bool,
    /// Only this agent: claude-code (every profile), codex, cursor, gemini,
    /// opencode or dsh (whose plugins install themselves; only your no is
    /// recorded)
    #[arg(long, value_enum)]
    agent: Option<AgentArg>,
    /// Claude Code only, every profile: the same as --all --agent claude-code
    #[arg(long, conflicts_with = "workspace")]
    user: bool,
    /// A project copy in <dir>/.claude/settings.local.json, for Claude Code
    /// only, instead of the user-level hooks
    #[arg(long, value_name = "DIR")]
    workspace: Option<PathBuf>,
}

#[derive(clap::Args)]
pub struct InstallArgs {
    #[command(flatten)]
    target: Target,
    /// Remove the workspace's project copy without asking; with
    /// --workspace, move hippo's hooks out of a shared .claude/settings.json
    #[arg(long)]
    yes: bool,
    /// Print what would change and write nothing
    #[arg(long, conflicts_with = "workspace")]
    dry_run: bool,
    /// Print what changed (or, with --dry-run, would) as JSON
    #[arg(long, conflicts_with = "workspace")]
    json: bool,
}

#[derive(clap::Args)]
pub struct UninstallArgs {
    #[command(flatten)]
    target: Target,
    /// Print what would change and write nothing
    #[arg(long, conflicts_with = "workspace")]
    dry_run: bool,
    /// Print what changed (or, with --dry-run, would) as JSON
    #[arg(long, conflicts_with = "workspace")]
    json: bool,
}

#[derive(clap::Args)]
pub struct StatusArgs {
    #[command(flatten)]
    target: Target,
    /// Print the rows, project copies and warnings as JSON
    #[arg(long, conflicts_with = "workspace")]
    json: bool,
}

#[derive(clap::Subcommand)]
pub enum Command {
    /// Add the session-start, prompt and session-end hooks to every agent's user-level settings, running hippo by a stable path
    Install(InstallArgs),
    /// Remove hippo's hooks from every agent's user-level settings and record your no; the guard's entries stay
    Uninstall(UninstallArgs),
    /// One row per profile and agent, with its state, then the project copies
    Status(StatusArgs),
}

/// What a target means: the user-level hooks of some agents (none named:
/// every agent), or a project copy.
enum Mode {
    All(Vec<RowAgent>),
    Workspace(PathBuf),
}

fn mode(target: &Target) -> Result<Mode> {
    if let Some(ws) = &target.workspace {
        if let Some(agent) = target.agent.filter(|a| *a != AgentArg::ClaudeCode) {
            let agent = RowAgent::from(agent).as_str();
            bail!("--workspace is for Claude Code's project copy; {agent}'s hooks are user-level, for every session, and hippo checks each session's folder: hippo hooks install --agent {agent}");
        }
        return Ok(Mode::Workspace(ws.clone()));
    }
    if target.user {
        if target.agent.is_some_and(|a| a != AgentArg::ClaudeCode) {
            bail!(
                "--user is for Claude Code; the other agents' hooks are already for every session"
            );
        }
        return Ok(Mode::All(vec![RowAgent::ClaudeCode]));
    }
    Ok(Mode::All(
        target.agent.map(RowAgent::from).into_iter().collect(),
    ))
}

/// What the user-level forms read: the home, the agents' folders, the
/// configuration (its defaults before `hippo init`), and the rollup and
/// index when they exist, for the project-copy scan.
struct Ctx {
    home: PathBuf,
    dirs: AgentDirs,
    cfg: Config,
    rollup: Option<Rollup>,
    index: Option<Index>,
}

impl Ctx {
    fn load() -> Result<Ctx> {
        let home = hippo_core::config::home();
        let cfg = match Config::load() {
            Ok(cfg) => cfg,
            Err(hippo_core::error::Error::NotSetUp(_)) => Config::defaults_in(&home),
            Err(e) => return Err(e.into()),
        };
        let rollup = Rollup::open(&home).ok().flatten();
        let index = Index::open(&home, false).ok();
        Ok(Ctx {
            home,
            dirs: AgentDirs::from_env(),
            cfg,
            rollup,
            index,
        })
    }

    fn opts(&self, agents: Vec<RowAgent>, yes: bool, dry_run: bool) -> AllOptions {
        AllOptions {
            agents,
            yes,
            dry_run,
        }
    }
}

pub fn run(command: Command) -> Result<ExitCode> {
    match command {
        Command::Install(args) => match mode(&args.target)? {
            Mode::All(agents) => install_all(agents, args.yes, args.dry_run, args.json),
            Mode::Workspace(ws) => install_workspace(&ws, args.yes),
        },
        Command::Uninstall(args) => match mode(&args.target)? {
            Mode::All(agents) => uninstall_all(agents, args.dry_run, args.json),
            Mode::Workspace(ws) => uninstall_workspace(&ws),
        },
        Command::Status(args) => match mode(&args.target)? {
            Mode::All(agents) => status_all(&agents, args.json),
            Mode::Workspace(ws) => status_workspace(&ws),
        },
    }
}

// ---------------------------------------------------------------- --all

fn install_all(agents: Vec<RowAgent>, yes: bool, dry_run: bool, json: bool) -> Result<ExitCode> {
    let ctx = Ctx::load()?;
    let opts = ctx.opts(agents.clone(), yes, dry_run);
    let (bin, _) = hooks::chosen_binary(&ctx.home).context("finding hippo's path")?;
    let mut report = hooks::install_all(
        &ctx.home,
        &ctx.dirs,
        &ctx.cfg,
        ctx.rollup.as_ref(),
        ctx.index.as_ref(),
        &opts,
    )?;
    // The workspace's exact copies the run would remove, unconfirmed: on
    // a terminal, ask; elsewhere, list them and leave them.
    let asked = !yes && !dry_run && !json && waiting(&report);
    if asked && io::stdin().is_terminal() && io::stdout().is_terminal() {
        print_install(&report, dry_run, &bin);
        if confirm(&report.kept_copies)? {
            let rows = hooks::status_all(&ctx.home, &ctx.dirs, &ctx.cfg);
            let done = hooks::remove_project_copies(
                &ctx.home,
                &ctx.dirs,
                &ctx.cfg,
                ctx.rollup.as_ref(),
                ctx.index.as_ref(),
                &rows,
                &bin,
                true,
                false,
            )?;
            print_copies(&done.removable, &[], &bin);
            report.removed_copies = done.removable;
        } else {
            println!(
                "Left them. hippo hooks install --agent claude-code --yes removes them later."
            );
        }
    } else if json {
        print_json(&report)?;
    } else {
        print_install(&report, dry_run, &bin);
    }
    if !json {
        notes_after_install(&report, &agents, &ctx.dirs);
    }
    Ok(ExitCode::SUCCESS)
}

/// Whether the report lists an exact copy the run removes once confirmed.
fn waiting(report: &AllReport) -> bool {
    report.kept_copies.iter().any(|c| c.removable)
}

/// Asks y/N about the copies the run would remove.
fn confirm(kept: &[KeptCopy]) -> Result<bool> {
    let files: Vec<&Path> = dedup(
        kept.iter()
            .filter(|c| c.removable)
            .map(|c| c.file.as_path()),
    );
    print!(
        "Remove hippo's project copy from {}? The user-level hook replaces it. [y/N] ",
        files
            .iter()
            .map(|f| tilde(f))
            .collect::<Vec<_>>()
            .join(", ")
    );
    io::stdout().flush()?;
    let mut line = String::new();
    io::stdin().lock().read_line(&mut line)?;
    Ok(matches!(line.trim(), "y" | "Y" | "yes" | "Yes"))
}

fn uninstall_all(agents: Vec<RowAgent>, dry_run: bool, json: bool) -> Result<ExitCode> {
    let ctx = Ctx::load()?;
    let opts = ctx.opts(agents, false, dry_run);
    let report = hooks::uninstall_all(
        &ctx.home,
        &ctx.dirs,
        &ctx.cfg,
        ctx.rollup.as_ref(),
        ctx.index.as_ref(),
        &opts,
    )?;
    if json {
        print_json(&report)?;
    } else {
        print_uninstall(&report, dry_run);
    }
    Ok(ExitCode::SUCCESS)
}

/// `status --all --json`.
#[derive(Serialize)]
struct StatusReport {
    v: u32,
    rows: Vec<StatusRow>,
    copies: Vec<KeptCopy>,
    copies_unreadable: Vec<PathBuf>,
    copies_unfinished: bool,
    warnings: Vec<Warning>,
}

fn status_all(agents: &[RowAgent], json: bool) -> Result<ExitCode> {
    let ctx = Ctx::load()?;
    let rows: Vec<StatusRow> = hooks::status_all(&ctx.home, &ctx.dirs, &ctx.cfg)
        .into_iter()
        .filter(|r| agents.is_empty() || agents.contains(&r.agent))
        .collect();
    let (bin, bin_warning) = hooks::chosen_binary(&ctx.home).context("finding hippo's path")?;
    let covers_claude = agents.is_empty() || agents.contains(&RowAgent::ClaudeCode);
    let copies = covers_claude.then(|| {
        hooks::project_copies(
            &ctx.home,
            &ctx.dirs,
            &ctx.cfg,
            ctx.rollup.as_ref(),
            ctx.index.as_ref(),
            &rows,
            &bin,
        )
    });
    let mut warnings: Vec<Warning> = bin_warning.into_iter().collect();
    warnings.extend(hooks::status_warnings(&ctx.dirs, &rows, &ctx.home));
    let report = StatusReport {
        v: 1,
        rows,
        copies: copies.as_ref().map(|c| c.listed()).unwrap_or_default(),
        copies_unreadable: copies
            .as_ref()
            .map(|c| c.unreadable.clone())
            .unwrap_or_default(),
        copies_unfinished: copies.as_ref().is_some_and(|c| c.unfinished),
        warnings,
    };
    if json {
        print_json(&report)?;
        return Ok(ExitCode::SUCCESS);
    }
    if report.rows.is_empty() {
        println!("No agent folder found. hippo hooks install --agent <agent> creates one.");
    }
    for row in &report.rows {
        println!("{}", status_line(row));
    }
    for ((file, why, removable), events) in kept_groups(&report.copies) {
        println!(
            "{:<12} {:<9} {:<13} {}: {} ({})",
            "copy",
            "",
            why.map_or("removable", why_word),
            tilde(file),
            events.join(", "),
            copy_why(why, removable, &bin),
        );
    }
    unreadable_lines(&report.copies_unreadable, report.copies_unfinished);
    for w in &report.warnings {
        println!("{:<11} {}", "warning", warning_text(w));
    }
    Ok(ExitCode::SUCCESS)
}

fn status_line(row: &StatusRow) -> String {
    let path = row
        .file
        .as_deref()
        .or(row.dir.as_deref())
        .map(tilde)
        .unwrap_or_default();
    let notes: Vec<String> = row.notes.iter().map(note_text).collect();
    let mut line = format!(
        "{:<12} {:<9} {:<13} {path}",
        row.agent.as_str(),
        row.profile.as_deref().unwrap_or(""),
        state_word(row.state),
    );
    if !notes.is_empty() {
        line.push_str(&format!(" ({})", notes.join("; ")));
    }
    line.trim_end().to_owned()
}

pub(crate) fn state_word(state: RowState) -> &'static str {
    match state {
        RowState::Installed => "installed",
        RowState::RulesOnly => "rules only",
        RowState::Plugin => "plugin",
        RowState::Broken => "broken",
        RowState::Missing => "missing",
        RowState::Off => "off",
        RowState::Excluded => "excluded",
        RowState::NotAProfile => "not a profile",
        RowState::NoPluginHook => "plugin not updated",
    }
}

fn note_text(note: &RowNote) -> String {
    match note {
        RowNote::PartlyInstalled => "partly installed".into(),
        RowNote::PluginStillOn => "plugin still on".into(),
        RowNote::HookStillInstalled => "hook still installed".into(),
        RowNote::MissingProgram { path } => format!("names {}, which is gone", tilde(path)),
    }
}

// ---------------------------------------------------------------- text

/// The text lines of an install's report.
fn print_install(report: &AllReport, dry_run: bool, bin: &Path) {
    if dry_run {
        println!("A dry run: nothing was written. This is what hippo hooks install would do.");
    }
    for file in &report.written {
        println!("{:<11} {}", "installed", tilde(file));
    }
    for file in &report.replaced {
        println!(
            "{:<11} {} (rules only, now the full hook)",
            "replaced",
            tilde(file)
        );
    }
    for file in &report.unchanged {
        println!("{:<11} {}", "unchanged", tilde(file));
    }
    for file in &report.removed {
        println!(
            "{:<11} {} (excluded: hippo doesn't read this agent's sessions)",
            "removed",
            tilde(file)
        );
    }
    for row in &report.kept_off {
        println!(
            "{:<11} {} (hippo hooks install --agent {} turns it on)",
            "kept off",
            row_name(row),
            row.agent.as_str()
        );
    }
    for row in &report.turned_on {
        println!(
            "{:<11} {} (its plugin installs itself)",
            "turned on",
            row_name(row)
        );
    }
    for skip in &report.skipped {
        let why = match skip.why {
            SkipWhy::NotAProfile => "not a profile",
            SkipWhy::Excluded => "excluded",
            SkipWhy::NoFolder => "no profile yet",
        };
        println!("{:<11} {} ({why})", "skipped", tilde(&skip.file));
    }
    print_copies(&report.removed_copies, &report.kept_copies, bin);
    unreadable_lines(&report.copies_unreadable, report.copies_unfinished);
    for w in &report.warnings {
        println!("{:<11} {}", "warning", warning_text(w));
    }
}

/// The text lines of an uninstall's report.
fn print_uninstall(report: &AllReport, dry_run: bool) {
    if dry_run {
        println!("A dry run: nothing was written. This is what hippo hooks uninstall would do.");
    }
    for file in &report.removed {
        println!("{:<11} {}", "removed", tilde(file));
    }
    for file in &report.unchanged {
        println!("{:<11} {} (no hippo hooks)", "unchanged", tilde(file));
    }
    for row in &report.off {
        let agent = match row.agent {
            RowAgent::OpenCode => "OpenCode",
            RowAgent::Dsh => "dsh",
            other => other.as_str(),
        };
        println!(
            "{:<11} {} (remove the hippo plugin in {agent})",
            "off",
            row_name(row)
        );
    }
    for dir in &report.plugin_profiles {
        println!(
            "{:<11} {} enables hippo's Claude Code plugin, which still gives its block there; turn it off in Claude Code's /plugin",
            "warning",
            tilde(dir)
        );
    }
    // Uninstall never removes a project copy: each is left, and named.
    for (file, copies) in by_file(report.kept_copies.iter().map(|c| (&c.file, &c.event))) {
        let dir = project_of(file);
        println!(
            "{:<11} {}: {} (a project copy; hippo hooks uninstall --workspace {} removes it)",
            "left",
            tilde(file),
            copies.join(", "),
            tilde(&dir)
        );
    }
    unreadable_lines(&report.copies_unreadable, report.copies_unfinished);
    for w in &report.warnings {
        println!("{:<11} {}", "warning", warning_text(w));
    }
}

/// The lines for removed and kept project copies, one per file and reason.
fn print_copies(removed: &[ProjectCopy], kept: &[KeptCopy], bin: &Path) {
    for (file, events) in by_file(removed.iter().map(|c| (&c.file, &c.event))) {
        println!("{:<11} {}: {}", "removed", tilde(file), events.join(", "));
    }
    let cyber = hippo_core::names::home_vars().0;
    for ((file, why, removable), events) in kept_groups(kept) {
        let overridden = kept.iter().any(|c| {
            c.file == file
                && c.why == why
                && c.removable == removable
                && hooks::pin_overridden(&c.command, cyber.as_deref())
        });
        let note = match (&cyber, overridden) {
            (Some(cyber), true) => format!(
                "; its pin is overridden here, where CYBER_HOME is {}",
                tilde(Path::new(cyber))
            ),
            _ => String::new(),
        };
        println!(
            "{:<11} {}: {} ({}{note})",
            "kept",
            tilde(file),
            events.join(", "),
            copy_why(why, removable, bin)
        );
    }
}

/// The kept copies in the report's order, one group per file and reason.
type KeptKey<'a> = (&'a Path, Option<KeptWhy>, bool);

fn kept_groups(kept: &[KeptCopy]) -> Vec<(KeptKey<'_>, Vec<&str>)> {
    let mut groups: Vec<(KeptKey<'_>, Vec<&str>)> = Vec::new();
    for c in kept {
        let key = (c.file.as_path(), c.why, c.removable);
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, events)) => events.push(&c.event),
            None => groups.push((key, vec![&c.event])),
        }
    }
    groups
}

fn by_file<'a>(
    copies: impl Iterator<Item = (&'a PathBuf, &'a String)>,
) -> BTreeMap<&'a Path, Vec<&'a str>> {
    let mut out: BTreeMap<&Path, Vec<&str>> = BTreeMap::new();
    for (file, event) in copies {
        let events = out.entry(file.as_path()).or_default();
        if !events.contains(&event.as_str()) {
            events.push(event);
        }
    }
    out
}

fn why_word(why: KeptWhy) -> &'static str {
    match why {
        KeptWhy::OtherHome => "other-home",
        KeptWhy::PinnedHome => "pinned-home",
        KeptWhy::OtherBinary => "other-binary",
        KeptWhy::Edited => "edited",
        KeptWhy::Elsewhere => "elsewhere",
        KeptWhy::ProfileOff => "profile-off",
    }
}

/// Why a project copy is left, as the install and status lines say it;
/// `bin` is the binary the user-level hooks name.
fn copy_why(why: Option<KeptWhy>, removable: bool, bin: &Path) -> String {
    let second = || {
        format!(
            "may give a second block; point it at {} or remove it",
            tilde(bin)
        )
    };
    match why {
        None if removable => "hippo hooks install --agent claude-code --yes removes it".into(),
        None => "left".into(),
        Some(KeptWhy::OtherHome) => format!("another home's; {}", second()),
        Some(KeptWhy::PinnedHome) => {
            "pinned to this home, which user-level hooks serve only through CYBER_HOME or HIPPO_HOME".into()
        }
        Some(KeptWhy::OtherBinary) => second(),
        Some(KeptWhy::Edited) => "edited".into(),
        Some(KeptWhy::Elsewhere) => "remove it there if you want it gone".into(),
        Some(KeptWhy::ProfileOff) => "kept while a profile has no hook".into(),
    }
}

/// The folder a project copy's settings file serves: the parent of its
/// `.claude` folder.
fn project_of(file: &Path) -> PathBuf {
    file.parent()
        .and_then(Path::parent)
        .unwrap_or(file)
        .to_path_buf()
}

fn row_name(row: &RowRef) -> String {
    match &row.file {
        Some(file) => tilde(file),
        None => row.agent.as_str().to_owned(),
    }
}

fn unreadable_lines(unreadable: &[PathBuf], unfinished: bool) {
    for file in unreadable {
        println!(
            "{:<11} {} (not read: not a plain file, or over 64 KiB)",
            "unreadable",
            tilde(file)
        );
    }
    if unfinished {
        println!(
            "{:<11} the project-copy scan stopped at its {}-second limit; what it didn't reach is neither listed nor removed",
            "warning",
            hooks::SCAN_LIMIT.as_secs()
        );
    }
}

fn warning_text(warning: &Warning) -> String {
    match warning {
        Warning::UnlinkedBinary { path } => format!(
            "hooks name {}; link it into ~/.local/bin and run this again",
            tilde(path)
        ),
        Warning::SharedSettings { file, repository } => format!(
            "{} is written through a link into the git repository {}; committing it carries these hooks to other machines",
            tilde(file),
            tilde(repository)
        ),
        Warning::NonDefaultHome { home } => {
            let served = hippo_core::names::home(
                None,
                None,
                hippo_core::config::user_home().as_deref(),
            )
            .map_or_else(|| "~/.cyber".to_owned(), |h| tilde(&h));
            format!(
                "this home is {}; user-level hooks serve {served} unless the agent's environment sets CYBER_HOME or HIPPO_HOME",
                tilde(home)
            )
        }
    }
}

/// What an agent needs after its hook is written: Codex asks to trust new
/// hooks, and Cursor's start hook gives no notes per task.
fn notes_after_install(report: &AllReport, agents: &[RowAgent], dirs: &AgentDirs) {
    let written = |agent: RowAgent| {
        let file = match agent {
            RowAgent::Codex => dirs.codex_home.as_deref().map(hooks::codex_hooks_path),
            RowAgent::Cursor => hooks::cursor_hooks_path(dirs),
            _ => None,
        };
        file.is_some_and(|f| {
            report
                .written
                .iter()
                .chain(&report.replaced)
                .any(|w| same(w, &f))
        })
    };
    if written(RowAgent::Cursor) {
        println!("Cursor gives a new chat the start block from now on. For the notes relevant to a task, add hippo's MCP server too: hippo mcp install --client cursor");
    }
    let covers_codex = agents.is_empty() || agents.contains(&RowAgent::Codex);
    if covers_codex {
        if let Some(home) = &dirs.codex_home {
            if home.is_dir() && hooks::codex_config_declares_hooks(home) {
                println!(
                    "{} also declares hooks in [hooks]; Codex loads both files and warns",
                    tilde(&home.join("config.toml"))
                );
            }
        }
    }
    if written(RowAgent::Codex) {
        println!("Codex lists new hooks for review the next time it starts: trust them there, or later with /hooks. Until then Codex skips them.");
    }
}

fn print_json<T: Serialize>(value: &T) -> Result<()> {
    println!("{}", serde_json::to_string(value)?);
    Ok(())
}

fn dedup<'a>(paths: impl Iterator<Item = &'a Path>) -> Vec<&'a Path> {
    let mut out: Vec<&Path> = Vec::new();
    for p in paths {
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

fn same(a: &Path, b: &Path) -> bool {
    let c = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    c(a) == c(b)
}

/// `path` with the user's home folder written `~`, as `$HOME` names it or
/// as its links resolve.
fn tilde(path: &Path) -> String {
    let Some(home) = hippo_core::config::user_home() else {
        return path.display().to_string();
    };
    let canonical = home.canonicalize().ok();
    for home in std::iter::once(home.as_path()).chain(canonical.as_deref()) {
        if let Ok(rest) = path.strip_prefix(home) {
            if rest.as_os_str().is_empty() {
                return "~".into();
            }
            return format!("~/{}", rest.display());
        }
    }
    path.display().to_string()
}

// ---------------------------------------------------------------- --workspace

fn bin_text(bin: &Path) -> Result<String> {
    bin.to_str()
        .map(str::to_owned)
        .ok_or_else(|| anyhow!("hippo's path is not UTF-8: {}", bin.display()))
}

fn install_workspace(ws: &Path, yes: bool) -> Result<ExitCode> {
    let home = hippo_core::config::home();
    let (bin, warning) = hooks::chosen_binary(&home).context("finding hippo's path")?;
    let bin_text = bin_text(&bin)?;
    let path = hooks::settings_path(ws);
    let events = hooks::claude_code_shared(ws)?;
    if !events.is_empty() {
        let shared_path = hooks::shared_settings_path(ws);
        println!(
            "{}: hippo's hooks for {} are in the settings a team commits. They move to {}, which is yours alone, and run {} by its path.",
            shared_path.display(),
            events.join(", "),
            path.display(),
            bin.display()
        );
        if !yes {
            println!(
                "Nothing was written. Run again with --yes to move them; only hippo's entries leave {}.",
                shared_path.display()
            );
            return Ok(ExitCode::FAILURE);
        }
        let removed = hooks::uninstall_file(&shared_path, Agent::ClaudeCode)?;
        println!("{}: removed {}", shared_path.display(), removed.join(", "));
    }
    let done = hooks::install_file(&path, Agent::ClaudeCode, &bin_text)?;
    if done.is_empty() {
        println!("{}: hippo's hooks are already there", path.display());
    } else {
        if !done.added.is_empty() {
            println!("{}: added {}", path.display(), done.added.join(", "));
        }
        if !done.updated.is_empty() {
            println!(
                "{}: {} now run {}",
                path.display(),
                done.updated.join(", "),
                bin.display()
            );
        }
    }
    if hooks::write_bin_path(&home, &bin)? {
        println!(
            "{}: {}",
            hooks::bin_path_file(&home).display(),
            bin.display()
        );
    }
    if let Some(w) = warning {
        println!("{:<11} {}", "warning", warning_text(&w));
    }
    Ok(ExitCode::SUCCESS)
}

fn uninstall_workspace(ws: &Path) -> Result<ExitCode> {
    let shared = hooks::shared_settings_path(ws);
    let removed = hooks::uninstall_file(&shared, Agent::ClaudeCode)?;
    if !removed.is_empty() {
        println!("{}: removed {}", shared.display(), removed.join(", "));
    }
    let path = hooks::settings_path(ws);
    let removed = hooks::uninstall_file(&path, Agent::ClaudeCode)?;
    if removed.is_empty() {
        println!("{}: no hippo hook there", path.display());
    } else {
        println!("{}: removed {}", path.display(), removed.join(", "));
    }
    Ok(ExitCode::SUCCESS)
}

fn status_workspace(ws: &Path) -> Result<ExitCode> {
    let shared = hooks::claude_code_shared(ws)?;
    if !shared.is_empty() {
        println!(
            "{}: hippo's hooks for {} are here, in the settings a team commits; hippo hooks uninstall --workspace {} removes them, and the user-level hook replaces them",
            hooks::shared_settings_path(ws).display(),
            shared.join(", "),
            ws.display()
        );
    }
    for (event, has) in hooks::status_file(&hooks::settings_path(ws), Agent::ClaudeCode)? {
        println!("{event}: {}", if has { "installed" } else { "missing" });
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::{copy_why, mode, AgentArg, Mode, Target};
    use clap::ValueEnum;
    use hippo_core::hooks::{KeptWhy, RowAgent};
    use std::path::Path;

    #[test]
    fn every_agent_flag_names_the_row_agent_of_the_same_name() {
        for arg in AgentArg::value_variants() {
            let name = arg.to_possible_value().unwrap().get_name().to_owned();
            let row = RowAgent::from(*arg);
            assert_eq!(serde_json::to_value(row).unwrap(), name.as_str(), "{name}");
            assert_eq!(row.as_str(), name);
        }
        assert_eq!(AgentArg::value_variants().len(), RowAgent::ALL.len());
    }

    fn target(agent: Option<AgentArg>, user: bool, ws: Option<&str>) -> Target {
        Target {
            all: false,
            agent,
            user,
            workspace: ws.map(Into::into),
        }
    }

    #[test]
    fn anything_but_workspace_means_all() {
        let agents = |t: Target| match mode(&t).unwrap() {
            Mode::All(a) => a,
            Mode::Workspace(_) => panic!("a workspace"),
        };
        assert_eq!(agents(target(None, false, None)), []);
        assert_eq!(
            agents(target(Some(AgentArg::Codex), false, None)),
            [RowAgent::Codex]
        );
        assert_eq!(agents(target(None, true, None)), [RowAgent::ClaudeCode]);
        assert!(mode(&target(Some(AgentArg::Codex), true, None)).is_err());
        assert!(matches!(
            mode(&target(Some(AgentArg::ClaudeCode), false, Some("/w"))).unwrap(),
            Mode::Workspace(_)
        ));
        assert!(mode(&target(Some(AgentArg::Gemini), false, Some("/w"))).is_err());
    }

    #[test]
    fn every_kept_reason_says_something() {
        for why in [
            KeptWhy::OtherHome,
            KeptWhy::PinnedHome,
            KeptWhy::OtherBinary,
            KeptWhy::Edited,
            KeptWhy::Elsewhere,
            KeptWhy::ProfileOff,
        ] {
            assert!(!copy_why(Some(why), false, Path::new("/b")).is_empty());
        }
        assert!(copy_why(None, true, Path::new("/b")).contains("--yes"));
    }
}
