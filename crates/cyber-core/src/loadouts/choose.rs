use std::path::Path;

use crate::chips::{self, Names, Scope};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Via {
    Flag,
    Project,
    Profile,
}

impl Via {
    pub fn as_str(self) -> &'static str {
        match self {
            Via::Flag => "flag",
            Via::Project => "project",
            Via::Profile => "profile",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub name: String,
    pub via: Via,
}

pub fn choose(
    flag: Option<&str>,
    defaults: &[String],
    user_home: Option<&Path>,
    profile: &str,
    folder: &Path,
) -> Option<Choice> {
    match flag {
        Some(super::NONE) => None,
        Some(name) => Some(Choice {
            name: name.to_owned(),
            via: Via::Flag,
        }),
        None => {
            let entries = chips::parse_entries_for(Names::Loadout, defaults, user_home);
            chips::scoped_default(&entries, profile, folder).map(|(name, scope)| Choice {
                name,
                via: match scope {
                    Scope::Project => Via::Project,
                    Scope::Profile => Via::Profile,
                },
            })
        }
    }
}
