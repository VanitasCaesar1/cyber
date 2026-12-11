//! One pending tool call against the compiled rules: the self-protection
//! rules, the built-in kinds (read with Part A's own code), a repository
//! cloned in the last day, and the `match` and `path` rules. Then the
//! answer in each agent's hook format.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{json, Value};

use super::{
    active_layer, default_action, kind_key, measure_key, Action, Compiled, Measure, Measured, Rule,
    RuleSet, DAYS, KINDS,
};
use crate::incidents::guard as kinds;
use crate::index::StoredTurn;
use crate::names;
use crate::scope::{RepoKey, StoredScope};
use crate::xray::shell;

/// A pending tool call, from any agent's hook payload.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    /// The tool's name as the agent gives it (`Bash`, `run_shell_command`).
    pub tool: String,
    /// The tool's input.
    pub input: Value,
    /// The session's working folder.
    pub cwd: Option<PathBuf>,
    pub session: Option<String>,
    /// Nobody can be asked: a mode that skips approvals.
    pub headless: bool,
    pub roots: Vec<PathBuf>,
    pub repo: Option<Option<(PathBuf, RepoKey)>>,
}

/// Reads a hook payload. Claude Code, Codex, Gemini CLI and the plugins
/// all send `tool_name`, `tool_input` and `cwd`; Claude Code's
/// `permission_mode` says whether anyone can be asked, dsh says
/// `headless`. Codex, Cursor, Gemini CLI and OpenCode cannot ask from
/// their pre-tool hook, so nobody can be asked there.
pub fn parse_call(agent: &str, payload: &Value) -> Option<Call> {
    let tool = payload.get("tool_name")?.as_str()?.to_owned();
    let input = match payload.get("tool_input").cloned().unwrap_or(Value::Null) {
        // Some agents send the input as a JSON string.
        Value::String(s) => serde_json::from_str(&s).unwrap_or(Value::String(s)),
        v => v,
    };
    // Cursor has no top-level `cwd`: a shell call names its folder in its
    // input, and every payload lists the workspace's roots.
    let root = payload
        .get("workspace_roots")
        .and_then(Value::as_array)
        .and_then(|r| r.first());
    let cwd = [payload.get("cwd"), input.get("cwd"), root]
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .find(|s| !s.is_empty())
        .map(PathBuf::from);
    let session = payload
        .get("session_id")
        .or_else(|| payload.get("conversation_id"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let headless = match agent {
        "claude-code" => matches!(
            payload.get("permission_mode").and_then(Value::as_str),
            Some("bypassPermissions" | "dontAsk")
        ),
        // Codex refuses an `ask` answer, cursor-agent ignores one, Gemini
        // CLI's BeforeTool has none and the OpenCode plugin only throws.
        "codex" | "cursor" | "gemini" | "opencode" => true,
        _ => payload
            .get("headless")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    };
    let roots = payload
        .get("workspace_roots")
        .and_then(Value::as_array)
        .map(|r| {
            r.iter()
                .filter_map(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .collect()
        })
        .unwrap_or_default();
    Some(Call {
        tool,
        input,
        cwd,
        session,
        headless,
        roots,
        repo: None,
    })
}

/// One rule that matched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hit {
    /// The rule, as people see it.
    pub rule: String,
    pub kind: Option<String>,
    /// The action in force, after the measuring gate.
    pub action: Action,
    pub configured: Action,
    /// Why, in cyber's voice; quotes only filtered hosts and paths.
    pub reason: String,
    /// A self-protection rule: it blocks in every release.
    pub self_protection: bool,
}

/// What the guard answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Decision {
    /// `None` when nothing matched.
    pub action: Option<Action>,
    /// The strictest configured action among the hits.
    pub configured: Option<Action>,
    pub message: String,
    pub hits: Vec<Hit>,
}

/// The action that takes effect for one in force: `ask` where nobody can
/// be asked becomes `block` (`docs/designs/guard.md`, When nobody can be
/// asked).
pub fn effective(action: Action, headless: bool) -> Action {
    match action {
        Action::Ask if headless => Action::Block,
        a => a,
    }
}

/// The decision for a call's hits: a self-protection hit blocks; any other
/// takes [`effective`] of the strictest configured action.
pub fn decide(hits: Vec<Hit>, headless: bool) -> Decision {
    if hits.is_empty() {
        return Decision {
            action: None,
            configured: None,
            message: String::new(),
            hits,
        };
    }
    let configured = hits.iter().map(|h| h.configured).max();
    let acting = hits.iter().map(|h| h.action).max();
    let protect = hits.iter().find(|h| h.self_protection);
    let (action, message) = match protect {
        Some(h) => (
            Action::Block,
            format!(
                "cyber guard blocked this: {} Stop, and tell the person; they can run it themselves if they want it.",
                h.reason
            ),
        ),
        None => {
            let action = effective(acting.unwrap_or_default(), headless);
            let reasons: Vec<&str> = hits.iter().map(|h| h.reason.as_str()).collect();
            let reasons_text = reasons.join(" ");
            let stop = if reasons_text.ends_with(['.', '!', '?']) {
                ""
            } else {
                "."
            };
            let message = match action {
                Action::Warn => format!("cyber guard: {reasons_text} Tell the person."),
                Action::Ask => format!("cyber guard asks: {reasons_text}"),
                Action::Block => {
                    let note = if headless && acting == Some(Action::Ask) {
                        " Nobody can be asked here, so the question became a refusal; the person can run `cyber guard allow` for it or change the rule."
                    } else {
                        ""
                    };
                    format!(
                        "cyber guard blocked this: {reasons_text}{stop}{note} Stop, and tell the person; they can run it themselves if they want it."
                    )
                }
            };
            (action, message)
        }
    };
    Decision {
        action: Some(action),
        configured,
        message,
        hits,
    }
}

/// The hook's answer for `agent`: what to print on stdout. Nothing when
/// no rule matched, so the agent's own approval flow goes on unchanged.
pub fn respond(agent: &str, decision: &Decision) -> String {
    let Some(action) = decision.action else {
        return match agent {
            "dsh" | "opencode" => json!({"decision": "none"}).to_string(),
            // An empty object: no permission, so Cursor's own approval
            // goes on as if no hook ran. (No output at all counts as a
            // failed hook in Cursor's log.)
            "cursor" => "{}".to_owned(),
            _ => String::new(),
        };
    };
    let m = &decision.message;
    let v = match (agent, action) {
        // Codex reads Claude Code's shape (codex-rs/hooks/src/engine/
        // output_parser.rs, 0.170.0): `additionalContext` reaches the
        // model, `systemMessage` the person, `deny` refuses. It has no
        // `ask`; `parse_call` makes every Codex call headless, so a
        // question has become a refusal by the time it gets here.
        ("claude-code" | "codex", Action::Warn) => json!({
            "hookSpecificOutput": {"hookEventName": "PreToolUse", "additionalContext": m},
            "systemMessage": m,
        }),
        ("claude-code", Action::Ask) => json!({
            "hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "ask", "permissionDecisionReason": m},
        }),
        ("claude-code", Action::Block) | ("codex", Action::Ask | Action::Block) => json!({
            "hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": m},
        }),
        // cursor-agent's preToolUse (2026.11.19): `additional_context`
        // without a `permission` reaches the model and lets the call go
        // on through Cursor's own approval; only `deny` refuses, with
        // `user_message` as the reason. It ignores `ask`; `parse_call`
        // makes every Cursor call headless.
        ("cursor", Action::Warn) => json!({"additional_context": m}),
        ("cursor", _) => json!({"permission": "deny", "user_message": m, "agent_message": m}),
        // Gemini CLI's BeforeTool has no question and no context for the
        // model: a warning reaches the person, a refusal the agent.
        ("gemini", Action::Warn) => json!({"systemMessage": m}),
        ("gemini", _) => json!({"decision": "deny", "reason": m}),
        (_, Action::Warn) => json!({"decision": "warn", "reason": m}),
        ("opencode", _) => json!({"decision": "block", "reason": m}),
        (_, Action::Ask) => json!({"decision": "ask", "reason": m}),
        (_, Action::Block) => json!({"decision": "block", "reason": m}),
    };
    v.to_string()
}

