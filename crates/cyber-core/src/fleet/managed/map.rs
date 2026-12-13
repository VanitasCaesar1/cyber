use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

const FORMAT: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MappedUser {
    pub name: String,
    pub home: String,
    pub unattended: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Created {
    #[serde(default)]
    pub folders: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeMap {
    pub format: u32,
    pub guard_timeout_ms: u64,
    #[serde(default)]
    pub users: BTreeMap<u32, MappedUser>,
    #[serde(default)]
    pub installed: BTreeMap<String, String>,
    #[serde(default)]
    pub created: Created,
}

impl NodeMap {
    pub fn new(guard_timeout_ms: u64) -> NodeMap {
        NodeMap {
            format: FORMAT,
            guard_timeout_ms,
            users: BTreeMap::new(),
            installed: BTreeMap::new(),
            created: Created::default(),
        }
    }

    pub fn parse(text: &str) -> Result<NodeMap> {
        let map: NodeMap = toml::from_str(text)?;
        if map.format != FORMAT {
            return Err(Error::Refused(format!(
                "the node map has format {}, not {FORMAT}",
                map.format
            )));
        }
        Ok(map)
    }

    pub fn read(path: &Path) -> Result<Option<NodeMap>> {
        match fs::read_to_string(path) {
            Ok(text) => NodeMap::parse(&text).map(Some),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Error::io_at(path, e)),
        }
    }

    pub fn render(&self) -> String {
        toml::to_string_pretty(self).unwrap_or_default()
    }

    pub fn recorded(&self, path: &Path) -> Option<&str> {
        self.installed
            .get(path.to_string_lossy().as_ref())
            .map(String::as_str)
    }

    pub fn is_unattended(&self, uid: u32) -> bool {
        self.users.get(&uid).is_some_and(|u| u.unattended)
    }
}
