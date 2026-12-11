//! The guard, Part B (`docs/designs/guard.md`): a check each agent's
//! pre-tool hook runs before a tool call.
//!
//! Rules come from four layers, compiled into one rule set in
//! `$CYBER_HOME/guard/compiled.json`:
//!
//! 1. built-ins in this file and in `incidents::guard` (the kinds, the
//!    built-in allow list, the self-protection rules);
//! 2. machine rules, `$CYBER_HOME/guard/machine.toml`, for every session;
//! 3. the workspace's guard note (`guard_note`, `<notes_dir>/Guard.md` by
//!    default), for a session whose folder is inside the workspace or one
//!    of its worktrees;
//! 4. packs' `Guard.md`, which can add rules and raise actions but never
//!    add allow entries.
//!
//! A new rule set is compared with the one in force, whatever layer
//! changed (`docs/designs/common.md`, rule 3): a rule added, an action
//! raised or an allow entry removed applies at once; a rule removed, an
//! action lowered or an allow entry added waits for `cyber accept`. An
//! edit to a rule's `match`, `command`, `args`, `unless` or `repo` is a
//! removal and an addition. The accepted file
//! holds the hash of the set in force, so a `compiled.json` changed by
//! anything but cyber is noticed and set aside.
//!
//! A rule acts at its action once it is measured under the bar, or the
//! person accepts it (`merge`); until then it warns. An `ask` where nobody
//! can be asked is a `block`.

mod check;
pub mod install;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::accept::{self, Fail};
use crate::config::{Config, Workspace};
use crate::error::{Error, Result};
use crate::util::flatten;

pub use check::{
    decide, effective, evaluate, log, measure, parse_call, payload_agent, replay_rule, respond,
    test_history, Call, CallResult, Decision, Hit, TestCount, AGENTS,
};

/// The kinds a rule can name that the guard checks in this release.
pub const KINDS: [&str; 4] = [
    "remote-script",
    "fresh-clone-exec",
    "credential-read",
    "guard-bypass",
];

/// Kinds the design names for later: a rule may name them, and they do
/// nothing yet.
pub const LATER_KINDS: [&str; 2] = ["unknown-egress", "command-from-fetched"];

/// What a rule does when it matches.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    /// The call runs; the agent (and where the agent allows it, the
    /// person) gets a note.
    #[default]
    Warn,
    /// The person is asked.
    Ask,
    /// The call is refused.
    Block,
}

impl std::fmt::Display for Action {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Action::Warn => "warn",
            Action::Ask => "ask",
            Action::Block => "block",
        })
    }
}

/// One rule in a compiled set.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Rule {
    /// `machine`, `workspace` or `pack:<name>`.
    pub layer: String,
    /// A built-in kind this rule sets the action of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// A regular expression over a shell call's command.
    #[serde(rename = "match", default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    /// A path glob over a file tool's paths (`~` is the home folder).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub args: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unless: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub action: Action,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub configured: Option<Action>,
}

type RuleId = (
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<Vec<String>>,
    Option<String>,
    Option<String>,
    Option<Vec<String>>,
);

impl Rule {
    /// Everything but the action: two rules with one id are the same rule.
    fn id(&self) -> RuleId {
        (
            self.layer.clone(),
            self.kind.clone(),
            self.name.clone(),
            self.pattern.clone(),
            self.path.clone(),
            self.reason.clone(),
            self.command.clone(),
            self.args.clone(),
            self.unless.clone(),
            self.repo.clone(),
        )
    }

    /// How the rule is named to people: its name, kind or pattern, and
    /// its layer.
    pub fn label(&self) -> String {
        let what = self
            .name
            .clone()
            .or_else(|| self.kind.clone())
            .or_else(|| self.pattern.as_ref().map(|p| format!("match {p}")))
            .or_else(|| self.path.as_ref().map(|p| format!("path {p}")))
            .or_else(|| {
                self.command
                    .as_ref()
                    .map(|c| format!("command {}", c.join(", ")))
            })
            .unwrap_or_default();
        format!("{what} ({})", self.layer)
    }
}

/// One allow entry: a host (with an optional path prefix) for
/// `remote-script`, a clone origin for `fresh-clone-exec`, or a keychain
/// service or credential path glob for `credential-read`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Allow {
    pub layer: String,
    /// `host`, `origin`, `keychain` or `path`.
    pub what: String,
    pub value: String,
}

/// A compiled rule set: rules and allow entries, sorted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleSet {
    pub rules: Vec<Rule>,
    pub allow: Vec<Allow>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub acting_kinds: Vec<String>,
}

impl RuleSet {
    fn normalise(&mut self) {
        self.rules.sort();
        self.rules.dedup_by(|a, b| {
            a.id() == b.id() && {
                // Two copies of one rule: the stricter action stays.
                b.action = b.action.max(a.action);
                true
            }
        });
        self.allow.sort();
        self.allow.dedup();
        self.acting_kinds.sort();
        self.acting_kinds.dedup();
    }

    /// The SHA-256 of the set's JSON, as the accepted file records it.
    pub fn hash(&self) -> String {
        let json = serde_json::to_vec(self).expect("a rule set serialises");
        crate::util::hex(&crate::util::sha256(&json))
    }
}

pub const BAR_WRITTEN: f64 = 0.05;
pub const BAR_BUILTIN: f64 = 0.01;
pub const MIN_CALLS: u64 = 200;
pub const DAYS: u32 = 30;

