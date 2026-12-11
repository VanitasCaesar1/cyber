//! Where a session worked: the one rule the hook and ingest share
//! (`docs/designs/coverage.md`, "Resolving a session's scope").
//!
//! [`resolve`] is a pure read of the disk. It runs no `git`, caches nothing
//! and reads no environment variable: `home`, the `$HOME` of rule 2, is
//! passed in. It never returns an error: a file it can't read, or won't
//! read, is treated as no repository.
//!
//! A repository's key comes from the folder's own files, so it is an
//! attribution label (what the coverage report groups by), never a
//! credential. Serving a session needs a folder, or a main root, under the
//! workspace's folder.

use std::fmt;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use time::OffsetDateTime;

use crate::org::common::Repo;
use crate::org::repo::normalise;

/// A read that ran past its deadline ([`within`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimedOut;

impl fmt::Display for TimedOut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("timed out")
    }
}

impl std::error::Error for TimedOut {}

/// Runs `f` on a second thread and waits at most `limit` for it: the one
/// way the hook reads a session's folder, which can sit on a stalled
/// network volume. Past the limit the thread is left to finish on its own
/// and the caller gets [`TimedOut`]; this bounds the wait, not the
/// process's exit, which a read stuck in the kernel can still hold up.
pub fn within<T: Send + 'static>(
    f: impl FnOnce() -> T + Send + 'static,
    limit: std::time::Duration,
) -> Result<T, TimedOut> {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("cyber-within".into())
        .spawn(move || {
            let _ = tx.send(f());
        })
        .map_err(|_| TimedOut)?;
    rx.recv_timeout(limit).map_err(|_| TimedOut)
}

/// The configured workspace's canonical folder, or `None` when none is
/// configured or it can't be canonicalised (a missing folder, a sleeping
/// volume). Nothing is cached, so a remounted volume is seen on the next
/// run.
pub fn canonical_workspace(cfg: &crate::config::Config) -> Option<PathBuf> {
    fs::canonicalize(cfg.workspace.as_ref()?).ok()
}

/// The biggest git file read: a regular file under 64 KiB.
const SMALL: u64 = 64 * 1024;

/// What names a repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepoKey {
    /// The normalised `origin` remote.
    Remote(Repo),
    /// The main root's folder, when there is no usable `origin`.
    Path(PathBuf),
}

impl fmt::Display for RepoKey {
    /// The remote's normalised form, or the folder's name for `Path`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RepoKey::Remote(repo) => f.write_str(repo.as_str()),
            RepoKey::Path(path) => match path.file_name() {
                Some(name) => f.write_str(&name.to_string_lossy()),
                None => write!(f, "{}", path.display()),
            },
        }
    }
}

/// Where a session's folder is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Where {
    /// In a git repository (or a worktree of one).
    Repository(RepoKey),
    /// In the configured workspace's folder, outside any repository.
    Workspace,
    /// Anywhere else.
    Person,
}

/// The answer for one session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub at: Where,
    /// The configured workspace's folder when the workspace serves the
    /// session, by either case of the serving rule, else `None`.
    pub workspace: Option<PathBuf>,
    /// The canonical folder.
    pub folder: Option<PathBuf>,
    /// The repository's main root, which the first prompt names the
    /// repository by.
    pub main_root: Option<PathBuf>,
    /// The folder holding the nearest `.git` (a worktree's own folder),
    /// which bounds the stand-down walk. [`from_stored`] leaves it `None`:
    /// ingest doesn't store it.
    pub checkout: Option<PathBuf>,
}

/// What ingest stores for a session, in `session_scopes`; nothing here
/// depends on the config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredScope {
    /// `repository-remote`, `repository-path`, `folder` or `unknown`.
    pub kind: String,
    /// The normalised remote, the main root, or the folder; none for
    /// `unknown`.
    pub key: Option<String>,
    /// The resolved folder, absolute; none for `unknown`.
    pub folder: Option<PathBuf>,
    /// A repository's main root, absolute.
    pub root: Option<PathBuf>,
    pub resolved_at: OffsetDateTime,
}

