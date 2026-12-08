//! Which agents the start block reaches, and how: the agents with a row
//! whose hippo hook, rules-only entry or plugin starts their sessions.

use hippo_core::hooks::{RowAgent, RowState};
use serde::Serialize;

use super::{agent, Agent};
use crate::delivery::Delivery;

/// One agent the start block reaches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reach {
    pub agent: Agent,
    /// `at session start`, `at session start, through its hooks`, `at
    /// session start, rules only`, `at session start, through hippo's
    /// plugin`, `at chat start`.
    pub how: &'static str,
    /// The Claude Code profiles it reaches, by name; empty for the other
    /// agents.
    pub profiles: Vec<String>,
}

/// How a hook in `state` reaches `agent`'s sessions.
fn how(agent: RowAgent, state: RowState) -> &'static str {
    match (state, agent) {
        (RowState::Plugin, _) => "at session start, through hippo's plugin",
        (RowState::RulesOnly, _) => "at session start, rules only",
        (_, RowAgent::Codex | RowAgent::Gemini) => "at session start, through its hooks",
        (_, RowAgent::Cursor) => "at chat start",
        _ => "at session start",
    }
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
/// profile that reaches.
pub fn reaches(d: &Delivery) -> Vec<Reach> {
    let mut out: Vec<(RowAgent, u8, Reach)> = Vec::new();
    for row in &d.rows {
        let Some(rank) = rank(row.state) else {
            continue;
        };
        let profile = (row.agent == RowAgent::ClaudeCode)
            .then(|| row.profile.clone())
            .flatten();
        match out.iter_mut().find(|(a, ..)| *a == row.agent) {
            Some((_, best, reach)) => {
                if rank < *best {
                    *best = rank;
                    reach.how = how(row.agent, row.state);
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
                    how: how(row.agent, row.state),
                    profiles: profile.into_iter().collect(),
                },
            )),
        }
    }
    out.into_iter().map(|(.., reach)| reach).collect()
}
