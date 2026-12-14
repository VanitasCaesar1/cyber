use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use time::{Duration, OffsetDateTime};

use super::loosening::{classify, Class, LooseningKind};
use super::records::{Envelope, RuleBody, StopTarget, MAX_STOP_SECS};
use super::{paths, Set};
use crate::error::{Error, Result};
use crate::guard;
use crate::org::common::{Count, Protocol, Sha256, Stream, Time, Ulid};
use crate::org::local::{Manifest, ManifestEntry};
use crate::org::record::AnyRecord;
use crate::org::{self, ContractError, Shape};
use crate::perms;
use crate::util::write_atomic;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopySource {
    Hub,
    Local,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Keep,
    Replace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Unreadable,
    TooNew,
    Compile,
    UnsignedLoosening,
    BadSignature,
    Chain,
}

impl Reason {
    pub fn as_str(self) -> &'static str {
        match self {
            Reason::Unreadable => "unreadable",
            Reason::TooNew => "too_new",
            Reason::Compile => "compile",
            Reason::UnsignedLoosening => "unsigned_loosening",
            Reason::BadSignature => "bad_signature",
            Reason::Chain => "chain",
        }
    }
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    pub copy_seq: Count,
    pub copy_hash: Sha256,
    pub rejected: Vec<(Count, Reason)>,
}

pub fn manifest_path(home: &Path, source: CopySource) -> PathBuf {
    let fleet = paths(home);
    match source {
        CopySource::Hub => fleet.hub,
        CopySource::Local => fleet.local,
    }
    .join("manifest.json")
}

pub fn read_copy(home: &Path, source: CopySource) -> Result<Option<Manifest>> {
    let path = manifest_path(home, source);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::Io(e)),
    };
    let manifest: Manifest = org::parse(&text)
        .map_err(|e| Error::Refused(format!("{} cannot be read: {e}", path.display())))?;
    if manifest.stream.is_fleet() {
        Ok(Some(manifest))
    } else {
        Err(Error::Refused(format!(
            "{} is not a fleet copy",
            path.display()
        )))
    }
}

pub fn apply(home: &Path, source: CopySource, records: Vec<Envelope>) -> Result<Applied> {
    apply_with(home, source, Mode::Keep, records)
}

pub fn apply_with(
    home: &Path,
    source: CopySource,
    mode: Mode,
    records: Vec<Envelope>,
) -> Result<Applied> {
    apply_at(home, source, mode, records, OffsetDateTime::now_utc())
}

pub fn apply_at(
    home: &Path,
    source: CopySource,
    mode: Mode,
    records: Vec<Envelope>,
    now: OffsetDateTime,
) -> Result<Applied> {
    let existing = read_copy(home, source)?;
    let mut set = existing
        .as_ref()
        .map(Set::from_manifest)
        .unwrap_or_default();
    let was_empty = set.is_empty();
    let mut org: Option<Ulid> = existing.as_ref().and_then(|m| match &m.stream {
        Stream::Fleet(org) => Some(org.clone()),
        _ => None,
    });
    let start_seq = existing.as_ref().map_or(0, |m| m.seq.get());
    let mut seq = start_seq;
    let mut rejected = Vec::new();
    let mut changed = false;

    for envelope in records {
        seq = seq.max(envelope.seq.get());
        let mut reject = |reason| rejected.push((envelope.seq, reason));

        match &org {
            Some(own) if own != &envelope.org_id => {
                reject(Reason::Unreadable);
                continue;
            }
            Some(_) => {}
            None => org = Some(envelope.org_id.clone()),
        }
        if set
            .get(&envelope.id)
            .is_some_and(|held| envelope.version <= held.version())
        {
            continue;
        }
        if envelope.too_new() {
            reject(Reason::TooNew);
            continue;
        }
        let Ok(mut record) = envelope.into_record() else {
            reject(Reason::Unreadable);
            continue;
        };
        if set
            .get(&envelope.id)
            .is_some_and(|held| held.kind() != record.kind())
        {
            reject(Reason::Unreadable);
            continue;
        }
        if compile(&record).is_err() {
            reject(Reason::Compile);
            continue;
        }
        if let Class::Loosening(kind) = classify(&set, &record) {
            if held(source, mode, was_empty, kind) {
                reject(Reason::UnsignedLoosening);
                continue;
            }
        }
        cut_stop(&mut record, now)?;
        set.insert(record);
        changed = true;
    }

    let Some(org) = org else {
        return Ok(Applied {
            copy_seq: count(0),
            copy_hash: copy_hash(&set),
            rejected,
        });
    };
    let copy_seq = count(seq);
    if changed || existing.is_none() || seq > start_seq {
        let manifest = Manifest {
            protocol: Protocol::default(),
            api: count(u64::from(org::API)),
            stream: Stream::Fleet(org),
            seq: copy_seq,
            synced_at: Time::try_from(now).map_err(contract)?,
            entries: set
                .records()
                .map(|record| ManifestEntry {
                    record: record.clone(),
                    remote: false,
                })
                .collect(),
        };
        manifest.check().map_err(contract)?;
        let path = manifest_path(home, source);
        let dir = path.parent().expect("a copy lives in a folder");
        perms::create_private_dir(dir)?;
        write_atomic(&path, &serde_json::to_vec_pretty(&manifest)?)?;
    }
    Ok(Applied {
        copy_seq,
        copy_hash: copy_hash(&set),
        rejected,
    })
}

