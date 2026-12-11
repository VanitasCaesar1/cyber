//! The hook log and the start claims (`docs/designs/coverage.md`, "The
//! hook log" and "One block per session start").
//!
//! Every hook run appends one JSON line to
//! `$CYBER_HOME/logs/hooks-<yyyy-mm>.jsonl`, the month taken from the
//! line's `at` in UTC. A line holds the session's id, agent and profile,
//! the event, the scope's kind, the outcome and what was given (rule ids
//! and note paths), never a folder, a remote or any text from the session.
//! It replaces `logs/injections.jsonl`, which is still read and is deleted
//! by [`sweep`] 105 weeks after its last write.
//!
//! A claim (`hook-state/claims/`) keeps two copies of the hook that answer
//! the same start, or the same prompt, from both printing: the first takes
//! it, and the other sees a time less than [`CLAIM_WINDOW`] old.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead as _, BufReader, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use time::{Date, Month, OffsetDateTime, UtcOffset};

use crate::util::{hex, sha256};

/// The line format's version; raised only when a field's meaning changes.
pub const VERSION: u32 = 1;
/// The longest line, its newline included.
pub const MAX_LINE: usize = 4096;
/// How long a claim stands: a second copy of the hook within this time of
/// the first prints nothing.
pub const CLAIM_WINDOW: Duration = Duration::from_secs(10);
/// Claims older than this are swept.
pub const CLAIM_KEEP: Duration = Duration::from_secs(86_400);
/// Log months that ended longer ago than this are swept, and so is an
/// `injections.jsonl` last written longer ago: `cyber stats repeats`
/// reads up to 104 weeks plus the week it adds.
pub const LOG_KEEP: Duration = Duration::from_secs(105 * 7 * 86_400);

