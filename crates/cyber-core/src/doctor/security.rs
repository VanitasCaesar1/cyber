//! The rows of `cyber doctor` that check the hardening of
//! `docs/designs/common.md`, rule 4: permissions under `$CYBER_HOME`, hooks
//! that run cyber by its absolute path from per-person files,
//! `$CYBER_HOME/bin-path` for the plugins, and the binary the hooks name
//! against the checksum `install.sh` recorded. Also the workspace's
//! version floor and unknown keys (rule 2).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Deserialize;

use super::{row, sample, Check, Status};
use crate::config::Workspace;
use crate::hooks::{self, Agent};
use crate::names;
use crate::perms;
use crate::util::{hex, sha256};

/// `$CYBER_HOME/install.json`, written by `install.sh` after it checked the
/// release asset against the published checksum.
#[derive(Debug, Clone, Deserialize)]
pub struct InstallRecord {
    pub version: String,
    /// Where the binary was written.
    pub binary: PathBuf,
    /// SHA-256 of the binary, lowercase hex.
    pub sha256: String,
}

/// `$CYBER_HOME/install.json`.
pub fn install_record_path(home: &Path) -> PathBuf {
    home.join("install.json")
}

/// The record `install.sh` left, if any.
pub fn install_record(home: &Path) -> Option<InstallRecord> {
    let text = fs::read_to_string(install_record_path(home)).ok()?;
    serde_json::from_str(&text).ok()
}

/// One hook command that runs cyber, and where it is.
#[derive(Debug, Clone)]
pub struct HookCommand {
    pub file: PathBuf,
    pub agent: Agent,
    pub command: String,
}

/// The cyber hooks in `files`, in order.
pub fn hook_commands(files: &[(PathBuf, Agent)]) -> Vec<HookCommand> {
    files
        .iter()
        .flat_map(|(file, agent)| {
            hooks::cyber_commands(file, *agent)
                .into_iter()
                .map(|command| HookCommand {
                    file: file.clone(),
                    agent: *agent,
                    command,
                })
        })
        .collect()
}

/// The MCP client files cyber's MCP server may be configured in, under
/// `home`, as `cyber mcp install --client <client> --write` writes them
/// (`docs/mcp.md`). Claude Code keeps its servers in its own state and is
/// not read.
pub fn mcp_files(home: &Path) -> Vec<PathBuf> {
    let desktop = if cfg!(target_os = "macos") {
        "Library/Application Support/Claude/claude_desktop_config.json"
    } else {
        ".config/Claude/claude_desktop_config.json"
    };
    let copilot = match std::env::var_os("COPILOT_HOME").filter(|v| !v.is_empty()) {
        Some(dir) => PathBuf::from(dir).join("mcp-config.json"),
        None => home.join(".copilot/mcp-config.json"),
    };
    vec![
        home.join(".cursor/mcp.json"),
        home.join(desktop),
        home.join(".gemini/settings.json"),
        home.join(".codeium/windsurf/mcp_config.json"),
        home.join(".config/zed/settings.json"),
        copilot,
    ]
}

/// The `command` of the `cyber` server in each MCP client file
/// of `files` that has one, with its file.
pub fn mcp_commands(files: &[PathBuf]) -> Vec<(PathBuf, String)> {
    files
        .iter()
        .filter_map(|file| {
            let text = fs::read_to_string(file).ok()?;
            let value: serde_json::Value = serde_json::from_str(&text).ok()?;
            let server = ["mcpServers", "context_servers"]
                .iter()
                .find_map(|key| value.get(key)?.get(names::PROGRAM))?;
            let command = server.get("command")?.as_str()?;
            Some((file.clone(), command.to_owned()))
        })
        .collect()
}

/// The agent's `--agent` word for `cyber hooks install`, which on its own
/// means `--all`. Installing Claude Code's full hook replaces its rules-only
/// entry, so both Claude Code arms name the same agent.
fn agent_flag(agent: Agent) -> &'static str {
    match agent {
        Agent::ClaudeCode | Agent::ClaudeCodeUser => " --agent claude-code",
        Agent::Codex => " --agent codex",
        Agent::Cursor => " --agent cursor",
        Agent::Gemini => " --agent gemini",
    }
}

