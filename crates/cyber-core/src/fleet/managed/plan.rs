use std::fs;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

use super::files::{
    claude_drop_in, claude_plugin_tree, codex_entries, codex_hash_of_entries, codex_merge,
    codex_pin, hash_bytes,
};
use super::map::{MappedUser, NodeMap};
use super::rule::{check, Accounts, Kind};
use super::{Env, ManagedAgent, Paths, Refusal, FILE_MODE};
use crate::names;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserArg {
    pub name: String,
    pub home: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StepKind {
    Whole,
    CodexEntries,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Step {
    pub path: PathBuf,
    pub kind: StepKind,
    pub new: Vec<u8>,
    pub old: Option<Vec<u8>>,
    pub hash: String,
}

impl Step {
    pub(crate) fn current(&self) -> bool {
        self.old.as_deref() == Some(self.new.as_slice()) && mode_is_right(&self.path)
    }
}

pub(crate) fn mode_is_right(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.mode() & 0o7777 == FILE_MODE)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub path: PathBuf,
    pub old: Option<String>,
    pub new: String,
}

impl Change {
    pub fn render(&self) -> String {
        let old = self.old.as_deref().unwrap_or("");
        let mut out = format!(
            "--- {}\n+++ {}\n",
            if self.old.is_some() {
                self.path.display().to_string()
            } else {
                "/dev/null".to_owned()
            },
            self.path.display()
        );
        let a: Vec<&str> = old.lines().collect();
        let b: Vec<&str> = self.new.lines().collect();
        let mut table = vec![vec![0usize; b.len() + 1]; a.len() + 1];
        for i in (0..a.len()).rev() {
            for j in (0..b.len()).rev() {
                table[i][j] = if a[i] == b[j] {
                    table[i + 1][j + 1] + 1
                } else {
                    table[i + 1][j].max(table[i][j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < a.len() || j < b.len() {
            if i < a.len() && j < b.len() && a[i] == b[j] {
                out.push_str(&format!(" {}\n", a[i]));
                i += 1;
                j += 1;
            } else if i < a.len() && (j == b.len() || table[i + 1][j] >= table[i][j + 1]) {
                out.push_str(&format!("-{}\n", a[i]));
                i += 1;
            } else {
                out.push_str(&format!("+{}\n", b[j]));
                j += 1;
            }
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagedPlan {
    pub(crate) paths: Paths,
    pub(crate) env: Env,
    pub(crate) steps: Vec<Step>,
    pub(crate) folders: Vec<PathBuf>,
    pub(crate) map: NodeMap,
    pub(crate) map_old: Option<String>,
}

impl ManagedPlan {
    pub fn paths(&self) -> &Paths {
        &self.paths
    }

    pub fn map(&self) -> &NodeMap {
        &self.map
    }

    pub fn diff(&self) -> Vec<Change> {
        let mut out: Vec<Change> = self
            .steps
            .iter()
            .filter(|s| !s.current())
            .map(|s| Change {
                path: s.path.clone(),
                old: s
                    .old
                    .as_ref()
                    .map(|b| String::from_utf8_lossy(b).into_owned()),
                new: String::from_utf8_lossy(&s.new).into_owned(),
            })
            .collect();
        let map_text = self.map.render();
        if self.map_old.as_deref() != Some(map_text.as_str()) {
            out.push(Change {
                path: self.paths.node_map.clone(),
                old: self.map_old.clone(),
                new: map_text,
            });
        }
        out
    }

    pub fn is_noop(&self) -> bool {
        self.diff().is_empty()
    }
}

fn read_old(path: &Path, exists: bool) -> Option<Vec<u8>> {
    if exists {
        fs::read(path).ok()
    } else {
        None
    }
}

fn owned(old: &Option<Vec<u8>>, new_hash: &str, recorded: Option<&str>) -> bool {
    match old {
        None => true,
        Some(bytes) => {
            let now = hash_bytes(bytes);
            now == new_hash || recorded == Some(now.as_str())
        }
    }
}

fn whole(path: PathBuf, text: String, old: Option<Vec<u8>>) -> Step {
    let hash = hash_bytes(text.as_bytes());
    Step {
        path,
        kind: StepKind::Whole,
        new: text.into_bytes(),
        old,
        hash,
    }
}

pub fn expected_hashes(
    paths: &Paths,
    agents: &[ManagedAgent],
    bin: &Path,
    guard_timeout_ms: u64,
) -> Vec<(PathBuf, String)> {
    let bin_text = bin.to_string_lossy().into_owned();
    let mut out = Vec::new();
    if agents.contains(&ManagedAgent::ClaudeCode) {
        let tree = claude_plugin_tree(&bin_text, guard_timeout_ms);
        for (path, text) in [
            (&paths.marketplace, tree.marketplace),
            (&paths.plugin_json, tree.plugin_json),
            (&paths.plugin_hooks, tree.hooks_json),
            (&paths.drop_in, claude_drop_in(&bin_text, guard_timeout_ms)),
        ] {
            out.push((path.clone(), hash_bytes(text.as_bytes())));
        }
    }
    if agents.contains(&ManagedAgent::Codex) {
        out.push((
            paths.codex_hooks.clone(),
            codex_hash_of_entries(&codex_entries(&bin_text, guard_timeout_ms)),
        ));
        out.push((paths.codex_pin.clone(), hash_bytes(codex_pin().as_bytes())));
    }
    out
}

pub fn plan(
    paths: &Paths,
    env: Env,
    accounts: &dyn Accounts,
    users: &[UserArg],
    agents: &[ManagedAgent],
    bin: &Path,
    guard_timeout_ms: u64,
) -> Result<ManagedPlan, Refusal> {
    if env.euid != env.trusted_owner {
        return Err(Refusal::NotRoot);
    }
    let mut resolved = Vec::new();
    for user in users {
        let account = accounts
            .lookup(&user.name)
            .ok_or_else(|| Refusal::UnknownUser(user.name.clone()))?;
        let home = user
            .home
            .clone()
            .unwrap_or_else(|| account.home.join(names::HOME_DIR));
        resolved.push((account.uid, user.name.clone(), home));
    }
    check(paths, env, bin, Kind::Binary)?;
    let bin_text = bin.to_string_lossy().into_owned();

    let map_checked = check(paths, env, &paths.node_map, Kind::Target)?;
    let map_old = read_old(&paths.node_map, map_checked.exists)
        .map(|b| String::from_utf8_lossy(&b).into_owned());
    let mut map = match &map_old {
        Some(text) => {
            NodeMap::parse(text).map_err(|_| Refusal::ForeignFile(paths.node_map.clone()))?
        }
        None => NodeMap::new(guard_timeout_ms),
    };
    map.guard_timeout_ms = guard_timeout_ms;

    let mut steps: Vec<Step> = Vec::new();
    let mut folders: Vec<PathBuf> = map_checked.missing.clone();
    let mut add_folders = |missing: &[PathBuf]| {
        for folder in missing {
            if !folders.contains(folder) {
                folders.push(folder.clone());
            }
        }
    };
    if agents.contains(&ManagedAgent::ClaudeCode) {
        let tree = claude_plugin_tree(&bin_text, guard_timeout_ms);
        let wanted = [
            (&paths.marketplace, tree.marketplace),
            (&paths.plugin_json, tree.plugin_json),
            (&paths.plugin_hooks, tree.hooks_json),
            (&paths.drop_in, claude_drop_in(&bin_text, guard_timeout_ms)),
        ];
        for (path, text) in wanted {
            let checked = check(paths, env, path, Kind::Target)?;
            add_folders(&checked.missing);
            let old = read_old(path, checked.exists);
            let step = whole(path.clone(), text, old);
            if !owned(&step.old, &step.hash, map.recorded(path)) {
                return Err(Refusal::ForeignFile(path.clone()));
            }
            steps.push(step);
        }
    }
    if agents.contains(&ManagedAgent::Codex) {
        let entries = codex_entries(&bin_text, guard_timeout_ms);
        let checked = check(paths, env, &paths.codex_hooks, Kind::Target)?;
        add_folders(&checked.missing);
        let old = read_old(&paths.codex_hooks, checked.exists);
        let existing = old
            .as_ref()
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default();
        let merged = codex_merge(&existing, &entries)
            .ok_or_else(|| Refusal::ForeignFile(paths.codex_hooks.clone()))?;
        steps.push(Step {
            path: paths.codex_hooks.clone(),
            kind: StepKind::CodexEntries,
            new: merged.into_bytes(),
            old,
            hash: codex_hash_of_entries(&entries),
        });

        let pin = check(paths, env, &paths.codex_pin, Kind::Target)?;
        let pin_old = read_old(&paths.codex_pin, pin.exists);
        let pin_step = whole(paths.codex_pin.clone(), codex_pin().to_owned(), pin_old);
        if owned(
            &pin_step.old,
            &pin_step.hash,
            map.recorded(&paths.codex_pin),
        ) {
            add_folders(&pin.missing);
            steps.push(pin_step);
        }
    }
    for (uid, name, home) in resolved {
        map.users.insert(
            uid,
            MappedUser {
                name,
                home: home.to_string_lossy().into_owned(),
                unattended: true,
            },
        );
    }
    for step in &steps {
        map.installed
            .insert(step.path.to_string_lossy().into_owned(), step.hash.clone());
    }
    for folder in &folders {
        let text = folder.to_string_lossy().into_owned();
        if !map.created.folders.contains(&text) {
            map.created.folders.push(text);
        }
    }
    Ok(ManagedPlan {
        paths: paths.clone(),
        env,
        steps,
        folders,
        map,
        map_old,
    })
}
