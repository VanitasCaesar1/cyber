use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use ulid::Ulid;

use super::{check, plan_homes, refuse, scope_name, shown, Homes, Plan, SessionCopy, TARGET};
use crate::accept::{Action, PersonConfirmed};
use crate::config;
use crate::error::{Error, Result};
use crate::hooks::AgentDirs;
use crate::lessons::{self, Lesson, Scope};
use crate::person_log::{self, Entry, MergeCounts};
use crate::settings::{self, Op};

pub const FOLDER: &str = "home-merge";
pub const MANIFEST: &str = "manifest.json";
pub const COPIES: &str = "files";
const STAGE: &str = "stage";
const STATE_APPLYING: &str = "applying";
const STATE_APPLIED: &str = "applied";
pub(super) const STATE_UNDONE: &str = "undone";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LessonState {
    pub status: String,
    pub scope: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    pub rule: String,
}

impl LessonState {
    pub(super) fn of(lesson: &Lesson) -> LessonState {
        LessonState {
            status: lesson.status.as_str().to_owned(),
            scope: scope_name(lesson),
            workspace: lesson.links.workspace.clone(),
            rule: lesson.rule.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileRecord {
    pub path: String,
    pub before_sha256: Option<String>,
    pub after_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lesson_before: Option<LessonState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lesson_after: Option<LessonState>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Skipped {
    pub item: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub started: String,
    pub engine: String,
    pub source: String,
    pub target: String,
    pub state: String,
    pub plan: Plan,
    pub replaced: Vec<FileRecord>,
    pub created: Vec<FileRecord>,
    pub kept_log_appended: Vec<String>,
    pub sessions: Vec<SessionCopy>,
    pub skipped: Vec<Skipped>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undone: Option<String>,
}

#[derive(Debug)]
pub struct Outcome {
    pub manifest: Manifest,
    pub dir: PathBuf,
    pub log_error: Option<String>,
}

pub(super) struct Pending {
    pub(super) rel: String,
    before: Option<Vec<u8>>,
    after: Vec<u8>,
    lesson: Option<(Option<LessonState>, LessonState)>,
}

impl Pending {
    fn record(&self) -> FileRecord {
        FileRecord {
            path: self.rel.clone(),
            before_sha256: self.before.as_deref().map(sha),
            after_sha256: sha(&self.after),
            lesson_before: self.lesson.as_ref().and_then(|(b, _)| b.clone()),
            lesson_after: self.lesson.as_ref().map(|(_, a)| a.clone()),
        }
    }
}

struct Staged {
    lessons: Vec<Pending>,
    copies: Vec<Pending>,
    guard: Option<Pending>,
    config: Option<Pending>,
    format: Option<Pending>,
    kept_lines: Vec<String>,
}

pub(super) fn sha(bytes: &[u8]) -> String {
    crate::util::hex(&crate::util::sha256(bytes))
}

pub(super) fn current(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::io_at(path, e)),
    }
}

pub(super) fn ensure_dir(dir: &Path) -> Result<()> {
    if dir.is_dir() {
        Ok(())
    } else {
        crate::perms::create_private_dir(dir)
    }
}

pub(super) fn write_to(home: &Path, rel: &str, bytes: &[u8]) -> Result<()> {
    let path = home.join(rel);
    if let Some(parent) = path.parent() {
        ensure_dir(parent)?;
    }
    crate::util::write_atomic(&path, bytes)
}

pub(super) fn take_lock(target: &Path, name: &str) -> Result<fs::File> {
    crate::ingest::lock_file(target, name)?.ok_or_else(|| {
        refuse(format!(
            "{} holds {name}: an ingest, a nightly pass or another merge is running. \
             Wait for it to finish and run this again. Nothing was changed.",
            shown(target)
        ))
    })
}

pub fn merge(
    source: &Path,
    target: &Path,
    expected: &Plan,
    proof: &PersonConfirmed,
) -> Result<Outcome> {
    merge_with(
        source,
        target,
        &AgentDirs::from_env(),
        expected,
        proof,
        OffsetDateTime::now_utc(),
    )
}

pub fn merge_with(
    source: &Path,
    target: &Path,
    dirs: &AgentDirs,
    expected: &Plan,
    proof: &PersonConfirmed,
    now: OffsetDateTime,
) -> Result<Outcome> {
    match proof.action() {
        Action::HomeMerge {
            source: confirmed,
            plan_sha256,
        } if super::same_folder(confirmed, source) && *plan_sha256 == expected.id() => {}
        _ => {
            return Err(refuse(
                "that confirmation is not for this merge. Nothing was changed.",
            ))
        }
    }
    let _ingest = take_lock(target, "ingest.lock")?;
    let _home = take_lock(target, crate::ingest::HOME_LOCK_FILE)?;
    let homes = check(source, target, false)?;
    let plan = plan_homes(&homes, dirs)?;
    if !plan.writes_the_same_as(expected) {
        return Err(refuse(format!(
            "the source or the target changed after the plan was made: {}. \
             Nothing was changed; run it again to see the new plan.",
            plan.differences_from(expected).join("; ")
        )));
    }
    if plan.is_empty() {
        return Err(refuse(
            "there is nothing to merge: the target already has everything the source has. \
             Nothing was changed.",
        ));
    }
    let id = merge_id(now);
    let dir = homes.target.join(FOLDER).join(&id);
    if dir.exists() {
        return Err(refuse(format!(
            "{id} already exists in home-merge/; wait a second and run it again. \
             Nothing was changed."
        )));
    }
    let index = open_target_index(&homes, &plan)?;
    ensure_dir(&homes.target.join(FOLDER))?;
    let staged = match stage(&homes, &plan, &dir, now) {
        Ok(staged) => staged,
        Err(e) => {
            let _ = fs::remove_dir_all(&dir);
            let _ = fs::remove_dir(homes.target.join(FOLDER));
            return Err(e);
        }
    };
    let mut manifest = Manifest {
        id: id.clone(),
        started: now
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default(),
        engine: config::CYBER_VERSION.to_owned(),
        source: homes.source.display().to_string(),
        target: homes.target.display().to_string(),
        state: STATE_APPLYING.to_owned(),
        plan: plan.clone(),
        replaced: Vec::new(),
        created: Vec::new(),
        kept_log_appended: staged.kept_lines.clone(),
        sessions: plan.sessions_copied.clone(),
        skipped: Vec::new(),
        undone: None,
    };
    for pending in staged.all() {
        let record = pending.record();
        if pending.before.is_some() {
            manifest.replaced.push(record);
        } else {
            manifest.created.push(record);
        }
    }
    if let Err(e) = save_copies(&dir, &manifest, &staged) {
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir(homes.target.join(FOLDER));
        return Err(e);
    }
    let result = apply(&homes, &plan, &staged, index, &mut manifest, &dir);
    if let Err(e) = result {
        let _ = write_manifest(&dir, &manifest);
        return Err(Error::Refused(format!(
            "{e}. The merge stopped partway; `cyber home merge --undo` puts the target back."
        )));
    }
    after(&homes, &plan);
    manifest.state = STATE_APPLIED.to_owned();
    write_manifest(&dir, &manifest)?;
    let counts = counts(&plan, &manifest);
    let log_error = person_log::append(
        &homes.target,
        now,
        proof.via(),
        &Entry::HomeMerge {
            id,
            source: manifest.source.clone(),
            counts,
        },
    )
    .err()
    .map(|e| e.to_string());
    Ok(Outcome {
        manifest,
        dir,
        log_error,
    })
}

fn merge_id(now: OffsetDateTime) -> String {
    const FORMAT: &[time::format_description::BorrowedFormatItem<'static>] =
        time::macros::format_description!("[year][month][day]T[hour][minute][second]Z");
    let utc = now.to_offset(time::UtcOffset::UTC);
    format!("merge-{}", utc.format(FORMAT).unwrap_or_default())
}

fn counts(plan: &Plan, manifest: &Manifest) -> MergeCounts {
    let copied =
        |list: &[super::Named]| list.iter().filter(|n| n.action == "copied").count() as u64;
    MergeCounts {
        lessons: plan.lessons_copied.len() as u64,
        duplicates: plan.duplicates.len() as u64,
        kept_log_lines: plan.kept_log_lines.len() as u64,
        guard_rules: plan.guard_rules.len() as u64,
        chips: copied(&plan.chips),
        loadouts: copied(&plan.loadouts),
        instincts: copied(&plan.instincts),
        workspaces: plan
            .settings
            .iter()
            .filter(|s| s.action == "add" && s.key.starts_with("workspace"))
            .count() as u64,
        sessions: plan.sessions_copied.len() as u64,
        skipped: manifest.skipped.len() as u64,
    }
}

fn open_target_index(homes: &Homes, plan: &Plan) -> Result<Option<crate::index::Index>> {
    if plan.sessions_copied.is_empty() {
        return Ok(None);
    }
    match crate::index::Index::open(&homes.target, false) {
        Ok(index) if index.format() == crate::index::FORMAT_VERSION => Ok(Some(index)),
        Ok(_) => Err(refuse(format!(
            "the index in {} is an older schema; run `cyber ingest` there first. Nothing was changed.",
            shown(&homes.target)
        ))),
        Err(Error::MissingIndex) => Ok(Some(crate::index::Index::open(&homes.target, true)?)),
        Err(e) => Err(e),
    }
}

impl Staged {
    fn all(&self) -> impl Iterator<Item = &Pending> {
        self.format
            .iter()
            .chain(&self.lessons)
            .chain(&self.copies)
            .chain(&self.guard)
            .chain(&self.config)
    }
}

fn stage(homes: &Homes, plan: &Plan, dir: &Path, now: OffsetDateTime) -> Result<Staged> {
    let (lessons, lessons_need_format) = stage_lessons(homes, plan, now)?;
    let kept_lines = stage_kept_lines(homes, plan)?;
    let copies = stage_copies(homes, plan)?;
    let guard = stage_guard(homes, plan)?;
    let (config, config_needs_format) = stage_config(homes, plan, dir)?;
    let format = (!homes.target.join("format.json").exists()
        && (lessons_need_format || config_needs_format))
        .then(|| Pending {
            rel: "format.json".to_owned(),
            before: None,
            after: config::home_format_bytes(),
            lesson: None,
        });
    Ok(Staged {
        lessons,
        copies,
        guard,
        config,
        format,
        kept_lines,
    })
}

fn lesson_file(home: &Path, id: &str) -> PathBuf {
    lessons::dir(home).join(format!("{id}.json"))
}

fn parse_id(text: &str) -> Result<Ulid> {
    text.parse::<Ulid>().map_err(|e| {
        refuse(format!(
            "{} is not a lesson id: {e}",
            shown(Path::new(text))
        ))
    })
}

pub(super) fn stage_lessons(
    homes: &Homes,
    plan: &Plan,
    now: OffsetDateTime,
) -> Result<(Vec<Pending>, bool)> {
    let mut out = Vec::new();
    let mut needs_format = false;
    for item in &plan.lessons_copied {
        let mut lesson = Lesson::load(&lesson_file(&homes.source, &item.id))?;
        lesson.links.group = None;
        if item.workspace.is_some() {
            lesson.links.workspace.clone_from(&item.workspace);
        }
        if let Some(d) = plan
            .duplicates
            .iter()
            .find(|d| d.loser == item.id && d.loser_home == super::SOURCE)
        {
            lessons::mark_superseded(&mut lesson, parse_id(&d.winner)?, now);
        }
        needs_format |=
            lesson.links.scope == Some(Scope::Repository) || lesson.links.workspace.is_some();
        out.push(Pending {
            rel: format!("lessons/{}.json", item.id),
            before: None,
            after: crate::records::encode_shared(&lesson)?,
            lesson: Some((None, LessonState::of(&lesson))),
        });
    }
    for d in plan.duplicates.iter().filter(|d| d.loser_home == TARGET) {
        let path = lesson_file(&homes.target, &d.loser);
        let before = fs::read(&path).map_err(|e| Error::io_at(&path, e))?;
        let mut lesson = Lesson::load(&path)?;
        let was = LessonState::of(&lesson);
        lessons::mark_superseded(&mut lesson, parse_id(&d.winner)?, now);
        out.push(Pending {
            rel: format!("lessons/{}.json", d.loser),
            before: Some(before),
            after: crate::records::encode_shared(&lesson)?,
            lesson: Some((Some(was), LessonState::of(&lesson))),
        });
    }
    Ok((out, needs_format))
}

fn kept_key(line: &str) -> Option<(String, String, String)> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    let get = |k: &str| value.get(k)?.as_str().map(str::to_owned);
    Some((get("receipt")?, get("action")?, get("lesson")?))
}

fn stage_kept_lines(homes: &Homes, plan: &Plan) -> Result<Vec<String>> {
    let wanted: HashSet<(String, String, String)> = plan
        .kept_log_lines
        .iter()
        .map(|l| (l.receipt.clone(), l.action.clone(), l.lesson.clone()))
        .collect();
    let mut taken: HashSet<(String, String, String)> = HashSet::new();
    let mut out = Vec::new();
    let text = fs::read_to_string(lessons::kept_log(&homes.source)).unwrap_or_default();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        if let Some(key) = kept_key(line) {
            if wanted.contains(&key) && taken.insert(key) {
                out.push(line.trim().to_owned());
            }
        }
    }
    if out.len() != wanted.len() {
        return Err(refuse(
            "the source's kept log changed while the merge was planned. Nothing was changed.",
        ));
    }
    Ok(out)
}

fn stage_copies(homes: &Homes, plan: &Plan) -> Result<Vec<Pending>> {
    let mut out = Vec::new();
    let mut add = |from: PathBuf, to: PathBuf| -> Result<()> {
        let bytes = fs::read(&from).map_err(|e| Error::io_at(&from, e))?;
        let rel = to
            .strip_prefix(&homes.target)
            .unwrap_or(&to)
            .display()
            .to_string();
        out.push(Pending {
            rel,
            before: None,
            after: bytes,
            lesson: None,
        });
        Ok(())
    };
    for n in plan.chips.iter().filter(|n| n.action == "copied") {
        let file = format!("{}.md", n.name);
        add(
            crate::chips::dir(&homes.source).join(&file),
            crate::chips::dir(&homes.target).join(&file),
        )?;
    }
    for (list, kind) in [
        (&plan.instincts, crate::loadouts::Kind::Instinct),
        (&plan.loadouts, crate::loadouts::Kind::Loadout),
    ] {
        for n in list.iter().filter(|n| n.action == "copied") {
            add(
                crate::loadouts::path(&homes.source, kind, &n.name),
                crate::loadouts::path(&homes.target, kind, &n.name),
            )?;
        }
    }
    Ok(out)
}

fn stage_guard(homes: &Homes, plan: &Plan) -> Result<Option<Pending>> {
    if plan.guard_rules.is_empty() {
        return Ok(None);
    }
    let source_text = fs::read_to_string(crate::guard::machine_path(&homes.source))
        .map_err(|e| Error::io_at(&crate::guard::machine_path(&homes.source), e))?;
    let rules = super::guard_rules_of(&source_text).map_err(refuse)?;
    let wanted: HashSet<&str> = plan.guard_rules.iter().map(String::as_str).collect();
    let mut seen: HashSet<String> = HashSet::new();
    let chosen: Vec<toml::Table> = rules
        .into_iter()
        .filter(|r| {
            r.get("name")
                .and_then(toml::Value::as_str)
                .is_some_and(|name| wanted.contains(name) && seen.insert(name.to_owned()))
        })
        .collect();
    let path = crate::guard::machine_path(&homes.target);
    let before = current(&path)?;
    let existing = before
        .as_deref()
        .map(|b| String::from_utf8_lossy(b).into_owned())
        .unwrap_or_default();
    let after = crate::guard::machine_text_with(&existing, &chosen)?;
    Ok(Some(Pending {
        rel: "guard/machine.toml".to_owned(),
        before,
        after: after.into_bytes(),
        lesson: None,
    }))
}

fn stage_config(homes: &Homes, plan: &Plan, dir: &Path) -> Result<(Option<Pending>, bool)> {
    let adds: Vec<&super::Setting> = plan.settings.iter().filter(|s| s.action == "add").collect();
    if adds.is_empty() {
        return Ok((None, false));
    }
    let path = homes.target.join("config.toml");
    let before = fs::read(&path).map_err(|e| Error::io_at(&path, e))?;
    let stage = dir.join(STAGE);
    ensure_dir(&homes.target.join(FOLDER))?;
    ensure_dir(dir)?;
    ensure_dir(&stage)?;
    let staged_path = stage.join("config.toml");
    let result = (|| -> Result<(Vec<u8>, bool)> {
        crate::util::write_atomic(&staged_path, &before)?;
        for s in &adds {
            match s.key.as_str() {
                "workspace" | "workspaces" => {
                    config::add_workspace_entry(&stage, Path::new(&s.value), true)?;
                }
                "transcript_roots" | "memory_sources" | "memory_sources_off" => {
                    let text = fs::read_to_string(&staged_path)
                        .map_err(|e| Error::io_at(&staged_path, e))?;
                    let edit = settings::plan_text(
                        settings::File::Config,
                        &staged_path,
                        &text,
                        &s.key,
                        &Op::Add(s.value.clone()),
                        None,
                    )?;
                    crate::util::write_atomic(&staged_path, edit.text.as_bytes())?;
                }
                _ => {}
            }
        }
        let after = fs::read(&staged_path).map_err(|e| Error::io_at(&staged_path, e))?;
        Ok((after, stage.join("format.json").exists()))
    })();
    let _ = fs::remove_dir_all(&stage);
    let (after, needs_format) = result?;
    Ok((
        (after != before).then_some(Pending {
            rel: "config.toml".to_owned(),
            before: Some(before),
            after,
            lesson: None,
        }),
        needs_format,
    ))
}

pub(super) fn write_manifest(dir: &Path, manifest: &Manifest) -> Result<()> {
    let mut bytes = serde_json::to_vec_pretty(manifest)?;
    bytes.push(b'\n');
    crate::util::write_atomic(&dir.join(MANIFEST), &bytes)
}

fn save_copies(dir: &Path, manifest: &Manifest, staged: &Staged) -> Result<()> {
    ensure_dir(dir)?;
    for pending in staged.all() {
        if let Some(before) = &pending.before {
            write_to(&dir.join(COPIES), &pending.rel, before)?;
        }
    }
    write_manifest(dir, manifest)
}

fn apply(
    homes: &Homes,
    plan: &Plan,
    staged: &Staged,
    index: Option<crate::index::Index>,
    manifest: &mut Manifest,
    dir: &Path,
) -> Result<()> {
    let home = &homes.target;
    if let Some(format) = &staged.format {
        write_to(home, &format.rel, &format.after)?;
    }
    for pending in &staged.lessons {
        apply_lesson(home, pending, &mut manifest.skipped)?;
    }
    lessons::append_kept_lines(home, &staged.kept_lines)?;
    for pending in &staged.copies {
        if home.join(&pending.rel).exists() {
            manifest.skipped.push(Skipped {
                item: pending.rel.clone(),
                reason: "the target already has a file of that name; it was left alone".to_owned(),
            });
        } else {
            write_to(home, &pending.rel, &pending.after)?;
        }
    }
    for pending in staged.guard.iter().chain(&staged.config) {
        let now = current(&home.join(&pending.rel))?;
        if now != pending.before {
            return Err(refuse(format!(
                "{} changed while the merge ran",
                pending.rel
            )));
        }
        write_to(home, &pending.rel, &pending.after)?;
    }
    if let Some(mut index) = index {
        let ids: Vec<String> = plan.sessions_copied.iter().map(|s| s.id.clone()).collect();
        let copied = index.absorb_sessions_from(&homes.source, &ids)?;
        if copied != ids.len() as u64 {
            return Err(refuse(format!("copied {copied} of {} sessions", ids.len())));
        }
    }
    write_manifest(dir, manifest)
}

pub(super) fn apply_lesson(
    home: &Path,
    pending: &Pending,
    skipped: &mut Vec<Skipped>,
) -> Result<()> {
    let now = current(&home.join(&pending.rel))?;
    match (&pending.before, now) {
        (None, Some(_)) => skipped.push(Skipped {
            item: pending.rel.clone(),
            reason: "the target already has a lesson file of that name; it was left alone"
                .to_owned(),
        }),
        (Some(before), now) if now.as_deref() != Some(before.as_slice()) => {
            skipped.push(Skipped {
                item: pending.rel.clone(),
                reason: "it changed since the plan was made, so it was left alone".to_owned(),
            });
        }
        _ => write_to(home, &pending.rel, &pending.after)?,
    }
    Ok(())
}

fn after(homes: &Homes, plan: &Plan) {
    lessons::drop_rules_cache(&homes.target);
    if !plan.sessions_copied.is_empty() {
        crate::ingest::mark_rollup_pending(&homes.target.join(crate::ingest::ROLLUP_PENDING));
    }
}
