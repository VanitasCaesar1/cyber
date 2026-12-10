//! `hippo hooks install|uninstall|status`: hippo's three hooks in an
//! agent's hooks file, for Claude Code a workspace's
//! `.claude/settings.local.json` and for Codex the user's
//! `$CODEX_HOME/hooks.json` (the same `hooks` shape).
//!
//! [`install_file`] adds, for `SessionStart`, `UserPromptSubmit` and
//! `SessionEnd`, a command hook running `<hippo> hook session-start`,
//! `<hippo> hook prompt` and `<hippo> hook session-end` (with `--agent
//! codex` for Codex), unless the event already has a hook whose command
//! runs that subcommand for that agent. `<hippo>` is the absolute path of
//! the binary ([`binary_path`]), so a `hippo` placed earlier on `PATH`
//! never sees a session (`docs/designs/common.md`, rule 4); an existing
//! entry that runs another path, or a bare `hippo`, is rewritten to it.
//! Everything else in the file is kept, in its order: the file is read
//! into an order-keeping tree, the entries are appended, and the tree is
//! written back with two-space indentation, atomically. A file that is not
//! a JSON object is refused and left alone.
//!
//! Claude Code's hooks live in `.claude/settings.local.json`, which is the
//! person's own. `.claude/settings.json` is the file teams commit; an
//! absolute path there would break for teammates and name the owner's home
//! folder, so hippo writes nothing there, and [`claude_code_shared`] finds
//! the entries an older hippo put there, for `hooks install` to move.
//! [`status_file`] reports which events have their hook. Codex's trust in
//! a hook is Codex's own: nothing here reads or writes its `config.toml`.
//!
//! Cursor's `~/.cursor/hooks.json` has another shape, `{"version": 1,
//! "hooks": {"<event>": [{"command": …}]}}`, with no group around each
//! hook, and hippo adds only `sessionStart` there ([`CURSOR_HOOKS`]): Cursor
//! has no prompt hook that can add context.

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
    pin_overridden, project_copies, remove_copies, remove_project_copies, CopyReport, SCAN_LIMIT,
};
pub use gaps::*;

/// Each hook event and the `hippo hook` subcommand it runs.
pub const HOOKS: [(&str, &str); 3] = [
    ("SessionStart", "session-start"),
    ("UserPromptSubmit", "prompt"),
    ("SessionEnd", "session-end"),
];

/// Gemini CLI's hook events and their subcommands: its prompt event is
/// `BeforeAgent`.
pub const GEMINI_HOOKS: [(&str, &str); 3] = [
    ("SessionStart", "session-start"),
    ("BeforeAgent", "prompt"),
    ("SessionEnd", "session-end"),
];

/// Cursor's one hook event and its subcommand.
pub const CURSOR_HOOKS: [(&str, &str); 1] = [("sessionStart", "session-start")];

/// The Claude Code user hook (`hippo hooks install --user`): the kept rules
/// in every session, inside the workspace or not.
pub const CLAUDE_USER_HOOKS: [(&str, &str); 1] = [("SessionStart", "session-start --rules-only")];

/// The agent whose hooks file is meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agent {
    ClaudeCode,
    /// Claude Code's user `settings.json`: the rules-only start hook.
    ClaudeCodeUser,
    Codex,
    Cursor,
    Gemini,
}

