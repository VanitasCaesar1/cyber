use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde_json::Value;
use time::{Date, Month, OffsetDateTime, PrimitiveDateTime, Time, UtcOffset};

use super::{
    each_json_line, has_extension_jsonl, push_turn, transcript_roots, Adapter, Parsed, RawTurn,
    Role, Tool,
};
use crate::config::Config;
use crate::error::{Error, Result};

pub const DEFAULT_ROOT: &str = "~/.cursor/projects";

const TRANSCRIPTS: &str = "agent-transcripts";

#[derive(Debug, Clone, Copy, Default)]
pub struct Cursor;

impl Adapter for Cursor {
    fn tool(&self) -> Tool {
        Tool::Cursor
    }

    fn roots(&self, cfg: &Config) -> Vec<PathBuf> {
        transcript_roots(cfg)
    }

    fn file_matches(&self, path: &Path) -> bool {
        is_transcript(path)
    }

    fn parse(&self, _root: &Path, path: &Path) -> Result<Parsed> {
        let id = session_id(path).ok_or_else(|| {
            Error::io_at(
                path,
                std::io::Error::new(std::io::ErrorKind::InvalidData, "not a Cursor transcript"),
            )
        })?;
        let mut messages: Vec<(Role, Vec<Block>, Option<OffsetDateTime>)> = Vec::new();
        each_json_line(path, |line| {
            let Some(role) = line.get("role").and_then(Value::as_str) else {
                return;
            };
            let role = match role {
                "user" => Role::User,
                "assistant" => Role::Assistant,
                _ => return,
            };
            let content = line.get("message").and_then(|m| m.get("content"));
            let (blocks, at) = blocks(role, content);
            messages.push((role, blocks, at));
        })?;
        let first = messages.iter().find_map(|(_, _, at)| *at);
        let fallback = first.unwrap_or_else(|| modified(path));
        let mut now = fallback;
        let mut turns: Vec<RawTurn> = Vec::new();
        for (role, blocks, at) in messages {
            if let Some(at) = at {
                now = at;
            }
            for block in blocks {
                match block {
                    Block::Text(text) => push_turn(&mut turns, role, now, None, text),
                    Block::Call(name, text) => {
                        push_turn(&mut turns, Role::Tool, now, Some(name), text)
                    }
                }
            }
        }
        Ok(Parsed {
            id,
            tool: Tool::Cursor,
            started: fallback,
            turns,
        })
    }

    fn cwd(&self, _id: &str, path: &Path) -> Option<PathBuf> {
        cwd_of(path)
    }
}

enum Block {
    Text(String),
    Call(String, String),
}

