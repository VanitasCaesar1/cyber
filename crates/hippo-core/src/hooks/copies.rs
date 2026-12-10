//! Project copies (`docs/designs/coverage.md`, Installing everywhere):
//! hippo's hooks in a project's `.claude/settings.local.json` or
//! `.claude/settings.json`, where hippo wrote them before the user-level
//! hook.
//!
//! [`project_copies`] finds them and writes nothing. It looks in the
//! configured workspace, in the folders sessions ran in (the index's
//! `session_scopes`) and, for sessions indexed before that table, in one
//! transcript's folder per transcript directory. Only an exact copy in the
//! workspace's own `settings.local.json` is ever removable, and only while
//! no Claude Code profile is `off` or `excluded`; every other copy is kept
//! and listed with why ([`KeptWhy`]). [`remove_copies`] removes exactly
//! the copies it is given, and nothing else in the file. No step runs
//! `git`.
//!
//! The filesystem work runs on a worker thread under one deadline
//! ([`crate::scope::within`]): a project on a stalled volume makes the scan
//! `unfinished`, never slow, and an unfinished scan removes nothing.

use std::collections::{BTreeMap, HashSet};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;

use super::{
    command_program, is_ours, plan_with, Agent, AgentDirs, KeptCopy, KeptWhy, ProjectCopy,
    RowAgent, RowState, StatusRow, HOOKS, J,
};
use crate::config::Config;
use crate::error::Result;
use crate::index::Index;
use crate::names;
use crate::rollup::Rollup;

/// How long the scan may take before it stops and says so.
pub const SCAN_LIMIT: Duration = Duration::from_secs(2);

/// What the scan found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CopyReport {
    /// Exact copies in the workspace's `settings.local.json`, which an
    /// install that covers Claude Code removes. After
    /// [`remove_project_copies`] removed them, the ones it removed.
    pub removable: Vec<ProjectCopy>,
    /// Every other copy, with why it stays.
    pub kept: Vec<KeptCopy>,
    /// Project settings files the scan refused: a FIFO, a device, a file
    /// over 64 KiB.
    pub unreadable: Vec<PathBuf>,
    /// The scan stopped at its deadline; what it lists is what it reached.
    pub unfinished: bool,
    /// For each of `removable`, whether it names a binary other than the
    /// chosen one.
    other_binary: Vec<bool>,
}

impl CopyReport {
    /// Every copy, as `status --all --json` and the app list them: the
    /// removable ones first (`removable: true`, `why` `other-binary` when
    /// one names a binary other than the chosen one), then the kept ones.
    pub fn listed(&self) -> Vec<KeptCopy> {
        let mut out: Vec<KeptCopy> = self
            .removable
            .iter()
            .zip(&self.other_binary)
            .map(|(c, &other)| KeptCopy {
                file: c.file.clone(),
                event: c.event.clone(),
                command: c.command.clone(),
                why: other.then_some(KeptWhy::OtherBinary),
                removable: true,
            })
            .collect();
        out.extend(self.kept.iter().cloned());
        out
    }

    /// The removable copies as kept ones, for a run that leaves them (not
    /// confirmed, or an uninstall): still `removable`, since a confirmed
    /// install removes them.
    pub(crate) fn removable_as_kept(&self) -> Vec<KeptCopy> {
        self.listed()
            .into_iter()
            .take(self.removable.len())
            .collect()
    }
}

/// A place the scan looks: a folder, or a transcript whose folder the
/// worker reads head-only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Candidate {
    Folder(PathBuf),
    Transcript {
        tool: String,
        id: String,
        path: PathBuf,
    },
}

/// What the worker needs, owned.
#[derive(Debug, Clone)]
pub(crate) struct ScanCtx {
    pub dirs: AgentDirs,
    /// The installing hippo home.
    pub home: PathBuf,
    pub chosen_bin: PathBuf,
    /// The configured workspace's canonical folder.
    pub workspace: Option<PathBuf>,
    /// A Claude Code profile is `off` or `excluded`: the workspace's exact
    /// copy then stays (`profile-off`).
    pub profile_off: bool,
}

