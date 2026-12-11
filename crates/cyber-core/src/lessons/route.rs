use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;
use time::OffsetDateTime;

use super::checks::{self, ParamType};
use super::groups::{Group, Source};
use super::{CheckProposal, GuardProposal, Proposal, Replay, Route};
use crate::error::Result;
use crate::guard::{self, Action, Rule};
use crate::index::Index;
use crate::session_meta::{self, TurnKind};

pub const NOISE_BAR: f64 = 0.01;
pub const MIN_CAUGHT: u32 = 2;
pub const VALUE_CHARS: usize = 200;

const GUARD_KEYS: [&str; 6] = ["command", "args", "match", "unless", "path", "action"];
const SHELL_META: [char; 7] = ['`', '$', '|', ';', '&', '>', '<'];

static MODULE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^@?[A-Za-z0-9][A-Za-z0-9._/-]*$").expect("the module pattern is valid")
});

static WORDS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[A-Za-z0-9][A-Za-z0-9 _-]*$").expect("the words pattern is valid")
});

static HOSTISH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(://|\bwww\.|\blocalhost\b|\b\d{1,3}(\.\d{1,3}){3}\b|\b[a-z0-9-]+(\.[a-z0-9-]+)*\.(com|org|net|io|dev|app|co|ai|sh|xyz|me|cloud|gg|ly|info|biz|us|uk|de|in)\b)",
    )
    .expect("the host pattern is valid")
});

pub fn parse_guard(value: &Value) -> std::result::Result<GuardProposal, String> {
    let object = value
        .as_object()
        .ok_or_else(|| "the guard proposal is not an object".to_owned())?;
    if let Some(key) = object.keys().find(|k| !GUARD_KEYS.contains(&k.as_str())) {
        return Err(format!("a guard proposal may not set {key}"));
    }
    let text = |key: &str| -> std::result::Result<Option<String>, String> {
        match object.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) if !s.trim().is_empty() => Ok(Some(s.clone())),
            Some(_) => Err(format!("{key} is not a non-empty string")),
        }
    };
    let command = match object.get("command") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(vec![s.clone()]),
        Some(Value::Array(items)) => Some(
            items
                .iter()
                .map(|v| v.as_str().map(str::to_owned))
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| "command is not a list of program names".to_owned())?,
        ),
        Some(_) => return Err("command is not a list of program names".to_owned()),
    };
    let action = match object.get("action").and_then(Value::as_str) {
        Some("warn") => Action::Warn,
        Some("ask") => Action::Ask,
        Some("block") => Action::Block,
        _ => return Err("action is not warn, ask or block".to_owned()),
    };
    Ok(GuardProposal {
        command,
        args: text("args")?,
        r#match: text("match")?,
        unless: text("unless")?,
        path: text("path")?,
        repo: None,
        action,
    })
}

pub fn parse_check(value: &Value) -> std::result::Result<CheckProposal, String> {
    let object = value
        .as_object()
        .ok_or_else(|| "the check proposal is not an object".to_owned())?;
    if let Some(key) = object
        .keys()
        .find(|k| !["kind", "ecosystem", "params"].contains(&k.as_str()))
    {
        return Err(format!("a check proposal may not set {key}"));
    }
    let name = |key: &str| {
        object
            .get(key)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| format!("{key} is not a string"))
    };
    let mut params = BTreeMap::new();
    match object.get("params") {
        None | Some(Value::Null) => {}
        Some(Value::Object(map)) => {
            for (k, v) in map {
                let v = v
                    .as_str()
                    .ok_or_else(|| format!("parameter {k} is not a string"))?;
                params.insert(k.clone(), v.to_owned());
            }
        }
        Some(_) => return Err("params is not an object".to_owned()),
    }
    Ok(CheckProposal {
        kind: name("kind")?,
        ecosystem: name("ecosystem")?,
        params,
    })
}