/// `permissions`: anything under `$CYBER_HOME` another account could read.
pub fn permissions_check(home: &Path) -> Check {
    let found = perms::loose(home);
    if found.is_empty() {
        return row(
            "permissions",
            Status::Ok,
            format!("{}: only you can read it", home.display()),
        );
    }
    let home_open = found.iter().any(|l| l.path == home);
    let names: Vec<String> = found
        .iter()
        .map(|l| {
            let shown = l.path.strip_prefix(home).unwrap_or(&l.path);
            let shown = if shown.as_os_str().is_empty() {
                home.display().to_string()
            } else {
                shown.display().to_string()
            };
            format!("{shown} ({:o})", l.mode)
        })
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let reach = if home_open {
        "other accounts on this machine can read them"
    } else {
        "the folder itself is closed, so other accounts cannot reach them yet"
    };
    row(
        "permissions",
        Status::Warn,
        format!(
            "{} files or folders under {} are readable by others: {}; {reach}. cyber doctor --fix-permissions makes them 0600 and 0700",
            found.len(),
            home.display(),
            sample(&names)
        ),
    )
}

/// `workspace settings`: a `min_cyber_version` above this cyber, or keys
/// it does not know, which make writing and model-calling commands refuse.
pub fn workspace_settings_check(ws: &Workspace) -> Check {
    match ws.write_refusal() {
        Some(why) => row(
            "workspace settings",
            Status::Problem,
            format!(
                "{}. Hooks and context keep working.",
                why.trim_end_matches('.')
            ),
        ),
        None => row(
            "workspace settings",
            Status::Ok,
            match &ws.min_cyber_version {
                Some(floor) => format!(
                    "min_cyber_version {floor}; this is {}",
                    crate::config::CYBER_VERSION
                ),
                None => "every key known".to_owned(),
            },
        ),
    }
}

/// `accept`: the loosenings that wait for `cyber accept` on this machine
/// (`docs/designs/common.md`, rule 3). A warning, never a problem: the
/// values in force are the stricter ones.
pub fn accept_check(pending: &crate::accept::Pending) -> Check {
    if pending.is_empty() {
        return row("accept", Status::Ok, "no loosening waiting");
    }
    let mut parts: Vec<String> = pending
        .settings
        .iter()
        .map(|w| format!("loosening waiting: {w}"))
        .collect();
    parts.extend(
        pending
            .guard
            .iter()
            .map(|g| format!("loosening waiting: guard rules: {g}")),
    );
    row(
        "accept",
        Status::Warn,
        format!(
            "{}; the stricter values stay in force until you run cyber accept",
            parts.join("; ")
        ),
    )
}

/// `guard`: where the guard is installed (each Claude Code account, Gemini
/// CLI), the binary each hook runs, the rules in force, what could not be
/// read, and the last day's failures.
pub fn guard_check(
    cfg: &crate::config::Config,
    ws: Option<&Workspace>,
    dirs: &crate::hooks::AgentDirs,
) -> Check {
    use crate::hooks::GuardAgent;
    let compiled = match crate::guard::current(cfg, ws) {
        Ok(c) => c,
        Err(e) => {
            return row(
                "guard",
                Status::Problem,
                format!("the rules do not compile: {e}"),
            )
        }
    };
    let targets = crate::guard::install::targets(dirs, &GuardAgent::ALL);
    let mut installed = Vec::new();
    let mut missing = Vec::new();
    let mut stale_fail = Vec::new();
    for (agent, path) in &targets {
        if let Ok(Some(command)) = hooks::guard_installed(path, *agent) {
            installed.push(path.display().to_string());
            let program = hooks::command_program(&command).unwrap_or_default();
            if !Path::new(&program).is_file() {
                missing.push(format!(
                    "{} runs {program}, which does not exist",
                    path.display()
                ));
            }
            let key = match agent {
                GuardAgent::Cursor => "\"failClosed\"",
                _ => "\"onFailure\"",
            };
            let blocks_on_failure = fs::read_to_string(path).is_ok_and(|t| t.contains(key));
            let closed = compiled.fail == crate::accept::Fail::Closed;
            let can_close = matches!(agent, GuardAgent::ClaudeCode | GuardAgent::Cursor);
            if can_close && closed != blocks_on_failure {
                stale_fail.push(path.display().to_string());
            }
        }
    }
    let activity = crate::guard::activity(&cfg.home);
    let mut parts = vec![if installed.is_empty() {
        "not installed in any agent (cyber guard install)".to_owned()
    } else {
        format!(
            "installed in {} of {} agent settings files",
            installed.len(),
            targets.len()
        )
    }];
    parts.push(format!(
        "rules: {}; fail = {}; warn-only",
        crate::guard::summary(&compiled.in_force),
        compiled.fail
    ));
    if activity.checked_today > 0 || activity.matched_day > 0 {
        parts.push(format!(
            "{} calls checked today, {} matched a rule in the last day",
            activity.checked_today, activity.matched_day
        ));
    }
    let held = compiled
        .waiting
        .iter()
        .filter(|w| crate::guard::is_holding(w))
        .count();
    if held > 0 {
        parts.push(format!(
            "{held} {} measuring or running as warn (cyber guard status)",
            if held == 1 { "rule is" } else { "rules are" }
        ));
    }
    let mut status = Status::Ok;
    if activity.failures_day > 0 {
        status = Status::Warn;
        parts.push(format!(
            "{} guard failures in the last day ({})",
            activity.failures_day,
            crate::guard::failures_path(&cfg.home).display()
        ));
    }
    if !stale_fail.is_empty() {
        status = Status::Warn;
        parts.push(format!(
            "fail = {} is not what these hooks were installed with: {}; run cyber guard install --yes",
            compiled.fail,
            stale_fail.join(", ")
        ));
    }
    if !compiled.problems.is_empty() {
        status = Status::Warn;
        parts.push(format!("cannot use: {}", compiled.problems.join("; ")));
    }
    if let Some(floor) = ws.and_then(note_floor_problem) {
        status = Status::Warn;
        parts.push(floor);
    }
    if !missing.is_empty() {
        status = Status::Problem;
        parts.push(missing.join("; "));
    }
    row("guard", status, parts.join("; "))
}

