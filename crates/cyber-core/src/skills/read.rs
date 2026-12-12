use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read as _;
use std::path::{Path, PathBuf};

use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::Value;

use crate::guard::install::claude_accounts;
use crate::hooks::{claude_settings_path, profile_name, AgentDirs, RowAgent, J};

const SKILL_HEAD_MAX: u64 = 64 * 1024;
const PLUGINS_MAX: u64 = 1024 * 1024;
pub(crate) const SETTINGS_MAX: u64 = 4 * 1024 * 1024;
const DESCRIPTION_MAX: usize = 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Override {
    Absent,
    On,
    Off,
    NameOnly,
    UserInvocableOnly,
    Unknown(String),
}

impl Override {
    pub(crate) fn of(value: Option<&J>) -> Override {
        match value {
            None => Override::Absent,
            Some(J::Scalar(Value::String(s))) => match s.as_str() {
                "on" => Override::On,
                "off" => Override::Off,
                "name-only" => Override::NameOnly,
                "user-invocable-only" => Override::UserInvocableOnly,
                other => Override::Unknown(shorten(&Value::from(other).to_string())),
            },
            Some(J::Scalar(v)) => Override::Unknown(shorten(&v.to_string())),
            Some(J::Array(_)) => Override::Unknown("[…]".to_owned()),
            Some(J::Object(_)) => Override::Unknown("{…}".to_owned()),
        }
    }

    pub fn words(&self) -> &'static str {
        match self {
            Override::Absent | Override::On => "On",
            Override::Off => "Off",
            Override::NameOnly => "Name only",
            Override::UserInvocableOnly => "You only",
            Override::Unknown(_) => "Unknown value",
        }
    }
}

