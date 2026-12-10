//! Counting chips: what `cyber stats chips` prints and what `cyber xray`
//! says of one session (`docs/designs/chips.md`, "What is logged, and what
//! is never logged"). Read-only. It lives in `cyber-core`, so the desktop
//! app reads the same numbers.
//!
//! Three places know a session's chip, and the first chip a session
//! received, by any of the ways, is its chip:
//!
//! - the hook log: `named`, `default` and `restored` lines name a chip the
//!   session received, with the `chip` field;
//! - the index: a turn that asked for the chip ([`Index::chip_asks`]);
//! - the chip state, `hook-state/chips/<id>.json`, which outlives the log.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Serialize;
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime, UtcOffset};

use crate::error::Result;
use crate::hook_log::{self, Event, HookRun};
use crate::index::{Index, StoredTurn};

/// How a session came to have its chip, in the words `cyber xray` and the
/// desktop app print.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum How {
    /// The first line of a prompt named it.
    Named,
    /// The session's default chip.
    Default,
    /// The agent called `cyber_chip` or ran `cyber chip show`.
    Asked,
    /// Re-added at compaction or resume: the log holds no earlier line.
    Restored,
    /// The Scorecard's holdout withheld the default chip. The session did
    /// not receive it; the name is the chip withheld.
    HeldOut,
}

impl How {
    pub fn as_str(self) -> &'static str {
        match self {
            How::Named => "named",
            How::Default => "default",
            How::Asked => "asked",
            How::Restored => "restored",
            How::HeldOut => "held-out",
        }
    }
}

/// A session's chip and how it came.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SessionChip {
    pub name: String,
    pub via: How,
}

/// What `cyber stats chips --json` prints: the counts the rollout reads.
/// This struct's serialization is the JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Stats {
    /// The window, RFC 3339 UTC.
    #[serde(with = "time::serde::rfc3339")]
    pub since: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub until: OffsetDateTime,
    /// Sessions per chip. A session's chip is the first it received.
    pub sessions: BTreeMap<String, u32>,
    /// The sum of `sessions`.
    pub sessions_total: u32,
    /// Chips loaded by asking, one per successful call; a miss isn't a
    /// load.
    pub asked: u32,
    /// Sessions that asked for one chip and were named a different one.
    pub stacked: u32,
    /// Sessions that asked for the chip they already had after a start
    /// whose `source` was `compact` or `resume`.
    pub re_asked: u32,
    /// Sessions with at least one refusal.
    pub refused_sessions: u32,
    /// Misses, counted per log line.
    pub refused: u32,
    pub over_cap: u32,
    pub unreadable: u32,
    pub no_such_chip: u32,
}

/// The one session's facts the counts need.
#[derive(Default)]
struct Per {
    /// When the chip was first received, with a tie-break: a log line
    /// before an ask at the same instant.
    first: Option<(OffsetDateTime, u8, String)>,
    named: BTreeSet<String>,
    asked: Vec<(OffsetDateTime, String)>,
    /// Starts whose source was `compact` or `resume`.
    restarts: Vec<OffsetDateTime>,
    refused: bool,
}

impl Per {
    fn received(&mut self, at: OffsetDateTime, rank: u8, name: &str) {
        if self
            .first
            .as_ref()
            .is_none_or(|(t, r, _)| (at, rank) < (*t, *r))
        {
            self.first = Some((at, rank, name.to_owned()));
        }
    }
}

