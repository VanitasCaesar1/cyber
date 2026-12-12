use std::collections::BTreeSet;
use std::path::Path;

use super::{kept, read_loadout, Error, NONE};
use crate::hooks::RowAgent;
use crate::skills::{hideable, ProfileCost, Why};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub loadout: String,
    pub agent: RowAgent,
    pub profile: String,
    pub on: Vec<String>,
    pub hidden: Vec<String>,
    pub visible: Vec<(String, Why)>,
    pub missing: Vec<String>,
    pub bytes_before: u64,
    pub bytes_after: u64,
    pub hash: String,
}

pub fn selected(home: &Path, flag: &str, profile: &ProfileCost) -> Result<Option<Resolved>, Error> {
    if flag == NONE {
        return Ok(None);
    }
    resolve(home, flag, profile).map(Some)
}

pub fn resolve(home: &Path, name: &str, profile: &ProfileCost) -> Result<Resolved, Error> {
    let loadout = read_loadout(home, name)?;
    Ok(resolve_names(&kept(home, &loadout)?, name, profile))
}

pub(super) fn resolve_names(
    kept: &BTreeSet<String>,
    loadout: &str,
    profile: &ProfileCost,
) -> Resolved {
    let mut on = BTreeSet::new();
    let mut hidden = BTreeSet::new();
    let mut visible: BTreeSet<(String, Why)> = BTreeSet::new();
    let mut bytes_after = profile.bytes();
    for counted in &profile.skills {
        let folder = counted.skill.folder.clone();
        match hideable(profile.agent, &counted.skill) {
            Ok(()) if kept.contains(&folder) => {
                on.insert(folder);
            }
            Ok(()) => {
                if counted.listed {
                    bytes_after -= counted.bytes;
                }
                hidden.insert(folder);
            }
            Err(why) => {
                visible.insert((folder, why));
            }
        }
    }
    let present: BTreeSet<&str> = profile
        .skills
        .iter()
        .map(|c| c.skill.folder.as_str())
        .collect();
    let on: Vec<String> = on.into_iter().collect();
    let hidden: Vec<String> = hidden.into_iter().collect();
    Resolved {
        loadout: loadout.to_owned(),
        agent: profile.agent,
        profile: profile.profile.clone(),
        hash: hash(profile.agent, &profile.profile, &on, &hidden),
        on,
        hidden,
        visible: visible.into_iter().collect(),
        missing: kept
            .iter()
            .filter(|name| !present.contains(name.as_str()))
            .cloned()
            .collect(),
        bytes_before: profile.bytes(),
        bytes_after,
    }
}

pub fn hash(agent: RowAgent, profile: &str, on: &[String], hidden: &[String]) -> String {
    let mut on: Vec<&String> = on.iter().collect();
    let mut hidden: Vec<&String> = hidden.iter().collect();
    on.sort();
    hidden.sort();
    let mut text = format!("agent\t{}\nprofile\t{profile}\n", agent.as_str());
    for name in on {
        text.push_str(&format!("on\t{name}\n"));
    }
    for name in hidden {
        text.push_str(&format!("hidden\t{name}\n"));
    }
    crate::hash(text.as_bytes())
}
