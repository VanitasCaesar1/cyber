use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::config::{self, Config, Workspace};

use super::{Lesson, Scope};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuleScope {
    Person,
    Repository(String),
    Note(Option<String>),
}

impl RuleScope {
    pub fn is_person(&self) -> bool {
        matches!(self, RuleScope::Person)
    }

    pub fn is_repository(&self) -> bool {
        matches!(self, RuleScope::Repository(_))
    }

    pub fn is_note(&self) -> bool {
        matches!(self, RuleScope::Note(_))
    }

    pub fn repository(&self) -> Option<&str> {
        match self {
            RuleScope::Repository(key) => Some(key),
            _ => None,
        }
    }
}

impl Lesson {
    pub fn rule_scope(&self) -> Option<RuleScope> {
        match &self.links.scope {
            Some(Scope::Unknown(_)) => None,
            Some(Scope::Repository) => self
                .links
                .repository
                .as_deref()
                .map(str::trim)
                .filter(|key| !key.is_empty())
                .map(|key| RuleScope::Repository(key.to_owned())),
            Some(Scope::Machine) => Some(RuleScope::Person),
            _ if self.target.is_none() => Some(RuleScope::Person),
            _ => Some(RuleScope::Note(
                self.links
                    .workspace
                    .as_deref()
                    .map(str::trim)
                    .filter(|id| !id.is_empty())
                    .map(str::to_owned),
            )),
        }
    }
}

pub fn workspace_of(cfg: &Config, scope: &RuleScope) -> Option<Workspace> {
    let RuleScope::Note(which) = scope else {
        return None;
    };
    match which {
        None if cfg.workspaces.is_empty() => cfg.workspace.as_ref().and(Workspace::load(cfg).ok()),
        None => cfg
            .workspaces
            .iter()
            .find(|e| e.from_key)
            .and_then(|entry| Workspace::load_entry(cfg, entry).ok()),
        Some(id) => cfg
            .workspaces
            .iter()
            .filter_map(|e| Workspace::load_entry(cfg, e).ok())
            .find(|ws| crate::accept::key(Some(ws)) == *id),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Serving {
    key: String,
    first: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionScope {
    repository: Option<String>,
    workspace: Option<Serving>,
}

impl SessionScope {
    pub fn person() -> SessionScope {
        SessionScope::default()
    }

    pub fn new(cfg: &Config, ws: Option<&Workspace>, repository: Option<String>) -> SessionScope {
        SessionScope {
            repository,
            workspace: ws.map(|ws| Serving {
                key: crate::accept::key(Some(ws)),
                first: if cfg.workspaces.is_empty() {
                    cfg.workspace.as_deref() == Some(ws.root.as_path())
                } else {
                    cfg.workspaces
                        .iter()
                        .any(|e| e.from_key && e.path == ws.root)
                },
            }),
        }
    }

    pub fn in_folder(cfg: &Config, ws: Option<&Workspace>, folder: &Path) -> SessionScope {
        let repository =
            crate::scope::repository(folder, config::user_home().as_deref()).map(|(_, k)| k.key());
        SessionScope::new(cfg, ws, repository)
    }

    pub fn repository(&self) -> Option<&str> {
        self.repository.as_deref()
    }

    pub fn reaches(&self, scope: &RuleScope) -> bool {
        match scope {
            RuleScope::Person => true,
            RuleScope::Repository(key) => self.repository.as_deref() == Some(key.as_str()),
            RuleScope::Note(Some(id)) => self.workspace.as_ref().is_some_and(|w| w.key == *id),
            RuleScope::Note(None) => self.workspace.as_ref().is_some_and(|w| w.first),
        }
    }
}

#[cfg(test)]
mod tests;
