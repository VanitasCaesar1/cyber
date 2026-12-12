mod screen;
mod state;

use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime};

use time::OffsetDateTime;
use ulid::Ulid;

use super::first_party::{
    embedded_reviews, installed_form, listing_review, tree_of, Files, Index, Installed, Listing,
    Rules,
};
use super::{valid_name, Kind, NONE};
use crate::accept::{Action, PersonConfirmed};
use crate::config::{Config, CYBER_VERSION};
use crate::error::{Error, Result};
use crate::packs::escape;
use crate::packs::install::{
    diff_text, exists, is_real_dir, recover_in, review_lines, write_pack_dir,
};
use crate::packs::origin::{Origin, OriginSource, RegistryReviewRef, ReviewRef};
use crate::packs::review::{
    loadout_message, review_loadout, LoadoutReviewRequest, PackReview, LOADOUT_REVIEWER,
};
use crate::packs::validate::{scan_lines, Finding};
use crate::person_log::{self, Entry};
use crate::records::Verdict;
use crate::runners::{self, Role};

pub use screen::{approve, file_text, screen, Answer, Screen};
pub use state::{
    built_in_index, catalog, inspect, installed_root, licenses, loadout_dir, loadouts_dir, names,
    read_origin, receipt_hash, verify, Entry as CatalogEntry, Health, Info,
};

const LOCK_FILE: &str = ".lock";

const LOCK_WAIT: Duration = Duration::from_secs(3);

const LOCK_STALE: Duration = Duration::from_secs(60);

fn pack_err(message: impl Into<String>) -> Error {
    Error::Pack(message.into())
}

#[derive(Debug, Clone)]
pub struct Previous {
    pub hash: Option<String>,
    pub added: Option<OffsetDateTime>,
    pub diff: Option<String>,
    pub disk: String,
}

#[derive(Debug, Clone)]
pub struct Plan {
    pub name: String,
    pub installed: Installed,
    pub listing: Listing,
    pub listed_review: PackReview,
    pub findings: Vec<Finding>,
    pub previous: Option<Previous>,
}

#[derive(Debug, Clone)]
pub enum Prepared {
    Refused(Vec<String>),
    UpToDate,
    Ready(Box<Plan>),
}

fn first_party_list(index: &Index) -> String {
    if index.loadouts.is_empty() {
        return "this build lists no first-party loadouts".to_owned();
    }
    let names: Vec<String> = index.loadouts.iter().map(|l| escape(&l.name)).collect();
    format!("first-party loadouts: {}", names.join(", "))
}

pub fn prepare(home: &Path, name: &str, files: Files, rules: &Rules) -> Result<Prepared> {
    let index = match built_in_index(files) {
        Ok(index) => index,
        Err(why) => {
            return Ok(Prepared::Refused(vec![format!(
                "this build's loadout index does not read ({}); nothing written",
                escape(&why)
            )]))
        }
    };
    let shown = escape(name);
    let listing = match valid_name(name).then(|| index.listing(name)).flatten() {
        Some(listing) => listing,
        None => {
            return Ok(Prepared::Refused(vec![format!(
                "no first-party loadout named {shown}; {}",
                first_party_list(&index)
            )]))
        }
    };
    if fs::symlink_metadata(super::path(home, Kind::Loadout, name)).is_ok() {
        return Ok(Prepared::Refused(vec![format!(
            "you have a loadout named {shown}; rename loadouts/{shown}.toml in your cyber home to install this one"
        )]));
    }

    let no_review = format!("{shown} in this build has no review of its content; nothing written");
    let installed = match installed_form(name, &tree_of(files, name), rules) {
        Ok(installed) => installed,
        Err(errors) => {
            let mut lines = vec![no_review];
            lines.extend(errors.iter().map(|e| format!("error {}", escape(e))));
            return Ok(Prepared::Refused(lines));
        }
    };
    let reviews = embedded_reviews(files);
    let Some(listed_review) = listing_review(name, &installed.hash, &reviews, &index) else {
        return Ok(Prepared::Refused(vec![no_review]));
    };
    if installed.hash != listing.hash {
        return Ok(Prepared::Refused(vec![no_review]));
    }
    let listed_review = listed_review.clone();
    let listing = listing.clone();

    let dir = loadout_dir(home, name);
    let previous = if is_real_dir(&dir) {
        let origin = read_origin(&dir);
        let intact = origin
            .as_ref()
            .is_ok_and(|origin| verify(&dir, origin).is_ok());
        if intact && origin.as_ref().is_ok_and(|o| o.pack_hash == installed.hash) {
            return Ok(Prepared::UpToDate);
        }
        let disk = state::read_disk(&dir)?;
        let old = state::without_origin(&disk.files);
        let diff = diff_text(&old, &installed.files).ok();
        let (hash, added) = match origin {
            Ok(origin) => (Some(origin.pack_hash), Some(origin.added)),
            Err(_) => (None, None),
        };
        Some(Previous {
            hash,
            added,
            diff,
            disk: disk.hash,
        })
    } else if exists(&dir) {
        return Ok(Prepared::Refused(vec![format!(
            "installed/loadouts/{shown} is not a folder cyber wrote; remove it, then run cyber add {shown} again"
        )]));
    } else {
        None
    };

    let findings = scan_lines(&installed.files);
    Ok(Prepared::Ready(Box::new(Plan {
        name: name.to_owned(),
        installed,
        listing,
        listed_review,
        findings,
        previous,
    })))
}

