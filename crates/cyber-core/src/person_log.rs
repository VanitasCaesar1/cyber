//! The log of what the person changed through cyber:
//! `$CYBER_HOME/logs/person-<yyyy-mm>.jsonl`, the month in UTC
//! (`docs/designs/chips.md`, "The log of writes", which is its only
//! definition; a design that adds an action amends that section).
//!
//! It is a record of honest use, so the person can look back at what they
//! changed and when. It is not a defence against an agent that already got
//! past the person check: such an agent can edit the file too. It is a new
//! log, not the hook log, whose fields are a separate contract.
//!
//! One JSON object per line: `v`, `at`, `action`, `target`, `via`, then the
//! action's own fields. Sizes and hashes only: chip text is never logged. A
//! refusal writes no line. A reader skips a line whose `v` it doesn't know,
//! or whose `action` it doesn't know, and reads the rest, so a design can
//! add an action (the skill toggles' `skill-set` and `skill-undo`) as one
//! more [`Entry`] variant without changing what an existing action means.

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

/// The line format this build writes, and the newest it reads.
pub const VERSION: u64 = 1;

/// A line is written with one `write`, and stays under this, so lines from
/// two writers don't interleave.
pub const MAX_LINE: usize = 4096;

/// Where the person said yes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Via {
    /// `cyber` at a terminal.
    Cli,
    /// The desktop app's confirmation sheet.
    App,
}

/// A file's size and SHA-256, which is all a line says of chip text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Digest {
    pub bytes: u64,
    /// Lowercase hex.
    pub sha256: String,
}

impl Digest {
    /// The size and hash of `bytes`.
    pub fn of(bytes: &[u8]) -> Digest {
        Digest {
            bytes: bytes.len() as u64,
            sha256: crate::util::hex(&crate::util::sha256(bytes)),
        }
    }
}

/// What a line says happened, by `action`. Each action has fields of its own
/// names; a later design adds a variant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// `chip-write`: the chip `name` was made or replaced.
    ChipWrite {
        name: String,
        /// `None` for a new chip.
        before: Option<Digest>,
        after: Digest,
    },
    /// `chip-undo`: the last write of the chip `name` was put back.
    ChipUndo {
        name: String,
        /// The chip before the undo.
        before: Digest,
        /// The chip after it, `None` when the undo deleted it.
        after: Option<Digest>,
    },
    /// `skill-set`: `skillOverrides.<skill>` in the Claude Code profile
    /// `profile`'s `settings.json` was set to `"off"`, or removed
    /// (`docs/designs/skill-toggles.md`, "The log of writes"). The values
    /// are the key's, `None` for absent.
    SkillSet {
        profile: String,
        skill: String,
        /// `"on"`, `"off"` or absent before the write.
        before: Option<SkillValue>,
        /// `"off"`, or absent.
        after: Option<SkillValue>,
    },
    /// `skill-undo`: the last `skill-set` of `skill` in `profile` was put
    /// back; `before` and `after` are the key's values around the undo.
    SkillUndo {
        profile: String,
        skill: String,
        before: Option<SkillValue>,
        after: Option<SkillValue>,
    },
}

impl Entry {
    /// The line's `action`.
    pub fn action(&self) -> &'static str {
        match self {
            Entry::ChipWrite { .. } => "chip-write",
            Entry::ChipUndo { .. } => "chip-undo",
            Entry::SkillSet { .. } => "skill-set",
            Entry::SkillUndo { .. } => "skill-undo",
        }
    }

    /// The line's `target`: what changed, in the action's own form: a
    /// chip's name, or `claude-code/<profile>/<skill>`.
    pub fn target(&self) -> String {
        match self {
            Entry::ChipWrite { name, .. } | Entry::ChipUndo { name, .. } => name.clone(),
            Entry::SkillSet { profile, skill, .. } | Entry::SkillUndo { profile, skill, .. } => {
                format!("claude-code/{profile}/{skill}")
            }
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
        }
    }
}

/// One line of the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub at: OffsetDateTime,
    pub via: Via,
    pub entry: Entry,
}

/// `$CYBER_HOME/logs/person-<yyyy-mm>.jsonl` for the month of `at`, in UTC.
pub fn month_path(home: &Path, at: OffsetDateTime) -> PathBuf {
    let at = at.to_offset(UtcOffset::UTC);
    logs_dir(home).join(format!(
        "person-{:04}-{:02}.jsonl",
        at.year(),
        u8::from(at.month())
    ))
}

/// The line for `entry`, newline included.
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

/// Appends one line for `entry` to the log of `at`'s month, with
/// `O_APPEND` and one `write`. Creates `logs/` (0700) and the file (0600).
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

/// One line read, or `None` when it is not one this build knows: `v`
/// greater than [`VERSION`], an unknown `action`, or text that doesn't
/// read.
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
        _ => return None,
    };
    Some(Line { at, via, entry })
}

/// The lines of every month's log, oldest first. A line whose `v` is
/// greater than this build knows, or whose `action` it doesn't know, is
/// skipped, and so is a line that doesn't read; the rest are read.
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

/// The months with a person log, oldest first, with their paths.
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

/// `(year, month)` of a file named `person-<yyyy-mm>.jsonl`.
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

/// Deletes the months that ended more than 105 weeks before `now`: the hook
/// log's own rule ([`LOG_KEEP`]). Called by `hook_log::sweep`. Errors are
/// ignored: this runs inside a hook.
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
