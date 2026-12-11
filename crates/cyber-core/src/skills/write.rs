use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;

use super::claude::{self, tilde, Lookup};
use super::read::{
    leftovers_beside, parse_settings, profile, profile_dir, read_capped, Override, Raw, Source,
    SETTINGS_MAX,
};
use super::SkillValue;
use crate::accept::{Action, PersonConfirmed};
use crate::error::Error;
use crate::hooks::{profile_name, write_target, AgentDirs, RowAgent, J};
use crate::packs::escape;
use crate::person_log::{self, Entry};
use crate::util::{write_atomic, write_atomic_unique};

pub use crate::chips::Expected;

const LOCK_WAIT: Duration = Duration::from_secs(5);
const LOCK_POLL: Duration = Duration::from_millis(50);
const RECORD_KEEP_DAYS: u64 = 90;
const RECORD_MAX: u64 = 64 * 1024;

#[derive(Debug, Clone)]
pub struct Ctx {
    pub home: PathBuf,
    pub dirs: AgentDirs,
    pub lookup: Lookup,
}

impl Ctx {
    pub fn from_env() -> Ctx {
        Ctx {
            home: crate::config::home(),
            dirs: AgentDirs::from_env(),
            lookup: Lookup::system(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub agent: RowAgent,
    pub profile: String,
}

impl Target {
    pub fn claude_code(name: &str) -> Target {
        Target {
            agent: RowAgent::ClaudeCode,
            profile: name.to_owned(),
        }
    }

    fn who(&self) -> String {
        format!("Claude Code ({})", escape(&self.profile))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkillError {
    Unsupported(RowAgent),
    NoProfile(String),
    Version {
        why: String,
    },
    NotFound {
        target: String,
        name: String,
    },
    PluginSkill {
        name: String,
        plugin: String,
    },
    NameDiffers {
        name: String,
        other: String,
    },
    NotRegular {
        file: String,
    },
    BrokenLink {
        file: String,
    },
    TooLarge {
        file: String,
    },
    NotStrict {
        file: String,
        why: String,
    },
    BadOverrides {
        file: String,
    },
    Fixed {
        name: String,
        value: String,
        target: String,
    },
    Already {
        name: String,
        value: SkillValue,
        target: String,
    },
    MoreThanOneKey {
        file: String,
    },
    Busy {
        target: String,
    },
    Changed {
        file: String,
    },
    NothingToUndo {
        target: String,
    },
    BadRecord {
        target: String,
    },
    RecordChanged {
        target: String,
    },
    ChangedAfterSet {
        name: String,
    },
    WrongProof,
    Io(String),
}

impl fmt::Display for SkillError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SkillError::Unsupported(RowAgent::Codex) => f.write_str(
                "cyber: Codex's skill switch comes in a later release; Codex's skills are read-only for now; nothing written.",
            ),
            SkillError::Unsupported(RowAgent::OpenCode) => f.write_str(
                "cyber: OpenCode has no per-skill switch outside permissions, which cyber never writes; nothing written.",
            ),
            SkillError::Unsupported(agent) => write!(
                f,
                "cyber: cyber has no skill switch for {}; only Claude Code (--agent claude-code); nothing written.",
                agent.as_str()
            ),
            SkillError::NoProfile(p) => write!(
                f,
                "cyber: no Claude Code profile named {} was found; see cyber hooks status for their names; nothing written.",
                quoted(p)
            ),
            SkillError::Version { why } => write!(
                f,
                "cyber: cyber writes a skill switch only for a Claude Code it can confirm is 2.1.129 or later: {why}. Use /skills in Claude Code; nothing written."
            ),
            SkillError::NotFound { target, name } => write!(
                f,
                "cyber: {target} has no personal skill named {} in its skills folder; nothing written.",
                quoted(name)
            ),
            SkillError::PluginSkill { name, plugin } => write!(
                f,
                "cyber: {} is a skill of the plugin {}, and Claude Code has no per-skill switch for a plugin's skills; turn the whole plugin off with claude plugin disable {}; nothing written.",
                quoted(name),
                escape(plugin),
                escape(plugin)
            ),
            SkillError::NameDiffers { name, other } => write!(
                f,
                "cyber: the skill {} and its folder have different names ({}); change it in Claude Code's /skills menu; nothing written.",
                quoted(name),
                quoted(other)
            ),
            SkillError::NotRegular { file } => {
                write!(f, "cyber: {file} is not a regular file; nothing written.")
            }
            SkillError::BrokenLink { file } => write!(
                f,
                "cyber: {file} is a link whose target or the target's folder doesn't exist; cyber creates no folder where a link points; nothing written."
            ),
            SkillError::TooLarge { file } => {
                write!(f, "cyber: {file} is too large to edit here; nothing written.")
            }
            SkillError::NotStrict { file, why } => {
                write!(f, "cyber: {file} {why}; nothing written.")
            }
            SkillError::BadOverrides { file } => write!(
                f,
                "cyber: {file} has a skillOverrides that is not an object; nothing written."
            ),
            SkillError::Fixed {
                name,
                value,
                target,
            } => write!(
                f,
                "cyber: skillOverrides.{} is {} for {target}, a value cyber never changes; change it in Claude Code's /skills menu; nothing written.",
                escape(name),
                escape(value)
            ),
            SkillError::Already {
                name,
                value,
                target,
            } => write!(
                f,
                "cyber: {} is already {} for {target}.",
                escape(name),
                value.as_str()
            ),
            SkillError::MoreThanOneKey { file } => write!(
                f,
                "cyber: the change to {file} would alter more than the one key, which is a bug in cyber; nothing written."
            ),
            SkillError::Busy { target } => write!(
                f,
                "cyber: {target}'s settings are being written by another cyber; try again."
            ),
            SkillError::Changed { file } => write!(
                f,
                "cyber: {file} changed since it was read; nothing written. Run the command again."
            ),
            SkillError::NothingToUndo { target } => {
                write!(f, "cyber: nothing to undo for {target}.")
            }
            SkillError::BadRecord { target } => write!(
                f,
                "cyber: the undo record for {target} is not one cyber skills set made; nothing undone."
            ),
            SkillError::RecordChanged { target } => write!(
                f,
                "cyber: the undo record for {target} changed since you were asked; nothing undone."
            ),
            SkillError::ChangedAfterSet { name } => write!(
                f,
                "cyber: skillOverrides.{} changed after cyber skills set; nothing undone.",
                escape(name)
            ),
            SkillError::WrongProof => f.write_str(
                "cyber: the confirmation was not for this skill, profile and value; nothing written.",
            ),
            SkillError::Io(why) => write!(f, "cyber: {why}"),
        }
    }
}

impl std::error::Error for SkillError {}

fn quoted(text: &str) -> String {
    let shown: String = text.chars().take(40).collect();
    let more = if shown.len() < text.len() { "…" } else { "" };
    format!("\"{}{more}\"", escape(&shown))
}

fn io_err(path: &Path, err: std::io::Error) -> SkillError {
    SkillError::Io(format!("{}: {err}", escape(&path.display().to_string())))
}

impl SkillValue {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            SkillValue::On => "on",
            SkillValue::Off => "off",
        }
    }
}

