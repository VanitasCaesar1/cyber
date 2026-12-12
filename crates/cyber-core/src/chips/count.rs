use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Serialize;
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime, UtcOffset};

use crate::error::Result;
use crate::hook_log::{self, Event, HookRun};
use crate::index::{Index, StoredTurn};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum How {
    Named,
    Default,
    Asked,
    Restored,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SessionChip {
    pub name: String,
    pub via: How,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Stats {
    #[serde(with = "time::serde::rfc3339")]
    pub since: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub until: OffsetDateTime,
    pub sessions: BTreeMap<String, u32>,
    pub sessions_total: u32,
    pub asked: u32,
    pub stacked: u32,
    pub re_asked: u32,
    pub refused_sessions: u32,
    pub refused: u32,
    pub over_cap: u32,
    pub unreadable: u32,
    pub no_such_chip: u32,
}

#[derive(Default)]
struct Per {
    first: Option<(OffsetDateTime, u8, String)>,
    named: BTreeSet<String>,
    asked: Vec<(OffsetDateTime, String)>,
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

pub fn session_since(turns: &[StoredTurn]) -> OffsetDateTime {
    turns
        .iter()
        .find_map(|t| OffsetDateTime::parse(&t.ts, &Rfc3339).ok())
        .map_or_else(
            || OffsetDateTime::now_utc() - Duration::days(91),
            |at| at - Duration::days(1),
        )
}

pub fn session_runs(home: &Path, session: &str, turns: &[StoredTurn]) -> Vec<HookRun> {
    let since = session_since(turns);
    hook_log::read(home, since, &[Event::Prompt, Event::Topic, Event::Start])
        .into_iter()
        .filter(|r| r.session == session)
        .collect()
}

pub fn session_chip(home: &Path, session: &str, turns: &[StoredTurn]) -> Option<SessionChip> {
    let runs = session_runs(home, session, turns);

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

fn whole_seconds(t: OffsetDateTime) -> OffsetDateTime {
    t.to_offset(UtcOffset::UTC)
        .replace_nanosecond(0)
        .unwrap_or(t)
}

#[cfg(test)]
mod tests;
