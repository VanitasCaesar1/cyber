//! Which agents the start block reaches, and how: the agents with a row
//! whose cyber hook, rules-only entry or plugin starts their sessions.

use cyber_core::hooks::{RowAgent, RowState};
use serde::Serialize;
use time::OffsetDateTime;

use super::{agent, Agent};
use crate::delivery::Delivery;

/// One agent the start block reaches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reach {
    pub agent: Agent,
    /// `at session start`, `at session start, through its hooks`, `at
    /// session start, rules only`, `at session start, through cyber's
    /// plugin`, `at chat start`.
    pub how: &'static str,
    /// The Claude Code profiles it reaches, by name; empty for the other
    /// agents.
    pub profiles: Vec<String>,
    /// How many of the agent's sessions in the window got their memory;
    /// none until the report is read, before the window opens, and for an
    /// agent with no session to count (Cursor's are never counted).
    pub rate: Option<Share>,
    /// The last time a hook run covered one of the agent's sessions.
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_covered: Option<OffsetDateTime>,
}

/// A share of sessions: how many of the eligible ones were covered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Share {
    pub covered: u32,
    pub eligible: u32,
}

/// How a hook in `state` reaches `agent`'s sessions.
fn how(agent: RowAgent, state: RowState) -> &'static str {
    match (state, agent) {
        (RowState::Plugin, _) => "at session start, through cyber's plugin",
        (RowState::RulesOnly, _) => "at session start, rules only",
        (_, RowAgent::Codex | RowAgent::Gemini) => "at session start, through its hooks",
        (_, RowAgent::Cursor) => "at chat start",
        _ => "at session start",
    }
}

/// A count as the JSON writes it: a `u32`, never past its largest.
fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// How well a state reaches: a full hook, then a plugin, then rules only.
fn rank(state: RowState) -> Option<u8> {
    match state {
        RowState::Installed => Some(0),
        RowState::Plugin => Some(1),
        RowState::RulesOnly => Some(2),
        _ => None,
    }
}

/// The agents with a row in the `installed`, `rules-only` or `plugin`
/// state, one each in the rows' order. With several rows of an agent, `how`
/// is the best of their states and `profiles` names every Claude Code
/// profile that reaches. `rate` and `last_covered` count every row of the
/// agent, whatever its state, as the report's `by_agent` does.
pub fn reaches(d: &Delivery) -> Vec<Reach> {
    let mut out: Vec<(RowAgent, u8, Reach)> = Vec::new();
    for row in &d.rows {
        let Some(state) = row.state else {
            continue;
        };
        let Some(rank) = rank(state) else {
            continue;
        };
        let profile = (row.agent == RowAgent::ClaudeCode)
            .then(|| row.profile.clone())
            .flatten();
        match out.iter_mut().find(|(a, ..)| *a == row.agent) {
            Some((_, best, reach)) => {
                if rank < *best {
                    *best = rank;
                    reach.how = how(row.agent, state);
                }
                if let Some(p) = profile {
                    if !reach.profiles.contains(&p) {
                        reach.profiles.push(p);
                    }
                }
            }
            None => out.push((
                row.agent,
                rank,
                Reach {
                    agent: agent(row.agent.as_str()),
                    how: how(row.agent, state),
                    profiles: profile.into_iter().collect(),
                    rate: None,
                    last_covered: None,
                },
            )),
        }
    }
    for (agent, _, reach) in &mut out {
        let rows = || d.rows.iter().filter(|r| r.agent == *agent);
        let (eligible, covered) = rows()
            .filter_map(|r| r.eligible.zip(r.missed))
            .fold((0, 0), |(e, c), (row_e, row_m)| {
                (e + row_e, c + row_e.saturating_sub(row_m))
            });
        reach.rate = (eligible > 0).then(|| Share {
            covered: count(covered),
            eligible: count(eligible),
        });
        reach.last_covered = rows().filter_map(|r| r.last_covered).max();
    }
    out.into_iter().map(|(.., reach)| reach).collect()
}