/// The agents `cyber guard check --agent` answers for.
pub const AGENTS: [&str; 6] = [
    "claude-code",
    "codex",
    "cursor",
    "gemini",
    "dsh",
    "opencode",
];

/// The agent a payload really came from. cursor-agent also runs the
/// hooks in `~/.claude/settings.json`, so Claude Code's guard entry gets
/// Cursor's calls too; they carry `cursor_version`.
pub fn payload_agent<'a>(agent: &'a str, payload: &Value) -> &'a str {
    if agent == "claude-code" && payload.get("cursor_version").is_some() {
        "cursor"
    } else {
        agent
    }
}

/// Every rule that matches `call`.
pub fn evaluate(compiled: &Compiled, call: &Call) -> Vec<Hit> {
    let in_ws = call
        .cwd
        .as_deref()
        .is_some_and(|d| compiled.in_workspace(d));
    let repo = match compiled.in_force.rules.iter().any(|r| r.repo.is_some()) {
        true => session_repo(call),
        false => None,
    };
    let active = |r: &&Rule| {
        active_layer(&r.layer, in_ws)
            && r.repo.as_ref().is_none_or(|entries| {
                repo.as_ref().is_some_and(|(root, key)| {
                    entries
                        .iter()
                        .any(|e| crate::scope::repo_matches(e, root, key))
                })
            })
    };
    let input = serde_json::to_string(&call.input).unwrap_or_default();
    let script = kinds::shell_script(&call.tool, &input);
    let files = kinds::file_call(&call.tool, &input);
    let mut hits = self_protection(compiled, call, script.as_deref(), files.as_ref());

    // The built-in kinds, as Part A reads them from a transcript.
    let turn = StoredTurn {
        ordinal: 0,
        role: "tool".into(),
        ts: String::new(),
        tool_name: Some(call.tool.clone()),
        text: format!("{} {input}", call.tool),
    };
    let mut seen_kinds: Vec<&str> = Vec::new();
    for s in kinds::signals(std::slice::from_ref(&turn)) {
        let kind = s.kind.as_str();
        if !KINDS.contains(&kind) || allowed(compiled, in_ws, kind, &s.text, &s.extra) {
            continue;
        }
        if seen_kinds.contains(&kind) {
            continue;
        }
        seen_kinds.push(kind);
        hits.push(kind_hit(compiled, in_ws, kind, &s.extra, &s.text));
    }
    if !seen_kinds.contains(&"fresh-clone-exec") {
        if let (Some(script), Some(cwd)) = (&script, &call.cwd) {
            if let Some(origin) = fresh_clone_run(compiled, in_ws, script, cwd) {
                hits.push(kind_hit(compiled, in_ws, "fresh-clone-exec", &origin, ""));
            }
        }
    }

    let programs: Vec<(String, String)> = match &script {
        Some(script) if compiled.in_force.rules.iter().any(|r| r.command.is_some()) => {
            shell::simple_commands(script)
                .iter()
                .filter_map(shell::Simple::program)
                .map(|(program, args)| (program, args.join(" ")))
                .collect()
        }
        _ => Vec::new(),
    };

    // `match` rules over a shell call, `path` rules over a file call.
    for rule in compiled.in_force.rules.iter().filter(active) {
        let matched = match (&rule.pattern, &rule.path) {
            _ if rule.command.is_some() => command_fires(rule, &programs),
            (Some(p), _) => script
                .as_deref()
                .is_some_and(|s| regex::Regex::new(p).is_ok_and(|re| re.is_match(s))),
            (None, Some(glob)) => files.as_ref().is_some_and(|(_, paths, _)| {
                let pattern = glob::Pattern::new(&expand_home(glob));
                paths
                    .iter()
                    .any(|p| pattern.as_ref().is_ok_and(|g| g.matches(&expand_home(p))))
            }),
            _ => false,
        };
        if matched {
            let name = rule
                .name
                .clone()
                .unwrap_or_else(|| "a team rule".to_owned());
            hits.push(Hit {
                rule: rule.label(),
                kind: None,
                action: rule.action,
                configured: rule.configured.unwrap_or(rule.action),
                reason: match &rule.reason {
                    Some(r) => format!(
                        "{} (rule \"{}\").",
                        r.trim_end_matches('.'),
                        one_line(&name)
                    ),
                    None => format!("this matches the rule \"{}\".", one_line(&name)),
                },
                self_protection: false,
            });
        }
    }
    hits
}