/// A file read only when it is a regular file under 64 KiB, else `None`:
/// a FIFO, a device or a big file is never opened, so a folder can't make
/// the hook block or read a large file.
pub fn read_small(path: &Path) -> Option<String> {
    match small(path) {
        Small::Text(text) => Some(text),
        Small::Absent | Small::Refused => None,
    }
}

/// What reading a git file found.
enum Small {
    Absent,
    /// Not a regular file, too big, or unreadable.
    Refused,
    Text(String),
}

fn small(path: &Path) -> Small {
    let meta = match fs::metadata(path) {
        Ok(meta) => meta,
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
            ) =>
        {
            return Small::Absent
        }
        Err(_) => return Small::Refused,
    };
    if !meta.is_file() || meta.len() >= SMALL {
        return Small::Refused;
    }
    let Ok(file) = fs::File::open(path) else {
        return Small::Refused;
    };
    let mut bytes = Vec::new();
    if file.take(SMALL).read_to_end(&mut bytes).is_err() || bytes.len() as u64 >= SMALL {
        return Small::Refused;
    }
    Small::Text(String::from_utf8_lossy(&bytes).into_owned())
}

/// The `url` of `[remote "origin"]` in a git config, as written. Other
/// remotes, and keys that merely start with `url`, are skipped.
pub(crate) fn origin_url(config: &str) -> Option<String> {
    let mut inside = false;
    for line in config.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            inside = t == "[remote \"origin\"]";
        } else if inside {
            if let Some((k, v)) = t.split_once('=') {
                if k.trim() == "url" {
                    return Some(v.trim().to_owned());
                }
            }
        }
    }
    None
}

/// Rules 1 to 6 of the design, then the serving test. `workspace` is the
/// configured workspace's canonical folder, taken as given. `home` is the
/// `$HOME` of rule 2; `None` walks up to `/` with no `$HOME` rule.
pub fn resolve(workspace: Option<&Path>, cwd: &Path, home: Option<&Path>) -> Resolved {
    let (folder, found) = search(cwd, home);
    answer(workspace, folder, found)
}

/// The first root the workspace serves, else the first that resolves to a
/// repository, else `Person` (for Cursor, whose input lists several roots).
pub fn resolve_roots(workspace: Option<&Path>, roots: &[PathBuf], home: Option<&Path>) -> Resolved {
    let all: Vec<Resolved> = roots
        .iter()
        .map(|root| resolve(workspace, root, home))
        .collect();
    let first_served = all.iter().position(|r| r.workspace.is_some());
    let first_repository = all
        .iter()
        .position(|r| matches!(r.at, Where::Repository(_)));
    match first_served.or(first_repository) {
        Some(at) => all.into_iter().nth(at).expect("an index of the list"),
        None => all.into_iter().next().unwrap_or(Resolved {
            at: Where::Person,
            workspace: None,
            folder: None,
            main_root: None,
            checkout: None,
        }),
    }
}

pub fn repo_matches(entry: &str, root: &Path, key: &RepoKey) -> bool {
    if entry.starts_with('/') || entry.starts_with('~') {
        let expanded = match entry.strip_prefix('~') {
            Some(rest) => {
                let home = std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .unwrap_or_default();
                home.join(rest.trim_start_matches('/'))
            }
            None => PathBuf::from(entry),
        };
        let canonical = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        return canonical(&expanded) == canonical(root);
    }
    match (remote_entry(entry), key) {
        (Some(want), RepoKey::Remote(have)) => &want == have,
        _ => false,
    }
}

fn remote_entry(entry: &str) -> Option<Repo> {
    normalise(entry)
        .or_else(|_| normalise(&format!("https://{entry}")))
        .ok()
}

pub fn is_repo_entry(entry: &str) -> bool {
    entry.starts_with('/') || entry.starts_with('~') || remote_entry(entry).is_some()
}

