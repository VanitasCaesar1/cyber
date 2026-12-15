use std::cmp::Ordering;

use super::tools::Tools;
use crate::error::{Error, Result};

const RELEASES: &str = "https://github.com/VanitasCaesar1/cyber/releases";
const LOCAL_HTTP: &str = "http://127.0.0.1";

pub const BASE_VAR: &str = "CYBER_BASE_URL";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocols {
    Https,
    Local,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chip {
    Arm,
    Intel,
}

impl Chip {
    pub fn of(arm64: bool) -> Chip {
        if arm64 {
            Chip::Arm
        } else {
            Chip::Intel
        }
    }

    pub fn target(self) -> &'static str {
        match self {
            Chip::Arm => "aarch64-apple-darwin",
            Chip::Intel => "x86_64-apple-darwin",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    folder: Option<String>,
    local: bool,
}

impl Source {
    pub fn github() -> Source {
        Source {
            folder: None,
            local: false,
        }
    }

    pub fn from_value(value: Option<&str>) -> Result<Source> {
        let Some(base) = value.map(str::trim).filter(|v| !v.is_empty()) else {
            return Ok(Source::github());
        };
        let local = base.starts_with("file://")
            || base
                .strip_prefix(LOCAL_HTTP)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with([':', '/']));
        if !local && !base.starts_with("https://") {
            return Err(Error::Refused(format!(
                "{BASE_VAR} must be a file:// folder, an http://127.0.0.1 address or an https:// address. Nothing was installed."
            )));
        }
        Ok(Source {
            folder: Some(base.trim_end_matches('/').to_owned()),
            local,
        })
    }

    pub fn is_folder(&self) -> bool {
        self.folder.is_some()
    }

    pub fn protocols(&self) -> Protocols {
        if self.local {
            Protocols::Local
        } else {
            Protocols::Https
        }
    }

    pub fn file_url(&self, version: &str, file: &str) -> String {
        match &self.folder {
            Some(base) => format!("{base}/{file}"),
            None => format!("{RELEASES}/download/v{version}/{file}"),
        }
    }

    pub fn require_version(&self, requested: Option<&str>) -> Result<()> {
        if self.is_folder() && requested.is_none() {
            return Err(Error::Refused(format!(
                "{BASE_VAR} is set, so --version is required. Nothing was installed."
            )));
        }
        Ok(())
    }

    pub fn latest(&self, tools: &dyn Tools) -> Result<String> {
        self.require_version(None)?;
        let url = format!("{RELEASES}/latest");
        let effective = tools.curl_head(&url, Protocols::Https).map_err(|why| {
            Error::Refused(format!(
                "Couldn't look up the latest release ({why}). Nothing was installed; run the command again to retry."
            ))
        })?;
        parse_latest(&effective).ok_or_else(|| {
            Error::Refused(
                "Couldn't read the latest version from the release page. Nothing was installed."
                    .to_owned(),
            )
        })
    }
}

pub fn is_version(text: &str) -> bool {
    let mut parts = 0;
    for part in text.split('.') {
        parts += 1;
        if part.is_empty() || part.len() > 9 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
    }
    parts == 3
}

pub fn check_version(text: &str) -> Result<()> {
    if is_version(text) {
        Ok(())
    } else {
        Err(Error::Refused(format!("{text} is not a version.")))
    }
}

pub fn parse_latest(effective_url: &str) -> Option<String> {
    let (_, tail) = effective_url.trim().rsplit_once("/tag/v")?;
    is_version(tail).then(|| tail.to_owned())
}

pub fn compare(a: &str, b: &str) -> Option<Ordering> {
    let numbers = |text: &str| -> Option<Vec<u64>> {
        is_version(text).then(|| text.split('.').filter_map(|p| p.parse().ok()).collect())
    };
    Some(numbers(a)?.cmp(&numbers(b)?))
}

pub fn asset_name(version: &str, chip: Chip) -> String {
    format!("Cyber-{version}-{}.zip", chip.target())
}

pub fn checksum_name(asset: &str) -> String {
    format!("{asset}.sha256")
}

pub fn parse_checksum(text: &str, asset: &str) -> Option<String> {
    let mut words = text.split_whitespace();
    let sum = words.next()?;
    if sum.len() != 64 || !sum.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return None;
    }
    match words.next() {
        Some(name) if name.trim_start_matches('*') != asset => None,
        _ => Some(sum.to_owned()),
    }
}