fn contract(e: ContractError) -> Error {
    Error::Refused(e.to_string())
}

fn count(n: u64) -> Count {
    Count::new(n).expect("a count within 2^53")
}

fn held(source: CopySource, mode: Mode, was_empty: bool, kind: LooseningKind) -> bool {
    let takes_current_set =
        was_empty && (source == CopySource::Local || kind != LooseningKind::Lesson);
    let replaced = source == CopySource::Local && mode == Mode::Replace;
    !(takes_current_set || replaced)
}

pub fn copy_hash(set: &Set) -> Sha256 {
    let entries: Vec<serde_json::Value> = set.records().map(AnyRecord::to_value).collect();
    let bytes = serde_json::to_vec(&entries).expect("a record is always JSON");
    Sha256::try_from(crate::hash(&bytes)).expect("a hash is a SHA-256")
}

pub(crate) fn rule_table(body: &RuleBody) -> toml::Table {
    let strings = |values: &[String]| {
        toml::Value::Array(values.iter().cloned().map(toml::Value::String).collect())
    };
    let mut table = toml::Table::new();
    table.insert(
        "action".into(),
        toml::Value::String(body.action.to_string()),
    );
    if let Some(pattern) = &body.pattern {
        table.insert(
            "match".into(),
            toml::Value::String(pattern.as_str().to_owned()),
        );
    }
    if let Some(names) = &body.command {
        let names: Vec<String> = names.iter().map(|n| n.as_str().to_owned()).collect();
        table.insert("command".into(), strings(&names));
    }
    if let Some(args) = &body.args {
        table.insert("args".into(), toml::Value::String(args.as_str().to_owned()));
    }
    if let Some(unless) = &body.unless {
        table.insert(
            "unless".into(),
            toml::Value::String(unless.as_str().to_owned()),
        );
    }
    if let Some(repos) = &body.repo {
        let repos: Vec<String> = repos.iter().map(|r| r.as_str().to_owned()).collect();
        table.insert("repo".into(), strings(&repos));
    }
    table.insert(
        "reason".into(),
        toml::Value::String(body.reason.as_str().to_owned()),
    );
    table
}

fn compile(record: &AnyRecord) -> std::result::Result<(), String> {
    match record {
        AnyRecord::FleetRule(r) if !r.deleted => {
            guard::machine_rule_from(rule_table(&r.body), "fleet").map(|_| ())
        }
        AnyRecord::FleetStop(r) if !r.deleted => match &r.body.target {
            StopTarget::Kind(k) => {
                let kind = k.kind.as_str();
                if guard::KINDS.contains(&kind) || guard::LATER_KINDS.contains(&kind) {
                    Ok(())
                } else {
                    Err(format!("unknown kind {kind:?}"))
                }
            }
            StopTarget::Rule(_) => Ok(()),
        },
        _ => Ok(()),
    }
}

fn cut_stop(record: &mut AnyRecord, now: OffsetDateTime) -> Result<()> {
    let AnyRecord::FleetStop(stop) = record else {
        return Ok(());
    };
    if stop.deleted {
        return Ok(());
    }
    let limit = Time::try_from(now + Duration::seconds(MAX_STOP_SECS)).map_err(contract)?;
    if stop.body.ends_at.is_none_or(|end| end > limit) {
        stop.body.ends_at = Some(limit);
    }
    Ok(())
}
