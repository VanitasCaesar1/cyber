use serde::{Deserialize, Serialize};

use super::common::{present, Count, MemberId, Protocol, Repo, Slug, Stream, Text, Time, Ulid};
use super::record::{AnyRecord, Kind};
use super::{ensure, ContractError, Shape};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Owner,
    Admin,
    Member,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DirectoryMember {
    pub member_id: MemberId,
    pub display_name: Text<1, 64>,
    pub email: Text<3, 254>,
    pub role: Role,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DirectoryTeam {
    pub slug: Slug,
    pub description: Text<0, 500>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub members: Option<Vec<MemberId>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub leaders: Option<Vec<MemberId>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DirectoryRepo {
    pub repo: Repo,
    pub team: Slug,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Directory {
    pub protocol: Protocol,
    pub api: Count,
    pub version: Count,
    pub members: Vec<DirectoryMember>,
    pub teams: Vec<DirectoryTeam>,
    pub repos: Vec<DirectoryRepo>,
}

impl Shape for Directory {
    fn check(&self) -> Result<(), ContractError> {
        for m in &self.members {
            ensure(m.email.as_str().contains('@'), "an email address has an @")?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ManifestEntry {
    pub record: AnyRecord,
    pub remote: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestEntryRaw {
    kind: Kind,
    record: serde_json::Value,
    remote: bool,
}

impl Serialize for ManifestEntry {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        ManifestEntryRaw {
            kind: self.record.kind(),
            record: self.record.to_value(),
            remote: self.remote,
        }
        .serialize(s)
    }
}

impl<'de> Deserialize<'de> for ManifestEntry {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = ManifestEntryRaw::deserialize(d)?;
        let record =
            AnyRecord::from_parts(raw.kind, raw.record).map_err(serde::de::Error::custom)?;
        Ok(ManifestEntry {
            record,
            remote: raw.remote,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub protocol: Protocol,
    pub api: Count,
    pub stream: Stream,
    pub seq: Count,
    pub synced_at: Time,
    pub entries: Vec<ManifestEntry>,
}

impl Shape for Manifest {
    fn check(&self) -> Result<(), ContractError> {
        ensure(
            self.stream.is_brain() || self.stream.is_fleet(),
            "a manifest mirrors a brain or a fleet",
        )?;
        let mut last: Option<&Ulid> = None;
        for entry in &self.entries {
            let id = entry.record.id();
            ensure(
                last.is_none_or(|l| l < id),
                "entries are ordered by id, one per object",
            )?;
            ensure(
                entry.record.stream() == self.stream,
                "every entry belongs to the manifest's stream",
            )?;
            ensure(
                entry.record.seq() <= self.seq,
                "no entry is past the applied seq",
            )?;
            ensure(
                !entry.remote || entry.record.kind() == Kind::File,
                "only a file can be remote",
            )?;
            last = Some(id);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Export {
    pub protocol: Protocol,
    pub api: Count,
    pub org_id: Ulid,
    pub stream: Stream,
    pub head: Count,
    pub exported_at: Time,
}

impl Shape for Export {
    fn check(&self) -> Result<(), ContractError> {
        ensure(self.stream.is_brain(), "an export holds a brain")
    }
}