const DEFAULT_ASK_KINDS: [&str; 2] = ["credential-read", "remote-script"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Measure {
    pub days: u32,
    pub calls: u64,
    pub fires: u64,
    pub share: f64,
    #[serde(with = "time::serde::rfc3339")]
    pub at: time::OffsetDateTime,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Measured {
    pub rules: BTreeMap<String, Measure>,
}

impl Measured {
    pub fn path(home: &Path) -> PathBuf {
        dir(home).join("measured.json")
    }

    pub fn load(home: &Path) -> Measured {
        fs::read(Self::path(home))
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, home: &Path) -> Result<()> {
        crate::perms::create_private_dir(&dir(home))?;
        let json = serde_json::to_vec_pretty(&serde_json::json!({
            "protocol": crate::PROTOCOL,
            "rules": self.rules,
        }))?;
        crate::util::write_atomic(&Self::path(home), &json)
    }
}

pub fn measure_key(rule: &Rule) -> String {
    let id = serde_json::to_vec(&rule.id()).expect("a rule id serialises");
    crate::util::hex(&crate::util::sha256(&id))
}

pub fn kind_key(kind: &str) -> String {
    format!("builtin:{kind}")
}

pub struct Gate<'a> {
    pub measured: &'a Measured,
    pub first_acting: bool,
}

fn passes(measured: &Measured, key: &str, bar: f64) -> bool {
    measured
        .rules
        .get(key)
        .is_some_and(|m| m.calls >= MIN_CALLS && m.share <= bar)
}

fn hold_line(label: &str, wanted: Action, m: Option<&Measure>) -> String {
    match m {
        Some(m) if m.calls >= MIN_CALLS => format!(
            "runs as warn: {label} would have {} {:.1}% of your calls in {} days",
            if wanted == Action::Block {
                "blocked"
            } else {
                "asked"
            },
            m.share * 100.0,
            m.days
        ),
        Some(m) => format!("measuring: {label} ({} calls so far)", m.calls),
        None => format!("measuring: {label}"),
    }
}

fn gated(c: &Rule, wanted: Action, floor: Action, gate: &Gate, waiting: &mut Vec<String>) -> Rule {
    let mut out = c.clone();
    out.action = wanted;
    out.configured = None;
    if wanted != Action::Warn && !passes(gate.measured, &measure_key(c), BAR_WRITTEN) {
        out.action = floor;
        out.configured = Some(wanted);
        waiting.push(hold_line(
            &c.label(),
            wanted,
            gate.measured.rules.get(&measure_key(c)),
        ));
    }
    out
}

/// The set in force for an accepted set and a new one, and what waits:
/// rules in either (a removal waits), each at the stricter action (a
/// lowering waits), and only the allow entries in both (an addition
/// waits). An `ask` or `block` the accepted set does not already act at
/// goes through the measuring gate: it acts when its measured share is
/// under the bar, else it runs as `warn` with its written action kept in
/// `configured`.
pub fn merge(accepted: &RuleSet, candidate: &RuleSet, gate: &Gate) -> (RuleSet, Vec<String>) {
    let mut in_force = RuleSet::default();
    let mut waiting = Vec::new();
    for rule in &accepted.rules {
        match candidate.rules.iter().find(|c| c.id() == rule.id()) {
            None => {
                waiting.push(format!("rule removed: {}", rule.label()));
                in_force.rules.push(rule.clone());
            }
            Some(c) => {
                if c.action < rule.action {
                    waiting.push(format!(
                        "action lowered: {} {} → {}",
                        rule.label(),
                        rule.action,
                        c.action
                    ));
                }
                let wanted = rule.action.max(c.action);
                if wanted == rule.action && !gate.first_acting {
                    let mut kept = rule.clone();
                    kept.configured = None;
                    in_force.rules.push(kept);
                } else {
                    let floor = if gate.first_acting {
                        Action::Warn
                    } else {
                        rule.action
                    };
                    in_force
                        .rules
                        .push(gated(c, wanted, floor, gate, &mut waiting));
                }
            }
        }
    }
    for c in &candidate.rules {
        if !accepted.rules.iter().any(|r| r.id() == c.id()) {
            in_force
                .rules
                .push(gated(c, c.action, Action::Warn, gate, &mut waiting));
        }
    }
    for a in &candidate.allow {
        if accepted.allow.contains(a) {
            in_force.allow.push(a.clone());
        } else {
            waiting.push(format!(
                "allow entry added: {} {} ({})",
                a.what, a.value, a.layer
            ));
        }
    }
    for kind in &candidate.acting_kinds {
        let key = kind_key(kind);
        if accepted.acting_kinds.contains(kind) || passes(gate.measured, &key, BAR_BUILTIN) {
            in_force.acting_kinds.push(kind.clone());
        } else {
            waiting.push(hold_line(
                &format!("{kind} (built-in)"),
                Action::Ask,
                gate.measured.rules.get(&key),
            ));
        }
    }
    in_force.normalise();
    (in_force, waiting)
}

pub fn unmeasured(compiled: &Compiled, measured: &Measured) -> BTreeSet<String> {
    let usable = |key: &String| {
        measured
            .rules
            .get(key)
            .is_some_and(|m| m.calls >= MIN_CALLS)
    };
    let held = compiled
        .in_force
        .rules
        .iter()
        .filter(|r| r.configured.is_some())
        .filter(|r| compiled.candidate.rules.iter().any(|c| c.id() == r.id()))
        .map(measure_key);
    let kinds = compiled
        .candidate
        .acting_kinds
        .iter()
        .filter(|k| !compiled.in_force.acting_kinds.contains(k))
        .map(|k| kind_key(k));
    held.chain(kinds).filter(|k| !usable(k)).collect()
}

pub fn measurable(compiled: &Compiled) -> BTreeSet<String> {
    compiled
        .candidate
        .rules
        .iter()
        .filter(|r| r.action != Action::Warn)
        .map(measure_key)
        .chain(compiled.candidate.acting_kinds.iter().map(|k| kind_key(k)))
        .collect()
}

pub fn measure_pending(cfg: &Config, ws: Option<&Workspace>) -> Result<usize> {
    if read_compiled(&cfg.home).is_none() {
        return Ok(0);
    }
    let compiled = current(cfg, ws)?;
    let mut measured = Measured::load(&cfg.home);
    let keys = unmeasured(&compiled, &measured);
    if keys.is_empty() {
        return Ok(0);
    }
    let index = crate::index::Index::open(&cfg.home, false)?;
    let scopes = index.scopes()?;
    drop(index);
    let fresh = measure(&cfg.home, &compiled, &keys, &scopes)?;
    let done = fresh.rules.len();
    measured.rules.extend(fresh.rules);
    measured.save(&cfg.home)?;
    Ok(done)
}

pub fn holding(compiled: &Compiled, folder: Option<&Path>) -> BTreeSet<String> {
    let in_ws = folder.is_some_and(|d| compiled.in_workspace(d));
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let repo = match compiled.in_force.rules.iter().any(|r| r.repo.is_some()) {
        true => folder.and_then(|d| crate::scope::repository(d, home.as_deref())),
        false => None,
    };
    compiled
        .in_force
        .rules
        .iter()
        .filter(|r| r.action != Action::Warn && active_layer(&r.layer, in_ws))
        .filter(|r| {
            r.repo.as_ref().is_none_or(|entries| {
                repo.as_ref().is_some_and(|(root, key)| {
                    entries
                        .iter()
                        .any(|e| crate::scope::repo_matches(e, root, key))
                })
            })
        })
        .map(measure_key)
        .collect()
}

// ---------------------------------------------------------------------------
// Reading rules

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct AllowSpec {
    #[serde(default)]
    hosts: Vec<String>,
    #[serde(default)]
    clone_origins: Vec<String>,
    /// Keychain items `credential-read` may read, by service.
    #[serde(default)]
    keychain: Vec<String>,
    /// Credential files `credential-read` may read: globs over the path,
    /// `~` for the home folder.
    #[serde(default)]
    paths: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleSpec {
    kind: Option<String>,
    name: Option<String>,
    #[serde(rename = "match")]
    pattern: Option<String>,
    path: Option<String>,
    command: Option<OneOrMany>,
    args: Option<String>,
    unless: Option<String>,
    repo: Option<Vec<String>>,
    action: Action,
    reason: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl OneOrMany {
    fn names(self) -> Vec<String> {
        match self {
            OneOrMany::One(name) => vec![name],
            OneOrMany::Many(names) => names,
        }
    }
}

/// The fenced `cyber-guard` blocks of a note, in order.
pub fn fenced_blocks(note: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut open: Option<(String, Vec<&str>)> = None;
    for line in note.lines() {
        let t = line.trim_start();
        match &mut open {
            None => {
                for fence in ["```", "~~~"] {
                    if let Some(info) = t.strip_prefix(fence) {
                        if info
                            .trim_start_matches(fence.chars().next().unwrap())
                            .trim()
                            == "cyber-guard"
                        {
                            let run: String = t
                                .chars()
                                .take_while(|c| *c == fence.chars().next().unwrap())
                                .collect();
                            open = Some((run, Vec::new()));
                        }
                    }
                }
            }
            Some((run, lines)) => {
                if t.starts_with(run.as_str())
                    && t.trim_start_matches(run.chars().next().unwrap())
                        .trim()
                        .is_empty()
                {
                    out.push(lines.join("\n"));
                    open = None;
                } else {
                    lines.push(line);
                }
            }
        }
    }
    out
}

const BLOCK_KEYS: &[&str] = &["allow", "rule"];
const ALLOW_KEYS: &[&str] = &["hosts", "clone_origins", "keychain", "paths"];
const RULE_KEYS: &[&str] = &[
    "kind", "name", "match", "path", "command", "args", "unless", "repo", "action", "reason",
];

pub const KEY_SINCE: &[(&str, &str)] = &[
    ("command", "1.2.0"),
    ("args", "1.2.0"),
    ("unless", "1.2.0"),
    ("repo", "1.2.0"),
];

pub fn note_floor(note: &str) -> Option<(&'static str, &'static str)> {
    let mut newest: Option<(&'static str, &'static str)> = None;
    for block in fenced_blocks(note) {
        let Ok(table) = toml::from_str::<toml::Table>(&block) else {
            continue;
        };
        let Some(toml::Value::Array(rules)) = table.get("rule") else {
            continue;
        };
        for key in rules
            .iter()
            .filter_map(|r| r.as_table())
            .flat_map(|t| t.keys())
        {
            let Some(&(k, v)) = KEY_SINCE.iter().find(|(k, _)| k == key) else {
                continue;
            };
            let later = newest.is_none_or(|(_, n)| {
                crate::config::parse_version(v) > crate::config::parse_version(n)
            });
            if later {
                newest = Some((k, v));
            }
        }
    }
    newest
}

/// Reads one block's TOML into rules and allow entries for `layer`,
/// adding a line to `problems` for anything it cannot use.
fn read_block(text: &str, layer: &str, from: &str, set: &mut RuleSet, problems: &mut Vec<String>) {
    let table: toml::Table = match toml::from_str(text) {
        Ok(table) => table,
        Err(e) => {
            problems.push(format!(
                "{from}: a cyber-guard block does not parse: {}",
                flatten(&e.to_string())
            ));
            return;
        }
    };
    for key in table.keys().filter(|k| !BLOCK_KEYS.contains(&k.as_str())) {
        problems.push(format!("{from}: unknown table [{key}]; skipped"));
    }
    let allow = read_allow(table.get("allow"), from, problems);
    let rules: &[toml::Value] = match table.get("rule") {
        None => &[],
        Some(toml::Value::Array(rules)) => rules,
        Some(_) => {
            problems.push(format!(
                "{from}: rule is not a list of [[rule]] tables; skipped"
            ));
            &[]
        }
    };
    let spec_rules: Vec<RuleSpec> = rules
        .iter()
        .enumerate()
        .filter_map(|(i, entry)| read_rule(entry, i, from, problems))
        .collect();
    let packs = layer.starts_with("pack:");
    if packs
        && !(allow.hosts.is_empty()
            && allow.clone_origins.is_empty()
            && allow.keychain.is_empty()
            && allow.paths.is_empty())
    {
        problems.push(format!(
            "{from}: a pack cannot add allow entries; they are ignored"
        ));
    }
    if !packs {
        for (what, values) in [
            ("host", &allow.hosts),
            ("origin", &allow.clone_origins),
            ("keychain", &allow.keychain),
            ("path", &allow.paths),
        ] {
            for v in values {
                let v = v
                    .trim()
                    .trim_start_matches("https://")
                    .trim_start_matches("http://");
                if v.is_empty() {
                    continue;
                }
                set.allow.push(Allow {
                    layer: layer.to_owned(),
                    what: what.to_owned(),
                    value: v.to_owned(),
                });
            }
        }
    }
    for r in spec_rules {
        if let Some(kind) = &r.kind {
            if !KINDS.contains(&kind.as_str()) && !LATER_KINDS.contains(&kind.as_str()) {
                problems.push(format!("{from}: unknown kind {kind:?}"));
                continue;
            }
        }
        if let Some(p) = &r.pattern {
            if let Err(e) = regex::Regex::new(p) {
                problems.push(format!(
                    "{from}: match {p:?} is not a regular expression: {}",
                    flatten(&e.to_string())
                ));
                continue;
            }
        }
        if let Some(p) = &r.path {
            if glob::Pattern::new(p).is_err() {
                problems.push(format!("{from}: path {p:?} is not a glob"));
                continue;
            }
        }
        let command = r.command.map(OneOrMany::names);
        if let Some(names) = &command {
            let bad = names
                .iter()
                .find(|n| n.is_empty() || n.contains('/') || n.chars().any(char::is_whitespace));
            if names.is_empty() || bad.is_some() {
                problems.push(format!(
                    "{from}: command {names:?} needs one or more program names, without a folder"
                ));
                continue;
            }
        }
        let bad_pattern = [("args", &r.args), ("unless", &r.unless)]
            .into_iter()
            .find_map(|(key, p)| {
                let p = p.as_ref()?;
                let e = regex::Regex::new(p).err()?;
                Some(format!(
                    "{from}: {key} {p:?} is not a regular expression: {}",
                    flatten(&e.to_string())
                ))
            });
        if let Some(problem) = bad_pattern {
            problems.push(problem);
            continue;
        }
        if let Some(entries) = &r.repo {
            let what = if layer != "machine" {
                Some("repo is allowed only in machine.toml, since a committed note would name a folder on one machine")
            } else if r.kind.is_some() {
                Some("repo needs match, path or command; a kind's reach is set by its allow lists")
            } else if entries.is_empty() || !entries.iter().all(|e| crate::scope::is_repo_entry(e))
            {
                Some("repo needs remotes (github.com/org/name) or folders (/… or ~/…)")
            } else {
                None
            };
            if let Some(what) = what {
                problems.push(format!("{from}: {what}; rule skipped"));
                continue;
            }
        }
        set.rules.push(Rule {
            layer: layer.to_owned(),
            kind: r.kind,
            name: r.name,
            pattern: r.pattern,
            path: r.path,
            command,
            args: r.args,
            unless: r.unless,
            repo: r.repo,
            reason: r.reason,
            action: r.action,
            configured: None,
        });
    }
}

pub fn machine_rule_from(spec: toml::Table) -> std::result::Result<Rule, String> {
    let mut wrapper = toml::Table::new();
    wrapper.insert(
        "rule".to_owned(),
        toml::Value::Array(vec![toml::Value::Table(spec)]),
    );
    let text = toml::to_string(&wrapper).map_err(|e| e.to_string())?;
    let mut set = RuleSet::default();
    let mut problems = Vec::new();
    read_block(&text, "machine", "the proposal", &mut set, &mut problems);
    match (set.rules.pop(), problems.into_iter().next()) {
        (_, Some(problem)) => Err(problem),
        (Some(rule), None) => Ok(rule),
        (None, None) => Err("the proposal is not a rule".to_owned()),
    }
}

fn read_allow(value: Option<&toml::Value>, from: &str, problems: &mut Vec<String>) -> AllowSpec {
    let Some(value) = value else {
        return AllowSpec::default();
    };
    let Some(table) = value.as_table() else {
        problems.push(format!("{from}: allow is not a table; skipped"));
        return AllowSpec::default();
    };
    let mut known = toml::Table::new();
    for (key, v) in table {
        if ALLOW_KEYS.contains(&key.as_str()) {
            known.insert(key.clone(), v.clone());
        } else {
            problems.push(format!(
                "{from}: [allow] uses {key}, which this Cyber does not know; skipped"
            ));
        }
    }
    match toml::Value::Table(known).try_into() {
        Ok(allow) => allow,
        Err(e) => {
            problems.push(format!(
                "{from}: [allow] cannot be read: {}; skipped",
                flatten(&e.to_string())
            ));
            AllowSpec::default()
        }
    }
}

fn read_rule(
    entry: &toml::Value,
    index: usize,
    from: &str,
    problems: &mut Vec<String>,
) -> Option<RuleSpec> {
    let label = match entry.get("name").and_then(toml::Value::as_str) {
        Some(name) => format!("rule {name:?}"),
        None => format!("rule #{}", index + 1),
    };
    let Some(table) = entry.as_table() else {
        problems.push(format!("{from}: {label} is not a table; skipped"));
        return None;
    };
    let unknown: Vec<&str> = table
        .keys()
        .map(String::as_str)
        .filter(|k| !RULE_KEYS.contains(k))
        .collect();
    if !unknown.is_empty() {
        problems.push(format!(
            "{from}: {label} uses {}, which this Cyber does not know; skipped",
            unknown.join(", ")
        ));
        return None;
    }
    let matchers = ["kind", "match", "path", "command"]
        .iter()
        .filter(|k| table.contains_key(**k))
        .count();
    if matchers != 1 {
        let what = if matchers == 0 {
            "has no matcher (kind, match, path or command)"
        } else {
            "has more than one matcher (kind, match, path or command)"
        };
        problems.push(format!("{from}: {label} {what}; skipped"));
        return None;
    }
    if !table.contains_key("command") {
        if let Some(key) = ["args", "unless"]
            .into_iter()
            .find(|k| table.contains_key(*k))
        {
            problems.push(format!(
                "{from}: {label} uses {key}, which needs command; skipped"
            ));
            return None;
        }
    }
    match entry.clone().try_into() {
        Ok(spec) => Some(spec),
        Err(e) => {
            problems.push(format!(
                "{from}: {label} cannot be read: {}; skipped",
                flatten(&e.to_string())
            ));
            None
        }
    }
}

/// `$CYBER_HOME/guard/`.
pub fn dir(home: &Path) -> PathBuf {
    home.join("guard")
}

/// `$CYBER_HOME/guard/machine.toml`: the person's own rules, in the
/// format of a `cyber-guard` block.
pub fn machine_path(home: &Path) -> PathBuf {
    dir(home).join("machine.toml")
}

pub fn rule_table_text(rule: &toml::Table) -> Result<String> {
    let mut wrapper = toml::Table::new();
    wrapper.insert(
        "rule".to_owned(),
        toml::Value::Array(vec![toml::Value::Table(rule.clone())]),
    );
    toml::to_string(&wrapper).map_err(|e| Error::InvalidProposal(e.to_string()))
}

pub fn append_machine_rule(home: &Path, rule: &toml::Table) -> Result<()> {
    let table = rule_table_text(rule)?;
    let path = machine_path(home);
    let mut text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(Error::io_at(&path, e)),
    };
    if !text.is_empty() {
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text.push('\n');
    }
    text.push_str(&table);
    crate::perms::create_private_dir(&dir(home))?;
    crate::util::write_atomic(&path, text.as_bytes())
}

fn is_table_header(line: &str) -> bool {
    let line = line.trim();
    let line = line
        .split_once('#')
        .map_or(line, |(head, _)| head)
        .trim_end();
    line.starts_with('[') && line.ends_with(']') && !line.contains(['=', ','])
}

fn opens_multiline(line: &str, open: Option<&'static str>) -> Option<&'static str> {
    let mut open = open;
    let mut rest = line;
    loop {
        match open {
            Some(delim) => match rest.find(delim) {
                Some(at) => {
                    rest = &rest[at + 3..];
                    open = None;
                }
                None => return open,
            },
            None => {
                let basic = rest.find("\"\"\"");
                let literal = rest.find("'''");
                let hash = rest.find('#');
                let (at, delim) = match (basic, literal) {
                    (Some(b), Some(l)) if b < l => (b, "\"\"\""),
                    (Some(_), Some(l)) => (l, "'''"),
                    (Some(b), None) => (b, "\"\"\""),
                    (None, Some(l)) => (l, "'''"),
                    (None, None) => return None,
                };
                if hash.is_some_and(|h| h < at) {
                    return None;
                }
                rest = &rest[at + 3..];
                open = Some(delim);
            }
        }
    }
}

pub fn remove_machine_rule(home: &Path, name_suffix: &str) -> Result<bool> {
    let path = machine_path(home);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(Error::io_at(&path, e)),
    };
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut headers = Vec::new();
    let mut open = None;
    for (i, line) in lines.iter().enumerate() {
        if open.is_none() && is_table_header(line) {
            headers.push(i);
        }
        open = opens_multiline(line, open);
    }
    let blank = |line: &str| line.trim().is_empty();
    let comment = |line: &str| line.trim_start().starts_with('#');
    let mut drop = vec![false; lines.len()];
    let mut removed = false;
    for (n, &start) in headers.iter().enumerate() {
        if !lines[start].trim_start().starts_with("[[rule]]") {
            continue;
        }
        let end = headers.get(n + 1).copied().unwrap_or(lines.len());
        let body = lines[start..end].concat();
        let named = toml::from_str::<toml::Table>(&body)
            .ok()
            .and_then(|t| {
                t.get("rule")?
                    .as_array()?
                    .first()?
                    .get("name")?
                    .as_str()
                    .map(|name| name.ends_with(name_suffix))
            })
            .unwrap_or(false);
        if !named {
            continue;
        }
        let mut content_end = end;
        while content_end > start + 1
            && (blank(lines[content_end - 1]) || comment(lines[content_end - 1]))
        {
            content_end -= 1;
        }
        let mut cut_to = content_end;
        while cut_to < end && blank(lines[cut_to]) {
            cut_to += 1;
        }
        let mut cut_from = start;
        if cut_to == lines.len() && start > 0 && blank(lines[start - 1]) {
            cut_from = start - 1;
        }
        for flag in &mut drop[cut_from..cut_to] {
            *flag = true;
        }
        removed = true;
    }
    if !removed {
        return Ok(false);
    }
    let kept: String = lines
        .iter()
        .zip(&drop)
        .filter(|(_, d)| !**d)
        .map(|(l, _)| *l)
        .collect();
    crate::util::write_atomic(&path, kept.as_bytes())?;
    Ok(true)
}

/// `$CYBER_HOME/guard/compiled.json`.
pub fn compiled_path(home: &Path) -> PathBuf {
    dir(home).join("compiled.json")
}

/// The packs' guard notes: `<workspace>/.cyber/packs/<name>/Guard.md`.
fn pack_notes(ws: &Workspace) -> Vec<(String, PathBuf)> {
    let packs = ws.cyber_dir().join("packs");
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(&packs) {
        for e in entries.flatten() {
            let note = e.path().join("Guard.md");
            if note.is_file() {
                out.push((e.file_name().to_string_lossy().into_owned(), note));
            }
        }
    }
    out.sort();
    out
}

/// The rules every layer gives now, and what could not be read.
pub fn candidate(home: &Path, ws: Option<&Workspace>) -> (RuleSet, Vec<String>) {
    let mut set = RuleSet::default();
    let mut problems = Vec::new();
    let machine = machine_path(home);
    match fs::read_to_string(&machine) {
        Ok(text) => read_block(
            &text,
            "machine",
            &machine.display().to_string(),
            &mut set,
            &mut problems,
        ),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => problems.push(format!("{}: {e}", machine.display())),
    }
    if let Some(ws) = ws {
        let note = ws.guard_note_path();
        match fs::read_to_string(&note) {
            Ok(text) => {
                for block in fenced_blocks(&text) {
                    read_block(
                        &block,
                        "workspace",
                        &note.display().to_string(),
                        &mut set,
                        &mut problems,
                    );
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => problems.push(format!("{}: {e}", note.display())),
        }
        for (name, note) in pack_notes(ws) {
            if let Ok(text) = fs::read_to_string(&note) {
                for block in fenced_blocks(&text) {
                    read_block(
                        &block,
                        &format!("pack:{name}"),
                        &note.display().to_string(),
                        &mut set,
                        &mut problems,
                    );
                }
            }
        }
    }
    set.acting_kinds = DEFAULT_ASK_KINDS.iter().map(|k| (*k).to_owned()).collect();
    set.normalise();
    (set, problems)
}

// ---------------------------------------------------------------------------
// The compiled set

/// A file the compiled set was read from, and its size and change time
/// then: when any differs, the set is compiled again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub path: PathBuf,
    pub stamp: Option<(u64, i128)>,
}

fn stamp(path: &Path) -> Option<(u64, i128)> {
    let m = fs::metadata(path).ok()?;
    let modified = m.modified().ok()?;
    let ns = match modified.duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => d.as_nanos() as i128,
        Err(e) => -(e.duration().as_nanos() as i128),
    };
    Some((m.len(), ns))
}

/// `$CYBER_HOME/guard/compiled.json`: what `cyber guard check` reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Compiled {
    /// The cyber that compiled it; another one compiles again.
    pub cyber_version: String,
    /// The accepted file's key.
    pub key: String,
    /// The rules in force.
    pub in_force: RuleSet,
    /// The rules the layers give now.
    pub candidate: RuleSet,
    /// What waits for `cyber accept`.
    pub waiting: Vec<String>,
    /// What could not be read.
    pub problems: Vec<String>,
    /// The workspace, and its worktrees: where the workspace layer applies.
    pub workspace: Option<PathBuf>,
    pub worktrees: Vec<PathBuf>,
    /// `[guard] fail` and `timeout_ms` in force.
    pub fail: Fail,
    pub timeout_ms: u64,
    /// `$CYBER_HOME`, resolved, for the self-protection rules.
    pub home: PathBuf,
    pub sources: Vec<Source>,
    #[serde(default)]
    pub gated: bool,
}

impl Compiled {
    /// Whether every source is as it was when this was compiled.
    pub fn is_fresh(&self) -> bool {
        self.cyber_version == crate::config::CYBER_VERSION
            && self.sources.iter().all(|s| stamp(&s.path) == s.stamp)
    }

    /// Whether `dir` is inside the workspace or one of its worktrees.
    pub fn in_workspace(&self, dir: &Path) -> bool {
        self.workspace
            .iter()
            .chain(&self.worktrees)
            .any(|root| dir.starts_with(root))
    }
}

/// The worktrees of the git repository at `root`, read from
/// `.git/worktrees/*/gitdir` without running git.
fn worktrees(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(root.join(".git").join("worktrees")) {
        for e in entries.flatten() {
            if let Ok(text) = fs::read_to_string(e.path().join("gitdir")) {
                if let Some(tree) = Path::new(text.trim()).parent() {
                    out.push(fs::canonicalize(tree).unwrap_or_else(|_| tree.to_path_buf()));
                }
            }
        }
    }
    out.sort();
    out
}

/// Reads `compiled.json`; `None` when it is missing or does not parse.
pub fn read_compiled(home: &Path) -> Option<Compiled> {
    let text = fs::read(compiled_path(home)).ok()?;
    serde_json::from_slice(&text).ok()
}

pub fn read_trusted(home: &Path) -> Option<Compiled> {
    read_compiled(home).filter(|c| {
        c.is_fresh()
            || accept::load(home, &c.key)
                .ok()
                .flatten()
                .and_then(|a| a.guard_rules)
                .is_some_and(|hash| hash == c.in_force.hash())
    })
}

/// Compiles the rule set for the configuration and its workspace, applies
/// rule 3 against the set in force, records the result as accepted, and
/// writes `compiled.json`.
pub fn compile(cfg: &Config, ws: Option<&Workspace>) -> Result<Compiled> {
    compile_with(cfg, ws, false)
}

/// Accepts the rule set the layers give now: `cyber accept`.
pub fn accept(cfg: &Config, ws: Option<&Workspace>) -> Result<Compiled> {
    compile_with(cfg, ws, true)
}

fn compile_with(cfg: &Config, ws: Option<&Workspace>, accept_all: bool) -> Result<Compiled> {
    let home = &cfg.home;
    let key = accept::key(ws);
    let mut accepted = accept::load(home, &key).ok().flatten().unwrap_or_default();
    let (candidate, mut problems) = candidate(home, ws);
    // The set in force before: the last compiled one, if the accepted
    // file vouches for it; else the built-ins alone.
    let last = read_compiled(home);
    let first_acting = last.as_ref().is_none_or(|c| !c.gated);
    let previous = last.filter(|c| c.key == key);
    let measured = Measured::load(home);
    let baseline = match (&previous, &accepted.guard_rules) {
        (Some(prev), Some(hash)) if prev.in_force.hash() == *hash => prev.in_force.clone(),
        (_, Some(_)) => {
            problems.push(
                "the compiled rules did not match the accepted hash; the guard started again from its built-in rules".into(),
            );
            RuleSet::default()
        }
        _ => RuleSet::default(),
    };
    let (in_force, waiting) = if accept_all {
        (candidate.clone(), Vec::new())
    } else {
        merge(
            &baseline,
            &candidate,
            &Gate {
                measured: &measured,
                first_acting,
            },
        )
    };
    if accepted.guard_rules.as_deref() != Some(in_force.hash().as_str()) {
        accepted.guard_rules = Some(in_force.hash());
        accept::store(home, &key, &accepted)?;
    }
    let (fail, timeout_ms) = match ws {
        Some(ws) => (
            ws.guard.fail.unwrap_or_default(),
            ws.guard.timeout_ms.unwrap_or(accept::DEFAULT_TIMEOUT_MS),
        ),
        None => (Fail::Open, accept::DEFAULT_TIMEOUT_MS),
    };
    let mut paths = vec![
        home.join("config.toml"),
        machine_path(home),
        accept::path(home, &key),
        Measured::path(home),
    ];
    let mut workspace = None;
    let mut trees = Vec::new();
    if let Some(ws) = ws {
        paths.push(ws.cyber_dir().join("cyber.toml"));
        paths.push(ws.guard_note_path());
        paths.push(ws.cyber_dir().join("packs"));
        paths.extend(pack_notes(ws).into_iter().map(|(_, p)| p));
        paths.push(ws.root.join(".git").join("worktrees"));
        workspace = Some(fs::canonicalize(&ws.root).unwrap_or_else(|_| ws.root.clone()));
        trees = worktrees(&ws.root);
    }
    let compiled = Compiled {
        cyber_version: crate::config::CYBER_VERSION.to_owned(),
        key,
        in_force,
        candidate,
        waiting,
        problems,
        workspace,
        worktrees: trees,
        fail,
        timeout_ms,
        home: fs::canonicalize(home).unwrap_or_else(|_| home.clone()),
        sources: paths
            .into_iter()
            .map(|path| Source {
                stamp: stamp(&path),
                path,
            })
            .collect(),
        gated: true,
    };
    crate::perms::create_private_dir(&dir(home))?;
    let json = serde_json::to_vec_pretty(&compiled)?;
    crate::util::write_atomic(&compiled_path(home), &json)?;
    Ok(compiled)
}

/// The compiled set, compiled again first when a source changed.
pub fn current(cfg: &Config, ws: Option<&Workspace>) -> Result<Compiled> {
    match read_compiled(&cfg.home) {
        Some(c) if c.is_fresh() && c.key == accept::key(ws) => Ok(c),
        _ => compile(cfg, ws),
    }
}

/// The compiled set for `cyber guard check`: read as it is when fresh,
/// else compiled again from the configuration under `home`.
pub fn for_check(home: &Path) -> Result<Compiled> {
    if let Some(c) = read_compiled(home) {
        if c.is_fresh() {
            return Ok(c);
        }
    }
    // The guard is machine-wide: it needs no index and no workspace, so a
    // machine where cyber was never run gets the built-in and machine
    // rules rather than failing open on every call.
    let cfg = match Config::load_in(home) {
        Err(crate::error::Error::NotSetUp(_)) => Config::defaults_in(home),
        other => other?,
    };
    let ws = Workspace::load_optional(&cfg)?;
    compile(&cfg, ws.as_ref())
}

/// What the guard has logged, for `doctor` and `guard status`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Activity {
    /// Calls checked today.
    pub checked_today: u64,
    /// Calls a rule matched in the last day.
    pub matched_day: usize,
    /// Failures (timeouts, errors) in the last day.
    pub failures_day: usize,
}

