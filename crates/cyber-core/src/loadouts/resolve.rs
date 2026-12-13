use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::install;
use super::{always, kept, path, read_loadout, valid_name, Error, Kind, NONE};
use crate::hooks::RowAgent;
use crate::skills::{applied_loadout, hideable, ProfileCost, Why};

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
    pub installed: Vec<String>,
    pub plugin_dir: Option<PathBuf>,
    pub unhide: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadoutSource {
    Personal,
    Installed,
    Both,
}

pub fn source(home: &Path, name: &str) -> LoadoutSource {
    let present = |path: PathBuf| fs::symlink_metadata(path).is_ok();
    let personal = present(path(home, Kind::Loadout, name));
    let installed = valid_name(name) && name != NONE && present(install::loadout_dir(home, name));
    match (personal, installed) {
        (true, true) => LoadoutSource::Both,
        (false, true) => LoadoutSource::Installed,
        _ => LoadoutSource::Personal,
    }
}

pub fn selected(home: &Path, flag: &str, profile: &ProfileCost) -> Result<Option<Resolved>, Error> {
    if flag == NONE {
        return Ok(None);
    }
    resolve(home, flag, profile).map(Some)
}

pub fn resolve(home: &Path, name: &str, profile: &ProfileCost) -> Result<Resolved, Error> {
    let mut resolved = match source(home, name) {
        LoadoutSource::Both => {
            return Err(Error::Both {
                name: name.to_owned(),
            })
        }
        LoadoutSource::Installed => resolve_installed(home, name, profile)?,
        LoadoutSource::Personal => {
            let loadout = read_loadout(home, name)?;
            resolve_names(&kept(home, &loadout)?, name, profile)
        }
    };
    if resolved.agent == RowAgent::ClaudeCode {
        if let Some(applied) = applied_loadout(home, &resolved.profile) {
            resolved.unhide = applied
                .skills
                .into_iter()
                .map(|s| s.skill)
                .filter(|skill| resolved.on.contains(skill))
                .collect();
            resolved.unhide.sort();
        }
    }
    Ok(resolved)
}

fn resolve_installed(home: &Path, name: &str, profile: &ProfileCost) -> Result<Resolved, Error> {
    let dir = install::loadout_dir(home, name);
    let bad = |why: String| Error::Bad {
        path: dir.clone(),
        why,
    };
    let view = install::view(home, name).map_err(bad)?;
    let origin = install::read_origin(&dir).map_err(bad)?;
    let installed: BTreeSet<String> = view
        .instincts
        .into_iter()
        .flat_map(|(_, skills)| skills)
        .collect();
    let kept: BTreeSet<String> = always(home)?
        .map(|always| always.skills.into_iter().collect())
        .unwrap_or_default();
    let mut resolved = resolve_names(&kept, name, profile);
    resolved.hash = hash_installed(
        resolved.agent,
        &resolved.profile,
        &resolved.on,
        &resolved.hidden,
        Some((name, &origin.pack_hash)),
    );
    resolved.installed = installed.into_iter().collect();
    resolved.plugin_dir = Some(dir.join("plugin"));
    Ok(resolved)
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
        let unlisted = profile.agent == RowAgent::Codex && !counted.listed;
        match hideable(profile.agent, &counted.skill) {
            Ok(()) if kept.contains(&folder) && unlisted => {}
            Ok(()) if kept.contains(&folder) => {
                on.insert(folder);
            }
            Ok(()) => {
                if counted.listed {
                    bytes_after -= counted.bytes;
                }
                hidden.insert(folder);
            }
            Err(_) if unlisted => {}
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
        installed: Vec::new(),
        plugin_dir: None,
        unhide: Vec::new(),
    }
}

pub fn hash(agent: RowAgent, profile: &str, on: &[String], hidden: &[String]) -> String {
    hash_installed(agent, profile, on, hidden, None)
}

pub fn hash_installed(
    agent: RowAgent,
    profile: &str,
    on: &[String],
    hidden: &[String],
    installed: Option<(&str, &str)>,
) -> String {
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
    if let Some((name, content)) = installed {
        text.push_str(&format!("installed\t{name}\t{content}\n"));
    }
    crate::hash(text.as_bytes())
}
