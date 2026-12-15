use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use time::OffsetDateTime;
use ulid::Ulid;
use walkdir::WalkDir;

use super::apply::{
    current, sha, take_lock, write_manifest, write_to, FileRecord, LessonState, Manifest, COPIES,
    FOLDER, MANIFEST, STATE_UNDONE,
};
use super::{refuse, shown, SessionCopy};
use crate::accept::{Action, PersonConfirmed};
use crate::error::{Error, Result};
use crate::lessons::{self, Lesson};
use crate::packs::escape;

const KEEP: &str = "format.json";
const LISTED: usize = 12;
const ID_PREFIX: &str = "merge-";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changed {
    pub item: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeCopy {
    pub id: String,
    pub dir: PathBuf,
    pub state: String,
    pub bytes: u64,
}

#[derive(Debug)]
pub struct UndoPlan {
    pub manifest: Manifest,
    pub dir: PathBuf,
    pub restore: Vec<String>,
    pub delete: Vec<String>,
    pub sessions: Vec<SessionCopy>,
    pub changed: Vec<Changed>,
    pub partway: bool,
    target: PathBuf,
}

#[derive(Debug)]
pub struct UndoOutcome {
    pub id: String,
    pub dir: PathBuf,
    pub restored: Vec<String>,
    pub deleted: Vec<String>,
    pub sessions_deleted: u64,
    pub sessions_kept: u64,
    pub groups_cleaned: usize,
    pub forced: Vec<Changed>,
}

fn dir_bytes(dir: &Path) -> u64 {
    WalkDir::new(dir)
        .follow_links(false)
        .into_iter()
        .filter_map(std::result::Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .filter_map(|entry| entry.metadata().ok())
        .map(|meta| meta.len())
        .sum()
}

pub(super) fn read_manifest(dir: &Path) -> Result<Manifest> {
    let path = dir.join(MANIFEST);
    let bytes = fs::read(&path).map_err(|e| Error::io_at(&path, e))?;
    serde_json::from_slice(&bytes).map_err(|e| {
        refuse(format!(
            "cannot read {}: {e}. Nothing was changed.",
            shown(&path)
        ))
    })
}

pub fn copies(home: &Path) -> Vec<MergeCopy> {
    let Ok(entries) = fs::read_dir(home.join(FOLDER)) else {
        return Vec::new();
    };
    let mut out: Vec<MergeCopy> = entries
        .filter_map(std::result::Result::ok)
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let id = e.file_name().to_string_lossy().into_owned();
            id.starts_with(ID_PREFIX).then(|| {
                let dir = e.path();
                let state =
                    read_manifest(&dir).map_or_else(|_| "unreadable".to_owned(), |m| m.state);
                MergeCopy {
                    bytes: dir_bytes(&dir),
                    id,
                    dir,
                    state,
                }
            })
        })
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

fn pick(home: &Path, wanted: Option<&str>) -> Result<(String, PathBuf)> {
    let all = copies(home);
    let open: Vec<&MergeCopy> = all.iter().filter(|c| c.state != STATE_UNDONE).collect();
    let Some(latest) = open.last() else {
        return Err(refuse(
            "there is no merge to undo: this home has no merge that is not already undone. \
             Nothing was changed.",
        ));
    };
    if let Some(id) = wanted {
        if id != latest.id {
            let why = match all.iter().find(|c| c.id == id) {
                None => format!("{} has no merge {}", shown(home), escape(id)),
                Some(c) if c.state == STATE_UNDONE => format!("{} is already undone", escape(id)),
                Some(_) => format!("{} is not the latest merge", escape(id)),
            };
            return Err(refuse(format!(
                "{why}. Only the latest merge not yet undone can be undone, so two merges unwind \
                 newest first; undo {} first. Nothing was changed.",
                latest.id
            )));
        }
    }
    Ok((latest.id.clone(), latest.dir.clone()))
}

fn lesson_state_of(path: &Path) -> std::result::Result<Option<LessonState>, String> {
    if !path.exists() {
        return Ok(None);
    }
    Lesson::load(path)
        .map(|l| Some(LessonState::of(&l)))
        .map_err(|e| e.to_string())
}

fn same_decision(a: &LessonState, b: &LessonState) -> bool {
    a.status == b.status && a.scope == b.scope && a.rule == b.rule
}

fn describe(now: &LessonState, expected: &LessonState) -> String {
    if now.status != expected.status {
        format!(
            "its status is now {}; the merge left it {}",
            now.status, expected.status
        )
    } else if now.rule != expected.rule {
        "its rule was edited after the merge".to_owned()
    } else {
        format!(
            "its scope is now {}; the merge left it {}",
            now.scope, expected.scope
        )
    }
}

fn hash_of(path: &Path) -> Result<Option<String>> {
    Ok(current(path)?.map(|b| sha(&b)))
}

enum Verdict {
    Fine,
    Changed(String),
}

fn check_lesson(path: &Path, before: Option<&LessonState>, after: &LessonState) -> Result<Verdict> {
    let now = match lesson_state_of(path) {
        Ok(None) => return Ok(Verdict::Fine),
        Ok(Some(now)) => now,
        Err(why) => {
            return Ok(Verdict::Changed(format!(
                "it cannot be read now: {}",
                escape(&why)
            )))
        }
    };
    if same_decision(&now, after) || before.is_some_and(|b| same_decision(&now, b)) {
        Ok(Verdict::Fine)
    } else {
        Ok(Verdict::Changed(describe(&now, after)))
    }
}

fn check_other(path: &Path, rec: &FileRecord, replaced: bool) -> Result<Verdict> {
    let Some(now) = hash_of(path)? else {
        return Ok(if replaced {
            Verdict::Changed("it was removed after the merge".to_owned())
        } else {
            Verdict::Fine
        });
    };
    let at_before = rec.before_sha256.as_deref() == Some(now.as_str());
    if now == rec.after_sha256 || (replaced && at_before) {
        Ok(Verdict::Fine)
    } else {
        Ok(Verdict::Changed("it changed after the merge".to_owned()))
    }
}

pub fn undo_plan(target: &Path, merge_id: Option<&str>) -> Result<UndoPlan> {
    let target = fs::canonicalize(target).map_err(|e| {
        refuse(format!(
            "cannot read the home {}: {e}. Nothing was changed.",
            shown(target)
        ))
    })?;
    let (_, dir) = pick(&target, merge_id)?;
    let manifest = read_manifest(&dir)?;
    let skipped: HashSet<&str> = manifest.skipped.iter().map(|s| s.item.as_str()).collect();
    let mut plan = UndoPlan {
        partway: manifest.state != "applied",
        dir,
        restore: Vec::new(),
        delete: Vec::new(),
        sessions: manifest.sessions.clone(),
        changed: Vec::new(),
        target,
        manifest: manifest.clone(),
    };
    for rec in &manifest.replaced {
        if skipped.contains(rec.path.as_str()) {
            continue;
        }
        let path = plan.target.join(&rec.path);
        let verdict = match &rec.lesson_after {
            Some(after) => check_lesson(&path, rec.lesson_before.as_ref(), after)?,
            None => check_other(&path, rec, true)?,
        };
        if let Verdict::Changed(reason) = verdict {
            plan.changed.push(Changed {
                item: rec.path.clone(),
                reason,
            });
        }
        if hash_of(&path)? != rec.before_sha256 {
            plan.restore.push(rec.path.clone());
        }
    }
    for rec in &manifest.created {
        if skipped.contains(rec.path.as_str()) || rec.path == KEEP {
            continue;
        }
        let path = plan.target.join(&rec.path);
        if !path.exists() {
            continue;
        }
        let verdict = match &rec.lesson_after {
            Some(after) => check_lesson(&path, None, after)?,
            None => check_other(&path, rec, false)?,
        };
        if let Verdict::Changed(reason) = verdict {
            plan.changed.push(Changed {
                item: rec.path.clone(),
                reason,
            });
        }
        plan.delete.push(rec.path.clone());
    }
    Ok(plan)
}

fn listed(items: &[String]) -> String {
    let mut shown: Vec<String> = items.iter().take(LISTED).map(|i| escape(i)).collect();
    if items.len() > LISTED {
        shown.push(format!("and {} more", items.len() - LISTED));
    }
    shown.join(", ")
}

impl UndoPlan {
    pub fn id(&self) -> &str {
        &self.manifest.id
    }

    pub fn summary(&self) -> Vec<String> {
        let m = &self.manifest;
        let mut out = vec![format!(
            "Undo {} (merged from {} at {}).",
            m.id,
            escape(&m.source),
            escape(&m.started)
        )];
        if self.partway {
            out.push(
                "That merge stopped partway; undoing it puts back whatever it had written."
                    .to_owned(),
            );
        }
        if !self.restore.is_empty() {
            out.push(format!(
                "  Put back {} file(s) it replaced, from its saved copy: {}.",
                self.restore.len(),
                listed(&self.restore)
            ));
        }
        if !self.delete.is_empty() {
            out.push(format!(
                "  Delete {} file(s) it created (copied lessons, chips, loadouts, instincts): {}.",
                self.delete.len(),
                listed(&self.delete)
            ));
        }
        if !self.sessions.is_empty() {
            out.push(format!(
                "  Remove the index rows of {} session(s) it copied; one whose transcript the \
                 target has read since stays, because its rows are the target's own.",
                self.sessions.len()
            ));
        }
        if m.created.iter().any(|c| c.path == KEEP) {
            out.push(
                "  Keep format.json: once a home is format 2 it stays format 2, because \
                 something written since may need it."
                    .to_owned(),
            );
        }
        out.push(
            "  The kept log keeps the lines the merge appended; the source home is not touched. \
             The saved copy stays in home-merge/ until you delete it."
                .to_owned(),
        );
        out
    }

    pub fn changed_lines(&self) -> Vec<String> {
        self.changed
            .iter()
            .map(|c| format!("  {}: {}", escape(&c.item), escape(&c.reason)))
            .collect()
    }

    pub fn force_hint(&self) -> String {
        format!(
            "Nothing was changed. To undo {} anyway, run `cyber home merge --undo --force`: it \
             deletes the copied lessons and files listed above and writes the saved copy over \
             the others, so what changed in them is lost.",
            self.manifest.id
        )
    }
}

fn check_saved_copies(plan: &UndoPlan) -> Result<()> {
    for rel in &plan.restore {
        let Some(rec) = plan.manifest.replaced.iter().find(|r| &r.path == rel) else {
            continue;
        };
        let saved = plan.dir.join(COPIES).join(rel);
        let ok = fs::read(&saved)
            .ok()
            .is_some_and(|b| Some(sha(&b)) == rec.before_sha256);
        if !ok {
            return Err(refuse(format!(
                "the saved copy of {} in {} is missing or damaged, so the merge cannot be \
                 undone. Nothing was changed.",
                escape(rel),
                shown(&plan.dir)
            )));
        }
    }
    Ok(())
}

fn open_index(plan: &UndoPlan) -> Result<Option<crate::index::Index>> {
    if plan.sessions.is_empty() {
        return Ok(None);
    }
    match crate::index::Index::open(&plan.target, false) {
        Ok(index) if index.format() == crate::index::FORMAT_VERSION => Ok(Some(index)),
        Ok(_) => Err(refuse(format!(
            "the index in {} is an older schema; run `cyber ingest` there first. \
             Nothing was changed.",
            shown(&plan.target)
        ))),
        Err(Error::MissingIndex) => Ok(None),
        Err(e) => Err(e),
    }
}

fn lesson_id_of(rel: &str) -> Option<Ulid> {
    rel.strip_prefix("lessons/")?
        .strip_suffix(".json")?
        .parse()
        .ok()
}

fn clean_groups(home: &Path, gone: &HashSet<Ulid>) -> Result<usize> {
    if gone.is_empty() || !lessons::groups::Store::path(home).exists() {
        return Ok(0);
    }
    let mut store = lessons::groups::Store::load(home)?;
    let mut cleaned = 0;
    for group in &mut store.groups {
        if group.lesson.is_some_and(|l| gone.contains(&l)) {
            group.lesson = None;
            cleaned += 1;
        }
    }
    if cleaned > 0 {
        store.save(home)?;
    }
    Ok(cleaned)
}

pub fn undo(
    target: &Path,
    merge_id: Option<&str>,
    force: bool,
    proof: &PersonConfirmed,
) -> Result<UndoOutcome> {
    undo_with(target, merge_id, force, proof, OffsetDateTime::now_utc())
}

pub fn undo_with(
    target: &Path,
    merge_id: Option<&str>,
    force: bool,
    proof: &PersonConfirmed,
    now: OffsetDateTime,
) -> Result<UndoOutcome> {
    let home = fs::canonicalize(target).map_err(|e| {
        refuse(format!(
            "cannot read the home {}: {e}. Nothing was changed.",
            shown(target)
        ))
    })?;
    let _ingest = take_lock(&home, "ingest.lock")?;
    let _home = take_lock(&home, crate::ingest::HOME_LOCK_FILE)?;
    let mut plan = undo_plan(&home, merge_id)?;
    match proof.action() {
        Action::HomeMergeUndo { merge_id } if merge_id == plan.id() => {}
        _ => {
            return Err(refuse(
                "that confirmation is not for this undo. Nothing was changed.",
            ))
        }
    }
    let forced = if force {
        std::mem::take(&mut plan.changed)
    } else if plan.changed.is_empty() {
        Vec::new()
    } else {
        return Err(refuse(format!(
            "these changed since the merge, so undoing it would throw the changes away:\n{}\n{}",
            plan.changed_lines().join("\n"),
            plan.force_hint()
        )));
    };
    check_saved_copies(&plan)?;
    let index = open_index(&plan)?;
    let (sessions_deleted, sessions_kept) = match index {
        Some(mut index) => {
            let ids: Vec<String> = plan.sessions.iter().map(|s| s.id.clone()).collect();
            index.delete_unread_sessions(&ids)?
        }
        None => (0, 0),
    };
    let mut gone: HashSet<Ulid> = HashSet::new();
    for rel in &plan.delete {
        let path = home.join(rel);
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(Error::io_at(&path, e)),
        }
        if let Some(parent) = path.parent() {
            if parent != home {
                let _ = fs::remove_dir(parent);
            }
        }
        gone.extend(lesson_id_of(rel));
    }
    for rel in &plan.restore {
        let saved = plan.dir.join(COPIES).join(rel);
        let bytes = fs::read(&saved).map_err(|e| Error::io_at(&saved, e))?;
        write_to(&home, rel, &bytes)?;
    }
    let groups_cleaned = clean_groups(&home, &gone)?;
    lessons::drop_rules_cache(&home);
    if !plan.sessions.is_empty() {
        crate::ingest::mark_rollup_pending(&home.join(crate::ingest::ROLLUP_PENDING));
    }
    plan.manifest.state = STATE_UNDONE.to_owned();
    plan.manifest.undone = Some(
        now.format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default(),
    );
    write_manifest(&plan.dir, &plan.manifest)?;
    Ok(UndoOutcome {
        id: plan.manifest.id.clone(),
        dir: plan.dir.clone(),
        restored: plan.restore.clone(),
        deleted: plan.delete.clone(),
        sessions_deleted,
        sessions_kept,
        groups_cleaned,
        forced,
    })
}