pub fn undo_dir(home: &Path) -> PathBuf {
    home.join("skills-undo")
}

fn file_part(profile: &str) -> String {
    let mut out = String::new();
    for b in profile.bytes() {
        if b.is_ascii_alphanumeric() || b == b'_' || b == b'-' {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn record_path(home: &Path, profile: &str) -> PathBuf {
    undo_dir(home).join(format!("claude-code-{}.json", file_part(profile)))
}

pub fn lock_path(home: &Path, profile: &str) -> PathBuf {
    undo_dir(home).join(format!("claude-code-{}.lock", file_part(profile)))
}

pub(crate) struct ProfileLock {
    _file: File,
}

fn lock_file(path: &Path) -> Result<File, SkillError> {
    if let Some(folder) = path.parent() {
        crate::perms::create_private_dir(folder).map_err(|e| SkillError::Io(e.to_string()))?;
    }
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(crate::perms::FILE_MODE);
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path).map_err(|e| io_err(path, e))?;
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return Err(SkillError::NotRegular {
            file: escape(&path.display().to_string()),
        });
    }
    Ok(file)
}

pub(super) fn lock(home: &Path, profile: &str, wait: Duration) -> Result<ProfileLock, SkillError> {
    let path = lock_path(home, profile);
    let file = lock_file(&path)?;
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(ProfileLock { _file: file }),
            Err(fs::TryLockError::WouldBlock) => {
                if start.elapsed() >= wait {
                    return Err(SkillError::Busy {
                        target: Target::claude_code(profile).who(),
                    });
                }
                thread::sleep(LOCK_POLL);
            }
            Err(fs::TryLockError::Error(e)) => return Err(io_err(&path, e)),
        }
    }
}