impl Agent {
    /// The events hippo hooks for this agent, with their subcommands.
    pub fn events(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Agent::Cursor => &CURSOR_HOOKS,
            Agent::Gemini => &GEMINI_HOOKS,
            Agent::ClaudeCodeUser => &CLAUDE_USER_HOOKS,
            _ => &HOOKS,
        }
    }

    /// How hippo's command for `sub` ends: `hook <sub>`, and for Codex
    /// `hook <sub> --agent codex`.
    fn suffix(self, sub: &str) -> String {
        match self {
            Agent::ClaudeCode | Agent::ClaudeCodeUser => format!("hook {sub}"),
            Agent::Codex => format!("hook {sub} --agent codex"),
            Agent::Cursor => format!("hook {sub} --agent cursor"),
            Agent::Gemini => format!("hook {sub} --agent gemini"),
        }
    }

    /// The command hippo's hook for `sub` runs: `bin`, quoted for a shell
    /// when it needs it, then [`Agent::suffix`].
    pub fn command(self, bin: &str, sub: &str) -> String {
        format!("{} {}", shell_quote(bin), self.suffix(sub))
    }

    /// The group hippo adds for `sub`. Codex keeps the start block and the
    /// relevant notes in context rather than in a file
    /// (`additionalContextLimit: 0`; hippo holds them under the budget),
    /// and gives `SessionEnd` the longest timeout it allows, 3 seconds.
    fn entry(self, bin: &str, sub: &str) -> J {
        let command = J::Scalar(Value::from(self.command(bin, sub)));
        if self == Agent::Cursor {
            return J::Object(vec![("command".into(), command)]);
        }
        if self == Agent::Gemini {
            // Gemini CLI lists hooks by name in `/hooks`.
            let hook = vec![
                (
                    "name".into(),
                    J::Scalar(Value::from(format!("hippo-{sub}"))),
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
        if self == Agent::Codex {
            hook.push(match sub {
                "session-end" => ("timeout".into(), J::Scalar(Value::from(3))),
                _ => ("additionalContextLimit".into(), J::Scalar(Value::from(0))),
            });
        }
        J::Object(vec![("hooks".into(), J::Array(vec![J::Object(hook)]))])
    }
}

/// The folders the agents keep their settings in: the user's home,
/// `$CLAUDE_CONFIG_DIR` and Codex's home. The CLI fills it once from its
/// environment ([`AgentDirs::from_env`]); tests and the demo
/// pass their own, so nothing below reads the process's environment.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct AgentDirs {
    pub user_home: Option<PathBuf>,
    /// A non-empty `CLAUDE_CONFIG_DIR`.
    pub claude_config_dir: Option<PathBuf>,
    /// A non-empty `CODEX_HOME`, else `<user_home>/.codex`.
    pub codex_home: Option<PathBuf>,
}

impl AgentDirs {
    /// This process's folders.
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

/// An agent as the coverage rows and the hook log name it: one row per
/// Claude Code profile, Codex home, and the other agents' one each.
/// Serialised as the CLI's `--agent` values and the log's `agent` strings.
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

    /// The name in the hook log and on the command line.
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

/// The folder `agent`'s sessions are written to: `<dir>/projects` for
/// Claude Code (`dir` the profile folder), `<dir>/sessions` for Codex (`dir`
/// its home), and the adapter's default root for the others, expanded
/// against `dirs.user_home`. `None` when it can't be named (no `dir`, no
/// home).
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

/// Whether `agent`'s transcript folder ([`transcript_folder`]) is in
/// `exclude_roots`, so the hook stands aside and ingest reads nothing
/// there. An entry at the folder or above it excludes it; one deeper, for
/// one project, doesn't. A folder that can't be named is not excluded.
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

/// A Claude Code profile's user settings: `<profile>/settings.json`.
pub fn claude_settings_path(profile_dir: &Path) -> PathBuf {
    profile_dir.join("settings.json")
}

/// The profile Claude Code uses when nothing names one:
/// `$CLAUDE_CONFIG_DIR` when set, else `<user_home>/.claude`.
pub fn default_claude_profile(dirs: &AgentDirs) -> Option<PathBuf> {
    dirs.claude_config_dir
        .clone()
        .or_else(|| dirs.user_home.as_ref().map(|h| h.join(".claude")))
}

/// The profile folder of a Claude Code transcript: the parent of the
/// nearest `projects` component above the transcript's folder.
pub fn claude_profile_dir(transcript: &Path) -> Option<PathBuf> {
    transcript
        .parent()?
        .ancestors()
        .find(|a| a.file_name().is_some_and(|n| n == "projects"))
        .and_then(Path::parent)
        .map(Path::to_path_buf)
}

/// `<workspace>/.claude/settings.local.json`, the person's own Claude Code
/// settings for the workspace, where hippo's hooks go.
pub fn settings_path(workspace: &Path) -> PathBuf {
    workspace.join(".claude").join("settings.local.json")
}

/// `<workspace>/.claude/settings.json`, the settings a team commits, where
/// hippo before 0.5.0 put its hooks.
pub fn shared_settings_path(workspace: &Path) -> PathBuf {
    workspace.join(".claude").join("settings.json")
}

/// `word` as one shell word: as it is when it holds only characters a
/// shell leaves alone, else in single quotes.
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

/// The path hooks and plugins should run: a stable link to this binary
/// ([`linked_binary`]: on `PATH`, or in `~/.local/bin`, `~/.cargo/bin`,
/// `/opt/homebrew/bin` or `/usr/local/bin`), which stays valid across
/// upgrades where its target does not; this binary's own canonical path
/// otherwise. Writers of `bin-path` use [`chosen_binary`].
pub fn binary_path() -> io::Result<PathBuf> {
    if let Some(linked) = linked_binary()? {
        return Ok(linked);
    }
    let exe = std::env::current_exe()?;
    Ok(fs::canonicalize(&exe).unwrap_or(exe))
}

/// `$HIPPO_HOME/bin-path`: the binary's absolute path, for the plugins
/// (Claude Code, dsh, OpenCode), which ship in repositories and so cannot
/// carry one. They run the path in it and fall back to `PATH` only when it
/// is missing.
pub fn bin_path_file(home: &Path) -> PathBuf {
    home.join("bin-path")
}

/// Writes `bin` to `$HIPPO_HOME/bin-path` (0600), unless it already says
/// that; returns whether it wrote.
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

/// The path in `$HIPPO_HOME/bin-path`, if the file holds one.
pub fn read_bin_path(home: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(bin_path_file(home)).ok()?;
    let line = text.lines().next()?.trim();
    (!line.is_empty()).then(|| PathBuf::from(line))
}

/// `~/.cursor/hooks.json`, Cursor's user hooks file.
pub fn cursor_hooks_path(dirs: &AgentDirs) -> Option<PathBuf> {
    dirs.user_home
        .as_ref()
        .map(|home| home.join(".cursor").join("hooks.json"))
}

/// `~/.gemini/settings.json`, Gemini CLI's user settings, which hold its
/// hooks.
pub fn gemini_settings_path(dirs: &AgentDirs) -> Option<PathBuf> {
    dirs.user_home
        .as_ref()
        .map(|home| home.join(".gemini").join("settings.json"))
}

/// `<codex home>/hooks.json`, the user layer's hooks file.
pub fn codex_hooks_path(codex_home: &Path) -> PathBuf {
    codex_home.join("hooks.json")
}

/// Whether `<codex home>/config.toml` declares hooks in a `[hooks]` table
/// (any key but `state`, where Codex keeps its trust). Codex then loads
/// both files and warns. A missing or unreadable file declares none.
pub fn codex_config_declares_hooks(codex_home: &Path) -> bool {
    let Ok(text) = fs::read_to_string(codex_home.join("config.toml")) else {
        return false;
    };
    let Ok(value) = text.parse::<toml::Table>() else {
        return false;
    };
    matches!(value.get("hooks"), Some(toml::Value::Table(hooks)) if hooks.keys().any(|k| k != "state"))
}

/// A JSON value that keeps the order of an object's keys.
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
                        // A repeated key: the last one wins, as serde_json does.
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

    /// Sets the command of every hippo hook under this event's entries
    /// that ends with `wanted` to `command`; returns whether any changed.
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

    /// Whether any hook command under this event's entries is hippo's,
    /// ending with `wanted` ([`Agent::suffix`]).
    fn runs(&self, wanted: &str) -> bool {
        let J::Array(entries) = self else {
            return false;
        };
        // Claude Code and Codex group hooks under `hooks`; Cursor lists
        // them directly.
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

/// Which of the three events have their hook for a Claude Code session in
/// `workspace`: in `.claude/settings.local.json`, or in the shared
/// `.claude/settings.json` where an older hippo put it.
pub fn status(workspace: &Path) -> Result<Vec<(&'static str, bool)>> {
    let local = status_file(&settings_path(workspace), Agent::ClaudeCode)?;
    let shared = status_file(&shared_settings_path(workspace), Agent::ClaudeCode)?;
    Ok(local
        .into_iter()
        .zip(shared)
        .map(|((event, a), (_, b))| (event, a || b))
        .collect())
}

/// The events whose hippo hook sits in `workspace`'s shared
/// `.claude/settings.json`, where hippo before 0.5.0 put it.
pub fn claude_code_shared(workspace: &Path) -> Result<Vec<&'static str>> {
    Ok(
        status_file(&shared_settings_path(workspace), Agent::ClaudeCode)?
            .into_iter()
            .filter(|(_, has)| *has)
            .map(|(event, _)| event)
            .collect(),
    )
}

/// Which of the three events have `agent`'s hippo hook in the hooks file
/// at `path`.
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

/// The command of every hippo hook for `agent` in the hooks file at
/// `path`, in file order; none when the file is missing or unreadable.
pub fn hippo_commands(path: &Path, agent: Agent) -> Vec<String> {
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

/// The program a hook command runs: its first shell word, unquoted. `None`
/// for a command this simple reading cannot split.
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

/// Whether the Claude Code settings text `text` has a `SessionStart` hook
/// that runs `hippo hook session-start` (the plugin's `--plugin` form and
/// `--rules-only` do not count). Text that isn't a JSON object has none.
pub fn text_runs_session_start(text: &str) -> bool {
    matches!(serde_json::from_str::<J>(text), Ok(tree @ J::Object(_)) if tree
        .get("hooks")
        .and_then(|h| h.get("SessionStart"))
        .is_some_and(|e| e.runs(&Agent::ClaudeCode.suffix("session-start"))))
}

/// Whether the Claude Code settings text `text` enables hippo's plugin:
/// `enabledPlugins["hippo@hippo"]` is `true`. A false value, a missing
/// key, another `hippo@<name>` key or text that doesn't parse is not.
pub fn text_enables_plugin(text: &str) -> bool {
    serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|v| v.get("enabledPlugins")?.get("hippo@hippo")?.as_bool())
        .unwrap_or(false)
}

/// What [`install_file`] changed: the events whose hook it added, and those
/// whose existing hippo hook it pointed at the binary.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Installed {
    pub added: Vec<&'static str>,
    pub updated: Vec<&'static str>,
}

impl Installed {
    /// Nothing was written.
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.updated.is_empty()
    }
}