pub fn validate_guard(p: &GuardProposal) -> std::result::Result<Rule, String> {
    let mut table = toml::Table::new();
    let strings = |items: &[String]| {
        toml::Value::Array(items.iter().cloned().map(toml::Value::String).collect())
    };
    if let Some(command) = &p.command {
        table.insert("command".to_owned(), strings(command));
    }
    for (key, value) in [
        ("args", &p.args),
        ("match", &p.r#match),
        ("unless", &p.unless),
        ("path", &p.path),
    ] {
        if let Some(value) = value {
            table.insert(key.to_owned(), toml::Value::String(value.clone()));
        }
    }
    if let Some(repo) = &p.repo {
        table.insert("repo".to_owned(), strings(repo));
    }
    table.insert(
        "action".to_owned(),
        toml::Value::String(p.action.to_string()),
    );
    guard::machine_rule_from(table)
}

fn check_value(name: &str, value: &str) -> std::result::Result<(), String> {
    if value.is_empty() || value.chars().count() > VALUE_CHARS {
        return Err(format!(
            "{name} is empty or longer than {VALUE_CHARS} characters"
        ));
    }
    if value.chars().any(char::is_control) {
        return Err(format!("{name} holds a control character"));
    }
    if value.contains(SHELL_META) {
        return Err(format!("{name} holds a shell metacharacter"));
    }
    if HOSTISH.is_match(value) {
        return Err(format!("{name} holds a URL or a host"));
    }
    if crate::redact::redact(value).as_str() != value {
        return Err(format!(
            "{name} holds something that looks like a secret or personal data"
        ));
    }
    Ok(())
}

fn check_type(name: &str, ty: &ParamType, value: &str) -> std::result::Result<(), String> {
    let fits = match ty {
        ParamType::Module => MODULE.is_match(value),
        ParamType::Words => WORDS.is_match(value),
        ParamType::Command(allowed) => allowed.contains(&value),
        ParamType::Regex => !value.contains('\'') && Regex::new(value).is_ok(),
        ParamType::Glob => !value.contains('\'') && glob::Pattern::new(value).is_ok(),
    };
    if fits {
        Ok(())
    } else {
        Err(format!("{name} is not {}", ty.describe()))
    }
}

pub fn validate_check(p: &CheckProposal) -> std::result::Result<String, String> {
    let kind = checks::kind(&p.kind).ok_or_else(|| format!("{} is not a check kind", p.kind))?;
    if !checks::ECOSYSTEMS.contains(&p.ecosystem.as_str()) {
        return Err(format!("{} is not an ecosystem", p.ecosystem));
    }
    let (_, template) = checks::template(&p.kind, &p.ecosystem)
        .ok_or_else(|| format!("{} has no template for {}", p.kind, p.ecosystem))?;
    let wanted: BTreeSet<&str> = kind.params.iter().map(|(name, _)| *name).collect();
    let given: BTreeSet<&str> = p.params.keys().map(String::as_str).collect();
    if wanted != given {
        return Err(format!(
            "{} takes the parameters {}",
            p.kind,
            wanted.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }
    let mut text = template.to_owned();
    for (name, ty) in kind.params {
        let value = &p.params[*name];
        check_value(name, value)?;
        check_type(name, ty, value)?;
        text = text.replace(&format!("{{{name}}}"), value);
    }
    Ok(text)
}

pub fn evidence_repo(index: &Index, group: &Group) -> Option<String> {
    let scopes = index.scopes().ok()?;
    let mut keys = group
        .members
        .iter()
        .filter(|m| m.source == Source::Correction)
        .filter_map(|m| m.session.as_deref())
        .map(|s| {
            scopes
                .get(s)
                .filter(|sc| matches!(sc.kind.as_str(), "repository-remote" | "repository-path"))
                .and_then(|sc| sc.key.clone())
        });
    let first = keys.next()??;
    keys.all(|k| k.as_deref() == Some(first.as_str()))
        .then_some(first)
}

fn root_of(session: &str) -> &str {
    session.split_once("-agent-").map_or(session, |(p, _)| p)
}

pub fn replay(home: &Path, index: &Index, group: &Group, rule: &Rule) -> Result<Replay> {
    let scopes = index.scopes()?;
    let evidence: Vec<(&str, u32)> = group
        .members
        .iter()
        .filter(|m| m.source == Source::Correction)
        .filter_map(|m| Some((m.session.as_deref()?, m.ordinal?)))
        .collect();
    let also: BTreeSet<String> = evidence.iter().map(|(s, _)| (*s).to_owned()).collect();
    let results = guard::replay_rule(home, index, &scopes, rule, i64::from(guard::DAYS), &also)?;
    let mut windows: BTreeMap<&str, Vec<(u32, u32)>> = BTreeMap::new();
    for (session, correcting) in &evidence {
        let turns = index.turns_for_session(session)?;
        let previous = turns
            .iter()
            .filter(|t| t.ordinal < *correcting)
            .filter(|t| {
                session_meta::classify(&t.role, t.tool_name.as_deref(), &t.text)
                    == TurnKind::Request
            })
            .map(|t| t.ordinal)
            .max();
        windows
            .entry(session)
            .or_default()
            .push((previous.map_or(0, |p| p + 1), *correcting));
    }
    let caught = windows
        .iter()
        .filter(|(session, spans)| {
            results.iter().any(|r| {
                r.fired
                    && r.session == **session
                    && spans
                        .iter()
                        .any(|(lo, hi)| r.ordinal >= *lo && r.ordinal < *hi)
            })
        })
        .count();
    let inside = group.sessions();
    let (mut other_calls, mut other_fires) = (0u64, 0u64);
    for r in results
        .iter()
        .filter(|r| r.in_scope && !inside.contains(root_of(&r.session)))
    {
        other_calls += 1;
        if r.fired {
            other_fires += 1;
        }
    }
    let noise = if other_calls == 0 {
        0.0
    } else {
        other_fires as f64 / other_calls as f64
    };
    Ok(Replay {
        days: guard::DAYS,
        evidence_sessions: windows.len() as u32,
        caught: caught as u32,
        other_calls,
        other_fires,
        noise,
        at: OffsetDateTime::now_utc(),
    })
}

pub fn percent(share: f64) -> String {
    let p = share * 100.0;
    let text = if p >= 10.0 {
        format!("{p:.0}")
    } else if p >= 1.0 {
        format!("{p:.1}")
    } else {
        format!("{p:.2}")
    };
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

pub fn judge(replay: &Replay) -> std::result::Result<(), String> {
    if replay.caught < MIN_CAUGHT || replay.caught * 2 < replay.evidence_sessions {
        return Err(format!(
            "a guard rule would catch the corrected call in {} of {} sessions; kept as a line",
            replay.caught, replay.evidence_sessions
        ));
    }
    if replay.noise > NOISE_BAR {
        return Err(format!(
            "a guard rule would fire on {}% of your calls; kept as a line",
            percent(replay.noise)
        ));
    }
    Ok(())
}

pub fn replay_line(replay: &Replay) -> String {
    format!(
        "caught {} of {} corrected calls · fires on {}% of other calls",
        replay.caught,
        replay.evidence_sessions,
        percent(replay.noise)
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Routed {
    pub route: Route,
    pub proposal: Option<Proposal>,
    pub why: Option<String>,
}

fn prose(why: impl Into<String>) -> Routed {
    Routed {
        route: Route::Prose,
        proposal: None,
        why: Some(why.into()),
    }
}

pub fn resolve(
    home: &Path,
    index: &Index,
    group: Option<&Group>,
    route: Option<&Route>,
    proposal: Option<&Value>,
    route_ok: bool,
) -> Routed {
    if !route_ok {
        return prose("the reviewer did not agree with the route; kept as a line");
    }
    match route {
        Some(Route::Prose) => Routed {
            route: Route::Prose,
            proposal: None,
            why: None,
        },
        Some(Route::Guard) => resolve_guard(home, index, group, proposal),
        Some(Route::Check) => resolve_check(proposal),
        _ => prose("the drafter named no usable route; kept as a line"),
    }
}

fn resolve_guard(
    home: &Path,
    index: &Index,
    group: Option<&Group>,
    proposal: Option<&Value>,
) -> Routed {
    let Some(group) = group else {
        return prose("a guard rule cannot be tested without its corrections; kept as a line");
    };
    let mut guard = match proposal.map(parse_guard) {
        Some(Ok(g)) => g,
        Some(Err(why)) => {
            return prose(format!(
                "the guard proposal was not usable: {why}; kept as a line"
            ))
        }
        None => return prose("the guard route had no proposal; kept as a line"),
    };
    guard.repo = evidence_repo(index, group).map(|key| vec![key]);
    let rule = match validate_guard(&guard) {
        Ok(rule) => rule,
        Err(why) => {
            return prose(format!(
                "the guard proposal was not usable: {why}; kept as a line"
            ))
        }
    };
    let replay = match replay(home, index, group, &rule) {
        Ok(r) => r,
        Err(err) => return prose(format!("the replay failed: {err}; kept as a line")),
    };
    if let Err(why) = judge(&replay) {
        return prose(why);
    }
    Routed {
        route: Route::Guard,
        proposal: Some(Proposal {
            guard: Some(guard),
            check: None,
            replay: Some(replay),
        }),
        why: None,
    }
}

fn resolve_check(proposal: Option<&Value>) -> Routed {
    let check = match proposal.map(parse_check) {
        Some(Ok(c)) => c,
        Some(Err(why)) => {
            return prose(format!(
                "the check proposal was not usable: {why}; kept as a line"
            ))
        }
        None => return prose("the check route had no proposal; kept as a line"),
    };
    if let Err(why) = validate_check(&check) {
        return prose(format!(
            "the check proposal was not usable: {why}; kept as a line"
        ));
    }
    Routed {
        route: Route::Check,
        proposal: Some(Proposal {
            guard: None,
            check: Some(check),
            replay: None,
        }),
        why: None,
    }
}