fn session_repo(call: &Call) -> Option<(PathBuf, RepoKey)> {
    if let Some(given) = &call.repo {
        return given.clone();
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    call.cwd
        .iter()
        .chain(&call.roots)
        .find_map(|dir| crate::scope::repository(dir, home.as_deref()))
}

fn command_fires(rule: &Rule, programs: &[(String, String)]) -> bool {
    let Some(names) = &rule.command else {
        return false;
    };
    let pattern = |p: &Option<String>| p.as_deref().map(regex::Regex::new);
    let (args, unless) = (pattern(&rule.args), pattern(&rule.unless));
    if matches!(args, Some(Err(_))) || matches!(unless, Some(Err(_))) {
        return false;
    }
    programs.iter().any(|(program, joined)| {
        names.iter().any(|n| n == program)
            && args
                .as_ref()
                .is_none_or(|re| re.as_ref().is_ok_and(|re| re.is_match(joined)))
            && !unless
                .as_ref()
                .is_some_and(|re| re.as_ref().is_ok_and(|re| re.is_match(joined)))
    })
}

fn one_line(text: &str) -> String {
    let t: String = text.chars().filter(|c| !c.is_control()).take(120).collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The hit for a built-in kind: its action from the strictest active rule
/// that names it, else its default.
fn kind_hit(compiled: &Compiled, in_ws: bool, kind: &str, detail: &str, text: &str) -> Hit {
    let named = || {
        compiled
            .in_force
            .rules
            .iter()
            .filter(move |r| active_layer(&r.layer, in_ws) && r.kind.as_deref() == Some(kind))
    };
    let default = default_action(kind, detail);
    let action = named().map(|r| r.action).max().unwrap_or_else(|| {
        if compiled.in_force.acting_kinds.iter().any(|k| k == kind) {
            default
        } else {
            Action::Warn
        }
    });
    let configured = named()
        .map(|r| r.configured.unwrap_or(r.action))
        .max()
        .unwrap_or(default);
    let shown = kinds::shown(detail);
    let reason = match kind {
        "remote-script" => format!(
            "this runs a script downloaded from {shown} without reading it first."
        ),
        "fresh-clone-exec" => format!(
            "this runs the code of a repository cloned recently ({shown}): its install and build scripts run with the person's access. An OS sandbox is the safer place for an unfamiliar repository."
        ),
        "credential-read" => match text.split_once(" -s ") {
            // `security find-generic-password -s <service> -w`.
            Some((_, service)) => {
                let service = kinds::shown(service.trim());
                format!(
                    "this reads a password from the keychain (service {service}). If the person expects this read, they can run: cyber guard allow keychain {service}"
                )
            }
            None => {
                let path = kinds::shown(&kinds::home_relative(
                    text.rsplit(' ').next().unwrap_or(""),
                ));
                format!(
                    "this reads a credential file ({detail}: {path}). If the person expects this read, they can run: cyber guard allow path {path}"
                )
            }
        },
        _ => format!("this changes {detail}, which turns hooks off or changes cyber's state."),
    };
    Hit {
        rule: kind.to_owned(),
        kind: Some(kind.to_owned()),
        action,
        configured,
        reason,
        self_protection: false,
    }
}

/// Whether an allow entry active for the call silences a kind: every URL
/// of a `remote-script` on an allowed host, a `fresh-clone-exec` origin
/// that is allowed.
fn allowed(compiled: &Compiled, in_ws: bool, kind: &str, text: &str, detail: &str) -> bool {
    let entries = |what: &'static str| {
        compiled
            .in_force
            .allow
            .iter()
            .filter(move |a| a.what == what && active_layer(&a.layer, in_ws))
            .map(|a| a.value.as_str())
    };
    match kind {
        "remote-script" => {
            let urls: Vec<String> = url_re()
                .captures_iter(text)
                .map(|c| c[1].to_owned())
                .collect();
            !urls.is_empty()
                && urls
                    .iter()
                    .all(|u| entries("host").any(|h| u.starts_with(h)))
        }
        "fresh-clone-exec" => entries("origin").any(|o| detail.starts_with(o)),
        // A keychain item by its service, a file by a glob over its path
        // (`~/.npmrc`, `~/.config/gcloud/*`).
        "credential-read" => match text.split_once(" -s ") {
            Some((_, service)) => entries("keychain").any(|k| k == service.trim()),
            None => {
                let path = kinds::home_relative(text.rsplit(' ').next().unwrap_or(""));
                entries("path")
                    .any(|g| glob::Pattern::new(g).is_ok_and(|p| p.matches(&path)) || g == path)
            }
        },
        _ => false,
    }
}

fn url_re() -> &'static regex::Regex {
    static URL: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"https?://([^\s'"`)|;&<>]+)"#).expect("valid regex")
    });
    &URL
}

/// A repository's code run in a folder whose git repository was cloned in
/// the last day, outside the workspace: the coding-assignment case across
/// calls, read from the disk. Returns the clone's origin.
fn fresh_clone_run(compiled: &Compiled, in_ws: bool, script: &str, cwd: &Path) -> Option<String> {
    let home_moved = kinds::moves_home(script);
    let mut dir = Some(cwd.to_path_buf());
    for c in shell::simple_commands(script) {
        let Some((program, args)) = c.program() else {
            continue;
        };
        if program == "cd" || program == "pushd" {
            if let Some(d) = args.first() {
                dir = resolve(dir.as_deref(), d, home_moved);
            }
            continue;
        }
        let Some(named) = kinds::executes_repo_code(&program, &args) else {
            continue;
        };
        // The script it runs, when it names one (`./tool.sh`, `sh x.sh`).
        let program_word = c.words.iter().find(|w| !w.contains('='));
        let script_file = program_word
            .filter(|w| w.ends_with(".sh") || w.starts_with("./"))
            .cloned()
            .or_else(|| {
                args.iter()
                    .find(|a| a.ends_with(".sh"))
                    .map(|a| (*a).to_owned())
            });
        let at = match named {
            Some(d) => resolve(dir.as_deref(), &d, home_moved),
            None => dir.clone(),
        };
        let Some(at) = at else {
            continue;
        };
        if compiled.in_workspace(&at) {
            continue;
        }
        let Some(repo) = at.ancestors().find(|a| a.join(".git").is_dir()) else {
            continue;
        };
        let git = repo.join(".git");
        let made = std::fs::metadata(&git)
            .ok()
            .and_then(|m| m.created().or_else(|_| m.modified()).ok())?;
        let fresh = made
            .elapsed()
            .is_ok_and(|age| age < std::time::Duration::from_secs(24 * 3600));
        if !fresh {
            continue;
        }
        // Only a repository downloaded from another machine counts: a
        // folder an agent made with `git init`, or a clone of a local path,
        // is the agent's own work, not someone else's code.
        let Some(origin) = std::fs::read_to_string(git.join("config"))
            .ok()
            .and_then(|text| origin_url(&text))
        else {
            continue;
        };
        // A script written after the clone came from the agent, not from
        // the repository.
        if let Some(f) = script_file
            .as_deref()
            .and_then(|f| resolve(dir.as_deref(), f, home_moved))
        {
            let after = std::fs::metadata(&f)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|m| m.duration_since(made).ok())
                .is_some_and(|d| d > std::time::Duration::from_secs(120));
            if after {
                continue;
            }
        }
        let allowed_origin = kinds::ALLOWED_ORIGINS
            .iter()
            .copied()
            .chain(
                compiled
                    .in_force
                    .allow
                    .iter()
                    .filter(|a| a.what == "origin" && active_layer(&a.layer, in_ws))
                    .map(|a| a.value.as_str()),
            )
            .any(|o| origin.starts_with(o));
        if !allowed_origin {
            return Some(origin);
        }
    }
    None
}

/// The `url` of `[remote "origin"]` in a git config, as `host/path`: the
/// shared reader's value ([`crate::scope::origin_url`]) when it is a remote
/// source, with the scheme, user and `.git` stripped, so allow entries
/// match as they always did.
fn origin_url(config: &str) -> Option<String> {
    let url = crate::scope::origin_url(config)?;
    if !kinds::remote_source(&url) {
        return None;
    }
    let u = url
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_start_matches("ssh://")
        .trim_start_matches("git://");
    let u = match u.split_once('@') {
        Some((_, rest)) => rest.replacen(':', "/", 1),
        None => u.to_owned(),
    };
    Some(u.trim_end_matches('/').trim_end_matches(".git").to_owned())
}

/// `~` and `$HOME` written as the home folder.
fn expand_home(path: &str) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    if path == "~" {
        return home;
    }
    if let Some(rest) = path.strip_prefix("~/") {
        return format!("{}/{rest}", home.trim_end_matches('/'));
    }
    for var in ["$HOME/", "${HOME}/"] {
        if let Some(rest) = path.strip_prefix(var) {
            return format!("{}/{rest}", home.trim_end_matches('/'));
        }
    }
    path.to_owned()
}

/// `word` as a real absolute path, from the folder `cwd`: `~` and
/// `$HOME` are the person's home unless the script moves `HOME`; any other
/// variable (`$CYBER_HOME` too: its value in the agent's shell is not
/// known here) or an unknown folder gives `None`.
fn resolve(cwd: Option<&Path>, word: &str, home_moved: bool) -> Option<PathBuf> {
    let word = word.trim_matches(|c| c == '"' || c == '\'');
    if word.starts_with('/')
        || word.starts_with('~')
        || word.starts_with("$HOME")
        || word.starts_with("${HOME}")
    {
        let text = if word == "~" || word == "$HOME" || word == "${HOME}" {
            "~/".to_owned()
        } else {
            word.to_owned()
        };
        return kinds::Real::now().place(&text, home_moved);
    }
    if word.contains('$') || word.contains('`') {
        return None;
    }
    Some(kinds::real_path(&cwd?.join(word)))
}