impl ScanCtx {
    /// The home an unprefixed hook serves when no variable is set: the home
    /// rule's `~/.hippo` if it is set up, else `~/.cyber`.
    fn default_home(&self) -> Option<PathBuf> {
        names::home(None, None, self.dirs.user_home.as_deref())
    }
}

/// Finds the project copies, writing nothing. `rows` are
/// [`super::status_all`]'s; `chosen_bin` is the binary an install would
/// write ([`super::chosen_binary`]), which each copy's is compared with by
/// canonical path.
pub fn project_copies(
    home: &Path,
    dirs: &AgentDirs,
    cfg: &Config,
    rollup: Option<&Rollup>,
    index: Option<&Index>,
    rows: &[StatusRow],
    chosen_bin: &Path,
) -> CopyReport {
    let ctx = ScanCtx {
        dirs: dirs.clone(),
        home: home.to_path_buf(),
        chosen_bin: chosen_bin.to_path_buf(),
        workspace: crate::scope::canonical_workspace(cfg),
        profile_off: rows.iter().any(|r| {
            r.agent == RowAgent::ClaudeCode && matches!(r.state, RowState::Off | RowState::Excluded)
        }),
    };
    scan_copies(
        candidates(cfg, rollup, index),
        ctx,
        crate::scope::read_small,
        SCAN_LIMIT,
    )
}

/// [`project_copies`], then, unless `dry_run`, without `yes` or when the
/// scan is unfinished, the removable copies removed. When it removed them,
/// the report's `removable` holds the copies removed.
#[allow(clippy::too_many_arguments)]
pub fn remove_project_copies(
    home: &Path,
    dirs: &AgentDirs,
    cfg: &Config,
    rollup: Option<&Rollup>,
    index: Option<&Index>,
    rows: &[StatusRow],
    chosen_bin: &Path,
    yes: bool,
    dry_run: bool,
) -> Result<CopyReport> {
    let report = project_copies(home, dirs, cfg, rollup, index, rows, chosen_bin);
    remove_found(report, yes, dry_run)
}

/// Removes `report`'s removable copies unless `dry_run`, without `yes`, or
/// when the scan is unfinished.
fn remove_found(mut report: CopyReport, yes: bool, dry_run: bool) -> Result<CopyReport> {
    if dry_run || !yes || report.unfinished {
        return Ok(report);
    }
    let mut by_file: BTreeMap<PathBuf, Vec<ProjectCopy>> = BTreeMap::new();
    for c in &report.removable {
        by_file.entry(c.file.clone()).or_default().push(c.clone());
    }
    let mut removed = Vec::new();
    for (file, copies) in by_file {
        removed.extend(remove_copies(&file, &copies)?);
    }
    report.other_binary = removed
        .iter()
        .map(|c| {
            report
                .removable
                .iter()
                .zip(&report.other_binary)
                .find(|(r, _)| *r == c)
                .is_some_and(|(_, &o)| o)
        })
        .collect();
    report.removable = removed;
    Ok(report)
}