pub fn review_request(plan: &Plan) -> LoadoutReviewRequest<'_> {
    LoadoutReviewRequest {
        name: &plan.name,
        files: &plan.installed.files,
        findings: &plan.findings,
        diff: plan.previous.as_ref().and_then(|p| p.diff.as_deref()),
    }
}

pub fn review_size(plan: &Plan) -> usize {
    loadout_message(&review_request(plan)).len()
}

pub fn review(cfg: &Config, plan: &Plan) -> Result<PackReview> {
    review_loadout(cfg, &review_request(plan), LOADOUT_REVIEWER)
        .map_err(|e| pack_err(format!("the review could not run: {e}")))
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) -> io::Result<()> {
    Ok(())
}

fn lock_tree(dir: &Path) -> Result<()> {
    let entries = fs::read_dir(dir).map_err(|e| Error::io_at(dir, e))?;
    for entry in entries {
        let path = entry.map_err(|e| Error::io_at(dir, e))?.path();
        let meta = fs::symlink_metadata(&path).map_err(|e| Error::io_at(&path, e))?;
        if meta.is_dir() {
            lock_tree(&path)?;
        } else if meta.is_file() {
            set_mode(&path, 0o444).map_err(|e| Error::io_at(&path, e))?;
        }
    }
    set_mode(dir, 0o555).map_err(|e| Error::io_at(dir, e))
}

fn unlock_tree(dir: &Path) -> Result<()> {
    set_mode(dir, 0o755).map_err(|e| Error::io_at(dir, e))?;
    let entries = fs::read_dir(dir).map_err(|e| Error::io_at(dir, e))?;
    for entry in entries {
        let path = entry.map_err(|e| Error::io_at(dir, e))?.path();
        let meta = fs::symlink_metadata(&path).map_err(|e| Error::io_at(&path, e))?;
        if meta.is_dir() {
            unlock_tree(&path)?;
        } else if meta.is_file() {
            set_mode(&path, 0o644).map_err(|e| Error::io_at(&path, e))?;
        }
    }
    Ok(())
}

fn discard(dir: &Path) {
    let _ = unlock_tree(dir);
    let _ = fs::remove_dir_all(dir);
}

struct Lock(PathBuf);

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn is_stale(path: &Path) -> bool {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|at| SystemTime::now().duration_since(at).ok())
        .is_some_and(|age| age > LOCK_STALE)
}

fn lock(home: &Path) -> Result<Lock> {
    let root = installed_root(home);
    crate::perms::create_private_dir(&root)?;
    let path = root.join(LOCK_FILE);
    let step = Duration::from_millis(50);
    let mut waited = Duration::ZERO;
    loop {
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                let _ = writeln!(file, "{}", std::process::id());
                return Ok(Lock(path));
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                if is_stale(&path) {
                    let _ = fs::remove_file(&path);
                    continue;
                }
                if waited >= LOCK_WAIT {
                    return Err(pack_err(
                        "another cyber add or cyber loadout remove holds installed/.lock; try again, or delete that file if none is running",
                    ));
                }
                thread::sleep(step);
                waited += step;
            }
            Err(e) => return Err(Error::io_at(&path, e)),
        }
    }
}

fn recover_locked(home: &Path) -> Result<Vec<String>> {
    recover_in(&loadouts_dir(home), valid_name, unlock_tree)
}

pub fn recover(home: &Path) -> Result<Vec<String>> {
    if !loadouts_dir(home).is_dir() {
        return Ok(Vec::new());
    }
    let _lock = lock(home)?;
    recover_locked(home)
}