/// Adds the missing hooks to `workspace`'s `.claude/settings.local.json`,
/// running `bin`, as [`install_file`] does.
pub fn install(workspace: &Path, bin: &str) -> Result<Installed> {
    install_file(&settings_path(workspace), Agent::ClaudeCode, bin)
}

/// Adds `agent`'s missing hooks to the hooks file at `path`, each running
/// `bin`, creating the file and its folder when missing, and rewrites an
/// existing hippo hook that runs anything else (a bare `hippo` found on
/// `PATH`, an old path) to run `bin`. Nothing is written when every hook is
/// there and runs `bin`. A file that is a symbolic link is written through
/// to its target ([`write_target`]).
pub fn install_file(path: &Path, agent: Agent, bin: &str) -> Result<Installed> {
    install_file_locked(path, agent, bin, &skills::lock_for_write)
}

/// [`install_file`] with the profile lock taken by `lock`: held from the
/// read to the write, so a skill toggle in the same profile's file waits.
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

/// Plans [`install_file`]: the file's text with `agent`'s hooks added or
/// pointed at `bin`, and what changed. Writes nothing.
pub fn plan_install(path: &Path, agent: Agent, bin: &str) -> Result<SettingsPlan> {
    plan_with(path, |tree| {
        let done = install_tree(tree, path, agent, bin)?;
        Ok((done.added, done.updated, Vec::new()))
    })
}

