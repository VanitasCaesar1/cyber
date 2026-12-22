use std::collections::HashMap;
use std::os::unix::fs::MetadataExt as _;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::*;

const FORMAT: u32 = 5;

const RACY: Duration = Duration::from_secs(3);

#[cfg(test)]
thread_local! {
    pub(super) static READS: std::cell::Cell<(usize, usize)> =
        const { std::cell::Cell::new((0, 0)) };
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct InNote {
    note: PathBuf,
    marker: String,
    line: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct CachedRule {
    rule: Rule,
    in_note: Option<InNote>,
    kept_at: Option<OffsetDateTime>,
    keeper: Option<Keeper>,
    origin: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Candidate {
    id: Ulid,
    rule: String,
    sessions: usize,
    replaces_shared: bool,
    replaces: Vec<String>,
    #[serde(default)]
    guard: bool,
    #[serde(default)]
    origin: Option<String>,
    scope: Option<RuleScope>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RulesView {
    kept: Vec<CachedRule>,
    pending: Vec<Candidate>,
}

impl RulesView {
    pub(super) fn build(all: &[Lesson]) -> RulesView {
        let mut kept: Vec<(CachedRule, OffsetDateTime)> = Vec::new();
        for l in all {
            if l.status != Status::Kept
                || l.links.superseded_by.is_some()
                || l.rule.trim().is_empty()
            {
                continue;
            }
            let Some(scope) = l.rule_scope() else {
                continue;
            };
            let in_note = match (&l.target, &scope) {
                (Some(target), RuleScope::Note(_)) => Some(InNote {
                    note: target.note.clone(),
                    marker: team::marker(&team::dir_name(l.id)),
                    line: l.rule.split_whitespace().collect::<Vec<_>>().join(" "),
                }),
                _ => None,
            };
            let at = l.kept.as_ref().map_or(l.updated, |k| k.at);
            let rule = rule_of(l, scope);
            let cached = CachedRule {
                rule,
                in_note,
                kept_at: l.kept.as_ref().map(|k| k.at),
                keeper: l.kept.as_ref().and_then(|k| k.by),
                origin: l.origin().map(str::to_owned),
            };
            kept.push((cached, at));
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
                origin: l.origin().map(str::to_owned),
                scope: l.rule_scope(),
            })
            .collect();
        RulesView {
            kept: kept.into_iter().map(|(r, _)| r).collect(),
            pending,
        }
    }

    pub fn rules(&self, ws: Option<&Workspace>, session: &SessionScope) -> Vec<Rule> {
        let mut notes: HashMap<&Path, String> = HashMap::new();
        let (mut repository, mut rest) = (Vec::new(), Vec::new());
        for k in self
            .kept
            .iter()
            .filter(|k| session.reaches(&k.rule.scope))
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
        {
            if k.rule.scope.is_repository() {
                repository.push(k.rule.clone());
            } else {
                rest.push(k.rule.clone());
            }
        }
        repository.extend(rest);
        repository
    }

    pub fn has_waiting(&self) -> bool {
        !self.pending.is_empty()
    }

    pub fn kept_since(&self, t: OffsetDateTime) -> Vec<(Keeper, Option<String>)> {
        self.kept
            .iter()
            .filter(|k| k.kept_at.is_some_and(|at| at >= t))
            .map(|k| (k.keeper.unwrap_or(Keeper::Person), k.origin.clone()))
            .collect()
    }

    pub fn ask(
        &self,
        home: &Path,
        now: OffsetDateTime,
        session: &SessionScope,
    ) -> Option<(String, Vec<Ulid>)> {
        let asked = load_asked(home);
        let mut offer: Vec<&Candidate> = self
            .pending
            .iter()
            .filter(|c| c.scope.as_ref().is_some_and(|s| session.reaches(s)))
            .filter(|c| !c.replaces_shared)
            .filter(|c| {
                asked_at(&asked, c.id)
                    .is_none_or(|t| now - t > time::Duration::hours(ASK_EVERY_HOURS))
            })
            .collect();
        if offer.is_empty() {
            return None;
        }
        ask_order(
            &mut offer,
            |c| c.sessions,
            |c| c.origin.as_deref() == Some(ORIGIN_REMEMBER),
        );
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
            let reach = match c.scope.as_ref().and_then(RuleScope::repository) {
                Some(key) => format!("; reaches only sessions in {key}"),
                None => String::new(),
            };
            text.push_str(&format!(
                "\n  {}. {}   (seen in {} sessions{replaces}{reach})",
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
        text.push_str("\n  Keep? y / n / edit\nRecord each answer: `cyber keep <id>`, `cyber dismiss <id>`, or `cyber keep <id> --text \"…\"`.\nids:");
        for (k, c) in offer.iter().enumerate() {
            text.push_str(&format!(" {} = {}", k + 1, c.id));
            if k + 1 < n {
                text.push(',');
            }
        }
        Some((text, offer.iter().map(|c| c.id).collect()))
    }
}

pub(crate) fn ask_order<T>(
    waiting: &mut [T],
    sessions: impl Fn(&T) -> usize,
    remembered: impl Fn(&T) -> bool,
) {
    waiting.sort_by_key(|w| (!remembered(w), std::cmp::Reverse(sessions(w))));
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Stamp {
    format: u32,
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
    taken: (u64, u32),
    #[serde(flatten)]
    view: RulesView,
}

pub(super) fn cache_path(home: &Path) -> PathBuf {
    home.join("cache").join("rules.json")
}

fn build_id() -> String {
    let exe = std::env::current_exe()
        .and_then(fs::metadata)
        .map(|m| (m.len(), m.mtime(), m.mtime_nsec()))
        .unwrap_or_default();
    format!("{} {exe:?}", env!("CARGO_PKG_VERSION"))
}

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

fn read(home: &Path, stamp: &Stamp) -> Option<RulesView> {
    let path = cache_path(home);
    let file: File = serde_json::from_slice(&fs::read(&path).ok()?).ok()?;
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

pub fn rules_view(home: &Path, write_on_miss: bool) -> RulesView {
    view_with(home, &build_id(), write_on_miss)
}

#[cfg(test)]
mod tests;
