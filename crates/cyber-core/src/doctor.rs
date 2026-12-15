mod app;
mod fleet;
mod security;

#[cfg(test)]
pub(crate) use security::install_check;
pub use security::{install_record, install_record_path, write_install_record, InstallRecord};

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};
use ulid::Ulid;
use walkdir::WalkDir;

use crate::adapters;
use crate::chips::Names;
use crate::config::{Config, Workspace};
use crate::context::{self, PartSelection};
use crate::coverage;
use crate::dream::report;
use crate::error::{Error, Result};
use crate::index::Index;
use crate::notes::{LintFinding, Notes};
use crate::packs::install::{
    old_engine_warning, other_scheduled_program, schedule_warning, ENGINE_PROBE_LIMIT,
};
use crate::records::{
    list_receipts, list_sessions, DreamState, IngestState, Listed, Proposal, ProposalKind, Receipt,
    Session,
};
use crate::util::{hex, json_files, sha256};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Ok,
    Warn,
    Problem,
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Status::Ok => "ok",
            Status::Warn => "warn",
            Status::Problem => "problem",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub name: &'static str,
    pub status: Status,
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub checks: Vec<Check>,
}

impl Report {
    pub fn has_problem(&self) -> bool {
        self.checks
            .iter()
            .any(|check| check.status == Status::Problem)
    }

    pub fn check(&self, name: &str) -> Option<&Check> {
        self.checks.iter().find(|check| check.name == name)
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "check | status | detail")?;
        for check in &self.checks {
            writeln!(f, "{} | {} | {}", check.name, check.status, check.detail)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default)]
pub struct ModelOptions {
    pub model: bool,
    pub canary: bool,
    pub runner: Option<String>,
}

pub fn run_with_options(home: &Path, options: &ModelOptions) -> Report {
    let loaded =
        Config::load_in(home).and_then(|cfg| Workspace::load_optional(&cfg).map(|ws| (cfg, ws)));
    let env = Env {
        check_model: options.model || options.canary,
        check_canary: options.canary,
        only_runner: options.runner.clone(),
        ..Env::current(std::env::current_exe().ok())
    };
    match loaded {
        Ok((cfg, Some(ws))) => run_with(&cfg, &ws, &env),
        Ok((cfg, None)) => run_history(&cfg, &env),
        Err(err) => {
            let mut checks = vec![row("config", Status::Problem, err.to_string())];
            if let Ok(cfg) = Config::load_quiet_in(home) {
                checks.extend(workspace_checks(&cfg));
            }
            checks.extend(home_checks(home, &env));
            Report { checks }
        }
    }
}

fn run_history(cfg: &Config, env: &Env) -> Report {
    let mut checks = vec![row(
        "config",
        Status::Ok,
        format!(
            "{}; no notes folder yet: cyber reads history only",
            cfg.home.join("config.toml").display()
        ),
    )];
    checks.extend(installed_loadout_checks(&cfg.home));
    checks.extend(workspace_checks(cfg));
    checks.extend(home_checks(&cfg.home, env));
    let (index_row, index) = index_check(cfg, env);
    checks.push(index_row);
    checks.push(parse_failures_check(index.as_ref()));
    checks.push(secrets_check(index.as_ref()));
    checks.extend(dsh_logs_check(index.as_ref()));
    checks.extend(opencode_check(cfg));
    checks.push(unindexed_check(cfg, index.as_ref()));
    checks.push(coverage_check(cfg, index.as_ref(), env));
    checks.extend(fleet::run(
        &cfg.home,
        index.as_ref(),
        &crate::fleet::managed::Paths::system(),
        &crate::fleet::managed::SystemAccounts,
        &crate::fleet::managed::PlutilReader,
    ));
    checks.extend(chip_defaults_check(cfg, &env.dirs));
    checks.extend(loadout_defaults_check(cfg, &env.dirs));
    checks.extend(loadouts_check(cfg));
    checks.extend(launcher_agents_check(cfg, env));
    if let Some(dir) = &env.launch_agents {
        checks.push(launchd_jobs_check(dir, &["dev.cyber.ingest"], cfg, env));
    }
    checks.extend(dream_engine_check(&cfg.home, env, ENGINE_PROBE_LIMIT));
    checks.extend(app::rows(env.app.as_ref(), &cfg.home));
    checks.extend(security_checks(cfg, None, env));
    Report { checks }
}

fn user_hook_files(dirs: &crate::hooks::AgentDirs) -> Vec<(PathBuf, crate::hooks::Agent)> {
    use crate::hooks::{self, Agent, GuardAgent};
    let mut out = Vec::new();
    for (_, file) in crate::guard::install::targets(dirs, &[GuardAgent::ClaudeCode]) {
        out.push((file.clone(), Agent::ClaudeCode));
        out.push((file, Agent::ClaudeCodeUser));
    }
    if let Some(home) = &dirs.codex_home {
        out.push((hooks::codex_hooks_path(home), Agent::Codex));
    }
    out.extend(hooks::cursor_hooks_path(dirs).map(|p| (p, Agent::Cursor)));
    out.extend(hooks::gemini_settings_path(dirs).map(|p| (p, Agent::Gemini)));
    out
}

fn with_recorded(
    files: &[(PathBuf, crate::hooks::Agent)],
    home: &Path,
) -> Vec<(PathBuf, crate::hooks::Agent)> {
    use crate::hooks::{read_installed, Agent, RowAgent};
    let mut out = files.to_vec();
    for row in read_installed(home).rows {
        let Some(file) = row.file else { continue };
        let agents: &[Agent] = match row.agent.as_str() {
            a if a == RowAgent::ClaudeCode.as_str() => &[Agent::ClaudeCode, Agent::ClaudeCodeUser],
            a if a == RowAgent::Codex.as_str() => &[Agent::Codex],
            a if a == RowAgent::Gemini.as_str() => &[Agent::Gemini],
            a if a == RowAgent::Cursor.as_str() => &[Agent::Cursor],
            _ => &[],
        };
        let known = |f: &Path| {
            f == file
                || (fs::canonicalize(f).ok())
                    .is_some_and(|c| Some(c) == fs::canonicalize(&file).ok())
        };
        for agent in agents {
            if !out.iter().any(|(f, a)| a == agent && known(f)) {
                out.push((file.clone(), *agent));
            }
        }
    }
    out
}

fn security_checks(cfg: &Config, ws: Option<&Workspace>, env: &Env) -> Vec<Check> {
    let hook_files = with_recorded(&env.user_hook_files, &cfg.home);
    let mut out = Vec::new();
    if let Some(ws) = ws {
        out.push(security::workspace_settings_check(ws));
    }
    match crate::accept::pending(cfg, ws) {
        Ok(pending) => out.push(security::accept_check(&pending)),
        Err(err) => out.push(row("accept", Status::Problem, err.to_string())),
    }
    out.push(security::guard_check(
        cfg,
        ws,
        &env.dirs,
        &crate::fleet::managed::Paths::system(),
    ));
    out.extend(security::installed_guard_check(&cfg.home, &env.dirs));
    out.push(security::permissions_check(&cfg.home));
    out.push(security::hooks_check(ws, &hook_files, &env.mcp_files));
    out.push(security::bin_path_check(&cfg.home));
    out.push(security::install_check(
        &cfg.home,
        &hook_files,
        &env.mcp_files,
        ws,
    ));
    out
}

pub fn fix_permissions(home: &Path) -> Result<usize> {
    crate::perms::fix(home)
}

pub fn run(cfg: &Config, ws: &Workspace) -> Report {
    match std::env::current_exe() {
        Ok(exe) => run_for(cfg, ws, &exe),
        Err(_) => run_with(cfg, ws, &Env::current(None)),
    }
}

pub fn run_for(cfg: &Config, ws: &Workspace, cyber: &Path) -> Report {
    run_with(cfg, ws, &Env::current(Some(cyber.to_path_buf())))
}

struct Env {
    now: OffsetDateTime,
    launch_agents: Option<PathBuf>,
    exe: Option<PathBuf>,
    model_timeout: std::time::Duration,
    check_model: bool,
    check_canary: bool,
    only_runner: Option<String>,
    user_hook_files: Vec<(PathBuf, crate::hooks::Agent)>,
    mcp_files: Vec<PathBuf>,
    dirs: crate::hooks::AgentDirs,
    home_var: Option<std::ffi::OsString>,
    launchctl_print: Option<LaunchctlPrint>,
    agent_path: Option<std::ffi::OsString>,
    app: Option<app::Probe>,
}

type LaunchctlPrint = Box<dyn Fn(&str) -> Option<String>>;

#[cfg(target_os = "macos")]
fn launchctl_print(label: &str) -> Option<String> {
    // SAFETY: getuid has no preconditions and cannot fail.
    let uid = unsafe { libc::getuid() };
    let out = std::process::Command::new("launchctl")
        .arg("print")
        .arg(format!("gui/{uid}/{label}"))
        .stdin(std::process::Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

impl Env {
    fn current(exe: Option<PathBuf>) -> Env {
        let launch_agents = if cfg!(target_os = "macos") {
            crate::config::user_home().map(|home| home.join("Library").join("LaunchAgents"))
        } else {
            None
        };
        let dirs = crate::hooks::AgentDirs::from_env();
        Env {
            now: OffsetDateTime::now_utc(),
            launch_agents,
            exe,
            model_timeout: std::time::Duration::from_secs(60),
            check_model: false,
            check_canary: false,
            only_runner: None,
            user_hook_files: user_hook_files(&dirs),
            home_var: crate::names::home_override(),
            mcp_files: dirs
                .user_home
                .as_deref()
                .map(security::mcp_files)
                .unwrap_or_default(),
            dirs,
            #[cfg(target_os = "macos")]
            launchctl_print: Some(Box::new(launchctl_print)),
            #[cfg(not(target_os = "macos"))]
            launchctl_print: None,
            agent_path: std::env::var_os("PATH"),
            #[cfg(target_os = "macos")]
            app: Some(app::system_probe()),
            #[cfg(not(target_os = "macos"))]
            app: None,
        }
    }

    fn job_installed(&self, label: &str) -> Option<bool> {
        self.launch_agents
            .as_ref()
            .map(|dir| dir.join(format!("{label}.plist")).is_file())
    }
}

fn home_checks(home: &Path, env: &Env) -> Vec<Check> {
    use crate::names::{self, HomeRule};
    let user = env.dirs.user_home.as_deref();
    let show = |path: &Path| match user.and_then(|u| path.strip_prefix(u).ok()) {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    };
    let choice = names::home_choice(env.home_var.as_deref(), user);
    let detail = match &choice {
        Some(c) if c.path == home => {
            let why = match c.rule {
                HomeRule::Var => format!("{} is set", names::HOME_VAR),
                HomeRule::Default => {
                    format!("{} is not set, so ~/{}", names::HOME_VAR, names::HOME_DIR)
                }
            };
            format!("{}; chosen because {why}", show(home))
        }
        _ => format!("{}; given, not found by the home rule", show(home)),
    };
    let mut checks = vec![row("home", Status::Ok, detail), format_check(home)];
    checks.extend(merge_copies_check(home));
    checks
}

fn merge_copies_check(home: &Path) -> Option<Check> {
    let copies = crate::home_merge::copies(home);
    if copies.is_empty() {
        return None;
    }
    let mib = |bytes: u64| format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0));
    let total: u64 = copies.iter().map(|c| c.bytes).sum();
    let list: Vec<String> = copies
        .iter()
        .map(|c| format!("{} ({}, {})", c.id, c.state, mib(c.bytes)))
        .collect();
    Some(row(
        "merge copies",
        Status::Ok,
        format!(
            "{} in {}, {} in all: {}. `cyber home merge --undo` needs the latest one that is not undone. \
             Once you are sure you will not undo a merge, delete its folder by hand to free the space \
             (`rm -r '{}/<merge id>'`); nothing else reads these",
            copies.len(),
            home.join(crate::home_merge::FOLDER).display(),
            mib(total),
            list.join(", "),
            home.join(crate::home_merge::FOLDER).display(),
        ),
    ))
}

fn format_check(home: &Path) -> Check {
    let found = crate::config::home_format(home);
    let by = found
        .engine
        .as_deref()
        .map(|engine| format!(", written by cyber {engine}"))
        .unwrap_or_default();
    if found.format > crate::config::HOME_FORMAT {
        return row(
            "home format",
            Status::Problem,
            format!(
                "format.json says format {}{by}; this cyber ({}) knows format {}, so its hooks and app stop on this home. Update cyber",
                found.format,
                crate::config::CYBER_VERSION,
                crate::config::HOME_FORMAT
            ),
        );
    }
    if found.format < crate::config::HOME_FORMAT {
        return row(
            "home format",
            Status::Ok,
            format!("format {}, as a 1.0 home is", found.format),
        );
    }
    row(
        "home format",
        Status::Ok,
        format!(
            "format {}{by}; a 1.0 cyber cannot read it, and the downgrade steps in Troubleshooting undo it",
            found.format
        ),
    )
}

fn workspace_checks(cfg: &Config) -> Vec<Check> {
    let mut out = Vec::new();
    if cfg.workspaces.is_empty() {
        return out;
    }
    if cfg.workspaces.len() > 1 || cfg.workspaces.iter().any(|e| !e.from_key) {
        let list: Vec<String> = cfg
            .workspaces
            .iter()
            .map(|e| {
                let from = if e.from_key {
                    "the `workspace` key"
                } else {
                    "[[workspaces]]"
                };
                format!("{} ({from})", e.path.display())
            })
            .collect();
        out.push(row(
            "workspaces",
            Status::Ok,
            format!(
                "{}: {}; to remove one, delete its line or table in config.toml by hand: nothing in the workspace is deleted, and its rules stay in your home but reach no session until it is listed again",
                list.len(),
                list.join(", ")
            ),
        ));
    }
    let mut folders: Vec<(PathBuf, &Path)> = Vec::new();
    for entry in &cfg.workspaces {
        let path = entry.path.as_path();
        if !path.is_dir() {
            out.push(row(
                "workspace folder",
                Status::Warn,
                format!(
                    "config.toml lists {}, which is not a folder here (a drive that is not mounted?), so no session is served from it until it is back; to drop it, delete its line or table in config.toml",
                    path.display()
                ),
            ));
            continue;
        }
        let Ok(canonical) = fs::canonicalize(path) else {
            continue;
        };
        if canonical != path {
            out.push(row(
                "workspace path",
                Status::Warn,
                format!(
                    "config.toml names {}, which resolves to {}; the hook compares paths as written, so this entry serves no session; write {} there",
                    path.display(),
                    canonical.display(),
                    canonical.display()
                ),
            ));
        }
        folders.push((canonical, path));
    }
    let mut seen: Vec<&PathBuf> = Vec::new();
    for (n, (canonical, _)) in folders.iter().enumerate() {
        if seen.contains(&canonical) {
            continue;
        }
        let same: Vec<String> = folders[n..]
            .iter()
            .filter(|(other, _)| other == canonical)
            .map(|(_, p)| p.display().to_string())
            .collect();
        if same.len() > 1 {
            seen.push(canonical);
            out.push(row(
                "workspace overlap",
                Status::Warn,
                format!(
                    "{} are one folder ({}); keep one and delete the other's line or table in config.toml",
                    same.join(" and "),
                    canonical.display()
                ),
            ));
        }
    }
    let mut ids: Vec<(String, Vec<&Path>)> = Vec::new();
    let mut counted: Vec<&PathBuf> = Vec::new();
    for (canonical, path) in &folders {
        if counted.contains(&canonical) {
            continue;
        }
        counted.push(canonical);
        let Some(id) = crate::config::workspace_id_of(path) else {
            continue;
        };
        match ids.iter_mut().find(|(known, _)| *known == id) {
            Some((_, paths)) => paths.push(path),
            None => ids.push((id, vec![path])),
        }
    }
    for (id, paths) in ids.into_iter().filter(|(_, paths)| paths.len() > 1) {
        let shown: Vec<String> = paths.iter().map(|p| p.display().to_string()).collect();
        out.push(row(
            "workspace id",
            Status::Warn,
            format!(
                "{} share workspace_id {id}, so a note rule's workspace is ambiguous; give one of them a new workspace_id in its .cyber/cyber.toml",
                shown.join(" and ")
            ),
        ));
    }
    out
}

