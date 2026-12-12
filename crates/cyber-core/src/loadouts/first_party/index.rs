use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;

use super::Installed;

pub const AGENT_CLAUDE_CODE: &str = "claude-code";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Withdrawn {
    pub hash: String,
    pub version: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Listing {
    pub name: String,
    pub description: String,
    pub hash: String,
    pub skills: usize,
    pub bytes: usize,
    pub agents: Vec<String>,
    pub reviewed: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Index {
    pub personas: Vec<String>,
    #[serde(default)]
    pub withdrawn: Vec<Withdrawn>,
    #[serde(default, rename = "loadout")]
    pub loadouts: Vec<Listing>,
}

impl Index {
    pub fn listing(&self, name: &str) -> Option<&Listing> {
        self.loadouts.iter().find(|listing| listing.name == name)
    }

    pub fn withdrawn(&self, hash: &str) -> Option<&Withdrawn> {
        self.withdrawn.iter().find(|entry| entry.hash == hash)
    }
}

fn is_hex64(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(i, b)| {
            if i == 4 || i == 7 {
                *b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
}

pub fn parse(text: &str) -> Result<Index, String> {
    let index: Index = toml::from_str(text)
        .map_err(|e| e.message().lines().next().unwrap_or_default().to_owned())?;
    if let Some(bad) = index.personas.iter().find(|p| !is_hex64(p)) {
        return Err(format!(
            "personas: \"{}\" is not 64 lowercase hex characters",
            crate::packs::escape(bad)
        ));
    }
    for entry in &index.withdrawn {
        if !is_hex64(&entry.hash) {
            return Err("withdrawn: each hash must be 64 lowercase hex characters".to_owned());
        }
        if entry.version.trim().is_empty() || entry.reason.trim().is_empty() {
            return Err("withdrawn: each entry needs a version and a reason".to_owned());
        }
        if entry.reason.contains('\n') {
            return Err("withdrawn: a reason is one line".to_owned());
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    for listing in &index.loadouts {
        let name = crate::packs::escape(&listing.name);
        if !super::super::valid_name(&listing.name) || listing.name == super::super::NONE {
            return Err(format!("loadout \"{name}\": not a valid loadout name"));
        }
        if !seen.insert(listing.name.as_str()) {
            return Err(format!("loadout {name}: listed twice"));
        }
        if listing.description.trim().is_empty() || listing.description.contains('\n') {
            return Err(format!("loadout {name}: description is one line"));
        }
        if listing.agents != [AGENT_CLAUDE_CODE] {
            return Err(format!(
                "loadout {name}: agents must be [\"{AGENT_CLAUDE_CODE}\"]"
            ));
        }
        if !is_date(&listing.reviewed) {
            return Err(format!("loadout {name}: reviewed is not YYYY-MM-DD"));
        }
    }
    Ok(index)
}

static HASH_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^(\s*hash\s*=\s*)"[^"]*"(.*)$"#).expect("the hash-line pattern is valid")
});
static BYTES_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(\s*bytes\s*=\s*)[0-9]+(.*)$").expect("the bytes-line pattern is valid")
});
static NAME_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^\s*name\s*=\s*"([^"]*)""#).expect("the name-line pattern is valid")
});

pub fn rewrite(text: &str, built: &BTreeMap<String, Installed>) -> String {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut owner: Vec<Option<&Installed>> = vec![None; lines.len()];
    let mut start = 0;
    let mut loadout_table = false;
    for end in 0..=lines.len() {
        let header = lines.get(end).map(|line| line.trim());
        if end == lines.len() || header.is_some_and(|h| h.starts_with('[')) {
            if loadout_table {
                let name = lines[start..end]
                    .iter()
                    .find_map(|line| NAME_LINE.captures(line).map(|c| c[1].to_owned()));
                if let Some(found) = name.and_then(|name| built.get(&name)) {
                    for slot in &mut owner[start..end] {
                        *slot = Some(found);
                    }
                }
            }
            start = end;
            loadout_table = header.is_some_and(|h| h.starts_with("[[loadout]]"));
        }
    }
    let mut out = String::with_capacity(text.len());
    for (line, installed) in lines.iter().zip(owner) {
        let (body, ending) = match line.strip_suffix('\n') {
            Some(body) => (body, "\n"),
            None => (*line, ""),
        };
        let rewritten = match installed {
            Some(installed) => {
                if let Some(c) = HASH_LINE.captures(body) {
                    format!("{}\"{}\"{}", &c[1], installed.hash, &c[2])
                } else if let Some(c) = BYTES_LINE.captures(body) {
                    format!("{}{}{}", &c[1], installed.bytes, &c[2])
                } else {
                    body.to_owned()
                }
            }
            None => body.to_owned(),
        };
        out.push_str(&rewritten);
        out.push_str(ending);
    }
    out
}
