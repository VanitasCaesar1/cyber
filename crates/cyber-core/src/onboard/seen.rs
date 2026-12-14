use std::path::Path;

use serde::Serialize;
use time::OffsetDateTime;

use super::state;
use crate::hook_log::{self, Event, Outcome};
use crate::hooks::RowAgent;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HookSeen {
    pub agent: RowAgent,
    pub profile: String,
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    pub rules: usize,
}

pub fn hooks_seen(home: &Path) -> Vec<HookSeen> {
    let hooked = state::hooked(home);
    let Some(since) = hooked.iter().map(|h| h.at).min() else {
        return Vec::new();
    };
    let runs = hook_log::read(home, since, &[Event::Start, Event::RulesOnly]);
    let mut seen: Vec<HookSeen> = hooked
        .iter()
        .filter_map(|h| {
            runs.iter()
                .filter(|r| {
                    r.outcome == Outcome::Delivered
                        && r.agent == h.agent.as_str()
                        && r.profile.as_deref() == Some(h.profile.as_str())
                        && r.at >= h.at
                })
                .max_by_key(|r| r.at)
                .map(|r| HookSeen {
                    agent: h.agent,
                    profile: h.profile.clone(),
                    at: r.at,
                    rules: r.rules.len(),
                })
        })
        .collect();
    seen.sort_by(|a, b| (a.agent, &a.profile).cmp(&(b.agent, &b.profile)));
    seen
}
