use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;
use time::OffsetDateTime;
use ulid::Ulid;

use super::checks::{self, ParamType};
use super::groups::{Group, Source};
use super::{
    team, Applied, CheckProposal, GuardProposal, Keeper, Lesson, Proposal, Replay, Route, Status,
};
use crate::config::{self, Config, Entry, Workspace};
use crate::error::{Error, Result};
use crate::guard::{self, Action, Rule};
use crate::hooks::{self, GuardAgent};
use crate::index::Index;
use crate::scope::{self, StoredScope, Where};
use crate::session_meta::{self, TurnKind};

pub const NOISE_BAR: f64 = 0.01;
pub const MIN_CAUGHT: u32 = 2;
pub const VALUE_CHARS: usize = 200;
pub const TEXT_CHARS: usize = 200;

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

pub fn held(rules: &[super::Rule], holding: &BTreeSet<String>) -> BTreeSet<Ulid> {
    rules
        .iter()
        .filter(|r| r.applied_rule.as_ref().is_some_and(|k| holding.contains(k)))
        .map(|r| r.id)
        .collect()
}

pub fn held_by_guard(
    home: &Path,
    installed: &[(PathBuf, GuardAgent)],
    folder: Option<&Path>,
    rules: &[super::Rule],
) -> BTreeSet<Ulid> {
    if !rules.iter().any(|r| r.applied_rule.is_some()) {
        return BTreeSet::new();
    }
    if !installed
        .iter()
        .any(|(settings, agent)| hooks::guard_present(settings, *agent))
    {
        return BTreeSet::new();
    }
    let Some(compiled) = guard::read_trusted(home, folder) else {
        return BTreeSet::new();
    };
    held(rules, &guard::holding(&compiled, folder))
}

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

pub fn guard_table(p: &GuardProposal) -> toml::Table {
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
    table
}

pub fn validate_guard(p: &GuardProposal) -> std::result::Result<Rule, String> {
    guard::machine_rule_from(guard_table(p), "machine")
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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Place {
    pub repository: Option<String>,
    pub workspace: Option<PathBuf>,
}

fn stored_repository(stored: &StoredScope) -> Option<String> {
    matches!(
        stored.kind.as_str(),
        "repository-remote" | "repository-path"
    )
    .then(|| stored.key.clone())
    .flatten()
}

pub fn session_place(
    index: &Index,
    scopes: &HashMap<String, StoredScope>,
    entries: &[Entry],
    session: &str,
) -> Place {
    if let Some(stored) = scopes.get(session) {
        return Place {
            repository: stored_repository(stored),
            workspace: scope::from_stored(entries, stored).workspace,
        };
    }
    let cwd = index
        .source(session)
        .ok()
        .flatten()
        .and_then(|(tool, path)| session_meta::origin(session, &tool, &path).cwd);
    let Some(cwd) = cwd else {
        return Place::default();
    };
    let resolved = scope::resolve(entries, &cwd, config::user_home().as_deref());
    Place {
        repository: match resolved.at {
            Where::Repository(key) => Some(key.key()),
            _ => None,
        },
        workspace: resolved.workspace,
    }
}

pub fn session_repo(
    index: &Index,
    scopes: &HashMap<String, StoredScope>,
    session: &str,
) -> Option<String> {
    session_place(index, scopes, &[], session).repository
}

pub struct Places<'a> {
    index: &'a Index,
    scopes: HashMap<String, StoredScope>,
    entries: Vec<Entry>,
    cache: RefCell<HashMap<String, Place>>,
}