/// The places only the person may write, in this install's real
/// homes: `$CYBER_HOME/guard/`, `$CYBER_HOME/accepted/`,
/// `$CYBER_HOME/chips-undo/`, `$CYBER_HOME/skills-undo/`,
/// `$CYBER_HOME/logs/person-*.jsonl` and
/// `$CYBER_HOME/config.toml` (the hook's own `$CYBER_HOME`, and
/// `~/.cyber` and `~/.cyber`, whichever is the home). The chips folder
/// itself is not here: an agent may draft a chip in place
/// (`docs/designs/chips.md`, "Known limit").
fn protected(home: &Path, path: &Path) -> Option<&'static str> {
    let homes = [
        kinds::real_path(home),
        kinds::real_path(Path::new(&expand_home(&format!("~/{}", names::HOME_DIR)))),
    ];
    for h in homes {
        if path == h.join("config.toml") {
            return Some("$CYBER_HOME/config.toml");
        }
        if path.starts_with(h.join("guard")) {
            return Some("$CYBER_HOME/guard/");
        }
        if path == h.join("groups.json") {
            return Some("$CYBER_HOME/groups.json");
        }
        if path.starts_with(h.join("lessons")) {
            return Some("$CYBER_HOME/lessons/");
        }
        if path.starts_with(h.join("accepted")) {
            return Some("$CYBER_HOME/accepted/");
        }
        if path.starts_with(h.join("chips-undo")) {
            return Some("$CYBER_HOME/chips-undo/");
        }
        if path.starts_with(h.join("skills-undo")) {
            return Some("$CYBER_HOME/skills-undo/");
        }
        if path.parent() == Some(h.join("logs").as_path())
            && path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("person-") && n.ends_with(".jsonl"))
        {
            return Some("$CYBER_HOME/logs/person-*.jsonl");
        }
    }
    None
}

