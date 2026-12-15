use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Deserialize;

use super::{row, sample, Check, Status};
use crate::config::Workspace;
use crate::error::Result;
use crate::hooks::{self, Agent};
use crate::names;
use crate::perms;
use crate::util::{hex, sha256};

#[derive(Debug, Clone, Deserialize)]
pub struct InstallRecord {
    pub version: String,
    pub binary: PathBuf,
    pub sha256: String,
}

pub fn install_record_path(home: &Path) -> PathBuf {
    home.join("install.json")
}

pub fn install_record(home: &Path) -> Option<InstallRecord> {
    let text = fs::read_to_string(install_record_path(home)).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn write_install_record(home: &Path, version: &str, binary: &Path, sha256: &str) -> Result<()> {
    let mut record = fs::read_to_string(install_record_path(home))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|value| match value {
            serde_json::Value::Object(map) => Some(map),
            _ => None,
        })
        .unwrap_or_default();
    for key in ["target", "asset", "asset_sha256"] {
        record.remove(key);
    }
    record.insert("version".to_owned(), version.into());
    record.insert(
        "binary".to_owned(),
        binary.to_string_lossy().into_owned().into(),
    );
    record.insert("sha256".to_owned(), sha256.into());
    let mut text = serde_json::to_string_pretty(&record)
        .map_err(|e| crate::error::Error::Record(e.to_string()))?;
    text.push('\n');
    perms::create_private_dir(home)?;
    crate::util::write_atomic(&install_record_path(home), text.as_bytes())
}

#[derive(Debug, Clone)]
pub struct HookCommand {
    pub file: PathBuf,
    pub agent: Agent,
    pub command: String,
}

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

fn agent_flag(agent: Agent) -> &'static str {
    match agent {
        Agent::ClaudeCode | Agent::ClaudeCodeUser => " --agent claude-code",
        Agent::Codex => " --agent codex",
        Agent::Cursor => " --agent cursor",
        Agent::Gemini => " --agent gemini",
    }
}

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

