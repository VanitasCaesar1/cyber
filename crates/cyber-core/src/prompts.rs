use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::context::topic;
use crate::error::{Error, Result};
use crate::lessons::detect;
use crate::redact;
use crate::util::write_atomic_relaxed;

pub const KEEP: Duration = Duration::from_secs(86_400);
pub const MAX_ENTRIES: usize = 20;
pub const EXTENSION: &str = "prompts";
const REPEAT_WINDOW: time::Duration = time::Duration::seconds(10);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    pub text: String,
}

pub fn path(home: &Path, session: &str) -> PathBuf {
    let id = crate::adapters::dsh::id_part(session);
    topic::dir(home).join(format!("{id}.{EXTENSION}"))
}

fn fresh(at: OffsetDateTime, now: OffsetDateTime) -> bool {
    at <= now && now - at <= time::Duration::try_from(KEEP).unwrap_or(time::Duration::DAY)
}

fn parse(text: &str, now: OffsetDateTime) -> Vec<Entry> {
    text.lines()
        .filter_map(|l| serde_json::from_str::<Entry>(l).ok())
        .filter(|e| fresh(e.at, now))
        .collect()
}

pub fn load(home: &Path, session: &str, now: OffsetDateTime) -> Vec<Entry> {
    fs::read_to_string(path(home, session)).map_or_else(|_| Vec::new(), |t| parse(&t, now))
}

pub fn record(home: &Path, session: &str, raw: &str, now: OffsetDateTime) -> Result<bool> {
    let Some(typed) = detect::typed_text(raw) else {
        return Ok(false);
    };
    let redacted = redact::redact(&typed);
    let text = detect::cut_typed(redacted.as_str()).to_owned();
    let file = path(home, session);
    let mut entries = load(home, session, now);
    if entries
        .last()
        .is_some_and(|e| e.text == text && now - e.at < REPEAT_WINDOW)
    {
        return Ok(false);
    }
    entries.push(Entry { at: now, text });
    let skip = entries.len().saturating_sub(MAX_ENTRIES);
    let mut out = Vec::new();
    for e in &entries[skip..] {
        serde_json::to_writer(&mut out, e)?;
        out.push(b'\n');
    }
    let dir = topic::dir(home);
    fs::create_dir_all(&dir).map_err(|e| Error::io_at(&dir, e))?;
    write_atomic_relaxed(&file, &out)?;
    Ok(true)
}

#[cfg(test)]
mod tests;