fn try_lock_now(path: &Path) -> Option<ProfileLock> {
    let file = lock_file(path).ok()?;
    file.try_lock().ok()?;
    Some(ProfileLock { _file: file })
}

fn cyber_home(dirs: &AgentDirs) -> Option<PathBuf> {
    dirs.user_home.as_ref().map(|_| crate::config::home())
}

fn profile_of_settings(path: &Path, dirs: &AgentDirs) -> Option<String> {
    if path.file_name()? != "settings.json" {
        return None;
    }
    let dir = path.parent()?;
    let in_home = dirs.user_home.as_deref().is_some_and(|h| {
        dir.parent() == Some(h)
            && dir
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n == ".claude" || n.starts_with(".claude-"))
    });
    let configured = dirs.claude_config_dir.as_deref() == Some(dir);
    (in_home || configured).then(|| profile_name(dir))
}

pub(crate) fn lock_for_write(path: &Path) -> crate::error::Result<Option<ProfileLock>> {
    let dirs = AgentDirs::from_env();
    let home = cyber_home(&dirs);
    lock_for_write_in(path, &dirs, home.as_deref())
}

pub(crate) fn lock_for_write_in(
    path: &Path,
    dirs: &AgentDirs,
    home: Option<&Path>,
) -> crate::error::Result<Option<ProfileLock>> {
    let (Some(profile), Some(home)) = (profile_of_settings(path, dirs), home) else {
        return Ok(None);
    };
    lock(home, &profile, LOCK_WAIT)
        .map(Some)
        .map_err(|e| Error::Refused(e.to_string()))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    pub agent: RowAgent,
    pub profile: String,
    pub skill: String,
    pub before: Option<SkillValue>,
    pub after: Option<SkillValue>,
    pub added_parent: bool,
}

fn producible(before: Option<SkillValue>, after: Option<SkillValue>) -> bool {
    matches!(
        (before, after),
        (None, Some(SkillValue::Off))
            | (Some(SkillValue::On), Some(SkillValue::Off))
            | (Some(SkillValue::Off), None)
    )
}

fn parse_record(target: &Target, bytes: &[u8]) -> Result<Record, SkillError> {
    let bad = || SkillError::BadRecord {
        target: target.who(),
    };
    let value: Value = serde_json::from_slice(bytes).map_err(|_| bad())?;
    let all_fields = value.as_object().is_some_and(|o| {
        [
            "at",
            "agent",
            "profile",
            "skill",
            "before",
            "after",
            "added_parent",
        ]
        .iter()
        .all(|k| o.contains_key(*k))
    });
    if !all_fields {
        return Err(bad());
    }
    let record: Record = serde_json::from_value(value).map_err(|_| bad())?;
    let ok = record.agent == target.agent
        && record.profile == target.profile
        && !record.skill.is_empty()
        && producible(record.before, record.after)
        && (!record.added_parent || record.before.is_none());
    if ok {
        Ok(record)
    } else {
        Err(bad())
    }
}

pub fn undo_record(home: &Path, target: &Target) -> Result<Option<Record>, SkillError> {
    match read_record_bytes(home, target)? {
        None => Ok(None),
        Some(bytes) => parse_record(target, &bytes).map(Some),
    }
}

fn read_record_bytes(home: &Path, target: &Target) -> Result<Option<Vec<u8>>, SkillError> {
    match read_capped(&record_path(home, &target.profile), RECORD_MAX) {
        Raw::Absent => Ok(None),
        Raw::Bytes(b) => Ok(Some(b)),
        _ => Err(SkillError::BadRecord {
            target: target.who(),
        }),
    }
}

