use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead as _, BufReader, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use time::{Date, Month, OffsetDateTime, UtcOffset};

use crate::util::{hex, sha256};

pub const VERSION: u32 = 1;
pub const MAX_LINE: usize = 4096;
pub const CLAIM_WINDOW: Duration = Duration::from_secs(10);
pub const CLAIM_KEEP: Duration = Duration::from_secs(86_400);
pub const LOG_KEEP: Duration = Duration::from_secs(105 * 7 * 86_400);

macro_rules! open_enum {
    ($(#[$m:meta])* $name:ident { $($(#[$vm:meta])* $v:ident = $s:literal,)+ }) => {
        $(#[$m])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub enum $name {
            $($(#[$vm])* $v,)+
            Unknown(String),
        }

        impl $name {
            pub fn as_str(&self) -> &str {
                match self {
                    $($name::$v => $s,)+
                    $name::Unknown(raw) => raw,
                }
            }
        }

        impl From<&str> for $name {
            fn from(raw: &str) -> Self {
                match raw {
                    $($s => $name::$v,)+
                    _ => $name::Unknown(raw.to_owned()),
                }
            }
        }

        impl Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_str(self.as_str())
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let raw = String::deserialize(d)?;
                Ok($name::from(raw.as_str()))
            }
        }
    };
}

open_enum! {
    Event {
        Start = "start",
        RulesOnly = "rules-only",
        Prompt = "prompt",
        Topic = "topic",
        SessionEnd = "session-end",
    }
}

open_enum! {
    Outcome {
        Delivered = "delivered",
        Empty = "empty",
        Skipped = "skipped",
        Error = "error",
        EngineTooOld = "engine-too-old",
    }
}

open_enum! {
    Why {
        Claimed = "claimed",
        NoConfig = "no-config",
        Excluded = "excluded",
        HookedElsewhere = "hooked-elsewhere",
        Input = "input",
        Config = "config",
        Home = "home",
        Budget = "budget",
        Timeout = "timeout",
        Io = "io",
        Panic = "panic",
    }
}

open_enum! {
    IdSource {
        Input = "input",
        ConversationId = "conversation_id",
        Generated = "generated",
    }
}

open_enum! {
    ChipVia {
        Named = "named",
        Default = "default",
        HeldOut = "held-out",
        Restored = "restored",
        Refused = "refused",
        OverCap = "over-cap",
        Unreadable = "unreadable",
        NoSuchChip = "no-such-chip",
    }
}

open_enum! {
    LoggedArm {
        Chip = "chip",
        Holdout = "holdout",
    }
}

impl From<crate::scorecard::Arm> for LoggedArm {
    fn from(arm: crate::scorecard::Arm) -> Self {
        match arm {
            crate::scorecard::Arm::Chip => LoggedArm::Chip,
            crate::scorecard::Arm::Holdout => LoggedArm::Holdout,
        }
    }
}

open_enum! {
    LoggedLoadoutVia {
        Flag = "flag",
        Project = "project",
        Profile = "profile",
        Apply = "apply",
    }
}

open_enum! {
    ScopeKind {
        Repository = "repository",
        Workspace = "workspace",
        Person = "person",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoggedScope {
    pub kind: ScopeKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Delivery {
    Managed,
    User,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookRun {
    pub v: u32,
    #[serde(with = "at_ms")]
    pub at: OffsetDateTime,
    pub agent: String,
    #[serde(default)]
    pub profile: Option<String>,
    pub session: String,
    pub id_source: IdSource,
    pub event: Event,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub scope: Option<LoggedScope>,
    pub outcome: Outcome,
    #[serde(default)]
    pub why: Option<Why>,
    #[serde(default)]
    pub rules: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub held: Vec<String>,
    #[serde(default)]
    pub notes: Vec<PathBuf>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
    #[serde(default)]
    pub bytes: usize,
    #[serde(default)]
    pub ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chip: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chip_via: Option<ChipVia>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arm: Option<LoggedArm>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loadout: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loadout_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loadout_via: Option<LoggedLoadoutVia>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<Delivery>,
}

impl HookRun {
    pub fn new(at: OffsetDateTime, agent: &str, session: &str, event: Event) -> HookRun {
        HookRun {
            v: VERSION,
            at,
            agent: agent.to_owned(),
            profile: None,
            session: session.to_owned(),
            id_source: IdSource::Input,
            event,
            source: None,
            scope: None,
            outcome: Outcome::Delivered,
            why: None,
            rules: Vec::new(),
            held: Vec::new(),
            notes: Vec::new(),
            cut: false,
            bytes: 0,
            ms: 0,
            chip: None,
            chip_via: None,
            arm: None,
            loadout: None,
            loadout_hash: None,
            loadout_via: None,
            via: None,
        }
    }
}

mod at_ms {
    use serde::{Deserialize, Deserializer, Serializer};
    use time::format_description::well_known::Rfc3339;
    use time::macros::format_description;
    use time::{OffsetDateTime, UtcOffset};

    pub fn serialize<S: Serializer>(at: &OffsetDateTime, s: S) -> Result<S::Ok, S::Error> {
        let f = format_description!(
            "[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:3]Z"
        );
        let text = at
            .to_offset(UtcOffset::UTC)
            .format(&f)
            .map_err(serde::ser::Error::custom)?;
        s.serialize_str(&text)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<OffsetDateTime, D::Error> {
        let raw = String::deserialize(d)?;
        OffsetDateTime::parse(&raw, &Rfc3339).map_err(serde::de::Error::custom)
    }
}

pub fn logs_dir(home: &Path) -> PathBuf {
    home.join("logs")
}

pub fn month_path(home: &Path, at: OffsetDateTime) -> PathBuf {
    let at = at.to_offset(UtcOffset::UTC);
    logs_dir(home).join(format!(
        "hooks-{:04}-{:02}.jsonl",
        at.year(),
        u8::from(at.month())
    ))
}

pub fn legacy_path(home: &Path) -> PathBuf {
    logs_dir(home).join("injections.jsonl")
}

fn line(run: &HookRun) -> Option<Vec<u8>> {
    let mut run = run.clone();
    loop {
        let mut text = serde_json::to_vec(&run).ok()?;
        text.push(b'\n');
        if text.len() <= MAX_LINE {
            return Some(text);
        }
        let dropped = if run.held.len() > run.rules.len().max(run.notes.len()) {
            run.held.pop().is_some()
        } else if run.notes.len() >= run.rules.len() {
            run.notes.pop().is_some()
        } else {
            run.rules.pop().is_some()
        };
        if dropped {
            run.cut = true;
        } else {
            return None;
        }
    }
}

pub fn append(home: &Path, run: &HookRun, create_logs: bool) {
    let Some(text) = line(run) else {
        return;
    };
    let dir = logs_dir(home);
    if create_logs {
        if fs::create_dir_all(&dir).is_err() {
            return;
        }
    } else if !dir.is_dir() {
        return;
    }
    let Ok(mut f) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(month_path(home, run.at))
    else {
        return;
    };
    let _ = f.write_all(&text);
}

#[derive(Deserialize)]
struct Injection {
    #[serde(with = "time::serde::rfc3339")]
    at: OffsetDateTime,
    session: String,
    agent: String,
    event: String,
    #[serde(default)]
    rules: Vec<String>,
    #[serde(default)]
    notes: Vec<PathBuf>,
    #[serde(default)]
    bytes: usize,
}

impl From<Injection> for HookRun {
    fn from(i: Injection) -> HookRun {
        let agent = if i.agent == "plugin" {
            "claude-code"
        } else {
            i.agent.as_str()
        };
        let mut run = HookRun::new(i.at, agent, &i.session, Event::from(i.event.as_str()));
        run.rules = i.rules;
        run.notes = i.notes;
        run.bytes = i.bytes;
        run
    }
}

#[derive(Deserialize)]
struct EventOnly<'a> {
    #[serde(borrow)]
    event: std::borrow::Cow<'a, str>,
}

fn wanted(line: &str, events: &[Event]) -> bool {
    serde_json::from_str::<EventOnly>(line)
        .is_ok_and(|e| events.iter().any(|w| w.as_str() == e.event))
}

fn months(home: &Path) -> Vec<((i32, u8), PathBuf)> {
    let Ok(entries) = fs::read_dir(logs_dir(home)) else {
        return Vec::new();
    };
    let mut out: Vec<((i32, u8), PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name();
            let month = parse_month(name.to_str()?)?;
            Some((month, e.path()))
        })
        .collect();
    out.sort();
    out
}

fn parse_month(name: &str) -> Option<(i32, u8)> {
    let stem = name.strip_prefix("hooks-")?.strip_suffix(".jsonl")?;
    let (y, m) = stem.split_once('-')?;
    if y.len() != 4 || m.len() != 2 {
        return None;
    }
    let y: i32 = y.parse().ok()?;
    let m: u8 = m.parse().ok()?;
    Month::try_from(m).ok()?;
    Some((y, m))
}

pub fn read(home: &Path, since: OffsetDateTime, events: &[Event]) -> Vec<HookRun> {
    let since = since.to_offset(UtcOffset::UTC);
    let from = (since.year(), u8::from(since.month()));
    let mut out = Vec::new();
    for (month, path) in months(home) {
        if month < from {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap_or_default();
        out.extend(
            text.lines()
                .filter(|l| wanted(l, events))
                .filter_map(|l| serde_json::from_str::<HookRun>(l).ok()),
        );
    }
    let legacy = fs::read_to_string(legacy_path(home)).unwrap_or_default();
    out.extend(
        legacy
            .lines()
            .filter(|l| wanted(l, events))
            .filter_map(|l| serde_json::from_str::<Injection>(l).ok())
            .map(HookRun::from),
    );
    out
}

pub fn first_monthly_line_at(home: &Path) -> Option<OffsetDateTime> {
    months(home).iter().find_map(|(_, p)| first_at(p))
}

fn first_at(path: &Path) -> Option<OffsetDateTime> {
    #[derive(Deserialize)]
    struct At {
        #[serde(with = "time::serde::rfc3339")]
        at: OffsetDateTime,
    }
    BufReader::new(File::open(path).ok()?)
        .lines()
        .map_while(Result::ok)
        .find_map(|l| serde_json::from_str::<At>(&l).ok())
        .map(|a| a.at)
}

pub fn delivery(
    home: &Path,
    since: OffsetDateTime,
    agent: &str,
    automated: impl Fn(&str) -> bool,
) -> Option<Delivery> {
    read(home, since, &[Event::Start])
        .into_iter()
        .filter(|r| {
            r.at >= since
                && r.agent == agent
                && r.outcome == Outcome::Delivered
                && automated(&r.session)
        })
        .filter_map(|r| r.via.map(|v| (r.at, v)))
        .max_by_key(|(at, _)| *at)
        .map(|(_, v)| v)
}

pub fn claims_dir(home: &Path) -> PathBuf {
    crate::context::topic::dir(home).join("claims")
}

const KEY_FILE: &str = "key";

pub fn source_token(source: Option<&str>) -> &'static str {
    match source {
        Some("startup") => "startup",
        Some("resume") => "resume",
        Some("clear") => "clear",
        Some("compact") => "compact",
        Some("fork") => "fork",
        _ => "other",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaimOf<'a> {
    Start(&'static str),
    Prompt(&'a str),
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Claim {
    New,
    Taken,
}

fn key(dir: &Path) -> io::Result<Vec<u8>> {
    let path = dir.join(KEY_FILE);
    match fs::read(&path) {
        Ok(k) if !k.is_empty() => return Ok(k),
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let mut k = [0u8; 32];
    getrandom::fill(&mut k).map_err(|e| io::Error::other(e.to_string()))?;
    match OpenOptions::new().write(true).create_new(true).open(&path) {
        Ok(mut f) => {
            f.write_all(&k)?;
            Ok(k.to_vec())
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            for _ in 0..50 {
                let k = fs::read(&path)?;
                if !k.is_empty() {
                    return Ok(k);
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(io::Error::other("claim key is empty"))
        }
        Err(e) => Err(e),
    }
}

fn claim_path(dir: &Path, session: &str, of: ClaimOf) -> io::Result<PathBuf> {
    let id = crate::adapters::dsh::id_part(session);
    let name = match of {
        ClaimOf::Start(token) => format!("{id}.start-{token}"),
        ClaimOf::End => format!("{id}.end"),
        ClaimOf::Prompt(text) => {
            let mut bytes = key(dir)?;
            bytes.extend_from_slice(text.as_bytes());
            format!("{id}.prompt-{}", &hex(&sha256(&bytes))[..16])
        }
    };
    Ok(dir.join(name))
}

fn unix_ms(t: SystemTime) -> u128 {
    t.duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn written(f: &mut File) -> Option<u128> {
    let mut text = String::new();
    f.seek(SeekFrom::Start(0)).ok()?;
    f.take(64).read_to_string(&mut text).ok()?;
    text.trim().parse().ok()
}

pub fn claim(home: &Path, session: &str, of: ClaimOf, now: SystemTime) -> io::Result<Claim> {
    let dir = claims_dir(home);
    fs::create_dir_all(&dir)?;
    let path = claim_path(&dir, session, of)?;
    let mut f = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&path)?;
    f.lock()?;
    let now_ms = unix_ms(now);
    if let Some(then) = written(&mut f) {
        if now_ms.abs_diff(then) < CLAIM_WINDOW.as_millis() {
            return Ok(Claim::Taken);
        }
    }
    f.set_len(0)?;
    f.seek(SeekFrom::Start(0))?;
    f.write_all(now_ms.to_string().as_bytes())?;
    Ok(Claim::New)
}

pub fn claim_once(home: &Path, name: &str, now: SystemTime) -> io::Result<Claim> {
    let dir = claims_dir(home);
    fs::create_dir_all(&dir)?;
    let path = dir.join(crate::adapters::dsh::id_part(name));
    match OpenOptions::new().write(true).create_new(true).open(&path) {
        Ok(mut f) => {
            f.write_all(unix_ms(now).to_string().as_bytes())?;
            Ok(Claim::New)
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(Claim::Taken),
        Err(e) => Err(e),
    }
}

pub fn claimed_once(home: &Path, name: &str) -> bool {
    claims_dir(home)
        .join(crate::adapters::dsh::id_part(name))
        .exists()
}

pub(crate) fn age(now: SystemTime, t: SystemTime) -> Option<Duration> {
    now.duration_since(t).ok()
}

fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

pub(crate) fn month_end(year: i32, month: u8) -> Option<SystemTime> {
    let (y, m) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    let start = Date::from_calendar_date(y, Month::try_from(m).ok()?, 1).ok()?;
    let at = start.midnight().assume_utc();
    let secs = u64::try_from(at.unix_timestamp()).ok()?;
    Some(SystemTime::UNIX_EPOCH + Duration::from_secs(secs))
}

pub fn sweep(home: &Path, now: SystemTime) {
    crate::context::topic::sweep(home, now);
    crate::chips::sweep(home, now);
    crate::skills::sweep(home, now);
    crate::person_log::sweep(home, now);
    crate::lessons::remember::sweep_log(home, OffsetDateTime::from(now));
    sweep_claims(&claims_dir(home), now);
    crate::guard::prune_counts(home);
    for ((y, m), path) in months(home) {
        let old = month_end(y, m)
            .and_then(|end| age(now, end))
            .is_some_and(|a| a > LOG_KEEP);
        if old {
            let _ = fs::remove_file(path);
        }
    }
    let legacy = legacy_path(home);
    if modified(&legacy)
        .and_then(|t| age(now, t))
        .is_some_and(|a| a > LOG_KEEP)
    {
        let _ = fs::remove_file(legacy);
    }
}

fn sweep_claims(dir: &Path, now: SystemTime) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let now_ms = unix_ms(now);
    for e in entries.flatten() {
        let path = e.path();
        if e.file_name() == KEY_FILE || !e.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        let stale = modified(&path)
            .and_then(|t| age(now, t))
            .is_some_and(|a| a > CLAIM_KEEP);
        if !stale {
            continue;
        }
        let Ok(mut f) = OpenOptions::new().read(true).write(true).open(&path) else {
            continue;
        };
        if f.lock().is_err() {
            continue;
        }
        let still =
            written(&mut f).is_none_or(|then| now_ms.saturating_sub(then) > CLAIM_KEEP.as_millis());
        if still {
            let _ = fs::remove_file(&path);
        }
    }
}

#[cfg(test)]
mod tests;
