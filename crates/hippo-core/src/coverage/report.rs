//! The report itself: [`report`] runs [`classify`] over every session and
//! adds up the numbers (`docs/designs/coverage.md`, Numbers).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use time::{Date, Duration, OffsetDateTime};

use super::*;

/// What kind of session the report counts it as.
enum Kind {
    /// A person's top-level session of an agent in the target.
    Eligible,
    /// The same, started by a program: rated apart.
    Automated,
    /// A sub-agent's: not counted anywhere but the row's indexed total.
    Subagent,
    /// An agent outside the target, counted.
    Outside,
}

fn kind_of(session: &SessionFacts) -> Kind {
    if session.parent.is_some() {
        return Kind::Subagent;
    }
    match session.tool.as_str() {
        "claude-code" | "codex" | "gemini" | "opencode" | "dsh" => {
            if session.automated {
                Kind::Automated
            } else {
                Kind::Eligible
            }
        }
        _ => Kind::Outside,
    }
}

/// A tally of eligible and covered sessions.
#[derive(Default, Clone, Copy)]
struct Tally {
    eligible: usize,
    covered: usize,
}

impl Tally {
    fn add(&mut self, covered: bool) {
        self.eligible += 1;
        self.covered += usize::from(covered);
    }

    fn rate(self) -> Rate {
        Rate::of(self.eligible, self.covered)
    }
}

/// The repository a stored scope names, as a name and a key.
fn repository_of(scope: Option<&StoredScope>) -> (String, Option<String>) {
    let Some(scope) = scope else {
        return ("unknown".to_owned(), None);
    };
    match (scope.kind.as_str(), &scope.key) {
        ("repository-remote", Some(key)) => (key.clone(), Some(key.clone())),
        ("repository-path" | "folder", Some(key)) => {
            let name = Path::new(key)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| key.clone());
            (name, Some(key.clone()))
        }
        _ => ("unknown".to_owned(), None),
    }
}

/// The 95th percentile of `values` by nearest rank.
pub(super) fn p95(mut values: Vec<u64>) -> Option<u64> {
    if values.is_empty() {
        return None;
    }
    values.sort_unstable();
    let rank = (values.len() * 95).div_ceil(100);
    values.get(rank.saturating_sub(1)).copied()
}

