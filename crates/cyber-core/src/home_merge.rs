use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs::{self, TryLockError};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use ulid::Ulid;

use crate::config::{self, Config, HOME_FORMAT};
use crate::error::{Error, Result};
use crate::hooks::AgentDirs;
use crate::lessons::{self, Lesson, RuleScope, Status};
use crate::packs::escape;

const SOURCE: &str = "source";
const TARGET: &str = "target";
const MARGIN_PERCENT: u64 = 10;
const ROW_OVERHEAD: u64 = 1024;
const MANIFEST_BYTES: u64 = 64 * 1024;
const RULE_SHOWN: usize = 160;
const LOCKS: [&str; 2] = ["ingest.lock", "home.lock"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LessonCopy {
    pub id: String,
    pub scope: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Duplicate {
    pub winner: String,
    pub loser: String,
    pub winner_home: String,
    pub loser_home: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conflict {
    pub kept: String,
    pub other: String,
    pub status: String,
    pub command: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Widened {
    pub lesson: String,
    pub rule: String,
    pub kind: String,
    pub command: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KeptLine {
    pub receipt: String,
    pub action: String,
    pub lesson: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Named {
    pub name: String,
    pub action: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Setting {
    pub key: String,
    pub action: String,
    pub value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionCopy {
    pub id: String,
    pub transcript: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotMerged {
    pub item: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StillPointing {
    pub kind: String,
    pub file: String,
    pub at: String,
    pub command: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Space {
    pub needed: u64,
    pub free: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub source: String,
    pub target: String,
    pub lessons_copied: Vec<LessonCopy>,
    pub duplicates: Vec<Duplicate>,
    pub conflicts: Vec<Conflict>,
    pub widened: Vec<Widened>,
    pub kept_log_lines: Vec<KeptLine>,
    pub guard_rules: Vec<String>,
    pub chips: Vec<Named>,
    pub loadouts: Vec<Named>,
    pub instincts: Vec<Named>,
    pub settings: Vec<Setting>,
    pub sessions_copied: Vec<SessionCopy>,
    pub not_merged: Vec<NotMerged>,
    pub still_pointing: Vec<StillPointing>,
    pub hook_scan_partial: bool,
    pub space: Space,
    pub notes: Vec<String>,
    #[serde(skip)]
    pub sessions_gone: usize,
}

struct Homes {
    source: PathBuf,
    target: PathBuf,
    source_cfg: Config,
    target_cfg: Config,
}

pub fn plan(source: &Path, target: &Path) -> Result<Plan> {
    plan_with(source, target, &AgentDirs::from_env())
}

pub fn plan_with(source: &Path, target: &Path, dirs: &AgentDirs) -> Result<Plan> {
    let homes = check(source, target)?;
    let mut plan = Plan {
        source: homes.source.display().to_string(),
        target: homes.target.display().to_string(),
        lessons_copied: Vec::new(),
        duplicates: Vec::new(),
        conflicts: Vec::new(),
        widened: Vec::new(),
        kept_log_lines: Vec::new(),
        guard_rules: Vec::new(),
        chips: Vec::new(),
        loadouts: Vec::new(),
        instincts: Vec::new(),
        settings: Vec::new(),
        sessions_copied: Vec::new(),
        not_merged: Vec::new(),
        still_pointing: Vec::new(),
        hook_scan_partial: false,
        space: Space {
            needed: 0,
            free: None,
        },
        notes: Vec::new(),
        sessions_gone: 0,
    };
    let mut bytes = Bytes::default();
    plan_lessons(&homes, &mut plan, &mut bytes)?;
    plan_kept_log(&homes, &mut plan, &mut bytes);
    plan_guard(&homes, &mut plan, &mut bytes)?;
    plan_named(&homes, &mut plan, &mut bytes);
    plan_settings(&homes, &mut plan, &mut bytes)?;
    plan_sessions(&homes, &mut plan, &mut bytes)?;
    plan_not_merged(&homes, &mut plan);
    plan_notes(&homes, &mut plan);
    plan_still_pointing(&homes, dirs, &mut plan);
    plan.space = Space {
        needed: bytes.needed(),
        free: crate::full_guard::free_bytes(&homes.target),
    };
    if let Some(free) = plan.space.free {
        if let Some(refusal) = space_refusal(plan.space.needed, free, &homes.target) {
            return Err(Error::Refused(refusal));
        }
    }
    Ok(plan)
}

pub fn space_refusal(needed: u64, free: u64, target: &Path) -> Option<String> {
    (free < needed).then(|| {
        format!(
            "{} has {} MiB free and the merge needs about {} MiB there (the files it replaces, \
             the files it adds, the index rows it copies and 10% more). Nothing was changed. \
             Free some space and run it again.",
            escape(&target.display().to_string()),
            free / (1024 * 1024),
            needed.div_ceil(1024 * 1024),
        )
    })
}

#[derive(Default)]
struct Bytes {
    replaced: u64,
    created: u64,
    appended: u64,
    rows: u64,
}

impl Bytes {
    fn needed(&self) -> u64 {
        let base = self
            .replaced
            .saturating_add(self.created)
            .saturating_add(self.appended)
            .saturating_add(self.rows.saturating_mul(2))
            .saturating_add(MANIFEST_BYTES);
        base.saturating_add(base / 100 * MARGIN_PERCENT)
    }
}

fn refuse(message: impl Into<String>) -> Error {
    Error::Refused(message.into())
}

fn shown(path: &Path) -> String {
    escape(&path.display().to_string())
}

fn same_folder(a: &Path, b: &Path) -> bool {
    a == b
        || matches!(
            (fs::canonicalize(a), fs::canonicalize(b)),
            (Ok(x), Ok(y)) if x == y
        )
}

fn file_len(path: &Path) -> u64 {
    fs::metadata(path).map_or(0, |m| m.len())
}

fn check(source: &Path, target: &Path) -> Result<Homes> {
    let canon = |path: &Path, what: &str| {
        fs::canonicalize(path).map_err(|e| {
            refuse(format!(
                "cannot read the {what} home {}: {e}. Nothing was changed.",
                shown(path)
            ))
        })
    };
    let source = canon(source, SOURCE)?;
    let target = canon(target, TARGET)?;
    if source == target {
        return Err(refuse(format!(
            "{} is the target home itself; name the other home. Nothing was changed.",
            shown(&source)
        )));
    }
    if source.starts_with(&target) || target.starts_with(&source) {
        return Err(refuse(format!(
            "{} and {} are inside one another; a merge needs two separate homes. Nothing was changed.",
            shown(&source),
            shown(&target)
        )));
    }
    for (home, what) in [(&source, SOURCE), (&target, TARGET)] {
        if let Err(e) = fs::read_dir(home) {
            return Err(refuse(format!(
                "cannot read the {what} home {}: {e}. Nothing was changed.",
                shown(home)
            )));
        }
    }
    if !source.join("config.toml").is_file() {
        return Err(refuse(format!(
            "{} has no config.toml, so it is not a home. Nothing was changed.",
            shown(&source)
        )));
    }
    let source_cfg = Config::load_quiet_in(&source)
        .map_err(|e| refuse(format!("cannot read the source home's config.toml: {e}")))?;
    let target_cfg = Config::load_quiet_in(&target)
        .map_err(|e| refuse(format!("cannot read the target home's config.toml: {e}")))?;
    let format = config::home_format(&source);
    if format.format > HOME_FORMAT {
        return Err(refuse(format!(
            "{} is home format {}, newer than this cyber reads ({HOME_FORMAT}). \
             Use the newer cyber for it. Nothing was changed.",
            shown(&source),
            format.format
        )));
    }
    check_workspace_ids(&source_cfg, &target_cfg)?;
    check_source_index(&source)?;
    for file in LOCKS {
        if lock_held(&target, file)? {
            return Err(refuse(format!(
                "{} holds {file}: an ingest, a nightly pass or another merge is running. \
                 Wait for it to finish and run this again. Nothing was changed.",
                shown(&target)
            )));
        }
    }
    Ok(Homes {
        source,
        target,
        source_cfg,
        target_cfg,
    })
}

fn lock_held(home: &Path, name: &str) -> Result<bool> {
    let path = home.join(name);
    let file = match fs::File::open(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(Error::io_at(&path, e)),
    };
    match file.try_lock() {
        Ok(()) => {
            let _ = file.unlock();
            Ok(false)
        }
        Err(TryLockError::WouldBlock) => Ok(true),
        Err(TryLockError::Error(e)) => Err(Error::io_at(&path, e)),
    }
}

fn check_workspace_ids(source: &Config, target: &Config) -> Result<()> {
    for entry in &source.workspaces {
        let Some(id) = config::workspace_id_of(&entry.path) else {
            continue;
        };
        for other in &target.workspaces {
            if same_folder(&other.path, &entry.path) {
                continue;
            }
            if config::workspace_id_of(&other.path).as_deref() == Some(id.as_str()) {
                return Err(refuse(format!(
                    "{} and {} share workspace_id {id}; a note rule names its workspace by that id, \
                     so a merge could not tell them apart. Give one of them a new workspace_id in \
                     its .cyber/cyber.toml. Nothing was changed.",
                    shown(&other.path),
                    shown(&entry.path)
                )));
            }
        }
    }
    Ok(())
}

fn open_index(home: &Path) -> Result<Option<Connection>> {
    let path = home.join(crate::index::FILE_NAME);
    if !path.is_file() {
        return Ok(None);
    }
    let uri = format!("file:{}?mode=ro", crate::full_guard::uri_escape(&path));
    let conn = Connection::open_with_flags(
        &uri,
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| {
        refuse(format!(
            "cannot read the index in {}: {e}. Nothing was changed.",
            shown(home)
        ))
    })?;
    conn.busy_timeout(std::time::Duration::from_millis(5000))
        .map_err(Error::Sqlite)?;
    Ok(Some(conn))
}

fn check_source_index(source: &Path) -> Result<()> {
    let Some(conn) = open_index(source)? else {
        return Ok(());
    };
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(Error::Sqlite)?;
    if version != crate::index::FORMAT_VERSION {
        return Err(refuse(format!(
            "the index in {} is schema version {version}, and this cyber reads {}. \
             Run `cyber ingest` with CYBER_HOME={} first, which upgrades an older index \
             (that step writes the source). Nothing was changed.",
            shown(source),
            crate::index::FORMAT_VERSION,
            shown(source)
        )));
    }
    Ok(())
}

fn key_workspace(cfg: &Config) -> Option<String> {
    cfg.workspaces
        .iter()
        .find(|e| e.from_key)
        .map(|e| crate::accept::key_at(&e.path))
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ScopeKey {
    Person,
    Repository(String),
    Note(Option<String>),
}

fn scope_key(l: &Lesson, key_ws: &Option<String>) -> Option<ScopeKey> {
    Some(match l.rule_scope()? {
        RuleScope::Person => ScopeKey::Person,
        RuleScope::Repository(k) => ScopeKey::Repository(k),
        RuleScope::Note(Some(id)) => ScopeKey::Note(Some(id)),
        RuleScope::Note(None) => ScopeKey::Note(key_ws.clone()),
    })
}

fn scope_name(l: &Lesson) -> String {
    match l.rule_scope() {
        Some(RuleScope::Person) => "person".to_owned(),
        Some(RuleScope::Repository(k)) => format!("repository:{k}"),
        Some(RuleScope::Note(_)) => "note".to_owned(),
        None => "unknown".to_owned(),
    }
}

fn class(status: &Status) -> u8 {
    match status {
        Status::Kept => 3,
        Status::Dismissed | Status::Declined | Status::Rejected | Status::Retired => 2,
        Status::Pending => 1,
        Status::Unknown(_) => 0,
    }
}

fn decided(status: &Status) -> bool {
    class(status) == 2
}

fn is_duplicate(a: &Lesson, b: &Lesson) -> bool {
    let (ra, rb) = (
        lessons::normalised_rule(&a.rule),
        lessons::normalised_rule(&b.rule),
    );
    if ra.is_empty() && rb.is_empty() {
        return a.kind == b.kind && a.key == b.key;
    }
    !ra.is_empty() && ra == rb
}

struct Loaded {
    lessons: Vec<(Lesson, u64)>,
    unreadable: Vec<(PathBuf, String)>,
}

fn load_lessons(home: &Path) -> Result<Loaded> {
    let mut out = Loaded {
        lessons: Vec::new(),
        unreadable: Vec::new(),
    };
    for path in crate::util::json_files(&lessons::dir(home))? {
        match Lesson::load(&path) {
            Ok(l) => out.lessons.push((l, file_len(&path))),
            Err(e) => out.unreadable.push((path, e.to_string())),
        }
    }
    out.lessons.sort_by_key(|(l, _)| l.id);
    Ok(out)
}

fn plan_lessons(homes: &Homes, plan: &mut Plan, bytes: &mut Bytes) -> Result<()> {
    let source = load_lessons(&homes.source)?;
    let target = load_lessons(&homes.target)?;
    for (path, why) in &source.unreadable {
        plan.not_merged.push(NotMerged {
            item: relative(&homes.source, path),
            reason: format!("a lesson file that cannot be read: {}", escape(why)),
        });
    }
    let source_ws = key_workspace(&homes.source_cfg);
    let target_ws = key_workspace(&homes.target_cfg);
    let target_has_none = homes.target_cfg.workspaces.is_empty();
    let target_ids: HashSet<Ulid> = target.lessons.iter().map(|(l, _)| l.id).collect();
    let mut losers: HashSet<Ulid> = HashSet::new();
    let mut widened_ids: BTreeSet<Ulid> = BTreeSet::new();
    let mut widened: Vec<(Ulid, String)> = Vec::new();
    for (s, size) in &source.lessons {
        if target_ids.contains(&s.id) {
            continue;
        }
        let key = scope_key(s, &source_ws);
        let mut matches: Vec<&(Lesson, u64)> = match &key {
            None => Vec::new(),
            Some(k) => target
                .lessons
                .iter()
                .filter(|(t, _)| !losers.contains(&t.id))
                .filter(|(t, _)| scope_key(t, &target_ws).as_ref() == Some(k))
                .filter(|(t, _)| is_duplicate(s, t))
                .collect(),
        };
        matches.sort_by(|a, b| {
            class(&b.0.status)
                .cmp(&class(&a.0.status))
                .then(a.0.id.cmp(&b.0.id))
        });
        let mut status = s.status.as_str().to_owned();
        let mut copied_as_loser = false;
        if let Some((t, t_size)) = matches.first().copied() {
            let (cs, ct) = (class(&s.status), class(&t.status));
            if cs > ct {
                losers.insert(t.id);
                bytes.replaced += t_size;
                plan.duplicates.push(Duplicate {
                    winner: s.id.to_string(),
                    loser: t.id.to_string(),
                    winner_home: SOURCE.to_owned(),
                    loser_home: TARGET.to_owned(),
                });
                if s.status == Status::Kept && decided(&t.status) {
                    plan.conflicts.push(Conflict {
                        kept: s.id.to_string(),
                        other: t.id.to_string(),
                        status: t.status.as_str().to_owned(),
                        command: format!("cyber undo {}", s.id),
                    });
                }
            } else {
                copied_as_loser = true;
                status = Status::Dismissed.as_str().to_owned();
                plan.duplicates.push(Duplicate {
                    winner: t.id.to_string(),
                    loser: s.id.to_string(),
                    winner_home: TARGET.to_owned(),
                    loser_home: SOURCE.to_owned(),
                });
                if t.status == Status::Kept && decided(&s.status) {
                    plan.conflicts.push(Conflict {
                        kept: t.id.to_string(),
                        other: s.id.to_string(),
                        status: s.status.as_str().to_owned(),
                        command: format!("cyber undo {}", t.id),
                    });
                }
            }
        }
        let workspace = match s.rule_scope() {
            Some(RuleScope::Note(None)) if !target_has_none => source_ws.clone(),
            _ => None,
        };
        plan.lessons_copied.push(LessonCopy {
            id: s.id.to_string(),
            scope: scope_name(s),
            status,
            workspace,
        });
        bytes.created += size;
        if !copied_as_loser
            && s.status == Status::Kept
            && s.links.superseded_by.is_none()
            && !s.rule.trim().is_empty()
            && s.rule_scope() == Some(RuleScope::Person)
        {
            widened_ids.insert(s.id);
            widened.push((s.id, s.rule.clone()));
        }
    }
    for (id, rule) in widened {
        plan.widened.push(Widened {
            lesson: id.to_string(),
            rule: crate::util::one_line(&rule, RULE_SHOWN),
            kind: "rule".to_owned(),
            command: format!("cyber undo {id}"),
        });
    }
    plan_widened_guard(homes, plan, &widened_ids);
    Ok(())
}

fn guard_rules_of(text: &str) -> std::result::Result<Vec<toml::Table>, String> {
    let table: toml::Table = toml::from_str(text).map_err(|e| e.to_string())?;
    Ok(match table.get("rule") {
        Some(toml::Value::Array(items)) => {
            items.iter().filter_map(|v| v.as_table().cloned()).collect()
        }
        _ => Vec::new(),
    })
}

fn lesson_in_name(name: &str) -> Option<Ulid> {
    let start = name.rfind("[L-")? + 3;
    let end = name[start..].find(']')? + start;
    name[start..end].parse().ok()
}

fn plan_widened_guard(homes: &Homes, plan: &mut Plan, widened: &BTreeSet<Ulid>) {
    let Ok(text) = fs::read_to_string(crate::guard::machine_path(&homes.source)) else {
        return;
    };
    let Ok(rules) = guard_rules_of(&text) else {
        return;
    };
    for rule in rules {
        let Some(name) = rule.get("name").and_then(toml::Value::as_str) else {
            continue;
        };
        let Some(id) = lesson_in_name(name) else {
            continue;
        };
        if !widened.contains(&id) {
            continue;
        }
        let shown = rule
            .get("rule")
            .and_then(toml::Value::as_str)
            .unwrap_or(name);
        plan.widened.push(Widened {
            lesson: id.to_string(),
            rule: crate::util::one_line(shown, RULE_SHOWN),
            kind: "guard".to_owned(),
            command: format!("cyber undo {id}"),
        });
    }
}

fn kept_lines(path: &Path) -> (Vec<KeptLine>, usize) {
    let Ok(text) = fs::read_to_string(path) else {
        return (Vec::new(), 0);
    };
    let mut out = Vec::new();
    let mut bad = 0;
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let parsed = serde_json::from_str::<serde_json::Value>(line)
            .ok()
            .and_then(|v| {
                let get = |k: &str| {
                    v.get(k)
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_owned)
                };
                Some(KeptLine {
                    receipt: get("receipt")?,
                    action: get("action")?,
                    lesson: get("lesson")?,
                })
            });
        match parsed {
            Some(l) => out.push(l),
            None => bad += 1,
        }
    }
    (out, bad)
}

fn plan_kept_log(homes: &Homes, plan: &mut Plan, bytes: &mut Bytes) {
    let (source, bad) = kept_lines(&lessons::kept_log(&homes.source));
    let (target, _) = kept_lines(&lessons::kept_log(&homes.target));
    if bad > 0 {
        plan.not_merged.push(NotMerged {
            item: "lessons/kept.jsonl".to_owned(),
            reason: format!("{bad} line(s) the merge cannot read, left in the source"),
        });
    }
    let have: HashSet<&KeptLine> = target.iter().collect();
    let mut seen: HashSet<KeptLine> = HashSet::new();
    for line in &source {
        if have.contains(line) || !seen.insert(line.clone()) {
            continue;
        }
        plan.kept_log_lines.push(line.clone());
    }
    if let Ok(text) = fs::read_to_string(lessons::kept_log(&homes.source)) {
        let wanted: HashSet<(String, String, String)> = plan
            .kept_log_lines
            .iter()
            .map(|l| (l.receipt.clone(), l.action.clone(), l.lesson.clone()))
            .collect();
        for line in text.lines() {
            let hit = serde_json::from_str::<serde_json::Value>(line)
                .ok()
                .is_some_and(|v| {
                    let get = |k: &str| v.get(k).and_then(serde_json::Value::as_str).unwrap_or("");
                    wanted.contains(&(
                        get("receipt").to_owned(),
                        get("action").to_owned(),
                        get("lesson").to_owned(),
                    ))
                });
            if hit {
                bytes.appended += line.len() as u64 + 1;
            }
        }
    }
}

fn plan_guard(homes: &Homes, plan: &mut Plan, bytes: &mut Bytes) -> Result<()> {
    let source_path = crate::guard::machine_path(&homes.source);
    let Ok(source_text) = fs::read_to_string(&source_path) else {
        return Ok(());
    };
    let source_rules = match guard_rules_of(&source_text) {
        Ok(r) => r,
        Err(why) => {
            plan.not_merged.push(NotMerged {
                item: "guard/machine.toml".to_owned(),
                reason: format!("cannot be read: {}", escape(&why)),
            });
            return Ok(());
        }
    };
    let target_path = crate::guard::machine_path(&homes.target);
    let target_text = fs::read_to_string(&target_path).unwrap_or_default();
    let target_rules = guard_rules_of(&target_text).map_err(|why| {
        refuse(format!(
            "the target's guard/machine.toml cannot be read ({}); a merge would append to a file \
             it cannot check. Fix it first. Nothing was changed.",
            escape(&why)
        ))
    })?;
    let have: HashSet<&str> = target_rules
        .iter()
        .filter_map(|r| r.get("name").and_then(toml::Value::as_str))
        .collect();
    let mut seen: HashSet<String> = HashSet::new();
    for rule in &source_rules {
        let Some(name) = rule.get("name").and_then(toml::Value::as_str) else {
            plan.not_merged.push(NotMerged {
                item: "guard/machine.toml".to_owned(),
                reason: "a rule with no name, which the merge cannot compare".to_owned(),
            });
            continue;
        };
        if have.contains(name) || !seen.insert(name.to_owned()) {
            continue;
        }
        plan.guard_rules.push(name.to_owned());
        bytes.appended += crate::guard::rule_table_text(rule).map_or(0, |t| t.len() as u64);
    }
    if !plan.guard_rules.is_empty() {
        bytes.replaced += file_len(&target_path);
    }
    Ok(())
}

fn files_named(dir: &Path, ext: &str, home: &Path, plan: &mut Plan) -> BTreeMap<String, PathBuf> {
    let mut out = BTreeMap::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return out;
    };
    let mut all: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    all.sort();
    for path in all {
        let Some(file) = path.file_name().and_then(|f| f.to_str()) else {
            continue;
        };
        if file.starts_with('.') {
            continue;
        }
        let stem = file
            .strip_suffix(&format!(".{ext}"))
            .filter(|s| crate::chips::name(s).as_deref() == Some(*s));
        match stem {
            Some(stem) if path.is_file() => {
                out.insert(stem.to_owned(), path);
            }
            _ => plan.not_merged.push(NotMerged {
                item: relative(home, &path),
                reason: format!("not a .{ext} file with a valid name; the merge does not know it"),
            }),
        }
    }
    out
}

fn same_bytes(a: &Path, b: &Path) -> bool {
    matches!((fs::read(a), fs::read(b)), (Ok(x), Ok(y)) if x == y)
}

fn named(name: &str, action: &str, reason: &str) -> Named {
    Named {
        name: name.to_owned(),
        action: action.to_owned(),
        reason: reason.to_owned(),
    }
}

fn plan_named(homes: &Homes, plan: &mut Plan, bytes: &mut Bytes) {
    let chips_source = files_named(&crate::chips::dir(&homes.source), "md", &homes.source, plan);
    let chips_target = files_named(&crate::chips::dir(&homes.target), "md", &homes.target, plan);
    for (name, path) in &chips_source {
        let entry = match chips_target.get(name) {
            None => {
                bytes.created += file_len(path);
                named(name, "copied", "the target has no chip of that name")
            }
            Some(other) if same_bytes(path, other) => {
                named(name, "listed", "the target has it with the same content")
            }
            Some(_) => named(
                name,
                "listed",
                "the target has a chip of that name with other content; rename or copy it by hand",
            ),
        };
        plan.chips.push(entry);
    }
    let kinds = [
        crate::loadouts::Kind::Instinct,
        crate::loadouts::Kind::Loadout,
    ];
    let mut found: BTreeMap<(bool, bool), BTreeMap<String, PathBuf>> = BTreeMap::new();
    for (home_is_source, home) in [(true, &homes.source), (false, &homes.target)] {
        for kind in kinds {
            let dir = crate::loadouts::path(home, kind, "x")
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default();
            let files = files_named(&dir, "toml", home, plan);
            found.insert(
                (home_is_source, kind == crate::loadouts::Kind::Loadout),
                files,
            );
        }
    }
    let get =
        |source: bool, loadout: bool| found.get(&(source, loadout)).cloned().unwrap_or_default();
    let (s_instincts, s_loadouts) = (get(true, false), get(true, true));
    let (t_instincts, t_loadouts) = (get(false, false), get(false, true));
    let mut blocked: BTreeSet<String> = BTreeSet::new();
    for (name, path) in &s_instincts {
        let entry = if let Some(other) = t_instincts.get(name) {
            if same_bytes(path, other) {
                named(name, "listed", "the target has it with the same content")
            } else {
                blocked.insert(name.clone());
                named(
                    name,
                    "listed",
                    "the target has an instinct of that name with other content; rename or copy it by hand",
                )
            }
        } else if t_loadouts.contains_key(name) {
            blocked.insert(name.clone());
            named(
                name,
                "listed",
                "the target has a loadout of that name, and the two share one namespace",
            )
        } else {
            bytes.created += file_len(path);
            named(
                name,
                "copied",
                "the target has no instinct or loadout of that name",
            )
        };
        plan.instincts.push(entry);
    }
    for (name, path) in &s_loadouts {
        let entry = if let Some(other) = t_loadouts.get(name) {
            if same_bytes(path, other) {
                named(name, "listed", "the target has it with the same content")
            } else {
                named(
                    name,
                    "listed",
                    "the target has a loadout of that name with other content; rename or copy it by hand",
                )
            }
        } else if t_instincts.contains_key(name) {
            named(
                name,
                "listed",
                "the target has an instinct of that name, and the two share one namespace",
            )
        } else {
            match fs::read_to_string(path)
                .map_err(|e| e.to_string())
                .and_then(|text| {
                    crate::loadouts::parse_loadout(path, name, &text).map_err(|e| e.to_string())
                }) {
                Err(why) => named(name, "listed", &format!("cannot be read: {}", escape(&why))),
                Ok(loadout) => match loadout.instincts.iter().find(|i| blocked.contains(*i)) {
                    Some(i) => named(
                        name,
                        "listed",
                        &format!(
                            "it needs the instinct {}, which the target has with other content",
                            escape(i)
                        ),
                    ),
                    None => {
                        bytes.created += file_len(path);
                        named(
                            name,
                            "copied",
                            "the target has no loadout or instinct of that name",
                        )
                    }
                },
            }
        };
        plan.loadouts.push(entry);
    }
}

fn raw_table(home: &Path) -> toml::Table {
    fs::read_to_string(home.join("config.toml"))
        .ok()
        .and_then(|t| toml::from_str(&t).ok())
        .unwrap_or_default()
}

const HANDLED: [&str; 6] = [
    "workspace",
    "workspaces",
    "transcript_roots",
    "exclude_roots",
    "memory_sources",
    "memory_sources_off",
];

fn setting(key: &str, action: &str, value: &str) -> Setting {
    Setting {
        key: key.to_owned(),
        action: action.to_owned(),
        value: value.to_owned(),
        target: None,
        note: None,
    }
}

fn plan_settings(homes: &Homes, plan: &mut Plan, bytes: &mut Bytes) -> Result<()> {
    let target_cfg = &homes.target_cfg;
    let mut tables = 0;
    let mut added_any = false;
    let format_exists = homes.target.join("format.json").exists();
    for entry in &homes.source_cfg.workspaces {
        let display = entry.path.display().to_string();
        if target_cfg
            .workspaces
            .iter()
            .any(|t| same_folder(&t.path, &entry.path))
        {
            plan.settings.push(Setting {
                note: Some("the target already lists it".to_owned()),
                ..setting("workspace", "covered", &display)
            });
            continue;
        }
        let as_key = target_cfg.workspaces.is_empty() && !added_any;
        if as_key {
            config::add_workspace_entry(&homes.target, &entry.path, false)?;
        }
        added_any = true;
        let mut item = setting(
            if as_key { "workspace" } else { "workspaces" },
            "add",
            &display,
        );
        if !as_key {
            tables += 1;
            if tables == 1 && !format_exists {
                item.note = Some("a [[workspaces]] table makes the home format 2".to_owned());
            }
        }
        plan.settings.push(item);
    }
    for root in &homes.source_cfg.transcript_roots {
        let covered = target_cfg.transcript_roots.contains(root);
        plan.settings.push(setting(
            "transcript_roots",
            if covered { "covered" } else { "add" },
            root,
        ));
    }
    let on_t = &target_cfg.remember.memory_sources;
    let off_t = &target_cfg.remember.memory_sources_off;
    for name in &homes.source_cfg.remember.memory_sources {
        if on_t.contains(name) {
            plan.settings
                .push(setting("memory_sources", "covered", name));
        } else if off_t.contains(name) {
            let mut item = setting("memory_sources", "differs", name);
            item.note = Some("the target has it turned off, and its choice stays".to_owned());
            plan.settings.push(item);
        } else {
            plan.settings.push(setting("memory_sources", "add", name));
        }
    }
    for name in &homes.source_cfg.remember.memory_sources_off {
        if off_t.contains(name) {
            plan.settings
                .push(setting("memory_sources_off", "covered", name));
        } else if on_t.contains(name) {
            let mut item = setting("memory_sources_off", "differs", name);
            item.note = Some("the target has it turned on, and its choice stays".to_owned());
            plan.settings.push(item);
        } else {
            plan.settings
                .push(setting("memory_sources_off", "add", name));
        }
    }
    for root in &homes.source_cfg.exclude_roots {
        if !target_cfg.exclude_roots.contains(root) {
            let mut item = setting("exclude_roots", "listed", root);
            item.note = Some(
                "not added: it could stop the target reading folders it reads today".to_owned(),
            );
            plan.settings.push(item);
        }
    }
    let source_raw = raw_table(&homes.source);
    let target_raw = raw_table(&homes.target);
    for (key, value) in &source_raw {
        if HANDLED.contains(&key.as_str()) {
            continue;
        }
        let theirs = target_raw.get(key);
        if theirs == Some(value) {
            continue;
        }
        let mut item = setting(key, "differs", &value.to_string());
        item.target = theirs.map(toml::Value::to_string);
        item.note = Some("the target's value stays".to_owned());
        plan.settings.push(item);
    }
    if plan.settings.iter().any(|s| s.action == "add") {
        bytes.replaced += file_len(&homes.target.join("config.toml"));
    }
    Ok(())
}

fn transcript_exists(stored: &str) -> bool {
    Path::new(stored).exists()
        || stored
            .rsplit_once('#')
            .is_some_and(|(file, _)| Path::new(file).is_file())
}

fn plan_sessions(homes: &Homes, plan: &mut Plan, bytes: &mut Bytes) -> Result<()> {
    let Some(source) = open_index(&homes.source)? else {
        return Ok(());
    };
    source.execute_batch("BEGIN").map_err(Error::Sqlite)?;
    let result = sessions_in(&source, homes, plan, bytes);
    let _ = source.execute_batch("COMMIT");
    result
}

fn sessions_in(
    source: &Connection,
    homes: &Homes,
    plan: &mut Plan,
    bytes: &mut Bytes,
) -> Result<()> {
    let mut by_path: BTreeMap<String, String> = BTreeMap::new();
    let mut ids: HashSet<String> = HashSet::new();
    if let Some(target) = open_index(&homes.target)? {
        let mut stmt = target
            .prepare("SELECT id, transcript_path FROM sessions")
            .map_err(Error::Sqlite)?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(Error::Sqlite)?;
        for row in rows {
            let (id, path) = row.map_err(Error::Sqlite)?;
            by_path.insert(path, id.clone());
            ids.insert(id);
        }
    }
    let excluded: Vec<PathBuf> = homes
        .target_cfg
        .exclude_roots
        .iter()
        .map(PathBuf::from)
        .collect();
    let mut stmt = source
        .prepare("SELECT id, transcript_path FROM sessions WHERE error IS NULL ORDER BY id")
        .map_err(Error::Sqlite)?;
    let rows: Vec<(String, String)> = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(Error::Sqlite)?
        .collect::<rusqlite::Result<_>>()
        .map_err(Error::Sqlite)?;
    let mut text_bytes = source
        .prepare(
            "SELECT coalesce(sum(length(t.text)), 0) FROM turn_keys k \
             JOIN turns t ON t.rowid = k.turn WHERE k.session_id = ?1",
        )
        .map_err(Error::Sqlite)?;
    for (id, path) in rows {
        if ids.contains(&id) {
            continue;
        }
        if let Some(other) = by_path.get(&path) {
            plan.not_merged.push(NotMerged {
                item: format!("session {id}"),
                reason: format!(
                    "the target already indexes that transcript under session {}; it read it itself",
                    escape(other)
                ),
            });
            continue;
        }
        if crate::adapters::is_excluded(Path::new(&path), &excluded) {
            plan.not_merged.push(NotMerged {
                item: format!("session {id}"),
                reason: "its transcript is under one of the target's exclude_roots; copying it would undo that exclusion".to_owned(),
            });
            continue;
        }
        let length: i64 = text_bytes
            .query_row([&id], |row| row.get(0))
            .map_err(Error::Sqlite)?;
        bytes.rows += u64::try_from(length).unwrap_or(0) + ROW_OVERHEAD;
        if !transcript_exists(&path) {
            plan.sessions_gone += 1;
        }
        plan.sessions_copied.push(SessionCopy {
            id,
            transcript: path,
        });
    }
    Ok(())
}

const PER_MACHINE: &str = "per machine or a cache; the target keeps its own";

fn known_reason(name: &str) -> Option<&'static str> {
    Some(match name {
        "accepted" => "a local accept loosens a security setting on one machine for one workspace; accept again with cyber accept where needed",
        "groups.json" => "groups are made again by the target's next lessons pass",
        "lessons-asked.json" => "it only spaces out the start block's question; at worst a copied lesson is asked about once more",
        "hook-state" => "per home, including the key that claims a session start",
        "logs" => "that home's own logs",
        "install.json" | "bin-path" | "ingest-state.json" | "installed-hooks.json" => PER_MACHINE,
        "onboard-state.json" | "onboard-scratch" => "that home's own onboarding state",
        "fleet" => "a machine identity",
        "runners" => PER_MACHINE,
        "model-runs" | "review-runs" => "that home's own run records",
        "chips-undo" | "skills-undo" => "undo records of that home's own changes",
        "installed" => "installed packs and loadouts belong to the home that installed them",
        "rollup.sqlite" | "usage.sqlite" | "cache" => "a cache the target rebuilds",
        "format.json" => "the target's format is its own",
        _ => return None,
    })
}

const MERGED_OR_SILENT: [&str; 12] = [
    "config.toml",
    "lessons",
    "chips",
    "loadouts",
    "instincts",
    "guard",
    "index.sqlite",
    "index.sqlite-wal",
    "index.sqlite-shm",
    "ingest.lock",
    "home.lock",
    "home-merge",
];

fn relative(home: &Path, path: &Path) -> String {
    escape(
        &path
            .strip_prefix(home)
            .unwrap_or(path)
            .display()
            .to_string(),
    )
}

fn names_in(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .filter_map(|e| Some((e.file_name().into_string().ok()?, e.path())))
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

fn plan_not_merged(homes: &Homes, plan: &mut Plan) {
    for (name, path) in names_in(&homes.source) {
        if name.starts_with('.') || MERGED_OR_SILENT.contains(&name.as_str()) {
            continue;
        }
        if name.starts_with("index.sqlite") {
            continue;
        }
        match known_reason(&name) {
            Some(reason) if name == "accepted" => {
                let files = names_in(&path);
                if files.is_empty() {
                    continue;
                }
                for (file, _) in files.iter().filter(|(f, _)| !f.starts_with('.')) {
                    plan.not_merged.push(NotMerged {
                        item: format!("accepted/{}", escape(file)),
                        reason: reason.to_owned(),
                    });
                }
            }
            Some(reason) => plan.not_merged.push(NotMerged {
                item: escape(&name),
                reason: reason.to_owned(),
            }),
            None => plan.not_merged.push(NotMerged {
                item: escape(&name),
                reason: "unknown to this cyber, so not copied".to_owned(),
            }),
        }
    }
    for (name, _) in names_in(&homes.source.join("lessons")) {
        let known = name.ends_with(".json") || name == "kept.jsonl" || name.starts_with('.');
        if !known {
            plan.not_merged.push(NotMerged {
                item: format!("lessons/{}", escape(&name)),
                reason: "unknown to this cyber, so not copied".to_owned(),
            });
        }
    }
    let state = homes.source.join("lessons-state.json");
    if state.is_file() {
        plan.not_merged.push(NotMerged {
            item: "lessons-state.json".to_owned(),
            reason: "scan statistics; the target keeps its own".to_owned(),
        });
    }
    let extra_guard = names_in(&homes.source.join("guard"))
        .into_iter()
        .any(|(n, _)| n != "machine.toml" && !n.starts_with('.'));
    if extra_guard {
        plan.not_merged.push(NotMerged {
            item: "guard/ (everything but machine.toml)".to_owned(),
            reason:
                "measurements, call logs and compiled files are per machine; the guard recompiles"
                    .to_owned(),
        });
    }
}

fn plan_notes(homes: &Homes, plan: &mut Plan) {
    let source = config::home_format(&homes.source);
    let older = source
        .engine
        .as_deref()
        .and_then(config::parse_version)
        .zip(config::parse_version(config::CYBER_VERSION))
        .is_some_and(|(theirs, ours)| theirs < ours);
    if older && !plan.sessions_copied.is_empty() {
        plan.notes.push(format!(
            "the source was written by cyber {}, older than this {}; its index rows carry the \
             redaction that engine applied. `cyber ingest --full` on the target re-reads every \
             transcript that still exists",
            source.engine.as_deref().unwrap_or("?"),
            config::CYBER_VERSION
        ));
    }
    let default = crate::names::home(None, config::user_home().as_deref());
    if default.is_some_and(|d| !same_folder(&d, &homes.target)) {
        plan.notes.push(
            "the target is not the default home: user-level hooks serve the default home, so \
             sessions started from them will not read the target; `cyber hooks status` shows which \
             home each agent uses"
                .to_owned(),
        );
    }
}

#[cfg(target_os = "macos")]
fn target_arg(target: &Path) -> String {
    let default = crate::names::home(None, config::user_home().as_deref());
    if default.is_some_and(|d| same_folder(&d, target)) {
        "cyber schedule install".to_owned()
    } else {
        format!(
            "CYBER_HOME={} cyber schedule install",
            shell_word(&target.display().to_string())
        )
    }
}

#[cfg(any(target_os = "macos", test))]
fn shell_word(text: &str) -> String {
    if !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "/._-+:@%".contains(c))
    {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}

#[cfg(any(target_os = "macos", test))]
fn names_path(text: &str, source: &Path) -> bool {
    let prefix = source.display().to_string();
    text == prefix
        || text
            .strip_prefix(&prefix)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn plan_still_pointing(homes: &Homes, dirs: &AgentDirs, plan: &mut Plan) {
    #[cfg(target_os = "macos")]
    {
        let agents = dirs
            .user_home
            .as_ref()
            .map(|h| h.join("Library").join("LaunchAgents"));
        let mut jobs = Vec::new();
        if let Some(agents) = agents {
            for (name, path) in names_in(&agents) {
                if !name.starts_with("dev.cyber.") || !name.ends_with(".plist") {
                    continue;
                }
                let Some(job) = crate::packs::install::launch_job(&path) else {
                    continue;
                };
                let named = job
                    .environment
                    .get("CYBER_HOME")
                    .is_some_and(|v| names_path(v, &homes.source))
                    || job
                        .program_arguments
                        .iter()
                        .any(|a| names_path(a, &homes.source));
                if named {
                    jobs.push((path, job));
                }
            }
        }
        let uid = unsafe_uid();
        let mut fixed = false;
        for (path, job) in &jobs {
            fixed |= job.label == "dev.cyber.ingest" || job.label == "dev.cyber.dream";
            plan.still_pointing.push(StillPointing {
                kind: "launchd".to_owned(),
                file: path.display().to_string(),
                at: job.label.clone(),
                command: format!("launchctl bootout gui/{uid}/{}", job.label),
            });
        }
        if fixed {
            plan.still_pointing.push(StillPointing {
                kind: "check".to_owned(),
                file: String::new(),
                at: "after stopping them".to_owned(),
                command: target_arg(&homes.target),
            });
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        plan.still_pointing.push(StillPointing {
            kind: "check".to_owned(),
            file: String::new(),
            at: "cron".to_owned(),
            command: "crontab -l | grep cyber".to_owned(),
        });
        plan.still_pointing.push(StillPointing {
            kind: "check".to_owned(),
            file: String::new(),
            at: "systemd".to_owned(),
            command: "systemctl --user list-timers 'cyber-*'".to_owned(),
        });
    }
    let index = crate::index::Index::open_read_only(&homes.source).ok();
    let report = crate::hooks::pinned_to(
        &homes.source,
        &homes.target,
        dirs,
        &homes.source_cfg,
        index.as_ref(),
    );
    plan.hook_scan_partial = report.unfinished;
    for (copy, _) in &report.copies {
        plan.still_pointing.push(StillPointing {
            kind: "hook-copy".to_owned(),
            file: copy.file.display().to_string(),
            at: line_of(&copy.file, &copy.command),
            command: copy.command.clone(),
        });
    }
}

#[cfg(target_os = "macos")]
fn unsafe_uid() -> u32 {
    // SAFETY: getuid has no preconditions and cannot fail.
    unsafe { libc::getuid() }
}

fn line_of(file: &Path, command: &str) -> String {
    let escaped = serde_json::to_string(command).unwrap_or_default();
    let escaped = escaped.trim_matches('"');
    fs::read_to_string(file)
        .ok()
        .and_then(|text| {
            text.lines()
                .position(|l| l.contains(escaped) || l.contains(command))
        })
        .map_or_else(String::new, |n| (n + 1).to_string())
}

impl Plan {
    pub fn json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn text(&self) -> String {
        let mut out = String::new();
        let mut line = |s: String| {
            out.push_str(&s);
            out.push('\n');
        };
        line(format!(
            "Merge plan: {} into {}",
            escape(&self.source),
            escape(&self.target)
        ));
        line("Nothing is written by this command.".to_owned());
        line(String::new());
        line("Settings".to_owned());
        if self.settings.iter().all(|s| s.action == "covered") {
            line("  nothing to add".to_owned());
        }
        let mut covered: BTreeMap<&str, usize> = BTreeMap::new();
        for s in self.settings.iter().filter(|s| s.action == "covered") {
            *covered.entry(s.key.as_str()).or_default() += 1;
        }
        for (key, n) in covered {
            line(format!(
                "  {n} {key} entr{} already in the target",
                if n == 1 { "y" } else { "ies" }
            ));
        }
        for s in self.settings.iter().filter(|s| s.action != "covered") {
            let note = s
                .note
                .as_deref()
                .map(|n| format!(" ({})", escape(n)))
                .unwrap_or_default();
            let target = s
                .target
                .as_deref()
                .map(|t| format!(", the target has {}", escape(t)))
                .unwrap_or_default();
            line(format!(
                "  {} {}: {}{target}{note}",
                s.action,
                s.key,
                escape(&s.value)
            ));
        }
        line(String::new());
        line(format!(
            "Lessons: {} copied ({} as dismissed duplicates of a lesson the target keeps)",
            self.lessons_copied.len(),
            self.duplicates
                .iter()
                .filter(|d| d.loser_home == SOURCE)
                .count()
        ));
        for d in &self.duplicates {
            line(format!(
                "  duplicate: {} ({}) wins over {} ({})",
                d.winner, d.winner_home, d.loser, d.loser_home
            ));
        }
        if self.conflicts.is_empty() {
            line("  conflicts: none".to_owned());
        }
        for c in &self.conflicts {
            line(format!(
                "  conflict: {} is kept and its duplicate {} is {}; the kept one stays. To reverse it: {}",
                c.kept, c.other, c.status, c.command
            ));
        }
        if !self.widened.is_empty() {
            line(String::new());
            line(format!(
                "Rules that will now reach every session ({}):",
                self.widened.len()
            ));
            for w in &self.widened {
                line(format!(
                    "  {} {}: {}\n    take it back: {}",
                    w.kind,
                    w.lesson,
                    escape(&w.rule),
                    w.command
                ));
            }
        }
        line(String::new());
        line(format!(
            "Kept log: {} line(s) appended. Guard rules: {} appended.",
            self.kept_log_lines.len(),
            self.guard_rules.len()
        ));
        for (title, list) in [
            ("Chips", &self.chips),
            ("Loadouts", &self.loadouts),
            ("Instincts", &self.instincts),
        ] {
            let copied = list.iter().filter(|n| n.action == "copied").count();
            line(format!(
                "{title}: {copied} copied, {} listed",
                list.len() - copied
            ));
            for n in list.iter().filter(|n| n.action == "listed") {
                line(format!("  {}: {}", escape(&n.name), n.reason));
            }
        }
        line(String::new());
        line(format!(
            "Sessions: {} to copy ({} whose transcript is gone)",
            self.sessions_copied.len(),
            self.sessions_gone
        ));
        if !self.not_merged.is_empty() {
            line(String::new());
            line(format!("Not merged ({}):", self.not_merged.len()));
            for n in &self.not_merged {
                line(format!("  {}: {}", n.item, n.reason));
            }
        }
        line(String::new());
        line(format!(
            "Space: about {} needed, {} free",
            mib(self.space.needed),
            self.space.free.map_or("unknown".to_owned(), mib)
        ));
        if !self.still_pointing.is_empty() {
            line(String::new());
            line("Still pointing at the source after a merge:".to_owned());
            for p in &self.still_pointing {
                let at = if p.at.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", escape(&p.at))
                };
                let file = if p.file.is_empty() {
                    String::new()
                } else {
                    format!(" {}", escape(&p.file))
                };
                line(format!("  {}{file}{at}: {}", p.kind, escape(&p.command)));
            }
            if self.hook_scan_partial {
                line("  (the scan for hook copies stopped early; there may be more)".to_owned());
            }
        } else if self.hook_scan_partial {
            line(String::new());
            line(
                "The scan for hook copies stopped early; there may be some pinned to the source."
                    .to_owned(),
            );
        }
        for note in &self.notes {
            line(String::new());
            line(format!("Note: {}", escape(note)));
        }
        out
    }
}

fn mib(bytes: u64) -> String {
    if bytes < 1024 * 1024 {
        format!("{} KiB", bytes.div_ceil(1024))
    } else {
        format!("{} MiB", bytes.div_ceil(1024 * 1024))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lesson_a_guard_rule_names_is_read_from_its_suffix() {
        let id = Ulid::generate();
        assert_eq!(lesson_in_name(&format!("go test [L-{id}]")), Some(id));
        assert_eq!(lesson_in_name("go test"), None);
        assert_eq!(lesson_in_name("[L-not-an-id]"), None);
    }

    #[test]
    fn a_path_is_named_only_whole_or_by_its_folder() {
        let source = Path::new("/h/src");
        assert!(names_path("/h/src", source));
        assert!(names_path("/h/src/logs/x", source));
        assert!(!names_path("/h/src2", source));
    }

    #[test]
    fn too_little_space_is_refused_with_both_numbers() {
        let target = Path::new("/h");
        assert!(space_refusal(10, 10, target).is_none());
        let text = space_refusal(5 * 1024 * 1024, 1024 * 1024, target).unwrap();
        assert!(
            text.contains("1 MiB free") && text.contains("5 MiB"),
            "{text}"
        );
    }

    #[test]
    fn shell_words_are_quoted_only_when_needed() {
        assert_eq!(shell_word("/h/.cyber"), "/h/.cyber");
        assert_eq!(shell_word("/h/a b"), "'/h/a b'");
        assert_eq!(shell_word("/h/a'b"), "'/h/a'\\''b'");
    }
}