/// `$CYBER_HOME/guard/log.jsonl`: one line per call a rule matched.
pub fn log_path(home: &Path) -> PathBuf {
    dir(home).join("log.jsonl")
}

/// `$CYBER_HOME/guard/failures.jsonl`: one line per failed check.
pub fn failures_path(home: &Path) -> PathBuf {
    dir(home).join("failures.jsonl")
}

/// `$CYBER_HOME/guard/calls/<day>`: one byte per call checked that day.
pub fn calls_path(home: &Path, day: &str) -> PathBuf {
    dir(home).join("calls").join(day)
}

fn today() -> String {
    let now = time::OffsetDateTime::now_utc();
    format!(
        "{:04}-{:02}-{:02}",
        now.year(),
        u8::from(now.month()),
        now.day()
    )
}

fn now_rfc3339() -> String {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}

/// Appends `line` to `path`, creating it 0600 in a 0700 folder.
fn append(path: &Path, line: &[u8]) -> Result<()> {
    use std::io::Write as _;
    if let Some(parent) = path.parent() {
        crate::perms::create_private_dir(parent)?;
    }
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| Error::io_at(path, e))?;
    file.write_all(line).map_err(|e| Error::io_at(path, e))
}

/// Counts one checked call for today.
pub fn count_call(home: &Path) {
    let _ = append(&calls_path(home, &today()), b".");
}