fn shorten(text: &str) -> String {
    let shown: String = text.chars().take(40).collect();
    if shown.len() < text.len() {
        format!("{shown}…")
    } else {
        shown
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Switch {
    On,
    Off,
    Words(Override),
    NameDiffers { frontmatter: String },
    Plugin { command: String },
    Unavailable(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Personal,
    Plugin { plugin: String },
    CodexUser,
    Project,
    CodexProject,
    CodexSystem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Why {
    Plugin,
    Project,
    System,
    NameDiffers,
    Value,
    Settings,
    OtherAgent,
}

impl Why {
    pub fn word(self) -> &'static str {
        match self {
            Why::Plugin => "plugin",
            Why::Project => "project",
            Why::System => "system",
            Why::NameDiffers => "name differs",
            Why::Value => "other value",
            Why::Settings => "settings unreadable",
            Why::OtherAgent => "other agent",
        }
    }
}

pub fn hideable(agent: RowAgent, skill: &Skill) -> Result<(), Why> {
    match (agent, &skill.source) {
        (RowAgent::ClaudeCode, Source::Personal) => match &skill.switch {
            Switch::On | Switch::Off => Ok(()),
            Switch::NameDiffers { .. } => Err(Why::NameDiffers),
            Switch::Words(_) => Err(Why::Value),
            Switch::Unavailable(_) => Err(Why::Settings),
            Switch::Plugin { .. } => Err(Why::Plugin),
        },
        (RowAgent::ClaudeCode, Source::Plugin { .. }) => Err(Why::Plugin),
        (RowAgent::ClaudeCode, Source::Project) => Err(Why::Project),
        (RowAgent::Codex, Source::CodexUser) => Ok(()),
        (RowAgent::Codex, Source::CodexProject) => Err(Why::Project),
        (RowAgent::Codex, Source::CodexSystem) => Err(Why::System),
        _ => Err(Why::OtherAgent),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skill {
    pub name: String,
    pub folder: String,
    pub description: Option<String>,
    pub source: Source,
    pub path: PathBuf,
    pub comes_from: Option<PathBuf>,
    pub switch: Switch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileSettings {
    Absent,
    Read,
    Unusable(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub dir: PathBuf,
    pub settings: PathBuf,
    pub state: ProfileSettings,
    pub skills: Vec<Skill>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub claude_code: Vec<Profile>,
    pub codex: Vec<Skill>,
}

pub fn installed(dirs: &AgentDirs) -> Installed {
    let claude_code = claude_accounts(dirs)
        .into_iter()
        .map(|dir| profile(&dir))
        .collect();
    let codex = dirs
        .user_home
        .as_ref()
        .map(|h| h.join(".agents/skills"))
        .map(|d| {
            folder_skills(&d, &Source::CodexUser, |_, _| {
                Switch::Unavailable("Codex's switch comes in a later release".to_owned())
            })
        })
        .unwrap_or_default();
    Installed { claude_code, codex }
}

pub fn installed_in(dirs: &AgentDirs, folder: &Path) -> Installed {
    let mut found = installed(dirs);
    let own = folder.join(".claude/skills");
    let project = folder_skills(&own, &Source::Project, |_, _| {
        Switch::Unavailable("project skills have no switch".to_owned())
    });
    for profile in &mut found.claude_code {
        if same_dir(&own, &profile.dir.join("skills")) {
            continue;
        }
        profile.skills.extend(project.iter().cloned());
        profile
            .skills
            .sort_by(|a, b| (&a.name, &a.folder).cmp(&(&b.name, &b.folder)));
    }
    let own = folder.join(".agents/skills");
    let user = dirs.user_home.as_ref().map(|h| h.join(".agents/skills"));
    if !user.is_some_and(|user| same_dir(&own, &user)) {
        found
            .codex
            .extend(folder_skills(&own, &Source::CodexProject, |_, _| {
                Switch::Unavailable("project skills have no switch".to_owned())
            }));
    }
    if let Some(home) = &dirs.codex_home {
        found.codex.extend(folder_skills(
            &home.join("skills/.system"),
            &Source::CodexSystem,
            |_, _| Switch::Unavailable("system skills have no switch".to_owned()),
        ));
    }
    found
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

pub fn profile_dir(dirs: &AgentDirs, name: &str) -> Option<PathBuf> {
    let mut found = claude_accounts(dirs);
    if let Some(default) = dirs.user_home.as_ref().map(|h| h.join(".claude")) {
        if default.is_dir() && !found.contains(&default) {
            found.push(default);
        }
    }
    found.into_iter().find(|d| profile_name(d) == name)
}

pub(crate) fn profile(dir: &Path) -> Profile {
    let settings = claude_settings_path(dir);
    let (state, tree) = read_settings_file(&settings);
    let overrides = tree.as_ref().map(|t| t.get("skillOverrides"));
    let bad_overrides = matches!(overrides, Some(Some(o)) if !matches!(o, J::Object(_)));
    let state = match (&state, bad_overrides) {
        (ProfileSettings::Unusable(_), _) => state,
        (_, true) => ProfileSettings::Unusable("has a skillOverrides that is not an object".into()),
        _ => state,
    };
    let unusable = match &state {
        ProfileSettings::Unusable(why) => Some(why.clone()),
        _ => None,
    };
    let value_of = |name: &str| -> Override {
        let obj = overrides.flatten();
        Override::of(obj.and_then(|o| o.get(name)))
    };
    let mut skills = folder_skills(
        &dir.join("skills"),
        &Source::Personal,
        |name, frontmatter| {
            if let Some(why) = &unusable {
                return Switch::Unavailable(format!("{} {why}", settings.display()));
            }
            if let Some(fm) = frontmatter.filter(|fm| *fm != name) {
                return Switch::NameDiffers {
                    frontmatter: fm.to_owned(),
                };
            }
            match value_of(name) {
                Override::Absent | Override::On => Switch::On,
                Override::Off => Switch::Off,
                other => Switch::Words(other),
            }
        },
    );
    if let Some(tree) = &tree {
        skills.extend(plugin_skills(dir, tree));
    }
    skills.sort_by(|a, b| (&a.name, &a.folder).cmp(&(&b.name, &b.folder)));
    Profile {
        name: profile_name(dir),
        dir: dir.to_path_buf(),
        settings,
        state,
        skills,
    }
}

fn read_settings_file(path: &Path) -> (ProfileSettings, Option<J>) {
    let landing = crate::hooks::write_target(path);
    match read_capped(&landing, SETTINGS_MAX) {
        Raw::Absent => (ProfileSettings::Absent, Some(J::Object(Vec::new()))),
        Raw::Bytes(bytes) => match parse_settings(&bytes) {
            Ok(tree) => (ProfileSettings::Read, Some(tree)),
            Err(why) => (ProfileSettings::Unusable(why.to_string()), None),
        },
        Raw::NotRegular => (
            ProfileSettings::Unusable("is not a regular file".to_owned()),
            None,
        ),
        Raw::TooLarge => (
            ProfileSettings::Unusable("is too large to read here".to_owned()),
            None,
        ),
        Raw::Failed(why) => (
            ProfileSettings::Unusable(format!("could not be read ({why})")),
            None,
        ),
    }
}

fn folder_skills(
    skills_dir: &Path,
    source: &Source,
    switch: impl Fn(&str, Option<&str>) -> Switch,
) -> Vec<Skill> {
    let Ok(entries) = fs::read_dir(skills_dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let Some(folder) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if folder.starts_with('.') {
            continue;
        }
        let dir = entry.path();
        if !fs::metadata(&dir).is_ok_and(|m| m.is_dir()) {
            continue;
        }
        let path = dir.join("SKILL.md");
        let Some((frontmatter_name, description)) = read_frontmatter(&path) else {
            continue;
        };
        let comes_from = fs::symlink_metadata(&dir)
            .is_ok_and(|m| m.file_type().is_symlink())
            .then(|| fs::canonicalize(&dir).ok())
            .flatten();
        let name = frontmatter_name.clone().unwrap_or_else(|| folder.clone());
        out.push(Skill {
            switch: switch(&folder, frontmatter_name.as_deref()),
            name,
            folder,
            description,
            source: source.clone(),
            path,
            comes_from,
        });
    }
    out.sort_by(|a, b| a.folder.cmp(&b.folder));
    out
}

fn plugin_skills(profile_dir: &Path, settings: &J) -> Vec<Skill> {
    let enabled: HashSet<&str> = match settings.get("enabledPlugins") {
        Some(J::Object(entries)) => entries
            .iter()
            .filter(|(_, v)| matches!(v, J::Scalar(Value::Bool(true))))
            .map(|(k, _)| k.as_str())
            .collect(),
        _ => return Vec::new(),
    };
    let Raw::Bytes(bytes) = read_capped(
        &profile_dir.join("plugins/installed_plugins.json"),
        PLUGINS_MAX,
    ) else {
        return Vec::new();
    };
    let Ok(Value::Object(root)) = serde_json::from_slice::<Value>(&bytes) else {
        return Vec::new();
    };
    let Some(Value::Object(plugins)) = root.get("plugins") else {
        return Vec::new();
    };
    let mut keys: Vec<&String> = plugins.keys().collect();
    keys.sort();
    let mut out = Vec::new();
    for key in keys {
        if !enabled.contains(key.as_str()) {
            continue;
        }
        let install = plugins[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|e| e.get("installPath")?.as_str())
            .map(PathBuf::from)
            .find(|p| p.is_absolute() && p.join("skills").is_dir());
        let Some(install) = install else { continue };
        let source = Source::Plugin {
            plugin: key.clone(),
        };
        let command = format!("claude plugin disable {key}");
        out.extend(folder_skills(&install.join("skills"), &source, |_, _| {
            Switch::Plugin {
                command: command.clone(),
            }
        }));
    }
    out
}

fn read_frontmatter(path: &Path) -> Option<(Option<String>, Option<String>)> {
    let Raw::Bytes(bytes) = read_head(path, SKILL_HEAD_MAX) else {
        return None;
    };
    Some(frontmatter_fields(&String::from_utf8_lossy(&bytes)))
}

pub(crate) fn frontmatter_fields(text: &str) -> (Option<String>, Option<String>) {
    frontmatter_cut(text, Some(DESCRIPTION_MAX))
}

pub(crate) fn frontmatter_cut(text: &str, cut: Option<usize>) -> (Option<String>, Option<String>) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text.lines();
    if lines.next().map(str::trim_end) != Some("---") {
        return (None, None);
    }
    let mut block = Vec::new();
    let mut closed = false;
    for line in lines {
        let line = line.trim_end();
        if line == "---" || line == "..." {
            closed = true;
            break;
        }
        block.push(line);
    }
    if !closed {
        return (None, None);
    }
    let mut name = None;
    let mut description = None;
    let mut i = 0;
    while i < block.len() {
        let line = block[i];
        i += 1;
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if key.starts_with([' ', '\t']) || !matches!(key, "name" | "description") {
            continue;
        }
        let value = value.trim();
        let text = if value.starts_with(['>', '|']) {
            let mut parts = Vec::new();
            while i < block.len() && (block[i].is_empty() || block[i].starts_with([' ', '\t'])) {
                let part = block[i].trim();
                if !part.is_empty() {
                    parts.push(part);
                }
                i += 1;
            }
            parts.join(" ")
        } else {
            scalar(value)
        };
        let text = text.trim().to_owned();
        let slot = if key == "name" {
            &mut name
        } else {
            &mut description
        };
        if slot.is_none() && !text.is_empty() {
            *slot = Some(match cut {
                Some(max) if key == "description" => text.chars().take(max).collect(),
                _ => text,
            });
        }
    }
    (name, description)
}

fn scalar(value: &str) -> String {
    if let Some(inner) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
        return inner.replace("\\\"", "\"").replace("\\\\", "\\");
    }
    if let Some(inner) = value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
        return inner.replace("''", "'");
    }
    match value.find(" #") {
        Some(at) => value[..at].trim_end().to_owned(),
        None => value.to_owned(),
    }
}

pub(crate) enum Raw {
    Absent,
    NotRegular,
    TooLarge,
    Failed(String),
    Bytes(Vec<u8>),
}

pub(crate) fn open_plain(path: &Path) -> std::io::Result<File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    options.open(path)
}

pub(crate) fn read_capped(path: &Path, max: u64) -> Raw {
    match read_head(path, max) {
        Raw::Bytes(bytes) if bytes.len() as u64 > max => Raw::TooLarge,
        other => other,
    }
}

fn read_head(path: &Path, max: u64) -> Raw {
    let mut file = match open_plain(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Raw::Absent,
        #[cfg(unix)]
        Err(e) if e.raw_os_error() == Some(libc::ELOOP) => return Raw::NotRegular,
        Err(e) => return Raw::Failed(e.to_string()),
    };
    let Ok(meta) = file.metadata() else {
        return Raw::Failed("no metadata".to_owned());
    };
    if !meta.is_file() {
        return Raw::NotRegular;
    }
    let mut bytes = Vec::new();
    match (&mut file).take(max + 1).read_to_end(&mut bytes) {
        Ok(_) => Raw::Bytes(bytes),
        Err(e) => Raw::Failed(e.to_string()),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Strict {
    NotUtf8,
    NotObject,
    Duplicate(String),
    Comment,
    TrailingComma,
    Invalid(String),
}

impl std::fmt::Display for Strict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Strict::NotUtf8 => f.write_str("is not UTF-8 text"),
            Strict::NotObject => f.write_str("is not a JSON object"),
            Strict::Duplicate(key) => write!(
                f,
                "has a duplicate key \"{}\"",
                crate::packs::escape(&shorten(key))
            ),
            Strict::Comment => f.write_str("has a comment, which strict JSON doesn't allow"),
            Strict::TrailingComma => {
                f.write_str("has a trailing comma, which strict JSON doesn't allow")
            }
            Strict::Invalid(why) => write!(f, "is not valid JSON ({})", crate::packs::escape(why)),
        }
    }
}

pub(crate) fn parse_settings(bytes: &[u8]) -> Result<J, Strict> {
    let text = std::str::from_utf8(bytes).map_err(|_| Strict::NotUtf8)?;
    if text.trim().is_empty() {
        return Ok(J::Object(Vec::new()));
    }
    let tree: J = serde_json::from_str(text).map_err(|e| {
        if has_comment(text) {
            Strict::Comment
        } else if e.to_string().starts_with("trailing comma") {
            Strict::TrailingComma
        } else {
            Strict::Invalid(e.to_string())
        }
    })?;
    if !matches!(tree, J::Object(_)) {
        return Err(Strict::NotObject);
    }
    let Dups(dup) = serde_json::from_str(text)
        .map_err(|e: serde_json::Error| Strict::Invalid(e.to_string()))?;
    match dup {
        Some(key) => Err(Strict::Duplicate(key)),
        None => Ok(tree),
    }
}

fn has_comment(text: &str) -> bool {
    let b = text.as_bytes();
    let mut i = 0;
    let mut in_string = false;
    while i < b.len() {
        match b[i] {
            b'\\' if in_string => i += 1,
            b'"' => in_string = !in_string,
            b'/' if !in_string && matches!(b.get(i + 1), Some(b'/' | b'*')) => return true,
            _ => {}
        }
        i += 1;
    }
    false
}

struct Dups(Option<String>);

impl<'de> Deserialize<'de> for Dups {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Dups, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Dups;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("JSON")
            }
            fn visit_bool<E>(self, _: bool) -> Result<Dups, E> {
                Ok(Dups(None))
            }
            fn visit_i64<E>(self, _: i64) -> Result<Dups, E> {
                Ok(Dups(None))
            }
            fn visit_u64<E>(self, _: u64) -> Result<Dups, E> {
                Ok(Dups(None))
            }
            fn visit_f64<E>(self, _: f64) -> Result<Dups, E> {
                Ok(Dups(None))
            }
            fn visit_str<E>(self, _: &str) -> Result<Dups, E> {
                Ok(Dups(None))
            }
            fn visit_unit<E>(self) -> Result<Dups, E> {
                Ok(Dups(None))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Dups, A::Error> {
                let mut first = None;
                while let Some(Dups(found)) = seq.next_element()? {
                    first = first.or(found);
                }
                Ok(Dups(first))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Dups, A::Error> {
                let mut seen = HashSet::new();
                let mut first = None;
                while let Some(key) = map.next_key::<String>()? {
                    let Dups(inner) = map.next_value()?;
                    if !seen.insert(key.clone()) {
                        first = first.or(Some(key));
                    }
                    first = first.or(inner);
                }
                Ok(Dups(first))
            }
        }
        d.deserialize_any(V)
    }
}

pub fn leftovers(dirs: &AgentDirs) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for dir in claude_accounts(dirs) {
        let landing = crate::hooks::write_target(&claude_settings_path(&dir));
        if let Some(folder) = landing.parent() {
            out.extend(leftovers_beside(folder));
        }
    }
    out.sort();
    out.dedup();
    out
}

pub(crate) fn leftovers_beside(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| e.file_name().to_str().is_some_and(is_leftover))
        .map(|e| e.path())
        .collect()
}

fn is_leftover(name: &str) -> bool {
    let Some(random) = name
        .strip_prefix(".settings.json.")
        .and_then(|r| r.strip_suffix(".tmp"))
    else {
        return false;
    };
    random.len() == 16
        && random
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}