pub fn note_floor_problem(ws: &Workspace) -> Option<String> {
    let note = fs::read_to_string(ws.guard_note_path()).ok()?;
    let (key, needs) = crate::guard::note_floor(&note)?;
    let parse = crate::config::parse_version;
    let floor = ws.min_cyber_version.as_deref().and_then(parse);
    if floor.is_some_and(|floor| Some(floor) >= parse(needs)) {
        return None;
    }
    Some(format!(
        "the guard note uses {key}, which needs Cyber {needs}; set min_cyber_version = \"{needs}\" in .cyber/cyber.toml"
    ))
}

/// Whether git tracks `path` in the work tree at `root`. `false` when git
/// cannot say.
fn git_tracks(root: &Path, path: &Path) -> bool {
    Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "--error-unmatch", "--"])
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// `hooks`: every cyber hook runs cyber by an absolute path that exists,
/// none sits in a workspace's shared `.claude/settings.json`, and git does
/// not track `.claude/settings.local.json`.
pub fn hooks_check(
    ws: Option<&Workspace>,
    user_files: &[(PathBuf, Agent)],
    mcp: &[PathBuf],
) -> Check {
    let mut files = Vec::new();
    let mut issues: Vec<String> = Vec::new();
    if let Some(ws) = ws {
        let local = hooks::settings_path(&ws.root);
        files.push((local.clone(), Agent::ClaudeCode));
        if let Ok(shared) = hooks::claude_code_shared(&ws.root) {
            if !shared.is_empty() {
                issues.push(format!(
                    "{} holds cyber's hooks ({}), in the settings a team commits; cyber hooks uninstall --workspace {} removes them; the user-level hook replaces them",
                    hooks::shared_settings_path(&ws.root).display(),
                    shared.join(", "),
                    hooks::shell_quote(&ws.root.to_string_lossy())
                ));
            }
        }
        if local.exists() && git_tracks(&ws.root, &local) {
            issues.push(format!(
                "git tracks {}, which holds this machine's paths: git rm --cached -- .claude/settings.local.json",
                local.display()
            ));
        }
    }
    files.extend(user_files.iter().cloned());
    let found = hook_commands(&files);
    let mut on_path = Vec::new();
    for hook in &found {
        match hooks::command_program(&hook.command) {
            Some(program) if Path::new(&program).is_absolute() => {
                if !Path::new(&program).is_file() {
                    issues.push(format!(
                        "{} runs {program}, which is not there (cyber hooks status --all shows it as broken): cyber hooks install{}",
                        hook.file.display(),
                        agent_flag(hook.agent)
                    ));
                }
            }
            _ => {
                let line = format!(
                    "{}: cyber hooks install{}",
                    hook.file.display(),
                    agent_flag(hook.agent)
                );
                if !on_path.contains(&line) {
                    on_path.push(line);
                }
            }
        }
    }
    for (file, command) in mcp_commands(mcp) {
        let program = Path::new(&command);
        if !program.is_absolute() || !program.is_file() {
            on_path.push(format!(
                "{}: cyber mcp install --write for that client",
                file.display()
            ));
        }
    }
    if !on_path.is_empty() {
        issues.push(format!(
            "hooks that find cyber through PATH, where another program named cyber could stand in: {}",
            on_path.join("; ")
        ));
    }
    issues.dedup();
    if !issues.is_empty() {
        return row("hooks", Status::Warn, issues.join(". "));
    }
    if found.is_empty() {
        return row("hooks", Status::Ok, "no cyber hooks installed");
    }
    row("hooks", Status::Ok, {
        let mut files: Vec<&PathBuf> = found.iter().map(|h| &h.file).collect();
        files.dedup();
        format!(
            "{} hooks in {} {}, each running cyber by its absolute path",
            found.len(),
            files.len(),
            if files.len() == 1 { "file" } else { "files" }
        )
    })
}