/// The coverage report over the last `window` before `now`, never starting
/// before hippo began logging. Reads everything and writes nothing.
#[allow(clippy::too_many_arguments)]
pub fn report(
    rollup: &Rollup,
    index: &Index,
    home: &Path,
    dirs: &AgentDirs,
    rows: &[StatusRow],
    installed: &HookRecord,
    cfg: &Config,
    window: Duration,
    now: OffsetDateTime,
) -> Coverage {
    let mut ctx = context(rollup, index, home, dirs, rows, installed, cfg, window, now);

    let mut total = Tally::default();
    let mut automated = Tally::default();
    let mut by_agent: BTreeMap<&str, Tally> = BTreeMap::new();
    let mut by_profile: BTreeMap<(String, Option<PathBuf>), Tally> = BTreeMap::new();
    let mut by_repository: BTreeMap<(String, Option<String>), Tally> = BTreeMap::new();
    let mut by_day: BTreeMap<Date, Tally> = BTreeMap::new();
    let mut outside: BTreeMap<&str, usize> = BTreeMap::new();
    let mut counts: HashMap<String, (Tally, Option<OffsetDateTime>)> = HashMap::new();
    let mut indexed_in_row: HashMap<String, usize> = HashMap::new();
    let mut entries: HashMap<String, Vec<gaps::Entry>> = HashMap::new();
    let mut misses: Vec<(Miss, &SessionFacts)> = Vec::new();

    for session in &ctx.sessions {
        let key = ctx.assigned.get(&session.id);
        if let Some(key) = key {
            *indexed_in_row.entry(key.clone()).or_default() += 1;
        }
        let kind = kind_of(session);
        match kind {
            Kind::Subagent => continue,
            Kind::Outside => {
                let name = match session.tool.as_str() {
                    "cursor" => "cursor",
                    "muse" => "muse",
                    "command-code" => "command-code",
                    _ => continue,
                };
                *outside.entry(name).or_default() += 1;
                continue;
            }
            Kind::Eligible | Kind::Automated => {}
        }
        let done = classify(&ctx, session);
        let (covered, miss) = match done.outcome {
            Outcome::Covered => (true, None),
            Outcome::Miss(miss) => (false, Some(miss)),
            Outcome::Excluded | Outcome::BeforeWindow => continue,
        };
        if matches!(kind, Kind::Automated) {
            automated.add(covered);
            continue;
        }
        total.add(covered);
        by_agent
            .entry(agent_name(&session.tool))
            .or_default()
            .add(covered);
        let (name, repo_key) = repository_of(ctx.scope_of(&session.id));
        by_repository
            .entry((name, repo_key))
            .or_default()
            .add(covered);
        if let Some(started) = session.first_turn {
            let day = started
                .to_offset(crate::usage::local_offset_at(started))
                .date();
            by_day.entry(day).or_default().add(covered);
        }
        if let Some(key) = key {
            let row = ctx.row(key);
            if row.is_some_and(|r| r.agent == RowAgent::ClaudeCode) {
                let name = row
                    .and_then(|r| r.profile.clone())
                    .unwrap_or_else(|| "unknown".to_owned());
                let dir = row.and_then(|r| r.dir.clone());
                by_profile.entry((name, dir)).or_default().add(covered);
            }
            let entry = counts.entry(key.clone()).or_default();
            entry.0.add(covered);
            if covered {
                let last = done
                    .lines
                    .iter()
                    .filter(|l| ctx.covers(&session.id, l))
                    .map(|l| l.at)
                    .max();
                entry.1 = entry.1.max(last);
            }
            entries.entry(key.clone()).or_default().push(gaps::Entry {
                started: session.first_turn.unwrap_or(now),
                miss: miss.clone(),
            });
        }
        if let Some(miss) = miss {
            misses.push((miss, session));
        }
    }

    // Row counts, then the gaps that need them.
    for row in &mut ctx.rows {
        if row.agent == RowAgent::Cursor {
            continue;
        }
        let (tally, last) = counts.get(&row.key()).copied().unwrap_or_default();
        row.eligible = Some(tally.eligible);
        row.covered = Some(tally.covered);
        row.last_covered = last;
    }
    for list in entries.values_mut() {
        list.sort_by_key(|e| std::cmp::Reverse(e.started));
    }
    let open = gaps::open_gaps(&ctx, &entries, cfg, dirs);

    // The ten most recent misses, with the client read from each one's
    // transcript.
    misses.sort_by(|a, b| (b.0.started, &b.0.session).cmp(&(a.0.started, &a.0.session)));
    let misses: Vec<Miss> = misses
        .into_iter()
        .take(MISSES_LISTED)
        .map(|(mut miss, session)| {
            miss.client =
                crate::session_meta::origin(&session.id, &session.tool, &session.transcript_path)
                    .entrypoint;
            miss
        })
        .collect();

    let unmatched_profiles = unmatched(&ctx, &indexed_in_row);
    let outside_target = outside_target(&ctx, &outside);
    let runs = |l: &&HookRun| {
        l.event == Event::Start
            && ctx
                .window_start
                .is_some_and(|s| l.at >= s && l.at <= ctx.now)
    };
    let p95_start_ms = p95(ctx
        .lines
        .values()
        .flatten()
        .filter(runs)
        .map(|l| l.ms)
        .collect());

    let mut by_agent: Vec<AgentRate> = by_agent
        .into_iter()
        .map(|(name, t)| AgentRate {
            name: name.to_owned(),
            rate: t.rate(),
        })
        .collect();
    by_agent.sort_by(|a, b| (b.rate.eligible, &a.name).cmp(&(a.rate.eligible, &b.name)));
    let mut by_profile: Vec<ProfileRate> = by_profile
        .into_iter()
        .map(|((name, dir), t)| ProfileRate {
            name,
            dir,
            rate: t.rate(),
        })
        .collect();
    by_profile.sort_by(|a, b| (b.rate.eligible, &a.name).cmp(&(a.rate.eligible, &b.name)));
    let mut by_repository: Vec<RepositoryRate> = by_repository
        .into_iter()
        .map(|((name, key), t)| RepositoryRate {
            name,
            key,
            rate: t.rate(),
        })
        .collect();
    by_repository.sort_by(|a, b| {
        (b.rate.eligible, &a.name, &a.key).cmp(&(a.rate.eligible, &b.name, &b.key))
    });

    let rate = total.rate();
    Coverage {
        window_days: window.whole_days(),
        window_start: ctx.window_start,
        eligible: total.eligible,
        covered: total.covered,
        rate: rate.rate,
        by_agent,
        by_profile,
        by_repository,
        automated: automated.rate(),
        outside_target,
        unmatched_profiles,
        days: days(&ctx, &by_day),
        rows: ctx.rows,
        open,
        misses,
        p95_start_ms,
    }
}