/// Plans removing `agent`'s hippo hooks from the file at `path`, as
/// [`uninstall_file`] does. Writes nothing.
pub fn plan_uninstall(path: &Path, agent: Agent) -> Result<SettingsPlan> {
    plan_with(path, |tree| {
        Ok((Vec::new(), Vec::new(), uninstall_tree(tree, agent)))
    })
}

/// Plans removing the hippo hooks of every agent in `agents` from the
/// file at `path` (Claude Code's full hook and its rules-only entry), as
/// one plan. Writes nothing.
pub fn plan_uninstall_all(path: &Path, agents: &[Agent]) -> Result<SettingsPlan> {
    plan_with(path, |tree| {
        let mut removed: Events = Vec::new();
        for &agent in agents {
            for event in uninstall_tree(tree, agent) {
                if !removed.contains(&event) {
                    removed.push(event);
                }
            }
        }
        Ok((Vec::new(), Vec::new(), removed))
    })
}

/// Plans a Claude Code profile's full hook: its rules-only entry, if any,
/// removed, and the three hooks added or pointed at `bin`.
pub fn plan_claude_full(path: &Path, bin: &str) -> Result<SettingsPlan> {
    plan_with(path, |tree| {
        let removed = uninstall_tree(tree, Agent::ClaudeCodeUser);
        let done = install_tree(tree, path, Agent::ClaudeCode, bin)?;
        Ok((done.added, done.updated, removed))
    })
}

type Events = Vec<&'static str>;

/// Reads the file at `path` (an empty object when missing), lets `change`
/// edit the tree, and returns the plan: `none` when it changed nothing.
fn plan_with(
    path: &Path,
    change: impl FnOnce(&mut J) -> Result<(Events, Events, Events)>,
) -> Result<SettingsPlan> {
    let mut tree = read(path)?.unwrap_or(J::Object(Vec::new()));
    let (added, updated, removed) = change(&mut tree)?;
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
        added,
        updated,
        removed,
    })
}

/// Adds `agent`'s missing hooks to `tree`, or points them at `bin`.
fn install_tree(tree: &mut J, path: &Path, agent: Agent, bin: &str) -> Result<Installed> {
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
                }
                continue;
            }
        }
        let entry = agent.entry(bin, sub);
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

/// Whether hook object `h` is hippo's under either name (`hippo` or
/// `cyber`), its command ending with `wanted`.
fn is_ours(h: &J, wanted: &str) -> bool {
    match h.get("command") {
        Some(J::Scalar(Value::String(c))) => {
            names::mentions_program(c) && c.trim_end().ends_with(wanted)
        }
        _ => false,
    }
}

/// Removes hippo's three hooks from `workspace`'s Claude Code settings,
/// `.claude/settings.local.json` and the shared `.claude/settings.json`
/// both, as [`uninstall_file`] does. Returns the events removed from
/// either.
pub fn uninstall(workspace: &Path) -> Result<Vec<&'static str>> {
    let mut removed = uninstall_file(&settings_path(workspace), Agent::ClaudeCode)?;
    for event in uninstall_file(&shared_settings_path(workspace), Agent::ClaudeCode)? {
        if !removed.contains(&event) {
            removed.push(event);
        }
    }
    Ok(removed)
}

/// Removes `agent`'s three hippo hooks from the hooks file at `path` and
/// returns the events it removed one from; every other key and hook stays
/// as it was, and nothing is written when none was there. An entry left
/// with no hooks, and an event left with no entries, go too.
pub fn uninstall_file(path: &Path, agent: Agent) -> Result<Vec<&'static str>> {
    uninstall_file_locked(path, agent, &skills::lock_for_write)
}

/// [`uninstall_file`] with the profile lock taken by `lock`.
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

