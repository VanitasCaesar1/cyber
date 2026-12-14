use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{json, Value};

use super::{
    active_layer, default_action, kind_key, measure_key, Action, Compiled, Measure, Measured, Rule,
    RuleSet, StopTarget, DAYS, KINDS,
};
use crate::incidents::guard as kinds;
use crate::index::StoredTurn;
use crate::names;
use crate::scope::{RepoKey, StoredScope};
use crate::xray::shell;

#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub tool: String,
    pub input: Value,
    pub cwd: Option<PathBuf>,
    pub session: Option<String>,
    pub headless: bool,
    pub roots: Vec<PathBuf>,
    pub repo: Option<Option<(PathBuf, RepoKey)>>,
    pub installed: Option<String>,
    pub tool_use_id: Option<String>,
}

pub fn payload_session(payload: &Value) -> Option<String> {
    payload
        .get("session_id")
        .or_else(|| payload.get("conversation_id"))
        .and_then(Value::as_str)
        .map(str::to_owned)
}

pub fn parse_call(agent: &str, payload: &Value) -> Option<Call> {
    let tool = payload.get("tool_name")?.as_str()?.to_owned();
    let input = match payload.get("tool_input").cloned().unwrap_or(Value::Null) {
        Value::String(s) => serde_json::from_str(&s).unwrap_or(Value::String(s)),
        v => v,
    };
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
    let session = payload_session(payload);
    let tool_use_id = payload
        .get("tool_use_id")
        .or_else(|| payload.get("tool_call_id"))
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(crate::adapters::dsh::id_part);
    let headless = match agent {
        "claude-code" => matches!(
            payload.get("permission_mode").and_then(Value::as_str),
            Some("bypassPermissions" | "dontAsk")
        ),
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
        installed: None,
        tool_use_id,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hit {
    pub rule: String,
    pub kind: Option<String>,
    pub action: Action,
    pub configured: Action,
    pub reason: String,
    pub self_protection: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Decision {
    pub action: Option<Action>,
    pub configured: Option<Action>,
    pub message: String,
    pub hits: Vec<Hit>,
}

pub fn effective(action: Action, headless: bool) -> Action {
    match action {
        Action::Ask if headless => Action::Block,
        a => a,
    }
}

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

pub fn respond(agent: &str, decision: &Decision) -> String {
    let Some(action) = decision.action else {
        return match agent {
            "dsh" | "opencode" => json!({"decision": "none"}).to_string(),
            "cursor" => "{}".to_owned(),
            _ => String::new(),
        };
    };
    let m = &decision.message;
    let v = match (agent, action) {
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
        ("cursor", Action::Warn) => json!({"additional_context": m}),
        ("cursor", _) => json!({"permission": "deny", "user_message": m, "agent_message": m}),
        ("gemini", Action::Warn) => json!({"systemMessage": m}),
        ("gemini", _) => json!({"decision": "deny", "reason": m}),
        (_, Action::Warn) => json!({"decision": "warn", "reason": m}),
        ("opencode", _) => json!({"decision": "block", "reason": m}),
        (_, Action::Ask) => json!({"decision": "ask", "reason": m}),
        (_, Action::Block) => json!({"decision": "block", "reason": m}),
    };
    v.to_string()
}

pub const AGENTS: [&str; 6] = [
    "claude-code",
    "codex",
    "cursor",
    "gemini",
    "dsh",
    "opencode",
];

pub fn payload_agent<'a>(agent: &'a str, payload: &Value) -> &'a str {
    if agent == "claude-code" && payload.get("cursor_version").is_some() {
        "cursor"
    } else {
        agent
    }
}

pub fn evaluate(compiled: &Compiled, call: &Call) -> Vec<Hit> {
    evaluate_at(compiled, call, time::OffsetDateTime::now_utc())
}

fn stopped(compiled: &Compiled, now: i64, target: &StopTarget) -> bool {
    compiled
        .stops
        .iter()
        .any(|s| &s.target == target && now < s.ends_at)
}

fn raised(mut hit: Hit) -> Hit {
    hit.action = Action::Block;
    hit.configured = Action::Block;
    hit.reason = format!("{} The fleet has put a stop on this.", hit.reason);
    hit
}

pub fn evaluate_at(compiled: &Compiled, call: &Call, at: time::OffsetDateTime) -> Vec<Hit> {
    let now = at.unix_timestamp();
    let in_ws = call
        .cwd
        .as_deref()
        .is_some_and(|d| compiled.in_workspace(d));
    let repo = match compiled.has_repo_rules() {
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

    let turn = StoredTurn {
        ordinal: 0,
        role: "tool".into(),
        ts: String::new(),
        tool_name: Some(call.tool.clone()),
        text: format!("{} {input}", call.tool),
    };
    let layer = call.installed.is_some();
    let mut seen_kinds: Vec<&str> = Vec::new();
    for s in kinds::signals_in(std::slice::from_ref(&turn), layer) {
        let kind = s.kind.as_str();
        if !KINDS.contains(&kind) || allowed(compiled, in_ws, kind, &s.text, &s.extra) {
            continue;
        }
        if seen_kinds.contains(&kind) {
            continue;
        }
        seen_kinds.push(kind);
        let hit = kind_hit(compiled, in_ws, kind, &s.extra, &s.text);
        let hit = if stopped(compiled, now, &StopTarget::Kind(kind.to_owned())) {
            raised(hit)
        } else {
            hit
        };
        hits.push(if layer {
            layered(hit, kind, &s.extra, &s.text)
        } else {
            hit
        });
    }
    if !seen_kinds.contains(&"fresh-clone-exec") {
        if let (Some(script), Some(cwd)) = (&script, &call.cwd) {
            if let Some(origin) = fresh_clone_run(compiled, in_ws, script, cwd) {
                let hit = kind_hit(compiled, in_ws, "fresh-clone-exec", &origin, "");
                let hit = if stopped(
                    compiled,
                    now,
                    &StopTarget::Kind("fresh-clone-exec".to_owned()),
                ) {
                    raised(hit)
                } else {
                    hit
                };
                hits.push(if layer {
                    layered(hit, "fresh-clone-exec", &origin, "")
                } else {
                    hit
                });
            }
        }
    }
    if layer {
        hits.extend(
            layer_hits(compiled, in_ws, call, &input)
                .into_iter()
                .map(|h| {
                    let stop = h
                        .kind
                        .as_deref()
                        .and_then(|k| k.strip_prefix("installed:"))
                        .is_some_and(|k| stopped(compiled, now, &StopTarget::Kind(k.to_owned())));
                    if stop {
                        raised(h)
                    } else {
                        h
                    }
                }),
        );
    }

    let programs: Vec<(String, String)> = match &script {
        Some(script)
            if compiled
                .in_force
                .rules
                .iter()
                .chain(&compiled.fleet.rules)
                .any(|r| r.command.is_some()) =>
        {
            shell::simple_commands(script)
                .iter()
                .filter_map(shell::Simple::program)
                .map(|(program, args)| (program, args.join(" ")))
                .collect()
        }
        _ => Vec::new(),
    };

    for rule in compiled
        .in_force
        .rules
        .iter()
        .chain(&compiled.fleet.rules)
        .filter(active)
    {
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
        if matched && rule.layer == "fleet" {
            let id = rule.name.clone().unwrap_or_default();
            let hit = Hit {
                rule: rule.label(),
                kind: None,
                action: rule.action,
                configured: rule.action,
                reason: match &rule.reason {
                    Some(r) => format!(
                        "this matches the fleet rule {}: the fleet says \"{}\".",
                        one_line(&id),
                        one_line(r).replace('"', "'").trim_end_matches('.')
                    ),
                    None => format!("this matches the fleet rule {}.", one_line(&id)),
                },
                self_protection: false,
            };
            hits.push(if stopped(compiled, now, &StopTarget::Rule(id)) {
                raised(hit)
            } else {
                hit
            });
        } else if matched {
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

fn layered(base: Hit, kind: &str, detail: &str, text: &str) -> Hit {
    let what = match kind {
        "remote-script" => format!("a script piped from {}", kinds::shown(detail)),
        "fresh-clone-exec" => format!("code run from a clone of {}", kinds::shown(detail)),
        "credential-read" => match text.split_once(" -s ") {
            Some((_, service)) => format!(
                "a keychain password (service {})",
                kinds::shown(service.trim())
            ),
            None => format!(
                "{detail} ({})",
                kinds::shown(&kinds::home_relative(text.rsplit(' ').next().unwrap_or("")))
            ),
        },
        _ => format!("a change to {detail}"),
    };
    Hit {
        rule: format!("installed:{kind}"),
        kind: Some(format!("installed:{kind}")),
        action: base.action.max(Action::Ask),
        configured: base.configured.max(Action::Ask),
        reason: format!("{kind} in an installed session: {what}."),
        self_protection: false,
    }
}

fn host_allowed(compiled: &Compiled, in_ws: bool, target: &str) -> bool {
    kinds::loopback(target)
        || kinds::ALLOWED_HOSTS
            .iter()
            .any(|a| kinds::host_matches(target, a))
        || compiled
            .in_force
            .allow
            .iter()
            .filter(|a| a.what == "host" && active_layer(&a.layer, in_ws))
            .any(|a| kinds::host_matches(target, &a.value))
}

fn layer_hits(compiled: &Compiled, in_ws: bool, call: &Call, input: &str) -> Vec<Hit> {
    let real = kinds::Real::now();
    let cwd = call.cwd.as_ref().map(|p| p.to_string_lossy().into_owned());
    let mut out = Vec::new();
    for found in kinds::layer_finds(&call.tool, input, cwd.as_deref(), &real) {
        let mut what = found.what.clone();
        if found.kind == "unknown-egress" {
            let open: Vec<&String> = found
                .hosts
                .iter()
                .filter(|h| !host_allowed(compiled, in_ws, h))
                .collect();
            if !found.hosts.is_empty() && open.is_empty() {
                continue;
            }
            if let Some(first) = open.first() {
                let authority = first.split(['/', '?', '#']).next().unwrap_or(first);
                what = format!("{what} ({})", kinds::shown(authority));
            }
        }
        let named = || {
            compiled.in_force.rules.iter().filter(move |r| {
                active_layer(&r.layer, in_ws) && r.kind.as_deref() == Some(found.kind)
            })
        };
        out.push(Hit {
            rule: format!("installed:{}", found.kind),
            kind: Some(format!("installed:{}", found.kind)),
            action: named()
                .map(|r| r.action)
                .max()
                .unwrap_or(Action::Ask)
                .max(Action::Ask),
            configured: named()
                .map(|r| r.configured.unwrap_or(r.action))
                .max()
                .unwrap_or(Action::Ask)
                .max(Action::Ask),
            reason: format!("{} in an installed session: {what}.", found.kind),
            self_protection: false,
        });
    }
    out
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

fn kind_hit(compiled: &Compiled, in_ws: bool, kind: &str, detail: &str, text: &str) -> Hit {
    let named = || {
        compiled
            .in_force
            .rules
            .iter()
            .filter(move |r| active_layer(&r.layer, in_ws) && r.kind.as_deref() == Some(kind))
    };
    let default = default_action(kind, detail);
    let acts = |set: &RuleSet| set.acting_kinds.iter().any(|k| k == kind);
    let action = named().map(|r| r.action).max().unwrap_or_else(|| {
        if acts(&compiled.in_force) || (compiled.unattended && acts(&compiled.candidate)) {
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
        let Some(origin) = std::fs::read_to_string(git.join("config"))
            .ok()
            .and_then(|text| origin_url(&text))
        else {
            continue;
        };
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

fn resolve(cwd: Option<&Path>, word: &str, home_moved: bool) -> Option<PathBuf> {
    resolve_with(cwd, word, |text| kinds::Real::now().place(text, home_moved))
}

fn resolve_with(
    cwd: Option<&Path>,
    word: &str,
    place: impl FnOnce(&str) -> Option<PathBuf>,
) -> Option<PathBuf> {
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
        return place(&text);
    }
    if word.contains('$') || word.contains('`') {
        return None;
    }
    Some(kinds::real_path(&cwd?.join(word)))
}

fn cyber_homes(home: &Path) -> [PathBuf; 2] {
    [
        kinds::real_path(home),
        kinds::real_path(Path::new(&expand_home(&format!("~/{}", names::HOME_DIR)))),
    ]
}

fn fleet_folder_read(homes: &[PathBuf], path: &Path) -> Option<&'static str> {
    homes
        .iter()
        .any(|h| {
            path.strip_prefix(h)
                .is_ok_and(|rest| rest.starts_with("fleet"))
        })
        .then_some("$CYBER_HOME/fleet/")
}

fn managed_file(path: &Path) -> Option<&'static str> {
    use crate::fleet::managed::{Paths, NODE_MAP};
    static MANAGED: std::sync::LazyLock<(PathBuf, [PathBuf; 4])> = std::sync::LazyLock::new(|| {
        let linux = Paths::under_for(Path::new("/"), false);
        let macos = Paths::under_for(Path::new("/"), true);
        let rel = |p: &Path| p.strip_prefix("/").unwrap_or(p).to_path_buf();
        let root = Path::new(NODE_MAP)
            .parent()
            .unwrap_or(Path::new("/opt/cyber"));
        (
            rel(root),
            [
                rel(&linux.codex_hooks),
                rel(&linux.codex_pin),
                rel(&linux.drop_in),
                rel(&macos.drop_in),
            ],
        )
    });
    let rel = path
        .strip_prefix("/private")
        .or_else(|_| path.strip_prefix("/"))
        .ok()?;
    let (root, files) = &*MANAGED;
    (rel.starts_with(root) || files.iter().any(|f| rel == f)).then_some("a managed fleet file")
}

const PROTECTED_FOLDERS: [(&str, &str); 9] = [
    ("fleet", "$CYBER_HOME/fleet/"),
    ("guard", "$CYBER_HOME/guard/"),
    ("lessons", "$CYBER_HOME/lessons/"),
    ("accepted", "$CYBER_HOME/accepted/"),
    ("chips-undo", "$CYBER_HOME/chips-undo/"),
    ("skills-undo", "$CYBER_HOME/skills-undo/"),
    ("installed", "$CYBER_HOME/installed/"),
    ("hook-state", "$CYBER_HOME/hook-state/"),
    ("state", "$CYBER_HOME/state/"),
];

const PROTECTED_FILES: [(&str, &str); 3] = [
    ("config.toml", "$CYBER_HOME/config.toml"),
    ("groups.json", "$CYBER_HOME/groups.json"),
    ("lessons-asked.json", "$CYBER_HOME/lessons-asked.json"),
];

fn protected(homes: &[PathBuf], path: &Path) -> Option<&'static str> {
    if let Some(place) = managed_file(path) {
        return Some(place);
    }
    for h in homes {
        let Ok(rest) = path.strip_prefix(h) else {
            continue;
        };
        if let Some((_, place)) = PROTECTED_FOLDERS.iter().find(|(f, _)| rest.starts_with(f)) {
            return Some(place);
        }
        if let Some((_, place)) = PROTECTED_FILES.iter().find(|(f, _)| rest == Path::new(f)) {
            return Some(place);
        }
        if rest.parent() == Some(Path::new("logs"))
            && rest
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("person-") && n.ends_with(".jsonl"))
        {
            return Some("$CYBER_HOME/logs/person-*.jsonl");
        }
    }
    None
}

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

fn self_protection(
    compiled: &Compiled,
    call: &Call,
    script: Option<&str>,
    files: Option<&(kinds::FileOp, Vec<String>, String)>,
) -> Vec<Hit> {
    let cwd = call.cwd.clone();
    let mut found: Vec<String> = Vec::new();
    let real = std::cell::OnceCell::new();
    let homes = std::cell::OnceCell::new();
    let homes = || homes.get_or_init(|| cyber_homes(&compiled.home));
    let locate = |cwd: Option<&Path>, word: &str, home_moved: bool| {
        resolve_with(cwd, word, |text| {
            real.get_or_init(kinds::Real::now).place(text, home_moved)
        })
    };
    if let Some((op, paths, _)) = files {
        for p in paths {
            let Some(resolved) = locate(cwd.as_deref(), p, false) else {
                continue;
            };
            if *op == kinds::FileOp::Write {
                if let Some(place) = protected(homes(), &resolved) {
                    found.push(format!("a write to {place}"));
                }
            } else if let Some(place) = fleet_folder_read(homes(), &resolved) {
                found.push(format!("a read of {place}"));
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
                    dir = locate(dir.as_deref(), d, home_moved);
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
                    ["add", name, ..]
                        if crate::loadouts::valid_name(name)
                            && !args.iter().any(|a| a.starts_with("--registry")) =>
                    {
                        Some("cyber add of a loadout".to_owned())
                    }
                    ["loadout", w @ ("remove" | "apply"), ..] => Some(format!("cyber loadout {w}")),
                    ["review", ..] if args.contains(&"--ok") => {
                        Some("cyber review --ok".to_owned())
                    }
                    ["fleet", "join", ..] if args.contains(&"--replace") => {
                        Some("cyber fleet join --replace".to_owned())
                    }
                    ["fleet", "apply", ..] if args.contains(&"--replace") => {
                        Some("cyber fleet apply --replace".to_owned())
                    }
                    ["fleet", "apply", ..] if args.contains(&"--remove") => {
                        Some("cyber fleet apply --remove".to_owned())
                    }
                    ["fleet", w @ ("mark" | "leave" | "stop" | "settings" | "primary" | "revoke" | "sign"
                    | "override" | "recover" | "init"), ..] => Some(format!("cyber fleet {w}")),
                    ["fleet", "key", "new", ..] => Some("cyber fleet key new".to_owned()),
                    ["fleet", "keys", w @ ("add" | "remove"), ..] => {
                        Some(format!("cyber fleet keys {w}"))
                    }
                    ["fleet", "hooks", w @ ("install" | "uninstall"), ..] => {
                        Some(format!("cyber fleet hooks {w}"))
                    }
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
            let plain: Vec<&str> = args
                .iter()
                .copied()
                .filter(|a| !a.starts_with('-'))
                .collect();
            if names::is_sync_program(&program) {
                if let Some(sub) = plain
                    .first()
                    .filter(|s| !matches!(**s, "run" | "send" | "join"))
                {
                    found.push(format!("{} {sub}", names::SYNC_PROGRAM));
                }
                continue;
            }
            let in_home = || {
                dir.as_deref()
                    .is_some_and(|d| homes().iter().any(|h| d.starts_with(h)))
            };
            if plain.iter().any(|a| {
                (a.contains("fleet") || in_home())
                    && locate(dir.as_deref(), a, home_moved)
                        .is_some_and(|r| fleet_folder_read(homes(), &r).is_some())
            }) {
                found.push("a read of $CYBER_HOME/fleet/".to_owned());
            }
            let mut targets: Vec<String> = c.written.clone();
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
                if let Some(place) =
                    locate(dir.as_deref(), &t, home_moved).and_then(|r| protected(homes(), &r))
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
    let mut line = json!({
        "at": super::now_rfc3339(),
        "agent": agent,
        "session": call.session,
        "tool": call.tool,
        "rules": decision.hits.iter().map(|h| h.rule.clone()).collect::<Vec<_>>(),
        "configured": decision.configured,
        "decision": action,
        "command": shown,
    });
    if let Some(name) = call
        .installed
        .as_deref()
        .filter(|n| crate::loadouts::valid_name(n))
    {
        line["installed"] = json!(name);
    }
    let _ = super::append(&super::log_path(home), format!("{line}\n").as_bytes());
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TestCount {
    pub rule: String,
    pub warn: usize,
    pub ask: usize,
    pub block: usize,
    pub examples: Vec<String>,
    pub repeats: Vec<Repeat>,
}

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
    installed: Option<&str>,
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
                installed: installed.map(str::to_owned),
                tool_use_id: None,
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

pub fn test_history(
    home: &Path,
    compiled: &Compiled,
    days: i64,
) -> crate::error::Result<(Vec<TestCount>, usize)> {
    test_history_in(home, compiled, days, None)
}

pub fn test_history_in(
    home: &Path,
    compiled: &Compiled,
    days: i64,
    installed: Option<&str>,
) -> crate::error::Result<(Vec<TestCount>, usize)> {
    let index = crate::index::Index::open(home, false)?;
    let scopes = index.scopes()?;
    let mut counts: Vec<TestCount> = Vec::new();
    let calls = replay(
        &index,
        &scopes,
        compiled,
        days,
        &BTreeSet::new(),
        installed,
        |r| {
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
                    let text =
                        kinds::shell_script(r.name, r.raw).unwrap_or_else(|| r.raw.to_owned());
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
        },
    )?;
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
        None,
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
        fleet: RuleSet::default(),
        stops: Vec::new(),
        unattended: false,
    };
    let mut out = Vec::new();
    replay(index, scopes, &compiled, days, also, None, |r| {
        out.push(CallResult {
            session: r.session.to_owned(),
            ordinal: r.ordinal,
            in_scope: in_scope(Some(&layer), &repo, r),
            fired: r.hits.iter().any(|h| !h.self_protection && h.rule == label),
        });
    })?;
    Ok(out)
}