/// Removes from `file` each of `copies` that is still there as an exact
/// copy (the same event and command, the shape hippo writes), dropping a
/// group left with no hooks and an event left with no groups. Every other
/// key and entry stays; nothing is written when nothing matched. Returns
/// the copies removed.
pub fn remove_copies(file: &Path, copies: &[ProjectCopy]) -> Result<Vec<ProjectCopy>> {
    let mut removed: Vec<ProjectCopy> = Vec::new();
    let plan = plan_with(file, |tree| {
        let mut events_touched: Vec<&'static str> = Vec::new();
        let Some(J::Object(events)) = tree.get_mut("hooks") else {
            return Ok((Vec::new(), Vec::new(), Vec::new()));
        };
        for &(event, sub) in &HOOKS {
            let wanted: Vec<&ProjectCopy> = copies.iter().filter(|c| c.event == event).collect();
            if wanted.is_empty() {
                continue;
            }
            let Some((_, J::Array(groups))) = events.iter_mut().find(|(k, _)| k == event) else {
                continue;
            };
            let mut any = false;
            for group in groups.iter_mut() {
                let plain = group_is_plain(group);
                let Some(J::Array(hooks)) = group.get_mut("hooks") else {
                    continue;
                };
                hooks.retain(|h| {
                    let hit = plain
                        && hook_is_plain(h)
                        && command_of(h).is_some_and(|cmd| {
                            command_shape(cmd, sub).is_some()
                                && wanted.iter().any(|c| c.command == cmd)
                        });
                    if hit {
                        let cmd = command_of(h).unwrap_or_default().to_owned();
                        if !removed.iter().any(|r| r.event == event && r.command == cmd) {
                            removed.push(ProjectCopy {
                                file: file.to_path_buf(),
                                event: event.to_owned(),
                                command: cmd,
                            });
                        }
                        any = true;
                    }
                    !hit
                });
            }
            if any {
                groups.retain(|g| !matches!(g.get("hooks"), Some(J::Array(h)) if h.is_empty()));
                events_touched.push(event);
            }
        }
        if !events_touched.is_empty() {
            events.retain(|(_, v)| !matches!(v, J::Array(items) if items.is_empty()));
        }
        Ok((Vec::new(), Vec::new(), events_touched))
    })?;
    if plan.change != "none" {
        plan.apply()?;
    }
    Ok(removed)
}

/// The places to scan, read on the calling thread: the workspace, the
/// folders sessions ran in, and one transcript per transcript directory
/// for sessions with no scope row, skipping sub-agent and automated ones
/// and transcripts under `exclude_roots`.
fn candidates(cfg: &Config, rollup: Option<&Rollup>, index: Option<&Index>) -> Vec<Candidate> {
    let mut out = Vec::new();
    if let Some(ws) = &cfg.workspace {
        out.push(Candidate::Folder(ws.clone()));
    }
    let Some(index) = index else {
        return out;
    };
    out.extend(
        index
            .scope_folders()
            .unwrap_or_default()
            .into_iter()
            .map(Candidate::Folder),
    );
    let scoped = index.scopes().unwrap_or_default();
    let excluded: Vec<PathBuf> = cfg.exclude_roots.iter().map(PathBuf::from).collect();
    let mut by_dir: BTreeMap<PathBuf, Vec<(String, String, PathBuf)>> = BTreeMap::new();
    for (id, (tool, path)) in index.sources().unwrap_or_default() {
        if scoped.contains_key(&id) || crate::adapters::is_excluded(&path, &excluded) {
            continue;
        }
        if path.components().any(|c| c.as_os_str() == "subagents") {
            continue;
        }
        let Some(dir) = path.parent() else { continue };
        by_dir
            .entry(dir.to_path_buf())
            .or_default()
            .push((id, tool, path));
    }
    for (_, mut sessions) in by_dir {
        sessions.sort();
        let pick = sessions.into_iter().find(|(id, _, _)| {
            let facts = rollup.and_then(|r| r.session(id).ok().flatten());
            !facts.is_some_and(|f| f.parent.is_some() || f.automated)
        });
        if let Some((id, tool, path)) = pick {
            out.push(Candidate::Transcript { tool, id, path });
        }
    }
    out
}

/// Scans `candidates` on a worker thread, under `limit`, reading each
/// settings file with `read`. Past the limit it returns what the worker
/// classified so far, marked `unfinished`.
pub(crate) fn scan_copies(
    candidates: Vec<Candidate>,
    ctx: ScanCtx,
    read: impl Fn(&Path) -> Option<String> + Send + 'static,
    limit: Duration,
) -> CopyReport {
    let shared = Arc::new(Mutex::new(CopyReport::default()));
    let worker = Arc::clone(&shared);
    let done = crate::scope::within(move || scan(&candidates, &ctx, &read, &worker), limit);
    let mut report = shared.lock().map(|r| r.clone()).unwrap_or_default();
    if done.is_err() {
        report.unfinished = true;
    }
    report
}

