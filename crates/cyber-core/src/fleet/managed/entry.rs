use std::path::{Path, PathBuf};

use super::rule::{getuid, AccountsByUid, SystemAccounts};
use super::{NodeMap, Paths};
use crate::guard::Compiled;
use crate::names;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mapped {
    pub uid: u32,
    pub user_home: PathBuf,
    pub cyber_home: PathBuf,
    pub unattended: bool,
    pub guard_timeout_ms: u64,
    pub node_present: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    StandDown,
    Broken(String),
    Mapped(Mapped),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    Hook,
    Guard,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Course {
    Silent,
    Refuse(String),
    Run(Option<Mapped>),
}

pub fn resolve(map_path: &Path, uid: u32, accounts: &dyn AccountsByUid) -> Entry {
    let map = match NodeMap::read(map_path) {
        Ok(Some(map)) => map,
        Ok(None) => return Entry::StandDown,
        Err(e) => {
            return Entry::Broken(format!(
                "the node map {} cannot be read ({})",
                map_path.display(),
                crate::util::flatten(&e.to_string())
            ))
        }
    };
    let Some(user) = map.users.get(&uid) else {
        return Entry::StandDown;
    };
    let cyber_home = PathBuf::from(&user.home);
    if !cyber_home.is_absolute() {
        return Entry::Broken(format!(
            "the node map gives user {uid} the home {}, which is not an absolute path",
            user.home
        ));
    }
    let Some(user_home) = accounts.home_of(uid).filter(|h| h.is_absolute()) else {
        return Entry::Broken(format!(
            "user {uid} has no home folder in the password database"
        ));
    };
    Entry::Mapped(Mapped {
        uid,
        node_present: crate::fleet::paths(&cyber_home).node.is_file(),
        user_home,
        cyber_home,
        unattended: user.unattended,
        guard_timeout_ms: map.guard_timeout_ms,
    })
}

pub fn production() -> Entry {
    resolve(&Paths::system().node_map, getuid(), &SystemAccounts)
}

impl Entry {
    pub fn course(self, gate: Gate, managed: bool) -> Course {
        match (self, managed) {
            (Entry::StandDown, true) => Course::Silent,
            (Entry::StandDown, false) => Course::Run(None),
            (Entry::Broken(_), false) => Course::Run(None),
            (Entry::Broken(_), true) if gate == Gate::Hook => Course::Silent,
            (Entry::Broken(why), true) => Course::Refuse(why),
            (Entry::Mapped(m), true) if !m.node_present => match gate {
                Gate::Hook => Course::Silent,
                Gate::Guard => {
                    Course::Refuse(format!("{} has no fleet/node.toml", m.cyber_home.display()))
                }
            },
            (Entry::Mapped(m), _) => Course::Run(Some(m)),
        }
    }
}

impl Mapped {
    pub fn apply_env(&self) {
        std::env::set_var("HOME", &self.user_home);
        std::env::set_var(names::HOME_VAR, &self.cyber_home);
        std::env::remove_var("CODEX_HOME");
    }

    pub fn shape(&self, mut compiled: Compiled) -> Compiled {
        if self.unattended {
            compiled = compiled.pinned();
        }
        compiled.timeout_ms = compiled.timeout_ms.min(self.guard_timeout_ms);
        compiled
    }

    pub fn timeout_ms(&self, compiled_ms: u64) -> u64 {
        compiled_ms.min(self.guard_timeout_ms)
    }
}
