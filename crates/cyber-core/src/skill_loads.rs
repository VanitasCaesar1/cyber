use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::Value;
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};
use walkdir::WalkDir;

use crate::adapters::{self, claude_code::ClaudeCode, codex::Codex, Adapter};
use crate::config::Config;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Load {
    pub skill: String,
    pub loadout: Option<String>,
    pub agent_loads: u32,
    pub person_loads: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Loads {
    pub loads: Vec<Load>,
    pub sessions_with_loadout: u32,
    pub sessions_without: u32,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Found {
    pub agent: Vec<String>,
    pub person: Vec<String>,
    pub in_window: bool,
    pub ids: Vec<String>,
}

pub fn read(cfg: &Config, days: u32, known_codex: &HashSet<String>) -> Loads {
    let since = OffsetDateTime::now_utc() - Duration::days(i64::from(days));
    let loadouts: HashMap<String, String> = crate::loadouts::loadouts_since(&cfg.home, since)
        .into_iter()
        .map(|(session, launched)| (session, launched.loadout))
        .collect();
    read_in_with(
        &adapters::transcript_roots(cfg),
        since,
        known_codex,
        &loadouts,
    )
}

pub fn read_in(roots: &[PathBuf], since: OffsetDateTime, known_codex: &HashSet<String>) -> Loads {
    read_in_with(roots, since, known_codex, &HashMap::new())
}

pub fn read_in_with(
    roots: &[PathBuf],
    since: OffsetDateTime,
    known_codex: &HashSet<String>,
    loadouts: &HashMap<String, String>,
) -> Loads {
    let mut counts: BTreeMap<(String, Option<String>), (u32, u32)> = BTreeMap::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut sessions = 0u32;
    let mut with_loadout = 0u32;
    for root in roots {
        let entries = WalkDir::new(root)
            .sort_by_file_name()
            .into_iter()
            .filter_entry(adapters::descend);
        for entry in entries.flatten() {
            let path = entry.path();
            if !entry.file_type().is_file() || !seen.insert(path.to_path_buf()) {
                continue;
            }
            if !modified_since(&entry, since) {
                continue;
            }
            let mut found = if Codex.file_matches(path) {
                codex_file(path, since, known_codex)
            } else if ClaudeCode.file_matches(path) {
                claude_file(path, since)
            } else {
                continue;
            };
            if !found.in_window {
                continue;
            }
            sessions += 1;
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                found.ids.push(stem.to_owned());
            }
            let loadout = found.ids.iter().find_map(|id| loadouts.get(id)).cloned();
            with_loadout += u32::from(loadout.is_some());
            for skill in found.agent {
                counts.entry((skill, loadout.clone())).or_default().0 += 1;
            }
            for skill in found.person {
                counts.entry((skill, loadout.clone())).or_default().1 += 1;
            }
        }
    }
    Loads {
        loads: counts
            .into_iter()
            .map(|((skill, loadout), (agent_loads, person_loads))| Load {
                skill,
                loadout,
                agent_loads,
                person_loads,
            })
            .collect(),
        sessions_with_loadout: with_loadout,
        sessions_without: sessions - with_loadout,
    }
}

fn modified_since(entry: &walkdir::DirEntry, since: OffsetDateTime) -> bool {
    let Some(modified) = entry.metadata().ok().and_then(|m| m.modified().ok()) else {
        return true;
    };
    let cutoff: SystemTime = since.into();
    modified >= cutoff
}

fn each_record(path: &Path, since: OffsetDateTime, mut visit: impl FnMut(&Value)) -> bool {
    let Ok(file) = File::open(path) else {
        return false;
    };
    let mut reader = BufReader::with_capacity(1 << 18, file);
    let mut line = String::new();
    let mut in_window = false;
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let Ok(record) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        let stamp = record
            .get("timestamp")
            .and_then(Value::as_str)
            .and_then(|t| OffsetDateTime::parse(t, &Rfc3339).ok());
        if stamp.is_some_and(|t| t < since) {
            continue;
        }
        in_window = true;
        visit(&record);
    }
    in_window
}