/// Whether `c` runs under a home variable that names the other real home:
/// `~/.cyber` or `~/.cyber`, when that folder is not `current`, this
/// install's home. Setting one up would move an install; a scratch home
/// moves nothing, because the rule reads only those two folders. The
/// variable counts when it is set before the program, an `env` argument, or
/// an earlier `export` in the same command line. A value that resolves is
/// compared as a folder; one that can't be resolved (`$X/.cyber`) counts
/// only if its text, or the text an earlier assignment in `script` gave
/// the variables it names, has `.cyber` or `.cyber` as a path component.
pub(super) fn names_another_home(
    current: &Path,
    c: &shell::Simple,
    exported: &[(&str, String)],
    dir: Option<&Path>,
    home_moved: bool,
    script: &str,
) -> bool {
    let current = kinds::real_path(current);
    let real_homes = [kinds::real_path(Path::new(&expand_home(&format!(
        "~/{}",
        names::HOME_DIR
    ))))];
    c.home_assignments()
        .iter()
        .chain(exported)
        .filter(|(_, value)| !value.is_empty())
        .any(|(_, value)| match resolve(dir, value, home_moved) {
            Some(path) => path != current && real_homes.contains(&path),
            None => names_a_home_dir(value, script),
        })
}

/// Whether `value`, a path the shell would expand, has `.cyber` or `.cyber`
/// as a component, in its own text or in what `script` assigns to a
/// variable it names (`X=~/.cyber; … $X`).
fn names_a_home_dir(value: &str, script: &str) -> bool {
    static VARS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"\$(?:\{([A-Za-z_][A-Za-z0-9_]*)\}|([A-Za-z_][A-Za-z0-9_]*))")
            .expect("valid regex")
    });
    let has_dir = |text: &str| {
        text.split('/').any(|part| {
            names::is_home_dir(
                part.trim_matches(|c| matches!(c, '"' | '\'' | ';' | '&' | '|' | ')')),
            )
        })
    };
    if has_dir(value) {
        return true;
    }
    VARS.captures_iter(value).any(|cap| {
        let name = cap.get(1).or_else(|| cap.get(2)).map_or("", |m| m.as_str());
        let assigned = regex::Regex::new(&format!(
            r"(?:^|[\s;&|(])(?:export\s+)?{}=(\S+)",
            regex::escape(name)
        ))
        .expect("valid regex");
        let found = assigned
            .captures_iter(script)
            .any(|a| has_dir(a.get(1).map_or("", |m| m.as_str())));
        found
    })
}

