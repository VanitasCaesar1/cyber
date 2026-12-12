use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use super::super::first_party::{parse_index, Files, Index, Listing, INDEX_PATH};
use super::super::{valid_name, NONE};
use crate::config::CYBER_VERSION;
use crate::error::{Error, Result};
use crate::packs::escape;
use crate::packs::files::{tree_hash, PackFiles};
use crate::packs::install::{file_hash, hashes};
use crate::packs::origin::{Origin, OriginSource};
use crate::util::{hex, sha256};

const LICENSES_SOURCE: &str = include_str!("../../../../../registry/registry.toml");

const ORIGIN: &str = "origin.json";

const MAX_ENTRIES: usize = 2000;

const MAX_FILE_READ: u64 = 1024 * 1024;

pub fn licenses() -> &'static [String] {
    static LICENSES: OnceLock<Vec<String>> = OnceLock::new();
    LICENSES.get_or_init(|| {
        crate::packs::registry::Settings::parse(LICENSES_SOURCE)
            .map(|settings| settings.licenses)
            .unwrap_or_default()
    })
}

pub fn installed_root(home: &Path) -> PathBuf {
    home.join("installed")
}

pub fn loadouts_dir(home: &Path) -> PathBuf {
    installed_root(home).join("loadouts")
}

pub fn loadout_dir(home: &Path, name: &str) -> PathBuf {
    loadouts_dir(home).join(name)
}