fn scan(
    candidates: &[Candidate],
    ctx: &ScanCtx,
    read: &dyn Fn(&Path) -> Option<String>,
    out: &Mutex<CopyReport>,
) {
    let user_home = ctx
        .dirs
        .user_home
        .as_ref()
        .and_then(|h| fs::canonicalize(h).ok());
    let mut seen: HashSet<PathBuf> = HashSet::new();
    for candidate in candidates {
        let folder = match candidate {
            Candidate::Folder(f) => f.clone(),
            Candidate::Transcript { tool, id, path } => {
                let origin = crate::session_meta::origin(id, tool, path);
                if origin.parent.is_some() || origin.automated {
                    continue;
                }
                let cwd = crate::adapters::all()
                    .into_iter()
                    .find(|a| a.tool().as_str() == tool)
                    .and_then(|a| a.cwd(id, path))
                    .or(origin.cwd);
                let Some(cwd) = cwd else { continue };
                cwd
            }
        };
        // A folder that no longer exists is skipped, and so is $HOME.
        let Ok(folder) = fs::canonicalize(&folder) else {
            continue;
        };
        if Some(&folder) == user_home.as_ref() || !seen.insert(folder.clone()) {
            continue;
        }
        let in_workspace = ctx.workspace.as_ref() == Some(&folder);
        for (name, local) in [("settings.local.json", true), ("settings.json", false)] {
            let file = folder.join(".claude").join(name);
            let Some(text) = read(&file) else {
                if fs::symlink_metadata(&file).is_ok() {
                    if let Ok(mut r) = out.lock() {
                        r.unreadable.push(file);
                    }
                }
                continue;
            };
            let found = classify(&text, &file, in_workspace && local, ctx);
            if let Ok(mut r) = out.lock() {
                for (copy, verdict) in found {
                    match verdict {
                        Verdict::Removable { other_binary } => {
                            r.removable.push(copy);
                            r.other_binary.push(other_binary);
                        }
                        Verdict::Kept(why) => r.kept.push(KeptCopy {
                            file: copy.file,
                            event: copy.event,
                            command: copy.command,
                            why: Some(why),
                            removable: false,
                        }),
                    }
                }
            }
        }
    }
}

enum Verdict {
    Removable { other_binary: bool },
    Kept(KeptWhy),
}

