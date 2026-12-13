use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use serde_json::Value;
use wait_timeout::ChildExt as _;

use super::files::{
    codex_hash_of_text, codex_pin, hash_bytes, MARKETPLACE_NAME, PLUGIN_NAME, PLUGIN_ROOT,
};
use super::map::NodeMap;
use super::{ManagedAgent, Paths, DROP_IN_NAME};

pub const PLUTIL: &str = "/usr/bin/plutil";

pub const PLUTIL_TIMEOUT: Duration = Duration::from_secs(2);

const PLIST_LIMIT: u64 = 1 << 20;

pub trait PlistReader {
    fn read(&self, path: &Path) -> Option<Value>;
}

pub struct PlutilReader;

impl PlistReader for PlutilReader {
    fn read(&self, path: &Path) -> Option<Value> {
        if !path.is_file() {
            return None;
        }
        let mut child = Command::new(PLUTIL)
            .args(["-convert", "json", "-o", "-"])
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let stdout = child.stdout.take()?;
        let reader = std::thread::spawn(move || {
            let mut out = Vec::new();
            let _ = stdout.take(PLIST_LIMIT).read_to_end(&mut out);
            out
        });
        match child.wait_timeout(PLUTIL_TIMEOUT) {
            Ok(Some(status)) if status.success() => {}
            Ok(Some(_)) => return None,
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
        serde_json::from_slice(&reader.join().ok()?).ok()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyWhy {
    None,
    HooksDisabled,
    HiddenByMdm,
    PluginBlocked,
}

impl PolicyWhy {
    pub fn as_str(self) -> &'static str {
        match self {
            PolicyWhy::None => "none",
            PolicyWhy::HooksDisabled => "hooks_disabled",
            PolicyWhy::HiddenByMdm => "hidden_by_mdm",
            PolicyWhy::PluginBlocked => "plugin_blocked",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyUser {
    pub name: String,
    pub home: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentPolicy {
    pub agent: ManagedAgent,
    pub user: Option<String>,
    pub installed: bool,
    pub allowed: bool,
    pub why: PolicyWhy,
    pub unpinned: bool,
    pub user_off: bool,
}

fn file_hash(path: &Path) -> Option<String> {
    fs::read(path).ok().map(|b| hash_bytes(&b))
}

fn matches_record(map: &NodeMap, path: &Path) -> bool {
    map.recorded(path)
        .is_some_and(|recorded| file_hash(path).as_deref() == Some(recorded))
}

fn claude_installed(paths: &Paths, map: &NodeMap) -> bool {
    [
        &paths.marketplace,
        &paths.plugin_json,
        &paths.plugin_hooks,
        &paths.drop_in,
    ]
    .iter()
    .all(|p| matches_record(map, p))
}

fn codex_installed(paths: &Paths, map: &NodeMap) -> bool {
    let Some(recorded) = map.recorded(&paths.codex_hooks) else {
        return false;
    };
    fs::read_to_string(&paths.codex_hooks)
        .ok()
        .and_then(|text| codex_hash_of_text(&text))
        .as_deref()
        == Some(recorded)
}

fn json_object(path: &Path) -> Option<Value> {
    let value: Value = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
    value.is_object().then_some(value)
}

fn claude_managed_files(paths: &Paths) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    if let Some(value) = json_object(&paths.claude_managed_settings) {
        out.push(("managed-settings.json".to_owned(), value));
    }
    let mut drop_ins: Vec<(String, Value)> = fs::read_dir(&paths.drop_in_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || !name.ends_with(".json") {
                return None;
            }
            Some((name, json_object(&entry.path())?))
        })
        .collect();
    drop_ins.sort_by(|a, b| a.0.cmp(&b.0));
    out.extend(drop_ins);
    out
}

fn has_keys(value: &Value) -> bool {
    value.as_object().is_some_and(|o| !o.is_empty())
}

fn source_of(entry: &Value) -> &Value {
    match entry.get("source") {
        Some(inner @ Value::Object(_)) => inner,
        _ => entry,
    }
}

fn names_root(entry: &Value) -> bool {
    let source = source_of(entry);
    source.get("source").and_then(Value::as_str) == Some("directory")
        && source.get("path").and_then(Value::as_str) == Some(PLUGIN_ROOT)
}

fn last_key<'a>(objects: &'a [&'a Value], key: &str) -> Option<&'a Value> {
    objects.iter().rev().find_map(|o| o.get(key))
}

fn our_marketplace() -> Value {
    serde_json::json!({"source": {"source": "directory", "path": PLUGIN_ROOT}})
}

fn plugin_blocked(files: &[(String, Value)], plist: &[&Value]) -> bool {
    let mut all: Vec<&Value> = files.iter().map(|(_, v)| v).collect();
    all.extend(plist.iter().copied());
    if let Some(Value::Array(allowed)) = last_key(&all, "strictKnownMarketplaces") {
        if !allowed.iter().any(names_root) {
            return true;
        }
    }
    if let Some(Value::Array(blocked)) = last_key(&all, "blockedMarketplaces") {
        if blocked.iter().any(names_root) {
            return true;
        }
    }
    let plugin_key = format!("{PLUGIN_NAME}@{MARKETPLACE_NAME}");
    files
        .iter()
        .filter(|(name, _)| name.as_str() > DROP_IN_NAME)
        .any(|(_, v)| {
            v.get("enabledPlugins")
                .and_then(|p| p.get(&plugin_key))
                .is_some_and(|on| on == &Value::Bool(false))
                || v.get("extraKnownMarketplaces")
                    .and_then(|m| m.get(MARKETPLACE_NAME))
                    .is_some_and(|m| m != &our_marketplace())
        })
}

fn claude_why(paths: &Paths, user: Option<&PolicyUser>, plist: &dyn PlistReader) -> PolicyWhy {
    let files = claude_managed_files(paths);
    let mut plists: Vec<Value> = Vec::new();
    plists.extend(plist.read(&paths.claude_plist()));
    if let Some(user) = user {
        plists.extend(plist.read(&paths.user_plist(&user.name, "com.anthropic.claudecode.plist")));
    }
    let plists: Vec<Value> = plists.into_iter().filter(has_keys).collect();
    let mut all: Vec<&Value> = files.iter().map(|(_, v)| v).collect();
    all.extend(plists.iter());
    if last_key(&all, "disableAllHooks") == Some(&Value::Bool(true)) {
        return PolicyWhy::HooksDisabled;
    }
    let merges = plists
        .iter()
        .all(|p| p.get("managedSourcesBehavior").and_then(Value::as_str) == Some("merge"));
    if !plists.is_empty() && !merges {
        return PolicyWhy::HiddenByMdm;
    }
    let plist_refs: Vec<&Value> = plists.iter().collect();
    if plugin_blocked(&files, &plist_refs) {
        return PolicyWhy::PluginBlocked;
    }
    PolicyWhy::None
}

fn hooks_flag(text: &str) -> Option<bool> {
    let table: toml::Table = toml::from_str(text).ok()?;
    table.get("features")?.get("hooks")?.as_bool()
}

fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut bits = 0u32;
    let mut count = 0;
    for byte in text
        .bytes()
        .filter(|b| !b.is_ascii_whitespace() && *b != b'=')
    {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    Some(out)
}

fn codex_mdm_off(paths: &Paths, user: Option<&PolicyUser>, plist: &dyn PlistReader) -> bool {
    let mut sources = vec![paths.codex_plist()];
    if let Some(user) = user {
        sources.push(paths.user_plist(&user.name, "com.openai.codex.plist"));
    }
    sources.iter().any(|path| {
        plist.read(path).and_then(|v| {
            let encoded = v.get("requirements_toml_base64")?.as_str()?.to_owned();
            let text = String::from_utf8(base64_decode(&encoded)?).ok()?;
            hooks_flag(&text)
        }) == Some(false)
    })
}

fn codex_pin_state(paths: &Paths, map: Option<&NodeMap>) -> (bool, bool) {
    let Ok(bytes) = fs::read(&paths.codex_pin) else {
        return (false, false);
    };
    let ours = bytes == codex_pin().as_bytes()
        || map.is_some_and(|m| m.recorded(&paths.codex_pin) == Some(hash_bytes(&bytes).as_str()));
    (
        !ours,
        hooks_flag(&String::from_utf8_lossy(&bytes)) == Some(false),
    )
}

fn user_config_off(user: &PolicyUser) -> bool {
    fs::read_to_string(user.home.join(".codex/config.toml"))
        .ok()
        .and_then(|text| hooks_flag(&text))
        == Some(false)
}

pub fn policy(paths: &Paths, users: &[PolicyUser], plist: &dyn PlistReader) -> Vec<AgentPolicy> {
    let map = NodeMap::read(&paths.node_map).ok().flatten();
    let claude_ok = map.as_ref().is_some_and(|m| claude_installed(paths, m));
    let codex_ok = map.as_ref().is_some_and(|m| codex_installed(paths, m));
    let (unpinned, requirements_off) = codex_pin_state(paths, map.as_ref());
    let rows: Vec<Option<&PolicyUser>> = if users.is_empty() {
        vec![None]
    } else {
        users.iter().map(Some).collect()
    };
    let mut out = Vec::new();
    for user in rows {
        let why = claude_why(paths, user, plist);
        out.push(AgentPolicy {
            agent: ManagedAgent::ClaudeCode,
            user: user.map(|u| u.name.clone()),
            installed: claude_ok,
            allowed: matches!(why, PolicyWhy::None | PolicyWhy::PluginBlocked),
            why,
            unpinned: false,
            user_off: false,
        });
        let off = requirements_off || codex_mdm_off(paths, user, plist);
        out.push(AgentPolicy {
            agent: ManagedAgent::Codex,
            user: user.map(|u| u.name.clone()),
            installed: codex_ok,
            allowed: !off,
            why: if off {
                PolicyWhy::HooksDisabled
            } else {
                PolicyWhy::None
            },
            unpinned,
            user_off: unpinned && user.is_some_and(user_config_off),
        });
    }
    out
}

#[cfg(test)]
pub(super) fn base64_for_tests(text: &str) -> Vec<u8> {
    base64_decode(text).unwrap_or_default()
}