fn claude_file(path: &Path, since: OffsetDateTime) -> Found {
    let mut found = Found::default();
    let mut pending: Option<String> = None;
    found.in_window = each_record(path, since, |record| {
        if let Some(id) = record.get("sessionId").and_then(Value::as_str) {
            if !found.ids.iter().any(|known| known == id) {
                found.ids.push(id.to_owned());
            }
        }
        match record.get("type").and_then(Value::as_str) {
            Some("assistant") => {
                for block in blocks(record) {
                    if block.get("type").and_then(Value::as_str) == Some("tool_use")
                        && block.get("name").and_then(Value::as_str) == Some("Skill")
                    {
                        if let Some(skill) = block
                            .pointer("/input/skill")
                            .and_then(Value::as_str)
                            .map(|s| s.trim().trim_start_matches('/'))
                            .filter(|s| !s.is_empty())
                        {
                            found.agent.push(plain(skill));
                        }
                    }
                }
            }
            Some("user") => {
                for text in user_texts(record) {
                    if let Some(name) = command_name(&text) {
                        pending = Some(name);
                    } else if text.trim_start().starts_with(BASE_DIRECTORY) {
                        if let Some(name) = pending.take() {
                            found.person.push(plain(&name));
                        }
                    } else {
                        pending = None;
                    }
                }
            }
            _ => {}
        }
    });
    found
}

fn plain(skill: &str) -> String {
    crate::loadouts::installed_skill(skill)
        .map_or(skill, |(_, name)| name)
        .to_owned()
}

const BASE_DIRECTORY: &str = "Base directory for this skill:";

fn blocks(record: &Value) -> Vec<&Value> {
    match record.pointer("/message/content") {
        Some(Value::Array(blocks)) => blocks.iter().collect(),
        _ => Vec::new(),
    }
}

fn user_texts(record: &Value) -> Vec<String> {
    match record.pointer("/message/content") {
        Some(Value::String(text)) => vec![text.clone()],
        Some(Value::Array(blocks)) => blocks
            .iter()
            .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    }
}

fn command_name(text: &str) -> Option<String> {
    let head = text.trim_start();
    if !(head.starts_with("<command-message>") || head.starts_with("<command-name>")) {
        return None;
    }
    let start = head.find("<command-name>")? + "<command-name>".len();
    let end = start + head[start..].find("</command-name>")?;
    let name = head[start..end].trim().trim_start_matches('/');
    (!name.is_empty()).then(|| name.to_owned())
}

fn codex_file(path: &Path, since: OffsetDateTime, known: &HashSet<String>) -> Found {
    let mut found = Found::default();
    found.in_window = each_record(path, since, |record| {
        if record.get("type").and_then(Value::as_str) == Some("session_meta") {
            if let Some(id) = record.pointer("/payload/id").and_then(Value::as_str) {
                found.ids.push(format!("codex-{id}"));
            }
            return;
        }
        if record.get("type").and_then(Value::as_str) != Some("response_item") {
            return;
        }
        let Some(item) = record.get("payload") else {
            return;
        };
        match item.get("type").and_then(Value::as_str) {
            Some("message") if item.get("role").and_then(Value::as_str) == Some("user") => {
                let parts = item
                    .get("content")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten();
                for text in parts.filter_map(|p| p.get("text").and_then(Value::as_str)) {
                    let head = text.trim_start();
                    if head.starts_with('<') || head.starts_with("# AGENTS.md") {
                        continue;
                    }
                    found.person.extend(dollar_names(text, known));
                }
            }
            Some("function_call" | "custom_tool_call" | "local_shell_call") => {
                let mut names = Vec::new();
                for key in ["arguments", "input", "action"] {
                    let Some(value) = item.get(key) else { continue };
                    let text = match value {
                        Value::String(text) => text.clone(),
                        other => other.to_string(),
                    };
                    for name in skill_file_names(&text) {
                        if !names.contains(&name) {
                            names.push(name);
                        }
                    }
                }
                found.agent.extend(names);
            }
            _ => {}
        }
    });
    found
}

fn dollar_names(text: &str, known: &HashSet<String>) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut out: Vec<String> = Vec::new();
    for (at, _) in text.match_indices('$') {
        if at > 0 {
            let before = bytes[at - 1];
            if !(before.is_ascii_whitespace()
                || matches!(before, b'(' | b',' | b';' | b'"' | b'\'' | b'`'))
            {
                continue;
            }
        }
        let rest = &text[at + 1..];
        let len = rest
            .bytes()
            .take_while(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
            .count();
        if len == 0 || !rest.as_bytes()[0].is_ascii_lowercase() {
            continue;
        }
        if rest
            .as_bytes()
            .get(len)
            .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
        {
            continue;
        }
        let name = &rest[..len];
        if known.contains(name) && !out.iter().any(|n| n == name) {
            out.push(name.to_owned());
        }
    }
    out
}

fn skill_file_names(text: &str) -> Vec<String> {
    const FILE: &str = "/SKILL.md";
    let mut out = Vec::new();
    for (end, _) in text.match_indices(FILE) {
        let before = &text[..end];
        let start = before
            .rfind(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':')))
            .map_or(0, |at| at + 1);
        let name = &before[start..];
        if !name.is_empty() {
            out.push(name.to_owned());
        }
    }
    out
}

#[cfg(test)]
mod tests;