pub fn built_in_index(files: Files) -> std::result::Result<Index, String> {
    let Some((_, bytes)) = files.iter().find(|(path, _)| *path == INDEX_PATH) else {
        return Err(format!("{INDEX_PATH} is missing"));
    };
    let text = std::str::from_utf8(bytes).map_err(|_| format!("{INDEX_PATH} is not UTF-8"))?;
    parse_index(text)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Health {
    Current,
    Behind,
    Withdrawn { version: String, reason: String },
    NotListed,
    Broken(String),
}

impl Health {
    pub fn is_current(&self) -> bool {
        matches!(self, Health::Current)
    }

    pub fn word(&self) -> &'static str {
        match self {
            Health::Current => "current",
            Health::Behind => "behind",
            Health::Withdrawn { .. } => "withdrawn",
            Health::NotListed => "not-listed",
            Health::Broken(_) => "broken",
        }
    }

    pub fn line(&self, name: &str) -> Option<String> {
        let shown = escape(name);
        match self {
            Health::Current => None,
            Health::Behind => Some(format!(
                "installed loadout {shown} differs from cyber {CYBER_VERSION}'s; cyber add {shown} updates it"
            )),
            Health::Withdrawn { version, reason } => Some(format!(
                "installed loadout {shown} was withdrawn in cyber {}: {}; cyber loadout remove {shown}",
                escape(version),
                escape(reason)
            )),
            Health::NotListed => Some(format!(
                "installed loadout {shown} is not in cyber {CYBER_VERSION}'s list; cyber loadout remove {shown}"
            )),
            Health::Broken(why) => Some(format!(
                "installed loadout {shown} changed on disk ({}); cyber add {shown} reinstalls it",
                escape(why)
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Info {
    pub name: String,
    pub origin: Option<Origin>,
    pub health: Health,
}

impl Info {
    pub fn hash(&self) -> Option<&str> {
        self.origin.as_ref().map(|o| o.pack_hash.as_str())
    }

    pub fn release(&self) -> Option<&str> {
        match self.origin.as_ref().map(|o| &o.source) {
            Some(OriginSource::Builtin { release }) => Some(release),
            _ => None,
        }
    }
}

pub fn receipt_hash(files: &BTreeMap<String, String>) -> String {
    let mut text = Vec::new();
    for (path, sha) in files {
        text.extend_from_slice(path.as_bytes());
        text.push(0);
        text.extend_from_slice(sha.as_bytes());
        text.push(b'\n');
    }
    hex(&sha256(&text))
}

struct Walked {
    files: BTreeMap<String, Vec<u8>>,
    odd: Vec<String>,
    empty: Vec<String>,
    too_big: Vec<String>,
}

fn walk(dir: &Path) -> Result<Walked> {
    let mut walked = Walked {
        files: BTreeMap::new(),
        odd: Vec::new(),
        empty: Vec::new(),
        too_big: Vec::new(),
    };
    let mut stack = vec![(dir.to_path_buf(), String::new())];
    let mut seen = 0usize;
    while let Some((folder, prefix)) = stack.pop() {
        let entries = fs::read_dir(&folder).map_err(|e| Error::io_at(&folder, e))?;
        let mut count = 0usize;
        for entry in entries {
            let entry = entry.map_err(|e| Error::io_at(&folder, e))?;
            count += 1;
            seen += 1;
            if seen > MAX_ENTRIES {
                return Err(Error::Pack(format!(
                    "{} holds more than {MAX_ENTRIES} entries",
                    escape(&dir.display().to_string())
                )));
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let relative = format!("{prefix}{name}");
            let path = entry.path();
            let meta = fs::symlink_metadata(&path).map_err(|e| Error::io_at(&path, e))?;
            if meta.is_dir() {
                stack.push((path, format!("{relative}/")));
            } else if meta.is_file() {
                if meta.len() > MAX_FILE_READ {
                    walked.too_big.push(relative);
                } else {
                    let bytes = fs::read(&path).map_err(|e| Error::io_at(&path, e))?;
                    walked.files.insert(relative, bytes);
                }
            } else {
                walked.odd.push(relative);
            }
        }
        if count == 0 {
            walked.empty.push(prefix.trim_end_matches('/').to_owned());
        }
    }
    Ok(walked)
}

pub fn verify(dir: &Path, origin: &Origin) -> std::result::Result<(), String> {
    if receipt_hash(&origin.files) != origin.pack_hash {
        return Err("the receipt's file list does not match its hash".to_owned());
    }
    let walked = walk(dir).map_err(|e| e.to_string())?;
    if let Some(path) = walked.odd.first() {
        return Err(format!("{path} is a link or another kind of entry"));
    }
    if let Some(path) = walked.empty.first() {
        return Err(format!("{path} is an empty folder"));
    }
    if let Some(path) = walked.too_big.first() {
        return Err(format!("{path} is larger than any installed file"));
    }
    for (path, bytes) in &walked.files {
        if path == ORIGIN {
            continue;
        }
        match origin.files.get(path) {
            None => return Err(format!("{path} is not in the receipt")),
            Some(expected) if *expected != file_hash(bytes) => {
                return Err(format!("{path} differs from the receipt"));
            }
            Some(_) => {}
        }
    }
    for path in origin.files.keys() {
        if !walked.files.contains_key(path) {
            return Err(format!("{path} is missing"));
        }
    }
    if !walked.files.contains_key(ORIGIN) {
        return Err(format!("{ORIGIN} is missing"));
    }
    Ok(())
}

pub fn read_origin(dir: &Path) -> std::result::Result<Origin, String> {
    match Origin::load(dir) {
        Ok(Some(origin)) => match origin.source {
            OriginSource::Builtin { .. } => Ok(origin),
            _ => Err("origin.json is not a built-in loadout's".to_owned()),
        },
        Ok(None) => Err("origin.json is missing".to_owned()),
        Err(e) => Err(format!("origin.json: {e}")),
    }
}

pub fn inspect(home: &Path, name: &str, index: &Index) -> Info {
    let dir = loadout_dir(home, name);
    let origin = match read_origin(&dir) {
        Ok(origin) => origin,
        Err(why) => {
            return Info {
                name: name.to_owned(),
                origin: None,
                health: Health::Broken(why),
            }
        }
    };
    let health = if let Some(entry) = index.withdrawn(&origin.pack_hash) {
        Health::Withdrawn {
            version: entry.version.clone(),
            reason: entry.reason.clone(),
        }
    } else if let Err(why) = verify(&dir, &origin) {
        Health::Broken(why)
    } else {
        match index.listing(name) {
            None => Health::NotListed,
            Some(listing) if listing.hash != origin.pack_hash => Health::Behind,
            Some(_) => Health::Current,
        }
    };
    Info {
        name: name.to_owned(),
        origin: Some(origin),
        health,
    }
}

pub fn names(home: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(loadouts_dir(home)) else {
        return Vec::new();
    };
    let mut found: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let is_dir = fs::symlink_metadata(entry.path()).is_ok_and(|m| m.is_dir());
            (is_dir && valid_name(&name) && name != NONE).then_some(name)
        })
        .collect();
    found.sort();
    found
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub listing: Option<Listing>,
    pub installed: Option<Info>,
}

pub fn catalog(home: &Path, index: &Index) -> Vec<Entry> {
    let mut entries: Vec<Entry> = index
        .loadouts
        .iter()
        .map(|listing| Entry {
            name: listing.name.clone(),
            listing: Some(listing.clone()),
            installed: dir_exists(home, &listing.name).then(|| inspect(home, &listing.name, index)),
        })
        .collect();
    for name in names(home) {
        if index.listing(&name).is_none() {
            let info = inspect(home, &name, index);
            entries.push(Entry {
                name,
                listing: None,
                installed: Some(info),
            });
        }
    }
    entries
}

fn dir_exists(home: &Path, name: &str) -> bool {
    fs::symlink_metadata(loadout_dir(home, name)).is_ok_and(|m| m.is_dir())
}

pub(super) struct Disk {
    pub files: PackFiles,
    pub hash: String,
}

pub(super) fn read_disk(dir: &Path) -> Result<Disk> {
    let walked = walk(dir)?;
    let mut files = PackFiles::default();
    let mut pseudo = PackFiles::default();
    for (path, bytes) in walked.files {
        pseudo.insert(path.clone(), bytes.clone());
        files.insert(path, bytes);
    }
    for path in walked.odd {
        pseudo.insert(path, b"\0odd".to_vec());
    }
    for path in walked.empty {
        pseudo.insert(path, b"\0empty".to_vec());
    }
    for path in walked.too_big {
        pseudo.insert(path, b"\0big".to_vec());
    }
    let hash = tree_hash(pseudo.iter());
    Ok(Disk { files, hash })
}

pub(super) fn without_origin(files: &PackFiles) -> PackFiles {
    let mut kept = PackFiles::default();
    for (path, bytes) in files.iter() {
        if path != ORIGIN {
            kept.insert(path.to_owned(), bytes.to_vec());
        }
    }
    kept
}

pub(super) fn receipt_files(files: &PackFiles) -> BTreeMap<String, String> {
    hashes(files)
}
