use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::config::{Config, Workspace};
use crate::error::{Error, Result};
use crate::notes::normalise;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum File {
    Config,
    Workspace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    Count,
    Clock,
    Switch,
    List,
    Command,
    Choice(&'static [&'static str]),
    Path,
    Version,
    Handle,
    Default(crate::chips::Names),
}

const KEYS: [(&str, File, Shape); 26] = [
    ("transcript_roots", File::Config, Shape::List),
    ("exclude_roots", File::Config, Shape::List),
    ("ingest_interval_minutes", File::Config, Shape::Count),
    ("dream_at", File::Config, Shape::Clock),
    ("model_command", File::Config, Shape::Command),
    ("required_notes", File::Workspace, Shape::List),
    ("budget_bytes", File::Workspace, Shape::Count),
    ("passes_off", File::Workspace, Shape::List),
    ("lessons", File::Workspace, Shape::Switch),
    ("snapshot_keep_days", File::Workspace, Shape::Count),
    ("min_cyber_version", File::Workspace, Shape::Version),
    ("guard_note", File::Workspace, Shape::Path),
    (
        "guard.fail",
        File::Workspace,
        Shape::Choice(&["open", "closed"]),
    ),
    ("guard.timeout_ms", File::Workspace, Shape::Count),
    (
        "team.inbox",
        File::Workspace,
        Shape::Choice(&["local", "shared"]),
    ),
    ("member", File::Config, Shape::Handle),
    (
        "share_lessons",
        File::Config,
        Shape::Choice(&["off", "rules"]),
    ),
    ("auto_keep", File::Config, Shape::Switch),
    ("remember_keep", File::Config, Shape::Switch),
    ("memory_sources", File::Config, Shape::List),
    ("memory_sources_off", File::Config, Shape::List),
    ("rules_budget_bytes", File::Config, Shape::Count),
    ("reinject_every", File::Config, Shape::Count),
    (
        "chip_defaults",
        File::Config,
        Shape::Default(crate::chips::Names::Chip),
    ),
    (
        "loadout_defaults",
        File::Config,
        Shape::Default(crate::chips::Names::Loadout),
    ),
    ("scorecard_holdout", File::Config, Shape::Switch),
];

pub const PERSON_KEYS: [&str; 7] = [
    "share_lessons",
    "memory_sources",
    "auto_keep",
    "remember_keep",
    "chip_defaults",
    "loadout_defaults",
    "scorecard_holdout",
];

pub const SECURITY_KEYS: [&str; 5] = [
    "min_cyber_version",
    "guard_note",
    "guard.fail",
    "guard.timeout_ms",
    "team.inbox",
];

