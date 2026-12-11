//! The kept rules and the ask's candidates, served from one derived file
//! (`docs/designs/rules-cache.md`): `$CYBER_HOME/cache/rules.json`. It is
//! not a record, holds nothing `lessons/` does not, and may be deleted at
//! any time; a hook with no usable cache reads the lessons, as before.

use std::collections::HashMap;
use std::os::unix::fs::MetadataExt as _;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::*;

/// The file's layout; a change to it makes every old cache a miss.
const FORMAT: u32 = 2;

/// The folder's mtime must be older than this before the stamp was taken to
/// be trusted, because a file system with coarse timestamps (FAT rounds to
/// 2 s) can hide a save in the same tick.
const RACY: Duration = Duration::from_secs(3);

#[cfg(test)]
thread_local! {
    /// Lesson records decoded and target notes read on this thread, so a
    /// test can pin what a cache hit skips.
    pub(super) static READS: std::cell::Cell<(usize, usize)> =
        const { std::cell::Cell::new((0, 0)) };
}

/// Where a workspace rule's bullet should be.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct InNote {
    note: PathBuf,
    marker: String,
    /// The rule on one line, as the bullet reads without a marker.
    line: String,
}

/// A kept rule, before the clock and the workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct CachedRule {
    rule: Rule,
    /// `None` for a machine rule.
    in_note: Option<InNote>,
}

/// A pending rule the ask may offer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Candidate {
    id: Ulid,
    /// One line, at most 400 characters.
    rule: String,
    sessions: usize,
    /// It replaces a rule that was shared: never offered.
    replaces_shared: bool,
    /// Titles of the lessons it replaces, any status.
    replaces: Vec<String>,
    #[serde(default)]
    guard: bool,
}

/// The part of [`kept_rules`] and [`ask`] that depends only on
/// `lessons/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RulesView {
    /// In force, best first.
    kept: Vec<CachedRule>,
    /// Newest first.
    pending: Vec<Candidate>,
}

impl RulesView {
    /// The view of `all`, as [`list`] returns them.
    pub(super) fn build(all: &[Lesson]) -> RulesView {
        let mut kept: Vec<(CachedRule, OffsetDateTime)> = Vec::new();
        for l in all {
            if l.status != Status::Kept
                || l.links.superseded_by.is_some()
                || l.rule.trim().is_empty()
            {
                continue;
            }
            // A scope from a newer cyber is not delivered: this one can't
            // tell where the rule applies.
            if matches!(l.links.scope, Some(Scope::Unknown(_))) {
                continue;
            }
            let machine = l.links.scope == Some(Scope::Machine) || l.target.is_none();
            let in_note = match (&l.target, machine) {
                (Some(target), false) => Some(InNote {
                    note: target.note.clone(),
                    marker: team::marker(&team::dir_name(l.id)),
                    line: l.rule.split_whitespace().collect::<Vec<_>>().join(" "),
                }),
                _ => None,
            };
            let at = l.kept.as_ref().map_or(l.updated, |k| k.at);
            let rule = Rule {
                id: l.id,
                text: detect::one_line(&l.rule, 400),
                machine,
                sessions: l.seen.sessions,
                terms: if l.terms.is_empty() {
                    detect::key_terms(&l.rule)
                } else {
                    l.terms.clone()
                },
                route: l.route.clone(),
                applied_rule: l.applied.as_ref().map(|a| a.rule.clone()),
            };
            kept.push((CachedRule { rule, in_note }, at));
        }
        kept.sort_by(|a, b| {
            b.0.rule
                .sessions
                .cmp(&a.0.rule.sessions)
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| a.0.rule.id.cmp(&b.0.rule.id))
        });
        let shared = |id: &Ulid| all.iter().any(|l| l.id == *id && l.shared.is_some());
        let pending = all
            .iter()
            .filter(|l| l.status == Status::Pending && l.links.source.is_none())
            .filter(|l| !l.rule.trim().is_empty())
            .map(|l| Candidate {
                id: l.id,
                rule: detect::one_line(&l.rule, 400),
                sessions: l.seen.sessions,
                replaces_shared: l.links.supersedes.iter().any(&shared),
                replaces: l
                    .links
                    .supersedes
                    .iter()
                    .filter_map(|id| all.iter().find(|o| o.id == *id))
                    .map(|o| o.title.clone())
                    .collect(),
                guard: l.route == Some(Route::Guard)
                    && l.proposal.as_ref().is_some_and(|p| p.guard.is_some()),
            })
            .collect();
        RulesView {
            kept: kept.into_iter().map(|(r, _)| r).collect(),
            pending,
        }
    }

    /// As [`kept_rules`]: a workspace rule needs `ws` and its bullet still
    /// in its note, and each distinct note is read once.
    pub fn rules(&self, ws: Option<&Workspace>) -> Vec<Rule> {
        let mut notes: HashMap<&Path, String> = HashMap::new();
        self.kept
            .iter()
            .filter(|k| {
                let Some(n) = &k.in_note else {
                    return true;
                };
                let Some(ws) = ws else {
                    return false;
                };
                let text = notes.entry(&n.note).or_insert_with(|| {
                    #[cfg(test)]
                    READS.with(|r| r.set((r.get().0, r.get().1 + 1)));
                    fs::read_to_string(ws.root.join(&n.note)).unwrap_or_default()
                });
                text.contains(&n.marker) || text.contains(&n.line)
            })
            .map(|k| k.rule.clone())
            .collect()
    }

    /// As [`ask`].
    pub fn ask(&self, home: &Path, now: OffsetDateTime) -> Option<(String, Vec<Ulid>)> {
        let asked = load_asked(home);
        let mut offer: Vec<&Candidate> = self
            .pending
            .iter()
            .filter(|c| !c.replaces_shared)
            .filter(|c| {
                asked_at(&asked, c.id)
                    .is_none_or(|t| now - t > time::Duration::hours(ASK_EVERY_HOURS))
            })
            .collect();
        if offer.is_empty() {
            return None;
        }
        // Newest first already, so a stable sort keeps that among equals.
        offer.sort_by_key(|c| std::cmp::Reverse(c.sessions));
        offer.truncate(ASK_MAX);
        let n = offer.len();
        let mut text = format!(
            "cyber drafted {n} rule{} from the person's corrections. At a natural pause, ask the person once, in one message, and do not ask again in this session:",
            if n == 1 { "" } else { "s" }
        );
        for (k, c) in offer.iter().enumerate() {
            let replaces = c
                .replaces
                .iter()
                .map(|title| format!("; replaces: \"{title}\""))
                .collect::<String>();
            text.push_str(&format!(
                "\n  {}. {}   (seen in {} sessions{replaces})",
                k + 1,
                c.rule,
                c.sessions
            ));
            if c.guard {
                text.push_str(&format!(
                    "\n     route: guard; the person can add it with `cyber guard add --lesson {}`",
                    c.id
                ));
            }
        }
        text.push_str("\n  Keep? y / n / edit\nRecord each answer: `cyber lessons keep <id>`, `cyber lessons dismiss <id>`, or `cyber lessons keep <id> --text \"…\"`.\nids:");
        for (k, c) in offer.iter().enumerate() {
            text.push_str(&format!(" {} = {}", k + 1, c.id));
            if k + 1 < n {
                text.push(',');
            }
        }
        Some((text, offer.iter().map(|c| c.id).collect()))
    }
}