/// The chip counts for `[since, until]`.
///
/// The hook log is read with the events `Prompt`, `Topic` and `Start` and
/// kept between `since` and `until`; asks come from the index. Nothing is
/// written: `index` is whatever the caller opened, read-only for a program
/// that only looks.
pub fn stats(
    home: &Path,
    index: &Index,
    since: OffsetDateTime,
    until: OffsetDateTime,
) -> Result<Stats> {
    let since = whole_seconds(since);
    let until = whole_seconds(until);
    let mut per: BTreeMap<String, Per> = BTreeMap::new();
    let mut out = Stats {
        since,
        until,
        sessions: BTreeMap::new(),
        sessions_total: 0,
        asked: 0,
        stacked: 0,
        re_asked: 0,
        refused_sessions: 0,
        refused: 0,
        over_cap: 0,
        unreadable: 0,
        no_such_chip: 0,
    };

    let events = [Event::Prompt, Event::Topic, Event::Start];
    for run in hook_log::read(home, since, &events) {
        if run.at < since || run.at > until {
            continue;
        }
        let p = per.entry(run.session.clone()).or_default();
        let via = run.chip_via.as_ref().map(|v| v.as_str());
        match via {
            Some("refused") => {
                out.refused += 1;
                p.refused = true;
            }
            Some("over-cap") => out.over_cap += 1,
            Some("unreadable") => out.unreadable += 1,
            Some("no-such-chip") => out.no_such_chip += 1,
            Some(v @ ("named" | "default" | "restored")) => {
                if let Some(chip) = &run.chip {
                    p.received(run.at, 0, chip);
                    if v == "named" {
                        p.named.insert(chip.clone());
                    }
                }
            }
            _ => {}
        }
        if run.event == Event::Start && matches!(run.source.as_deref(), Some("compact" | "resume"))
        {
            p.restarts.push(run.at);
        }
    }

    for ask in index.chip_asks(since, until)? {
        out.asked += 1;
        let p = per.entry(ask.session).or_default();
        p.received(ask.at, 1, &ask.name);
        p.asked.push((ask.at, ask.name));
    }

    for p in per.values() {
        out.refused_sessions += u32::from(p.refused);
        let Some((first_at, _, chip)) = &p.first else {
            continue;
        };
        *out.sessions.entry(chip.clone()).or_default() += 1;
        out.sessions_total += 1;
        out.stacked += u32::from(p.asked.iter().any(|(_, a)| p.named.iter().any(|n| n != a)));
        out.re_asked += u32::from(p.restarts.iter().any(|&start| {
            start > *first_at && p.asked.iter().any(|(at, a)| *at > start && a == chip)
        }));
    }
    Ok(out)
}

/// The chip a session had and how it came, or `None` when the log, the
/// index and the chip state hold nothing: the first chip it received.
/// `turns` are the session's turns from the index.
///
/// The hook log is read from a day before the session's first turn. The
/// chip state is used only when the log has no line that delivered a chip
/// (the log is kept shorter than the state): `default` when the state says
/// the default delivered it, else `named`; a state with no chip only settles
/// the session and names none. When the log shows the Scorecard's
/// holdout withheld a chip and no chip was received, that chip's name is
/// returned as `held-out`.
pub fn session_chip(home: &Path, session: &str, turns: &[StoredTurn]) -> Option<SessionChip> {
    let since = turns
        .iter()
        .find_map(|t| OffsetDateTime::parse(&t.ts, &Rfc3339).ok())
        .map_or_else(
            || OffsetDateTime::now_utc() - Duration::days(91),
            |at| at - Duration::days(1),
        );
    let runs: Vec<HookRun> =
        hook_log::read(home, since, &[Event::Prompt, Event::Topic, Event::Start])
            .into_iter()
            .filter(|r| r.session == session)
            .collect();

    // (when, tie-break, chip, how)
    let mut seen: Vec<(OffsetDateTime, u8, String, How)> = Vec::new();
    let mut held_out = None;
    for run in &runs {
        let (Some(chip), Some(via)) = (&run.chip, &run.chip_via) else {
            continue;
        };
        let how = match via.as_str() {
            "named" => How::Named,
            "default" => How::Default,
            "restored" => How::Restored,
            "held-out" => {
                held_out.get_or_insert_with(|| chip.clone());
                continue;
            }
            _ => continue,
        };
        seen.push((run.at, 0, chip.clone(), how));
    }
    if seen.is_empty() {
        if let Some(state) = crate::chips::State::load(home, session) {
            // A state with no chip only settles the session; one with a chip
            // says how it came: `default` while a default is set, else named.
            if let Some(chip) = state.chip {
                let how = match state.via {
                    Some(crate::chips::Via::Default) => How::Default,
                    _ => How::Named,
                };
                seen.push((state.at, 0, chip, how));
            } else if let Some(withheld) = state.held_out {
                held_out.get_or_insert(withheld);
            }
        }
    }
    for (i, name) in crate::xray::shell::chip_asks(turns) {
        if let Ok(at) = OffsetDateTime::parse(&turns[i].ts, &Rfc3339) {
            seen.push((at, 1, name, How::Asked));
        }
    }
    seen.sort_by_key(|a| (a.0, a.1));
    match seen.into_iter().next() {
        Some((_, _, name, via)) => Some(SessionChip { name, via }),
        None => held_out.map(|name| SessionChip {
            name,
            via: How::HeldOut,
        }),
    }
}

/// `t` in UTC with its fractions of a second dropped, as the window is
/// printed.
fn whole_seconds(t: OffsetDateTime) -> OffsetDateTime {
    t.to_offset(UtcOffset::UTC)
        .replace_nanosecond(0)
        .unwrap_or(t)
}

#[cfg(test)]
mod tests;
