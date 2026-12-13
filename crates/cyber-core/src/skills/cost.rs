use std::path::Path;

use super::read::{frontmatter_cut, hideable, installed_in, read_capped, CodexListing, Raw, Why};
use super::{Skill, Source, Switch};
use crate::hooks::{AgentDirs, RowAgent};

const SKILL_FILE_MAX: u64 = 1024 * 1024;

pub const BUILT_IN_NOT_COUNTED: &str =
    "Claude Code's built-in skills, which have no SKILL.md on disk";

pub const CODEX_PROFILE: &str = "codex";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Counted {
    pub skill: Skill,
    pub bytes: u64,
    pub listed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bucket {
    pub why: Why,
    pub skills: usize,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileCost {
    pub agent: RowAgent,
    pub profile: String,
    pub skills: Vec<Counted>,
}

impl ProfileCost {
    fn listed(&self) -> impl Iterator<Item = &Counted> {
        self.skills.iter().filter(|c| c.listed)
    }

    pub fn skill_count(&self) -> usize {
        self.listed().count()
    }

    pub fn bytes(&self) -> u64 {
        self.listed().map(|c| c.bytes).sum()
    }

    pub fn hideable_bytes(&self) -> u64 {
        self.listed()
            .filter(|c| hideable(self.agent, &c.skill).is_ok())
            .map(|c| c.bytes)
            .sum()
    }

    pub fn visible(&self) -> Vec<Bucket> {
        let mut buckets: Vec<Bucket> = Vec::new();
        for counted in self.listed() {
            let Err(why) = hideable(self.agent, &counted.skill) else {
                continue;
            };
            match buckets.iter_mut().find(|b| b.why == why) {
                Some(b) => {
                    b.skills += 1;
                    b.bytes += counted.bytes;
                }
                None => buckets.push(Bucket {
                    why,
                    skills: 1,
                    bytes: counted.bytes,
                }),
            }
        }
        buckets.sort_by_key(|b| b.why);
        buckets
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cost {
    pub profiles: Vec<ProfileCost>,
    pub not_counted: Vec<String>,
}

pub fn cost(dirs: &AgentDirs, folder: &Path) -> Cost {
    let found = installed_in(dirs, folder);
    let mut profiles: Vec<ProfileCost> = found
        .claude_code
        .iter()
        .map(|p| ProfileCost {
            agent: RowAgent::ClaudeCode,
            profile: p.name.clone(),
            skills: p.skills.iter().map(counted).collect(),
        })
        .collect();
    if !found.codex.is_empty() {
        let listing = CodexListing::read(dirs);
        profiles.push(ProfileCost {
            agent: RowAgent::Codex,
            profile: CODEX_PROFILE.to_owned(),
            skills: found
                .codex
                .iter()
                .map(|skill| {
                    let mut counted = counted(skill);
                    counted.listed &= listing.lists(skill);
                    counted
                })
                .collect(),
        });
    }
    let not_counted = if found.claude_code.is_empty() {
        Vec::new()
    } else {
        vec![BUILT_IN_NOT_COUNTED.to_owned()]
    };
    Cost {
        profiles,
        not_counted,
    }
}

fn counted(skill: &Skill) -> Counted {
    let (name, description) = match read_capped(&skill.path, SKILL_FILE_MAX) {
        Raw::Bytes(bytes) => {
            let (name, description) = frontmatter_cut(&String::from_utf8_lossy(&bytes), None);
            (name.unwrap_or_else(|| skill.folder.clone()), description)
        }
        _ => (skill.name.clone(), skill.description.clone()),
    };
    let name = match &skill.source {
        Source::CodexPlugin { plugin } if !name.starts_with(&format!("{plugin}:")) => {
            format!("{plugin}:{name}")
        }
        _ => name,
    };
    Counted {
        bytes: (name.len() + description.map_or(0, |d| d.len())) as u64,
        listed: skill.switch != Switch::Off,
        skill: skill.clone(),
    }
}
