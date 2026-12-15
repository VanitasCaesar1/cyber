use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use time::OffsetDateTime;

use super::apply::{apply_with, Applied, CopySource, Mode};
use super::managed::{MappedUser, NodeMap};
use super::records::Envelope;
use super::{paths, Node};
use crate::error::{Error, Result};
use crate::index::Index;
use crate::org::common::{Time, Ulid};
use crate::perms;
use crate::session_meta::origins;
use crate::util::write_atomic;

pub const ROOT_REFUSAL: &str = "apply never runs as root; the managed hooks are a separate step, sudo cyber fleet hooks install";

pub const REJECTED_FILE: &str = "rejected.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Request {
    pub attended: Option<bool>,
    pub replace: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    pub root: bool,
    pub agent: Option<String>,
    pub terminal: bool,
    pub person_refusal: Option<String>,
    pub interactive_history: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub mode: Mode,
    pub first: bool,
    pub attended: bool,
    pub org_id: Ulid,
}

pub fn is_root() -> bool {
    super::managed::geteuid() == 0
}

pub fn current_uid() -> u32 {
    super::managed::geteuid()
}

pub fn mapped_user(map: &Path, uid: u32) -> Option<MappedUser> {
    NodeMap::read(map).ok().flatten()?.users.remove(&uid)
}

pub fn attended_refusal(map: &Path, uid: u32, attended: Option<bool>) -> Option<String> {
    if attended != Some(true) {
        return None;
    }
    let user = mapped_user(map, uid)?;
    Some(format!(
        "{} is pinned unattended by the node map ({}), so --attended is refused; a person takes it out of the fleet with sudo cyber fleet hooks uninstall --user {}",
        user.name,
        map.display(),
        user.name
    ))
}

pub fn has_interactive_sessions(home: &Path) -> bool {
    let Ok(index) = Index::open_read_only(home) else {
        return false;
    };
    origins(&index)
        .map(|all| all.values().any(|o| !o.automated && o.parent.is_none()))
        .unwrap_or(false)
}

pub fn early_refusal(caller: &Caller) -> std::result::Result<(), String> {
    if caller.root {
        return Err(ROOT_REFUSAL.into());
    }
    match &caller.person_refusal {
        Some(why) => Err(why.clone()),
        None => Ok(()),
    }
}

pub fn decide(
    node: Option<&Node>,
    bundle_org: &Ulid,
    request: Request,
    caller: &Caller,
) -> std::result::Result<Plan, String> {
    if caller.root {
        return Err(ROOT_REFUSAL.into());
    }
    if request.replace {
        if let Some(why) = &caller.person_refusal {
            return Err(why.clone());
        }
    }
    let mode = if request.replace {
        Mode::Replace
    } else {
        Mode::Keep
    };
    let Some(node) = node else {
        let Some(attended) = request.attended else {
            return Err("this machine has no fleet pins yet, so say what it is: cyber fleet apply <file> --unattended (a sandbox, a VM, a build) or --attended (a person's machine)".into());
        };
        if let Some(agent) = &caller.agent {
            return Err(format!(
                "a first apply is not for an agent: {agent} is running this. Run it yourself in a terminal, or from the image's boot script."
            ));
        }
        if caller.interactive_history && !caller.terminal {
            return Err("this machine already has interactive sessions in its index, so it is a person's machine: a first apply needs a terminal on stdin and stdout; run it yourself in a terminal".into());
        }
        return Ok(Plan {
            mode,
            first: true,
            attended,
            org_id: bundle_org.clone(),
        });
    };
    let pinned = node.org_id.clone().unwrap_or_else(|| bundle_org.clone());
    if &pinned != bundle_org && !request.replace {
        return Err(format!(
            "this node belongs to fleet {}, and the bundle is for fleet {}; moving a node to another fleet needs a person: cyber fleet apply <file> --replace, at a terminal",
            pinned.as_str(),
            bundle_org.as_str()
        ));
    }
    let attended = match request.attended {
        Some(true) if !node.attended && !request.replace => {
            return Err("moving this node from unattended to attended loosens it, so it needs a person: cyber fleet apply <file> --attended --replace, at a terminal".into());
        }
        Some(wanted) => wanted,
        None => node.attended,
    };
    Ok(Plan {
        mode,
        first: false,
        attended,
        org_id: bundle_org.clone(),
    })
}

