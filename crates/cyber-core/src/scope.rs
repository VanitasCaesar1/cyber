use std::fmt;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use time::OffsetDateTime;

use crate::config::Entry;
use crate::org::common::Repo;
use crate::org::repo::normalise;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimedOut;

impl fmt::Display for TimedOut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("timed out")
    }
}

impl std::error::Error for TimedOut {}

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

pub fn canonical_workspaces(cfg: &crate::config::Config) -> Vec<Entry> {
    cfg.workspaces
        .iter()
        .filter_map(|e| {
            Some(Entry {
                path: fs::canonicalize(&e.path).ok()?,
                from_key: e.from_key,
            })
        })
        .collect()
}

pub fn single(workspace: Option<&Path>) -> Vec<Entry> {
    workspace
        .map(|path| Entry {
            path: path.to_path_buf(),
            from_key: true,
        })
        .into_iter()
        .collect()
}

const SMALL: u64 = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepoKey {
    Remote(Repo),
    Path(PathBuf),
}

impl RepoKey {
    pub fn key(&self) -> String {
        match self {
            RepoKey::Remote(repo) => repo.as_str().to_owned(),
            RepoKey::Path(path) => path.to_string_lossy().into_owned(),
        }
    }
}

impl fmt::Display for RepoKey {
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Where {
    Repository(RepoKey),
    Workspace,
    Person,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub at: Where,
    pub workspace: Option<PathBuf>,
    pub folder: Option<PathBuf>,
    pub main_root: Option<PathBuf>,
    pub checkout: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredScope {
    pub kind: String,
    pub key: Option<String>,
    pub folder: Option<PathBuf>,
    pub root: Option<PathBuf>,
    pub resolved_at: OffsetDateTime,
}

pub fn read_small(path: &Path) -> Option<String> {
    match small(path) {
        Small::Text(text) => Some(text),
        Small::Absent | Small::Refused => None,
    }
}

enum Small {
    Absent,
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

pub fn resolve(entries: &[Entry], cwd: &Path, home: Option<&Path>) -> Resolved {
    let (folder, found) = search(cwd, home);
    answer(entries, folder, found)
}

pub fn resolve_roots(entries: &[Entry], roots: &[PathBuf], home: Option<&Path>) -> Resolved {
    let all: Vec<Resolved> = roots
        .iter()
        .map(|root| resolve(entries, root, home))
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

pub fn repository(dir: &Path, home: Option<&Path>) -> Option<(PathBuf, RepoKey)> {
    search(dir, home).1.map(|f| (f.main_root, f.key))
}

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

pub fn from_stored(entries: &[Entry], s: &StoredScope) -> Resolved {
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
    let mut resolved = answer(entries, folder, found);
    resolved.checkout = None;
    resolved
}

fn serving<'a>(entries: &'a [Entry], folder: &Path, main_root: Option<&Path>) -> Option<&'a Path> {
    let mut best: Option<&Path> = None;
    for entry in entries {
        let path = entry.path.as_path();
        if !(folder.starts_with(path) || main_root.is_some_and(|m| m.starts_with(path))) {
            continue;
        }
        if best.is_none_or(|b| path.components().count() > b.components().count()) {
            best = Some(path);
        }
    }
    best
}

fn answer(entries: &[Entry], folder: PathBuf, found: Option<Found>) -> Resolved {
    let serves = serving(
        entries,
        &folder,
        found.as_ref().map(|f| f.main_root.as_path()),
    );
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

struct Found {
    main_root: PathBuf,
    key: RepoKey,
    checkout: PathBuf,
}

fn search(cwd: &Path, home: Option<&Path>) -> (PathBuf, Option<Found>) {
    let (folder, exists) = canonical(cwd);
    if !exists {
        return (folder, None);
    }
    let home = home.map(|h| canonical(h).0);
    let found = find(&folder, home.as_deref());
    (folder, found)
}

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
        Small::Absent => with_key(dir.to_path_buf(), &gitdir, dir),
        Small::Refused => None,
        Small::Text(common) => {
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
