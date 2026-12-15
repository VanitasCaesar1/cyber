pub mod apply;
pub mod bundle;
pub mod hooks_cli;
pub mod local_apply;
pub mod loosening;
pub mod managed;
pub mod marks;
pub mod pending;
pub mod records;
pub mod status;
pub mod unguarded;

#[cfg(test)]
mod local_apply_tests;
#[cfg(test)]
mod marks_tests;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::org::common::{HttpsUrl, Time, Ulid};
use crate::org::local::Manifest;
use crate::org::record::AnyRecord;
use crate::perms;
use crate::util::write_atomic;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FleetPaths {
    pub root: PathBuf,
    pub node: PathBuf,
    pub hub: PathBuf,
    pub local: PathBuf,
    pub outbox: PathBuf,
    pub confirmed: PathBuf,
    pub keys: PathBuf,
    pub marks: PathBuf,
}

pub fn paths(home: &Path) -> FleetPaths {
    let root = home.join("fleet");
    FleetPaths {
        node: root.join("node.toml"),
        hub: root.join("hub"),
        local: root.join("local"),
        outbox: root.join("outbox"),
        confirmed: root.join("confirmed.json"),
        keys: root.join("keys"),
        marks: root.join("marks.json"),
        root,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub node_id: Ulid,
    pub attended: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub org_id: Option<Ulid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hub: Option<HttpsUrl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keyset_fingerprint: Option<String>,
    pub joined_at: Time,
}

impl Node {
    pub fn read(home: &Path) -> Result<Option<Node>> {
        let path = paths(home).node;
        match fs::read_to_string(&path) {
            Ok(text) => Ok(Some(toml::from_str(&text)?)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Error::io_at(&path, e)),
        }
    }

    pub fn write(&self, home: &Path) -> Result<()> {
        let fleet = paths(home);
        perms::create_private_dir(&fleet.root)?;
        let text = toml::to_string_pretty(self).map_err(|e| Error::Refused(e.to_string()))?;
        write_atomic(&fleet.node, text.as_bytes())?;
        if perms::mode(&fleet.node).is_some_and(|m| m & 0o077 != 0) {
            perms::fix(&fleet.root)?;
        }
        Ok(())
    }
}

pub fn unattended(home: &Path) -> bool {
    !matches!(
        Node::read(home),
        Ok(None) | Ok(Some(Node { attended: true, .. }))
    )
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Set {
    entries: BTreeMap<Ulid, AnyRecord>,
}

impl Set {
    pub fn from_manifest(manifest: &Manifest) -> Set {
        Set {
            entries: manifest
                .entries
                .iter()
                .map(|e| (e.record.id().clone(), e.record.clone()))
                .collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn get(&self, id: &Ulid) -> Option<&AnyRecord> {
        self.entries.get(id)
    }

    pub fn insert(&mut self, record: AnyRecord) {
        self.entries.insert(record.id().clone(), record);
    }

    pub fn records(&self) -> impl Iterator<Item = &AnyRecord> {
        self.entries.values()
    }

    pub fn live(&self) -> impl Iterator<Item = &AnyRecord> {
        self.entries.values().filter(|r| !is_deleted(r))
    }

    pub fn live_record(&self, id: &Ulid) -> Option<&AnyRecord> {
        self.get(id).filter(|r| !is_deleted(r))
    }
}

pub fn is_deleted(record: &AnyRecord) -> bool {
    match record {
        AnyRecord::FleetRule(r) => r.deleted,
        AnyRecord::FleetLesson(r) => r.deleted,
        AnyRecord::FleetStop(r) => r.deleted,
        AnyRecord::FleetSettings(r) => r.deleted,
        AnyRecord::FleetKeyset(r) => r.deleted,
        _ => false,
    }
}