#[cfg(test)]
thread_local! {
    pub(super) static FAIL_RECORD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoStatus {
    Recorded,
    Failed(String),
}

fn write_record(home: &Path, record: &Record) -> UndoStatus {
    let path = record_path(home, &record.profile);
    let result = (|| -> Result<(), String> {
        #[cfg(test)]
        if FAIL_RECORD.with(|f| f.replace(false)) {
            return Err("test: the record write failed".to_owned());
        }
        crate::perms::create_private_dir(&undo_dir(home)).map_err(|e| e.to_string())?;
        let bytes = serde_json::to_vec(record).map_err(|e| e.to_string())?;
        write_atomic(&path, &bytes).map_err(|e| e.to_string())
    })();
    match result {
        Ok(()) => UndoStatus::Recorded,
        Err(why) => {
            let _ = fs::remove_file(&path);
            UndoStatus::Failed(why)
        }
    }
}

struct Place {
    dir: PathBuf,
    settings: PathBuf,
    landing: PathBuf,
}

fn place(ctx: &Ctx, target: &Target) -> Result<Place, SkillError> {
    if target.agent != RowAgent::ClaudeCode {
        return Err(SkillError::Unsupported(target.agent));
    }
    let dir = profile_dir(&ctx.dirs, &target.profile)
        .ok_or_else(|| SkillError::NoProfile(target.profile.clone()))?;
    let settings = crate::hooks::claude_settings_path(&dir);
    let landing = landing(&settings)?;
    Ok(Place {
        dir,
        settings,
        landing,
    })
}

fn landing(settings: &Path) -> Result<PathBuf, SkillError> {
    let shown = || escape(&settings.display().to_string());
    let landing = write_target(settings);
    let is_link = fs::symlink_metadata(settings).is_ok_and(|m| m.file_type().is_symlink());
    match fs::symlink_metadata(&landing) {
        Ok(meta) if meta.is_file() => {}
        Ok(_) => return Err(SkillError::NotRegular { file: shown() }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let folder_exists = landing.parent().is_some_and(Path::is_dir);
            if is_link || !folder_exists {
                return Err(SkillError::BrokenLink { file: shown() });
            }
        }
        Err(e) => return Err(io_err(&landing, e)),
    }
    Ok(landing)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub path: PathBuf,
    pub landing: PathBuf,
    pub expected: Expected,
}

pub fn read_settings(ctx: &Ctx, target: &Target) -> Result<Settings, SkillError> {
    let place = place(ctx, target)?;
    let expected = read_expected(&place.landing)?;
    Ok(Settings {
        path: place.settings,
        landing: place.landing,
        expected,
    })
}

fn read_expected(landing: &Path) -> Result<Expected, SkillError> {
    let file = escape(&landing.display().to_string());
    match read_capped(landing, SETTINGS_MAX) {
        Raw::Absent => Ok(Expected::Absent),
        Raw::Bytes(b) => Ok(Expected::Bytes(b)),
        Raw::NotRegular => Err(SkillError::NotRegular { file }),
        Raw::TooLarge => Err(SkillError::TooLarge { file }),
        Raw::Failed(why) => Err(SkillError::Io(format!("{file}: {why}"))),
    }
}

fn check_skill(ctx: &Ctx, target: &Target, place: &Place, name: &str) -> Result<(), SkillError> {
    let found = claude::check(&ctx.lookup);
    if let Some(why) = found.why_read_only(ctx.dirs.user_home.as_deref()) {
        return Err(SkillError::Version { why });
    }
    let skills = profile(&place.dir).skills;
    if let Some(s) = skills
        .iter()
        .find(|s| s.source == Source::Personal && s.folder == name)
    {
        return if s.name == s.folder {
            Ok(())
        } else {
            Err(SkillError::NameDiffers {
                name: name.to_owned(),
                other: s.name.clone(),
            })
        };
    }
    if let Some(s) = skills.iter().find(|s| s.name == name || s.folder == name) {
        return Err(match &s.source {
            Source::Plugin { plugin } => SkillError::PluginSkill {
                name: name.to_owned(),
                plugin: plugin.clone(),
            },
            _ => SkillError::NameDiffers {
                name: name.to_owned(),
                other: s.folder.clone(),
            },
        });
    }
    Err(SkillError::NotFound {
        target: target.who(),
        name: name.to_owned(),
    })
}

struct Edit<'a> {
    name: &'a str,
    value: Option<SkillValue>,
    drop_empty_parent: bool,
}