pub fn read_bundle(path: &Path) -> Result<Vec<Envelope>> {
    let text = fs::read_to_string(path).map_err(|e| Error::io_at(path, e))?;
    let mut records = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let envelope = Envelope::parse(line).map_err(|e| {
            Error::Refused(format!(
                "{}: line {} is not a fleet record: {e}",
                path.display(),
                n + 1
            ))
        })?;
        records.push(envelope);
    }
    if records.is_empty() {
        return Err(Error::Refused(format!(
            "{} holds no records; nothing to apply",
            path.display()
        )));
    }
    Ok(records)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Rejected {
    pub seq: u64,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub applied: Applied,
    pub records: usize,
    pub node: Node,
    pub first: bool,
    pub rejected: Vec<Rejected>,
}

pub fn rejected_path(home: &Path) -> PathBuf {
    paths(home).local.join(REJECTED_FILE)
}

pub fn read_rejected(home: &Path) -> Result<Vec<Rejected>> {
    let path = rejected_path(home);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(Error::io_at(&path, e)),
    };
    let rows: Vec<serde_json::Value> = serde_json::from_str(&text)?;
    rows.iter()
        .map(|row| {
            let seq = row.get("seq").and_then(serde_json::Value::as_u64);
            let reason = row.get("reason").and_then(serde_json::Value::as_str);
            match (seq, reason) {
                (Some(seq), Some(reason)) => Ok(Rejected {
                    seq,
                    reason: reason.to_owned(),
                }),
                _ => Err(Error::Refused(format!(
                    "{} has an entry that is not {{seq, reason}}",
                    path.display()
                ))),
            }
        })
        .collect()
}

pub fn run(
    home: &Path,
    plan: &Plan,
    previous: Option<&Node>,
    records: Vec<Envelope>,
) -> Result<Outcome> {
    run_at(home, plan, previous, records, OffsetDateTime::now_utc())
}

pub fn run_at(
    home: &Path,
    plan: &Plan,
    previous: Option<&Node>,
    records: Vec<Envelope>,
    now: OffsetDateTime,
) -> Result<Outcome> {
    let count = records.len();
    let applied = apply_with(home, CopySource::Local, plan.mode, records)?;
    let node = match previous {
        None => Node {
            node_id: Ulid::try_from(ulid::Ulid::generate().to_string())
                .expect("a generated ULID is a ULID"),
            attended: plan.attended,
            org_id: Some(plan.org_id.clone()),
            hub: None,
            keyset_fingerprint: None,
            joined_at: Time::try_from(now).map_err(|e| Error::Refused(e.to_string()))?,
        },
        Some(held) => Node {
            attended: plan.attended,
            org_id: Some(plan.org_id.clone()),
            ..held.clone()
        },
    };
    if previous != Some(&node) {
        node.write(home)?;
    }
    let rejected: Vec<Rejected> = applied
        .rejected
        .iter()
        .map(|(seq, reason)| Rejected {
            seq: seq.get(),
            reason: reason.as_str().to_owned(),
        })
        .collect();
    let path = rejected_path(home);
    perms::create_private_dir(path.parent().expect("the copy lives in a folder"))?;
    write_atomic(&path, &serde_json::to_vec_pretty(&rejected)?)?;
    Ok(Outcome {
        applied,
        records: count,
        node,
        first: plan.first,
        rejected,
    })
}

pub fn remove_local(home: &Path) -> Result<bool> {
    let local = paths(home).local;
    match fs::remove_dir_all(&local) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(Error::io_at(&local, e)),
    }
}