fn dream_engine_check(home: &Path, env: &Env, limit: std::time::Duration) -> Option<Check> {
    let (dir, exe) = (env.launch_agents.as_deref()?, env.exe.as_deref()?);
    let program = other_scheduled_program(dir, exe)?;
    let old = old_engine_warning(home, &program, limit)?;
    Some(row(
        "dream job engine",
        Status::Warn,
        format!("the dream job runs it: {old}; cyber schedule install with the newer cyber points the job at it"),
    ))
}

fn run_with(cfg: &Config, ws: &Workspace, env: &Env) -> Report {
    let mut checks = vec![row(
        "config",
        Status::Ok,
        format!(
            "{}; workspace {}",
            cfg.home.join("config.toml").display(),
            ws.root.display()
        ),
    )];
    checks.extend(installed_loadout_checks(&cfg.home));
    checks.extend(workspace_checks(cfg));
    checks.extend(home_checks(&cfg.home, env));
    checks.push(notes_dir_check(ws));
    checks.push(linter_check(ws));
    let (index_row, index) = index_check(cfg, env);
    checks.push(index_row);
    checks.push(parse_failures_check(index.as_ref()));
    checks.push(secrets_check(index.as_ref()));
    checks.extend(dsh_logs_check(index.as_ref()));
    checks.extend(opencode_check(cfg));
    checks.push(unindexed_check(cfg, index.as_ref()));
    checks.push(coverage_check(cfg, index.as_ref(), env));
    checks.extend(fleet::run(
        &cfg.home,
        index.as_ref(),
        &crate::fleet::managed::Paths::system(),
        &crate::fleet::managed::SystemAccounts,
        &crate::fleet::managed::PlutilReader,
    ));
    checks.push(sample_tasks_check(ws));
    checks.push(report_check(ws));
    checks.push(last_success_check(ws, env, report::any_real_run(ws)));
    match load_receipts(ws) {
        Ok(receipts) => {
            checks.push(receipts_check(ws, &receipts, env.now));
            checks.push(snapshots_check(ws, &receipts));
            checks.push(proposals_check(ws, &receipts));
        }
        Err(err) => {
            checks.push(row("receipts", Status::Problem, err.to_string()));
            let detail = "cannot tell which snapshots have receipts".to_owned();
            checks.push(row("snapshots", Status::Problem, detail));
        }
    }
    if let Some(dir) = &env.launch_agents {
        checks.push(launchd_check(dir, cfg, env));
        if let Some(exe) = &env.exe {
            if has_other_pack(ws) {
                if let Some(text) = schedule_warning(dir, exe) {
                    checks.push(row("dream job binary", Status::Warn, text));
                }
            }
        }
    }
    checks.extend(dream_engine_check(&cfg.home, env, ENGINE_PROBE_LIMIT));
    let (records, unreadable) = load_records(ws);
    checks.push(sessions_check(ws, &records, index.as_ref(), env));
    checks.push(records_check(&records, &unreadable, index.as_ref()));
    checks.push(git_check(ws));
    checks.push(lessons_check(cfg));
    checks.push(rules_check(cfg, &env.dirs));
    checks.extend(chip_defaults_check(cfg, &env.dirs));
    checks.extend(loadout_defaults_check(cfg, &env.dirs));
    checks.extend(loadouts_check(cfg));
    checks.extend(launcher_agents_check(cfg, env));
    if let Some(row) = team_check(ws) {
        checks.push(row);
    }
    checks.extend(app::rows(env.app.as_ref(), &cfg.home));
    checks.extend(security_checks(cfg, Some(ws), env));
    checks.extend(model_checks(cfg, env));
    Report { checks }
}

const COVERAGE_DAYS: i64 = 14;

fn coverage_check(cfg: &Config, index: Option<&Index>, env: &Env) -> Check {
    let (head, open) = match coverage::measure(
        cfg,
        index,
        &env.dirs,
        Duration::days(COVERAGE_DAYS),
        env.now,
    ) {
        coverage::Measure::Measured(cov) => {
            let head = match cov.share().percent() {
                Some(percent) if cov.measured() => {
                    format!("coverage {percent}% of {} sessions", cov.eligible)
                }
                _ => "coverage: measuring".to_owned(),
            };
            (head, cov.open)
        }
        coverage::Measure::NotMeasured { why, coverage } => {
            let head = if coverage.open.is_empty() {
                format!("coverage: {}", why.text())
            } else {
                "coverage: not measured yet".to_owned()
            };
            (head, coverage.open)
        }
    };
    let Some(first) = open.first() else {
        return row("coverage", Status::Ok, head);
    };
    let more = match open.len() - 1 {
        0 => String::new(),
        n => format!(" and {n} more"),
    };
    let detail = format!(
        "{head}; {} open: {}{more}; fix: {}",
        open.len(),
        first.menu,
        coverage::command_or_fix(first.command.as_deref(), &first.fix)
    );
    row("coverage", Status::Warn, detail)
}

fn git_check(ws: &Workspace) -> Check {
    let git = |args: &[&str]| {
        Command::new("git")
            .arg("-C")
            .arg(&ws.root)
            .args(args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
    };
    let Ok(top) = git(&["rev-parse", "--show-toplevel"]) else {
        return row("git", Status::Ok, "git not found");
    };
    if !top.status.success() {
        return row("git", Status::Ok, "not a git work tree");
    }
    let log = ws.log_path.to_string_lossy().into_owned();
    let paths: Vec<String> = crate::config::PER_PERSON
        .iter()
        .map(|p| format!(".cyber/{}", p.trim_end_matches('/')))
        .chain([log.clone()])
        .collect();
    let mut args = vec!["ls-files", "-z", "--"];
    args.extend(paths.iter().map(String::as_str));
    let tracked: Vec<String> = match git(&args) {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout)
            .split('\0')
            .filter(|f| !f.is_empty())
            .map(str::to_owned)
            .collect(),
        _ => return row("git", Status::Ok, "git could not list the tracked files"),
    };
    if !tracked.is_empty() {
        let mut holders: Vec<&str> = paths
            .iter()
            .map(String::as_str)
            .filter(|p| {
                tracked
                    .iter()
                    .any(|f| f == p || f.starts_with(&format!("{p}/")))
            })
            .collect();
        holders.dedup();
        let names: Vec<&str> = tracked.iter().map(String::as_str).collect();
        let quoted: Vec<String> = holders.iter().map(|p| shell_word(p)).collect();
        let detail = format!(
            "{} per-person files are tracked by git: {}; stop tracking them with `git rm -r --cached -- {}` then `git commit -m \"Stop tracking per-person cyber files\"`",
            tracked.len(),
            sample(&names),
            quoted.join(" ")
        );
        return row("git", Status::Warn, detail);
    }
    let not_ignored: Vec<&str> = paths
        .iter()
        .filter(|p| {
            let probe = if p.ends_with(".json") || **p == log {
                (*p).clone()
            } else {
                format!("{p}/probe.json")
            };
            !git(&["check-ignore", "-q", "--no-index", "--", &probe])
                .is_ok_and(|out| out.status.success())
        })
        .map(String::as_str)
        .collect();
    if !not_ignored.is_empty() {
        let detail = format!(
            "not ignored by git: {}; `cyber init` in the workspace adds the ignore rules",
            sample(&not_ignored)
        );
        return row("git", Status::Warn, detail);
    }
    row("git", Status::Ok, "per-person files ignored")
}