fn apply_edit(tree: &mut J, edit: &Edit) -> bool {
    let J::Object(root) = tree else {
        return false;
    };
    let mut added_parent = false;
    let at = root.iter().position(|(k, _)| k == "skillOverrides");
    match (edit.value, at) {
        (Some(value), at) => {
            let at = at.unwrap_or_else(|| {
                root.push(("skillOverrides".into(), J::Object(Vec::new())));
                added_parent = true;
                root.len() - 1
            });
            if let J::Object(keys) = &mut root[at].1 {
                let new = J::Scalar(Value::from(value.as_str()));
                match keys.iter_mut().find(|(k, _)| k == edit.name) {
                    Some(slot) => slot.1 = new,
                    None => keys.push((edit.name.to_owned(), new)),
                }
            }
        }
        (None, Some(at)) => {
            let empty = match &mut root[at].1 {
                J::Object(keys) => {
                    keys.retain(|(k, _)| k != edit.name);
                    keys.is_empty()
                }
                _ => false,
            };
            if empty && edit.drop_empty_parent {
                root.remove(at);
            }
        }
        (None, None) => {}
    }
    added_parent
}

fn without_key(tree: &J, name: &str, drop_empty: bool) -> J {
    let mut tree = tree.clone();
    if let J::Object(root) = &mut tree {
        if let Some(at) = root.iter().position(|(k, _)| k == "skillOverrides") {
            let empty = match &mut root[at].1 {
                J::Object(keys) => {
                    keys.retain(|(k, _)| k != name);
                    keys.is_empty()
                }
                _ => false,
            };
            if empty && drop_empty {
                root.remove(at);
            }
        }
    }
    tree
}

struct Built {
    text: Vec<u8>,
    before: Option<SkillValue>,
    added_parent: bool,
    reformats: bool,
}

fn current(tree: &J, name: &str, file: &str) -> Result<Override, SkillError> {
    match tree.get("skillOverrides") {
        None => Ok(Override::Absent),
        Some(overrides @ J::Object(_)) => Ok(Override::of(overrides.get(name))),
        Some(_) => Err(SkillError::BadOverrides {
            file: file.to_owned(),
        }),
    }
}

fn build(
    expected: &Expected,
    file: &str,
    edit: &Edit,
    permits: impl FnOnce(&Override) -> Result<(), SkillError>,
) -> Result<Built, SkillError> {
    let (bytes, tree) = match expected {
        Expected::Absent => (None, J::Object(Vec::new())),
        Expected::Bytes(bytes) => (
            Some(bytes.as_slice()),
            parse_settings(bytes).map_err(|why| SkillError::NotStrict {
                file: file.to_owned(),
                why: why.to_string(),
            })?,
        ),
    };
    let value = current(&tree, edit.name, file)?;
    permits(&value)?;
    let before = match value {
        Override::On => Some(SkillValue::On),
        Override::Off => Some(SkillValue::Off),
        _ => None,
    };
    let mut out = tree.clone();
    let added_parent = apply_edit(&mut out, edit);
    let mut text = String::new();
    out.write(&mut text, 0);
    text.push('\n');
    let reread = parse_settings(text.as_bytes()).map_err(|_| SkillError::MoreThanOneKey {
        file: file.to_owned(),
    })?;
    let same_but_key = without_key(&tree, edit.name, edit.drop_empty_parent)
        == without_key(&reread, edit.name, added_parent)
        && tree.get("permissions") == reread.get("permissions");
    if !same_but_key || reread != out {
        return Err(SkillError::MoreThanOneKey {
            file: file.to_owned(),
        });
    }
    let reformats = bytes.is_some_and(|b| {
        let mut canonical = String::new();
        tree.write(&mut canonical, 0);
        canonical.push('\n');
        !b.iter().all(u8::is_ascii_whitespace) && canonical.as_bytes() != b
    });
    Ok(Built {
        text: text.into_bytes(),
        before,
        added_parent,
        reformats,
    })
}

fn show(value: Option<SkillValue>) -> String {
    match value {
        Some(v) => format!("\"{}\"", v.as_str()),
        None => "(absent, so on)".to_owned(),
    }
}

fn show_short(value: Option<SkillValue>) -> String {
    match value {
        Some(v) => format!("\"{}\"", v.as_str()),
        None => "absent".to_owned(),
    }
}