/// The repository holding `dir`: its main root and key.
pub fn repository(dir: &Path, home: Option<&Path>) -> Option<(PathBuf, RepoKey)> {
    search(dir, home).1.map(|f| (f.main_root, f.key))
}

/// What ingest stores for a session that worked in `dir`. Kind `folder`,
/// with the folder as key, whenever the search found no repository. (A
/// session whose transcript has no folder is `unknown`, which the caller
/// builds.)
pub fn stored(dir: &Path, home: Option<&Path>) -> StoredScope {
    let (folder, found) = search(dir, home);
    let resolved_at = OffsetDateTime::now_utc();
    match found {
        Some(Found {
            main_root,
            key: RepoKey::Remote(repo),
            ..
        }) => StoredScope {
            kind: "repository-remote".to_owned(),
            key: Some(repo.as_str().to_owned()),
            folder: Some(folder),
            root: Some(main_root),
            resolved_at,
        },
        Some(Found { main_root, .. }) => StoredScope {
            kind: "repository-path".to_owned(),
            key: Some(main_root.to_string_lossy().into_owned()),
            folder: Some(folder),
            root: Some(main_root),
            resolved_at,
        },
        None => StoredScope {
            kind: "folder".to_owned(),
            key: Some(folder.to_string_lossy().into_owned()),
            folder: Some(folder),
            root: None,
            resolved_at,
        },
    }
}

/// What `resolve` gave, derived from a stored row and today's workspace:
/// `Workspace`, `Person` and serving come from the stored paths and the
/// two serving tests, so a changed workspace leaves no stale rows. It
/// needs no `home`: the paths were resolved at ingest.
pub fn from_stored(workspace: Option<&Path>, s: &StoredScope) -> Resolved {
    let key = match (s.kind.as_str(), &s.key) {
        ("repository-remote", Some(key)) => Repo::try_from(key.clone())
            .ok()
            .map(RepoKey::Remote)
            .or_else(|| s.root.clone().map(RepoKey::Path)),
        ("repository-path", key) => s
            .root
            .clone()
            .or_else(|| key.as_deref().map(PathBuf::from))
            .map(RepoKey::Path),
        _ => None,
    };
    let found = key.map(|key| Found {
        main_root: s.root.clone().unwrap_or_default(),
        key,
        checkout: PathBuf::new(),
    });
    let Some(folder) = s.folder.clone() else {
        return Resolved {
            at: Where::Person,
            workspace: None,
            folder: None,
            main_root: None,
            checkout: None,
        };
    };
    let mut resolved = answer(workspace, folder, found);
    resolved.checkout = None;
    resolved
}

/// The two serving tests and rules 5 and 6, once a repository search has
/// ended.
fn answer(workspace: Option<&Path>, folder: PathBuf, found: Option<Found>) -> Resolved {
    let serves = workspace.filter(|w| {
        folder.starts_with(w) || found.as_ref().is_some_and(|f| f.main_root.starts_with(w))
    });
    let at = match &found {
        Some(f) => Where::Repository(f.key.clone()),
        None if serves.is_some() => Where::Workspace,
        None => Where::Person,
    };
    Resolved {
        at,
        workspace: serves.map(Path::to_path_buf),
        folder: Some(folder),
        main_root: found.as_ref().map(|f| f.main_root.clone()),
        checkout: found.map(|f| f.checkout),
    }
}

/// A repository found on the walk.
struct Found {
    main_root: PathBuf,
    key: RepoKey,
    checkout: PathBuf,
}

/// Rules 1 to 4 for a folder: its canonical path, and the repository
/// holding it. A folder that no longer exists ends the repository search
/// with none found.
fn search(cwd: &Path, home: Option<&Path>) -> (PathBuf, Option<Found>) {
    let (folder, exists) = canonical(cwd);
    if !exists {
        return (folder, None);
    }
    let home = home.map(|h| canonical(h).0);
    let found = find(&folder, home.as_deref());
    (folder, found)
}