pub fn guard_check(
    cfg: &crate::config::Config,
    ws: Option<&Workspace>,
    dirs: &crate::hooks::AgentDirs,
    managed: &crate::fleet::managed::Paths,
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
    let mut managed_files = Vec::new();
    for agent in [GuardAgent::ClaudeCode, GuardAgent::Codex] {
        let Some(file) = hooks::managed_guard_file(managed, agent) else {
            continue;
        };
        if let Ok(Some(entry)) = hooks::managed_guard_entry(managed, agent) {
            let program = hooks::command_program(&entry.command).unwrap_or_default();
            if !Path::new(&program).is_file() {
                missing.push(format!(
                    "{} runs {program}, which does not exist",
                    file.display()
                ));
            }
            managed_files.push(format!(
                "{} (managed, {})",
                file.display(),
                match (agent, entry.fail_closed) {
                    (GuardAgent::ClaudeCode, true) => "onFailure block",
                    (GuardAgent::ClaudeCode, false) => "onFailure not set",
                    _ => "Codex has no failure setting",
                }
            ));
        }
    }
    let activity = crate::guard::activity(&cfg.home);
    let mut parts = vec![if installed.is_empty() && managed_files.is_empty() {
        "not installed in any agent (cyber guard install)".to_owned()
    } else if installed.is_empty() {
        format!(
            "installed by the managed hooks: {}",
            managed_files.join(", ")
        )
    } else {
        let mut text = format!(
            "installed in {} of {} agent settings files",
            installed.len(),
            targets.len()
        );
        if !managed_files.is_empty() {
            text.push_str(&format!(" and {}", managed_files.join(", ")));
        }
        text
    }];
    parts.push(format!(
        "rules: {}; fail = {}",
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

pub fn installed_guard_check(home: &Path, dirs: &crate::hooks::AgentDirs) -> Option<Check> {
    use crate::hooks::GuardAgent;
    let loadouts = fs::read_dir(home.join("installed").join("loadouts"))
        .ok()?
        .flatten()
        .filter(|e| e.path().is_dir())
        .count();
    if loadouts == 0 {
        return None;
    }
    let targets = crate::guard::install::targets(dirs, &[GuardAgent::ClaudeCode]);
    let mut bare = Vec::new();
    let mut open = Vec::new();
    for (agent, path) in &targets {
        match hooks::guard_entry(path, *agent) {
            Ok(Some(entry)) if entry.fail_closed => {}
            Ok(Some(_)) => open.push(path.display().to_string()),
            _ => bare.push(path.display().to_string()),
        }
    }
    let count = format!(
        "{loadouts} installed {}",
        if loadouts == 1 { "loadout" } else { "loadouts" }
    );
    let mut problems = Vec::new();
    if !bare.is_empty() {
        problems.push(format!(
            "no guard in {}: cyber claude will not add installed skills there (cyber guard install --yes)",
            bare.join(", ")
        ));
    }
    if !open.is_empty() {
        problems.push(format!(
            "the guard's hook entry in {} allows calls when cyber is missing or crashes, so an installed session is not guarded then; set [guard] fail = \"closed\" and run cyber guard install --yes",
            open.join(", ")
        ));
    }
    Some(if problems.is_empty() {
        row(
            "installed layer",
            Status::Ok,
            format!("{count}; every Claude Code guard entry refuses calls on failure"),
        )
    } else {
        row(
            "installed layer",
            Status::Warn,
            format!("{count}; {}", problems.join("; ")),
        )
    })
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

pub fn bin_path_check(home: &Path) -> Check {
    bin_path_check_within(home, crate::packs::install::ENGINE_PROBE_LIMIT)
}

pub fn bin_path_check_within(home: &Path, limit: std::time::Duration) -> Check {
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
        Some(path) => match crate::packs::install::old_engine_warning(home, &path, limit) {
            Some(old) => row(
                "bin-path",
                Status::Warn,
                format!(
                    "{old}, and the plugins run it; install a newer cyber, then cyber start points {} at it",
                    file.display()
                ),
            ),
            None => row("bin-path", Status::Ok, path.display().to_string()),
        },
    }
}

fn file_sha256(path: &Path) -> Option<String> {
    fs::read(path).ok().map(|bytes| hex(&sha256(&bytes)))
}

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
    use crate::hooks::GuardAgent;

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
    fn a_profile_with_installed_loadouts_is_named_when_its_guard_allows_calls_on_failure() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path();
        let cyber_home = base.join("cyber");
        let user = base.join("user");
        let profile = user.join(".claude");
        fs::create_dir_all(&profile).unwrap();
        let dirs = hooks::AgentDirs {
            user_home: Some(user.clone()),
            claude_config_dir: None,
            codex_home: None,
        };
        assert!(installed_guard_check(&cyber_home, &dirs).is_none());
        fs::create_dir_all(cyber_home.join("installed/loadouts")).unwrap();
        assert!(installed_guard_check(&cyber_home, &dirs).is_none());
        fs::create_dir_all(cyber_home.join("installed/loadouts/web")).unwrap();

        let none = installed_guard_check(&cyber_home, &dirs).unwrap();
        assert_eq!(none.status, Status::Warn);
        assert!(none.detail.starts_with("1 installed loadout; no guard in "));
        assert!(none.detail.contains("will not add installed skills"));

        let settings = hooks::claude_settings_path(&profile);
        let plan = |closed| {
            hooks::guard_plan(
                &settings,
                GuardAgent::ClaudeCode,
                "/opt/cyber",
                2000,
                closed,
            )
            .unwrap()
        };
        plan(false).apply().unwrap();
        let open = installed_guard_check(&cyber_home, &dirs).unwrap();
        assert_eq!(open.status, Status::Warn);
        assert!(
            open.detail.contains(&settings.display().to_string())
                && open
                    .detail
                    .contains("allows calls when cyber is missing or crashes"),
            "{}",
            open.detail
        );
        plan(true).apply().unwrap();
        let closed = installed_guard_check(&cyber_home, &dirs).unwrap();
        assert_eq!(closed.status, Status::Ok);
        assert_eq!(
            closed.detail,
            "1 installed loadout; every Claude Code guard entry refuses calls on failure"
        );
        fs::create_dir_all(cyber_home.join("installed/loadouts/ios")).unwrap();
        assert!(installed_guard_check(&cyber_home, &dirs)
            .unwrap()
            .detail
            .starts_with("2 installed loadouts; "));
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

    fn install_commands(text: &str) -> Vec<&str> {
        text.match_indices("cyber hooks install")
            .map(|(at, _)| &text[at + "cyber hooks install".len()..])
            .collect()
    }

    #[test]
    fn no_fix_is_a_bare_hooks_install() {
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

        let other = dir.path().join("other-cyber");
        fs::write(&other, "other bytes").unwrap();
        let gemini = dir.path().join("gemini.json");
        hooks::install_file(&gemini, Agent::Gemini, other.to_str().unwrap()).unwrap();
        let check = install_check(&home, &[(gemini, Agent::Gemini)], &[], None);
        assert_eq!(check.status, Status::Warn, "{}", check.detail);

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

    #[cfg(unix)]
    #[test]
    fn bin_path_warns_about_a_binary_older_than_the_home_format() {
        use crate::util::{fake_engine, serial};
        let _guard = serial();
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("h");
        fs::create_dir_all(&home).unwrap();
        let limit = std::time::Duration::from_millis(300);
        let bin = dir.path().join("cyber");
        fake_engine(&bin, "echo 'cyber 1.0.0'");
        hooks::write_bin_path(&home, &bin).unwrap();
        assert_eq!(bin_path_check_within(&home, limit).status, Status::Ok);

        fs::write(home.join("format.json"), r#"{"format": 2}"#).unwrap();
        let check = bin_path_check_within(&home, limit);
        assert_eq!(check.status, Status::Warn, "{}", check.detail);
        assert!(
            check.detail.contains("is cyber 1.0.0, older than 1.1.0"),
            "{}",
            check.detail
        );
        assert!(check.detail.contains("cyber start"), "{}", check.detail);

        fake_engine(&bin, "sleep 30");
        let check = bin_path_check_within(&home, limit);
        assert_eq!(check.status, Status::Warn, "{}", check.detail);
        assert!(check.detail.contains("did not answer"), "{}", check.detail);

        fake_engine(&bin, "echo 'cyber 1.1.0'");
        assert_eq!(bin_path_check_within(&home, limit).status, Status::Ok);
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