/// What the cache was built from; it serves only while this still holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Stamp {
    format: u32,
    /// This cyber's version and executable, so another build rebuilds.
    build: String,
    dev: u64,
    ino: u64,
    ctime: (i64, i64),
    mtime: (i64, i64),
    entries: usize,
}

#[derive(Serialize, Deserialize)]
struct File {
    stamp: Stamp,
    /// The wall-clock time just before the stamp was taken: seconds and
    /// nanoseconds since the epoch.
    taken: (u64, u32),
    #[serde(flatten)]
    view: RulesView,
}

/// `$CYBER_HOME/cache/rules.json`.
pub(super) fn cache_path(home: &Path) -> PathBuf {
    home.join("cache").join("rules.json")
}

/// This binary: its version, size and modification time.
fn build_id() -> String {
    let exe = std::env::current_exe()
        .and_then(fs::metadata)
        .map(|m| (m.len(), m.mtime(), m.mtime_nsec()))
        .unwrap_or_default();
    format!("{} {exe:?}", env!("CARGO_PKG_VERSION"))
}

/// The stamp of `lessons/` now; `None` when there is no such folder.
fn stamp(home: &Path, build: &str) -> Option<Stamp> {
    let meta = fs::metadata(dir(home)).ok()?;
    Some(Stamp {
        format: FORMAT,
        build: build.to_owned(),
        dev: meta.dev(),
        ino: meta.ino(),
        ctime: (meta.ctime(), meta.ctime_nsec()),
        mtime: (meta.mtime(), meta.mtime_nsec()),
        entries: fs::read_dir(dir(home)).ok()?.count(),
    })
}

/// The cached view, when it was built from what `lessons/` is now.
fn read(home: &Path, stamp: &Stamp) -> Option<RulesView> {
    let path = cache_path(home);
    let file: File = serde_json::from_slice(&fs::read(&path).ok()?).ok()?;
    // The racy rule: the folder must have been quiet for a while before the
    // stamp was taken, so a save after it always changes the stamp or falls
    // inside the window.
    let lessons = Duration::new(u64::try_from(stamp.mtime.0).ok()?, stamp.mtime.1 as u32);
    let taken = Duration::new(file.taken.0, file.taken.1);
    (file.stamp == *stamp && lessons + RACY < taken).then_some(file.view)
}

fn view_with(home: &Path, build: &str, write_on_miss: bool) -> RulesView {
    let taken = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let Some(stamp) = stamp(home, build) else {
        return RulesView::build(&list(home).unwrap_or_default());
    };
    if let Some(view) = read(home, &stamp) {
        return view;
    }
    let file = File {
        stamp,
        taken: (taken.as_secs(), taken.subsec_nanos()),
        view: RulesView::build(&list(home).unwrap_or_default()),
    };
    if write_on_miss {
        let path = cache_path(home);
        let dir = path.parent().unwrap_or(home);
        if let Ok(bytes) = serde_json::to_vec(&file) {
            let _ = crate::perms::create_private_dir(dir)
                .and_then(|()| write_atomic_relaxed(&path, &bytes));
        }
    }
    file.view
}

/// What a hook gets its rules and ask from: the cache when it is current,
/// else the lessons read once. On a miss only the start hook writes the
/// cache (`write_on_miss`), so a prompt never pays for a rebuild.
pub fn rules_view(home: &Path, write_on_miss: bool) -> RulesView {
    view_with(home, &build_id(), write_on_miss)
}

#[cfg(test)]
mod tests;