impl<'a> Places<'a> {
    pub fn new(index: &'a Index, entries: Vec<Entry>) -> Result<Places<'a>> {
        Ok(Places {
            index,
            scopes: index.scopes()?,
            entries,
            cache: RefCell::new(HashMap::new()),
        })
    }

    pub fn of(&self, session: &str) -> Place {
        if let Some(place) = self.cache.borrow().get(session) {
            return place.clone();
        }
        let place = session_place(self.index, &self.scopes, &self.entries, session);
        self.cache
            .borrow_mut()
            .insert(session.to_owned(), place.clone());
        place
    }

    pub fn repository(&self, session: &str) -> Option<String> {
        self.of(session).repository
    }
}

pub fn evidence_repo(index: &Index, group: &Group) -> Option<String> {
    let scopes = index.scopes().ok()?;
    let mut keys = group
        .members
        .iter()
        .filter(|m| m.source == Source::Correction)
        .filter_map(|m| m.session.as_deref())
        .map(|s| session_repo(index, &scopes, s));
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

fn plain_line(text: &str) -> Option<&str> {
    let text = text.trim();
    let plain = !text.is_empty()
        && text.chars().count() <= TEXT_CHARS
        && !text.chars().any(char::is_control)
        && !text.contains(['`', '*', '[', ']', '<', '>', '|'])
        && !text.starts_with(['#', '-', '+'])
        && !text.to_ascii_lowercase().starts_with(crate::names::PROGRAM);
    plain.then_some(text)
}

fn first_sentence(text: &str) -> &str {
    let text = text.trim();
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if matches!(c, '.' | '!' | '?') && chars.peek().is_none_or(|(_, n)| n.is_whitespace()) {
            return &text[..at + c.len_utf8()];
        }
    }
    text
}

pub fn text_filter(text: &str) -> Option<String> {
    plain_line(text)
        .or_else(|| plain_line(first_sentence(text)))
        .map(str::to_owned)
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

#[derive(Debug, Clone)]
pub struct AddPlan {
    pub lesson: Lesson,
    pub rule: Rule,
    pub table: toml::Table,
    pub name: String,
    pub reason: String,
    pub replay: Replay,
}

impl AddPlan {
    pub fn text(&self) -> Result<String> {
        guard::rule_table_text(&self.table)
    }

    pub fn team_text(&self) -> Result<String> {
        let mut table = self.table.clone();
        table.remove("repo");
        guard::rule_table_text(&table)
    }

    pub fn measured(&self) -> bool {
        self.replay.other_calls >= guard::MIN_CALLS
    }
}

fn refuse<T>(text: impl Into<String>) -> Result<T> {
    Err(Error::InvalidProposal(text.into()))
}

fn group_for(home: &Path, lesson: &Lesson) -> Result<super::groups::Group> {
    let store = super::groups::Store::load(home)?;
    if let Some(group) = lesson.links.group.and_then(|g| store.get(g)) {
        return Ok(group.clone());
    }
    if lesson.kind != super::Kind::Correction {
        return refuse(format!(
            "lesson {} has no group of corrections to replay a rule on",
            lesson.id
        ));
    }
    Ok(super::groups::Group {
        id: Ulid::generate(),
        reverses: None,
        lesson: Some(lesson.id),
        members: lesson
            .evidence
            .iter()
            .map(|e| {
                super::groups::Member::from_evidence(e, &lesson.terms, super::groups::Matched::New)
            })
            .collect(),
        created: OffsetDateTime::now_utc(),
    })
}

pub fn plan_add(home: &Path, id: Ulid, action: Option<Action>) -> Result<AddPlan> {
    let lesson = super::get(home, id)?;
    if lesson.applied.is_some() || lesson.other.contains_key("applied") {
        return refuse(format!("lesson {id} already has its guard rule added"));
    }
    if !matches!(lesson.status, Status::Pending | Status::Kept) {
        return refuse(format!(
            "lesson {id} is {}; only a pending or kept lesson can be added",
            lesson.status.as_str()
        ));
    }
    if lesson.route != Some(Route::Guard) {
        return refuse(format!("lesson {id} does not have a guard route"));
    }
    if lesson.other.contains_key("proposal") {
        return refuse(format!(
            "lesson {id}'s proposal is one this cyber cannot read"
        ));
    }
    let Some(stored) = lesson.proposal.as_ref().and_then(|p| p.guard.as_ref()) else {
        return refuse(format!("lesson {id} has no guard proposal"));
    };
    let mut value = serde_json::to_value(stored)?;
    if let Some(object) = value.as_object_mut() {
        object.remove("repo");
    }
    let mut guard_proposal = match parse_guard(&value) {
        Ok(p) => p,
        Err(why) => return refuse(format!("lesson {id}'s guard proposal is not usable: {why}")),
    };
    if let Some(action) = action {
        guard_proposal.action = action;
    }
    let group = group_for(home, &lesson)?;
    let index = Index::open(home, false)?;
    guard_proposal.repo = evidence_repo(&index, &group).map(|key| vec![key]);
    let checked = match validate_guard(&guard_proposal) {
        Ok(rule) => rule,
        Err(why) => return refuse(format!("lesson {id}'s guard proposal is not usable: {why}")),
    };
    let replay = replay(home, &index, &group, &checked)?;
    if let Err(why) = judge(&replay) {
        return refuse(format!(
            "{why} ({}); nothing was written",
            replay_line(&replay)
        ));
    }
    let Some(title) = text_filter(&lesson.title) else {
        return refuse(format!(
            "lesson {id}'s title cannot be a rule name: it needs one plain line of at most {TEXT_CHARS} characters"
        ));
    };
    let Some(reason) = text_filter(&lesson.rule) else {
        return refuse(format!(
            "lesson {id}'s rule cannot be a rule reason: it needs one plain line of at most {TEXT_CHARS} characters"
        ));
    };
    let name = format!("{title} [{}]", team::dir_name(id));
    let mut table = guard_table(&guard_proposal);
    table.insert("name".to_owned(), toml::Value::String(name.clone()));
    table.insert("reason".to_owned(), toml::Value::String(reason.clone()));
    let rule = match guard::machine_rule_from(table.clone(), "machine") {
        Ok(rule) => rule,
        Err(why) => return refuse(format!("lesson {id}'s guard rule is not usable: {why}")),
    };
    Ok(AddPlan {
        lesson,
        rule,
        table,
        name,
        reason,
        replay,
    })
}

pub fn apply_add(
    cfg: &Config,
    ws: Option<&Workspace>,
    plan: AddPlan,
    now: OffsetDateTime,
) -> Result<Lesson> {
    let AddPlan {
        mut lesson,
        rule,
        table,
        name,
        replay,
        ..
    } = plan;
    let id = lesson.id;
    if lesson.status == Status::Pending {
        lesson =
            super::keep_rule_by(cfg, ws, id, None, None, false, now, Keeper::Person, None)?.lesson;
    }
    guard::append_machine_rule(&cfg.home, &table)?;
    if crate::fleet::marks::is_primary(&cfg.home) {
        let _ = crate::fleet::marks::record_undecided(
            &cfg.home,
            &crate::fleet::marks::rule_key(&rule),
            now,
        );
    }
    let key = guard::measure_key(&rule);
    let mut measured = guard::Measured::load(&cfg.home);
    measured.rules.insert(
        key.clone(),
        guard::Measure {
            days: replay.days,
            calls: replay.other_calls,
            fires: replay.other_fires,
            share: replay.noise,
            at: replay.at,
        },
    );
    measured.save(&cfg.home)?;
    let receipt = Ulid::generate();
    lesson.applied = Some(Applied {
        at: now,
        by: Keeper::Person,
        receipt,
        where_: "machine".to_owned(),
        rule: key,
        name,
    });
    lesson.updated = now;
    lesson.save(&cfg.home)?;
    super::log_kept(&cfg.home, receipt, &lesson, "guard-add", now)?;
    Ok(lesson)
}