/// Removes `agent`'s hippo hooks from `tree`; returns the events it
/// removed one from.
fn uninstall_tree(tree: &mut J, agent: Agent) -> Vec<&'static str> {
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
        entries.retain(|e| !is_ours(e, &wanted));
        let mut any = entries.len() != before;
        for entry in entries.iter_mut() {
            if let Some(J::Array(hooks)) = entry.get_mut("hooks") {
                let n = hooks.len();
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

/// An agent whose pre-tool hook can run the guard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuardAgent {
    /// `PreToolUse` in an account's `settings.json`.
    ClaudeCode,
    /// `BeforeTool` in `~/.gemini/settings.json`.
    Gemini,
    /// `PreToolUse` in `$CODEX_HOME/hooks.json`, beside the session hooks.
    Codex,
    /// `preToolUse` in `~/.cursor/hooks.json`, a flat list of scripts.
    Cursor,
}

impl GuardAgent {
    /// Every agent `hippo guard install` can write a hook for.
    pub const ALL: [GuardAgent; 4] = [
        GuardAgent::ClaudeCode,
        GuardAgent::Gemini,
        GuardAgent::Codex,
        GuardAgent::Cursor,
    ];

    /// The value of `--agent` for `hippo guard check`.
    pub fn name(self) -> &'static str {
        match self {
            GuardAgent::ClaudeCode => "claude-code",
            GuardAgent::Gemini => "gemini",
            GuardAgent::Codex => "codex",
            GuardAgent::Cursor => "cursor",
        }
    }

    fn event(self) -> &'static str {
        match self {
            GuardAgent::ClaudeCode | GuardAgent::Codex => "PreToolUse",
            GuardAgent::Gemini => "BeforeTool",
            GuardAgent::Cursor => "preToolUse",
        }
    }

    /// The tools the hook runs for: shell, file and fetch tools, and MCP
    /// tools in Claude Code.
    fn matcher(self) -> &'static str {
        match self {
            GuardAgent::ClaudeCode => "Bash|Read|Write|Edit|MultiEdit|WebFetch|mcp__.*",
            GuardAgent::Gemini => "run_shell_command|read_file|read_many_files|write_file|replace",
            // Codex names every shell tool `Bash` in a hook's input, file
            // edits `apply_patch` and MCP tools `mcp__<server>__<tool>`.
            GuardAgent::Codex => "^(Bash|apply_patch|mcp__.*)$",
            // cursor-agent's tool names (Shell, Read, Write, Delete) and
            // `MCP:<tool>`; the matcher is a regular expression.
            GuardAgent::Cursor => "^(Shell|Read|Write|Delete|MCP:.*)$",
        }
    }

    fn suffix(self) -> String {
        format!("guard check --agent {}", self.name())
    }

    /// The command the hook runs.
    pub fn command(self, bin: &str) -> String {
        format!("{} {}", shell_quote(bin), self.suffix())
    }

    /// hippo's entry: the matcher and one command hook. The hook's own
    /// timeout is a second past the guard's, which answers by then itself
    /// (`fail`); Claude Code's `onFailure: "block"` makes a missing or
    /// crashed hippo refuse the call when `fail = "closed"`.
    fn entry(self, bin: &str, timeout_ms: u64, fail_closed: bool) -> J {
        let command = J::Scalar(Value::from(self.command(bin)));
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
                ("name".into(), J::Scalar(Value::from("hippo-guard"))),
                ("type".into(), J::Scalar(Value::from("command"))),
                ("command".into(), command),
                ("timeout".into(), J::Scalar(Value::from(timeout_ms + 1000))),
            ],
        };
        if fail_closed && self == GuardAgent::ClaudeCode {
            hook.push(("onFailure".into(), J::Scalar(Value::from("block"))));
        }
        if self == GuardAgent::Cursor {
            // One flat script: Cursor has no groups. `failClosed` makes a
            // missing or crashing hippo refuse the call.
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

/// A planned change to one settings file: hippo's session hooks
/// ([`plan_install`], [`plan_uninstall`]) or the guard's entry
/// ([`guard_plan`]). Planning writes nothing; [`SettingsPlan::apply`]
/// writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsPlan {
    pub path: PathBuf,
    /// `add`, `update`, `remove` or `none`.
    pub change: &'static str,
    /// The file's text after the change.
    pub text: String,
    /// The events whose hook the plan adds, points at the binary, or
    /// removes. The guard's plans leave them empty.
    pub added: Vec<&'static str>,
    pub updated: Vec<&'static str>,
    pub removed: Vec<&'static str>,
}

/// The guard's plan, a [`SettingsPlan`].
pub type GuardPlan = SettingsPlan;

impl SettingsPlan {
    /// Writes the plan through a symbolic link to its target
    /// ([`write_target`]), creating the folder when missing. A plan that
    /// changes nothing writes nothing.
    ///
    /// When the file is a Claude Code profile's `settings.json`, the write
    /// takes the profile's lock, the one `skills::set` holds, so a Repair
    /// and a skill switch never interleave.
    pub fn apply(&self) -> Result<()> {
        if self.change == "none" {
            return Ok(());
        }
        let _held = skills::lock_for_write(&self.path)?;
        self.apply_unlocked()
    }