/// The agent's name for the per-agent rate.
fn agent_name(tool: &str) -> &'static str {
    agent_of(tool).map_or("unknown", RowAgent::as_str)
}

/// Every local date of the window with its counts, empty days included.
fn days(ctx: &Context, by_day: &BTreeMap<Date, Tally>) -> Vec<Day> {
    let Some(start) = ctx.window_start else {
        return Vec::new();
    };
    let local = |t: OffsetDateTime| t.to_offset(crate::usage::local_offset_at(t)).date();
    let (mut date, last) = (local(start), local(ctx.now));
    let mut out = Vec::new();
    loop {
        let t = by_day.get(&date).copied().unwrap_or_default();
        out.push(Day {
            date,
            eligible: t.eligible,
            covered: t.covered,
        });
        if date >= last {
            break;
        }
        match date.next_day() {
            Some(next) => date = next,
            None => break,
        }
    }
    out
}

/// Goal 4: a hooked profile with no indexed session in the window, and an
/// indexed profile with no hook.
fn unmatched(ctx: &Context, indexed_in_row: &HashMap<String, usize>) -> Vec<Unmatched> {
    if ctx.window_start.is_none() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for row in &ctx.rows {
        if !matches!(
            row.agent,
            RowAgent::ClaudeCode | RowAgent::Codex | RowAgent::Gemini
        ) {
            continue;
        }
        let Some(state) = row.state else {
            continue;
        };
        let indexed = indexed_in_row.get(&row.key()).copied().unwrap_or(0);
        let hooked = row.hooked();
        let missing = matches!(state, RowState::Missing | RowState::Broken);
        if (hooked && indexed == 0) || (missing && indexed > 0) {
            out.push(Unmatched {
                profile: row
                    .profile
                    .clone()
                    .unwrap_or_else(|| row.agent.as_str().to_owned()),
                hooked,
                indexed,
            });
        }
    }
    out
}

/// The agents the target leaves out: Cursor, Muse and Command Code, with
/// the share of Cursor's hook ids that match an indexed session.
fn outside_target(ctx: &Context, counts: &BTreeMap<&str, usize>) -> Vec<Outside> {
    let in_window = |l: &&HookRun| {
        ctx.window_start
            .is_some_and(|s| l.at >= s && l.at <= ctx.now)
    };
    let ids: HashSet<&str> = ctx
        .lines
        .values()
        .flatten()
        .filter(|l| l.agent == RowAgent::Cursor.as_str())
        .filter(in_window)
        .map(|l| l.session.as_str())
        .collect();
    let id_match = (!ids.is_empty()).then(|| {
        let matched = ids.iter().filter(|id| ctx.indexed.contains(**id)).count();
        matched as f64 / ids.len() as f64
    });
    ["cursor", "muse", "command-code"]
        .into_iter()
        .filter_map(|agent| {
            let sessions = counts.get(agent).copied().unwrap_or(0);
            let is_cursor = agent == "cursor";
            (sessions > 0 || (is_cursor && id_match.is_some())).then(|| Outside {
                agent: agent.to_owned(),
                sessions,
                id_match: if is_cursor { id_match } else { None },
            })
        })
        .collect()
}
