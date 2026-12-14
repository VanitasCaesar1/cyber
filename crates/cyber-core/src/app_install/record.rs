use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::trust::{executable, TEAM};
use crate::error::{Error, Result};
use crate::perms;
use crate::util::{hex, sha256, write_atomic};

pub const FORMAT: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Previous {
    pub version: Option<String>,
    pub ours: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub format: u32,
    pub version: String,
    pub path: PathBuf,
    pub asset: Option<String>,
    pub asset_sha256: Option<String>,
    pub binary_sha256: String,
    pub team: String,
    pub previous: Option<Previous>,
}

impl Record {
    pub fn new(version: &str, path: &Path, binary_sha256: &str) -> Record {
        Record {
            format: FORMAT,
            version: version.to_owned(),
            path: path.to_path_buf(),
            asset: None,
            asset_sha256: None,
            binary_sha256: binary_sha256.to_owned(),
            team: TEAM.to_owned(),
            previous: None,
        }
    }
}

pub fn app_dir(home: &Path) -> PathBuf {
    home.join("app")
}

pub fn path(home: &Path) -> PathBuf {
    app_dir(home).join("record.json")
}

pub fn read(home: &Path) -> Option<Record> {
    let text = fs::read_to_string(path(home)).ok()?;
    let record: Record = serde_json::from_str(&text).ok()?;
    (record.format == FORMAT).then_some(record)
}

pub fn write(home: &Path, record: &Record) -> Result<()> {
    perms::create_private_dir(&app_dir(home))?;
    let file = path(home);
    let mut text =
        serde_json::to_string_pretty(record).map_err(|e| Error::Record(e.to_string()))?;
    text.push('\n');
    write_atomic(&file, text.as_bytes())?;
    set_private(&file)
}

#[cfg(unix)]
fn set_private(file: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    fs::set_permissions(file, fs::Permissions::from_mode(perms::FILE_MODE))
        .map_err(|e| Error::io_at(file, e))
}

#[cfg(not(unix))]
fn set_private(_file: &Path) -> Result<()> {
    Ok(())
}

pub fn remove(home: &Path) -> Result<()> {
    let file = path(home);
    match fs::remove_file(&file) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Error::io_at(&file, e)),
    }
}

pub fn binary_sha256(app: &Path) -> Option<String> {
    let bytes = fs::read(executable(app)).ok()?;
    Some(hex(&sha256(&bytes)))
}

pub fn file_sha256(file: &Path) -> Result<String> {
    let bytes = fs::read(file).map_err(|e| Error::io_at(file, e))?;
    Ok(hex(&sha256(&bytes)))
}
