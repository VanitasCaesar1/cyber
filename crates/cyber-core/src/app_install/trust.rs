use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

use super::tools::{SelfCheck, Tools};
use crate::error::{Error, Result};

pub const TEAM: &str = "CAW7D69X8Q";

pub const REQUIREMENT: &str = "anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] exists and certificate leaf[field.1.2.840.113635.100.6.1.13] exists and certificate leaf[subject.OU] = \"CAW7D69X8Q\"";

pub const BUNDLE_ID: &str = "dev.cyber.app";

pub const APP_NAME: &str = "Cyber.app";

const NOTARISED: &str = "Notarized Developer ID";

pub const KEY_ID: &str = "CFBundleIdentifier";
pub const KEY_VERSION: &str = "CFBundleShortVersionString";
pub const KEY_CONTRACT: &str = "CyberOnboardContract";
pub const KEY_SELF_CHECK: &str = "CyberSelfCheck";

pub fn info_plist(app: &Path) -> PathBuf {
    app.join("Contents").join("Info.plist")
}

pub fn helper(app: &Path) -> PathBuf {
    app.join("Contents").join("Helpers").join("cyber")
}

pub fn executable(app: &Path) -> PathBuf {
    app.join("Contents").join("MacOS").join("cyber-app")
}

pub fn single_app(dir: &Path) -> Option<PathBuf> {
    let mut names = fs::read_dir(dir)
        .ok()?
        .map(|entry| entry.map(|e| e.file_name()))
        .collect::<std::result::Result<Vec<_>, _>>()
        .ok()?;
    if names.len() != 1 || names.remove(0) != APP_NAME {
        return None;
    }
    let app = dir.join(APP_NAME);
    if !fs::symlink_metadata(&app).ok()?.is_dir() {
        return None;
    }
    let mut walk = walkdir::WalkDir::new(&app).follow_links(false).into_iter();
    walk.all(|entry| entry.is_ok_and(|e| !e.path_is_symlink()))
        .then_some(app)
}

pub fn contract_of(status_output: &str) -> Option<u32> {
    status_output.lines().find_map(|line| {
        let value: Value = serde_json::from_str(line).ok()?;
        if value.get("event")?.as_str()? != "status" {
            return None;
        }
        u32::try_from(value.get("engine")?.get("contract")?.as_u64()?).ok()
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub version: String,
    pub contract: u32,
}

fn stop(message: String) -> Error {
    Error::Refused(message)
}

fn not_supported(version: &str) -> Error {
    stop(format!(
        "Cyber {version} is older than cyber app supports (it has no self-check). Download it from the release page."
    ))
}

pub fn check(
    tools: &dyn Tools,
    app: &Path,
    expected: Option<&str>,
    self_check_wait: Duration,
) -> Result<Checked> {
    let plist = info_plist(app);
    let found_version = tools.plist_read(&plist, KEY_VERSION);
    let version = expected
        .map(str::to_owned)
        .or_else(|| found_version.clone())
        .unwrap_or_else(|| "of unknown version".to_owned());
    let engine = helper(app);
    for path in [app, engine.as_path()] {
        if tools.codesign_verify(path, REQUIREMENT).is_err() {
            return Err(stop(format!(
                "Cyber {version} isn't signed by the Cyber project's Developer ID. Nothing was installed."
            )));
        }
    }
    match tools.spctl_assess(app) {
        Ok(text) if text.contains(NOTARISED) => {}
        Ok(text) => {
            let line = text
                .lines()
                .map(str::trim)
                .find(|l| l.starts_with("source="))
                .unwrap_or("accepted, but not as notarised");
            return Err(stop(format!(
                "macOS doesn't accept Cyber {version} as notarised ({line}). Nothing was installed."
            )));
        }
        Err(line) => {
            return Err(stop(format!(
                "macOS doesn't accept Cyber {version} as notarised ({line}). Nothing was installed."
            )))
        }
    }
    let id = tools.plist_read(&plist, KEY_ID);
    if id.as_deref() != Some(BUNDLE_ID) {
        return Err(stop(format!(
            "Cyber {version} isn't Cyber.app (its bundle id is {}). Nothing was installed.",
            id.as_deref().unwrap_or("missing")
        )));
    }
    if found_version.as_deref() != Some(version.as_str()) {
        return Err(stop(format!(
            "The app inside Cyber {version} reports version {}. Nothing was installed.",
            found_version.as_deref().unwrap_or("none")
        )));
    }
    if tools.plist_read(&plist, KEY_SELF_CHECK).is_none() {
        return Err(not_supported(&version));
    }
    let needed: u32 = tools
        .plist_read(&plist, KEY_CONTRACT)
        .and_then(|text| text.parse().ok())
        .ok_or_else(|| not_supported(&version))?;
    match tools.run_engine_version(&engine) {
        Ok(found) if found == version => {}
        Ok(found) => {
            return Err(stop(format!(
                "The engine inside Cyber {version} reports {found}. Nothing was installed."
            )))
        }
        Err(why) => {
            return Err(stop(format!(
                "The engine inside Cyber {version} reports {why}. Nothing was installed."
            )))
        }
    }
    let scratch = tempfile::tempdir().map_err(Error::Io)?;
    for dir in ["home", "user"] {
        let dir = scratch.path().join(dir);
        fs::create_dir(&dir).map_err(|e| Error::io_at(&dir, e))?;
    }
    let got = tools
        .run_engine_status(&engine, scratch.path())
        .ok()
        .and_then(|text| contract_of(&text))
        .unwrap_or(0);
    if got < needed {
        return Err(stop(format!(
            "The engine inside Cyber {version} is older than its app (contract {got}, needs {needed}). Nothing was installed."
        )));
    }
    match tools.self_check(&executable(app), self_check_wait) {
        SelfCheck::Passed => {}
        SelfCheck::Failed(line) => {
            return Err(stop(format!(
                "Cyber {version} failed its self-check: {line}. Nothing was installed."
            )))
        }
        SelfCheck::TimedOut => {
            return Err(stop(format!(
            "Cyber {version} didn't finish its self-check in {} seconds. Nothing was installed.",
            self_check_wait.as_secs()
        )))
        }
    }
    Ok(Checked {
        version,
        contract: got,
    })
}
