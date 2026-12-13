use std::collections::BTreeSet;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use serde_json::Value;

use super::Resolved;
use crate::hooks::RowAgent;

const SCAN_MAX: u64 = 16 * 1024 * 1024;
const CODEX_HEADING: &str = "### Available skills";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Pass,
    Mismatch,
    Unreadable,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Pass => "pass",
            Outcome::Mismatch => "mismatch",
            Outcome::Unreadable => "unreadable",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub listed: Vec<String>,
    pub unexpected: Vec<String>,
    pub absent: Vec<String>,
    pub result: Outcome,
}

pub fn listing(agent: RowAgent, transcript: &Path) -> Result<Vec<String>, String> {
    let file = File::open(transcript).map_err(|e| format!("the transcript can't be read ({e})"))?;
    let mut reader = BufReader::with_capacity(1 << 18, file);
    let mut line = String::new();
    let mut read = 0u64;
    while read < SCAN_MAX {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(n) => read += n as u64,
            Err(e) => return Err(format!("the transcript can't be read ({e})")),
        }
        let found = match agent {
            RowAgent::ClaudeCode if line.contains("skill_listing") => claude_record(&line),
            RowAgent::Codex if line.contains("host_skills") => codex_record(&line),
            _ => None,
        };
        if let Some(names) = found {
            return Ok(names);
        }
    }
    Err(match agent {
        RowAgent::Codex => "the transcript holds no host_skills listing".to_owned(),
        _ => "the transcript holds no skill_listing record".to_owned(),
    })
}

fn claude_record(line: &str) -> Option<Vec<String>> {
    let record: Value = serde_json::from_str(line.trim()).ok()?;
    let listing = [Some(&record), record.get("attachment")]
        .into_iter()
        .flatten()
        .find(|v| v.get("type").and_then(Value::as_str) == Some("skill_listing"))?;
    let content = listing.get("content")?.as_str()?;
    Some(claude_names(content))
}

pub fn claude_names(content: &str) -> Vec<String> {
    content
        .lines()
        .filter_map(|l| l.strip_prefix("- "))
        .filter_map(|rest| {
            let name = match rest.split_once(": ") {
                Some((name, _)) => name,
                None => rest.trim_end().trim_end_matches(':'),
            };
            let name = name.trim();
            (!name.is_empty()).then(|| name.to_owned())
        })
        .collect()
}

fn codex_record(line: &str) -> Option<Vec<String>> {
    let record: Value = serde_json::from_str(line.trim()).ok()?;
    let body = find_body(&record, 0)?;
    Some(codex_names(body))
}

fn find_body(value: &Value, depth: u8) -> Option<&str> {
    if depth > 8 {
        return None;
    }
    match value {
        Value::Object(map) => {
            if let Some(body) = map
                .get("host_skills")
                .and_then(|h| h.get("body"))
                .and_then(Value::as_str)
            {
                return Some(body);
            }
            map.values().find_map(|v| find_body(v, depth + 1))
        }
        Value::Array(items) => items.iter().find_map(|v| find_body(v, depth + 1)),
        _ => None,
    }
}

pub fn codex_names(body: &str) -> Vec<String> {
    let after = match body.find(CODEX_HEADING) {
        Some(at) => &body[at + CODEX_HEADING.len()..],
        None => body,
    };
    after
        .lines()
        .filter_map(|l| l.strip_prefix("- "))
        .filter_map(|rest| {
            let name = rest.split_once(": ").map_or(rest, |(name, _)| name).trim();
            let folder = rest
                .rfind("(file: ")
                .map(|at| &rest[at + "(file: ".len()..])
                .and_then(|file| {
                    file.trim_end()
                        .trim_end_matches(')')
                        .strip_suffix("/SKILL.md")
                })
                .and_then(|dir| dir.rsplit('/').next())
                .filter(|f| !f.is_empty());
            let chosen = if name.contains(':') {
                name
            } else {
                folder.unwrap_or(name)
            };
            (!chosen.is_empty()).then(|| chosen.to_owned())
        })
        .collect()
}

pub fn compare(resolved: &Resolved, listed: Vec<String>) -> Checked {
    let in_listing: BTreeSet<&str> = listed.iter().map(String::as_str).collect();
    let mut unexpected: Vec<String> = resolved
        .hidden
        .iter()
        .filter(|n| in_listing.contains(n.as_str()))
        .cloned()
        .collect();
    let mut absent: Vec<String> = resolved
        .on
        .iter()
        .filter(|n| !in_listing.contains(n.as_str()))
        .cloned()
        .collect();
    let expected: BTreeSet<String> = resolved
        .installed
        .iter()
        .map(|skill| format!("loadout-{}:{skill}", resolved.loadout))
        .collect();
    absent.extend(
        expected
            .iter()
            .filter(|n| !in_listing.contains(n.as_str()))
            .cloned(),
    );
    let strays: BTreeSet<&String> = listed
        .iter()
        .filter(|n| super::installed_skill(n).is_some() && !expected.contains(*n))
        .collect();
    unexpected.extend(strays.into_iter().cloned());
    let result = if unexpected.is_empty() && absent.is_empty() {
        Outcome::Pass
    } else {
        Outcome::Mismatch
    };
    Checked {
        listed,
        unexpected,
        absent,
        result,
    }
}
