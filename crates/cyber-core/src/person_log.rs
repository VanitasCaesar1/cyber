use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use time::{OffsetDateTime, UtcOffset};

use crate::error::{Error, Result};
use crate::hook_log::{age, logs_dir, month_end, LOG_KEEP};
use crate::skills::SkillValue;

pub const VERSION: u64 = 1;

pub const MAX_LINE: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Via {
    Cli,
    App,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Digest {
    pub bytes: u64,
    pub sha256: String,
}

impl Digest {
    pub fn of(bytes: &[u8]) -> Digest {
        Digest {
            bytes: bytes.len() as u64,
            sha256: crate::util::hex(&crate::util::sha256(bytes)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    ChipWrite {
        name: String,
        before: Option<Digest>,
        after: Digest,
    },
    ChipUndo {
        name: String,
        before: Digest,
        after: Option<Digest>,
    },
    SkillSet {
        profile: String,
        skill: String,
        before: Option<SkillValue>,
        after: Option<SkillValue>,
    },
    SkillUndo {
        profile: String,
        skill: String,
        before: Option<SkillValue>,
        after: Option<SkillValue>,
    },
    LoadoutInstall {
        name: String,
        before: Option<String>,
        after: String,
    },
    LoadoutRemove {
        name: String,
        before: String,
    },
    LoadoutApply {
        profile: String,
        loadout: String,
        hash: String,
        skills: u64,
    },
    LoadoutUndo {
        profile: String,
        loadout: String,
        hash: String,
        skills: u64,
    },
    FleetMark {
        key: String,
        before: Option<String>,
        after: String,
    },
    HomeMerge {
        id: String,
        source: String,
        counts: MergeCounts,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeCounts {
    pub lessons: u64,
    pub duplicates: u64,
    pub kept_log_lines: u64,
    pub guard_rules: u64,
    pub chips: u64,
    pub loadouts: u64,
    pub instincts: u64,
    pub workspaces: u64,
    pub sessions: u64,
    pub skipped: u64,
}

impl Entry {
    pub fn action(&self) -> &'static str {
        match self {
            Entry::ChipWrite { .. } => "chip-write",
            Entry::ChipUndo { .. } => "chip-undo",
            Entry::SkillSet { .. } => "skill-set",
            Entry::SkillUndo { .. } => "skill-undo",
            Entry::LoadoutInstall { .. } => "loadout-install",
            Entry::LoadoutRemove { .. } => "loadout-remove",
            Entry::LoadoutApply { .. } => "loadout-apply",
            Entry::LoadoutUndo { .. } => "loadout-undo",
            Entry::FleetMark { .. } => "fleet-mark",
            Entry::HomeMerge { .. } => "home-merge",
        }
    }

    pub fn target(&self) -> String {
        match self {
            Entry::ChipWrite { name, .. }
            | Entry::ChipUndo { name, .. }
            | Entry::LoadoutInstall { name, .. }
            | Entry::LoadoutRemove { name, .. } => name.clone(),
            Entry::FleetMark { key, .. } => key.clone(),
            Entry::HomeMerge { id, .. } => id.clone(),
            Entry::SkillSet { profile, skill, .. } | Entry::SkillUndo { profile, skill, .. } => {
                format!("claude-code/{profile}/{skill}")
            }
            Entry::LoadoutApply {
                profile, loadout, ..
            }
            | Entry::LoadoutUndo {
                profile, loadout, ..
            } => format!("claude-code/{profile}/{loadout}"),
        }
    }

    fn fields(&self) -> Value {
        match self {
            Entry::ChipWrite { before, after, .. } => {
                json!({ "chip_before": before, "chip_after": after })
            }
            Entry::ChipUndo { before, after, .. } => {
                json!({ "chip_before": before, "chip_after": after })
            }
            Entry::SkillSet { before, after, .. } | Entry::SkillUndo { before, after, .. } => {
                json!({ "value_before": before, "value_after": after })
            }
            Entry::LoadoutInstall { before, after, .. } => {
                json!({ "hash_before": before, "hash_after": after })
            }
            Entry::LoadoutRemove { before, .. } => {
                json!({ "hash_before": before, "hash_after": null })
            }
            Entry::LoadoutApply { hash, skills, .. } | Entry::LoadoutUndo { hash, skills, .. } => {
                json!({ "hash": hash, "skills": skills })
            }
            Entry::FleetMark { before, after, .. } => {
                json!({ "answer_before": before, "answer_after": after })
            }
            Entry::HomeMerge { source, counts, .. } => {
                json!({ "source": source, "counts": counts })
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub at: OffsetDateTime,
    pub via: Via,
    pub entry: Entry,
}

pub fn month_path(home: &Path, at: OffsetDateTime) -> PathBuf {
    let at = at.to_offset(UtcOffset::UTC);
    logs_dir(home).join(format!(
        "person-{:04}-{:02}.jsonl",
        at.year(),
        u8::from(at.month())
    ))
}

fn encode(at: OffsetDateTime, via: Via, entry: &Entry) -> Result<Vec<u8>> {
    let at = at
        .to_offset(UtcOffset::UTC)
        .format(&time::format_description::well_known::Rfc3339)
        .map_err(|e| Error::Io(std::io::Error::other(e.to_string())))?;
    let mut line = json!({
        "v": VERSION,
        "at": at,
        "action": entry.action(),
        "target": entry.target(),
        "via": via,
    });
    if let (Some(line), Value::Object(fields)) = (line.as_object_mut(), entry.fields()) {
        line.extend(fields);
    }
    let mut bytes = serde_json::to_vec(&line)?;
    bytes.push(b'\n');
    if bytes.len() > MAX_LINE {
        return Err(Error::Io(std::io::Error::other(
            "a write-log line would be over 4 KiB",
        )));
    }
    Ok(bytes)
}

pub fn append(home: &Path, at: OffsetDateTime, via: Via, entry: &Entry) -> Result<()> {
    let bytes = encode(at, via, entry)?;
    let dir = logs_dir(home);
    crate::perms::create_private_dir(&dir)?;
    let path = month_path(home, at);
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(crate::perms::FILE_MODE);
    }
    let mut file = options.open(&path).map_err(|e| Error::io_at(&path, e))?;
    file.write_all(&bytes).map_err(|e| Error::io_at(&path, e))
}

fn parse(text: &str) -> Option<Line> {
    let value: Value = serde_json::from_str(text).ok()?;
    if value.get("v")?.as_u64()? > VERSION {
        return None;
    }
    let at = OffsetDateTime::parse(
        value.get("at")?.as_str()?,
        &time::format_description::well_known::Rfc3339,
    )
    .ok()?;
    let via: Via = serde_json::from_value(value.get("via")?.clone()).ok()?;
    let name = value.get("target")?.as_str()?.to_owned();
    let digest = |key: &str| -> Option<Option<Digest>> {
        match value.get(key)? {
            Value::Null => Some(None),
            other => Some(Some(serde_json::from_value(other.clone()).ok()?)),
        }
    };
    let skill_value = |key: &str| -> Option<Option<SkillValue>> {
        match value.get(key)? {
            Value::Null => Some(None),
            other => Some(Some(serde_json::from_value(other.clone()).ok()?)),
        }
    };
    let text = |key: &str| -> Option<Option<String>> {
        match value.get(key)? {
            Value::Null => Some(None),
            Value::String(text) => Some(Some(text.clone())),
            _ => None,
        }
    };
    let entry = match value.get("action")?.as_str()? {
        "chip-write" => Entry::ChipWrite {
            name,
            before: digest("chip_before")?,
            after: digest("chip_after")??,
        },
        "chip-undo" => Entry::ChipUndo {
            name,
            before: digest("chip_before")??,
            after: digest("chip_after")?,
        },
        action @ ("skill-set" | "skill-undo") => {
            let (profile, skill) = name.strip_prefix("claude-code/")?.split_once('/')?;
            let (profile, skill) = (profile.to_owned(), skill.to_owned());
            let (before, after) = (skill_value("value_before")?, skill_value("value_after")?);
            if action == "skill-set" {
                Entry::SkillSet {
                    profile,
                    skill,
                    before,
                    after,
                }
            } else {
                Entry::SkillUndo {
                    profile,
                    skill,
                    before,
                    after,
                }
            }
        }
        "loadout-install" => Entry::LoadoutInstall {
            name,
            before: text("hash_before")?,
            after: text("hash_after")??,
        },
        "loadout-remove" => Entry::LoadoutRemove {
            name,
            before: text("hash_before")??,
        },
        action @ ("loadout-apply" | "loadout-undo") => {
            let (profile, loadout) = name.strip_prefix("claude-code/")?.split_once('/')?;
            let (profile, loadout) = (profile.to_owned(), loadout.to_owned());
            let hash = text("hash")??;
            let skills = value.get("skills")?.as_u64()?;
            if action == "loadout-apply" {
                Entry::LoadoutApply {
                    profile,
                    loadout,
                    hash,
                    skills,
                }
            } else {
                Entry::LoadoutUndo {
                    profile,
                    loadout,
                    hash,
                    skills,
                }
            }
        }
        "fleet-mark" => Entry::FleetMark {
            key: name,
            before: text("answer_before")?,
            after: text("answer_after")??,
        },
        "home-merge" => Entry::HomeMerge {
            id: name,
            source: text("source")??,
            counts: serde_json::from_value(value.get("counts")?.clone()).ok()?,
        },
        _ => return None,
    };
    Some(Line { at, via, entry })
}

pub fn read(home: &Path) -> Vec<Line> {
    let mut out = Vec::new();
    for (_, path) in months(home) {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        out.extend(text.lines().filter_map(parse));
    }
    out
}

fn months(home: &Path) -> Vec<((i32, u8), PathBuf)> {
    let Ok(entries) = fs::read_dir(logs_dir(home)) else {
        return Vec::new();
    };
    let mut out: Vec<((i32, u8), PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name();
            Some((parse_month(name.to_str()?)?, e.path()))
        })
        .collect();
    out.sort();
    out
}

fn parse_month(name: &str) -> Option<(i32, u8)> {
    let stem = name.strip_prefix("person-")?.strip_suffix(".jsonl")?;
    let (y, m) = stem.split_once('-')?;
    if y.len() != 4 || m.len() != 2 {
        return None;
    }
    let y: i32 = y.parse().ok()?;
    let m: u8 = m.parse().ok()?;
    time::Month::try_from(m).ok()?;
    Some((y, m))
}

pub fn sweep(home: &Path, now: SystemTime) {
    for ((y, m), path) in months(home) {
        let old = month_end(y, m)
            .and_then(|end| age(now, end))
            .is_some_and(|a| a > LOG_KEEP);
        if old {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests;
