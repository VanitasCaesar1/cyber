use std::fs;
use std::path::{Path, PathBuf};

use super::{kept, read_instinct, read_loadout, Kind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    pub path: PathBuf,
    pub description: Option<String>,
    pub members: Vec<String>,
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing {
    pub loadouts: Vec<Listed>,
    pub instincts: Vec<Listed>,
}

impl Listing {
    pub fn problems(&self) -> Vec<(Kind, &Listed)> {
        let loadouts = self.loadouts.iter().map(|l| (Kind::Loadout, l));
        let instincts = self.instincts.iter().map(|l| (Kind::Instinct, l));
        loadouts
            .chain(instincts)
            .filter(|(_, l)| l.problem.is_some())
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.loadouts.is_empty() && self.instincts.is_empty()
    }
}

pub fn list(home: &Path) -> Listing {
    Listing {
        loadouts: files(home, Kind::Loadout)
            .into_iter()
            .map(|(name, path)| loadout(home, name, path))
            .collect(),
        instincts: files(home, Kind::Instinct)
            .into_iter()
            .map(|(name, path)| instinct(home, name, path))
            .collect(),
    }
}

fn files(home: &Path, kind: Kind) -> Vec<(String, PathBuf)> {
    let Ok(entries) = fs::read_dir(home.join(kind.folder())) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let file = entry.file_name();
        let Some(file) = file.to_str() else { continue };
        let Some(stem) = file.strip_suffix(".toml") else {
            continue;
        };
        if stem.is_empty() || file.starts_with('.') {
            continue;
        }
        if fs::metadata(entry.path()).is_ok_and(|m| m.is_dir()) {
            continue;
        }
        found.push((stem.to_owned(), entry.path()));
    }
    found.sort();
    found
}

fn instinct(home: &Path, name: String, path: PathBuf) -> Listed {
    match read_instinct(home, &name) {
        Ok(found) => Listed {
            name,
            path,
            description: found.description,
            members: found.skills,
            problem: None,
        },
        Err(e) => problem(name, path, e),
    }
}

fn loadout(home: &Path, name: String, path: PathBuf) -> Listed {
    let found = match read_loadout(home, &name) {
        Ok(found) => found,
        Err(e) => return problem(name, path, e),
    };
    let problem_text = kept(home, &found).err().map(|e| e.to_string());
    Listed {
        name,
        path,
        description: found.description,
        members: found.instincts,
        problem: problem_text,
    }
}

fn problem(name: String, path: PathBuf, error: super::Error) -> Listed {
    Listed {
        name,
        path,
        description: None,
        members: Vec::new(),
        problem: Some(error.to_string()),
    }
}