/// Logs a failed check: what went wrong and what the call did.
pub fn log_failure(home: &Path, agent: &str, what: &str, fail: Fail) {
    let line = serde_json::json!({
        "at": now_rfc3339(),
        "agent": agent,
        "failure": what,
        "call": if fail == Fail::Closed { "refused (fail = closed)" } else { "proceeded (fail = open)" },
    });
    let _ = append(&failures_path(home), format!("{line}\n").as_bytes());
}

fn read_lines(path: &Path) -> Vec<serde_json::Value> {
    fs::read_to_string(path)
        .map(|text| {
            text.lines()
                .filter_map(|l| serde_json::from_str(l).ok())
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fires {
    pub total: usize,
    pub asked: usize,
    pub blocked: usize,
}

pub fn fires(home: &Path, name: &str, since: time::OffsetDateTime) -> Fires {
    let mut out = Fires::default();
    for v in read_lines(&log_path(home)) {
        let at = v.get("at").and_then(|a| a.as_str()).and_then(|a| {
            time::OffsetDateTime::parse(a, &time::format_description::well_known::Rfc3339).ok()
        });
        let named = v
            .get("rules")
            .and_then(|r| r.as_array())
            .is_some_and(|r| r.iter().any(|n| n.as_str() == Some(name)));
        if !named || at.is_none_or(|at| at < since) {
            continue;
        }
        out.total += 1;
        match v.get("decision").and_then(|d| d.as_str()) {
            Some("ask") => out.asked += 1,
            Some("block") => out.blocked += 1,
            _ => {}
        }
    }
    out
}

/// What the log and the counts say.
pub fn activity(home: &Path) -> Activity {
    let since = time::OffsetDateTime::now_utc() - time::Duration::days(1);
    let since = since
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default();
    let recent = |path: PathBuf| {
        read_lines(&path)
            .iter()
            .filter(|v| {
                v.get("at")
                    .and_then(|a| a.as_str())
                    .is_some_and(|a| a >= since.as_str())
            })
            .count()
    };
    Activity {
        checked_today: fs::metadata(calls_path(home, &today())).map_or(0, |m| m.len()),
        matched_day: recent(log_path(home)),
        failures_day: recent(failures_path(home)),
    }
}

/// Removes call counts older than 14 days.
pub fn prune_counts(home: &Path) {
    let cutoff = time::OffsetDateTime::now_utc() - time::Duration::days(14);
    let cutoff = format!(
        "{:04}-{:02}-{:02}",
        cutoff.year(),
        u8::from(cutoff.month()),
        cutoff.day()
    );
    if let Ok(entries) = fs::read_dir(dir(home).join("calls")) {
        for e in entries.flatten() {
            if e.file_name().to_string_lossy().as_ref() < cutoff.as_str() {
                let _ = fs::remove_file(e.path());
            }
        }
    }
}

/// The loosenings that wait for `cyber accept`, for `accept` and
/// `doctor`, compiling first when a source changed. Rules held by the
/// measuring gate are not among them.
pub fn waiting(cfg: &Config, ws: Option<&Workspace>) -> Result<Vec<String>> {
    Ok(current(cfg, ws)?
        .waiting
        .into_iter()
        .filter(|w| !is_holding(w))
        .collect())
}

pub fn is_holding(line: &str) -> bool {
    line.starts_with("measuring: ") || line.starts_with("runs as warn: ")
}

/// The allow entries of `set` active for a call in or out of the
/// workspace.
fn active_layer(layer: &str, in_ws: bool) -> bool {
    layer != "workspace" || in_ws
}

/// The kinds' default actions, before any rule: what they become once
/// `ask` and `block` act.
pub fn default_action(kind: &str, detail: &str) -> Action {
    match kind {
        "remote-script" => Action::Ask,
        "credential-read"
            if matches!(
                detail,
                "ssh private key" | "keychain" | "keychain password" | "wallet"
            ) =>
        {
            Action::Ask
        }
        _ => Action::Warn,
    }
}

/// A line for a person: `<n> allow entries, <n> rules`.
pub fn summary(set: &RuleSet) -> String {
    let layers: BTreeSet<&str> = set.rules.iter().map(|r| r.layer.as_str()).collect();
    format!(
        "{} rules, {} allow entries{}",
        set.rules.len(),
        set.allow.len(),
        if layers.is_empty() {
            String::new()
        } else {
            format!(
                " (from {})",
                layers.into_iter().collect::<Vec<_>>().join(", ")
            )
        }
    )
}

#[cfg(test)]
mod tests;