pub fn keys() -> impl Iterator<Item = &'static str> {
    KEYS.iter().map(|(k, _, _)| *k)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    Set(String),
    Unset,
    Add(String),
    Remove(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Plan {
    pub file: File,
    pub path: PathBuf,
    pub key: String,
    pub before: Option<String>,
    pub after: Option<String>,
    pub changed: bool,
    pub also: Vec<(Option<String>, Option<String>)>,
    #[serde(skip)]
    pub text: String,
    #[serde(skip)]
    pub read: String,
}

impl Plan {
    pub fn diff(&self) -> String {
        let mut out = format!("{}\n", self.path.display());
        if !self.changed {
            out.push_str("  (no change)\n");
            return out;
        }
        out.push_str(&format!(
            "- {}\n",
            self.before.as_deref().unwrap_or("(none)")
        ));
        out.push_str(&format!(
            "+ {}\n",
            self.after.as_deref().unwrap_or("(none)")
        ));
        for (before, after) in &self.also {
            out.push_str(&format!("- {}\n", before.as_deref().unwrap_or("(none)")));
            out.push_str(&format!("+ {}\n", after.as_deref().unwrap_or("(none)")));
        }
        out
    }
}

fn bad(message: impl Into<String>) -> Error {
    Error::Setting(message.into())
}

fn shape(key: &str) -> Result<(File, Shape)> {
    KEYS.iter()
        .find(|(k, _, _)| *k == key)
        .map(|(_, f, s)| (*f, *s))
        .ok_or_else(|| {
            bad(format!(
                "unknown key {key:?}; one of: {}",
                keys().collect::<Vec<_>>().join(", ")
            ))
        })
}

pub fn file_of(home: &Path, key: &str) -> Result<(File, PathBuf)> {
    let (file, _) = shape(key)?;
    let path = match file {
        File::Config => home.join("config.toml"),
        File::Workspace => {
            let cfg = Config::load_in(home)?;
            cfg.workspace_dir()?.join(".cyber").join("cyber.toml")
        }
    };
    Ok((file, path))
}

pub fn plan(home: &Path, key: &str, op: &Op) -> Result<Plan> {
    let (file, path) = file_of(home, key)?;
    let text = std::fs::read_to_string(&path).map_err(|e| Error::io_at(&path, e))?;
    let ws_root = match file {
        File::Workspace => Some(Config::load_in(home)?.workspace_dir()?.to_path_buf()),
        File::Config => None,
    };
    let mut plan = plan_text(file, &path, &text, key, op, ws_root.as_deref())?;
    if plan.changed && SECURITY_KEYS.contains(&key) && key != "min_cyber_version" {
        raise_floor(&mut plan, ws_root.as_deref())?;
    }
    Ok(plan)
}

fn raise_floor(plan: &mut Plan, ws_root: Option<&Path>) -> Result<()> {
    let floor = crate::accept::FIRST_VERSION;
    let current = find_line(&plan.text, "min_cyber_version", None).and_then(|(_, line)| {
        line.split_once('=')
            .map(|(_, v)| v.trim().trim_matches('"').to_owned())
    });
    let lower = match current.as_deref().map(crate::config::parse_version) {
        None => true,
        Some(None) => false,
        Some(Some(v)) => crate::config::parse_version(floor).is_some_and(|f| v < f),
    };
    if lower {
        let raised = plan_text(
            File::Workspace,
            &plan.path,
            &plan.text,
            "min_cyber_version",
            &Op::Set(floor.to_owned()),
            ws_root,
        )?;
        plan.also.push((raised.before, raised.after));
        plan.text = raised.text;
    }
    if find_line(&plan.text, "workspace_id", None).is_none() {
        let line = format!("workspace_id = \"{}\"", ulid::Ulid::generate());
        plan.text = insert_top_level(&plan.text, &line);
        plan.also.push((None, Some(line)));
    }
    Ok(())
}

pub fn plan_text(
    file: File,
    path: &Path,
    text: &str,
    key: &str,
    op: &Op,
    ws_root: Option<&Path>,
) -> Result<Plan> {
    let (_, shape) = shape(key)?;
    let (table, name) = match key.split_once('.') {
        Some((table, name)) => (Some(table), name),
        None => (None, key),
    };
    let found = find_line(text, name, table);
    let before = found.as_ref().map(|(_, l)| l.clone());
    let value_text = before
        .as_deref()
        .and_then(|l| l.split_once('=').map(|(_, v)| v.trim().to_owned()));
    let after: Option<String> = match (op, shape) {
        (Op::Unset, _) => None,
        (Op::Set(v), Shape::Count) => {
            let n: u64 = v
                .trim()
                .parse()
                .map_err(|_| bad(format!("{key} must be a whole number, found {v:?}")))?;
            if n == 0 {
                return Err(bad(format!("{key} must be at least 1")));
            }
            Some(format!("{name} = {n}"))
        }
        (Op::Set(v), Shape::Clock) => {
            let v = v.trim();
            if !crate::config::is_clock_time(v) {
                return Err(bad(format!(
                    "{key} is a time of day as HH:MM, 24-hour with two digits each, such as 04:30; found {v:?}"
                )));
            }
            Some(format!("{key} = \"{v}\""))
        }
        (Op::Set(v), Shape::Choice(words)) => {
            let v = v.trim();
            if !words.contains(&v) {
                return Err(bad(format!(
                    "{key} is one of {}, found {v:?}",
                    words.join(", ")
                )));
            }
            Some(format!("{name} = \"{v}\""))
        }
        (Op::Set(v), Shape::Path) => {
            let rel = normalise(Path::new(v.trim()));
            if !crate::config::stays_inside(&rel) || rel.as_os_str().is_empty() {
                return Err(bad(format!(
                    "{key} must be relative to the workspace and without `..`, found {v:?}"
                )));
            }
            Some(format!(
                "{key} = {}",
                serde_json::to_string(&rel.to_string_lossy()).expect("a string serialises")
            ))
        }
        (Op::Set(v), Shape::Handle) => {
            let v = v.trim();
            if !valid_handle(v) {
                return Err(bad(format!(
                    "{key} is letters, digits, - and _, at most 32 characters, found {v:?}"
                )));
            }
            Some(format!("{key} = \"{v}\""))
        }
        (Op::Set(v), Shape::Version) => {
            let v = v.trim();
            if crate::config::parse_version(v).is_none() {
                return Err(bad(format!(
                    "{key} is a version such as 0.6.0, found {v:?}"
                )));
            }
            Some(format!("{key} = \"{v}\""))
        }

        (Op::Set(v), Shape::Switch) => {
            let on = match v.trim() {
                "on" | "true" | "yes" => true,
                "off" | "false" | "no" => false,
                other => return Err(bad(format!("{key} is on or off, found {other:?}"))),
            };
            Some(format!("{key} = {on}"))
        }
        (Op::Set(v), Shape::Command) => {
            let argv = parse_command(key, v)?;
            Some(format!(
                "{key} = [{}]",
                argv.iter()
                    .map(|p| serde_json::to_string(p).expect("a string serialises"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        }
        (Op::Set(_), Shape::List | Shape::Default(_)) => {
            return Err(bad(format!(
                "{key} is a list: use cyber config add or remove"
            )))
        }
        (Op::Add(_) | Op::Remove(_), s) if !matches!(s, Shape::List | Shape::Default(_)) => {
            return Err(bad(format!("{key} is not a list: use cyber config set")))
        }
        (Op::Add(v) | Op::Remove(v), _) => {
            let mut items = match &value_text {
                Some(value) => parse_list(key, value)?,
                None if key == "transcript_roots" => crate::config::default_transcript_roots(),
                None => Vec::new(),
            };
            let v = match key {
                "required_notes" => {
                    let root = ws_root.ok_or_else(|| bad("no workspace"))?;
                    let rel = normalise(Path::new(v.trim()));
                    if matches!(op, Op::Add(_)) && !root.join(&rel).is_file() {
                        return Err(bad(format!("no note at {}", rel.display())));
                    }
                    rel.to_string_lossy().into_owned()
                }
                "chip_defaults" | "loadout_defaults" => {
                    let raw = v.trim();
                    let names = match key {
                        "loadout_defaults" => crate::chips::Names::Loadout,
                        _ => crate::chips::Names::Chip,
                    };
                    let word = names.word();
                    if matches!(op, Op::Remove(_)) && items.iter().any(|i| i == raw) {
                        raw.to_owned()
                    } else {
                        crate::chips::normalise_entry_for(names, raw)
                            .map_err(|why| bad(format!("{raw:?} is not a {word} default: {why}; write profile:<profile>=<{word}> or project:<absolute folder>=<{word}>")))?
                    }
                }
                "transcript_roots" | "exclude_roots" if matches!(op, Op::Add(_)) => {
                    let v = v.trim();
                    if !(v.starts_with('/') || v.starts_with("~/")) {
                        return Err(bad(format!(
                            "{key} entries are absolute paths or start with ~/, found {v:?}"
                        )));
                    }
                    v.to_owned()
                }
                _ => v.trim().to_owned(),
            };
            if v.is_empty() {
                return Err(bad("an empty value"));
            }
            let same = |item: &String| match key {
                "required_notes" => normalise(Path::new(item)) == Path::new(&v),
                _ => item.trim_end_matches('/') == v.trim_end_matches('/'),
            };
            match op {
                Op::Add(_) => {
                    if !items.iter().any(same) {
                        items.push(v.clone());
                    }
                }
                _ => {
                    let n = items.len();
                    items.retain(|i| !same(i));
                    if items.len() == n {
                        return Err(bad(format!("{v} is not in {key}")));
                    }
                }
            }
            Some(format!(
                "{key} = [{}]",
                items
                    .iter()
                    .map(|p| serde_json::to_string(p).expect("a string serialises"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        }
    };
    let last = found.as_ref().map(|(i, _)| array_end(text, *i));
    let new_text = match (&found, &after, last) {
        (Some((i, line)), Some(after), Some(last)) => {
            let indent: String = line.chars().take_while(|c| c.is_whitespace()).collect();
            replace_lines(text, *i, last, Some(&format!("{indent}{after}")))
        }
        (Some((i, _)), None, Some(last)) => replace_lines(text, *i, last, None),
        (None, Some(after), _) => match table {
            Some(table) => insert_in_table(text, table, after),
            None => insert_top_level(text, after),
        },
        _ => text.to_owned(),
    };
    check(file, &new_text, ws_root)?;
    let changed = new_text != text;
    Ok(Plan {
        file,
        path: path.to_path_buf(),
        key: key.to_owned(),
        before,
        after,
        changed,
        also: Vec::new(),
        text: new_text,
        read: text.to_owned(),
    })
}

pub fn valid_handle(text: &str) -> bool {
    (1..=32).contains(&text.len())
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn insert_in_table(text: &str, table: &str, line: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let header = format!("[{table}]");
    let Some(start) = lines.iter().position(|l| l.trim() == header) else {
        let mut out = text.trim_end().to_owned();
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        return format!("{out}{header}\n{line}\n");
    };
    let end = lines
        .iter()
        .enumerate()
        .skip(start + 1)
        .find(|(_, l)| l.trim_start().starts_with('['))
        .map_or(lines.len(), |(i, _)| i);
    let mut at = end;
    while at > start + 1 && lines[at - 1].trim().is_empty() {
        at -= 1;
    }
    let mut out: Vec<&str> = lines[..at].to_vec();
    out.push(line);
    out.extend_from_slice(&lines[at..]);
    out.join("\n") + "\n"
}

pub fn apply(plan: &Plan) -> Result<()> {
    if plan.changed {
        let now = match std::fs::read_to_string(&plan.path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(Error::io_at(&plan.path, e)),
        };
        if now != plan.read {
            return Err(bad(format!(
                "{} changed since it was read; nothing written",
                plan.path.display()
            )));
        }
        crate::util::write_atomic(&plan.path, plan.text.as_bytes())?;
    }
    Ok(())
}

fn find_line(text: &str, key: &str, table: Option<&str>) -> Option<(usize, String)> {
    let mut current: Option<String> = None;
    for (i, line) in text.lines().enumerate() {
        let t = line.trim_start();
        if t.starts_with('[') {
            current = Some(t.trim().trim_matches(['[', ']']).trim().to_owned());
            table?;
            continue;
        }
        if current.as_deref() != table {
            continue;
        }
        if t.starts_with('#') {
            continue;
        }
        if let Some(rest) = t.strip_prefix(key) {
            if rest.trim_start().starts_with('=') {
                return Some((i, line.to_owned()));
            }
        }
    }
    None
}

fn parse_list(key: &str, value: &str) -> Result<Vec<String>> {
    if !(value.starts_with('[') && value.ends_with(']')) {
        return Err(bad(format!(
            "{key} is not a one-line array; edit the file by hand"
        )));
    }
    let parsed: toml::Value = toml::from_str(&format!("v = {value}"))
        .map_err(|e| bad(format!("{key} does not parse: {e}")))?;
    Ok(parsed
        .get("v")
        .and_then(|v| v.as_array())
        .ok_or_else(|| bad(format!("{key} is not an array")))?
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect())
}

fn array_end(text: &str, at: usize) -> usize {
    let lines: Vec<&str> = text.lines().collect();
    let value = lines[at].split_once('=').map_or("", |(_, v)| v.trim());
    if !value.starts_with('[') || value.ends_with(']') {
        return at;
    }
    for (i, line) in lines.iter().enumerate().skip(at + 1) {
        let code = line.split('#').next().unwrap_or("").trim_end();
        if code.ends_with(']') {
            return i;
        }
    }
    at
}

fn parse_command(key: &str, value: &str) -> Result<Vec<String>> {
    let value = value.trim();
    let argv: Vec<String> = if value.starts_with('[') {
        serde_json::from_str(value).map_err(|e| {
            bad(format!(
                "{key} as a JSON array of strings does not parse: {e}"
            ))
        })?
    } else {
        value.split_whitespace().map(str::to_owned).collect()
    };
    if argv.first().is_none_or(|p| p.is_empty()) {
        return Err(bad(format!("{key} needs at least the program")));
    }
    Ok(argv)
}

fn replace_lines(text: &str, from: usize, to: usize, with: Option<&str>) -> String {
    let mut out: Vec<&str> = Vec::new();
    for (i, l) in text.lines().enumerate() {
        if i == from {
            if let Some(w) = with {
                out.push(w);
            }
        } else if i < from || i > to {
            out.push(l);
        }
    }
    let mut s = out.join("\n");
    if text.ends_with('\n') {
        s.push('\n');
    }
    s
}

fn insert_top_level(text: &str, line: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let at = lines
        .iter()
        .position(|l| l.trim_start().starts_with('['))
        .unwrap_or(lines.len());
    let mut out: Vec<&str> = lines[..at].to_vec();
    while out.last().is_some_and(|l| l.trim().is_empty()) {
        out.pop();
    }
    if !out.is_empty() {
        out.push("");
    }
    out.push(line);
    if at < lines.len() {
        out.push("");
        out.extend_from_slice(&lines[at..]);
    }
    out.join("\n") + "\n"
}

fn check(file: File, text: &str, ws_root: Option<&Path>) -> Result<()> {
    match file {
        File::Config => {
            let cfg =
                toml::from_str::<Config>(text).map_err(|e| bad(format!("would not load: {e}")))?;
            let tables = !cfg.runners.is_empty() || !cfg.roles.is_empty();
            if tables && crate::runners::has_legacy_keys(&cfg) {
                return Err(bad(
                    "config.toml has [runners], so model_command and reviewer_command_override no longer apply: change a runner instead (cyber runners)",
                ));
            }
        }
        File::Workspace => {
            let ws: Workspace =
                toml::from_str(text).map_err(|e| bad(format!("would not load: {e}")))?;
            let _ = (ws, ws_root);
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Shown {
    pub config: PathBuf,
    pub workspace: Option<PathBuf>,
    pub workspaces: Vec<PathBuf>,
    pub transcript_roots: Vec<String>,
    pub exclude_roots: Vec<String>,
    pub ingest_interval_minutes: u64,
    pub dream_at: String,
    pub required_notes: Vec<PathBuf>,
    pub budget_bytes: Option<usize>,
    pub passes_off: Vec<String>,
    pub lessons: Option<bool>,
    pub snapshot_keep_days: Option<u32>,
    pub workspace_file: Option<PathBuf>,
    pub settings: Vec<Setting>,
    pub waiting: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Setting {
    pub key: String,
    pub value: String,
    pub from: Source,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Config,
    Workspace,
    Default,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::Config => "config.toml",
            Source::Workspace => ".cyber/cyber.toml",
            Source::Default => "default",
        }
    }
}

fn list<T: std::fmt::Display>(items: &[T]) -> String {
    let quoted: Vec<String> = items
        .iter()
        .map(|i| format!("{:?}", i.to_string()))
        .collect();
    format!("[{}]", quoted.join(", "))
}

fn written(table: Option<&toml::Table>, key: &str) -> bool {
    let Some(table) = table else { return false };
    match key.split_once('.') {
        Some((t, k)) => table
            .get(t)
            .and_then(|v| v.as_table())
            .is_some_and(|t| t.contains_key(k)),
        None => table.contains_key(key),
    }
}

fn read_table(path: &Path) -> Option<toml::Table> {
    std::fs::read_to_string(path).ok()?.parse().ok()
}

fn value_of(key: &str, cfg: &Config, ws: Option<&Workspace>) -> Option<String> {
    let r = &cfg.remember;
    let v = match key {
        "transcript_roots" => list(&cfg.transcript_roots),
        "exclude_roots" => list(&cfg.exclude_roots),
        "ingest_interval_minutes" => cfg.ingest_interval_minutes.to_string(),
        "dream_at" => cfg.dream_at.clone(),
        "model_command" => list(&cfg.model_command),
        "member" => cfg.member.clone().unwrap_or_else(|| "none".to_owned()),
        "share_lessons" => cfg
            .share_lessons
            .clone()
            .unwrap_or_else(|| "off".to_owned()),
        "auto_keep" => on_off(r.auto_keep),
        "remember_keep" => on_off(r.remember_keep),
        "memory_sources" => list(&r.memory_sources),
        "memory_sources_off" => list(&r.memory_sources_off),
        "rules_budget_bytes" => r.rules_budget().to_string(),
        "reinject_every" => r.reinject_every().to_string(),
        "chip_defaults" => list(&r.chip_defaults),
        "loadout_defaults" => list(&r.loadout_defaults),
        "scorecard_holdout" => on_off(r.scorecard_holdout),
        _ => {
            let ws = ws?;
            match key {
                "required_notes" => list(
                    &ws.required_notes
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect::<Vec<_>>(),
                ),
                "budget_bytes" => ws.budget_bytes.to_string(),
                "passes_off" => list(&ws.passes_off),
                "lessons" => on_off(ws.lessons),
                "snapshot_keep_days" => ws
                    .snapshot_keep_days
                    .map_or_else(|| "keep all".to_owned(), |d| d.to_string()),
                "min_cyber_version" => ws
                    .min_cyber_version
                    .clone()
                    .unwrap_or_else(|| "none".to_owned()),
                "guard_note" => ws.guard_note_path().display().to_string(),
                "guard.fail" => ws.guard.fail.unwrap_or_default().to_string(),
                "guard.timeout_ms" => ws
                    .guard
                    .timeout_ms
                    .unwrap_or(crate::accept::DEFAULT_TIMEOUT_MS)
                    .to_string(),
                "team.inbox" => ws.team.inbox.unwrap_or_default().to_string(),
                _ => return None,
            }
        }
    };
    Some(v)
}

fn on_off(on: bool) -> String {
    if on { "on" } else { "off" }.to_owned()
}

fn settings_of(
    cfg: &Config,
    ws: Option<&Workspace>,
    config_file: Option<&toml::Table>,
    ws_file: Option<&toml::Table>,
) -> Vec<Setting> {
    let mut out = Vec::new();
    for (key, file, _) in KEYS {
        let Some(value) = value_of(key, cfg, ws) else {
            continue;
        };
        let from = match file {
            File::Config if written(config_file, key) => Source::Config,
            File::Workspace if written(ws_file, key) => Source::Workspace,
            _ => Source::Default,
        };
        out.push(Setting {
            key: key.to_owned(),
            value,
            from,
        });
    }
    if let Some(cmd) = &cfg.reviewer_command_override {
        out.push(Setting {
            key: "reviewer_command_override".to_owned(),
            value: list(cmd),
            from: Source::Config,
        });
    }
    for (table, values) in [("role", &cfg.roles), ("fallback", &cfg.fallback)] {
        for (name, value) in values {
            let value = match value {
                toml::Value::String(s) => s.clone(),
                toml::Value::Array(a) => list(
                    &a.iter()
                        .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_owned))
                        .collect::<Vec<_>>(),
                ),
                other => other.to_string(),
            };
            out.push(Setting {
                key: format!("{table}.{name}"),
                value,
                from: Source::Config,
            });
        }
    }
    out
}

pub fn show(home: &Path) -> Result<Shown> {
    let cfg = Config::load_in(home)?;
    let ws = Workspace::load_optional(&cfg)?;
    let config_file = read_table(&home.join("config.toml"));
    let workspace_file = ws
        .as_ref()
        .map(|w| w.root.join(".cyber").join("cyber.toml"));
    let ws_file = workspace_file.as_deref().and_then(read_table);
    let settings = settings_of(&cfg, ws.as_ref(), config_file.as_ref(), ws_file.as_ref());
    let waiting = ws
        .as_ref()
        .map(|w| w.waiting.iter().map(ToString::to_string).collect())
        .unwrap_or_default();
    Ok(Shown {
        workspace_file,
        settings,
        waiting,
        config: home.join("config.toml"),
        workspace: cfg.workspace.clone(),
        workspaces: cfg
            .workspace_entries()
            .into_iter()
            .map(|e| e.path)
            .collect(),
        transcript_roots: cfg.transcript_roots.clone(),
        exclude_roots: cfg.exclude_roots.clone(),
        ingest_interval_minutes: cfg.ingest_interval_minutes,
        dream_at: cfg.dream_at.clone(),
        required_notes: ws
            .as_ref()
            .map(|w| w.required_notes.clone())
            .unwrap_or_default(),
        budget_bytes: ws.as_ref().map(|w| w.budget_bytes),
        passes_off: ws
            .as_ref()
            .map(|w| w.passes_off.clone())
            .unwrap_or_default(),
        lessons: ws.as_ref().map(|w| w.lessons),
        snapshot_keep_days: ws.as_ref().and_then(|w| w.snapshot_keep_days),
    })
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;

    const CFG: &str = "# cyber machine configuration\n\n# `transcript_roots`\ntranscript_roots = [\"~/.claude*/projects\"]\n\n# `ingest_interval_minutes` (10)\ningest_interval_minutes = 10\n";

    #[test]
    fn model_command_is_set_whole_over_a_multi_line_array() {
        let text = include_str!("../templates/config.toml")
            .replace("workspace = \"{{workspace}}\"", "# workspace");
        let plan = p(
            &text,
            "model_command",
            Op::Set(r#"["ollama", "run", "llama3"]"#.into()),
        )
        .unwrap();
        assert_eq!(
            plan.after.as_deref(),
            Some(r#"model_command = ["ollama", "run", "llama3"]"#)
        );
        assert!(
            !plan.text.contains("--no-session-persistence"),
            "{}",
            plan.text
        );
        assert!(plan.text.contains("ingest_interval_minutes = 10"));
        let cfg: Config = toml::from_str(&plan.text).unwrap();
        assert_eq!(cfg.model_command, ["ollama", "run", "llama3"]);
        let plan = p(&text, "model_command", Op::Set("mymodel --json".into())).unwrap();
        assert_eq!(
            plan.after.as_deref(),
            Some(r#"model_command = ["mymodel", "--json"]"#)
        );
        let plan = p(&text, "model_command", Op::Unset).unwrap();
        let cfg: Config = toml::from_str(&plan.text).unwrap();
        assert_eq!(cfg.model_command, crate::config::default_model_command());
        assert!(p(&text, "model_command", Op::Set("  ".into())).is_err());
        assert!(p(&text, "model_command", Op::Add("x".into())).is_err());
    }

    fn p(text: &str, key: &str, op: Op) -> Result<Plan> {
        plan_text(
            File::Config,
            Path::new("/h/config.toml"),
            text,
            key,
            &op,
            None,
        )
    }

    #[test]
    fn set_rewrites_one_line_and_keeps_the_comments() {
        let plan = p(CFG, "ingest_interval_minutes", Op::Set("15".into())).unwrap();
        assert_eq!(plan.before.as_deref(), Some("ingest_interval_minutes = 10"));
        assert_eq!(plan.after.as_deref(), Some("ingest_interval_minutes = 15"));
        assert_eq!(plan.text, CFG.replace("= 10", "= 15"));
        assert!(plan
            .diff()
            .contains("- ingest_interval_minutes = 10\n+ ingest_interval_minutes = 15"));
    }

    #[test]
    fn a_missing_key_is_added_at_the_end() {
        let plan = p(CFG, "dream_at", Op::Set("04:00".into())).unwrap();
        assert_eq!(plan.before, None);
        assert_eq!(plan.text, format!("{CFG}\ndream_at = \"04:00\"\n"));
        let tables = "a = 1\n\n[x]\nb = 2\n";
        let plan = p(tables, "dream_at", Op::Set("04:00".into())).unwrap();
        assert_eq!(plan.text, "a = 1\n\ndream_at = \"04:00\"\n\n[x]\nb = 2\n");
    }

    #[test]
    fn lists_add_and_remove_once() {
        let plan = p(
            CFG,
            "exclude_roots",
            Op::Add("~/.claude-work2/projects".into()),
        )
        .unwrap();
        assert_eq!(
            plan.after.as_deref(),
            Some("exclude_roots = [\"~/.claude-work2/projects\"]")
        );
        let again = p(
            &plan.text,
            "exclude_roots",
            Op::Add("~/.claude-work2/projects/".into()),
        )
        .unwrap();
        assert!(!again.changed);
        let removed = p(
            &plan.text,
            "exclude_roots",
            Op::Remove("~/.claude-work2/projects".into()),
        )
        .unwrap();
        assert_eq!(removed.after.as_deref(), Some("exclude_roots = []"));
        assert!(p(CFG, "exclude_roots", Op::Remove("/x".into())).is_err());
    }

    #[test]
    fn chip_defaults_add_and_remove_entries_and_are_never_set_whole() {
        let added = p(
            CFG,
            "chip_defaults",
            Op::Add("profile:default=craft".into()),
        )
        .unwrap();
        assert_eq!(
            added.after.as_deref(),
            Some("chip_defaults = [\"profile:default=craft\"]")
        );
        let more = p(
            &added.text,
            "chip_defaults",
            Op::Add("project:/Users/me/code/site=UI".into()),
        )
        .unwrap();
        assert_eq!(
            more.after.as_deref(),
            Some("chip_defaults = [\"profile:default=craft\", \"project:/Users/me/code/site=ui\"]")
        );
        let cfg: Config = toml::from_str(&more.text).unwrap();
        assert_eq!(cfg.remember.chip_defaults.len(), 2);
        assert!(
            !p(
                &more.text,
                "chip_defaults",
                Op::Add("profile:default=CRAFT".into())
            )
            .unwrap()
            .changed
        );
        assert!(
            p(CFG, "chip_defaults", Op::Add("project:~/code=ui".into()))
                .unwrap()
                .changed
        );
        let removed = p(
            &more.text,
            "chip_defaults",
            Op::Remove("profile:default=craft".into()),
        )
        .unwrap();
        assert_eq!(
            removed.after.as_deref(),
            Some("chip_defaults = [\"project:/Users/me/code/site=ui\"]")
        );
        assert!(p(CFG, "chip_defaults", Op::Remove("profile:x=craft".into())).is_err());
        let err = p(CFG, "chip_defaults", Op::Set("profile:x=craft".into())).unwrap_err();
        assert!(err.to_string().contains("is a list"), "{err}");
        assert!(p(&added.text, "chip_defaults", Op::Unset).is_ok());
    }

    #[test]
    fn a_chip_default_that_does_not_parse_is_refused_but_can_be_removed() {
        for bad in [
            "team:x=craft",
            "profile:work",
            "profile:=craft",
            "profile:work=Not A Chip",
            "profile:work=../x",
            "project:relative/dir=craft",
            "project:/a/../b=craft",
            "project:=craft",
            "craft",
        ] {
            assert!(
                p(CFG, "chip_defaults", Op::Add(bad.into())).is_err(),
                "{bad}"
            );
        }
        let hand = "chip_defaults = [\"project:relative=craft\"]\n";
        let removed = p(
            hand,
            "chip_defaults",
            Op::Remove("project:relative=craft".into()),
        )
        .unwrap();
        assert_eq!(removed.after.as_deref(), Some("chip_defaults = []"));
    }

    #[test]
    fn loadout_defaults_take_loadout_entries_the_way_chip_defaults_do() {
        let added = p(
            CFG,
            "loadout_defaults",
            Op::Add("project:/Users/me/code/site=Web".into()),
        )
        .unwrap();
        assert_eq!(
            added.after.as_deref(),
            Some("loadout_defaults = [\"project:/Users/me/code/site=web\"]")
        );
        let cfg: Config = toml::from_str(&added.text).unwrap();
        assert_eq!(cfg.remember.loadout_defaults.len(), 1);
        assert!(cfg.remember.chip_defaults.is_empty());
        let removed = p(
            &added.text,
            "loadout_defaults",
            Op::Remove("project:/Users/me/code/site=web".into()),
        )
        .unwrap();
        assert_eq!(removed.after.as_deref(), Some("loadout_defaults = []"));
        let err = p(CFG, "loadout_defaults", Op::Set("profile:x=web".into())).unwrap_err();
        assert!(err.to_string().contains("is a list"), "{err}");
        let err = p(
            CFG,
            "loadout_defaults",
            Op::Add("profile:x=Not A Name".into()),
        )
        .unwrap_err();
        assert!(
            err.to_string().contains("is not a loadout default"),
            "{err}"
        );
        assert!(PERSON_KEYS.contains(&"loadout_defaults"));
        assert!(keys().any(|k| k == "loadout_defaults"));
    }

    #[test]
    fn chip_defaults_is_a_person_key() {
        assert!(PERSON_KEYS.contains(&"chip_defaults"));
        assert!(keys().any(|k| k == "chip_defaults"));
    }

    #[test]
    fn remember_keep_is_a_person_only_switch_that_defaults_on() {
        assert!(PERSON_KEYS.contains(&"remember_keep"));
        assert!(keys().any(|k| k == "remember_keep"));
        let off = p(CFG, "remember_keep", Op::Set("off".into())).unwrap();
        assert_eq!(off.after.as_deref(), Some("remember_keep = false"));
        let cfg: Config = toml::from_str(&off.text).unwrap();
        assert!(!cfg.remember.remember_keep);
        assert!(p(CFG, "remember_keep", Op::Set("half".into())).is_err());
    }

    #[test]
    fn scorecard_holdout_is_a_person_only_switch() {
        assert!(PERSON_KEYS.contains(&"scorecard_holdout"));
        assert!(keys().any(|k| k == "scorecard_holdout"));
        let on = p(CFG, "scorecard_holdout", Op::Set("on".into())).unwrap();
        assert_eq!(on.after.as_deref(), Some("scorecard_holdout = true"));
        let cfg: Config = toml::from_str(&on.text).unwrap();
        assert!(cfg.remember.scorecard_holdout);
        let off = p(&on.text, "scorecard_holdout", Op::Set("off".into())).unwrap();
        assert_eq!(off.after.as_deref(), Some("scorecard_holdout = false"));
        assert!(p(CFG, "scorecard_holdout", Op::Set("half".into())).is_err());
        assert!(p(CFG, "scorecard_holdout", Op::Add("on".into())).is_err());
    }

    #[test]
    fn a_clock_time_is_two_digits_each_and_the_message_says_so() {
        for bad in ["4:30", "04:5", "24:00", "04:60", "0430", ""] {
            let err = p(CFG, "dream_at", Op::Set(bad.into()))
                .unwrap_err()
                .to_string();
            assert!(
                err.contains("HH:MM") && err.contains("two digits each") && !err.contains("TOML"),
                "{bad:?}: {err}"
            );
        }
        let plan = p(CFG, "dream_at", Op::Set(" 04:30 ".into())).unwrap();
        assert_eq!(plan.after.as_deref(), Some("dream_at = \"04:30\""));
    }

    #[test]
    fn a_new_root_is_absolute_or_under_the_home_but_any_entry_can_go() {
        for key in ["transcript_roots", "exclude_roots"] {
            for bad in ["relative/path", "./x", "~x/y", "~"] {
                let err = p(CFG, key, Op::Add(bad.into())).unwrap_err().to_string();
                assert!(
                    err.contains("absolute paths or start with ~/"),
                    "{key} {bad}: {err}"
                );
            }
            for good in ["/Volumes/Old", "~/.claude-work/projects"] {
                assert!(p(CFG, key, Op::Add(good.into())).is_ok(), "{key} {good}");
            }
        }
        let odd = "exclude_roots = [\"old/relative\"]\n";
        let removed = p(odd, "exclude_roots", Op::Remove("old/relative".into())).unwrap();
        assert_eq!(removed.after.as_deref(), Some("exclude_roots = []"));
    }

    #[test]
    fn transcript_roots_without_a_line_start_from_the_defaults() {
        let plan = p("# c\n", "transcript_roots", Op::Add("/Volumes/Old".into())).unwrap();
        let after = plan.after.unwrap();
        assert!(after.contains("~/.codex/sessions") && after.contains("/Volumes/Old"));
    }

    #[test]
    fn values_the_loader_rejects_are_refused() {
        assert!(p(CFG, "ingest_interval_minutes", Op::Set("0".into())).is_err());
        assert!(p(CFG, "dream_at", Op::Set("25:00".into())).is_err());
        assert!(p(CFG, "nope", Op::Set("1".into())).is_err());
        assert!(p(CFG, "exclude_roots", Op::Set("x".into())).is_err());
        let multi = "transcript_roots = [\n  \"a\",\n]\n";
        assert!(p(multi, "transcript_roots", Op::Add("b".into())).is_err());
    }

    #[test]
    fn apply_refuses_a_file_changed_since_it_was_planned() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, CFG).unwrap();
        let plan = plan_text(
            File::Config,
            &path,
            CFG,
            "ingest_interval_minutes",
            &Op::Set("20".into()),
            None,
        )
        .unwrap();
        std::fs::write(&path, format!("{CFG}auto_keep = true\n")).unwrap();
        let err = apply(&plan).unwrap_err().to_string();
        assert!(err.contains("changed since it was read"), "{err}");
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains("auto_keep"));
        std::fs::write(&path, CFG).unwrap();
        apply(&plan).unwrap();
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains("ingest_interval_minutes = 20"));
    }

    #[test]
    fn unset_removes_the_line() {
        let plan = p(CFG, "ingest_interval_minutes", Op::Unset).unwrap();
        assert!(!plan.text.contains("ingest_interval_minutes ="));
        assert!(plan.text.contains("# `ingest_interval_minutes` (10)"));
    }

    #[test]
    fn table_keys_are_written_under_their_table() {
        let ws = "notes_dir = \"notes\"\nentry_note = \"notes/A.md\"\n";
        let wp = |text: &str, key: &str, op: Op| {
            plan_text(
                File::Workspace,
                Path::new("/w/.cyber/cyber.toml"),
                text,
                key,
                &op,
                None,
            )
        };
        let plan = wp(ws, "guard.fail", Op::Set("closed".into())).unwrap();
        assert_eq!(plan.text, format!("{ws}\n[guard]\nfail = \"closed\"\n"));
        let both = wp(&plan.text, "guard.timeout_ms", Op::Set("500".into())).unwrap();
        assert!(both
            .text
            .ends_with("[guard]\nfail = \"closed\"\ntimeout_ms = 500\n"));
        let tables = format!("{ws}\n[guard]\nfail = \"closed\"\n\n[team]\ninbox = \"local\"\n");
        let open = wp(&tables, "guard.fail", Op::Set("open".into())).unwrap();
        assert_eq!(open.before.as_deref(), Some("fail = \"closed\""));
        assert!(open
            .text
            .contains("[guard]\nfail = \"open\"\n\n[team]\ninbox = \"local\""));
        let added = wp(&tables, "guard.timeout_ms", Op::Set("900".into())).unwrap();
        assert!(added
            .text
            .contains("fail = \"closed\"\ntimeout_ms = 900\n\n[team]"));
        assert_eq!(find_line(&tables, "inbox", None), None);
        assert!(wp(ws, "team.inbox", Op::Set("everyone".into())).is_err());
        assert!(wp(ws, "guard.timeout_ms", Op::Set("90000".into())).is_err());
        assert!(wp(ws, "guard_note", Op::Set("../Guard.md".into())).is_err());
        assert!(wp(ws, "min_cyber_version", Op::Set("soon".into())).is_err());
        let note = wp(ws, "guard_note", Op::Set("notes/Rules.md".into())).unwrap();
        assert!(note.text.contains("guard_note = \"notes/Rules.md\""));
    }

    #[test]
    fn workspace_keys_and_required_notes() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("notes")).unwrap();
        std::fs::write(dir.path().join("notes/A.md"), "# A\n").unwrap();
        let ws = "notes_dir = \"notes\"\nentry_note = \"notes/A.md\"\nrequired_notes = []\n";
        let wp = |text: &str, key: &str, op: Op| {
            plan_text(
                File::Workspace,
                Path::new("/w/.cyber/cyber.toml"),
                text,
                key,
                &op,
                Some(dir.path()),
            )
        };
        let plan = wp(ws, "required_notes", Op::Add("./notes/A.md".into())).unwrap();
        assert_eq!(
            plan.after.as_deref(),
            Some("required_notes = [\"notes/A.md\"]")
        );
        assert!(wp(ws, "required_notes", Op::Add("notes/B.md".into())).is_err());
        let off = wp(ws, "lessons", Op::Set("off".into())).unwrap();
        assert!(off.text.contains("lessons = false"));
        assert!(wp(ws, "snapshot_keep_days", Op::Set("0".into())).is_err());
        let keep = wp(ws, "snapshot_keep_days", Op::Set("30".into())).unwrap();
        assert!(keep.text.contains("snapshot_keep_days = 30"));
    }
}
