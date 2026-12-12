use std::collections::HashMap;
use std::path::Path;

use time::OffsetDateTime;

use super::Launched;
use crate::hook_log::{self, Event, HookRun};
use crate::index::StoredTurn;

const EVENTS: [Event; 2] = [Event::Start, Event::RulesOnly];

fn launched(run: &HookRun) -> Option<Launched> {
    Some(Launched {
        loadout: run.loadout.clone()?,
        hash: run.loadout_hash.clone()?,
        via: run.loadout_via.clone()?,
    })
}

pub fn session_loadout(home: &Path, session: &str, turns: &[StoredTurn]) -> Option<Launched> {
    let since = crate::chips::session_since(turns);
    let mut runs: Vec<HookRun> = hook_log::read(home, since, &EVENTS)
        .into_iter()
        .filter(|r| r.session == session)
        .collect();
    runs.sort_by_key(|r| r.at);
    runs.iter().find_map(launched)
}

pub fn loadouts_since(home: &Path, since: OffsetDateTime) -> HashMap<String, Launched> {
    let mut runs = hook_log::read(home, since, &EVENTS);
    runs.sort_by_key(|r| r.at);
    let mut found = HashMap::new();
    for run in &runs {
        if let Some(launched) = launched(run) {
            found.entry(run.session.clone()).or_insert(launched);
        }
    }
    found
}
