use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::de::{self, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::Deserialize;
use serde_json::Value;

use crate::error::{Error, Result};
use crate::names;
use crate::skills;

mod all;
mod copies;
mod gaps;
pub use all::*;
pub use copies::{
    pin_overridden, pinned_home, pinned_to, project_copies, remove_copies, remove_project_copies,
    CopyReport, PinnedReport, SCAN_LIMIT,
};
pub use gaps::*;

pub const HOOKS: [(&str, &str); 3] = [
    ("SessionStart", "session-start"),
    ("UserPromptSubmit", "prompt"),
    ("SessionEnd", "session-end"),
];

pub const GEMINI_HOOKS: [(&str, &str); 3] = [
    ("SessionStart", "session-start"),
    ("BeforeAgent", "prompt"),
    ("SessionEnd", "session-end"),
];

pub const CURSOR_HOOKS: [(&str, &str); 1] = [("sessionStart", "session-start")];

pub const CLAUDE_USER_HOOKS: [(&str, &str); 1] = [("SessionStart", "session-start --rules-only")];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agent {
    ClaudeCode,
    ClaudeCodeUser,
    Codex,
    Cursor,
    Gemini,
}

impl Agent {
    pub fn events(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Agent::Cursor => &CURSOR_HOOKS,
            Agent::Gemini => &GEMINI_HOOKS,
            Agent::ClaudeCodeUser => &CLAUDE_USER_HOOKS,
            _ => &HOOKS,
        }
    }

    pub(crate) fn suffix(self, sub: &str) -> String {
        self.suffix_via(sub, false)
    }

    fn suffix_via(self, sub: &str, managed: bool) -> String {
        match (self, managed) {
            (Agent::ClaudeCode, true) => format!("hook {sub} --agent claude-code --managed"),
            (Agent::ClaudeCode | Agent::ClaudeCodeUser, false) => format!("hook {sub}"),
            (Agent::ClaudeCodeUser, true) => format!("hook {sub} --managed"),
            (Agent::Codex, false) => format!("hook {sub} --agent codex"),
            (Agent::Codex, true) => format!("hook {sub} --agent codex --managed"),
            (Agent::Cursor, false) => format!("hook {sub} --agent cursor"),
            (Agent::Cursor, true) => format!("hook {sub} --agent cursor --managed"),
            (Agent::Gemini, false) => format!("hook {sub} --agent gemini"),
            (Agent::Gemini, true) => format!("hook {sub} --agent gemini --managed"),
        }
    }

    pub fn command(self, bin: &str, sub: &str) -> String {
        self.command_via(bin, sub, false)
    }

    pub fn command_via(self, bin: &str, sub: &str, managed: bool) -> String {
        format!("{} {}", shell_quote(bin), self.suffix_via(sub, managed))
    }

    pub(crate) fn entry(self, bin: &str, sub: &str) -> J {
        self.entry_via(bin, sub, false)
    }

    pub(crate) fn entry_via(self, bin: &str, sub: &str, managed: bool) -> J {
        let command = J::Scalar(Value::from(self.command_via(bin, sub, managed)));
        if self == Agent::Cursor {
            return J::Object(vec![("command".into(), command)]);
        }
        if self == Agent::Gemini {
            let hook = vec![
                (
                    "name".into(),
                    J::Scalar(Value::from(format!("cyber-{sub}"))),
                ),
                ("type".into(), J::Scalar(Value::from("command"))),
                ("command".into(), command),
            ];
            return J::Object(vec![("hooks".into(), J::Array(vec![J::Object(hook)]))]);
        }
        let mut hook = vec![
            ("type".into(), J::Scalar(Value::from("command"))),
            ("command".into(), command),
        ];
        if managed && self == Agent::ClaudeCode {
            hook.push(("timeout".into(), J::Scalar(Value::from(10))));
        }
        if self == Agent::Codex {
            hook.push(match sub {
                "session-end" => ("timeout".into(), J::Scalar(Value::from(3))),
                _ => ("additionalContextLimit".into(), J::Scalar(Value::from(0))),
            });
        }
        J::Object(vec![("hooks".into(), J::Array(vec![J::Object(hook)]))])
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct AgentDirs {
    pub user_home: Option<PathBuf>,
    pub claude_config_dir: Option<PathBuf>,
    pub codex_home: Option<PathBuf>,
}

impl AgentDirs {
    pub fn from_env() -> AgentDirs {
        let var = |k: &str| {
            std::env::var_os(k)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let user_home = crate::config::user_home();
        let codex_home = var("CODEX_HOME").or_else(|| user_home.as_ref().map(|h| h.join(".codex")));
        AgentDirs {
            claude_config_dir: var("CLAUDE_CONFIG_DIR"),
            codex_home,
            user_home,
        }
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum RowAgent {
    ClaudeCode,
    Codex,
    Cursor,
    Gemini,
    #[serde(rename = "opencode")]
    OpenCode,
    Dsh,
}

impl RowAgent {
    pub const ALL: [RowAgent; 6] = [
        RowAgent::ClaudeCode,
        RowAgent::Codex,
        RowAgent::Cursor,
        RowAgent::Gemini,
        RowAgent::OpenCode,
        RowAgent::Dsh,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            RowAgent::ClaudeCode => "claude-code",
            RowAgent::Codex => "codex",
            RowAgent::Cursor => "cursor",
            RowAgent::Gemini => "gemini",
            RowAgent::OpenCode => "opencode",
            RowAgent::Dsh => "dsh",
        }
    }
}

pub fn transcript_folder(agent: RowAgent, dir: Option<&Path>, dirs: &AgentDirs) -> Option<PathBuf> {
    use crate::adapters::{cursor, dsh, gemini, opencode};
    let home = dirs.user_home.as_deref();
    let root = |r: &str| crate::config::expand_tilde_in(r, home);
    match agent {
        RowAgent::ClaudeCode => dir.map(|d| d.join("projects")),
        RowAgent::Codex => dir.map(|d| d.join("sessions")),
        RowAgent::Gemini => root(gemini::DEFAULT_ROOT),
        RowAgent::Cursor => root(cursor::DEFAULT_ROOT),
        RowAgent::OpenCode => root(&opencode::default_root()),
        RowAgent::Dsh => root(dsh::DEFAULT_ROOT),
    }
}

pub fn is_excluded(
    cfg: &crate::config::Config,
    dirs: &AgentDirs,
    agent: RowAgent,
    dir: Option<&Path>,
) -> bool {
    let Some(folder) = transcript_folder(agent, dir, dirs) else {
        return false;
    };
    let excluded: Vec<PathBuf> = cfg.exclude_roots.iter().map(PathBuf::from).collect();
    crate::adapters::is_excluded(&folder, &excluded)
}

pub fn claude_settings_path(profile_dir: &Path) -> PathBuf {
    profile_dir.join("settings.json")
}

pub fn default_claude_profile(dirs: &AgentDirs) -> Option<PathBuf> {
    dirs.claude_config_dir
        .clone()
        .or_else(|| dirs.user_home.as_ref().map(|h| h.join(".claude")))
}

pub fn claude_profile_dir(transcript: &Path) -> Option<PathBuf> {
    transcript
        .parent()?
        .ancestors()
        .find(|a| a.file_name().is_some_and(|n| n == "projects"))
        .and_then(Path::parent)
        .map(Path::to_path_buf)
}

pub fn settings_path(workspace: &Path) -> PathBuf {
    workspace.join(".claude").join("settings.local.json")
}

pub fn shared_settings_path(workspace: &Path) -> PathBuf {
    workspace.join(".claude").join("settings.json")
}

pub fn shell_quote(word: &str) -> String {
    let plain = !word.is_empty()
        && word
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/._-+:@%,=".contains(&b));
    if plain {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

pub fn binary_path() -> io::Result<PathBuf> {
    if let Some(linked) = linked_binary()? {
        return Ok(linked);
    }
    let exe = std::env::current_exe()?;
    Ok(fs::canonicalize(&exe).unwrap_or(exe))
}

pub fn bin_path_file(home: &Path) -> PathBuf {
    home.join("bin-path")
}

pub fn write_bin_path(home: &Path, bin: &Path) -> Result<bool> {
    let path = bin_path_file(home);
    let text = format!("{}\n", bin.display());
    if fs::read_to_string(&path).is_ok_and(|t| t == text) {
        return Ok(false);
    }
    crate::perms::create_private_dir(home)?;
    crate::util::write_atomic(&path, text.as_bytes())?;
    Ok(true)
}

pub fn read_bin_path(home: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(bin_path_file(home)).ok()?;
    let line = text.lines().next()?.trim();
    (!line.is_empty()).then(|| PathBuf::from(line))
}

pub fn cursor_hooks_path(dirs: &AgentDirs) -> Option<PathBuf> {
    dirs.user_home
        .as_ref()
        .map(|home| home.join(".cursor").join("hooks.json"))
}

pub fn gemini_settings_path(dirs: &AgentDirs) -> Option<PathBuf> {
    dirs.user_home
        .as_ref()
        .map(|home| home.join(".gemini").join("settings.json"))
}

pub fn codex_hooks_path(codex_home: &Path) -> PathBuf {
    codex_home.join("hooks.json")
}

pub fn codex_config_declares_hooks(codex_home: &Path) -> bool {
    let Ok(text) = fs::read_to_string(codex_home.join("config.toml")) else {
        return false;
    };
    let Ok(value) = text.parse::<toml::Table>() else {
        return false;
    };
    matches!(value.get("hooks"), Some(toml::Value::Table(hooks)) if hooks.keys().any(|k| k != "state"))
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum J {
    Object(Vec<(String, J)>),
    Array(Vec<J>),
    Scalar(Value),
}

impl<'de> Deserialize<'de> for J {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<J, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = J;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("JSON")
            }
            fn visit_bool<E: de::Error>(self, v: bool) -> std::result::Result<J, E> {
                Ok(J::Scalar(Value::Bool(v)))
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> std::result::Result<J, E> {
                Ok(J::Scalar(Value::from(v)))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> std::result::Result<J, E> {
                Ok(J::Scalar(Value::from(v)))
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> std::result::Result<J, E> {
                Ok(J::Scalar(Value::from(v)))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> std::result::Result<J, E> {
                Ok(J::Scalar(Value::String(v.to_owned())))
            }
            fn visit_string<E: de::Error>(self, v: String) -> std::result::Result<J, E> {
                Ok(J::Scalar(Value::String(v)))
            }
            fn visit_unit<E: de::Error>(self) -> std::result::Result<J, E> {
                Ok(J::Scalar(Value::Null))
            }
            fn visit_none<E: de::Error>(self) -> std::result::Result<J, E> {
                Ok(J::Scalar(Value::Null))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<J, A::Error> {
                let mut items = Vec::new();
                while let Some(item) = seq.next_element()? {
                    items.push(item);
                }
                Ok(J::Array(items))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<J, A::Error> {
                let mut entries: Vec<(String, J)> = Vec::new();
                while let Some((k, v)) = map.next_entry::<String, J>()? {
                    match entries.iter_mut().find(|(key, _)| *key == k) {
                        Some(slot) => slot.1 = v,
                        None => entries.push((k, v)),
                    }
                }
                Ok(J::Object(entries))
            }
        }
        d.deserialize_any(V)
    }
}

impl J {
    pub(crate) fn get_mut(&mut self, key: &str) -> Option<&mut J> {
        match self {
            J::Object(entries) => entries.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub(crate) fn get(&self, key: &str) -> Option<&J> {
        match self {
            J::Object(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub(crate) fn write(&self, out: &mut String, depth: usize) {
        let pad = |n: usize| "  ".repeat(n);
        match self {
            J::Scalar(v) => out.push_str(&v.to_string()),
            J::Array(items) if items.is_empty() => out.push_str("[]"),
            J::Object(entries) if entries.is_empty() => out.push_str("{}"),
            J::Array(items) => {
                out.push_str("[\n");
                for (i, item) in items.iter().enumerate() {
                    out.push_str(&pad(depth + 1));
                    item.write(out, depth + 1);
                    out.push_str(if i + 1 < items.len() { ",\n" } else { "\n" });
                }
                out.push_str(&pad(depth));
                out.push(']');
            }
            J::Object(entries) => {
                out.push_str("{\n");
                for (i, (k, v)) in entries.iter().enumerate() {
                    let _ = write!(out, "{}{}: ", pad(depth + 1), Value::String(k.clone()));
                    v.write(out, depth + 1);
                    out.push_str(if i + 1 < entries.len() { ",\n" } else { "\n" });
                }
                out.push_str(&pad(depth));
                out.push('}');
            }
        }
    }

    fn repoint(&mut self, wanted: &str, command: &str) -> bool {
        let J::Array(entries) = self else {
            return false;
        };
        let mut changed = false;
        let mut fix = |h: &mut J| {
            if is_ours(h, wanted) {
                if let J::Object(fields) = h {
                    for (k, v) in fields.iter_mut() {
                        if k == "command" && *v != J::Scalar(Value::from(command)) {
                            *v = J::Scalar(Value::from(command));
                            changed = true;
                        }
                    }
                }
            }
        };
        for entry in entries.iter_mut() {
            fix(entry);
            if let Some(J::Array(hooks)) = entry.get_mut("hooks") {
                hooks.iter_mut().for_each(&mut fix);
            }
        }
        changed
    }

    fn runs(&self, wanted: &str) -> bool {
        let J::Array(entries) = self else {
            return false;
        };
        entries.iter().any(|entry| {
            is_ours(entry, wanted)
                || matches!(entry.get("hooks"), Some(J::Array(hooks)) if hooks.iter().any(|h| is_ours(h, wanted)))
        })
    }
}

fn invalid(path: &Path, message: &str) -> Error {
    Error::io_at(
        path,
        io::Error::new(io::ErrorKind::InvalidData, message.to_owned()),
    )
}

fn read(path: &Path) -> Result<Option<J>> {
    match fs::read_to_string(path) {
        Ok(text) if text.trim().is_empty() => Ok(Some(J::Object(Vec::new()))),
        Ok(text) => {
            let tree: J = serde_json::from_str(&text)?;
            match tree {
                J::Object(_) => Ok(Some(tree)),
                _ => Err(invalid(path, "is not a JSON object; left as it is")),
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::io_at(path, e)),
    }
}

pub fn status(workspace: &Path) -> Result<Vec<(&'static str, bool)>> {
    let local = status_file(&settings_path(workspace), Agent::ClaudeCode)?;
    let shared = status_file(&shared_settings_path(workspace), Agent::ClaudeCode)?;
    Ok(local
        .into_iter()
        .zip(shared)
        .map(|((event, a), (_, b))| (event, a || b))
        .collect())
}

pub fn claude_code_shared(workspace: &Path) -> Result<Vec<&'static str>> {
    Ok(
        status_file(&shared_settings_path(workspace), Agent::ClaudeCode)?
            .into_iter()
            .filter(|(_, has)| *has)
            .map(|(event, _)| event)
            .collect(),
    )
}

pub fn status_file(path: &Path, agent: Agent) -> Result<Vec<(&'static str, bool)>> {
    let tree = read(path)?;
    Ok(agent
        .events()
        .iter()
        .map(|&(event, sub)| {
            let has = tree
                .as_ref()
                .and_then(|t| t.get("hooks"))
                .and_then(|h| h.get(event))
                .is_some_and(|e| e.runs(&agent.suffix(sub)));
            (event, has)
        })
        .collect())
}

pub fn cyber_commands(path: &Path, agent: Agent) -> Vec<String> {
    let Ok(Some(tree)) = read(path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for &(event, sub) in agent.events() {
        let wanted = agent.suffix(sub);
        let Some(J::Array(entries)) = tree.get("hooks").and_then(|h| h.get(event)) else {
            continue;
        };
        for entry in entries {
            let mut hooks = vec![entry];
            if let Some(J::Array(inner)) = entry.get("hooks") {
                hooks.extend(inner.iter());
            }
            for h in hooks {
                if is_ours(h, &wanted) {
                    if let Some(J::Scalar(Value::String(c))) = h.get("command") {
                        out.push(c.clone());
                    }
                }
            }
        }
    }
    out
}

pub fn command_program(command: &str) -> Option<String> {
    let command = command.trim_start();
    if let Some(rest) = command.strip_prefix('\'') {
        let mut out = String::new();
        let mut rest = rest;
        loop {
            let end = rest.find('\'')?;
            out.push_str(&rest[..end]);
            rest = &rest[end + 1..];
            if let Some(more) = rest.strip_prefix("\\''") {
                out.push('\'');
                rest = more;
            } else {
                return Some(out);
            }
        }
    }
    command.split_whitespace().next().map(str::to_owned)
}

pub fn text_runs_session_start(text: &str) -> bool {
    matches!(serde_json::from_str::<J>(text), Ok(tree @ J::Object(_)) if tree
        .get("hooks")
        .and_then(|h| h.get("SessionStart"))
        .is_some_and(|e| e.runs(&Agent::ClaudeCode.suffix("session-start"))))
}

pub fn text_enables_plugin(text: &str) -> bool {
    serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|v| v.get("enabledPlugins")?.get("cyber@cyber")?.as_bool())
        .unwrap_or(false)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Installed {
    pub added: Vec<&'static str>,
    pub updated: Vec<&'static str>,
}

impl Installed {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.updated.is_empty()
    }
}

pub fn install(workspace: &Path, bin: &str) -> Result<Installed> {
    install_file(&settings_path(workspace), Agent::ClaudeCode, bin)
}

pub fn install_file(path: &Path, agent: Agent, bin: &str) -> Result<Installed> {
    install_file_locked(path, agent, bin, &skills::lock_for_write)
}

pub(crate) fn install_file_locked(
    path: &Path,
    agent: Agent,
    bin: &str,
    lock: &dyn Fn(&Path) -> Result<Option<skills::ProfileLock>>,
) -> Result<Installed> {
    let _held = lock(path)?;
    let plan = plan_install(path, agent, bin)?;
    plan.apply_unlocked()?;
    Ok(Installed {
        added: plan.added,
        updated: plan.updated,
    })
}

pub fn plan_install(path: &Path, agent: Agent, bin: &str) -> Result<SettingsPlan> {
    plan_with_entries(path, |tree, entries| {
        let done = install_tree(tree, path, agent, bin, entries)?;
        Ok((done.added, done.updated, Vec::new()))
    })
}

pub fn plan_uninstall(path: &Path, agent: Agent) -> Result<SettingsPlan> {
    plan_with_entries(path, |tree, entries| {
        Ok((Vec::new(), Vec::new(), uninstall_tree(tree, agent, entries)))
    })
}

pub fn plan_uninstall_all(path: &Path, agents: &[Agent]) -> Result<SettingsPlan> {
    plan_with_entries(path, |tree, entries| {
        let mut removed: Events = Vec::new();
        for &agent in agents {
            for event in uninstall_tree(tree, agent, entries) {
                if !removed.contains(&event) {
                    removed.push(event);
                }
            }
        }
        Ok((Vec::new(), Vec::new(), removed))
    })
}

pub fn plan_claude_full(path: &Path, bin: &str) -> Result<SettingsPlan> {
    plan_with_entries(path, |tree, entries| {
        let removed = uninstall_tree(tree, Agent::ClaudeCodeUser, entries);
        let done = install_tree(tree, path, Agent::ClaudeCode, bin, entries)?;
        Ok((done.added, done.updated, removed))
    })
}

type Events = Vec<&'static str>;

#[derive(Default)]
struct Entries {
    lines: Vec<(&'static str, J)>,
    removes: Vec<(&'static str, J)>,
}

fn entries_text(entries: &[(&'static str, J)]) -> Option<String> {
    if entries.is_empty() {
        return None;
    }
    let mut events: Vec<(String, J)> = Vec::new();
    for (event, entry) in entries {
        match events.iter_mut().find(|(k, _)| k == event) {
            Some((_, J::Array(items))) => items.push(entry.clone()),
            _ => events.push(((*event).to_owned(), J::Array(vec![entry.clone()]))),
        }
    }
    let tree = J::Object(vec![("hooks".into(), J::Object(events))]);
    let mut text = String::new();
    tree.write(&mut text, 0);
    Some(text)
}

fn plan_with(
    path: &Path,
    change: impl FnOnce(&mut J) -> Result<(Events, Events, Events)>,
) -> Result<SettingsPlan> {
    plan_with_entries(path, |tree, _| change(tree))
}

fn plan_with_entries(
    path: &Path,
    change: impl FnOnce(&mut J, &mut Entries) -> Result<(Events, Events, Events)>,
) -> Result<SettingsPlan> {
    let mut tree = read(path)?.unwrap_or(J::Object(Vec::new()));
    let mut entries = Entries::default();
    let (added, updated, removed) = change(&mut tree, &mut entries)?;
    let mut text = String::new();
    tree.write(&mut text, 0);
    text.push('\n');
    let kind = if !added.is_empty() {
        "add"
    } else if !updated.is_empty() {
        "update"
    } else if !removed.is_empty() {
        "remove"
    } else {
        "none"
    };
    Ok(SettingsPlan {
        path: path.to_path_buf(),
        change: kind,
        text,
        lines: entries_text(&entries.lines),
        removes: entries_text(&entries.removes),
        added,
        updated,
        removed,
    })
}

fn install_tree(
    tree: &mut J,
    path: &Path,
    agent: Agent,
    bin: &str,
    entries: &mut Entries,
) -> Result<Installed> {
    let mut done = Installed::default();
    if agent == Agent::Cursor && tree.get("version").is_none() {
        if let J::Object(entries) = tree {
            entries.insert(0, ("version".into(), J::Scalar(Value::from(1))));
        }
    }
    if tree.get("hooks").is_none() {
        if let J::Object(entries) = tree {
            entries.push(("hooks".into(), J::Object(Vec::new())));
        }
    }
    let Some(J::Object(events)) = tree.get_mut("hooks") else {
        return Err(invalid(
            path,
            "has a \"hooks\" that is not an object; left as it is",
        ));
    };
    for &(event, sub) in agent.events() {
        let wanted = agent.suffix(sub);
        let command = agent.command(bin, sub);
        let existing = events.iter_mut().find(|(k, _)| k == event);
        if let Some((_, value)) = existing {
            if value.runs(&wanted) {
                if value.repoint(&wanted, &command) {
                    done.updated.push(event);
                    if let J::Array(items) = &*value {
                        for item in items.iter().filter(|item| holds(item, &wanted)) {
                            entries.lines.push((event, item.clone()));
                        }
                    }
                }
                continue;
            }
        }
        let entry = agent.entry(bin, sub);
        entries.lines.push((event, entry.clone()));
        match events.iter_mut().find(|(k, _)| k == event) {
            Some((_, J::Array(items))) => items.push(entry),
            Some(_) => {
                return Err(invalid(
                    path,
                    &format!("has a hooks.{event} that is not an array; left as it is"),
                ))
            }
            None => events.push((event.to_owned(), J::Array(vec![entry]))),
        }
        done.added.push(event);
    }
    Ok(done)
}

fn holds(item: &J, wanted: &str) -> bool {
    is_ours(item, wanted)
        || matches!(item.get("hooks"), Some(J::Array(hooks)) if hooks.iter().any(|h| is_ours(h, wanted)))
}

fn is_ours(h: &J, wanted: &str) -> bool {
    match h.get("command") {
        Some(J::Scalar(Value::String(c))) => {
            names::mentions_program(c) && c.trim_end().ends_with(wanted)
        }
        _ => false,
    }
}

pub fn uninstall(workspace: &Path) -> Result<Vec<&'static str>> {
    let mut removed = uninstall_file(&settings_path(workspace), Agent::ClaudeCode)?;
    for event in uninstall_file(&shared_settings_path(workspace), Agent::ClaudeCode)? {
        if !removed.contains(&event) {
            removed.push(event);
        }
    }
    Ok(removed)
}

pub fn uninstall_file(path: &Path, agent: Agent) -> Result<Vec<&'static str>> {
    uninstall_file_locked(path, agent, &skills::lock_for_write)
}

pub(crate) fn uninstall_file_locked(
    path: &Path,
    agent: Agent,
    lock: &dyn Fn(&Path) -> Result<Option<skills::ProfileLock>>,
) -> Result<Vec<&'static str>> {
    let _held = lock(path)?;
    if read(path)?.is_none() {
        return Ok(Vec::new());
    }
    let plan = plan_uninstall(path, agent)?;
    plan.apply_unlocked()?;
    Ok(plan.removed)
}

fn uninstall_tree(tree: &mut J, agent: Agent, taken: &mut Entries) -> Vec<&'static str> {
    let mut removed = Vec::new();
    let Some(J::Object(events)) = tree.get_mut("hooks") else {
        return removed;
    };
    for &(event, sub) in agent.events() {
        let wanted = agent.suffix(sub);
        let Some((_, J::Array(entries))) = events.iter_mut().find(|(k, _)| k == event) else {
            continue;
        };
        let before = entries.len();
        taken.removes.extend(
            entries
                .iter()
                .filter(|e| is_ours(e, &wanted))
                .map(|e| (event, e.clone())),
        );
        entries.retain(|e| !is_ours(e, &wanted));
        let mut any = entries.len() != before;
        for entry in entries.iter_mut() {
            if let Some(J::Array(hooks)) = entry.get_mut("hooks") {
                let n = hooks.len();
                taken.removes.extend(
                    hooks
                        .iter()
                        .filter(|h| is_ours(h, &wanted))
                        .map(|h| (event, h.clone())),
                );
                hooks.retain(|h| !is_ours(h, &wanted));
                any |= hooks.len() != n;
            }
        }
        if any {
            entries.retain(|e| !matches!(e.get("hooks"), Some(J::Array(h)) if h.is_empty()));
            removed.push(event);
        }
    }
    if !removed.is_empty() {
        events.retain(|(_, v)| !matches!(v, J::Array(items) if items.is_empty()));
    }
    removed
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuardAgent {
    ClaudeCode,
    Gemini,
    Codex,
    Cursor,
}

impl GuardAgent {
    pub const ALL: [GuardAgent; 4] = [
        GuardAgent::ClaudeCode,
        GuardAgent::Gemini,
        GuardAgent::Codex,
        GuardAgent::Cursor,
    ];

    pub fn name(self) -> &'static str {
        match self {
            GuardAgent::ClaudeCode => "claude-code",
            GuardAgent::Gemini => "gemini",
            GuardAgent::Codex => "codex",
            GuardAgent::Cursor => "cursor",
        }
    }

    pub(crate) fn event(self) -> &'static str {
        match self {
            GuardAgent::ClaudeCode | GuardAgent::Codex => "PreToolUse",
            GuardAgent::Gemini => "BeforeTool",
            GuardAgent::Cursor => "preToolUse",
        }
    }

    pub fn matcher(self) -> &'static str {
        match self {
            GuardAgent::ClaudeCode => "Bash|Read|Write|Edit|MultiEdit|WebFetch|mcp__.*",
            GuardAgent::Gemini => "run_shell_command|read_file|read_many_files|write_file|replace",
            GuardAgent::Codex => "^(Bash|apply_patch|mcp__.*)$",
            GuardAgent::Cursor => "^(Shell|Read|Write|Delete|MCP:.*)$",
        }
    }

    pub(crate) fn suffix(self) -> String {
        self.suffix_via(false)
    }

    fn suffix_via(self, managed: bool) -> String {
        let base = format!("guard check --agent {}", self.name());
        if managed {
            format!("{base} --managed")
        } else {
            base
        }
    }

    pub fn command(self, bin: &str) -> String {
        self.command_via(bin, false)
    }

    pub fn command_via(self, bin: &str, managed: bool) -> String {
        format!("{} {}", shell_quote(bin), self.suffix_via(managed))
    }

    pub(crate) fn entry(self, bin: &str, timeout_ms: u64, fail_closed: bool) -> J {
        self.entry_via(bin, timeout_ms, fail_closed, false)
    }

    pub(crate) fn entry_via(
        self,
        bin: &str,
        timeout_ms: u64,
        fail_closed: bool,
        managed: bool,
    ) -> J {
        let command = J::Scalar(Value::from(self.command_via(bin, managed)));
        let mut hook = match self {
            GuardAgent::ClaudeCode | GuardAgent::Codex | GuardAgent::Cursor => vec![
                ("type".into(), J::Scalar(Value::from("command"))),
                ("command".into(), command),
                (
                    "timeout".into(),
                    J::Scalar(Value::from(timeout_ms.div_ceil(1000) + 1)),
                ),
            ],
            GuardAgent::Gemini => vec![
                ("name".into(), J::Scalar(Value::from("cyber-guard"))),
                ("type".into(), J::Scalar(Value::from("command"))),
                ("command".into(), command),
                ("timeout".into(), J::Scalar(Value::from(timeout_ms + 1000))),
            ],
        };
        if fail_closed && self == GuardAgent::ClaudeCode {
            hook.push(("onFailure".into(), J::Scalar(Value::from("block"))));
        }
        if self == GuardAgent::Cursor {
            hook.push(("matcher".into(), J::Scalar(Value::from(self.matcher()))));
            if fail_closed {
                hook.push(("failClosed".into(), J::Scalar(Value::from(true))));
            }
            return J::Object(hook);
        }
        J::Object(vec![
            ("matcher".into(), J::Scalar(Value::from(self.matcher()))),
            ("hooks".into(), J::Array(vec![J::Object(hook)])),
        ])
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsPlan {
    pub path: PathBuf,
    pub change: &'static str,
    pub text: String,
    pub lines: Option<String>,
    pub removes: Option<String>,
    pub added: Vec<&'static str>,
    pub updated: Vec<&'static str>,
    pub removed: Vec<&'static str>,
}

pub type GuardPlan = SettingsPlan;

impl SettingsPlan {
    pub fn apply(&self) -> Result<()> {
        if self.change == "none" {
            return Ok(());
        }
        let _held = skills::lock_for_write(&self.path)?;
        self.apply_unlocked()
    }

    fn apply_unlocked(&self) -> Result<()> {
        if self.change == "none" {
            return Ok(());
        }
        let target = write_target(&self.path);
        if let Some(dir) = target.parent() {
            fs::create_dir_all(dir).map_err(|e| Error::io_at(dir, e))?;
        }
        crate::util::write_atomic(&target, self.text.as_bytes())
    }
}

pub fn write_target(path: &Path) -> PathBuf {
    let mut at = path.to_path_buf();
    for _ in 0..40 {
        let is_link = fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink());
        if !is_link {
            return at;
        }
        let Ok(next) = fs::read_link(&at) else {
            return at;
        };
        at = match at.parent() {
            Some(dir) if next.is_relative() => dir.join(next),
            _ => next,
        };
    }
    at
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuardEntry {
    pub command: String,
    pub on_failure: Option<String>,
    pub fail_closed: bool,
}

pub fn guard_installed(path: &Path, agent: GuardAgent) -> Result<Option<String>> {
    Ok(guard_entry(path, agent)?.map(|e| e.command))
}

pub fn managed_guard_file(
    paths: &crate::fleet::managed::Paths,
    agent: GuardAgent,
) -> Option<PathBuf> {
    match agent {
        GuardAgent::ClaudeCode => Some(paths.drop_in.clone()),
        GuardAgent::Codex => Some(paths.codex_hooks.clone()),
        GuardAgent::Gemini | GuardAgent::Cursor => None,
    }
}

pub fn guard_installed_managed(
    paths: &crate::fleet::managed::Paths,
    agent: GuardAgent,
) -> Result<Option<String>> {
    match managed_guard_file(paths, agent) {
        Some(file) => managed_guard_at(&file, agent),
        None => Ok(None),
    }
}

pub fn managed_guard_at(path: &Path, agent: GuardAgent) -> Result<Option<String>> {
    Ok(managed_guard_entry_at(path, agent)?.map(|e| e.command))
}

pub fn managed_guard_entry(
    paths: &crate::fleet::managed::Paths,
    agent: GuardAgent,
) -> Result<Option<GuardEntry>> {
    match managed_guard_file(paths, agent) {
        Some(file) => managed_guard_entry_at(&file, agent),
        None => Ok(None),
    }
}

pub fn managed_guard_entry_at(path: &Path, agent: GuardAgent) -> Result<Option<GuardEntry>> {
    let Some(tree) = read(path)? else {
        return Ok(None);
    };
    let wanted = agent.suffix_via(true);
    let Some(J::Array(entries)) = tree.get("hooks").and_then(|h| h.get(agent.event())) else {
        return Ok(None);
    };
    for entry in entries {
        let flat = std::slice::from_ref(entry);
        let hooks = match entry.get("hooks") {
            Some(J::Array(hooks)) => hooks.as_slice(),
            _ => flat,
        };
        for h in hooks {
            if let Some(J::Scalar(Value::String(c))) = h.get("command") {
                if crate::fleet::managed::is_managed_ours(c) && c.trim_end().ends_with(&wanted) {
                    let on_failure = match h.get("onFailure") {
                        Some(J::Scalar(Value::String(v))) => Some(v.clone()),
                        _ => None,
                    };
                    let fail_closed =
                        agent == GuardAgent::ClaudeCode && on_failure.as_deref() == Some("block");
                    return Ok(Some(GuardEntry {
                        command: c.clone(),
                        on_failure,
                        fail_closed,
                    }));
                }
            }
        }
    }
    Ok(None)
}

pub fn guard_present(path: &Path, agent: GuardAgent) -> bool {
    matches!(guard_installed(path, agent), Ok(Some(_)))
        || matches!(managed_guard_at(path, agent), Ok(Some(_)))
}

pub fn guard_entry(path: &Path, agent: GuardAgent) -> Result<Option<GuardEntry>> {
    let Some(tree) = read(path)? else {
        return Ok(None);
    };
    let wanted = agent.suffix();
    let Some(J::Array(entries)) = tree.get("hooks").and_then(|h| h.get(agent.event())) else {
        return Ok(None);
    };
    for entry in entries {
        let flat = std::slice::from_ref(entry);
        let hooks = match entry.get("hooks") {
            Some(J::Array(hooks)) => hooks.as_slice(),
            _ => flat,
        };
        for h in hooks {
            if is_ours(h, &wanted) {
                if let Some(J::Scalar(Value::String(c))) = h.get("command") {
                    let on_failure = match h.get("onFailure") {
                        Some(J::Scalar(Value::String(v))) => Some(v.clone()),
                        _ => None,
                    };
                    let failed_closed =
                        matches!(h.get("failClosed"), Some(J::Scalar(Value::Bool(true))));
                    let fail_closed = match agent {
                        GuardAgent::ClaudeCode => on_failure.as_deref() == Some("block"),
                        GuardAgent::Cursor => failed_closed,
                        GuardAgent::Gemini | GuardAgent::Codex => false,
                    };
                    return Ok(Some(GuardEntry {
                        command: c.clone(),
                        on_failure,
                        fail_closed,
                    }));
                }
            }
        }
    }
    Ok(None)
}

pub fn guard_plan(
    path: &Path,
    agent: GuardAgent,
    bin: &str,
    timeout_ms: u64,
    fail_closed: bool,
) -> Result<GuardPlan> {
    let mut tree = read(path)?.unwrap_or(J::Object(Vec::new()));
    if agent == GuardAgent::Cursor && tree.get("version").is_none() {
        if let J::Object(entries) = &mut tree {
            entries.insert(0, ("version".into(), J::Scalar(Value::from(1))));
        }
    }
    if tree.get("hooks").is_none() {
        if let J::Object(entries) = &mut tree {
            entries.push(("hooks".into(), J::Object(Vec::new())));
        }
    }
    let Some(J::Object(events)) = tree.get_mut("hooks") else {
        return Err(invalid(
            path,
            "has a \"hooks\" that is not an object; left as it is",
        ));
    };
    let wanted = agent.suffix();
    let entry = agent.entry(bin, timeout_ms, fail_closed);
    let event = agent.event();
    let change = match events.iter_mut().find(|(k, _)| k == event) {
        None => {
            events.push((event.to_owned(), J::Array(vec![entry])));
            "add"
        }
        Some((_, J::Array(items))) => {
            let found = items.iter().position(|e| {
                is_ours(e, &wanted)
                    || matches!(e.get("hooks"), Some(J::Array(h)) if h.iter().any(|h| is_ours(h, &wanted)))
            });
            match found {
                Some(i) if items[i] == entry => "none",
                Some(i) => {
                    items[i] = entry;
                    "update"
                }
                None => {
                    items.push(entry);
                    "add"
                }
            }
        }
        Some(_) => {
            return Err(invalid(
                path,
                &format!("has a hooks.{event} that is not an array; left as it is"),
            ))
        }
    };
    let mut text = String::new();
    tree.write(&mut text, 0);
    text.push('\n');
    Ok(GuardPlan {
        path: path.to_path_buf(),
        change,
        text,
        lines: None,
        removes: None,
        added: Vec::new(),
        updated: Vec::new(),
        removed: Vec::new(),
    })
}

pub fn guard_remove_plan(path: &Path, agent: GuardAgent) -> Result<GuardPlan> {
    let none = |text: String| GuardPlan {
        path: path.to_path_buf(),
        change: "none",
        text,
        lines: None,
        removes: None,
        added: Vec::new(),
        updated: Vec::new(),
        removed: Vec::new(),
    };
    let Some(mut tree) = read(path)? else {
        return Ok(none(String::new()));
    };
    let wanted = agent.suffix();
    let event = agent.event();
    let mut removed = false;
    if let Some(J::Object(events)) = tree.get_mut("hooks") {
        if let Some((_, J::Array(items))) = events.iter_mut().find(|(k, _)| k == event) {
            let n = items.len();
            items.retain(|e| !is_ours(e, &wanted));
            removed |= items.len() != n;
            for entry in items.iter_mut() {
                if let Some(J::Array(hooks)) = entry.get_mut("hooks") {
                    let n = hooks.len();
                    hooks.retain(|h| !is_ours(h, &wanted));
                    removed |= hooks.len() != n;
                }
            }
            if removed {
                items.retain(|e| !matches!(e.get("hooks"), Some(J::Array(h)) if h.is_empty()));
            }
        }
        if removed {
            events.retain(|(k, v)| k != event || !matches!(v, J::Array(items) if items.is_empty()));
        }
    }
    let mut text = String::new();
    tree.write(&mut text, 0);
    text.push('\n');
    if !removed {
        return Ok(none(text));
    }
    Ok(GuardPlan {
        path: path.to_path_buf(),
        change: "remove",
        text,
        lines: None,
        removes: None,
        added: Vec::new(),
        updated: Vec::new(),
        removed: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_profile_folders_come_from_the_dirs_given() {
        let dirs = AgentDirs {
            user_home: Some(PathBuf::from("/u/me")),
            claude_config_dir: None,
            codex_home: None,
        };
        assert_eq!(
            default_claude_profile(&dirs),
            Some(PathBuf::from("/u/me/.claude"))
        );
        let named = AgentDirs {
            claude_config_dir: Some(PathBuf::from("/work/claude")),
            ..dirs.clone()
        };
        assert_eq!(
            default_claude_profile(&named),
            Some(PathBuf::from("/work/claude"))
        );
        assert_eq!(default_claude_profile(&AgentDirs::default()), None);
        assert_eq!(
            claude_settings_path(Path::new("/work/claude")),
            PathBuf::from("/work/claude/settings.json")
        );
        assert_eq!(
            cursor_hooks_path(&dirs),
            Some(PathBuf::from("/u/me/.cursor/hooks.json"))
        );
        assert_eq!(
            gemini_settings_path(&dirs),
            Some(PathBuf::from("/u/me/.gemini/settings.json"))
        );
        assert_eq!(cursor_hooks_path(&AgentDirs::default()), None);
    }

    #[test]
    fn a_transcript_names_its_profile() {
        assert_eq!(
            claude_profile_dir(Path::new("/u/me/.claude-work/projects/-w-app/s1.jsonl")),
            Some(PathBuf::from("/u/me/.claude-work"))
        );
        assert_eq!(
            claude_profile_dir(Path::new(
                "/u/me/.claude/projects/-w-app/s1/subagents/agent-a.jsonl"
            )),
            Some(PathBuf::from("/u/me/.claude"))
        );
        assert_eq!(
            claude_profile_dir(Path::new("/u/me/.claude/projects/-w-projects/s.jsonl")),
            Some(PathBuf::from("/u/me/.claude"))
        );
        assert_eq!(claude_profile_dir(Path::new("/tmp/s.jsonl")), None);
    }

    #[test]
    fn a_text_runs_session_start_only_with_the_workspace_hook() {
        let hook = |command: &str| {
            format!(
                r#"{{"hooks": {{"SessionStart": [{{"hooks": [{{"type": "command", "command": {}}}]}}]}}}}"#,
                Value::from(command)
            )
        };
        for (text, has) in [
            (hook("cyber hook session-start"), true),
            (hook("cyber hook session-start"), true),
            (hook("/opt/bin/cyber hook session-start "), true),
            (hook("/opt/bin/cyber hook session-start "), true),
            (hook("cyber hook session-start --rules-only"), false),
            (hook("cyber hook prompt"), false),
            (hook("PATH=\"$PATH:$HOME/.local/bin\"; command -v cyber >/dev/null 2>&1 && cyber hook session-start --plugin 2>/dev/null; exit 0"), false),
            (hook("cyber hook session-start --rules-only"), false),
            (hook("cyber hook prompt"), false),
            (r#"{"hooks": {"SessionEnd": [{"hooks": [{"type": "command", "command": "cyber hook session-start"}]}]}}"#.to_owned(), false),
            ("not json".to_owned(), false),
            ("[1, 2]".to_owned(), false),
        ] {
            assert_eq!(text_runs_session_start(&text), has, "{text}");
        }
    }

    #[test]
    fn only_cyber_at_cyber_set_true_enables_the_plugin() {
        for (text, on) in [
            (r#"{"enabledPlugins": {"cyber@cyber": true}}"#, true),
            (r#"{"enabledPlugins": {"cyber@cyber": false}}"#, false),
            (r#"{"enabledPlugins": {"other@x": true}}"#, false),
            (r#"{"enabledPlugins": {"cyber@other": true}}"#, false),
            (r#"{"enabledPlugins": {"cyber@cyber": "true"}}"#, false),
            (r#"{}"#, false),
            ("not json", false),
        ] {
            assert_eq!(text_enables_plugin(text), on, "{text}");
        }
    }

    #[test]
    fn row_agents_carry_the_log_names() {
        for a in RowAgent::ALL {
            assert_eq!(serde_json::to_value(a).unwrap(), Value::from(a.as_str()));
        }
        assert_eq!(RowAgent::OpenCode.as_str(), "opencode");
    }

    #[test]
    fn an_agent_is_excluded_by_its_whole_transcript_folder() {
        let home = PathBuf::from("/u/me");
        let dirs = AgentDirs {
            user_home: Some(home.clone()),
            claude_config_dir: None,
            codex_home: Some(home.join(".codex")),
        };
        let cfg = |roots: &[&str]| {
            let mut c = crate::config::Config::defaults_in(Path::new("/h"));
            c.exclude_roots = roots.iter().map(|r| (*r).to_owned()).collect();
            c
        };
        let work = home.join(".claude-work");
        let cc =
            |c: &crate::config::Config| is_excluded(c, &dirs, RowAgent::ClaudeCode, Some(&work));
        assert!(!cc(&cfg(&[])));
        assert!(cc(&cfg(&["/u/me/.claude-work"])), "the profile");
        assert!(
            cc(&cfg(&["/u/me/.claude-work/projects"])),
            "its projects folder"
        );
        assert!(cc(&cfg(&["/u/me"])), "above it");
        assert!(
            !cc(&cfg(&["/u/me/.claude-work/projects/-w-app"])),
            "one project"
        );
        assert!(!cc(&cfg(&["/u/me/.claude"])), "another profile");
        let codex = |c: &crate::config::Config| {
            is_excluded(c, &dirs, RowAgent::Codex, dirs.codex_home.as_deref())
        };
        assert!(codex(&cfg(&["/u/me/.codex/sessions"])));
        assert!(!codex(&cfg(&["/u/me/.codex/sessions/2026"])));
        assert!(is_excluded(
            &cfg(&["/u/me/.gemini"]),
            &dirs,
            RowAgent::Gemini,
            None
        ));
        assert!(is_excluded(
            &cfg(&["/u/me/.dsh/sessions"]),
            &dirs,
            RowAgent::Dsh,
            None
        ));
        assert!(is_excluded(
            &cfg(&["/u/me/.cursor"]),
            &dirs,
            RowAgent::Cursor,
            None
        ));
        assert!(!is_excluded(
            &cfg(&["/"]),
            &dirs,
            RowAgent::ClaudeCode,
            None
        ));
        assert!(!is_excluded(
            &cfg(&["/"]),
            &AgentDirs::default(),
            RowAgent::Gemini,
            None
        ));
    }

    #[test]
    fn install_adds_three_hooks_once_and_keeps_everything_else_in_order() {
        let ws = tempfile::tempdir().unwrap();
        assert_eq!(status(ws.path()).unwrap().iter().filter(|s| s.1).count(), 0);
        assert_eq!(
            install(ws.path(), "/usr/local/bin/cyber")
                .unwrap()
                .added
                .len(),
            3
        );
        assert!(status(ws.path()).unwrap().iter().all(|s| s.1));
        assert!(install(ws.path(), "/usr/local/bin/cyber")
            .unwrap()
            .is_empty());

        let path = settings_path(ws.path());
        let before = r#"{
  "permissions": {"allow": ["Bash(ls)"], "deny": []},
  "model": "opus",
  "hooks": {
    "SessionStart": [{"hooks": [{"type": "command", "command": "echo hi"}]}],
    "SessionEnd": [{"hooks": [{"type": "command", "command": "/usr/local/bin/cyber hook session-end"}]}]
  },
  "env": {"B": "2", "A": "1"}
}"#;
        fs::write(&path, before).unwrap();
        let added = install(ws.path(), "/usr/local/bin/cyber").unwrap();
        assert_eq!(added.added, ["SessionStart", "UserPromptSubmit"]);
        assert!(added.updated.is_empty());
        let text = fs::read_to_string(&path).unwrap();
        let keys: Vec<usize> = [
            "\"permissions\"",
            "\"model\"",
            "\"hooks\"",
            "\"env\"",
            "\"B\"",
            "\"A\"",
        ]
        .iter()
        .map(|k| text.find(k).unwrap())
        .collect();
        assert!(keys.windows(2).all(|w| w[0] < w[1]), "{text}");
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["hooks"]["SessionStart"].as_array().unwrap().len(), 2);
        assert_eq!(
            value["hooks"]["SessionStart"][0]["hooks"][0]["command"],
            "echo hi"
        );
        assert_eq!(value["hooks"]["SessionEnd"].as_array().unwrap().len(), 1);
        assert_eq!(value["permissions"]["allow"][0], "Bash(ls)");

        let removed = uninstall(ws.path()).unwrap();
        assert_eq!(removed, ["SessionStart", "UserPromptSubmit", "SessionEnd"]);
        let value: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(
            value["hooks"]["SessionStart"][0]["hooks"][0]["command"],
            "echo hi"
        );
        assert!(value["hooks"].get("SessionEnd").is_none());
        assert!(value["hooks"].get("UserPromptSubmit").is_none());
        assert_eq!(value["model"], "opus");
        assert!(status(ws.path()).unwrap().iter().all(|s| !s.1));
        assert!(uninstall(ws.path()).unwrap().is_empty());

        fs::write(&path, "[1]").unwrap();
        assert!(install(ws.path(), "/usr/local/bin/cyber").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "[1]");
    }

    #[test]
    fn codex_hooks_are_their_own_and_leave_claude_code_hooks_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = codex_hooks_path(dir.path());
        let before = r#"{
  "description": "mine",
  "hooks": {
    "SessionStart": [{"matcher": "startup", "hooks": [{"type": "command", "command": "echo hi"}]}],
    "SessionEnd": [{"hooks": [{"type": "command", "command": "cyber hook session-end"}]}]
  }
}"#;
        fs::write(&path, before).unwrap();
        assert!(status_file(&path, Agent::Codex)
            .unwrap()
            .iter()
            .all(|s| !s.1));
        assert_eq!(
            install_file(&path, Agent::Codex, "cyber")
                .unwrap()
                .added
                .len(),
            3
        );
        assert!(install_file(&path, Agent::Codex, "cyber")
            .unwrap()
            .is_empty());
        let value: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(value["description"], "mine");
        let start = &value["hooks"]["SessionStart"];
        assert_eq!(start[0]["hooks"][0]["command"], "echo hi");
        assert_eq!(
            start[1]["hooks"][0]["command"],
            "cyber hook session-start --agent codex"
        );
        assert_eq!(start[1]["hooks"][0]["additionalContextLimit"], 0);
        assert_eq!(
            value["hooks"]["UserPromptSubmit"][0]["hooks"][0]["additionalContextLimit"],
            0
        );
        let end = &value["hooks"]["SessionEnd"];
        assert_eq!(end.as_array().unwrap().len(), 2);
        assert_eq!(end[1]["hooks"][0]["timeout"], 3);
        assert_eq!(
            status_file(&path, Agent::ClaudeCode).unwrap(),
            [
                ("SessionStart", false),
                ("UserPromptSubmit", false),
                ("SessionEnd", true)
            ]
        );

        assert_eq!(uninstall_file(&path, Agent::Codex).unwrap().len(), 3);
        let value: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(value["hooks"]["SessionStart"].as_array().unwrap().len(), 1);
        assert_eq!(
            value["hooks"]["SessionEnd"][0]["hooks"][0]["command"],
            "cyber hook session-end"
        );
        assert!(value["hooks"].get("UserPromptSubmit").is_none());
        assert!(uninstall_file(&path, Agent::Codex).unwrap().is_empty());

        let bad = r#"{"hooks": {"SessionStart": {}}}"#;
        fs::write(&path, bad).unwrap();
        assert!(install_file(&path, Agent::Codex, "cyber").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), bad);
    }

    #[test]
    fn a_codex_config_declares_hooks_only_outside_its_trust_state() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!codex_config_declares_hooks(dir.path()));
        let config = dir.path().join("config.toml");
        fs::write(&config, "model = \"m\"\n[hooks.state.\"/x/hooks.json:session_start:0:0\"]\ntrusted_hash = \"h\"\n").unwrap();
        assert!(!codex_config_declares_hooks(dir.path()));
        fs::write(&config, "[[hooks.SessionStart]]\n[[hooks.SessionStart.hooks]]\ntype = \"command\"\ncommand = \"echo\"\n").unwrap();
        assert!(codex_config_declares_hooks(dir.path()));
    }

    #[test]
    fn cursor_gets_one_flat_hook_with_a_version() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("hooks.json");
        fs::write(
            &path,
            r#"{"hooks": {"stop": [{"command": "./audit.sh"}], "sessionStart": [{"command": "other"}]}}"#,
        )
        .unwrap();
        assert_eq!(
            status_file(&path, Agent::Cursor).unwrap(),
            [("sessionStart", false)]
        );
        assert_eq!(
            install_file(&path, Agent::Cursor, "cyber").unwrap().added,
            ["sessionStart"]
        );
        assert!(install_file(&path, Agent::Cursor, "cyber")
            .unwrap()
            .is_empty());
        let text = fs::read_to_string(&path).unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["version"], 1);
        assert!(text.starts_with("{\n  \"version\": 1,"), "{text}");
        assert_eq!(
            value["hooks"]["sessionStart"],
            serde_json::json!([{"command": "other"}, {"command": "cyber hook session-start --agent cursor"}])
        );
        assert_eq!(value["hooks"]["stop"][0]["command"], "./audit.sh");
        assert_eq!(
            status_file(&path, Agent::Cursor).unwrap(),
            [("sessionStart", true)]
        );
        assert!(status_file(&path, Agent::Codex)
            .unwrap()
            .iter()
            .all(|(_, has)| !has));
        assert_eq!(
            uninstall_file(&path, Agent::Cursor).unwrap(),
            ["sessionStart"]
        );
        let value: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(
            value["hooks"]["sessionStart"],
            serde_json::json!([{"command": "other"}])
        );
        assert_eq!(value["hooks"]["stop"][0]["command"], "./audit.sh");
    }

    #[test]
    fn gemini_gets_three_named_hooks_beside_its_other_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(
            &path,
            r#"{"theme": "Default", "mcpServers": {"x": {"command": "x"}}}"#,
        )
        .unwrap();
        assert_eq!(
            install_file(&path, Agent::Gemini, "cyber").unwrap().added,
            ["SessionStart", "BeforeAgent", "SessionEnd"]
        );
        assert!(install_file(&path, Agent::Gemini, "cyber")
            .unwrap()
            .is_empty());
        let value: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(value["theme"], "Default");
        assert_eq!(value["mcpServers"]["x"]["command"], "x");
        assert_eq!(
            value["hooks"]["BeforeAgent"][0]["hooks"][0],
            serde_json::json!({"name": "cyber-prompt", "type": "command", "command": "cyber hook prompt --agent gemini"})
        );
        assert!(status_file(&path, Agent::Gemini)
            .unwrap()
            .iter()
            .all(|(_, has)| *has));
        assert!(!status_file(&path, Agent::ClaudeCode).unwrap()[1].1);
        assert_eq!(uninstall_file(&path, Agent::Gemini).unwrap().len(), 3);
        let value: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert!(value
            .get("hooks")
            .is_some_and(|h| h.as_object().unwrap().is_empty()));
        assert_eq!(value["mcpServers"]["x"]["command"], "x");
    }

    #[test]
    fn hooks_run_the_absolute_path_and_a_bare_cyber_is_repointed() {
        let dir = tempfile::tempdir().unwrap();
        let path = codex_hooks_path(dir.path());
        fs::write(
            &path,
            r#"{"hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": "cyber hook session-start --agent codex"}]}]}}"#,
        )
        .unwrap();
        let bin = "/opt/my tools/cyber";
        let done = install_file(&path, Agent::Codex, bin).unwrap();
        assert_eq!(done.added, ["UserPromptSubmit", "SessionEnd"]);
        assert_eq!(done.updated, ["SessionStart"]);
        let commands = cyber_commands(&path, Agent::Codex);
        assert_eq!(commands.len(), 3);
        assert!(commands
            .iter()
            .all(|c| c.starts_with("'/opt/my tools/cyber' hook ")));
        assert_eq!(
            command_program(&commands[0]).as_deref(),
            Some("/opt/my tools/cyber")
        );
        assert!(install_file(&path, Agent::Codex, bin).unwrap().is_empty());
        let done = install_file(&path, Agent::Codex, "/usr/bin/cyber").unwrap();
        assert!(done.added.is_empty());
        assert_eq!(done.updated.len(), 3);
    }

    #[test]
    fn claude_code_hooks_go_to_settings_local_and_old_ones_are_found_in_settings() {
        let ws = tempfile::tempdir().unwrap();
        let shared = shared_settings_path(ws.path());
        fs::create_dir_all(shared.parent().unwrap()).unwrap();
        fs::write(
            &shared,
            r#"{"hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": "cyber hook session-start"}, {"type": "command", "command": "team-tool start"}]}]}}"#,
        )
        .unwrap();
        assert!(status(ws.path()).unwrap()[0].1);
        assert_eq!(claude_code_shared(ws.path()).unwrap(), ["SessionStart"]);
        install(ws.path(), "/usr/bin/cyber").unwrap();
        assert!(settings_path(ws.path()).ends_with(".claude/settings.local.json"));
        assert_eq!(
            cyber_commands(&settings_path(ws.path()), Agent::ClaudeCode).len(),
            3
        );
        uninstall_file(&shared, Agent::ClaudeCode).unwrap();
        let value: Value = serde_json::from_str(&fs::read_to_string(&shared).unwrap()).unwrap();
        assert_eq!(
            value["hooks"]["SessionStart"][0]["hooks"][0]["command"],
            "team-tool start"
        );
        assert!(claude_code_shared(ws.path()).unwrap().is_empty());
    }

    #[test]
    fn shell_quote_leaves_plain_paths_and_quotes_the_rest() {
        assert_eq!(shell_quote("/usr/local/bin/cyber"), "/usr/local/bin/cyber");
        assert_eq!(shell_quote("/a b/cyber"), "'/a b/cyber'");
        assert_eq!(shell_quote("/it's/cyber"), "'/it'\\''s/cyber'");
        assert_eq!(
            command_program(&format!("{} hook prompt", shell_quote("/it's/cyber"))).as_deref(),
            Some("/it's/cyber")
        );
    }

    #[test]
    fn bin_path_is_written_private_and_only_when_it_changes() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path().join("h");
        assert!(read_bin_path(&home).is_none());
        assert!(write_bin_path(&home, Path::new("/usr/bin/cyber")).unwrap());
        assert!(!write_bin_path(&home, Path::new("/usr/bin/cyber")).unwrap());
        assert_eq!(read_bin_path(&home).unwrap(), Path::new("/usr/bin/cyber"));
        #[cfg(unix)]
        assert_eq!(crate::perms::mode(&bin_path_file(&home)), Some(0o600));
    }

    #[test]
    fn the_codex_guard_goes_beside_the_session_hooks_in_hooks_json() {
        let dir = tempfile::tempdir().unwrap();
        let path = codex_hooks_path(dir.path());
        install_file(&path, Agent::Codex, "/opt/cyber").unwrap();
        let plan = guard_plan(&path, GuardAgent::Codex, "/opt/cyber", 2000, false).unwrap();
        assert_eq!(plan.change, "add");
        plan.apply().unwrap();
        let v: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        let entry = &v["hooks"]["PreToolUse"][0];
        assert_eq!(entry["matcher"], "^(Bash|apply_patch|mcp__.*)$");
        assert_eq!(
            entry["hooks"][0]["command"],
            "/opt/cyber guard check --agent codex"
        );
        assert_eq!(entry["hooks"][0]["timeout"], 3);
        let closed = guard_plan(&path, GuardAgent::Codex, "/opt/cyber", 2000, true).unwrap();
        assert!(!closed.text.contains("onFailure"));
        assert_eq!(v["hooks"]["SessionStart"].as_array().unwrap().len(), 1);
        assert_eq!(
            guard_installed(&path, GuardAgent::Codex)
                .unwrap()
                .as_deref(),
            Some("/opt/cyber guard check --agent codex")
        );
        assert_eq!(
            guard_installed(&path, GuardAgent::ClaudeCode).unwrap(),
            None
        );
        let removed = guard_remove_plan(&path, GuardAgent::Codex).unwrap();
        assert_eq!(removed.change, "remove");
        removed.apply().unwrap();
        assert_eq!(guard_installed(&path, GuardAgent::Codex).unwrap(), None);
        assert_eq!(uninstall_file(&path, Agent::Codex).unwrap().len(), 3);
    }
    #[test]
    fn the_guard_entry_reports_what_the_agent_does_when_cyber_fails() {
        let dir = tempfile::tempdir().unwrap();
        let path = claude_settings_path(dir.path());
        assert_eq!(guard_entry(&path, GuardAgent::ClaudeCode).unwrap(), None);
        for (closed, on_failure) in [(false, None), (true, Some("block"))] {
            guard_plan(&path, GuardAgent::ClaudeCode, "/opt/cyber", 2000, closed)
                .unwrap()
                .apply()
                .unwrap();
            let entry = guard_entry(&path, GuardAgent::ClaudeCode).unwrap().unwrap();
            assert_eq!(entry.command, "/opt/cyber guard check --agent claude-code");
            assert_eq!(entry.on_failure.as_deref(), on_failure);
            assert_eq!(entry.fail_closed, closed);
        }
        let text = fs::read_to_string(&path)
            .unwrap()
            .replace("\"block\"", "\"continue\"");
        fs::write(&path, text).unwrap();
        let entry = guard_entry(&path, GuardAgent::ClaudeCode).unwrap().unwrap();
        assert_eq!(entry.on_failure.as_deref(), Some("continue"));
        assert!(!entry.fail_closed);
        assert_eq!(
            guard_installed(&path, GuardAgent::ClaudeCode)
                .unwrap()
                .as_deref(),
            Some("/opt/cyber guard check --agent claude-code")
        );
        let cursor = dir.path().join("hooks.json");
        for closed in [false, true] {
            guard_plan(&cursor, GuardAgent::Cursor, "/opt/cyber", 2000, closed)
                .unwrap()
                .apply()
                .unwrap();
            let entry = guard_entry(&cursor, GuardAgent::Cursor).unwrap().unwrap();
            assert_eq!(entry.fail_closed, closed);
            assert_eq!(entry.on_failure, None);
        }
        let codex = codex_hooks_path(dir.path());
        guard_plan(&codex, GuardAgent::Codex, "/opt/cyber", 2000, true)
            .unwrap()
            .apply()
            .unwrap();
        assert!(
            !guard_entry(&codex, GuardAgent::Codex)
                .unwrap()
                .unwrap()
                .fail_closed
        );
    }

    #[test]
    fn entries_are_ours() {
        let name = names::PROGRAM;
        let dir = tempfile::tempdir().unwrap();
        let path = codex_hooks_path(dir.path());
        assert_eq!(
            install_file(&path, Agent::Codex, name).unwrap().added.len(),
            3
        );
        assert!(install_file(&path, Agent::Codex, name).unwrap().is_empty());
        assert!(status_file(&path, Agent::Codex)
            .unwrap()
            .iter()
            .all(|s| s.1));
        assert_eq!(cyber_commands(&path, Agent::Codex).len(), 3, "{name}");
        assert_eq!(
            uninstall_file(&path, Agent::Codex).unwrap().len(),
            3,
            "{name}"
        );
        assert!(status_file(&path, Agent::Codex)
            .unwrap()
            .iter()
            .all(|s| !s.1));
        let other = dir.path().join("other.json");
        fs::write(
            &other,
            r#"{"hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": "team-tool hook session-start"}]}]}}"#,
        )
        .unwrap();
        assert!(status_file(&other, Agent::Codex)
            .unwrap()
            .iter()
            .all(|s| !s.1));
    }
}