fn blocks(role: Role, content: Option<&Value>) -> (Vec<Block>, Option<OffsetDateTime>) {
    let mut out = Vec::new();
    let mut at = None;
    let mut text_block = |text: &str, out: &mut Vec<Block>| {
        let text = if role == Role::User {
            if at.is_none() {
                at = prompt_time(text);
            }
            person_text(text)
        } else {
            text.trim().to_owned()
        };
        if !text.is_empty() {
            out.push(Block::Text(text));
        }
    };
    match content {
        Some(Value::String(text)) => text_block(text, &mut out),
        Some(Value::Array(items)) => {
            for item in items {
                match item.get("type").and_then(Value::as_str) {
                    Some("text") => {
                        if let Some(text) = item.get("text").and_then(Value::as_str) {
                            text_block(text, &mut out);
                        }
                    }
                    Some("tool_use") => {
                        let name = item
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or("tool")
                            .to_owned();
                        let input = item.get("input").map(Value::to_string).unwrap_or_default();
                        let text = format!("{name} {input}");
                        out.push(Block::Call(name, text.trim_end().to_owned()));
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
    (out, at)
}

pub fn person_text(text: &str) -> String {
    if let Some(query) = between(text, "<user_query>", "</user_query>") {
        return query.trim().to_owned();
    }
    let mut rest = text.to_owned();
    while let Some(start) = rest.find("<timestamp>") {
        let Some(len) = rest[start..].find("</timestamp>") else {
            break;
        };
        rest.replace_range(start..start + len + "</timestamp>".len(), "");
    }
    rest.trim().to_owned()
}

fn between<'a>(text: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let start = text.find(open)? + open.len();
    let end = text[start..].find(close)? + start;
    Some(&text[start..end])
}

pub fn prompt_time(text: &str) -> Option<OffsetDateTime> {
    let inner = between(text, "<timestamp>", "</timestamp>")?.trim();
    let (when, zone) = match inner.find('(') {
        Some(i) => (
            inner[..i].trim(),
            Some(inner[i + 1..].trim_end_matches(')').trim()),
        ),
        None => (inner, None),
    };
    let parts: Vec<&str> = when.split(',').map(str::trim).collect();
    let [_, month_day, year, clock] = parts.as_slice() else {
        return None;
    };
    let (month, day) = month_day.split_once(' ')?;
    let month = month_of(month)?;
    let day: u8 = day.trim().parse().ok()?;
    let year: i32 = year.parse().ok()?;
    let (hm, half) = clock.split_once(' ')?;
    let (h, m) = hm.split_once(':')?;
    let mut hour: u8 = h.parse().ok()?;
    let minute: u8 = m.parse().ok()?;
    match half.to_ascii_uppercase().as_str() {
        "AM" if hour == 12 => hour = 0,
        "AM" => {}
        "PM" if hour < 12 => hour += 12,
        "PM" => {}
        _ => return None,
    }
    let offset = match zone {
        None => UtcOffset::UTC,
        Some(z) => offset_of(z)?,
    };
    let date = Date::from_calendar_date(year, month, day).ok()?;
    let time = Time::from_hms(hour, minute, 0).ok()?;
    Some(
        PrimitiveDateTime::new(date, time)
            .assume_offset(offset)
            .to_offset(UtcOffset::UTC),
    )
}

fn month_of(name: &str) -> Option<Month> {
    let lower = name.get(..3)?.to_ascii_lowercase();
    Some(match lower.as_str() {
        "jan" => Month::January,
        "feb" => Month::February,
        "mar" => Month::March,
        "apr" => Month::April,
        "may" => Month::May,
        "jun" => Month::June,
        "jul" => Month::July,
        "aug" => Month::August,
        "sep" => Month::September,
        "oct" => Month::October,
        "nov" => Month::November,
        "dec" => Month::December,
        _ => return None,
    })
}

fn offset_of(zone: &str) -> Option<UtcOffset> {
    let rest = zone
        .strip_prefix("UTC")
        .or_else(|| zone.strip_prefix("GMT"))?;
    if rest.is_empty() {
        return Some(UtcOffset::UTC);
    }
    let sign: i8 = match rest.as_bytes()[0] {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let (h, m) = rest[1..].split_once(':').unwrap_or((&rest[1..], "0"));
    let h: i8 = h.parse().ok()?;
    let m: i8 = m.parse().ok()?;
    UtcOffset::from_hms(sign * h, sign * m, 0).ok()
}

fn modified(path: &Path) -> OffsetDateTime {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .map(OffsetDateTime::from)
        .unwrap_or(OffsetDateTime::UNIX_EPOCH)
}

fn name(path: &Path) -> Option<&str> {
    path.file_name()?.to_str()
}

pub fn is_transcript(path: &Path) -> bool {
    session_id(path).is_some()
}

pub fn is_under_transcripts(path: &Path) -> bool {
    path.components().any(|c| c.as_os_str() == TRANSCRIPTS)
}

pub fn session_id(path: &Path) -> Option<String> {
    if !has_extension_jsonl(path) {
        return None;
    }
    let stem = path.file_stem()?.to_str()?;
    if stem.is_empty() || stem.contains('.') {
        return None;
    }
    let parent = path.parent()?;
    let grand = parent.parent()?;
    if name(parent) == Some(TRANSCRIPTS) {
        return Some(format!("cursor-{stem}"));
    }
    if name(parent) == Some(stem) && name(grand) == Some(TRANSCRIPTS) {
        return Some(format!("cursor-{stem}"));
    }
    if name(parent) == Some("subagents") && name(grand.parent()?) == Some(TRANSCRIPTS) {
        return Some(format!("cursor-{}-agent-{stem}", name(grand)?));
    }
    None
}

pub fn slug_of(path: &Path) -> Option<&str> {
    let mut parts = path.components().rev().peekable();
    while let Some(c) = parts.next() {
        if c.as_os_str() == TRANSCRIPTS {
            return parts.next()?.as_os_str().to_str();
        }
    }
    None
}

pub fn cwd_of(path: &Path) -> Option<PathBuf> {
    let slug = slug_of(path)?;
    static CACHE: OnceLock<Mutex<HashMap<String, Option<PathBuf>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(map) = cache.lock() {
        if let Some(found) = map.get(slug) {
            return found.clone();
        }
    }
    let found = resolve_slug(Path::new("/"), slug);
    if let Ok(mut map) = cache.lock() {
        map.insert(slug.to_owned(), found.clone());
    }
    found
}

pub fn slug(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_owned()
}

pub fn resolve_slug(base: &Path, name: &str) -> Option<PathBuf> {
    let want = slug(name);
    if want.is_empty() {
        return None;
    }
    walk(base, &want, 0)
}

fn walk(dir: &Path, rest: &str, depth: usize) -> Option<PathBuf> {
    if depth > 40 {
        return None;
    }
    let entries = std::fs::read_dir(dir).ok()?;
    let mut fits: Vec<(PathBuf, String)> = Vec::new();
    for entry in entries.flatten() {
        let Some(child) = entry.file_name().to_str().map(slug) else {
            continue;
        };
        if child.is_empty() {
            continue;
        }
        let matches = rest == child
            || (rest.starts_with(&child) && rest.as_bytes().get(child.len()) == Some(&b'-'));
        if matches && entry.path().is_dir() {
            fits.push((entry.path(), child));
        }
    }
    fits.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(&b.0)));
    for (path, child) in fits {
        if rest == child {
            return Some(path);
        }
        if let Some(found) = walk(&path, &rest[child.len() + 1..], depth + 1) {
            return Some(found);
        }
    }
    None
}

#[cfg(test)]
mod tests;