fn value_text(value: &Override) -> String {
    match value {
        Override::NameOnly => "\"name-only\"".to_owned(),
        Override::UserInvocableOnly => "\"user-invocable-only\"".to_owned(),
        Override::Unknown(text) => text.clone(),
        Override::Absent => "absent".to_owned(),
        Override::On => "\"on\"".to_owned(),
        Override::Off => "\"off\"".to_owned(),
    }
}

pub const SESSIONS_LINE: &str =
    "New Claude Code sessions in {profile} use this. A running session may not; restart it to be sure.";

fn sessions_line(profile: &str) -> String {
    SESSIONS_LINE.replace("{profile}", &escape(profile))
}

fn when(at: &OffsetDateTime) -> String {
    const FORMAT: &[time::format_description::BorrowedFormatItem<'static>] = time::macros::format_description!(
        "[day padding:none] [month repr:short] [year] at [hour]:[minute] UTC"
    );
    at.to_offset(time::UtcOffset::UTC)
        .format(FORMAT)
        .unwrap_or_else(|_| at.to_string())
}

fn file_lines(
    target: &Target,
    landing: &Path,
    expected: &Expected,
    name: &str,
    from: Option<SkillValue>,
    to: Option<SkillValue>,
    reformats: bool,
) -> String {
    let mut shown = format!(
        "{}: {}\nskillOverrides.{}: {} -> {}\n",
        target.who(),
        escape(&landing.display().to_string()),
        escape(name),
        show(from),
        show(to)
    );
    if *expected == Expected::Absent {
        shown.push_str("The file doesn't exist yet; cyber creates it.\n");
    }
    if reformats {
        shown.push_str("This also reformats the file.\n");
    }
    shown.push_str(&sessions_line(&target.profile));
    shown.push('\n');
    shown
}

fn set_edit(name: &str, value: SkillValue) -> Edit<'_> {
    Edit {
        name,
        value: (value == SkillValue::Off).then_some(SkillValue::Off),
        drop_empty_parent: false,
    }
}