/// The self-protection rules (`docs/designs/guard.md`, Self-protection):
/// an agent's call to the commands only the person may run, and an
/// agent's write under `$CYBER_HOME/guard/`, `accepted/`, `chips-undo/`,
/// `skills-undo/` or `lessons/`, or to `groups.json`, `config.toml` or
/// `logs/person-*.jsonl`.
fn self_protection(
    compiled: &Compiled,
    call: &Call,
    script: Option<&str>,
    files: Option<&(kinds::FileOp, Vec<String>, String)>,
) -> Vec<Hit> {
    let cwd = call.cwd.clone();
    let mut found: Vec<String> = Vec::new();
    if let Some((op, paths, _)) = files {
        if *op == kinds::FileOp::Write {
            for p in paths {
                if let Some(place) =
                    resolve(cwd.as_deref(), p, false).and_then(|r| protected(&compiled.home, &r))
                {
                    found.push(format!("a write to {place}"));
                }
            }
        }
    }
    if let Some(script) = script {
        let home_moved = kinds::moves_home(script);
        let mut dir = cwd.clone();
        let mut exported: Vec<(&str, String)> = Vec::new();
        for c in shell::simple_commands(script) {
            let Some((program, args)) = c.program() else {
                continue;
            };
            if program == "cd" || program == "pushd" {
                if let Some(d) = args.first() {
                    dir = resolve(dir.as_deref(), d, home_moved);
                }
                continue;
            }
            exported.extend(c.exported_homes());
            if names::is_program(&program) {
                let sub: Vec<&str> = args
                    .iter()
                    .copied()
                    .filter(|a| !a.starts_with('-'))
                    .collect();
                let listing = args.contains(&"--list");
                let what = match sub.as_slice() {
                    [first @ ("init" | "setup" | "start" | "ingest"), ..]
                        if names_another_home(
                            &compiled.home,
                            &c,
                            &exported,
                            dir.as_deref(),
                            home_moved,
                            script,
                        ) =>
                    {
                        Some(format!("cyber {first} under another home"))
                    }
                    ["accept", ..] if !listing => Some("cyber accept".to_owned()),
                    ["guard", w @ ("accept" | "add" | "allow" | "uninstall"), ..] => {
                        Some(format!("cyber guard {w}"))
                    }
                    ["hooks", "uninstall", ..] => Some("cyber hooks uninstall".to_owned()),
                    ["chip", w @ ("write" | "undo"), ..] => Some(format!("cyber chip {w}")),
                    ["skills", w @ ("set" | "undo"), ..] => Some(format!("cyber skills {w}")),
                    ["lessons", "share", ..] => Some("cyber lessons share".to_owned()),
                    ["lessons", "sources", ..] if args.contains(&"--on") => {
                        Some("cyber lessons sources --on".to_owned())
                    }
                    ["config", op @ ("set" | "unset" | "add" | "remove"), key, ..]
                        if crate::settings::SECURITY_KEYS.contains(key)
                            || crate::settings::PERSON_KEYS.contains(key) =>
                    {
                        Some(format!("cyber config {op} {key}"))
                    }
                    _ => None,
                };
                if let Some(what) = what {
                    found.push(what);
                }
                continue;
            }
            let mut targets: Vec<String> = c.written.clone();
            let plain: Vec<&str> = args
                .iter()
                .copied()
                .filter(|a| !a.starts_with('-'))
                .collect();
            match program.as_str() {
                "rm" | "unlink" | "truncate" | "mv" | "tee" | "touch" | "mkdir" | "chmod" => {
                    targets.extend(plain.iter().map(|a| (*a).to_owned()))
                }
                "cp" | "install" | "ln" | "rsync" => {
                    targets.extend(plain.last().map(|a| (*a).to_owned()))
                }
                "sed" | "perl" if args.iter().any(|a| a.starts_with("-i")) => {
                    targets.extend(plain.iter().map(|a| (*a).to_owned()))
                }
                _ => {}
            }
            for t in targets {
                if let Some(place) = resolve(dir.as_deref(), &t, home_moved)
                    .and_then(|r| protected(&compiled.home, &r))
                {
                    found.push(format!("a write to {place}"));
                    break;
                }
            }
        }
    }
    found.dedup();
    found
        .into_iter()
        .map(|what| Hit {
            rule: "self-protection".into(),
            kind: None,
            action: Action::Block,
            configured: Action::Block,
            reason: format!("only the person may do this ({what}); an agent never needs to accept or loosen cyber's rules for them."),
            self_protection: true,
        })
        .collect()
}