/// A string enum that keeps a value from a newer cyber as `Unknown`, with
/// the raw text, and writes it back unchanged.
macro_rules! open_enum {
    ($(#[$m:meta])* $name:ident { $($(#[$vm:meta])* $v:ident = $s:literal,)+ }) => {
        $(#[$m])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub enum $name {
            $($(#[$vm])* $v,)+
            /// A value from a newer cyber, kept as written.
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
    /// What the hook was asked for.
    Event {
        Start = "start",
        RulesOnly = "rules-only",
        Prompt = "prompt",
        Topic = "topic",
        SessionEnd = "session-end",
    }
}

open_enum! {
    /// How the run ended.
    Outcome {
        /// It printed a block.
        Delivered = "delivered",
        /// There was nothing in scope to give.
        Empty = "empty",
        Skipped = "skipped",
        Error = "error",
        /// The home's `format.json` is newer than this engine.
        EngineTooOld = "engine-too-old",
    }
}

open_enum! {
    /// Why a run was skipped or failed; never the error's message.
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
    /// Where the session's id came from.
    IdSource {
        /// The agent's `session_id`.
        Input = "input",
        /// Cursor's fallback.
        ConversationId = "conversation_id",
        /// Neither: a random id, which joins nothing.
        Generated = "generated",
    }
}

open_enum! {
    /// How a chip reached the session, or why it didn't
    /// (`docs/designs/chips.md`). An ask is counted from the session index,
    /// not logged.
    ChipVia {
        /// The first line of a prompt named it.
        Named = "named",
        /// The session's default chip, its first prompt naming none.
        Default = "default",
        /// The Scorecard's holdout withheld the default chip, whose name
        /// the line's `chip` carries (`docs/designs/scorecard.md`).
        HeldOut = "held-out",
        /// Re-added at compaction or resume.
        Restored = "restored",
        /// A prompt named a different chip after one was loaded.
        Refused = "refused",
        /// The named chip is larger than the cap.
        OverCap = "over-cap",
        /// The named chip isn't a regular file, is empty, or isn't UTF-8.
        Unreadable = "unreadable",
        /// No chip has that name.
        NoSuchChip = "no-such-chip",
    }
}

open_enum! {
    /// The arm the Scorecard's holdout drew a default pick into
    /// (`docs/designs/scorecard.md`).
    LoggedArm {
        /// The default chip was delivered.
        Chip = "chip",
        /// The base and a note, in the chip's place.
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
    /// The kind of scope a run resolved to.
    ScopeKind {
        Repository = "repository",
        Workspace = "workspace",
        Person = "person",
    }
}

/// The scope a line records: its kind only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoggedScope {
    pub kind: ScopeKind,
}

/// One hook run, as a line of the log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookRun {
    pub v: u32,
    #[serde(with = "at_ms")]
    pub at: OffsetDateTime,
    /// `claude-code`, `codex`, `gemini`, `cursor`, `opencode`, `dsh`.
    pub agent: String,
    #[serde(default)]
    pub profile: Option<String>,
    pub session: String,
    pub id_source: IdSource,
    pub event: Event,
    /// The input's `source` as the agent sent it.
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub scope: Option<LoggedScope>,
    pub outcome: Outcome,
    #[serde(default)]
    pub why: Option<Why>,
    /// The ids of the rules given.
    #[serde(default)]
    pub rules: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub held: Vec<String>,
    /// The paths of the notes given, relative to the notes folder.
    #[serde(default)]
    pub notes: Vec<PathBuf>,
    /// Set when `rules` or `notes` were cut to keep the line within
    /// [`MAX_LINE`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
    #[serde(default)]
    pub bytes: usize,
    #[serde(default)]
    pub ms: u64,
    /// The name of an existing chip the run delivered, restored, refused
    /// or found unusable. Left out of the line when unset, so a line
    /// without chips is as it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chip: Option<String>,
    /// What happened to the chip; never the prompt or a name that isn't a
    /// chip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chip_via: Option<ChipVia>,
    /// The arm the session was drawn into: on the line where it was drawn
    /// and on every restore line of a session that has one. Left out when
    /// unset, so a line without an arm is as it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arm: Option<LoggedArm>,
}

impl HookRun {
    /// A run of `event` by `agent` in `session` at `at`, with every other
    /// field empty and the outcome `delivered`.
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
        }
    }
}

/// `at` in RFC 3339, UTC, with milliseconds; any RFC 3339 time reads.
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

/// `$CYBER_HOME/logs/`.
pub fn logs_dir(home: &Path) -> PathBuf {
    home.join("logs")
}

/// The month's log: `logs/hooks-<yyyy-mm>.jsonl`, the month of `at` in UTC.
pub fn month_path(home: &Path, at: OffsetDateTime) -> PathBuf {
    let at = at.to_offset(UtcOffset::UTC);
    logs_dir(home).join(format!(
        "hooks-{:04}-{:02}.jsonl",
        at.year(),
        u8::from(at.month())
    ))
}

/// The delivery log cyber wrote before the hook log; read, never written.
pub fn legacy_path(home: &Path) -> PathBuf {
    logs_dir(home).join("injections.jsonl")
}

/// The line `run` is written as, newline included: within [`MAX_LINE`],
/// dropping the last rules, held ids and notes (and setting `cut`) until it fits.
/// `None` when even an empty list doesn't fit.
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

/// Appends `run` to its month's log in one `write_all`. `create_logs`
/// says whether `logs/` may be created; only a run with no `config.toml`
/// passes false, so a hook left behind never makes a home. Every error is
/// swallowed: the hook's output never depends on the log.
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

/// A line of `injections.jsonl`, the log before this one.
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
        // The plugin logged itself as `plugin`; it is Claude Code.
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

/// The event of a line, read without the rest of it.
#[derive(Deserialize)]
struct EventOnly<'a> {
    #[serde(borrow)]
    event: std::borrow::Cow<'a, str>,
}

fn wanted(line: &str, events: &[Event]) -> bool {
    serde_json::from_str::<EventOnly>(line)
        .is_ok_and(|e| events.iter().any(|w| w.as_str() == e.event))
}

/// The months with a log file, oldest first, with their paths.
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

/// `(year, month)` of a file named `hooks-<yyyy-mm>.jsonl`.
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

/// The runs of `events` in the months from `since`'s on, then the lines of
/// the old `injections.jsonl` (as `delivered` runs, its `plugin` agent as
/// `claude-code`). A line whose event isn't asked for is skipped before it
/// is read in full, and a line that doesn't read is skipped. Lines are not
/// filtered by time within a month: callers keep their own window.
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

/// The time of the first line in the monthly files alone: the moment cyber
/// began logging hook runs. The old `injections.jsonl` never counts, since
/// it holds only deliveries, so the coverage window must not open on it.
pub fn first_monthly_line_at(home: &Path) -> Option<OffsetDateTime> {
    months(home).iter().find_map(|(_, p)| first_at(p))
}

/// The time of the first line of `path` that reads.
fn first_at(path: &Path) -> Option<OffsetDateTime> {
    #[derive(Deserialize)]
    struct At {
        #[serde(with = "time::serde::rfc3339")]
        at: OffsetDateTime,
    }
    // Stops at the first line that reads, or the first unreadable one.
    BufReader::new(File::open(path).ok()?)
        .lines()
        .map_while(Result::ok)
        .find_map(|l| serde_json::from_str::<At>(&l).ok())
        .map(|a| a.at)
}

/// `hook-state/claims/`.
pub fn claims_dir(home: &Path) -> PathBuf {
    crate::context::topic::dir(home).join("claims")
}

/// The per-home key a prompt claim's hash starts with; never swept.
const KEY_FILE: &str = "key";

/// The fixed token a start's `source` gives in a claim's name: the five
/// sources cyber knows stand for themselves, anything else (or none) is
/// `other`. The agent's text never reaches a file name.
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

/// What a claim is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaimOf<'a> {
    /// A start, by its [`source_token`].
    Start(&'static str),
    /// A prompt, by its text.
    Prompt(&'a str),
}

/// What taking a claim found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Claim {
    /// This run took it, and goes on.
    New,
    /// Another run took it within [`CLAIM_WINDOW`].
    Taken,
}

/// The home's claim key: 32 random bytes in `claims/key`, made when
/// missing. Of two runs racing to make it, the loser reads the winner's.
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
            // The winner may not have written yet; wait for its bytes.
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

/// The claim file of `of` in `session`: `<id>.start-<token>`, or
/// `<id>.prompt-<hash>` with the first 16 hex digits of the SHA-256 of the
/// home's key followed by the prompt.
fn claim_path(dir: &Path, session: &str, of: ClaimOf) -> io::Result<PathBuf> {
    let id = crate::adapters::dsh::id_part(session);
    let name = match of {
        ClaimOf::Start(token) => format!("{id}.start-{token}"),
        ClaimOf::Prompt(text) => {
            let mut bytes = key(dir)?;
            bytes.extend_from_slice(text.as_bytes());
            format!("{id}.prompt-{}", &hex(&sha256(&bytes))[..16])
        }
    };
    Ok(dir.join(name))
}

/// Unix milliseconds of `t`; 0 before the epoch.
fn unix_ms(t: SystemTime) -> u128 {
    t.duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// The time written in a locked claim, Unix milliseconds as text.
fn written(f: &mut File) -> Option<u128> {
    let mut text = String::new();
    f.seek(SeekFrom::Start(0)).ok()?;
    f.take(64).read_to_string(&mut text).ok()?;
    text.trim().parse().ok()
}

/// Takes the claim of `of` in `session`, under the file's own lock: `Taken`
/// when the time written in it is within [`CLAIM_WINDOW`] of `now`, else
/// the time is replaced by `now` and the claim is `New`. One path serves a
/// fresh claim and a stale one, and no step renames a file.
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

/// How long ago `t` was, if it was.
pub(crate) fn age(now: SystemTime, t: SystemTime) -> Option<Duration> {
    now.duration_since(t).ok()
}

fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// The first moment after `(year, month)`, in UTC.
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

/// The hook's one sweep, run by every start: the topic state not changed
/// for 14 days, the chip state not changed for 90, claims over a day old (never the key), log months that
/// ended more than 105 weeks ago, an `injections.jsonl` last written
/// more than 105 weeks ago and the guard's call counts over 14 days old. Errors are ignored: this runs inside a hook.
pub fn sweep(home: &Path, now: SystemTime) {
    crate::context::topic::sweep(home, now);
    crate::chips::sweep(home, now);
    crate::skills::sweep(home, now);
    crate::person_log::sweep(home, now);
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

/// Deletes claims over a day old. A claim whose modification time says so
/// is unlinked only under its own lock, after the time inside it is read
/// again and is still over a day old, so a claim another run just renewed
/// stays.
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