fn set_permits(
    target: &Target,
    name: &str,
    value: SkillValue,
) -> impl FnOnce(&Override) -> Result<(), SkillError> {
    let (who, name) = (target.who(), name.to_owned());
    move |current| match (value, current) {
        (SkillValue::Off, Override::Absent | Override::On) | (SkillValue::On, Override::Off) => {
            Ok(())
        }
        (SkillValue::Off, Override::Off) | (SkillValue::On, Override::Absent | Override::On) => {
            Err(SkillError::Already {
                name,
                value,
                target: who,
            })
        }
        (_, other) => Err(SkillError::Fixed {
            name,
            value: value_text(other),
            target: who,
        }),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetPlan {
    pub target: Target,
    pub name: String,
    pub value: SkillValue,
    pub file: PathBuf,
    pub expected: Expected,
    pub before: Option<SkillValue>,
    pub after: Option<SkillValue>,
    pub reformats: bool,
    pub shown: String,
    pub question: String,
}

pub fn plan_set(
    ctx: &Ctx,
    target: &Target,
    name: &str,
    value: SkillValue,
) -> Result<SetPlan, SkillError> {
    let place = place(ctx, target)?;
    let expected = read_expected(&place.landing)?;
    let file = escape(&place.landing.display().to_string());
    check_skill(ctx, target, &place, name)?;
    let built = build(
        &expected,
        &file,
        &set_edit(name, value),
        set_permits(target, name, value),
    )?;
    let after = (value == SkillValue::Off).then_some(SkillValue::Off);
    Ok(SetPlan {
        shown: file_lines(
            target,
            &place.landing,
            &expected,
            name,
            built.before,
            after,
            built.reformats,
        ),
        question: format!(
            "Turn {} skill {} for {}? [y/N] ",
            value.as_str(),
            escape(name),
            target.who()
        ),
        target: target.clone(),
        name: name.to_owned(),
        value,
        file: place.landing,
        expected,
        before: built.before,
        after,
        reformats: built.reformats,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Set {
    pub name: String,
    pub file: PathBuf,
    pub before: Option<SkillValue>,
    pub after: Option<SkillValue>,
    pub undo: UndoStatus,
    pub log_error: Option<String>,
}

pub fn set(
    ctx: &Ctx,
    target: &Target,
    name: &str,
    value: SkillValue,
    expected: &Expected,
    confirmed: PersonConfirmed,
) -> Result<Set, SkillError> {
    set_waiting(ctx, target, name, value, expected, confirmed, LOCK_WAIT)
}

pub(super) fn set_waiting(
    ctx: &Ctx,
    target: &Target,
    name: &str,
    value: SkillValue,
    expected: &Expected,
    confirmed: PersonConfirmed,
    wait: Duration,
) -> Result<Set, SkillError> {
    match confirmed.action() {
        Action::SkillSet {
            agent,
            profile,
            name: n,
            value: v,
        } if *agent == target.agent && *profile == target.profile && n == name && *v == value => {}
        _ => return Err(SkillError::WrongProof),
    }
    let place = place(ctx, target)?;
    let file = escape(&place.landing.display().to_string());
    check_skill(ctx, target, &place, name)?;
    let built = build(
        expected,
        &file,
        &set_edit(name, value),
        set_permits(target, name, value),
    )?;
    let after = (value == SkillValue::Off).then_some(SkillValue::Off);
    let _lock = lock(&ctx.home, &target.profile, wait)?;
    write_under_lock(&place, expected, &built.text, &file)?;
    let at = OffsetDateTime::now_utc();
    let undo = write_record(
        &ctx.home,
        &Record {
            at,
            agent: target.agent,
            profile: target.profile.clone(),
            skill: name.to_owned(),
            before: built.before,
            after,
            added_parent: built.added_parent,
        },
    );
    let log_error = person_log::append(
        &ctx.home,
        at,
        confirmed.via(),
        &Entry::SkillSet {
            profile: target.profile.clone(),
            skill: name.to_owned(),
            before: built.before,
            after,
        },
    )
    .err()
    .map(|e| e.to_string());
    Ok(Set {
        name: name.to_owned(),
        file: place.landing,
        before: built.before,
        after,
        undo,
        log_error,
    })
}

fn write_under_lock(
    place: &Place,
    expected: &Expected,
    text: &[u8],
    file: &str,
) -> Result<(), SkillError> {
    let changed = || SkillError::Changed {
        file: file.to_owned(),
    };
    if landing(&place.settings)? != place.landing {
        return Err(changed());
    }
    if read_expected(&place.landing)? != *expected {
        return Err(changed());
    }
    if let Some(folder) = place.landing.parent() {
        for leftover in leftovers_beside(folder) {
            if fs::symlink_metadata(&leftover).is_ok_and(|m| m.is_file()) {
                let _ = fs::remove_file(leftover);
            }
        }
    }
    write_atomic_unique(&place.landing, text).map_err(|e| SkillError::Io(e.to_string()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoPlan {
    pub target: Target,
    pub record: Record,
    pub file: PathBuf,
    pub expected: Expected,
    pub reformats: bool,
    pub shown: String,
    pub question: String,
}

impl UndoPlan {
    pub fn action(&self) -> Action {
        Action::SkillUndo {
            agent: self.target.agent,
            profile: self.target.profile.clone(),
            skill: self.record.skill.clone(),
            before: self.record.before,
            after: self.record.after,
        }
    }
}

fn undo_permits(
    name: &str,
    after: Option<SkillValue>,
) -> impl FnOnce(&Override) -> Result<(), SkillError> {
    let name = name.to_owned();
    move |current| {
        let holds = match after {
            Some(SkillValue::Off) => *current == Override::Off,
            Some(SkillValue::On) => *current == Override::On,
            None => *current == Override::Absent,
        };
        if holds {
            Ok(())
        } else {
            Err(SkillError::ChangedAfterSet { name })
        }
    }
}

fn undo_edit(record: &Record) -> Edit<'_> {
    Edit {
        name: &record.skill,
        value: record.before,
        drop_empty_parent: record.added_parent,
    }
}

pub fn plan_undo(ctx: &Ctx, target: &Target) -> Result<UndoPlan, SkillError> {
    let place = place(ctx, target)?;
    let bytes = read_record_bytes(&ctx.home, target)?.ok_or_else(|| SkillError::NothingToUndo {
        target: target.who(),
    })?;
    let record = parse_record(target, &bytes)?;
    let expected = read_expected(&place.landing)?;
    let file = escape(&place.landing.display().to_string());
    check_skill(ctx, target, &place, &record.skill)?;
    let built = build(
        &expected,
        &file,
        &undo_edit(&record),
        undo_permits(&record.skill, record.after),
    )?;
    let at_home = tilde(&place.landing, ctx.dirs.user_home.as_deref());
    Ok(UndoPlan {
        shown: file_lines(
            target,
            &place.landing,
            &expected,
            &record.skill,
            record.after,
            record.before,
            built.reformats,
        ),
        question: format!(
            "Put back skillOverrides.{} ({} -> {}) in {}, as before cyber skills set on {}? [y/N] ",
            escape(&record.skill),
            show_short(record.after),
            show_short(record.before),
            escape(&at_home),
            when(&record.at)
        ),
        target: target.clone(),
        file: place.landing,
        expected,
        reformats: built.reformats,
        record,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undone {
    pub name: String,
    pub file: PathBuf,
    pub before: Option<SkillValue>,
    pub after: Option<SkillValue>,
    pub log_error: Option<String>,
}

pub fn undo(
    ctx: &Ctx,
    target: &Target,
    expected: &Expected,
    confirmed: PersonConfirmed,
) -> Result<Undone, SkillError> {
    undo_waiting(ctx, target, expected, confirmed, LOCK_WAIT)
}

pub(super) fn undo_waiting(
    ctx: &Ctx,
    target: &Target,
    expected: &Expected,
    confirmed: PersonConfirmed,
    wait: Duration,
) -> Result<Undone, SkillError> {
    let (skill, before, after) = match confirmed.action() {
        Action::SkillUndo {
            agent,
            profile,
            skill,
            before,
            after,
        } if *agent == target.agent && *profile == target.profile => {
            (skill.clone(), *before, *after)
        }
        _ => return Err(SkillError::WrongProof),
    };
    let place = place(ctx, target)?;
    let bytes = read_record_bytes(&ctx.home, target)?.ok_or_else(|| SkillError::NothingToUndo {
        target: target.who(),
    })?;
    let record = parse_record(target, &bytes)?;
    if record.skill != skill || record.before != before || record.after != after {
        return Err(SkillError::RecordChanged {
            target: target.who(),
        });
    }
    let file = escape(&place.landing.display().to_string());
    check_skill(ctx, target, &place, &skill)?;
    let built = build(
        expected,
        &file,
        &undo_edit(&record),
        undo_permits(&skill, record.after),
    )?;
    let _lock = lock(&ctx.home, &target.profile, wait)?;
    if read_record_bytes(&ctx.home, target)?.as_deref() != Some(bytes.as_slice()) {
        return Err(SkillError::RecordChanged {
            target: target.who(),
        });
    }
    write_under_lock(&place, expected, &built.text, &file)?;
    let _ = fs::remove_file(record_path(&ctx.home, &target.profile));
    let log_error = person_log::append(
        &ctx.home,
        OffsetDateTime::now_utc(),
        confirmed.via(),
        &Entry::SkillUndo {
            profile: target.profile.clone(),
            skill: skill.clone(),
            before: record.after,
            after: record.before,
        },
    )
    .err()
    .map(|e| e.to_string());
    Ok(Undone {
        name: skill,
        file: place.landing,
        before: record.after,
        after: record.before,
        log_error,
    })
}

pub fn sweep(home: &Path, now: SystemTime) {
    let limit = Duration::from_secs(RECORD_KEEP_DAYS * 86_400);
    let Ok(entries) = fs::read_dir(undo_dir(home)) else {
        return;
    };
    for e in entries.flatten() {
        let file = e.file_name();
        let Some(stem) = file
            .to_str()
            .filter(|f| f.starts_with("claude-code-"))
            .and_then(|f| f.strip_suffix(".json"))
        else {
            continue;
        };
        let old = e.file_type().is_ok_and(|t| t.is_file())
            && fs::symlink_metadata(e.path())
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| now.duration_since(t).ok())
                .is_some_and(|age| age > limit);
        if !old {
            continue;
        }
        let lock = undo_dir(home).join(format!("{stem}.lock"));
        if let Some(_held) = try_lock_now(&lock) {
            let _ = fs::remove_file(e.path());
        }
    }
}