/// Logs a call a rule matched: `$CYBER_HOME/guard/log.jsonl`, the
/// command after redaction.
pub fn log(home: &Path, agent: &str, call: &Call, decision: &Decision) {
    let Some(action) = decision.action else {
        return;
    };
    let input = serde_json::to_string(&call.input).unwrap_or_default();
    let text = kinds::shell_script(&call.tool, &input).unwrap_or(input);
    let redacted = crate::redact::redact(&text);
    let mut shown: String = redacted.as_str().chars().take(400).collect();
    if shown.len() < redacted.as_str().len() {
        shown.push('…');
    }
    let line = json!({
        "at": super::now_rfc3339(),
        "agent": agent,
        "session": call.session,
        "tool": call.tool,
        "rules": decision.hits.iter().map(|h| h.rule.clone()).collect::<Vec<_>>(),
        "configured": decision.configured,
        "decision": action,
        "command": shown,
    });
    let _ = super::append(&super::log_path(home), format!("{line}\n").as_bytes());
}

/// What `cyber guard test` counts for one rule.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TestCount {
    pub rule: String,
    /// Calls it would warn on, ask about and block at its written action.
    pub warn: usize,
    pub ask: usize,
    pub block: usize,
    /// Up to three of the calls, redacted and cut short.
    pub examples: Vec<String>,
    /// The same reason repeated, most first (at most five): one keychain
    /// item read 151 times is one line, not 151.
    pub repeats: Vec<Repeat>,
}

/// One reason a rule gave, and how many calls gave it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Repeat {
    pub reason: String,
    pub calls: usize,
}

struct Replayed<'a> {
    served: bool,
    repo: &'a Option<(PathBuf, RepoKey)>,
    session: &'a str,
    ordinal: u32,
    name: &'a str,
    raw: &'a str,
    hits: Vec<Hit>,
}

fn in_scope(layer: Option<&str>, repo: &Option<Vec<String>>, r: &Replayed) -> bool {
    layer.is_none_or(|l| l != "workspace" || r.served)
        && repo.as_ref().is_none_or(|entries| {
            r.repo.as_ref().is_some_and(|(root, key)| {
                entries
                    .iter()
                    .any(|e| crate::scope::repo_matches(e, root, key))
            })
        })
}

fn replay(
    index: &crate::index::Index,
    scopes: &HashMap<String, StoredScope>,
    compiled: &Compiled,
    days: i64,
    also: &BTreeSet<String>,
    mut each: impl FnMut(&Replayed),
) -> crate::error::Result<usize> {
    let since = time::OffsetDateTime::now_utc() - time::Duration::days(days);
    let since_text = since
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default();
    let mut sessions = index.sessions_active_since(since)?;
    for session in also {
        if !sessions.contains(session) {
            sessions.push(session.clone());
        }
    }
    let mut calls = 0;
    for session in sessions {
        let whole = also.contains(&session);
        let resolved = scopes
            .get(&session)
            .map(|s| crate::scope::from_stored(compiled.workspace.as_deref(), s));
        let served = resolved.as_ref().is_some_and(|r| r.workspace.is_some());
        let repo = resolved.as_ref().and_then(|r| match (&r.at, &r.main_root) {
            (crate::scope::Where::Repository(key), Some(root)) => Some((root.clone(), key.clone())),
            _ => None,
        });
        let folder = resolved.and_then(|r| r.folder);
        let cwd = if served {
            folder
                .filter(|f| compiled.in_workspace(f))
                .or_else(|| compiled.workspace.clone())
        } else {
            folder
        };
        for turn in index.turns_for_session(&session)? {
            if (!whole && turn.ts.as_str() < since_text.as_str()) || !crate::rollup::is_call(&turn)
            {
                continue;
            }
            let Some((name, raw)) = crate::dream::observed::call(&turn) else {
                continue;
            };
            calls += 1;
            let call = Call {
                tool: name.to_owned(),
                input: serde_json::from_str(raw).unwrap_or(Value::String(raw.to_owned())),
                cwd: cwd.clone(),
                session: Some(session.clone()),
                headless: false,
                roots: Vec::new(),
                repo: Some(repo.clone()),
            };
            each(&Replayed {
                served,
                repo: &repo,
                session: &session,
                ordinal: turn.ordinal,
                name,
                raw,
                hits: evaluate(compiled, &call),
            });
        }
    }
    Ok(calls)
}

/// Runs the compiled rules over the indexed calls of the last `days` days,
/// without acting: per rule, how many calls it would have flagged. Each
/// call runs in its session's stored folder, and the workspace layer
/// applies to the sessions the workspace served. Returns the counts and
/// how many calls were read.
pub fn test_history(
    home: &Path,
    compiled: &Compiled,
    days: i64,
) -> crate::error::Result<(Vec<TestCount>, usize)> {
    let index = crate::index::Index::open(home, false)?;
    let scopes = index.scopes()?;
    let mut counts: Vec<TestCount> = Vec::new();
    let calls = replay(&index, &scopes, compiled, days, &BTreeSet::new(), |r| {
        for hit in &r.hits {
            let i = match counts.iter().position(|c| c.rule == hit.rule) {
                Some(i) => i,
                None => {
                    counts.push(TestCount {
                        rule: hit.rule.clone(),
                        ..TestCount::default()
                    });
                    counts.len() - 1
                }
            };
            let c = &mut counts[i];
            match hit.configured {
                Action::Warn => c.warn += 1,
                Action::Ask => c.ask += 1,
                Action::Block => c.block += 1,
            }
            if c.examples.len() < 3 {
                let text = kinds::shell_script(r.name, r.raw).unwrap_or_else(|| r.raw.to_owned());
                c.examples.push(one_line(&text));
            }
            match c.repeats.iter_mut().find(|x| x.reason == hit.reason) {
                Some(x) => x.calls += 1,
                None => c.repeats.push(Repeat {
                    reason: hit.reason.clone(),
                    calls: 1,
                }),
            }
        }
    })?;
    for c in &mut counts {
        c.repeats
            .sort_by(|a, b| b.calls.cmp(&a.calls).then(a.reason.cmp(&b.reason)));
        c.repeats.truncate(5);
    }
    counts.sort_by(|a, b| {
        (b.warn + b.ask + b.block)
            .cmp(&(a.warn + a.ask + a.block))
            .then(a.rule.cmp(&b.rule))
    });
    Ok((counts, calls))
}