    /// [`SettingsPlan::apply`] for a caller that already holds the lock.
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

/// The file a write to `path` lands in: `path` itself, or, when it is a
/// symbolic link (a dotfiles repository's settings), the file it points
/// to, so the link survives the write. A link whose target is missing
/// resolves to where it points.
pub fn write_target(path: &Path) -> PathBuf {
    let mut at = path.to_path_buf();
    // A chain of links, followed a bounded number of times.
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

/// Whether the settings file at `path` has hippo's guard entry, and its
/// command when it has.
pub fn guard_installed(path: &Path, agent: GuardAgent) -> Result<Option<String>> {
    let Some(tree) = read(path)? else {
        return Ok(None);
    };
    let wanted = agent.suffix();
    let Some(J::Array(entries)) = tree.get("hooks").and_then(|h| h.get(agent.event())) else {
        return Ok(None);
    };
    for entry in entries {
        // Cursor lists scripts directly; the others group them.
        let flat = std::slice::from_ref(entry);
        let hooks = match entry.get("hooks") {
            Some(J::Array(hooks)) => hooks.as_slice(),
            _ => flat,
        };
        for h in hooks {
            if is_ours(h, &wanted) {
                if let Some(J::Scalar(Value::String(c))) = h.get("command") {
                    return Ok(Some(c.clone()));
                }
            }
        }
    }
    Ok(None)
}

/// Plans adding the guard's entry to the settings file at `path` (or
/// bringing an existing one up to date), every other key kept in order.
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
        added: Vec::new(),
        updated: Vec::new(),
        removed: Vec::new(),
    })
}

