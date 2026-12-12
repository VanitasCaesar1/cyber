mod agent;
mod check;
mod choose;
mod command;
pub mod first_party;
pub mod install;
mod launched;
mod list;
mod logged;
mod resolve;

use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::chips;
use crate::packs::escape;
use crate::PROTOCOL;

pub use agent::{
    find as find_agent, parse_codex_line, status as agent_status, Program, Status, MIN_CODEX,
};
pub use check::{claude_names, codex_names, compare, listing, Checked, Outcome};
pub use choose::{choose, Choice, Via};
pub use command::{launch_args, CODEX_INSTALLED_REASON};
pub use launched::{
    from_env as launched_from_env, parent_of, Launched, HASH_VAR, LAUNCHED_VAR, LOADOUT_VAR,
    VIA_VAR,
};
pub use list::{list, Listed, Listing};
pub use logged::{loadouts_since, session_loadout};
pub use resolve::{hash, hash_installed, resolve, selected, source, LoadoutSource, Resolved};

pub const ALWAYS: &str = "always";
pub const NONE: &str = "none";

const FILE_MAX: u64 = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Instinct,
    Loadout,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Instinct => "instinct",
            Kind::Loadout => "loadout",
        }
    }

    fn folder(self) -> &'static str {
        match self {
            Kind::Instinct => "instincts",
            Kind::Loadout => "loadouts",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    NotFound { kind: Kind, name: String },
    Bad { path: PathBuf, why: String },
    Both { name: String },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NotFound { kind, name } => {
                write!(f, "{} \"{}\" not found", kind.word(), escape(name))
            }
            Error::Bad { path, why } => {
                write!(f, "{}: {}", escape(&path.display().to_string()), why)
            }
            Error::Both { name } => write!(
                f,
                "two loadouts named {}: yours and an installed one",
                escape(name)
            ),
        }
    }
}

impl std::error::Error for Error {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instinct {
    pub name: String,
    pub description: Option<String>,
    pub skills: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loadout {
    pub name: String,
    pub description: Option<String>,
    pub instincts: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InstinctFile {
    protocol: String,
    description: Option<String>,
    skills: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LoadoutFile {
    protocol: String,
    description: Option<String>,
    instincts: Vec<String>,
}

pub fn path(home: &Path, kind: Kind, name: &str) -> PathBuf {
    home.join(kind.folder()).join(format!("{name}.toml"))
}

pub fn valid_name(name: &str) -> bool {
    chips::name(name).as_deref() == Some(name)
}

pub fn installed_skill(listed: &str) -> Option<(&str, &str)> {
    let (loadout, skill) = listed.strip_prefix("loadout-")?.split_once(':')?;
    (valid_name(loadout) && !skill.is_empty()).then_some((loadout, skill))
}

pub fn read_instinct(home: &Path, name: &str) -> Result<Instinct, Error> {
    let (path, text) = read_file(home, Kind::Instinct, name)?;
    parse_instinct(&path, name, &text)
}

pub(crate) fn parse_instinct(path: &Path, name: &str, text: &str) -> Result<Instinct, Error> {
    let file: InstinctFile = parse(path, text)?;
    check_protocol(path, &file.protocol)?;
    Ok(Instinct {
        name: name.to_owned(),
        description: file.description,
        skills: file.skills,
    })
}

pub fn read_loadout(home: &Path, name: &str) -> Result<Loadout, Error> {
    if name == NONE {
        return Err(Error::Bad {
            path: path(home, Kind::Loadout, name),
            why: format!("\"{NONE}\" is reserved: --loadout {NONE} means no loadout"),
        });
    }
    let (path, text) = read_file(home, Kind::Loadout, name)?;
    parse_loadout(&path, name, &text)
}

pub(crate) fn parse_loadout(path: &Path, name: &str, text: &str) -> Result<Loadout, Error> {
    let path = path.to_path_buf();
    if name == NONE {
        return Err(Error::Bad {
            path,
            why: format!("\"{NONE}\" is reserved: --loadout {NONE} means no loadout"),
        });
    }
    let file: LoadoutFile = parse(&path, text)?;
    check_protocol(&path, &file.protocol)?;
    for instinct in &file.instincts {
        if instinct == ALWAYS {
            return Err(Error::Bad {
                path,
                why: format!(
                    "\"{ALWAYS}\" is reserved: that instinct joins every loadout, so leave it out of instincts"
                ),
            });
        }
        if !valid_name(instinct) {
            return Err(Error::Bad {
                path,
                why: format!(
                    "instincts names \"{}\", which is not an instinct name",
                    escape(instinct)
                ),
            });
        }
    }
    Ok(Loadout {
        name: name.to_owned(),
        description: file.description,
        instincts: file.instincts,
    })
}

pub fn always(home: &Path) -> Result<Option<Instinct>, Error> {
    match read_instinct(home, ALWAYS) {
        Ok(found) => Ok(Some(found)),
        Err(Error::NotFound { .. }) => Ok(None),
        Err(other) => Err(other),
    }
}

pub fn kept(home: &Path, loadout: &Loadout) -> Result<BTreeSet<String>, Error> {
    let mut names = BTreeSet::new();
    for instinct in &loadout.instincts {
        names.extend(read_instinct(home, instinct)?.skills);
    }
    if let Some(always) = always(home)? {
        names.extend(always.skills);
    }
    Ok(names)
}

fn read_file(home: &Path, kind: Kind, name: &str) -> Result<(PathBuf, String), Error> {
    let shown = home
        .join(kind.folder())
        .join(format!("{}.toml", escape(name)));
    if !valid_name(name) {
        return Err(Error::Bad {
            path: shown,
            why: format!(
                "\"{}\" is not a valid {} name: lowercase letters, digits and -, starting with a letter, at most {} characters",
                escape(name),
                kind.word(),
                chips::MAX_NAME
            ),
        });
    }
    let path = path(home, kind, name);
    let bad = |why: String| Error::Bad {
        path: path.clone(),
        why,
    };
    let meta = match fs::metadata(&path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(Error::NotFound {
                kind,
                name: name.to_owned(),
            })
        }
        Err(e) => return Err(bad(format!("could not be read ({e})"))),
    };
    if !meta.is_file() {
        return Err(bad("is not a regular file".to_owned()));
    }
    if meta.len() > FILE_MAX {
        return Err(bad("is too large to be an instinct or a loadout".to_owned()));
    }
    match fs::read_to_string(&path) {
        Ok(text) => Ok((path, text)),
        Err(e) => Err(bad(format!("could not be read ({e})"))),
    }
}

fn parse<T: serde::de::DeserializeOwned>(path: &Path, text: &str) -> Result<T, Error> {
    toml::from_str(text).map_err(|e| Error::Bad {
        path: path.to_path_buf(),
        why: e.message().lines().next().unwrap_or_default().to_owned(),
    })
}

fn check_protocol(path: &Path, found: &str) -> Result<(), Error> {
    if found == PROTOCOL {
        return Ok(());
    }
    Err(Error::Bad {
        path: path.to_path_buf(),
        why: format!("protocol \"{}\" is not {PROTOCOL}", escape(found)),
    })
}

#[cfg(test)]
mod launcher_tests;
#[cfg(test)]
mod tests;