fn origin_for(
    plan: &Plan,
    record: PackReview,
    added: OffsetDateTime,
    updated: OffsetDateTime,
) -> Origin {
    Origin {
        name: plan.name.clone(),
        version: CYBER_VERSION.to_owned(),
        source: OriginSource::Builtin {
            release: CYBER_VERSION.to_owned(),
        },
        commit: None,
        pack_hash: plan.installed.hash.clone(),
        files: state::receipt_files(&plan.installed.files),
        review: ReviewRef {
            id: record.id.clone(),
            verdict: record.verdict,
            at: record.at,
            record,
        },
        registry_review: Some(RegistryReviewRef {
            id: plan.listed_review.id.clone(),
            verdict: plan.listed_review.verdict,
            at: plan.listed_review.at,
        }),
        added,
        updated,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub dir: PathBuf,
    pub updated: bool,
    pub recovered: Vec<String>,
    pub log_error: Option<String>,
}

pub fn write(
    home: &Path,
    plan: &Plan,
    record: &PackReview,
    proof: PersonConfirmed,
) -> Result<Written> {
    let name = &plan.name;
    let wanted = Action::LoadoutInstall {
        name: name.clone(),
        hash: plan.installed.hash.clone(),
    };
    if *proof.action() != wanted {
        return Err(pack_err("the approval was for something else"));
    }
    if record.verdict != Verdict::Confirm {
        return Err(pack_err("the review did not confirm; nothing written"));
    }
    let loadouts = loadouts_dir(home);
    let _lock = lock(home)?;
    crate::perms::create_private_dir(&loadouts)?;
    let recovered = recover_locked(home)?;

    let target = loadouts.join(name);
    let now = OffsetDateTime::now_utc();
    let id = Ulid::generate();
    let (kind, added, before) = match &plan.previous {
        None => {
            if exists(&target) {
                return Err(pack_err(format!(
                    "{name} appeared during the review; run cyber add {name} again"
                )));
            }
            (".add-", now, None)
        }
        Some(previous) => {
            let disk = if is_real_dir(&target) {
                state::read_disk(&target)?.hash
            } else {
                String::new()
            };
            if disk != previous.disk {
                return Err(pack_err(format!(
                    "{name} changed during the review; run cyber add {name} again"
                )));
            }
            (
                ".update-",
                previous.added.unwrap_or(now),
                previous.hash.clone(),
            )
        }
    };
    let origin = origin_for(plan, record.clone(), added, now);
    let temp = loadouts.join(format!("{kind}{name}-{id}"));
    write_pack_dir(&temp, &plan.installed.files, &origin)?;
    if let Err(e) = lock_tree(&temp) {
        discard(&temp);
        return Err(e);
    }
    let updated = plan.previous.is_some();
    if updated {
        let old = loadouts.join(format!(".old-{name}-{id}"));
        if let Err(e) = fs::rename(&target, &old) {
            discard(&temp);
            return Err(Error::io_at(&target, e));
        }
        if let Err(e) = fs::rename(&temp, &target) {
            let _ = fs::rename(&old, &target);
            discard(&temp);
            return Err(Error::io_at(&target, e));
        }
        discard(&old);
    } else if let Err(e) = fs::rename(&temp, &target) {
        discard(&temp);
        return Err(Error::io_at(&target, e));
    }
    let log_error = person_log::append(
        home,
        now,
        proof.via(),
        &Entry::LoadoutInstall {
            name: name.clone(),
            before,
            after: plan.installed.hash.clone(),
        },
    )
    .err()
    .map(|e| e.to_string());
    Ok(Written {
        dir: target,
        updated,
        recovered,
        log_error,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removed {
    pub dir: PathBuf,
    pub recovered: Vec<String>,
    pub log_error: Option<String>,
}

pub fn remove(home: &Path, name: &str, proof: PersonConfirmed) -> Result<Removed> {
    let wanted = Action::LoadoutRemove {
        name: name.to_owned(),
    };
    if *proof.action() != wanted {
        return Err(pack_err("the approval was for something else"));
    }
    if !valid_name(name) || name == NONE {
        return Err(pack_err(format!("{} is not a loadout name", escape(name))));
    }
    let dir = loadout_dir(home, name);
    let missing = || {
        pack_err(format!(
            "no installed loadout named {}; cyber loadout list shows the installed ones",
            escape(name)
        ))
    };
    if !is_real_dir(&dir) {
        return Err(missing());
    }
    let _lock = lock(home)?;
    let recovered = recover_locked(home)?;
    if !is_real_dir(&dir) {
        return Err(missing());
    }
    let before = read_origin(&dir).map(|o| o.pack_hash).unwrap_or_default();
    unlock_tree(&dir)?;
    fs::remove_dir_all(&dir).map_err(|e| Error::io_at(&dir, e))?;
    let log_error = person_log::append(
        home,
        OffsetDateTime::now_utc(),
        proof.via(),
        &Entry::LoadoutRemove {
            name: name.to_owned(),
            before,
        },
    )
    .err()
    .map(|e| e.to_string());
    Ok(Removed {
        dir,
        recovered,
        log_error,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub description: Option<String>,
    pub instincts: Vec<(String, Vec<String>)>,
}

pub fn view(home: &Path, name: &str) -> std::result::Result<View, String> {
    let dir = loadout_dir(home, name);
    let read = |path: &Path| {
        fs::read_to_string(path)
            .map_err(|e| format!("{}: {e}", escape(&path.display().to_string())))
    };
    let file = dir.join("loadout.toml");
    let loadout = super::parse_loadout(&file, name, &read(&file)?).map_err(|e| e.to_string())?;
    let mut instincts = Vec::new();
    for instinct in &loadout.instincts {
        let file = dir.join("instincts").join(instinct).join("instinct.toml");
        let parsed =
            super::parse_instinct(&file, instinct, &read(&file)?).map_err(|e| e.to_string())?;
        instincts.push((instinct.clone(), parsed.skills));
    }
    Ok(View {
        description: loadout.description,
        instincts,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Installed(PathBuf),
    Updated(PathBuf),
    UpToDate,
    Refused,
}

pub struct Run<'a> {
    pub cfg: &'a Config,
    pub files: Files<'a>,
    pub rules: &'a Rules<'a>,
    pub precheck: Option<String>,
}

fn kib(bytes: usize) -> usize {
    bytes.div_ceil(1024)
}

pub fn run(
    run: &Run,
    name: &str,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
    proof: &dyn Fn(Action) -> std::result::Result<PersonConfirmed, String>,
) -> Result<Outcome> {
    let home = &run.cfg.home;
    for line in recover(home)? {
        writeln!(out, "{line}")?;
    }
    let plan = match prepare(home, name, run.files, run.rules)? {
        Prepared::Refused(lines) => {
            for line in lines {
                writeln!(out, "{line}")?;
            }
            return Ok(Outcome::Refused);
        }
        Prepared::UpToDate => {
            writeln!(
                out,
                "{} is up to date: the installed copy is cyber {CYBER_VERSION}'s",
                escape(name)
            )?;
            return Ok(Outcome::UpToDate);
        }
        Prepared::Ready(plan) => *plan,
    };
    if let Some(why) = &run.precheck {
        writeln!(out, "{why}")?;
        return Ok(Outcome::Refused);
    }
    let runner = runners::plan(run.cfg)
        .map_err(|e| pack_err(format!("the review could not run: {e}")))?
        .runner_name(Role::Review)
        .to_owned();
    writeln!(
        out,
        "reviewing {}: {} KiB, through {}",
        escape(name),
        kib(review_size(&plan)),
        escape(&runner)
    )?;
    out.flush()?;
    let record = review(run.cfg, &plan)?;
    if record.verdict != Verdict::Confirm {
        for line in review_lines(&record) {
            writeln!(out, "{line}")?;
        }
        writeln!(out, "refused: the review did not confirm; nothing written")?;
        return Ok(Outcome::Refused);
    }
    let shown = screen(&plan, &record);
    write!(out, "\n{}", shown.text)?;
    match approve(&plan, &shown, input, out)? {
        Answer::Approved => {}
        Answer::Declined(why) => {
            writeln!(out, "not installed ({why}); nothing written")?;
            return Ok(Outcome::Refused);
        }
    }
    let confirmed = match proof(Action::LoadoutInstall {
        name: plan.name.clone(),
        hash: plan.installed.hash.clone(),
    }) {
        Ok(confirmed) => confirmed,
        Err(why) => {
            writeln!(out, "{}; nothing written", escape(&why))?;
            return Ok(Outcome::Refused);
        }
    };
    let written = write(home, &plan, &record, confirmed)?;
    for line in &written.recovered {
        writeln!(out, "{line}")?;
    }
    if let Some(why) = &written.log_error {
        writeln!(
            out,
            "written, but the write log could not be updated: {}",
            escape(why)
        )?;
    }
    writeln!(
        out,
        "{} installed/loadouts/{}/",
        if written.updated { "updated" } else { "wrote" },
        escape(name)
    )?;
    Ok(if written.updated {
        Outcome::Updated(written.dir)
    } else {
        Outcome::Installed(written.dir)
    })
}

#[cfg(test)]
pub(crate) mod tests;