/// Plans removing the guard's entry from the settings file at `path`.
pub fn guard_remove_plan(path: &Path, agent: GuardAgent) -> Result<GuardPlan> {
    let none = |text: String| GuardPlan {
        path: path.to_path_buf(),
        change: "none",
        text,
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
        // A sub-agent's transcript, one folder deeper.
        assert_eq!(
            claude_profile_dir(Path::new(
                "/u/me/.claude/projects/-w-app/s1/subagents/agent-a.jsonl"
            )),
            Some(PathBuf::from("/u/me/.claude"))
        );
        // A folder named `projects` below the session folder doesn't count,
        // and a path with none names no profile.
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
            (hook("hippo hook session-start"), true),
            (hook("cyber hook session-start"), true),
            (hook("/opt/bin/hippo hook session-start "), true),
            (hook("/opt/bin/cyber hook session-start "), true),
            (hook("cyber hook session-start --rules-only"), false),
            (hook("cyber hook prompt"), false),
            (hook("PATH=\"$PATH:$HOME/.local/bin\"; command -v hippo >/dev/null 2>&1 && hippo hook session-start --plugin 2>/dev/null; exit 0"), false),
            (hook("hippo hook session-start --rules-only"), false),
            (hook("hippo hook prompt"), false),
            (r#"{"hooks": {"SessionEnd": [{"hooks": [{"type": "command", "command": "hippo hook session-start"}]}]}}"#.to_owned(), false),
            ("not json".to_owned(), false),
            ("[1, 2]".to_owned(), false),
        ] {
            assert_eq!(text_runs_session_start(&text), has, "{text}");
        }
    }

    #[test]
    fn only_hippo_at_hippo_set_true_enables_the_plugin() {
        for (text, on) in [
            (r#"{"enabledPlugins": {"hippo@hippo": true}}"#, true),
            (r#"{"enabledPlugins": {"hippo@hippo": false}}"#, false),
            (r#"{"enabledPlugins": {"other@x": true}}"#, false),
            (r#"{"enabledPlugins": {"hippo@other": true}}"#, false),
            (r#"{"enabledPlugins": {"hippo@hippo": "true"}}"#, false),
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
        // No profile folder, or no home for a default root: not excluded.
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
        // No file: written fresh.
        assert_eq!(status(ws.path()).unwrap().iter().filter(|s| s.1).count(), 0);
        assert_eq!(
            install(ws.path(), "/usr/local/bin/hippo")
                .unwrap()
                .added
                .len(),
            3
        );
        assert!(status(ws.path()).unwrap().iter().all(|s| s.1));
        assert!(install(ws.path(), "/usr/local/bin/hippo")
            .unwrap()
            .is_empty());

        // An existing file keeps its keys, its order and its own hooks.
        let path = settings_path(ws.path());
        let before = r#"{
  "permissions": {"allow": ["Bash(ls)"], "deny": []},
  "model": "opus",
  "hooks": {
    "SessionStart": [{"hooks": [{"type": "command", "command": "echo hi"}]}],
    "SessionEnd": [{"hooks": [{"type": "command", "command": "/usr/local/bin/hippo hook session-end"}]}]
  },
  "env": {"B": "2", "A": "1"}
}"#;
        fs::write(&path, before).unwrap();
        let added = install(ws.path(), "/usr/local/bin/hippo").unwrap();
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

        // Uninstall takes only hippo's hooks out.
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

        // Not an object: refused, untouched.
        fs::write(&path, "[1]").unwrap();
        assert!(install(ws.path(), "/usr/local/bin/hippo").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "[1]");
    }

    #[test]
    fn codex_hooks_are_their_own_and_leave_claude_code_hooks_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = codex_hooks_path(dir.path());
        // A file with the person's hooks and a Claude Code-style hippo hook.
        let before = r#"{
  "description": "mine",
  "hooks": {
    "SessionStart": [{"matcher": "startup", "hooks": [{"type": "command", "command": "echo hi"}]}],
    "SessionEnd": [{"hooks": [{"type": "command", "command": "hippo hook session-end"}]}]
  }
}"#;
        fs::write(&path, before).unwrap();
        assert!(status_file(&path, Agent::Codex)
            .unwrap()
            .iter()
            .all(|s| !s.1));
        assert_eq!(
            install_file(&path, Agent::Codex, "hippo")
                .unwrap()
                .added
                .len(),
            3
        );
        assert!(install_file(&path, Agent::Codex, "hippo")
            .unwrap()
            .is_empty());
        let value: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(value["description"], "mine");
        let start = &value["hooks"]["SessionStart"];
        assert_eq!(start[0]["hooks"][0]["command"], "echo hi");
        assert_eq!(
            start[1]["hooks"][0]["command"],
            "hippo hook session-start --agent codex"
        );
        assert_eq!(start[1]["hooks"][0]["additionalContextLimit"], 0);
        assert_eq!(
            value["hooks"]["UserPromptSubmit"][0]["hooks"][0]["additionalContextLimit"],
            0
        );
        let end = &value["hooks"]["SessionEnd"];
        assert_eq!(end.as_array().unwrap().len(), 2);
        assert_eq!(end[1]["hooks"][0]["timeout"], 3);
        // The Claude Code status does not count Codex's hooks.
        assert_eq!(
            status_file(&path, Agent::ClaudeCode).unwrap(),
            [
                ("SessionStart", false),
                ("UserPromptSubmit", false),
                ("SessionEnd", true)
            ]
        );

        // Uninstall takes out Codex's three only.
        assert_eq!(uninstall_file(&path, Agent::Codex).unwrap().len(), 3);
        let value: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(value["hooks"]["SessionStart"].as_array().unwrap().len(), 1);
        assert_eq!(
            value["hooks"]["SessionEnd"][0]["hooks"][0]["command"],
            "hippo hook session-end"
        );
        assert!(value["hooks"].get("UserPromptSubmit").is_none());
        assert!(uninstall_file(&path, Agent::Codex).unwrap().is_empty());

        // A wrong-typed event is refused and left alone.
        let bad = r#"{"hooks": {"SessionStart": {}}}"#;
        fs::write(&path, bad).unwrap();
        assert!(install_file(&path, Agent::Codex, "hippo").is_err());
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
            install_file(&path, Agent::Cursor, "hippo").unwrap().added,
            ["sessionStart"]
        );
        assert!(install_file(&path, Agent::Cursor, "hippo")
            .unwrap()
            .is_empty());
        let text = fs::read_to_string(&path).unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["version"], 1);
        assert!(text.starts_with("{\n  \"version\": 1,"), "{text}");
        assert_eq!(
            value["hooks"]["sessionStart"],
            serde_json::json!([{"command": "other"}, {"command": "hippo hook session-start --agent cursor"}])
        );
        assert_eq!(value["hooks"]["stop"][0]["command"], "./audit.sh");
        assert_eq!(
            status_file(&path, Agent::Cursor).unwrap(),
            [("sessionStart", true)]
        );
        // Neither Claude Code's nor Codex's hooks count it.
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
            install_file(&path, Agent::Gemini, "hippo").unwrap().added,
            ["SessionStart", "BeforeAgent", "SessionEnd"]
        );
        assert!(install_file(&path, Agent::Gemini, "hippo")
            .unwrap()
            .is_empty());
        let value: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(value["theme"], "Default");
        assert_eq!(value["mcpServers"]["x"]["command"], "x");
        assert_eq!(
            value["hooks"]["BeforeAgent"][0]["hooks"][0],
            serde_json::json!({"name": "hippo-prompt", "type": "command", "command": "hippo hook prompt --agent gemini"})
        );
        assert!(status_file(&path, Agent::Gemini)
            .unwrap()
            .iter()
            .all(|(_, has)| *has));
        // Claude Code's status reads other event names.
        assert!(!status_file(&path, Agent::ClaudeCode).unwrap()[1].1);
        assert_eq!(uninstall_file(&path, Agent::Gemini).unwrap().len(), 3);
        let value: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert!(value
            .get("hooks")
            .is_some_and(|h| h.as_object().unwrap().is_empty()));
        assert_eq!(value["mcpServers"]["x"]["command"], "x");
    }

    #[test]
    fn hooks_run_the_absolute_path_and_a_bare_hippo_is_repointed() {
        let dir = tempfile::tempdir().unwrap();
        let path = codex_hooks_path(dir.path());
        fs::write(
            &path,
            r#"{"hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": "hippo hook session-start --agent codex"}]}]}}"#,
        )
        .unwrap();
        let bin = "/opt/my tools/hippo";
        let done = install_file(&path, Agent::Codex, bin).unwrap();
        assert_eq!(done.added, ["UserPromptSubmit", "SessionEnd"]);
        assert_eq!(done.updated, ["SessionStart"]);
        let commands = hippo_commands(&path, Agent::Codex);
        assert_eq!(commands.len(), 3);
        assert!(commands
            .iter()
            .all(|c| c.starts_with("'/opt/my tools/hippo' hook ")));
        assert_eq!(
            command_program(&commands[0]).as_deref(),
            Some("/opt/my tools/hippo")
        );
        assert!(install_file(&path, Agent::Codex, bin).unwrap().is_empty());
        // Another binary later: every entry follows it, none is added.
        let done = install_file(&path, Agent::Codex, "/usr/bin/hippo").unwrap();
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
            r#"{"hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": "hippo hook session-start"}, {"type": "command", "command": "team-tool start"}]}]}}"#,
        )
        .unwrap();
        // The old entry counts as installed, and is found for moving.
        assert!(status(ws.path()).unwrap()[0].1);
        assert_eq!(claude_code_shared(ws.path()).unwrap(), ["SessionStart"]);
        install(ws.path(), "/usr/bin/hippo").unwrap();
        assert!(settings_path(ws.path()).ends_with(".claude/settings.local.json"));
        assert_eq!(
            hippo_commands(&settings_path(ws.path()), Agent::ClaudeCode).len(),
            3
        );
        // Moving takes only hippo's entry out of the shared file.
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
        assert_eq!(shell_quote("/usr/local/bin/hippo"), "/usr/local/bin/hippo");
        assert_eq!(shell_quote("/a b/hippo"), "'/a b/hippo'");
        assert_eq!(shell_quote("/it's/hippo"), "'/it'\\''s/hippo'");
        assert_eq!(
            command_program(&format!("{} hook prompt", shell_quote("/it's/hippo"))).as_deref(),
            Some("/it's/hippo")
        );
    }

    #[test]
    fn bin_path_is_written_private_and_only_when_it_changes() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path().join("h");
        assert!(read_bin_path(&home).is_none());
        assert!(write_bin_path(&home, Path::new("/usr/bin/hippo")).unwrap());
        assert!(!write_bin_path(&home, Path::new("/usr/bin/hippo")).unwrap());
        assert_eq!(read_bin_path(&home).unwrap(), Path::new("/usr/bin/hippo"));
        #[cfg(unix)]
        assert_eq!(crate::perms::mode(&bin_path_file(&home)), Some(0o600));
    }

    #[test]
    fn the_codex_guard_goes_beside_the_session_hooks_in_hooks_json() {
        let dir = tempfile::tempdir().unwrap();
        let path = codex_hooks_path(dir.path());
        install_file(&path, Agent::Codex, "/opt/hippo").unwrap();
        let plan = guard_plan(&path, GuardAgent::Codex, "/opt/hippo", 2000, false).unwrap();
        assert_eq!(plan.change, "add");
        plan.apply().unwrap();
        let v: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        let entry = &v["hooks"]["PreToolUse"][0];
        assert_eq!(entry["matcher"], "^(Bash|apply_patch|mcp__.*)$");
        assert_eq!(
            entry["hooks"][0]["command"],
            "/opt/hippo guard check --agent codex"
        );
        assert_eq!(entry["hooks"][0]["timeout"], 3);
        // Codex has no onFailure, so even a closed fail mode adds none.
        let closed = guard_plan(&path, GuardAgent::Codex, "/opt/hippo", 2000, true).unwrap();
        assert!(!closed.text.contains("onFailure"));
        // The session hooks stay; Claude Code's guard status does not see it.
        assert_eq!(v["hooks"]["SessionStart"].as_array().unwrap().len(), 1);
        assert_eq!(
            guard_installed(&path, GuardAgent::Codex)
                .unwrap()
                .as_deref(),
            Some("/opt/hippo guard check --agent codex")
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
    fn entries_under_either_name_are_ours() {
        for name in names::PROGRAMS {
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
            assert_eq!(hippo_commands(&path, Agent::Codex).len(), 3, "{name}");
            assert_eq!(
                uninstall_file(&path, Agent::Codex).unwrap().len(),
                3,
                "{name}"
            );
            assert!(status_file(&path, Agent::Codex)
                .unwrap()
                .iter()
                .all(|s| !s.1));
        }
        // Entries written under one name are followed to the other, never
        // doubled.
        let dir = tempfile::tempdir().unwrap();
        let path = codex_hooks_path(dir.path());
        install_file(&path, Agent::Codex, "hippo").unwrap();
        let done = install_file(&path, Agent::Codex, "cyber").unwrap();
        assert!(done.added.is_empty(), "{done:?}");
        assert_eq!(done.updated.len(), 3);
        // Someone else's hook is not ours under either name.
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