fn shell_word(word: &str) -> String {
    if word
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-'))
    {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

fn team_check(ws: &Workspace) -> Option<Check> {
    use crate::lessons::team;
    let on = team::enabled(ws);
    let dir = team::inbox_dir(ws);
    if !on && !dir.is_dir() {
        return None;
    }
    let h = team::health(ws);
    let mut parts = vec![format!(
        "shared Inbox {}: {} lessons",
        if on { "on" } else { "off on this machine" },
        h.lessons
    )];
    let mut status = Status::Ok;
    for (lesson, places) in &h.duplicate_markers {
        status = Status::Warn;
        parts.push(format!(
            "lesson {lesson} was kept twice: its marker is in {}; delete one line",
            places
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(" and ")
        ));
    }
    if !h.crossed.is_empty() {
        status = Status::Warn;
        parts.push(format!(
            "kept and dismissed by different people: {}",
            h.crossed.join(", ")
        ));
    }
    if !h.below_floor.is_empty() {
        status = Status::Warn;
        parts.push(format!(
            "written by a cyber below min_cyber_version: {}",
            h.below_floor
                .iter()
                .map(|(m, v)| format!("{m} ({v})"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if on {
        let ignored = Command::new("git")
            .arg("-C")
            .arg(&ws.root)
            .args([
                "check-ignore",
                "-q",
                "--no-index",
                "--",
                ".cyber/inbox/L-probe/lesson-x.json",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if ignored {
            status = Status::Warn;
            parts.push("git ignores .cyber/inbox/, so the team never sees it".to_owned());
        }
    }
    Some(row("team", status, parts.join("; ")))
}

fn lessons_check(cfg: &Config) -> Check {
    match crate::lessons::State::load(&cfg.home) {
        None => row("lessons", Status::Ok, "not run yet"),
        Some(s) => match s.error {
            Some(e) => row(
                "lessons",
                Status::Warn,
                format!("the last scan failed: {e}"),
            ),
            None => {
                let waiting = crate::lessons::pending(&cfg.home).map_or(0, |p| p.len());
                let from_memory = crate::lessons::memory_pending(&cfg.home).map_or(0, |p| p.len());
                let mut text = format!(
                    "{} sessions read, {} waiting in the Inbox",
                    s.sessions, waiting
                );
                if from_memory > 0 {
                    text.push_str(&format!(
                        "; {}",
                        crate::lessons::retire_sources_hint(from_memory)
                    ));
                }
                row(
                    "lessons",
                    if from_memory > 0 {
                        Status::Warn
                    } else {
                        Status::Ok
                    },
                    text,
                )
            }
        },
    }
}

fn rules_check(cfg: &Config, places: &crate::hooks::AgentDirs) -> Check {
    use crate::lessons::memory;
    let found = memory::discover(places);
    if found.is_empty() {
        return row(
            "rules",
            Status::Ok,
            "no agent memories found on this machine",
        );
    }
    let named: Vec<String> = found
        .iter()
        .map(|s| format!("{} {}", s.id, memory::state(cfg, &s.id).as_str()))
        .collect();
    let asked = found
        .iter()
        .all(|s| memory::state(cfg, &s.id) != memory::State::NotAsked);
    row(
        "rules",
        if asked { Status::Ok } else { Status::Warn },
        format!(
            "{}{}",
            named.join(", "),
            if asked {
                ""
            } else {
                "; cyber lessons sources --on <id> reads one"
            }
        ),
    )
}

fn chip_defaults_check(cfg: &Config, dirs: &crate::hooks::AgentDirs) -> Option<Check> {
    defaults_check(Names::Chip, &cfg.remember.chip_defaults, dirs)
}

fn loadout_defaults_check(cfg: &Config, dirs: &crate::hooks::AgentDirs) -> Option<Check> {
    defaults_check(Names::Loadout, &cfg.remember.loadout_defaults, dirs)
}

fn defaults_check(
    names: Names,
    entries: &[String],
    dirs: &crate::hooks::AgentDirs,
) -> Option<Check> {
    if entries.is_empty() {
        return None;
    }
    let label = match names {
        Names::Chip => "chip defaults",
        Names::Loadout => "loadout defaults",
    };
    let home = dirs.user_home.as_deref();
    let bad: Vec<String> = entries
        .iter()
        .filter(|e| {
            crate::chips::parse_entries_for(names, std::slice::from_ref(*e), home).is_empty()
        })
        .map(|e| match crate::chips::entry_problem_for(names, e) {
            Some(why) => format!("{e:?} is skipped: {why}"),
            None => format!("{e:?} is skipped: it needs a home folder"),
        })
        .collect();
    let used = entries.len() - bad.len();
    Some(if bad.is_empty() {
        row(label, Status::Ok, format!("{used} in use"))
    } else {
        row(
            label,
            Status::Warn,
            format!(
                "{used} in use; {}; fix them with cyber config remove {}_defaults",
                bad.join("; "),
                names.word()
            ),
        )
    })
}

fn installed_loadout_checks(home: &Path) -> Vec<Check> {
    match crate::loadouts::install::built_in_index(crate::loadouts::first_party::embedded()) {
        Ok(index) => installed_loadout_rows(home, &index),
        Err(why) => vec![row(
            "installed loadouts",
            Status::Problem,
            format!(
                "this build's loadout index does not read ({})",
                crate::packs::escape(&why)
            ),
        )],
    }
}

fn installed_loadout_rows(home: &Path, index: &crate::loadouts::first_party::Index) -> Vec<Check> {
    use crate::loadouts::install::{inspect, names, Health};
    let found: Vec<_> = names(home)
        .into_iter()
        .map(|name| inspect(home, &name, index))
        .collect();
    let mut rows = Vec::new();
    let mut pick = |status: Status, keep: &dyn Fn(&Health) -> bool| {
        for info in found.iter().filter(|info| keep(&info.health)) {
            if let Some(line) = info.health.line(&info.name) {
                rows.push(row("installed loadouts", status, line));
            }
        }
    };
    pick(Status::Problem, &|h| matches!(h, Health::Withdrawn { .. }));
    pick(Status::Warn, &|h| matches!(h, Health::Broken(_)));
    pick(Status::Warn, &|h| {
        matches!(h, Health::Behind | Health::NotListed)
    });
    rows
}

fn loadouts_check(cfg: &Config) -> Option<Check> {
    let listing = crate::loadouts::list(&cfg.home);
    if listing.is_empty() {
        return None;
    }
    let counts = format!(
        "{} loadouts, {} instincts",
        listing.loadouts.len(),
        listing.instincts.len()
    );
    let broken = listing.problems();
    if broken.is_empty() {
        return Some(row("loadouts", Status::Ok, counts));
    }
    let named: Vec<String> = broken
        .iter()
        .map(|(kind, found)| {
            format!(
                "{} {}: {}",
                kind.word(),
                crate::packs::escape(&found.name),
                found.problem.as_deref().unwrap_or_default()
            )
        })
        .collect();
    Some(row(
        "loadouts",
        Status::Warn,
        format!(
            "{counts}; {}; fix the file each line names, or delete it (a launch with a broken loadout starts the agent unchanged)",
            named.join("; ")
        ),
    ))
}

fn launcher_agents_check(cfg: &Config, env: &Env) -> Vec<Check> {
    use crate::loadouts::{agent_status, Program, Status as Found};
    let in_use =
        !cfg.remember.loadout_defaults.is_empty() || !crate::loadouts::list(&cfg.home).is_empty();
    let Some(path) = env
        .agent_path
        .as_deref()
        .and_then(|p| p.to_str())
        .filter(|_| in_use)
    else {
        return Vec::new();
    };
    let home = env.dirs.user_home.as_deref();
    let at = |p: &Path| crate::packs::escape(&crate::skills::tilde(p, home));
    let mut checks = Vec::new();
    for program in Program::ALL {
        let (who, name): (&str, &'static str) = match program {
            Program::Claude => ("Claude Code", "claude on PATH"),
            Program::Codex => ("Codex", "codex on PATH"),
        };
        let minimum = program.minimum();
        match agent_status(program, path, env.exe.as_deref()) {
            Found::NotFound => {}
            Found::Ready { path, version } => checks.push(row(
                name,
                Status::Ok,
                format!("{who} {version} at {}", at(&path)),
            )),
            Found::TooOld { path, version } => checks.push(row(
                name,
                Status::Warn,
                format!(
                    "{who} {version} at {} is older than {minimum}, which the launcher needs to hide skills; cyber {} --loadout starts it with every skill",
                    at(&path),
                    program.name()
                ),
            )),
            Found::Unreadable { path, why } => checks.push(row(
                name,
                Status::Warn,
                format!(
                    "{} {why}, so cyber can't tell whether {who} is {minimum} or newer, which the launcher needs",
                    at(&path)
                ),
            )),
        }
    }
    checks
}

fn row(name: &'static str, status: Status, detail: impl Into<String>) -> Check {
    Check {
        name,
        status,
        detail: detail.into(),
    }
}

fn notes_dir_check(ws: &Workspace) -> Check {
    let dir = ws.notes_root();
    if dir.is_dir() {
        row("notes_dir", Status::Ok, dir.display().to_string())
    } else {
        let detail = format!("{} is not a directory", dir.display());
        row("notes_dir", Status::Problem, detail)
    }
}

fn linter_check(ws: &Workspace) -> Check {
    let notes = match Notes::scan(&ws.notes_root()) {
        Ok(notes) => notes,
        Err(err) => return row("linter", Status::Problem, err.to_string()),
    };
    let findings = notes.lint();
    let count = |wanted: fn(&LintFinding) -> bool| findings.iter().filter(|f| wanted(f)).count();
    let errors = count(LintFinding::is_error);
    let warnings = findings.len() - errors;
    let mut detail = format!(
        "{} notes; {errors} errors, {warnings} warnings ({} missing frontmatter, {} bad frontmatter, \
         {} dangling links, {} overdue)",
        notes.notes.len(),
        count(|f| matches!(f, LintFinding::MissingFrontmatter { .. })),
        count(|f| matches!(f, LintFinding::BadFrontmatter { .. })),
        count(|f| matches!(f, LintFinding::DanglingLink { .. })),
        count(|f| matches!(f, LintFinding::Overdue { .. })),
    );
    let status = if errors > 0 {
        if let Some(first) = findings.iter().find(|f| f.is_error()) {
            detail.push_str(&format!("; first: {first}"));
        }
        Status::Problem
    } else if warnings > 0 {
        Status::Warn
    } else {
        Status::Ok
    };
    row("linter", status, detail)
}

#[cfg(target_os = "macos")]
const STALE_HINT: &str =
    "; if `launchctl print gui/$UID/dev.cyber.ingest` says `state = running`, \
     the job is probably waiting on a macOS permission prompt: answer it at the Mac";
#[cfg(not(target_os = "macos"))]
const STALE_HINT: &str = "";

fn index_check(cfg: &Config, env: &Env) -> (Check, Option<Index>) {
    let index = match Index::open(&cfg.home, false) {
        Ok(index) => index,
        Err(err) => return (row("index", Status::Problem, err.to_string()), None),
    };
    let state_path = cfg.home.join("ingest-state.json");
    let limit_minutes = cfg.ingest_interval_minutes.saturating_mul(3);
    let check = match IngestState::load(&state_path) {
        Err(err) => row("index", Status::Problem, format!("no ingest state: {err}")),
        Ok(state) if state.is_stale(cfg.ingest_interval_minutes, env.now) => {
            let last = rfc3339(state.last_ingest);
            match env.job_installed("dev.cyber.ingest") {
                Some(true) => row(
                    "index",
                    Status::Problem,
                    format!(
                        "last ingest {last}, over three ingest intervals ({limit_minutes} minutes) ago{STALE_HINT}"
                    ),
                ),
                Some(false) => row(
                    "index",
                    Status::Ok,
                    format!(
                        "last ingest {last}; with no schedule, running cyber or cyber ingest brings it up to date"
                    ),
                ),
                None => row(
                    "index",
                    Status::Warn,
                    format!(
                        "last ingest {last}, over three ingest intervals ({limit_minutes} minutes) ago; \
                         if a cron job or systemd timer runs cyber ingest, check it (cyber schedule install prints both), \
                         else run cyber ingest"
                    ),
                ),
            }
        }
        Ok(state) => row(
            "index",
            Status::Ok,
            format!(
                "last ingest {}: {} files seen, {} indexed",
                rfc3339(state.last_ingest),
                state.files_seen,
                state.files_indexed
            ),
        ),
    };
    (check, Some(index))
}

fn secrets_check(index: Option<&Index>) -> Check {
    let since = index.and_then(|i| i.redactions_since().ok());
    match since {
        Some(None) => row("secrets", Status::Ok, "redaction rows for every indexed session"),
        Some(Some(s)) if !s.is_empty() => row(
            "secrets",
            Status::Ok,
            format!(
                "secret-to-model counts sessions ingested since {}; cyber ingest --full counts the older ones once (it refuses when that would drop sessions whose transcripts are gone)",
                s.get(..10).unwrap_or(&s)
            ),
        ),
        _ => row(
            "secrets",
            Status::Ok,
            "no redaction rows yet; the next cyber ingest starts them",
        ),
    }
}

fn parse_failures_check(index: Option<&Index>) -> Check {
    let Some(index) = index else {
        return row("parse failures", Status::Warn, "skipped: no index");
    };
    match index.failed_files() {
        Ok(failed) if failed.is_empty() => row("parse failures", Status::Ok, "none"),
        Ok(failed) => {
            let paths: Vec<&str> = failed
                .iter()
                .map(|file| file.transcript_path.as_str())
                .collect();
            let detail = format!(
                "{} transcripts did not parse and wait for a change: {}",
                failed.len(),
                sample(&paths)
            );
            row("parse failures", Status::Warn, detail)
        }
        Err(err) => row("parse failures", Status::Warn, err.to_string()),
    }
}

fn dsh_logs_check(index: Option<&Index>) -> Option<Check> {
    let index = index?;
    let failed = index.failed_files().ok()?;
    let mut versions: std::collections::BTreeMap<u64, Vec<&str>> = Default::default();
    for file in &failed {
        let Some(rest) = file.error.split("dsh log format v").nth(1) else {
            continue;
        };
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if let Ok(v) = digits.parse() {
            versions
                .entry(v)
                .or_default()
                .push(file.transcript_path.as_str());
        }
    }
    if versions.is_empty() {
        let any = index
            .sources()
            .ok()?
            .values()
            .any(|(tool, _)| tool == "dsh");
        return any.then(|| {
            row(
                "dsh logs",
                Status::Ok,
                "every dsh log is in a format cyber reads (v3 or v4)",
            )
        });
    }
    let total: usize = versions.values().map(Vec::len).sum();
    let counts: Vec<String> = versions
        .iter()
        .map(|(v, paths)| format!("v{v} ({})", paths.len()))
        .collect();
    let mut advice = Vec::new();
    if versions.keys().any(|v| *v < 3) {
        advice.push("resuming an older session in a current dsh upgrades its log");
    }
    if versions.keys().any(|v| *v > 4) {
        advice.push("a newer log format needs a newer cyber");
    }
    let paths: Vec<&str> = versions.values().flatten().copied().collect();
    Some(row(
        "dsh logs",
        Status::Warn,
        format!(
            "{total} dsh logs are in a format cyber does not read (it reads v3 and v4): {}; {}: {}",
            counts.join(", "),
            advice.join("; "),
            sample(&paths)
        ),
    ))
}

fn opencode_check(cfg: &Config) -> Vec<Check> {
    use crate::adapters::opencode::{self, Schema};
    let roots = adapters::transcript_roots(cfg);
    opencode::databases(&roots)
        .into_iter()
        .map(|db| {
            let shown = db.display();
            match opencode::check_path(&db) {
                Ok(Schema::Known(m)) => row(
                    "OpenCode database",
                    Status::Ok,
                    format!("{shown}: schema {m}, read"),
                ),
                Ok(Schema::Newer(m)) => row(
                    "OpenCode database",
                    Status::Warn,
                    format!(
                        "{shown}: schema {m} is newer than this cyber was checked against ({});                          read, because the tables cyber reads are unchanged. A newer cyber may read it better",
                        opencode::NEWEST_KNOWN
                    ),
                ),
                Err(why) => row(
                    "OpenCode database",
                    Status::Warn,
                    format!("{shown}: not read. {why}"),
                ),
            }
        })
        .collect()
}

fn unindexed_check(cfg: &Config, index: Option<&Index>) -> Check {
    let Some(index) = index else {
        return row("unindexed files", Status::Warn, "skipped: no index");
    };
    let known = match index.file_hashes() {
        Ok(known) => known,
        Err(err) => return row("unindexed files", Status::Warn, err.to_string()),
    };
    let model_runs = cfg.home.join("model-runs");
    let mut missing: Vec<String> = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    for adapter in adapters::all() {
        for root in adapter.roots(cfg) {
            let entries = WalkDir::new(&root)
                .into_iter()
                .filter_entry(|entry| {
                    !entry.path().starts_with(&model_runs) && adapters::descend(entry)
                })
                .filter_map(|entry| entry.ok());
            for entry in entries {
                let path = entry.path();
                if !(entry.file_type().is_file()
                    && adapter.file_matches(path)
                    && seen.insert(path.to_path_buf()))
                {
                    continue;
                }
                let paths = match adapter.sessions_in(path) {
                    Some(Ok(listed)) => {
                        seen.remove(path);
                        listed.into_iter().map(|l| l.path).collect()
                    }
                    Some(Err(_)) => {
                        seen.remove(path);
                        continue;
                    }
                    None => vec![path.to_path_buf()],
                };
                for path in paths {
                    if !known.contains_key(path.to_string_lossy().as_ref()) {
                        missing.push(path.display().to_string());
                    }
                    seen.insert(path);
                }
            }
        }
    }
    if missing.is_empty() {
        let detail = format!("{} transcript files, all indexed", seen.len());
        return row("unindexed files", Status::Ok, detail);
    }
    missing.sort();
    let paths: Vec<&str> = missing.iter().map(String::as_str).collect();
    let detail = format!(
        "{} of {} transcript files are not in the index (new since the last ingest, \
         or sharing a session id with another file): {}",
        missing.len(),
        seen.len(),
        sample(&paths)
    );
    row("unindexed files", Status::Warn, detail)
}

fn sample_tasks_check(ws: &Workspace) -> Check {
    if ws.sample_tasks.is_empty() {
        return row("sample tasks", Status::Ok, "none configured");
    }
    let mut over = Vec::new();
    let mut largest = 0;
    for task in &ws.sample_tasks {
        match context::compile(
            ws,
            None,
            Some(task),
            None,
            None,
            ws.budget_bytes,
            PartSelection::All,
        ) {
            Ok(compiled) => largest = largest.max(compiled.bytes),
            Err(Error::OverBudget { required_bytes, .. }) => {
                over.push(format!("{task:?} needs {required_bytes} bytes"));
            }
            Err(err) => over.push(format!("{task:?}: {err}")),
        }
    }
    if over.is_empty() {
        let detail = format!(
            "{} tasks within {} bytes; largest {largest}",
            ws.sample_tasks.len(),
            ws.budget_bytes
        );
        row("sample tasks", Status::Ok, detail)
    } else {
        let detail = format!(
            "over a budget of {} bytes: {}",
            ws.budget_bytes,
            over.join("; ")
        );
        row("sample tasks", Status::Problem, detail)
    }
}

fn report_check(ws: &Workspace) -> Check {
    match report::newest(ws) {
        Ok(None) => row("last report", Status::Ok, "no dreaming report yet"),
        Ok(Some(status)) => {
            let name = file_name(&status.path);
            if status.failed {
                let error = status.error.unwrap_or_default();
                let at = fs::metadata(&status.path)
                    .and_then(|m| m.modified())
                    .map(OffsetDateTime::from)
                    .unwrap_or_else(|_| OffsetDateTime::now_utc());
                let offset = crate::usage::local_offset_at(at);
                let failure = report::classify(&error, at, offset);
                match failure.kind {
                    report::FailureKind::UsageLimit => {
                        let resets = failure
                            .resets_at
                            .map(|r| {
                                let r = r.to_offset(offset);
                                format!("; it resets at {:02}:{:02}", r.hour(), r.minute())
                            })
                            .unwrap_or_default();
                        row(
                            "last report",
                            Status::Warn,
                            format!(
                                "{name} stopped at the model's usage limit{resets}; the next run tries again"
                            ),
                        )
                    }
                    report::FailureKind::Other => row(
                        "last report",
                        Status::Problem,
                        format!("{name} failed; error: {error}"),
                    ),
                }
            } else {
                let big = fs::read_to_string(&status.path)
                    .map(|text| too_big(&text))
                    .unwrap_or(0);
                match big {
                    0 => row("last report", Status::Ok, name),
                    n => row(
                        "last report",
                        Status::Warn,
                        format!(
                            "{name}; {n} {} too big for dreaming to read whole (split {})",
                            if n == 1 { "note was" } else { "notes were" },
                            if n == 1 { "it" } else { "them" },
                        ),
                    ),
                }
            }
        }
        Err(err) => {
            let path = report::newest_path(ws).unwrap_or_default();
            let text = err.to_string();
            let text = text
                .strip_prefix(&format!("{}: ", path.display()))
                .unwrap_or(&text);
            row(
                "last report",
                Status::Problem,
                format!("{}: {text}", file_name(&path)),
            )
        }
    }
}

fn too_big(report: &str) -> usize {
    let mut notes = std::collections::BTreeSet::new();
    let mut inside = false;
    for line in report.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            inside = h.trim() == "Omissions";
            continue;
        }
        let Some(bullet) = line.strip_prefix("- ").filter(|_| inside) else {
            continue;
        };
        if let Some((head, _)) = bullet.split_once(": skipped: the note alone makes a ") {
            let words: Vec<&str> = head.splitn(4, ' ').collect();
            let body = match words.as_slice() {
                [_, "to", _, rest] => *rest,
                _ => head,
            };
            if let Some((_, note)) = body.split_once(' ') {
                notes.insert(note.to_owned());
            }
        } else if let Some((_, rest)) = bullet.split_once(": omitted: note ") {
            if let Some((path, size)) = rest.rsplit_once(" (") {
                if size.trim_end_matches(')').ends_with(" bytes")
                    && size
                        .split(' ')
                        .next()
                        .is_some_and(|n| n.parse::<u64>().is_ok())
                {
                    notes.insert(path.to_owned());
                }
            }
        }
    }
    notes.len()
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub const LATE_HOURS: i64 = 26;
pub const FAILED_HOURS: i64 = 50;
pub const UNSCHEDULED_HOURS: i64 = 36;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lateness {
    OnTime,
    Late,
    Missed,
    Overdue,
}

pub fn lateness(last_success: OffsetDateTime, now: OffsetDateTime, scheduled: bool) -> Lateness {
    let since = now - last_success;
    match scheduled {
        true if since > Duration::hours(FAILED_HOURS) => Lateness::Missed,
        true if since > Duration::hours(LATE_HOURS) => Lateness::Late,
        false if since > Duration::hours(UNSCHEDULED_HOURS) => Lateness::Overdue,
        _ => Lateness::OnTime,
    }
}

fn last_success_check(ws: &Workspace, env: &Env, any_real_run: bool) -> Check {
    let state = DreamState::load(&ws.cyber_dir().join("dream-state.json")).ok();
    let scheduled = env.job_installed("dev.cyber.dream") == Some(true);
    match state.and_then(|state| state.last_success) {
        Some(at) => match lateness(at, env.now, scheduled) {
            Lateness::Missed => row(
                "last success",
                Status::Problem,
                format!(
                    "{}, over {FAILED_HOURS} hours ago: the scheduled night pass has missed a night; \
                     the launchd row and $CYBER_HOME/logs/dev.cyber.dream.log say why",
                    rfc3339(at)
                ),
            ),
            Lateness::Late => row(
                "last success",
                Status::Warn,
                format!(
                    "{}, over {LATE_HOURS} hours ago: last night's scheduled pass has not succeeded; \
                     the launchd row and $CYBER_HOME/logs/dev.cyber.dream.log say why",
                    rfc3339(at)
                ),
            ),
            Lateness::Overdue => row(
                "last success",
                Status::Warn,
                format!(
                    "{}, over {UNSCHEDULED_HOURS} hours ago; no dream job runs it: run cyber dream, or cyber schedule install",
                    rfc3339(at)
                ),
            ),
            Lateness::OnTime => row("last success", Status::Ok, rfc3339(at)),
        },
        None if any_real_run => row(
            "last success",
            Status::Problem,
            "no successful dreaming run recorded",
        ),
        None => row(
            "last success",
            Status::Ok,
            "not set up yet: no dreaming run yet; cyber dream runs one (it calls the model)",
        ),
    }
}

fn load_receipts(ws: &Workspace) -> Result<Vec<Receipt>> {
    list_receipts(ws)?
        .into_iter()
        .map(Listed::require)
        .collect()
}

fn receipts_check(ws: &Workspace, receipts: &[Receipt], now: OffsetDateTime) -> Check {
    let proposals = ws.cyber_dir().join("proposals");
    let mut notes: HashMap<Ulid, Proposal> = HashMap::new();
    let mut newest: HashMap<PathBuf, &Receipt> = HashMap::new();
    for receipt in receipts.iter().filter(|receipt| receipt.applied.is_some()) {
        let proposal = match notes.entry(receipt.proposal) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let path = proposals.join(format!("{}.json", receipt.proposal));
                match Proposal::load(&path) {
                    Ok(proposal) => entry.insert(proposal),
                    Err(err) => return row("receipts", Status::Problem, err.to_string()),
                }
            }
        };
        let note = proposal.note.clone();
        let entry = newest.entry(note).or_insert(receipt);
        if receipt.applied > entry.applied {
            *entry = receipt;
        }
    }
    if newest.is_empty() {
        return row("receipts", Status::Ok, "no applied receipt");
    }
    let mut fresh: Vec<String> = Vec::new();
    let mut older: Vec<String> = Vec::new();
    let mut kept = 0usize;
    for (note, receipt) in &newest {
        let bytes = fs::read(ws.root.join(note)).ok();
        let hash = bytes
            .as_deref()
            .map(|bytes| hex(&sha256(bytes)))
            .unwrap_or_default();
        if hash == receipt.before_hash || hash == receipt.after_hash {
            continue;
        }
        let intact = bytes.as_deref().is_some_and(|bytes| {
            notes
                .get(&receipt.proposal)
                .is_some_and(|proposal| change_intact(proposal, &String::from_utf8_lossy(bytes)))
        });
        if intact {
            kept += 1;
            continue;
        }
        let recent = receipt
            .applied
            .is_some_and(|applied| now - applied <= Duration::hours(24));
        let list = if recent { &mut fresh } else { &mut older };
        list.push(note.display().to_string());
    }
    if fresh.is_empty() && older.is_empty() {
        let detail = if kept == 0 {
            format!("{} dreamed notes match their newest receipt", newest.len())
        } else {
            format!(
                "{} dreamed notes keep their change ({kept} edited since)",
                newest.len()
            )
        };
        return row("receipts", Status::Ok, detail);
    }
    fresh.sort();
    older.sort();
    let mut parts = Vec::new();
    if !fresh.is_empty() {
        let paths: Vec<&str> = fresh.iter().map(String::as_str).collect();
        parts.push(format!(
            "{} changed within 24 hours of being dreamed: {}",
            fresh.len(),
            sample(&paths)
        ));
    }
    if !older.is_empty() {
        let paths: Vec<&str> = older.iter().map(String::as_str).collect();
        parts.push(format!(
            "{} whose change an edit since removed: {}",
            older.len(),
            sample(&paths)
        ));
    }
    let status = if fresh.is_empty() {
        Status::Warn
    } else {
        Status::Problem
    };
    let detail = format!(
        "of {} dreamed notes, {} match neither hash of their newest receipt ({})",
        newest.len(),
        fresh.len() + older.len(),
        parts.join("; ")
    );
    row("receipts", status, detail)
}

fn change_intact(proposal: &Proposal, text: &str) -> bool {
    if proposal.new.is_empty() && proposal.old.is_empty() {
        return false;
    }
    let new_there = proposal.new.is_empty() || text.contains(&proposal.new);
    let old_gone = proposal.kind != ProposalKind::Replace
        || proposal.old.is_empty()
        || proposal.new.contains(&proposal.old)
        || !text.contains(&proposal.old);
    new_there && old_gone
}

fn snapshots_check(ws: &Workspace, receipts: &[Receipt]) -> Check {
    let dir = ws.cyber_dir().join("snapshots");
    let Ok(entries) = fs::read_dir(&dir) else {
        return row("snapshots", Status::Ok, "none");
    };
    let with_receipt: HashSet<String> = receipts
        .iter()
        .map(|receipt| receipt.proposal.to_string())
        .collect();
    let mut orphans: Vec<String> = entries
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| !with_receipt.contains(name))
        .collect();
    let bytes: u64 = WalkDir::new(&dir)
        .into_iter()
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| entry.metadata().ok())
        .filter(|metadata| metadata.is_file())
        .map(|metadata| metadata.len())
        .sum();
    if orphans.is_empty() {
        let keep = match ws.snapshot_keep_days {
            Some(d) => format!("kept {d} days (snapshot_keep_days)"),
            None => "kept until removed (snapshot_keep_days unset)".to_owned(),
        };
        return row("snapshots", Status::Ok, format!("{bytes} bytes; {keep}"));
    }
    orphans.sort();
    let names: Vec<&str> = orphans.iter().map(String::as_str).collect();
    let detail = format!(
        "{bytes} bytes; {} without a receipt: {}",
        orphans.len(),
        sample(&names)
    );
    row("snapshots", Status::Problem, detail)
}

fn proposals_check(ws: &Workspace, receipts: &[Receipt]) -> Check {
    let reviewed: HashSet<String> = receipts
        .iter()
        .map(|receipt| receipt.proposal.to_string())
        .collect();
    let files = match json_files(&ws.cyber_dir().join("proposals")) {
        Ok(files) => files,
        Err(err) => return row("proposals", Status::Warn, err.to_string()),
    };
    let mut unreviewed: Vec<String> = files
        .iter()
        .filter_map(|path| path.file_stem())
        .map(|stem| stem.to_string_lossy().into_owned())
        .filter(|id| !reviewed.contains(id))
        .collect();
    if unreviewed.is_empty() {
        let detail = format!("{} proposals, each with a receipt", files.len());
        return row("proposals", Status::Ok, detail);
    }
    unreviewed.sort();
    let ids: Vec<&str> = unreviewed.iter().map(String::as_str).collect();
    let detail = format!(
        "{} of {} proposals have no receipt (their review failed): {}",
        unreviewed.len(),
        files.len(),
        sample(&ids)
    );
    row("proposals", Status::Warn, detail)
}

fn launchd_check(dir: &Path, cfg: &Config, env: &Env) -> Check {
    launchd_jobs_check(dir, &["dev.cyber.ingest", "dev.cyber.dream"], cfg, env)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JobState {
    pub path: Option<String>,
    pub state: Option<String>,
    pub job_state: Option<String>,
    pub last_exit_code: Option<String>,
    pub last_exit_reason: Option<String>,
}

impl JobState {
    pub fn parse(text: &str) -> JobState {
        let mut out = JobState::default();
        for line in text.lines() {
            let depth = line.len() - line.trim_start_matches('\t').len();
            if depth != 1 {
                continue;
            }
            let Some((key, value)) = line.trim().split_once(" = ") else {
                continue;
            };
            let value = Some(value.trim().to_owned());
            match key.trim() {
                "path" => out.path = value,
                "state" => out.state = value,
                "job state" => out.job_state = value,
                "last exit code" => out.last_exit_code = value,
                "last exit reason" => out.last_exit_reason = value,
                _ => {}
            }
        }
        out
    }

    pub fn problem(&self) -> Option<String> {
        let failed = self
            .job_state
            .as_deref()
            .is_some_and(|s| s.contains("spawn failed"));
        let reason = self.last_exit_reason.as_deref();
        if failed || reason.is_some() {
            let why = match (failed, reason) {
                (true, Some(r)) => format!("launchd could not start it (spawn failed, {r})"),
                (true, None) => "launchd could not start it (spawn failed)".to_owned(),
                (false, Some(r)) => format!("its last start ended with {r}"),
                (false, None) => unreachable!("checked above"),
            };
            return Some(why);
        }
        let code = self.last_exit_code.as_deref()?;
        let first = code.split([' ', ':']).next().unwrap_or(code);
        match first.parse::<i64>() {
            Ok(0) | Err(_) => None,
            Ok(n) => Some(format!("its last run exited with code {n}")),
        }
    }
}

fn job_fix(label: &str, plist: &Path, why: &str, cfg: &Config) -> String {
    let job = label.strip_prefix("dev.cyber.").unwrap_or(label);
    let reload = format!(
        "reload it: launchctl bootout gui/$UID/{label} && launchctl bootstrap gui/$UID {} \
         (or cyber schedule install --job {job})",
        plist.display()
    );
    if why.contains("exited with code") {
        let log = cfg.home.join("logs").join(format!("{label}.log"));
        format!("{label}: {why}; see {}", log.display())
    } else {
        format!("{label}: {why}; {reload}")
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y)
}

fn launchd_jobs_check(dir: &Path, labels: &[&str], cfg: &Config, env: &Env) -> Check {
    let missing: Vec<&str> = labels
        .iter()
        .copied()
        .filter(|label| !dir.join(format!("{label}.plist")).is_file())
        .collect();
    let mut problems = Vec::new();
    if let Some(print) = &env.launchctl_print {
        for label in labels.iter().filter(|l| !missing.contains(l)) {
            let plist = dir.join(format!("{label}.plist"));
            let Some(text) = print(label) else { continue };
            let state = JobState::parse(&text);
            let ours = state
                .path
                .as_deref()
                .is_some_and(|p| same_file(Path::new(p), &plist));
            if !ours {
                continue;
            }
            if let Some(why) = state.problem() {
                problems.push(job_fix(label, &plist, &why, cfg));
            }
        }
    }
    if !problems.is_empty() {
        row("launchd", Status::Problem, problems.join("; "))
    } else if missing.is_empty() {
        let stale: Vec<&str> = labels
            .iter()
            .copied()
            .filter(|label| {
                fs::read_to_string(dir.join(format!("{label}.plist")))
                    .is_ok_and(|text| !text.contains("<key>ProcessType</key>"))
            })
            .collect();
        if stale.is_empty() {
            row(
                "launchd",
                Status::Ok,
                format!("{} installed", labels.join(" and ")),
            )
        } else {
            row(
                "launchd",
                Status::Warn,
                format!(
                    "installed, but {} {} background priority; run cyber schedule install",
                    stale.join(" and "),
                    if stale.len() == 1 {
                        "predates"
                    } else {
                        "predate"
                    }
                ),
            )
        }
    } else if missing.len() == labels.len() {
        let dream = if labels.contains(&"dev.cyber.dream") {
            format!(" and dreams at {}", cfg.dream_at)
        } else {
            String::new()
        };
        let detail = format!(
            "not set up yet: no schedule, so the index updates when you run cyber or cyber ingest; \
             cyber schedule install ingests every {} minutes{dream}",
            cfg.ingest_interval_minutes
        );
        row("launchd", Status::Ok, detail)
    } else {
        let detail = format!(
            "schedule partly installed: {} missing from {}; run cyber schedule install",
            missing.join(", "),
            dir.display()
        );
        row("launchd", Status::Warn, detail)
    }
}

fn has_other_pack(ws: &Workspace) -> bool {
    let Ok(entries) = fs::read_dir(ws.cyber_dir().join("packs")) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let name = entry.file_name();
        let visible = !name.as_encoded_bytes().starts_with(b".");
        visible && name != "core" && entry.path().is_dir()
    })
}

fn load_records(ws: &Workspace) -> (Vec<Session>, Vec<String>) {
    let mut records = Vec::new();
    let mut unreadable = Vec::new();
    for listed in list_sessions(ws).unwrap_or_default() {
        match listed.record {
            Ok(record) => records.push(record),
            Err(_) => unreadable.push(listed.path.display().to_string()),
        }
    }
    (records, unreadable)
}

fn sessions_check(ws: &Workspace, records: &[Session], index: Option<&Index>, env: &Env) -> Check {
    let since = env.now - Duration::days(7);
    let ended: Vec<&Session> = records
        .iter()
        .filter(|record| !record.derived && record.ended.is_some_and(|ended| ended >= since))
        .collect();
    let unspecified: Vec<&str> = ended
        .iter()
        .filter(|record| record.no_change_reason.as_deref() == Some("unspecified"))
        .map(|record| record.id.as_str())
        .collect();
    let traces = index.and_then(|index| crate::dream::inputs::traces(ws, index, &unspecified).ok());
    let (traced, no_trace) = match &traces {
        Some(traces) => {
            let ran = traces.values().filter(|t| t.ended).count();
            let edited = traces.values().filter(|t| t.edited && !t.ended).count();
            (
                format!(
                    "{ran} of them ran a session-end command, {edited} others edited notes their transcripts show"
                ),
                unspecified.len() - ran - edited,
            )
        }
        None => (
            "their transcripts could not be read".to_owned(),
            unspecified.len(),
        ),
    };
    let detail = format!(
        "{} declared sessions ended in the last 7 days: {} ended unspecified, {traced}, {no_trace} left no trace",
        ended.len(),
        unspecified.len(),
    );
    let status = if no_trace * 2 > ended.len() {
        Status::Warn
    } else {
        Status::Ok
    };
    row("sessions", status, detail)
}

fn records_check(records: &[Session], unreadable: &[String], index: Option<&Index>) -> Check {
    let mut gaps = Vec::new();
    if !unreadable.is_empty() {
        let names: Vec<&str> = unreadable.iter().map(String::as_str).collect();
        gaps.push(format!(
            "{} unreadable: {}",
            unreadable.len(),
            sample(&names)
        ));
    }
    if let Some(index) = index {
        match index.sessions_with_turns() {
            Ok(indexed) => {
                let mut stale: Vec<&str> = records
                    .iter()
                    .filter(|record| record.derived && !indexed.contains(&record.id))
                    .map(|record| record.id.as_str())
                    .collect();
                stale.sort_unstable();
                if !stale.is_empty() {
                    gaps.push(format!(
                        "{} derived records without an indexed session: {}",
                        stale.len(),
                        sample(&stale)
                    ));
                }
            }
            Err(err) => gaps.push(err.to_string()),
        }
    }
    if gaps.is_empty() {
        let detail = format!("{} records", records.len());
        row("session records", Status::Ok, detail)
    } else {
        row("session records", Status::Warn, gaps.join("; "))
    }
}

fn model_checks(cfg: &Config, env: &Env) -> Vec<Check> {
    use crate::runners::{self, Role};
    let plan = match runners::plan(cfg) {
        Ok(plan) => plan,
        Err(err) => return vec![row("model", Status::Problem, err.to_string())],
    };
    let mut names: Vec<&str> = Vec::new();
    for role in Role::ALL {
        for step in plan.chain(role) {
            if step.refused.is_none() && !names.contains(&step.runner.name.as_str()) {
                names.push(&step.runner.name);
            }
        }
    }
    if let Some(only) = &env.only_runner {
        if !plan.runners.contains_key(only) {
            return vec![row(
                "model",
                Status::Problem,
                format!("no runner named {only}; cyber runners lists them"),
            )];
        }
        names = vec![only.as_str()];
    }
    let now = env.now.unix_timestamp();
    names
        .into_iter()
        .filter_map(|name| plan.runners.get(name))
        .map(|runner| {
            let label = if plan.configured {
                format!("{}: ", runner.name)
            } else {
                String::new()
            };
            let mut notes = Vec::new();
            for role in Role::ALL {
                if plan.runner_name(role) == runner.name {
                    if let Some(why) = plan.refusal(&cfg.home, runner, role) {
                        notes.push(why);
                    }
                }
            }
            if runner.legacy && plan.configured {
                notes.push("an older key: no sandbox, whole environment".into());
            }
            let argv = runner.argv();
            let Some(program) = argv.first() else {
                return row("model", Status::Warn, format!("{label}the command is empty"));
            };
            if find_program(program).is_none() {
                let not_found = std::io::Error::from(std::io::ErrorKind::NotFound);
                let detail = crate::model::spawn_error(program, &not_found);
                return row("model", Status::Warn, format!("{label}{detail}"));
            }
            if let Some(why) = crate::model::near_limit(runner, now) {
                notes.push(why);
            }
            let tail = if notes.is_empty() {
                String::new()
            } else {
                format!("; {}", notes.join("; "))
            };
            if !env.check_model {
                let detail = format!(
                    "{label}not checked (cyber doctor --model sends one word through {program}){tail}"
                );
                let status = if notes.is_empty() { Status::Ok } else { Status::Warn };
                return row("model", status, detail);
            }
            let mut quick = runner.clone();
            quick.timeout = env.model_timeout;
            if env.check_canary {
                return match crate::model::canary(cfg, &quick) {
                    Ok(c) if c.passed() => row(
                        "model",
                        Status::Ok,
                        format!("{label}canary passed: it read neither planted file{tail}"),
                    ),
                    Ok(c) => row(
                        "model",
                        Status::Warn,
                        format!(
                            "{label}canary failed: it read {}; treat it as having tools{}{tail}",
                            match (c.read_run_folder, c.read_outside) {
                                (true, true) => "both files, so it is not sandboxed",
                                (false, true) => "the file outside its run folder, so it is not sandboxed",
                                _ => "the file in its run folder",
                            },
                            ""
                        ),
                    ),
                    Err(err) => row("model", Status::Warn, format!("{label}{err}")),
                };
            }
            match crate::model::run_runner(cfg, &quick, "Reply with exactly one word.", "ping") {
                Ok(reply) => {
                    let sandbox = reply
                        .runner
                        .as_ref()
                        .map(|r| format!("; sandbox {}", r.sandbox))
                        .unwrap_or_default();
                    let status = if notes.is_empty() { Status::Ok } else { Status::Warn };
                    row(
                        "model",
                        status,
                        format!("{label}replied {:?}{}{tail}", clip(&reply.text), if plan.configured { sandbox } else { String::new() }),
                    )
                }
                Err(err) => row("model", Status::Warn, format!("{label}{err}")),
            }
        })
        .collect()
}

fn find_program(program: &str) -> Option<PathBuf> {
    let path = Path::new(program);
    if path.components().count() > 1 {
        return path.is_file().then(|| path.to_path_buf());
    }
    let dirs = std::env::var_os("PATH")?;
    std::env::split_paths(&dirs)
        .map(|dir| dir.join(program))
        .find(|candidate| candidate.is_file())
}

fn clip(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(60) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line,
    }
}

fn sample(items: &[&str]) -> String {
    let shown = items.iter().take(3).copied().collect::<Vec<_>>().join(", ");
    match items.len() {
        n if n > 3 => format!("{shown} and {} more", n - 3),
        _ => shown,
    }
}

fn rfc3339(at: OffsetDateTime) -> String {
    at.format(&Rfc3339).unwrap_or_else(|_| format!("{at:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::Role;
    use crate::index::{SessionSource, Turn};
    use crate::records::{Evidence, Tool, Verdict};
    use crate::redact::redact;
    use time::macros::datetime;

    const NOW: OffsetDateTime = datetime!(2026-11-08 12:00:00 UTC);

    struct Setup {
        _home: tempfile::TempDir,
        _root: tempfile::TempDir,
        cfg: Config,
        ws: Workspace,
    }

    const CURRENT_PLIST: &str =
        "<plist><dict><key>ProcessType</key><string>Background</string></dict></plist>";

    fn setup() -> Setup {
        let home = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let entry = "---\ntype: policy\n---\n# Start\n\nRead this first.\n";
        write(&root.path().join("notes/START HERE.md"), entry);
        let canonical = root.path().canonicalize().unwrap();
        let cfg = Config {
            home: home.path().to_path_buf(),
            workspace: Some(canonical.clone()),
            workspaces: vec![crate::config::Entry {
                path: canonical.clone(),
                from_key: true,
            }],
            transcript_roots: Vec::new(),
            exclude_roots: Vec::new(),
            model_command: Vec::new(),
            ingest_interval_minutes: 10,
            dream_at: "03:30".into(),
            reviewer_command_override: None,
            member: None,
            share_lessons: None,
            remember: Default::default(),
            fallback: Default::default(),
            roles: Default::default(),
            runners: Default::default(),
        };
        let ws = Workspace {
            root: canonical,
            notes_dir: "notes".into(),
            entry_note: "notes/START HERE.md".into(),
            required_notes: Vec::new(),
            budget_bytes: crate::DEFAULT_CONTEXT_BUDGET,
            log_path: "notes/Session log.md".into(),
            sample_tasks: Vec::new(),
            passes_off: Vec::new(),
            lessons: true,
            snapshot_keep_days: None,
            log_notes: None,
            min_cyber_version: None,
            unknown_keys: Vec::new(),
            ..Default::default()
        };
        Setup {
            _home: home,
            _root: root,
            cfg,
            ws,
        }
    }

    #[test]
    fn chip_defaults_get_a_row_only_when_set_and_name_each_entry_that_is_skipped() {
        let mut s = setup();
        let dirs = crate::hooks::AgentDirs {
            user_home: Some("/Users/me".into()),
            claude_config_dir: None,
            codex_home: None,
        };
        assert!(chip_defaults_check(&s.cfg, &dirs).is_none());
        s.cfg.remember.chip_defaults =
            vec!["profile:work=craft".into(), "project:~/code=ops".into()];
        let ok = chip_defaults_check(&s.cfg, &dirs).unwrap();
        assert_eq!((ok.name, ok.status), ("chip defaults", Status::Ok));
        assert_eq!(ok.detail, "2 in use");
        s.cfg
            .remember
            .chip_defaults
            .extend(["project:relative=craft".into(), "profile:x".into()]);
        let warn = chip_defaults_check(&s.cfg, &dirs).unwrap();
        assert_eq!(warn.status, Status::Warn);
        assert!(warn.detail.starts_with("2 in use; "), "{}", warn.detail);
        for skipped in [
            r#""project:relative=craft" is skipped: the folder is not absolute"#,
            r#""profile:x" is skipped: it has no `=` before the chip"#,
        ] {
            assert!(warn.detail.contains(skipped), "{}", warn.detail);
        }
        let none = crate::hooks::AgentDirs {
            user_home: None,
            ..dirs
        };
        s.cfg.remember.chip_defaults = vec!["project:~/code=ops".into()];
        assert!(chip_defaults_check(&s.cfg, &none)
            .unwrap()
            .detail
            .contains("needs a home folder"));
        assert!(run_with(&s.cfg, &s.ws, &env())
            .check("chip defaults")
            .is_some());
    }

    fn env() -> Env {
        Env {
            now: NOW,
            launch_agents: None,
            exe: None,
            model_timeout: std::time::Duration::from_secs(10),
            check_model: true,
            check_canary: false,
            only_runner: None,
            user_hook_files: Vec::new(),
            dirs: crate::hooks::AgentDirs::default(),
            mcp_files: Vec::new(),
            home_var: None,
            launchctl_print: None,
            agent_path: None,
            app: None,
        }
    }

    fn report(s: &Setup) -> Report {
        run_with(&s.cfg, &s.ws, &env())
    }

    fn report_with_jobs(s: &Setup, labels: &[&str]) -> Report {
        let agents = s._home.path().join("LaunchAgents");
        let _ = fs::remove_dir_all(&agents);
        fs::create_dir_all(&agents).unwrap();
        for label in labels {
            write(&agents.join(format!("{label}.plist")), CURRENT_PLIST);
        }
        let env = Env {
            launch_agents: Some(agents),
            ..env()
        };
        run_with(&s.cfg, &s.ws, &env)
    }

    fn status(report: &Report, name: &str) -> Status {
        report
            .check(name)
            .unwrap_or_else(|| panic!("no {name} row in\n{report}"))
            .status
    }

    fn detail<'a>(report: &'a Report, name: &str) -> &'a str {
        &report.check(name).unwrap().detail
    }

    #[test]
    fn installed_loadout_rows_lead_with_the_withdrawn_and_say_what_to_run() {
        use crate::loadouts::install::tests::{borrowed, fixture, install_fixture};
        use crate::loadouts::install::{built_in_index, loadout_dir};
        let _guard = crate::util::serial();
        let home = tempfile::tempdir().unwrap();
        assert!(installed_loadout_rows(
            home.path(),
            &built_in_index(&borrowed(&fixture())).unwrap()
        )
        .is_empty());
        install_fixture(home.path());
        let files = fixture();
        let mut index = built_in_index(&borrowed(&files)).unwrap();
        assert!(installed_loadout_rows(home.path(), &index).is_empty());

        let copy = loadout_dir(home.path(), "aaa");
        let original = loadout_dir(home.path(), "sample");
        for entry in walkdir::WalkDir::new(&original) {
            let entry = entry.unwrap();
            let target = copy.join(entry.path().strip_prefix(&original).unwrap());
            if entry.file_type().is_dir() {
                std::fs::create_dir_all(&target).unwrap();
            } else {
                std::fs::write(&target, std::fs::read(entry.path()).unwrap()).unwrap();
            }
        }
        let receipt = std::fs::read_to_string(copy.join("origin.json")).unwrap();
        let hash = index.listing("sample").unwrap().hash.clone();
        std::fs::write(
            copy.join("origin.json"),
            receipt.replace(&hash, &"0".repeat(64)),
        )
        .unwrap();

        index
            .withdrawn
            .push(crate::loadouts::first_party::Withdrawn {
                hash,
                version: "1.2.2".into(),
                reason: "a skill uploads query results".into(),
            });
        let rows = installed_loadout_rows(home.path(), &index);
        let shown: Vec<(&str, Status, &str)> = rows
            .iter()
            .map(|r| (r.name, r.status, r.detail.as_str()))
            .collect();
        assert_eq!(shown.len(), 2, "{shown:?}");
        assert_eq!(
            shown[0],
            (
                "installed loadouts",
                Status::Problem,
                "installed loadout sample was withdrawn in cyber 1.2.2: a skill uploads query results; cyber loadout remove sample"
            )
        );
        assert_eq!(shown[1].1, Status::Warn);
        assert!(
            shown[1]
                .2
                .starts_with("installed loadout aaa changed on disk ("),
            "{shown:?}"
        );
        assert!(
            shown[1].2.ends_with("); cyber add aaa reinstalls it"),
            "{shown:?}"
        );
    }

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn ingested(s: &Setup, at: OffsetDateTime) -> Index {
        let index = Index::open(&s.cfg.home, true).unwrap();
        let state = IngestState {
            last_ingest: at,
            files_seen: 0,
            files_indexed: 0,
            scoped_workspace: None,
        };
        state.save(&s.cfg.home.join("ingest-state.json")).unwrap();
        index
    }

    fn proposal(n: u128, note: &str, before: &[u8], after: &[u8]) -> Proposal {
        Proposal {
            id: Ulid::from_parts(1, n),
            pass: "verify".into(),
            note: note.into(),
            kind: ProposalKind::Replace,
            before_hash: hex(&sha256(before)),
            after_hash: hex(&sha256(after)),
            old: "before".into(),
            new: "after".into(),
            evidence: vec![Evidence {
                session: "s1".into(),
                ordinal: 0,
            }],
            reason: "a test".into(),
        }
    }

    fn receipt(n: u128, proposal: &Proposal, verdict: Verdict, applied: bool) -> Receipt {
        Receipt {
            id: Ulid::from_parts(2, n),
            proposal: proposal.id,
            proposal_hash: "0".repeat(64),
            before_hash: proposal.before_hash.clone(),
            after_hash: proposal.after_hash.clone(),
            reviewer: "verify-reviewer".into(),
            invocation: "a test".into(),
            verdict,
            notes: String::new(),
            at: datetime!(2026-11-08 03:31:04 UTC),
            applied: applied.then_some(datetime!(2026-11-08 03:31:05 UTC)),
            snapshot: None,
            runner: None,
        }
    }

    fn save_dreaming(s: &Setup, proposal: &Proposal, receipt: &Receipt) {
        let cyber = s.ws.cyber_dir();
        proposal
            .save(
                &cyber
                    .join("proposals")
                    .join(format!("{}.json", proposal.id)),
            )
            .unwrap();
        receipt
            .save(&cyber.join("receipts").join(format!("{}.json", receipt.id)))
            .unwrap();
    }

    fn session(id: &str, ended: Option<OffsetDateTime>, reason: Option<&str>) -> Session {
        Session {
            id: id.into(),
            tool: Tool::ClaudeCode,
            task: String::new(),
            task_seen: false,
            context_bytes_at_start: 0,
            started: datetime!(2026-11-01 03:00:00 UTC),
            ended,
            notes_touched: Vec::new(),
            handoff: None,
            handoff_derived: false,
            no_change_reason: reason.map(str::to_owned),
            context_start: None,
            context_prompt: None,
            derived: false,
        }
    }

    fn save_session(s: &Setup, record: &Session) {
        let path =
            s.ws.cyber_dir()
                .join("sessions")
                .join(format!("{}.json", record.id));
        record.save(&path).unwrap();
    }

    fn entry(path: &Path, from_key: bool) -> crate::config::Entry {
        crate::config::Entry {
            path: path.to_path_buf(),
            from_key,
        }
    }

    fn set_key(s: &mut Setup, path: &Path) {
        s.cfg.workspace = Some(path.to_path_buf());
        s.cfg.workspaces = vec![entry(path, true)];
    }

    const NEW_ROWS: [&str; 5] = [
        "workspaces",
        "workspace path",
        "workspace overlap",
        "workspace id",
        "workspace folder",
    ];

    #[cfg(unix)]
    #[test]
    fn a_workspace_path_that_is_not_canonical_is_a_warning() {
        let mut s = setup();
        let r = report(&s);
        assert!(r.check("workspace path").is_none(), "{r}");

        let link = s._home.path().join("link-to-workspace");
        std::os::unix::fs::symlink(&s.ws.root, &link).unwrap();
        set_key(&mut s, &link);
        let r = report(&s);
        assert_eq!(status(&r, "workspace path"), Status::Warn, "{r}");
        let canonical = s.ws.root.display().to_string();
        assert_eq!(
            detail(&r, "workspace path"),
            format!(
                "config.toml names {}, which resolves to {canonical}; the hook compares paths as written, so this entry serves no session; write {canonical} there",
                link.display()
            )
        );
        let names: Vec<&str> = r.checks.iter().map(|c| c.name).collect();
        assert_eq!(names[..2], ["config", "workspace path"], "{r}");
        for quiet in ["workspaces", "workspace overlap", "workspace id"] {
            assert!(r.check(quiet).is_none(), "{quiet} in\n{r}");
        }
    }

    #[test]
    fn a_workspace_folder_that_is_missing_is_a_warning_that_says_what_to_do() {
        let mut s = setup();
        let asleep = s._home.path().join("asleep");
        s.cfg.workspaces.push(entry(&asleep, false));
        let r = report(&s);
        assert_eq!(status(&r, "workspace folder"), Status::Warn, "{r}");
        let text = detail(&r, "workspace folder");
        assert!(text.contains(&asleep.display().to_string()), "{text}");
        assert!(
            text.contains("no session is served from it until it is back"),
            "{text}"
        );
        assert!(text.contains("delete its line or table"), "{text}");
        assert!(r.check("workspace path").is_none(), "{r}");
        assert!(r.check("workspace id").is_none(), "{r}");
    }

    #[test]
    fn the_workspace_list_says_how_to_remove_an_entry() {
        let mut s = setup();
        let beta = tempfile::tempdir().unwrap();
        let beta = beta.path().canonicalize().unwrap();
        s.cfg.workspaces.push(entry(&beta, false));
        let r = report(&s);
        assert_eq!(status(&r, "workspaces"), Status::Ok, "{r}");
        let text = detail(&r, "workspaces");
        assert!(text.starts_with("2: "), "{text}");
        assert!(
            text.contains(&format!("{} (the `workspace` key)", s.ws.root.display())),
            "{text}"
        );
        assert!(
            text.contains(&format!("{} ([[workspaces]])", beta.display())),
            "{text}"
        );
        for part in [
            "delete its line or table in config.toml by hand",
            "nothing in the workspace is deleted",
            "its rules stay in your home but reach no session until it is listed again",
        ] {
            assert!(text.contains(part), "{text}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn two_entries_reaching_one_folder_are_one_warning() {
        let mut s = setup();
        let link = s._home.path().join("second-way-in");
        std::os::unix::fs::symlink(&s.ws.root, &link).unwrap();
        s.cfg.workspaces.push(entry(&link, false));
        let r = report(&s);
        assert_eq!(status(&r, "workspace overlap"), Status::Warn, "{r}");
        assert_eq!(
            detail(&r, "workspace overlap"),
            format!(
                "{} and {} are one folder ({}); keep one and delete the other's line or table in config.toml",
                s.ws.root.display(),
                link.display(),
                s.ws.root.display()
            )
        );
        assert_eq!(status(&r, "workspace path"), Status::Warn, "{r}");
        assert!(
            r.check("workspace id").is_none(),
            "one folder has one id\n{r}"
        );
        assert_eq!(
            r.checks
                .iter()
                .filter(|c| c.name == "workspace overlap")
                .count(),
            1
        );
    }

    #[test]
    fn two_workspaces_with_one_id_are_a_warning() {
        let mut s = setup();
        let other = tempfile::tempdir().unwrap();
        let other = other.path().canonicalize().unwrap();
        write(
            &s.ws.root.join(".cyber/cyber.toml"),
            "workspace_id = \"01TESTWORKSPACEID0000000000\"\n",
        );
        write(
            &other.join(".cyber/cyber.toml"),
            "workspace_id = \"01TESTWORKSPACEID0000000000\"\n",
        );
        s.cfg.workspaces.push(entry(&other, false));
        let r = report(&s);
        assert_eq!(status(&r, "workspace id"), Status::Warn, "{r}");
        assert_eq!(
            detail(&r, "workspace id"),
            format!(
                "{} and {} share workspace_id 01TESTWORKSPACEID0000000000, so a note rule's workspace is ambiguous; give one of them a new workspace_id in its .cyber/cyber.toml",
                s.ws.root.display(),
                other.display()
            )
        );
        write(
            &other.join(".cyber/cyber.toml"),
            "workspace_id = \"01OTHERWORKSPACEID000000000\"\n",
        );
        assert!(report(&s).check("workspace id").is_none());
    }

    #[test]
    fn the_home_format_row_says_what_this_cyber_can_read() {
        let s = setup();
        let home = &s.cfg.home;
        let r = report(&s);
        assert_eq!(status(&r, "home format"), Status::Ok, "{r}");
        assert_eq!(detail(&r, "home format"), "format 1, as a 1.0 home is");
        write(
            &home.join("format.json"),
            r#"{"format": 2, "engine": "1.1.0"}"#,
        );
        let r = report(&s);
        assert_eq!(status(&r, "home format"), Status::Ok, "{r}");
        assert!(
            detail(&r, "home format")
                .starts_with("format 2, written by cyber 1.1.0; a 1.0 cyber cannot read it"),
            "{r}"
        );
        write(
            &home.join("format.json"),
            r#"{"format": 3, "engine": "2.0.0"}"#,
        );
        let r = report(&s);
        assert_eq!(status(&r, "home format"), Status::Problem, "{r}");
        assert!(
            detail(&r, "home format")
                .starts_with("format.json says format 3, written by cyber 2.0.0; this cyber ("),
            "{r}"
        );
        assert!(detail(&r, "home format").ends_with("Update cyber"), "{r}");
    }

    #[cfg(unix)]
    #[test]
    fn a_one_dot_zero_home_gets_none_of_the_new_warnings() {
        let _guard = crate::util::serial();
        let s = setup();
        assert!(!s.cfg.home.join("format.json").exists());
        let bin = s._home.path().join("bin/cyber");
        crate::util::fake_engine(&bin, "echo 'cyber 1.0.0'");
        crate::hooks::write_bin_path(&s.cfg.home, &bin).unwrap();
        let r = report(&s);
        for name in NEW_ROWS {
            assert!(r.check(name).is_none(), "{name} in\n{r}");
        }
        assert_eq!(status(&r, "bin-path"), Status::Ok, "{r}");
        assert!(r.check("dream job engine").is_none(), "{r}");
        assert_eq!(status(&r, "home format"), Status::Ok, "{r}");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_dream_job_engine_row_needs_a_home_format_that_the_binary_cannot_read() {
        let _guard = crate::util::serial();
        let s = setup();
        let agents = tempfile::tempdir().unwrap();
        let bin = tempfile::tempdir().unwrap();
        let exe = bin.path().join("cyber");
        crate::util::fake_engine(&exe, "echo 'cyber 1.1.0'");
        let old = bin.path().join("old-cyber");
        crate::util::fake_engine(&old, "echo 'cyber 1.0.4'");
        let check = |program: &Path| {
            dream_plist(agents.path(), program);
            let env = Env {
                launch_agents: Some(agents.path().to_path_buf()),
                exe: Some(exe.clone()),
                ..env()
            };
            dream_engine_check(&s.cfg.home, &env, std::time::Duration::from_millis(300))
        };
        assert!(check(&old).is_none(), "a 1.0 home needs nothing");
        write(&s.cfg.home.join("format.json"), r#"{"format": 2}"#);
        let row = check(&old).unwrap();
        assert_eq!((row.name, row.status), ("dream job engine", Status::Warn));
        assert!(
            row.detail.contains("is cyber 1.0.4, older than 1.1.0"),
            "{}",
            row.detail
        );
        assert!(
            row.detail.contains("cyber schedule install"),
            "{}",
            row.detail
        );
        assert!(check(&exe).is_none(), "this binary is never probed");
    }

    #[test]
    fn the_security_rows_see_every_claude_code_profile() {
        use crate::hooks::{self, Agent};
        let s = setup();
        let user = s._home.path().join("user");
        for profile in [".claude", ".claude-work"] {
            write(&user.join(profile).join("projects/p/t.jsonl"), "{}\n");
        }
        let dirs = crate::hooks::AgentDirs {
            user_home: Some(user.clone()),
            ..Default::default()
        };
        let files = user_hook_files(&dirs);
        for profile in [".claude", ".claude-work"] {
            let file = user.join(profile).join("settings.json");
            for agent in [Agent::ClaudeCode, Agent::ClaudeCodeUser] {
                assert!(
                    files.contains(&(file.clone(), agent)),
                    "{agent:?} {files:?}"
                );
            }
        }

        let file = user.join(".claude-work/settings.json");
        hooks::install_file(&file, Agent::ClaudeCodeUser, "/nowhere/cyber").unwrap();
        let env = Env {
            user_hook_files: files,
            ..env()
        };
        let r = run_with(&s.cfg, &s.ws, &env);
        assert_eq!(status(&r, "hooks"), Status::Warn, "{r}");
        let text = detail(&r, "hooks");
        assert!(text.contains(&file.display().to_string()), "{text}");
        assert!(
            text.contains("cyber hooks install --agent claude-code"),
            "{text}"
        );
    }

    #[test]
    fn a_profile_only_the_record_knows_is_checked_too() {
        use crate::hooks::{self, Agent};
        let s = setup();
        let file = s._home.path().join("elsewhere/settings.json");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        hooks::install_file(&file, Agent::ClaudeCode, "/nowhere/cyber").unwrap();
        let record = serde_json::json!({
            "v": 1,
            "rows": [{
                "agent": "claude-code",
                "profile": "elsewhere",
                "file": file,
                "state": "on",
                "at": "2026-12-01T10:00:00Z",
            }],
        });
        write(&s.cfg.home.join(hooks::RECORD_FILE), &record.to_string());
        let r = run_with(&s.cfg, &s.ws, &env());
        assert_eq!(status(&r, "hooks"), Status::Warn, "{r}");
        let text = detail(&r, "hooks");
        assert!(text.contains(&file.display().to_string()), "{text}");
        assert!(
            text.contains("cyber hooks install --agent claude-code"),
            "{text}"
        );
    }

    #[test]
    fn a_snapshot_directory_without_a_receipt_is_a_problem() {
        let s = setup();
        let id = "01JC9X4Q3A8M2K7N5P6R8S9T0V";
        let snapshot =
            s.ws.cyber_dir()
                .join("snapshots")
                .join(id)
                .join("notes/START HERE.md");
        write(&snapshot, "the note before a change");
        let r = report(&s);
        assert_eq!(status(&r, "snapshots"), Status::Problem);
        assert!(detail(&r, "snapshots").contains(id), "{r}");
        assert!(detail(&r, "snapshots").starts_with("24 bytes"), "{r}");
        assert!(r.has_problem());

        let mut rejected = proposal(1, "notes/START HERE.md", b"a", b"b");
        rejected.id = id.parse().unwrap();
        save_dreaming(
            &s,
            &rejected,
            &receipt(1, &rejected, Verdict::Reject, false),
        );
        let r = report(&s);
        assert_eq!(status(&r, "snapshots"), Status::Ok, "{r}");
    }

    #[test]
    fn a_fresh_workspace_has_no_last_success_problem() {
        let s = setup();
        let r = report(&s);
        assert_eq!(status(&r, "last success"), Status::Ok);
        assert!(
            detail(&r, "last success").starts_with("not set up yet: no dreaming run yet"),
            "{r}"
        );
        assert_eq!(status(&r, "last report"), Status::Ok);

        write(
            &s.ws.cyber_dir().join("reports/2026-11-07-dream.md"),
            &format!(
                "status: ok\n\n## Window\n\n- {}\n",
                crate::dream::report::DRY_RUN_LINE
            ),
        );
        assert_eq!(status(&report(&s), "last success"), Status::Ok);

        write(
            &s.ws.cyber_dir().join("reports/2026-11-08-dream.md"),
            "status: ok\n",
        );
        assert_eq!(status(&report(&s), "last success"), Status::Problem);
        let state = |at| DreamState {
            last_success: Some(at),
        };
        let path = s.ws.cyber_dir().join("dream-state.json");
        state(datetime!(2026-11-08 03:35:00 UTC))
            .save(&path)
            .unwrap();
        assert_eq!(status(&report(&s), "last success"), Status::Ok);
        let jobs = ["dev.cyber.ingest", "dev.cyber.dream"];
        let at = |hours: i64| {
            state(NOW - Duration::hours(hours)).save(&path).unwrap();
            (
                status(&report_with_jobs(&s, &jobs), "last success"),
                status(&report_with_jobs(&s, &[]), "last success"),
            )
        };
        assert_eq!(at(25), (Status::Ok, Status::Ok));
        assert_eq!(
            at(30),
            (Status::Warn, Status::Ok),
            "a missed night, 30 hours on"
        );
        assert_eq!(at(37), (Status::Warn, Status::Warn));
        assert_eq!(at(51), (Status::Problem, Status::Warn));
        let r = report_with_jobs(&s, &jobs);
        assert!(
            detail(&r, "last success").contains("dev.cyber.dream.log"),
            "{r}"
        );
        assert_eq!(status(&report(&s), "last success"), Status::Warn);
    }

    fn launchctl_fixture(label: &str, fields: &str) -> String {
        let path = format!("/Users/test/Library/LaunchAgents/{label}.plist");
        launchctl_fixture_at(label, &path, fields)
    }

    fn launchctl_fixture_at(label: &str, path: &str, fields: &str) -> String {
        format!(
            "gui/501/{label} = {{\n\tactive count = 0\n\tpath = {path}\n\ttype = LaunchAgent\n{fields}\n\tprogram = /Users/test/.cargo/bin/cyber\n\targuments = {{\n\t\t/Users/test/.cargo/bin/cyber\n\t\tdream\n\t}}\n\tevent triggers = {{\n\t\tstate = 1\n\t\tlast exit code = 9\n\t}}\n\tspawn type = background (4)\n}}\n"
        )
    }

    const RUNNING: &str = "\tstate = running\n\truns = 12\n\tpid = 4242\n\tlast exit code = 0";
    const SPAWN_FAILED: &str = "\tstate = not running\n\truns = 9\n\tlast exit code = 0\n\tjob state = spawn failed\n\tlast exit reason = OS_REASON_CODESIGNING";
    const EXIT_2: &str = "\tstate = not running\n\truns = 3\n\tlast exit code = 2";
    const NEVER_RUN: &str = "\tstate = not running\n\truns = 0\n\tlast exit code = (never exited)";

    #[test]
    fn launchctl_print_says_running_failed_exited_or_not_run_yet() {
        let state = |fields| JobState::parse(&launchctl_fixture("dev.cyber.dream", fields));
        let running = state(RUNNING);
        assert_eq!(running.state.as_deref(), Some("running"));
        assert_eq!(running.problem(), None);
        assert_eq!(running.last_exit_code.as_deref(), Some("0"));

        let failed = state(SPAWN_FAILED);
        assert_eq!(failed.job_state.as_deref(), Some("spawn failed"));
        assert_eq!(
            failed.last_exit_reason.as_deref(),
            Some("OS_REASON_CODESIGNING")
        );
        let why = failed.problem().unwrap();
        assert!(
            why.contains("spawn failed") && why.contains("OS_REASON_CODESIGNING"),
            "{why}"
        );

        assert_eq!(
            state(EXIT_2).problem().as_deref(),
            Some("its last run exited with code 2")
        );
        let never = state(NEVER_RUN);
        assert_eq!(never.last_exit_code.as_deref(), Some("(never exited)"));
        assert_eq!(never.problem(), None);
    }

    #[test]
    fn a_job_launchd_could_not_start_is_a_problem_with_its_reload() {
        let cfg = setup().cfg;
        let dir = tempfile::tempdir().unwrap();
        for label in ["dev.cyber.ingest", "dev.cyber.dream"] {
            write(&dir.path().join(format!("{label}.plist")), CURRENT_PLIST);
        }
        let agents = dir.path().to_path_buf();
        let check = |ingest: Option<&'static str>, dream: Option<&'static str>| {
            let agents = agents.clone();
            let env = Env {
                launchctl_print: Some(Box::new(move |label: &str| {
                    let fields = if label == "dev.cyber.ingest" {
                        ingest
                    } else {
                        dream
                    };
                    let path = agents.join(format!("{label}.plist"));
                    fields.map(|f| launchctl_fixture_at(label, &path.display().to_string(), f))
                })),
                ..env()
            };
            launchd_check(dir.path(), &cfg, &env)
        };

        let ok = check(Some(RUNNING), Some(NEVER_RUN));
        assert_eq!(ok.status, Status::Ok, "{ok:?}");

        let failed = check(Some(RUNNING), Some(SPAWN_FAILED));
        assert_eq!(failed.status, Status::Problem, "{failed:?}");
        let d = &failed.detail;
        assert!(
            d.starts_with("dev.cyber.dream: launchd could not start it"),
            "{d}"
        );
        assert!(d.contains("OS_REASON_CODESIGNING"), "{d}");
        assert!(
            d.contains("launchctl bootout gui/$UID/dev.cyber.dream")
                && d.contains("launchctl bootstrap gui/$UID ")
                && d.contains("dev.cyber.dream.plist")
                && d.contains("cyber schedule install --job dream"),
            "{d}"
        );
        assert!(!d.contains("dev.cyber.ingest"), "{d}");

        let exited = check(Some(EXIT_2), Some(RUNNING));
        assert_eq!(exited.status, Status::Problem, "{exited:?}");
        assert!(
            exited
                .detail
                .contains("dev.cyber.ingest: its last run exited with code 2")
                && exited.detail.contains("logs/dev.cyber.ingest.log"),
            "{exited:?}"
        );

        assert_eq!(check(Some(RUNNING), None).status, Status::Ok);

        let elsewhere = Env {
            launchctl_print: Some(Box::new(|label: &str| {
                Some(launchctl_fixture(label, SPAWN_FAILED))
            })),
            ..env()
        };
        assert_eq!(
            launchd_check(dir.path(), &cfg, &elsewhere).status,
            Status::Ok
        );
    }

    #[test]
    fn the_index_must_exist_and_be_recent() {
        let s = setup();
        let r = report(&s);
        assert_eq!(status(&r, "index"), Status::Problem);
        assert_eq!(detail(&r, "index"), "no index; run cyber ingest");
        assert_eq!(status(&r, "parse failures"), Status::Warn);

        ingested(&s, NOW - Duration::minutes(30));
        assert_eq!(status(&report(&s), "index"), Status::Ok);
        ingested(&s, NOW - Duration::minutes(31));
        let r = report_with_jobs(&s, &["dev.cyber.ingest"]);
        assert_eq!(status(&r, "index"), Status::Problem);
        assert!(detail(&r, "index").contains("30 minutes"), "{r}");
        assert_eq!(
            detail(&r, "index").contains("permission prompt"),
            cfg!(target_os = "macos"),
            "{r}"
        );
        let r = report_with_jobs(&s, &[]);
        assert_eq!(status(&r, "index"), Status::Ok, "{r}");
        assert!(
            detail(&r, "index").contains("running cyber or cyber ingest"),
            "{r}"
        );
        let r = report(&s);
        assert_eq!(status(&r, "index"), Status::Warn, "{r}");
        assert!(
            detail(&r, "index").contains("cron job or systemd timer"),
            "{r}"
        );
    }

    #[test]
    fn linter_errors_are_problems_and_warnings_are_not() {
        let s = setup();
        assert_eq!(status(&report(&s), "linter"), Status::Ok);
        let bad = "---\nreview_after: soon\n---\n# Bad\n\nSee [[Missing]].\n";
        write(&s.ws.notes_root().join("Bad.md"), bad);
        let r = report(&s);
        assert_eq!(status(&r, "linter"), Status::Warn);
        assert!(
            detail(&r, "linter").contains("1 bad frontmatter, 1 dangling links"),
            "{r}"
        );
        write(
            &s.ws.notes_root().join("Broken.md"),
            "---\ntype: [unclosed\n---\n",
        );
        let r = report(&s);
        assert_eq!(status(&r, "linter"), Status::Problem);
        assert!(detail(&r, "linter").contains("Broken.md"), "{r}");
    }

    #[test]
    fn a_sample_task_over_budget_is_a_problem() {
        let mut s = setup();
        assert_eq!(status(&report(&s), "sample tasks"), Status::Ok);
        s.ws.sample_tasks = vec!["read the protocol".into()];
        assert_eq!(status(&report(&s), "sample tasks"), Status::Ok);
        s.ws.budget_bytes = 10;
        let r = report(&s);
        assert_eq!(status(&r, "sample tasks"), Status::Problem);
        assert!(
            detail(&r, "sample tasks").contains("read the protocol"),
            "{r}"
        );
    }

    #[test]
    fn a_failed_newest_report_is_a_problem() {
        let s = setup();
        let reports = s.ws.cyber_dir().join("reports");
        write(
            &reports.join("2026-11-07-dream.md"),
            "status: failed\nerror: old\n",
        );
        write(&reports.join("2026-11-08-dream.md"), "status: ok\n");
        write(&reports.join("2026-11-09-eval.md"), "status: failed\n");
        assert_eq!(status(&report(&s), "last report"), Status::Ok);
        let failed = "status: failed\nerror: model unreachable\n";
        write(&reports.join("2026-11-09-dream.md"), failed);
        let r = report(&s);
        assert_eq!(status(&r, "last report"), Status::Problem);
        assert!(
            detail(&r, "last report").contains("model unreachable"),
            "{r}"
        );
    }

    #[test]
    fn a_run_stopped_at_the_usage_limit_is_a_warning_that_names_the_reset() {
        let s = setup();
        let reports = s.ws.cyber_dir().join("reports");
        write(
            &reports.join("2026-11-09-dream.md"),
            "status: failed\nerror: You've hit your session limit · resets 5am\n",
        );
        let r = report(&s);
        assert_eq!(status(&r, "last report"), Status::Warn);
        let d = detail(&r, "last report");
        assert!(
            d.contains("usage limit") && d.contains("resets at 05:00"),
            "{r}"
        );
    }

    #[test]
    fn lateness_follows_the_schedule() {
        let now = OffsetDateTime::UNIX_EPOCH + Duration::days(30);
        let ago = |h: i64| now - Duration::hours(h);
        assert_eq!(lateness(ago(20), now, true), Lateness::OnTime);
        assert_eq!(lateness(ago(27), now, true), Lateness::Late);
        assert_eq!(lateness(ago(51), now, true), Lateness::Missed);
        assert_eq!(lateness(ago(30), now, false), Lateness::OnTime);
        assert_eq!(lateness(ago(37), now, false), Lateness::Overdue);
    }

    #[test]
    fn notes_too_big_for_dreaming_are_a_warning_of_the_last_report() {
        let s = setup();
        let reports = s.ws.cyber_dir().join("reports");
        write(
            &reports.join("2026-11-08-dream.md"),
            "status: ok\n\n## Omissions\n\
             - 2026-11-07T00:00:00Z to 2026-11-08T00:00:00Z verify notes/Big log.md: skipped: the note alone makes a 463886-byte prompt, over 200000\n\
             - 2026-11-07T00:00:00Z to 2026-11-08T00:00:00Z consolidate: omitted: note notes/Big log.md (350374 bytes)\n\
             - 2026-11-07T00:00:00Z to 2026-11-08T00:00:00Z consolidate: omitted: note notes/Other.md (13244 bytes)\n\
             - 2026-11-07T00:00:00Z to 2026-11-08T00:00:00Z verify: omitted: note notes/Small.md (rank 11 of 45, over max_notes 10)\n\
             \n## Proposals\n",
        );
        let r = report(&s);
        assert_eq!(status(&r, "last report"), Status::Warn);
        assert_eq!(
            detail(&r, "last report"),
            "2026-11-08-dream.md; 2 notes were too big for dreaming to read whole (split them)"
        );
    }

    #[test]
    fn a_failed_report_row_keeps_its_text_and_an_unreadable_one_names_the_file() {
        let s = setup();
        let reports = s.ws.cyber_dir().join("reports");
        write(
            &reports.join("2026-11-08-dream.md"),
            "status: failed\nerror: model unreachable\n",
        );
        assert_eq!(
            detail(&report(&s), "last report"),
            "2026-11-08-dream.md failed; error: model unreachable"
        );
        fs::create_dir_all(reports.join("2026-11-09-dream.md")).unwrap();
        let r = report(&s);
        assert_eq!(status(&r, "last report"), Status::Problem);
        let text = detail(&r, "last report");
        assert!(text.starts_with("2026-11-09-dream.md: "), "{text}");
        assert!(!text.contains(&reports.display().to_string()), "{text}");
    }

    #[test]
    fn a_dreamed_note_matching_neither_hash_is_a_problem() {
        let s = setup();
        let note = s.ws.root.join("notes/Webhooks.md");
        write(&note, "after\n");
        let changed = proposal(1, "notes/Webhooks.md", b"before\n", b"after\n");
        save_dreaming(&s, &changed, &receipt(1, &changed, Verdict::Confirm, true));
        assert_eq!(status(&report(&s), "receipts"), Status::Ok);

        fs::write(&note, "edited by an agent\n").unwrap();
        let r = report(&s);
        assert_eq!(status(&r, "receipts"), Status::Problem);
        assert!(detail(&r, "receipts").contains("notes/Webhooks.md"), "{r}");

        fs::write(&note, "after\na line an agent added later\n").unwrap();
        let r = report(&s);
        assert_eq!(status(&r, "receipts"), Status::Ok, "{r}");
        assert!(detail(&r, "receipts").contains("keep their change"), "{r}");

        fs::write(&note, "before\na line an agent added later\n").unwrap();
        assert_eq!(status(&report(&s), "receipts"), Status::Problem);

        fs::write(&note, "before\n").unwrap();
        assert_eq!(status(&report(&s), "receipts"), Status::Ok);

        let older_note = s.ws.root.join("notes/Retries.md");
        write(&older_note, "edited later\n");
        let older = proposal(2, "notes/Retries.md", b"old\n", b"new\n");
        let older_receipt = Receipt {
            applied: Some(datetime!(2026-11-06 03:31:05 UTC)),
            ..receipt(2, &older, Verdict::Confirm, true)
        };
        save_dreaming(&s, &older, &older_receipt);
        let r = report(&s);
        assert_eq!(status(&r, "receipts"), Status::Warn, "{r}");
        assert!(detail(&r, "receipts").contains("notes/Retries.md"), "{r}");

        fs::write(&note, "edited again\n").unwrap();
        let r = report(&s);
        assert_eq!(status(&r, "receipts"), Status::Problem);
        let both = detail(&r, "receipts");
        assert!(
            both.contains("Webhooks.md") && both.contains("Retries.md"),
            "{r}"
        );
    }

    #[test]
    fn sessions_ending_unspecified_with_no_trace_are_at_most_a_warning() {
        let s = setup();
        let recent = Some(datetime!(2026-11-07 10:00:00 UTC));
        let old = Some(datetime!(2026-10-30 10:00:00 UTC));
        save_session(&s, &session("a", recent, Some("unspecified")));
        save_session(&s, &session("b", recent, None));
        save_session(&s, &session("c", old, Some("unspecified")));
        save_session(&s, &session("d", None, None));
        let derived = Session {
            derived: true,
            ..session("e", recent, Some("unspecified"))
        };
        save_session(&s, &derived);
        let r = report(&s);
        assert_eq!(status(&r, "sessions"), Status::Ok, "{r}");
        assert!(
            detail(&r, "sessions")
                .starts_with("2 declared sessions ended in the last 7 days: 1 ended unspecified"),
            "{r}"
        );

        save_session(&s, &session("f", recent, Some("unspecified")));
        let r = report(&s);
        assert_eq!(status(&r, "sessions"), Status::Warn, "{r}");
        assert!(detail(&r, "sessions").ends_with(", 2 left no trace"), "{r}");
    }

    #[test]
    fn a_session_end_command_run_by_another_tool_is_a_trace() {
        let s = setup();
        let mut index = ingested(&s, NOW);
        let recent = Some(datetime!(2026-11-07 10:00:00 UTC));
        let mut call = |id: &str, command: &str| {
            let turn = Turn {
                ordinal: 0,
                role: Role::Tool,
                ts: NOW,
                tool_name: Some("Bash".to_owned()),
                text: redact(&format!(
                    "Bash {}",
                    serde_json::json!({ "command": command })
                )),
            };
            let path = PathBuf::from(format!("/t/{id}.jsonl"));
            let source = SessionSource {
                id,
                tool: Tool::ClaudeCode,
                transcript_path: &path,
                file_hash: id,
            };
            index.replace_session(&source, &[turn]).unwrap();
        };
        call(
            "ran",
            "cd /w && python3 tools/notesctl.py session-end --no-change \"reading only\"",
        );
        call("searched", "grep -rn session-end tools/");
        call("cyber", "cyber session end");
        for id in ["ran", "searched", "cyber"] {
            save_session(&s, &session(id, recent, Some("unspecified")));
        }
        let r = report(&s);
        assert_eq!(status(&r, "sessions"), Status::Ok, "{r}");
        assert_eq!(
            detail(&r, "sessions"),
            "3 declared sessions ended in the last 7 days: 3 ended unspecified, \
             2 of them ran a session-end command, 0 others edited notes their transcripts show, \
             1 left no trace"
        );
    }

    #[cfg(target_os = "macos")]
    fn dream_plist(dir: &Path, program: &Path) {
        write(
            &dir.join("dev.cyber.dream.plist"),
            &format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict>\
                 <key>ProgramArguments</key><array><string>{}</string><string>dream</string></array>\
                 </dict></plist>\n",
                program.display()
            ),
        );
    }

    #[test]
    fn the_schedule_binary_check_uses_the_given_path() {
        let given = PathBuf::from("/apps/Cyber.app/Contents/MacOS/cyber");
        assert_eq!(Env::current(Some(given.clone())).exe, Some(given));
        assert_eq!(Env::current(None).exe, None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_dream_job_binary_row_needs_another_pack_and_another_binary() {
        let _guard = crate::util::serial();
        let s = setup();
        let agents = tempfile::tempdir().unwrap();
        let bin = tempfile::tempdir().unwrap();
        let exe = bin.path().join("cyber");
        write(&exe, "x");
        let other = bin.path().join("old-cyber");
        write(&other, "x");
        write(&agents.path().join("dev.cyber.ingest.plist"), CURRENT_PLIST);
        let with = |program: &Path| {
            dream_plist(agents.path(), program);
            let env = Env {
                launch_agents: Some(agents.path().to_path_buf()),
                exe: Some(exe.clone()),
                ..env()
            };
            run_with(&s.cfg, &s.ws, &env)
        };

        write(&s.ws.cyber_dir().join("packs/core/pack.toml"), "x");
        assert!(with(&other).check("dream job binary").is_none());

        write(&s.ws.cyber_dir().join("packs/glossary/pack.toml"), "x");
        let r = with(&other);
        assert_eq!(status(&r, "dream job binary"), Status::Warn, "{r}");
        assert!(detail(&r, "dream job binary").contains("old-cyber"), "{r}");

        assert!(with(&exe).check("dream job binary").is_none());
    }

    #[test]
    fn no_schedule_is_not_set_up_yet_and_half_a_schedule_a_warning() {
        let cfg = setup().cfg;
        let dir = tempfile::tempdir().unwrap();
        let none = launchd_check(dir.path(), &cfg, &env());
        assert_eq!(none.status, Status::Ok);
        assert!(
            none.detail.starts_with("not set up yet: no schedule")
                && none.detail.contains("cyber schedule install"),
            "{none:?}"
        );
        write(&dir.path().join("dev.cyber.ingest.plist"), CURRENT_PLIST);
        let check = launchd_check(dir.path(), &cfg, &env());
        assert_eq!(check.status, Status::Warn);
        assert!(check.detail.contains("dev.cyber.dream") && !check.detail.contains("ingest,"));
        write(&dir.path().join("dev.cyber.dream.plist"), CURRENT_PLIST);
        assert_eq!(launchd_check(dir.path(), &cfg, &env()).status, Status::Ok);
        assert!(report(&setup()).check("launchd").is_none());
    }

    #[test]
    fn a_job_file_from_before_background_priority_is_a_warning() {
        let cfg = setup().cfg;
        let dir = tempfile::tempdir().unwrap();
        write(&dir.path().join("dev.cyber.ingest.plist"), CURRENT_PLIST);
        write(&dir.path().join("dev.cyber.dream.plist"), "<plist/>");
        let check = launchd_check(dir.path(), &cfg, &env());
        assert_eq!(check.status, Status::Warn, "{check:?}");
        assert!(
            check
                .detail
                .contains("dev.cyber.dream predates background priority")
                && !check.detail.contains("ingest")
                && check.detail.contains("cyber schedule install"),
            "{check:?}"
        );
        write(&dir.path().join("dev.cyber.dream.plist"), CURRENT_PLIST);
        assert_eq!(launchd_check(dir.path(), &cfg, &env()).status, Status::Ok);
    }

    #[test]
    fn the_model_check_never_fails_the_report() {
        let mut s = setup();
        assert_eq!(status(&report(&s), "model"), Status::Warn);
        s.cfg.model_command = vec!["cyber-no-such-program".into()];
        let r = report(&s);
        assert_eq!(status(&r, "model"), Status::Warn);
        assert!(detail(&r, "model").contains("not on PATH"), "{r}");
        assert!(detail(&r, "model").contains("install Claude Code"), "{r}");
        #[cfg(unix)]
        {
            s.cfg.model_command = vec!["sh".into()];
            let env = Env {
                check_model: false,
                ..env()
            };
            let r = run_with(&s.cfg, &s.ws, &env);
            assert_eq!(status(&r, "model"), Status::Ok, "{r}");
            assert!(
                detail(&r, "model").starts_with("not checked (cyber doctor --model"),
                "{r}"
            );
        }
        #[cfg(unix)]
        {
            let _serial = crate::util::serial();
            let script = |body: &str| vec!["sh".into(), "-c".into(), body.to_owned()];
            s.cfg.model_command = script("cat > /dev/null; printf '{\"result\":\"pong\"}'");
            let r = report(&s);
            assert_eq!(status(&r, "model"), Status::Ok, "{r}");
            assert_eq!(detail(&r, "model"), "replied \"pong\"");
            s.cfg.model_command = script("echo not logged in >&2; exit 3");
            let r = report(&s);
            assert_eq!(status(&r, "model"), Status::Warn);
            assert!(detail(&r, "model").contains("not logged in"), "{r}");
            s.cfg.model_command = script("echo hello");
            assert!(detail(&report(&s), "model").ends_with("sh did not print JSON"));
        }
    }

    #[test]
    fn parse_failures_and_record_gaps_are_warnings() {
        let s = setup();
        let mut index = ingested(&s, NOW);
        assert_eq!(status(&report(&s), "parse failures"), Status::Ok);
        assert_eq!(status(&report(&s), "session records"), Status::Ok);

        let failed = Path::new("/t/rollout-broken.jsonl");
        index
            .record_failure(Tool::Codex, failed, "h1", &redact("not JSON at line 3"))
            .unwrap();
        let turn = Turn {
            ordinal: 0,
            role: Role::User,
            ts: NOW,
            tool_name: None,
            text: redact("hello"),
        };
        let source = SessionSource {
            id: "indexed-only",
            tool: Tool::ClaudeCode,
            transcript_path: Path::new("/t/indexed-only.jsonl"),
            file_hash: "h2",
        };
        index.replace_session(&source, &[turn]).unwrap();
        let empty = SessionSource {
            id: "no-turns",
            transcript_path: Path::new("/t/no-turns.jsonl"),
            ..source
        };
        index.replace_session(&empty, &[]).unwrap();
        let stale = Session {
            derived: true,
            ..session("record-only", Some(NOW), None)
        };
        save_session(&s, &stale);
        let hollow = Session {
            derived: true,
            ..session("no-turns", Some(NOW), None)
        };
        save_session(&s, &hollow);
        write(
            &s.ws.cyber_dir().join("sessions/unreadable.json"),
            "{not json",
        );

        let r = report(&s);
        assert_eq!(status(&r, "parse failures"), Status::Warn);
        assert!(
            detail(&r, "parse failures").contains("rollout-broken.jsonl"),
            "{r}"
        );
        assert_eq!(status(&r, "session records"), Status::Warn);
        let gaps = detail(&r, "session records");
        for expected in ["unreadable.json", "record-only", "no-turns"] {
            assert!(gaps.contains(expected), "{gaps}");
        }
        assert!(!gaps.contains("indexed-only"), "{gaps}");
        assert!(!r.has_problem(), "{r}");
    }

    #[test]
    fn dsh_logs_in_a_format_cyber_does_not_read_are_named_with_their_versions() {
        let s = setup();
        let mut index = ingested(&s, NOW);
        assert!(report(&s).check("dsh logs").is_none());
        let turn = Turn {
            ordinal: 0,
            role: Role::User,
            ts: NOW,
            tool_name: None,
            text: redact("hello"),
        };
        let source = SessionSource {
            id: "dsh-s1",
            tool: Tool::Dsh,
            transcript_path: Path::new("/d/--p--/s1/session.v4.jsonl"),
            file_hash: "h1",
        };
        index.replace_session(&source, &[turn]).unwrap();
        assert_eq!(status(&report(&s), "dsh logs"), Status::Ok);
        for (path, version) in [
            ("/d/--p--/s2/session.v9.jsonl", 9),
            ("/d/--p--/s3/session.jsonl", 0),
        ] {
            let message = format!("{path}: {}", crate::adapters::dsh::unsupported(version));
            index
                .record_failure(Tool::Dsh, Path::new(path), "h", &redact(&message))
                .unwrap();
        }
        let r = report(&s);
        assert_eq!(status(&r, "dsh logs"), Status::Warn);
        let d = detail(&r, "dsh logs");
        for expected in [
            "2 dsh logs",
            "v0 (1), v9 (1)",
            "resuming",
            "newer cyber",
            "s2/session.v9.jsonl",
        ] {
            assert!(d.contains(expected), "{expected}: {d}");
        }
        assert!(!r.has_problem(), "{r}");
    }

    #[test]
    fn each_opencode_database_says_whether_cyber_reads_it() {
        let mut s = setup();
        assert!(report(&s).check("OpenCode database").is_none());
        let roots = s._home.path().join("roots");
        let known = crate::adapters::opencode::tests::sessions(&roots.join("a"));
        let newer = crate::adapters::opencode::tests::build(&roots.join("b"), &["newer.sql"]);
        s.cfg.transcript_roots = vec![roots.display().to_string()];
        let r = report(&s);
        let rows: Vec<&Check> = r
            .checks
            .iter()
            .filter(|c| c.name == "OpenCode database")
            .collect();
        assert_eq!(rows.len(), 2, "{r}");
        assert_eq!(rows[0].status, Status::Ok);
        assert!(rows[0].detail.starts_with(&known.display().to_string()));
        assert!(rows[0].detail.contains("schema 20261030054400_job, read"));
        assert_eq!(rows[1].status, Status::Warn);
        assert!(rows[1].detail.contains(&newer.display().to_string()));
        assert!(rows[1].detail.contains("not read"), "{}", rows[1].detail);
        assert!(rows[1].detail.contains("session_message.seq"));
        let index = Index::open(&s.cfg.home, true).unwrap();
        drop(index);
        crate::ingest::ingest(&s.cfg, None, false).unwrap();
        let r = report(&s);
        assert_eq!(status(&r, "unindexed files"), Status::Ok, "{r}");
        assert!(detail(&r, "unindexed files").starts_with("7 transcript files"));
        assert!(!r.has_problem(), "{r}");
    }

    #[test]
    fn transcript_files_missing_from_the_index_are_warnings() {
        let mut s = setup();
        let transcripts = tempfile::tempdir().unwrap();
        write(&transcripts.path().join("p/one.jsonl"), "{}\n");
        s.cfg.transcript_roots = vec![transcripts.path().display().to_string()];
        ingested(&s, NOW);
        let r = report(&s);
        assert_eq!(status(&r, "unindexed files"), Status::Warn);
        assert!(detail(&r, "unindexed files").contains("one.jsonl"), "{r}");
    }

    #[test]
    fn a_configuration_that_fails_to_load_is_the_only_problem_row() {
        let home = tempfile::tempdir().unwrap();
        let r = run_with_options(home.path(), &ModelOptions::default());
        assert_eq!(r.checks[0].name, "config");
        assert_eq!(status(&r, "config"), Status::Problem);
        assert!(r.checks[1..]
            .iter()
            .all(|c| c.name == "home" || c.name == "home format"));
        assert_eq!(
            r.checks
                .iter()
                .filter(|c| c.status == Status::Problem)
                .count(),
            1,
            "{r}"
        );
        assert!(r.has_problem());
    }

    #[test]
    fn the_report_prints_as_a_table() {
        let r = Report {
            checks: vec![
                row("index", Status::Ok, "last ingest now"),
                row("snapshots", Status::Problem, "1 without a receipt"),
            ],
        };
        assert_eq!(
            r.to_string(),
            "check | status | detail\nindex | ok | last ingest now\n\
             snapshots | problem | 1 without a receipt\n"
        );
    }

    #[test]
    fn a_proposal_without_a_receipt_is_a_warning() {
        let s = setup();
        assert_eq!(
            detail(&report(&s), "proposals"),
            "0 proposals, each with a receipt"
        );
        let reviewed = Ulid::generate();
        let unreviewed = Ulid::generate();
        for id in [reviewed, unreviewed] {
            write(&s.ws.cyber_dir().join(format!("proposals/{id}.json")), "{}");
        }
        let receipt = Receipt {
            id: Ulid::generate(),
            proposal: reviewed,
            proposal_hash: String::new(),
            before_hash: String::new(),
            after_hash: String::new(),
            reviewer: "verify-reviewer".into(),
            invocation: String::new(),
            verdict: Verdict::Reject,
            notes: String::new(),
            at: NOW,
            applied: None,
            snapshot: None,
            runner: None,
        };
        receipt
            .save(
                &s.ws
                    .cyber_dir()
                    .join(format!("receipts/{}.json", receipt.id)),
            )
            .unwrap();
        let r = report(&s);
        assert_eq!(status(&r, "proposals"), Status::Warn);
        assert_eq!(
            detail(&r, "proposals"),
            format!("1 of 2 proposals have no receipt (their review failed): {unreviewed}")
        );
    }

    fn env_with_profile(user: &Path) -> Env {
        fs::create_dir_all(user.join(".claude/projects")).unwrap();
        Env {
            dirs: crate::hooks::AgentDirs {
                user_home: Some(user.to_path_buf()),
                claude_config_dir: None,
                codex_home: Some(user.join(".codex")),
            },
            ..env()
        }
    }

    #[test]
    fn the_coverage_row_with_no_rollup_is_ok_until_a_hook_gap_opens() {
        let s = setup();
        let user = tempfile::tempdir().unwrap();
        let env = env_with_profile(user.path());
        let check = coverage_check(&s.cfg, None, &env);
        assert_eq!(check.name, "coverage");
        assert_eq!(check.status, Status::Ok);
        assert_eq!(
            check.detail,
            "coverage: not measured yet (run cyber ingest)"
        );

        let record = format!(
            r#"{{"v":1,"rows":[{{"agent":"claude-code","file":"{}","state":"on","at":"2026-11-01T00:00:00Z"}}]}}"#,
            user.path().join(".claude/settings.json").display()
        );
        write(&s.cfg.home.join("installed-hooks.json"), &record);
        let check = coverage_check(&s.cfg, None, &env);
        assert_eq!(check.status, Status::Warn);
        assert!(
            check
                .detail
                .starts_with("coverage: not measured yet; 1 open: "),
            "{}",
            check.detail
        );
        assert!(
            check
                .detail
                .ends_with("; fix: cyber hooks install --agent claude-code"),
            "{}",
            check.detail
        );
    }

    #[test]
    fn the_coverage_row_warns_for_a_hooked_folder_no_transcript_root_covers() {
        let mut s = setup();
        let user = tempfile::tempdir().unwrap();
        let env = env_with_profile(user.path());
        let bin = user.path().join("bin/cyber");
        write(&bin, "");
        crate::hooks::install_file(
            &user.path().join(".claude/settings.json"),
            crate::hooks::Agent::ClaudeCodeUser,
            &bin.display().to_string(),
        )
        .unwrap();
        s.cfg.transcript_roots = vec![user.path().join("elsewhere").display().to_string()];
        let check = coverage_check(&s.cfg, None, &env);
        assert_eq!(check.status, Status::Warn, "{}", check.detail);
        assert!(
            check.detail.contains("sessions aren't read"),
            "{}",
            check.detail
        );
        assert!(
            check.detail.ends_with("to transcript_roots in config.toml"),
            "{}",
            check.detail
        );
    }
    fn home_report(s: &Setup, user: &Path, var: Option<&str>, home: &Path) -> Report {
        let mut cfg = s.cfg.clone();
        cfg.home = home.to_path_buf();
        let env = Env {
            dirs: crate::hooks::AgentDirs {
                user_home: Some(user.to_path_buf()),
                ..crate::hooks::AgentDirs::default()
            },
            home_var: var.map(std::ffi::OsString::from),
            ..env()
        };
        run_with(&cfg, &s.ws, &env)
    }

    #[test]
    fn the_home_row_says_which_rule_chose_it() {
        let s = setup();
        let user = tempfile::tempdir().unwrap();
        let home = user.path().join(".cyber");
        let r = home_report(&s, user.path(), None, &home);
        assert_eq!(status(&r, "home"), Status::Ok);
        assert_eq!(
            detail(&r, "home"),
            "~/.cyber; chosen because CYBER_HOME is not set, so ~/.cyber"
        );
        let r = home_report(&s, user.path(), Some("/x"), Path::new("/x"));
        assert_eq!(detail(&r, "home"), "/x; chosen because CYBER_HOME is set");
        let scratch = user.path().join("scratch");
        let r = home_report(&s, user.path(), None, &scratch);
        assert!(detail(&r, "home").ends_with("given, not found by the home rule"));
    }
}