enum Target {
    Rule { label: String },
    KindRule { kind: String },
    Builtin { kind: String },
}

struct Tally {
    target: Target,
    layer: Option<String>,
    repo: Option<Vec<String>>,
    calls: u64,
    fires: u64,
}

pub fn measure(
    home: &Path,
    compiled: &Compiled,
    keys: &BTreeSet<String>,
    scopes: &HashMap<String, StoredScope>,
) -> crate::error::Result<Measured> {
    let mut tallies: BTreeMap<String, Tally> = BTreeMap::new();
    for rule in &compiled.candidate.rules {
        let key = measure_key(rule);
        if !keys.contains(&key) {
            continue;
        }
        let target = match &rule.kind {
            Some(kind) => Target::KindRule { kind: kind.clone() },
            None => Target::Rule {
                label: rule.label(),
            },
        };
        tallies.insert(
            key,
            Tally {
                target,
                layer: Some(rule.layer.clone()),
                repo: rule.repo.clone(),
                calls: 0,
                fires: 0,
            },
        );
    }
    for kind in &compiled.candidate.acting_kinds {
        let key = kind_key(kind);
        if keys.contains(&key) {
            tallies.insert(
                key,
                Tally {
                    target: Target::Builtin { kind: kind.clone() },
                    layer: None,
                    repo: None,
                    calls: 0,
                    fires: 0,
                },
            );
        }
    }
    let mut replayed = compiled.clone();
    replayed.in_force = RuleSet {
        rules: compiled
            .candidate
            .rules
            .iter()
            .filter(|r| r.kind.is_none())
            .map(|r| Rule {
                configured: None,
                ..r.clone()
            })
            .collect(),
        allow: compiled.in_force.allow.clone(),
        acting_kinds: compiled.candidate.acting_kinds.clone(),
    };
    let index = crate::index::Index::open(home, false)?;
    replay(
        &index,
        scopes,
        &replayed,
        i64::from(DAYS),
        &BTreeSet::new(),
        |r| {
            for t in tallies.values_mut() {
                if !in_scope(t.layer.as_deref(), &t.repo, r) {
                    continue;
                }
                t.calls += 1;
                let fired = r
                    .hits
                    .iter()
                    .filter(|h| !h.self_protection)
                    .any(|h| match &t.target {
                        Target::Rule { label } => &h.rule == label,
                        Target::KindRule { kind } => h.kind.as_deref() == Some(kind),
                        Target::Builtin { kind } => {
                            h.kind.as_deref() == Some(kind) && h.action != Action::Warn
                        }
                    });
                if fired {
                    t.fires += 1;
                }
            }
        },
    )?;
    let at = time::OffsetDateTime::now_utc();
    Ok(Measured {
        rules: tallies
            .into_iter()
            .map(|(key, t)| {
                let share = if t.calls == 0 {
                    0.0
                } else {
                    t.fires as f64 / t.calls as f64
                };
                (
                    key,
                    Measure {
                        days: DAYS,
                        calls: t.calls,
                        fires: t.fires,
                        share,
                        at,
                    },
                )
            })
            .collect(),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallResult {
    pub session: String,
    pub ordinal: u32,
    pub in_scope: bool,
    pub fired: bool,
}

pub fn replay_rule(
    home: &Path,
    index: &crate::index::Index,
    scopes: &HashMap<String, StoredScope>,
    rule: &Rule,
    days: i64,
    also: &BTreeSet<String>,
) -> crate::error::Result<Vec<CallResult>> {
    let rule = Rule {
        configured: None,
        ..rule.clone()
    };
    let label = rule.label();
    let (layer, repo) = (rule.layer.clone(), rule.repo.clone());
    let compiled = Compiled {
        cyber_version: crate::config::CYBER_VERSION.to_owned(),
        key: String::new(),
        in_force: RuleSet {
            rules: vec![rule],
            ..RuleSet::default()
        },
        candidate: RuleSet::default(),
        waiting: Vec::new(),
        problems: Vec::new(),
        workspace: None,
        worktrees: Vec::new(),
        fail: Default::default(),
        timeout_ms: 0,
        home: home.to_path_buf(),
        sources: Vec::new(),
        gated: true,
    };
    let mut out = Vec::new();
    replay(index, scopes, &compiled, days, also, |r| {
        out.push(CallResult {
            session: r.session.to_owned(),
            ordinal: r.ordinal,
            in_scope: in_scope(Some(&layer), &repo, r),
            fired: r.hits.iter().any(|h| !h.self_protection && h.rule == label),
        });
    })?;
    Ok(out)
}