/// Rule 1: the folder, absolute with its symlinks resolved, and whether it
/// exists. A folder that no longer exists keeps its deepest existing
/// ancestor's real path and the rest as written, so the serving tests
/// still have a path to compare.
fn canonical(path: &Path) -> (PathBuf, bool) {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    if let Ok(real) = fs::canonicalize(&absolute) {
        return (real, true);
    }
    let mut base = PathBuf::new();
    for part in absolute.components() {
        match part {
            Component::ParentDir => {
                base.pop();
            }
            Component::CurDir => {}
            part => base.push(part),
        }
    }
    let mut rest = Vec::new();
    while !base.as_os_str().is_empty() {
        if let Ok(real) = fs::canonicalize(&base) {
            let joined = rest.iter().rev().fold(real, |acc, part| acc.join(part));
            return (joined, false);
        }
        match base.file_name().map(ToOwned::to_owned) {
            Some(name) => {
                rest.push(name);
                base.pop();
            }
            None => break,
        }
    }
    (absolute, false)
}

/// Rules 2 to 4: walk up from `folder` for the nearest `.git`, stopping
/// at `home` (a dotfiles repository is not a project) and never reading
/// `/.git`. A `.git` that can't be used ends the search: the folder is not
/// in a repository, and rules 5 and 6 decide.
fn find(folder: &Path, home: Option<&Path>) -> Option<Found> {
    for dir in folder.ancestors() {
        if dir.parent().is_none() || Some(dir) == home {
            return None;
        }
        let dot = dir.join(".git");
        match fs::symlink_metadata(&dot) {
            Ok(_) => return found_at(dir, &dot),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) => {}
            Err(_) => return None,
        }
    }
    None
}

/// The repository whose `.git` is `dot`, in `dir`.
fn found_at(dir: &Path, dot: &Path) -> Option<Found> {
    let meta = fs::metadata(dot).ok()?;
    if meta.is_dir() {
        return with_key(dir.to_path_buf(), dot, dir);
    }
    if !meta.is_file() {
        return None;
    }
    let text = read_small(dot)?;
    let named = text.lines().next()?.strip_prefix("gitdir:")?.trim();
    if named.is_empty() {
        return None;
    }
    let gitdir = fs::canonicalize(dir.join(named)).ok()?;
    if !fs::metadata(&gitdir).ok()?.is_dir() {
        return None;
    }
    match small(&gitdir.join("commondir")) {
        // A submodule, or a `--separate-git-dir` checkout: the folder is
        // its own main root.
        Small::Absent => with_key(dir.to_path_buf(), &gitdir, dir),
        Small::Refused => None,
        Small::Text(common) => {
            // A worktree, accepted only when git's own layout holds: its
            // git folder sits in the main repository's `worktrees/`, and
            // links back to this folder's `.git`.
            let common = fs::canonicalize(gitdir.join(common.trim())).ok()?;
            let worktrees = fs::canonicalize(common.join("worktrees")).ok()?;
            if gitdir.parent()? != worktrees {
                return None;
            }
            let Small::Text(back) = small(&gitdir.join("gitdir")) else {
                return None;
            };
            let back = fs::canonicalize(gitdir.join(back.trim())).ok()?;
            if back != fs::canonicalize(dot).ok()? {
                return None;
            }
            let main_root = common.parent()?.to_path_buf();
            with_key(main_root, &common, dir)
        }
    }
}

/// Rule 4: the key, from the first `origin` URL in the git folder's own
/// `config`. No `origin`, or one `normalise` refuses, is the main root's
/// path. A `config` that is refused ends the search.
fn with_key(main_root: PathBuf, git: &Path, checkout: &Path) -> Option<Found> {
    let url = match small(&git.join("config")) {
        Small::Text(config) => origin_url(&config),
        Small::Absent => None,
        Small::Refused => return None,
    };
    let key = url
        .and_then(|url| normalise(&url).ok())
        .map(RepoKey::Remote)
        .unwrap_or_else(|| RepoKey::Path(main_root.clone()));
    Some(Found {
        main_root,
        key,
        checkout: checkout.to_path_buf(),
    })
}

#[cfg(test)]
mod tests;