/// `bin-path`: the file the plugins read to run cyber by its path.
pub fn bin_path_check(home: &Path) -> Check {
    let file = hooks::bin_path_file(home);
    match hooks::read_bin_path(home) {
        None => row(
            "bin-path",
            Status::Warn,
            format!(
                "{} is missing, so the Claude Code, dsh and OpenCode plugins find cyber through PATH; cyber start writes it and changes no hooks",
                file.display()
            ),
        ),
        Some(path) if !path.is_absolute() || !path.is_file() => row(
            "bin-path",
            Status::Warn,
            format!(
                "{} names {}, which is not a file, so the plugins find cyber through PATH; cyber start rewrites it and changes no hooks",
                file.display(),
                path.display()
            ),
        ),
        Some(path) => row("bin-path", Status::Ok, path.display().to_string()),
    }
}

fn file_sha256(path: &Path) -> Option<String> {
    fs::read(path).ok().map(|bytes| hex(&sha256(&bytes)))
}

/// `install`: the binary `install.sh` wrote still has the checksum it
/// recorded, and the binaries the hooks and `bin-path` name are that one.
pub fn install_check(
    home: &Path,
    user_files: &[(PathBuf, Agent)],
    mcp: &[PathBuf],
    ws: Option<&Workspace>,
) -> Check {
    let Some(record) = install_record(home) else {
        return row(
            "install",
            Status::Ok,
            "no install record: cyber was not installed by install.sh, so there is no checksum to compare",
        );
    };
    let Some(have) = file_sha256(&record.binary) else {
        return row(
            "install",
            Status::Warn,
            format!(
                "{} recorded {} (cyber {}), which cannot be read now",
                install_record_path(home).display(),
                record.binary.display(),
                record.version
            ),
        );
    };
    if have != record.sha256 {
        return row(
            "install",
            Status::Problem,
            format!(
                "{} is not the binary install.sh checked: its sha256 is {have}, the release's {}. If you replaced it yourself, run install.sh again; otherwise treat this machine as compromised",
                record.binary.display(),
                record.sha256
            ),
        );
    }
    let mut files: Vec<(PathBuf, Agent)> = Vec::new();
    if let Some(ws) = ws {
        files.push((hooks::settings_path(&ws.root), Agent::ClaudeCode));
    }
    files.extend(user_files.iter().cloned());
    let mut programs: Vec<PathBuf> = hook_commands(&files)
        .iter()
        .filter_map(|h| hooks::command_program(&h.command))
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .collect();
    programs.extend(
        mcp_commands(mcp)
            .into_iter()
            .map(|(_, c)| PathBuf::from(c))
            .filter(|p| p.is_absolute()),
    );
    programs.extend(hooks::read_bin_path(home));
    programs.sort();
    programs.dedup();
    let installed = fs::canonicalize(&record.binary).unwrap_or(record.binary.clone());
    let other: Vec<String> = programs
        .iter()
        .filter(|p| {
            fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()) != installed
                && file_sha256(p).is_none_or(|sum| sum != record.sha256)
        })
        .map(|p| p.display().to_string())
        .collect();
    if !other.is_empty() {
        let names: Vec<&str> = other.iter().map(String::as_str).collect();
        return row(
            "install",
            Status::Warn,
            format!(
                "hooks or bin-path run {}, not the binary install.sh checked ({}); cyber hooks install --all, run from that binary, points them back (it keeps an agent turned off by name and turns back on what cyber hooks uninstall --all turned off); cyber start, run from that binary, fixes bin-path alone",
                sample(&names),
                record.binary.display()
            ),
        );
    }
    row(
        "install",
        Status::Ok,
        format!(
            "{} matches the checksum of cyber {} recorded at install",
            record.binary.display(),
            record.version
        ),
    )
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn ws(root: &Path) -> Workspace {
        let text = "notes_dir = \"n\"\nentry_note = \"n/E.md\"\n";
        fs::create_dir_all(root.join(".cyber")).unwrap();
        fs::write(root.join(".cyber/cyber.toml"), text).unwrap();
        let cfg_home = root.join("home");
        fs::create_dir_all(&cfg_home).unwrap();
        fs::write(
            cfg_home.join("config.toml"),
            format!("workspace = \"{}\"\n", root.display()),
        )
        .unwrap();
        Workspace::load(&crate::config::Config::load_in(&cfg_home).unwrap()).unwrap()
    }

    #[test]
    fn a_guard_note_with_a_newer_key_names_the_floor_to_set() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let w = ws(root);
        assert_eq!(note_floor_problem(&w), None);
        fs::create_dir_all(w.guard_note_path().parent().unwrap()).unwrap();
        fs::write(
            w.guard_note_path(),
            "```cyber-guard\n[[rule]]\nname = \"x\"\nmatch = 'eas'\nunless = 'local'\naction = \"block\"\n```\n",
        )
        .unwrap();
        assert_eq!(
            note_floor_problem(&w).as_deref(),
            Some("the guard note uses unless, which needs Cyber 1.2.0; set min_cyber_version = \"1.2.0\" in .cyber/cyber.toml")
        );
        let mut raised = w.clone();
        raised.min_cyber_version = Some("1.2.0".into());
        assert_eq!(note_floor_problem(&raised), None);
        raised.min_cyber_version = Some("1.1.9".into());
        assert!(note_floor_problem(&raised).is_some());
    }

    #[test]
    fn hooks_on_path_or_in_shared_settings_are_warnings() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let ws = ws(root);
        assert_eq!(hooks_check(Some(&ws), &[], &[]).status, Status::Ok);

        let codex = root.join("codex-hooks.json");
        hooks::install_file(&codex, Agent::Codex, "cyber").unwrap();
        let check = hooks_check(Some(&ws), &[(codex.clone(), Agent::Codex)], &[]);
        assert_eq!(check.status, Status::Warn);
        assert!(check.detail.contains("through PATH"), "{}", check.detail);
        assert!(check.detail.contains("--agent codex"), "{}", check.detail);

        let bin = root.join("cyber-bin");
        fs::write(&bin, "x").unwrap();
        hooks::install_file(&codex, Agent::Codex, bin.to_str().unwrap()).unwrap();
        let check = hooks_check(Some(&ws), &[(codex.clone(), Agent::Codex)], &[]);
        assert_eq!(check.status, Status::Ok, "{}", check.detail);

        let shared = hooks::shared_settings_path(root);
        hooks::install_file(&shared, Agent::ClaudeCode, bin.to_str().unwrap()).unwrap();
        let check = hooks_check(Some(&ws), &[(codex, Agent::Codex)], &[]);
        assert_eq!(check.status, Status::Warn);
        assert!(
            check.detail.contains("cyber hooks uninstall --workspace"),
            "{}",
            check.detail
        );
    }

    /// Every `cyber hooks install` in `text`, with what follows it.
    fn install_commands(text: &str) -> Vec<&str> {
        text.match_indices("cyber hooks install")
            .map(|(at, _)| &text[at + "cyber hooks install".len()..])
            .collect()
    }

    #[test]
    fn no_fix_is_a_bare_hooks_install() {
        // A new `Agent` variant stops this match from compiling, so it gets
        // a case here.
        let every = |agent: Agent| match agent {
            Agent::ClaudeCode
            | Agent::ClaudeCodeUser
            | Agent::Codex
            | Agent::Cursor
            | Agent::Gemini => agent,
        };
        let agents = [
            Agent::ClaudeCode,
            Agent::ClaudeCodeUser,
            Agent::Codex,
            Agent::Cursor,
            Agent::Gemini,
        ]
        .map(every);
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("cyber-bin");
        fs::write(&bin, "x").unwrap();
        for agent in agents {
            // A binary named cyber that is gone, and one found through PATH.
            for program in [dir.path().join("gone/cyber"), PathBuf::from("cyber")] {
                let file = dir.path().join(format!("{agent:?}.json"));
                hooks::install_file(&file, agent, program.to_str().unwrap()).unwrap();
                let check = hooks_check(None, &[(file.clone(), agent)], &[]);
                assert_eq!(check.status, Status::Warn, "{agent:?}: {}", check.detail);
                let rest = install_commands(&check.detail);
                assert!(!rest.is_empty(), "{agent:?}: {}", check.detail);
                for after in rest {
                    assert!(
                        after.starts_with(" --all") || after.starts_with(" --agent "),
                        "{agent:?}: a bare cyber hooks install in {}",
                        check.detail
                    );
                }
            }
        }
        // The same files through the install check's own text.
        let home = dir.path().join("h");
        fs::create_dir_all(&home).unwrap();
        let sum = hex(&sha256(b"x"));
        fs::write(
            install_record_path(&home),
            format!(
                "{{\"version\":\"0.5.0\",\"binary\":\"{}\",\"sha256\":\"{sum}\"}}",
                bin.display()
            ),
        )
        .unwrap();
        let other = dir.path().join("other-cyber");
        fs::write(&other, "y").unwrap();
        let file = dir.path().join("other.json");
        hooks::install_file(&file, Agent::Codex, other.to_str().unwrap()).unwrap();
        let check = install_check(&home, &[(file, Agent::Codex)], &[], None);
        assert_eq!(check.status, Status::Warn, "{}", check.detail);
        for after in install_commands(&check.detail) {
            assert!(after.starts_with(" --all"), "{}", check.detail);
        }
        let check = bin_path_check(&dir.path().join("none"));
        assert!(
            install_commands(&check.detail).is_empty(),
            "{}",
            check.detail
        );
        assert!(check.detail.contains("cyber start"), "{}", check.detail);
    }

    #[test]
    fn the_install_record_catches_a_replaced_binary() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("h");
        fs::create_dir_all(&home).unwrap();
        assert_eq!(install_check(&home, &[], &[], None).status, Status::Ok);

        let bin = dir.path().join("cyber");
        fs::write(&bin, "release bytes").unwrap();
        let sum = hex(&sha256(b"release bytes"));
        fs::write(
            install_record_path(&home),
            format!(
                "{{\"version\":\"0.5.0\",\"binary\":\"{}\",\"sha256\":\"{sum}\"}}",
                bin.display()
            ),
        )
        .unwrap();
        hooks::write_bin_path(&home, &bin).unwrap();
        assert_eq!(install_check(&home, &[], &[], None).status, Status::Ok);

        // A hook running another binary is a warning.
        let other = dir.path().join("other-cyber");
        fs::write(&other, "other bytes").unwrap();
        let gemini = dir.path().join("gemini.json");
        hooks::install_file(&gemini, Agent::Gemini, other.to_str().unwrap()).unwrap();
        let check = install_check(&home, &[(gemini, Agent::Gemini)], &[], None);
        assert_eq!(check.status, Status::Warn, "{}", check.detail);

        // The binary itself replaced is a problem.
        fs::write(&bin, "tampered").unwrap();
        let check = install_check(&home, &[], &[], None);
        assert_eq!(check.status, Status::Problem);
        assert!(check.detail.contains("not the binary install.sh checked"));
    }

    #[test]
    fn bin_path_missing_or_stale_is_a_warning() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("h");
        assert_eq!(bin_path_check(&home).status, Status::Warn);
        hooks::write_bin_path(&home, &dir.path().join("gone")).unwrap();
        assert_eq!(bin_path_check(&home).status, Status::Warn);
        let bin = dir.path().join("cyber");
        fs::write(&bin, "x").unwrap();
        hooks::write_bin_path(&home, &bin).unwrap();
        assert_eq!(bin_path_check(&home).status, Status::Ok);
    }

    #[test]
    fn the_mcp_server_is_found() {
        let dir = tempfile::tempdir().unwrap();
        let name = names::PROGRAM;
        for key in ["mcpServers", "context_servers"] {
            let file = dir.path().join(format!("{key}.json"));
            fs::write(
                &file,
                format!(r#"{{"{key}": {{"{name}": {{"command": "/opt/bin/{name}"}}, "other": {{"command": "x"}}}}}}"#),
            )
            .unwrap();
            assert_eq!(
                mcp_commands(std::slice::from_ref(&file)),
                [(file, format!("/opt/bin/{name}"))],
                "{key}"
            );
        }
        let none = dir.path().join("none.json");
        fs::write(&none, r#"{"mcpServers": {"other": {"command": "x"}}}"#).unwrap();
        assert!(mcp_commands(&[none]).is_empty());
    }
}