/// Each hippo hook in one settings file's text, with its verdict.
/// `workspace_local` is true for the workspace's own
/// `settings.local.json`, the one file a copy is removed from.
fn classify(
    text: &str,
    file: &Path,
    workspace_local: bool,
    ctx: &ScanCtx,
) -> Vec<(ProjectCopy, Verdict)> {
    let Ok(tree @ J::Object(_)) = serde_json::from_str::<J>(text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for &(event, sub) in &HOOKS {
        let wanted = Agent::ClaudeCode.command("hippo", sub);
        let suffix = wanted.trim_start_matches("hippo ");
        let Some(J::Array(groups)) = tree.get("hooks").and_then(|h| h.get(event)) else {
            continue;
        };
        for group in groups {
            let plain_group = group_is_plain(group);
            let Some(J::Array(hooks)) = group.get("hooks") else {
                continue;
            };
            for h in hooks {
                if !is_ours(h, suffix) {
                    continue;
                }
                let Some(command) = command_of(h) else {
                    continue;
                };
                let verdict = judge(
                    command,
                    sub,
                    plain_group && hook_is_plain(h),
                    workspace_local,
                    ctx,
                );
                out.push((
                    ProjectCopy {
                        file: file.to_path_buf(),
                        event: event.to_owned(),
                        command: command.to_owned(),
                    },
                    verdict,
                ));
            }
        }
    }
    out
}

/// The verdict on one hippo hook: the first reason that applies, in the
/// order `other-home`, `pinned-home`, `other-binary`, `edited`, then, for
/// an exact copy, removable in the workspace's `settings.local.json`
/// unless a profile is off (`profile-off`), else `elsewhere`.
fn judge(command: &str, sub: &str, plain: bool, workspace_local: bool, ctx: &ScanCtx) -> Verdict {
    let (pinned, rest) = split_home(command);
    if let Some(pinned) = &pinned {
        if !same(pinned, &ctx.home) {
            return Verdict::Kept(KeptWhy::OtherHome);
        }
        if !ctx.default_home().is_some_and(|d| same(&d, &ctx.home)) {
            return Verdict::Kept(KeptWhy::PinnedHome);
        }
    }
    let program = command_shape(rest, sub);
    let other_binary = match program.as_deref().or(command_program(rest).as_deref()) {
        Some(p) => !same(Path::new(p), &ctx.chosen_bin),
        None => true,
    };
    if program.is_none() || !plain {
        return Verdict::Kept(if other_binary {
            KeptWhy::OtherBinary
        } else {
            KeptWhy::Edited
        });
    }
    if workspace_local && !ctx.profile_off {
        return Verdict::Removable { other_binary };
    }
    Verdict::Kept(if other_binary {
        KeptWhy::OtherBinary
    } else if workspace_local {
        KeptWhy::ProfileOff
    } else {
        KeptWhy::Elsewhere
    })
}

/// Whether `command` is pinned with a `HIPPO_HOME=<path>` prefix that an
/// exported `CYBER_HOME` (`cyber_home`, as set and not empty) overrides: the
/// home rule reads `CYBER_HOME` first, so a hook run where it is exported
/// serves that folder, not the pinned one. False when both name one folder.
pub fn pin_overridden(command: &str, cyber_home: Option<&OsStr>) -> bool {
    let Some(cyber) = cyber_home.filter(|c| !c.is_empty()) else {
        return false;
    };
    split_home(command)
        .0
        .is_some_and(|pinned| !same(&pinned, Path::new(cyber)))
}

/// A command's `HIPPO_HOME=<path> ` prefix, if any, and the rest.
fn split_home(command: &str) -> (Option<PathBuf>, &str) {
    let command = command.trim_start();
    let Some(rest) = command.strip_prefix("HIPPO_HOME=") else {
        return (None, command);
    };
    let (value, after) = match rest.strip_prefix('\'') {
        Some(quoted) => match quoted.find('\'') {
            Some(end) => (&quoted[..end], &quoted[end + 1..]),
            None => return (None, command),
        },
        None => match rest.find(char::is_whitespace) {
            Some(end) => (&rest[..end], &rest[end..]),
            None => return (None, command),
        },
    };
    (Some(PathBuf::from(value)), after.trim_start())
}

/// The program, when `command` is exactly what hippo writes for `sub`: a
/// `hippo` binary, shell-quoted as hippo quotes it, running `hook <sub>`.
fn command_shape(command: &str, sub: &str) -> Option<String> {
    let (_, rest) = split_home(command);
    let program = command_program(rest)?;
    let named_ours = names::is_program_path(&program);
    (named_ours && rest == Agent::ClaudeCode.command(&program, sub)).then_some(program)
}

fn command_of(h: &J) -> Option<&str> {
    match h.get("command") {
        Some(J::Scalar(Value::String(c))) => Some(c),
        _ => None,
    }
}

/// A group with no key but `hooks`, as hippo writes it.
fn group_is_plain(group: &J) -> bool {
    matches!(group, J::Object(keys) if keys.iter().all(|(k, _)| k == "hooks"))
}

/// A hook with exactly `type: command` and its `command`.
fn hook_is_plain(h: &J) -> bool {
    match h {
        J::Object(keys) => {
            keys.len() == 2
                && keys.iter().all(|(k, v)| match k.as_str() {
                    "type" => *v == J::Scalar(Value::from("command")),
                    "command" => matches!(v, J::Scalar(Value::String(_))),
                    _ => false,
                })
        }
        _ => false,
    }
}

/// The same file or folder: by canonical path when both resolve, else by
/// the paths as given.
fn same(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

#[cfg(test)]
mod tests;
