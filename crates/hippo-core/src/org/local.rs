//! Files on the member's machine (`contracts/org/schemas/local/`): the
//! directory, a stream's mirror manifest and an export's `export.json`.

use serde::{Deserialize, Serialize};

use super::common::{present, Count, MemberId, Protocol, Repo, Slug, Stream, Text, Time, Ulid};
use super::record::{AnyRecord, Kind};
use super::{ensure, ContractError, Shape};

/// A member's org role, as Lullaby holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// `owner`
    Owner,
    /// `admin`
    Admin,
    /// `member`
    Member,
}

/// A member in the directory.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DirectoryMember {
    /// Their id.
    pub member_id: MemberId,
    /// 1 to 64 characters, unique in the org.
    pub display_name: Text<1, 64>,
    /// Their email address, at most 254 characters.
    pub email: Text<3, 254>,
    /// Their org role.
    pub role: Role,
}

/// A team in the directory.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DirectoryTeam {
    /// Its slug.
    pub slug: Slug,
    /// Up to 500 characters.
    pub description: Text<0, 500>,
    /// Its members, when the hub shows them to this reader.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub members: Option<Vec<MemberId>>,
    /// Its leaders, when the hub shows them to this reader.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub leaders: Option<Vec<MemberId>>,
}

/// A repository and its owning team.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DirectoryRepo {
    /// The normalised address.
    pub repo: Repo,
    /// The owning team.
    pub team: Slug,
}

/// `$HIPPO_HOME/mirror/<org_id>/directory.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Directory {
    /// `HIPPO_V1`
    pub protocol: Protocol,
    /// The API version.
    pub api: Count,
    /// The directory's version.
    pub version: Count,
    /// Every member.
    pub members: Vec<DirectoryMember>,
    /// Every team.
    pub teams: Vec<DirectoryTeam>,
    /// Every owned repository.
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

/// One object in a stream's manifest: its newest version.
#[derive(Debug, Clone, PartialEq)]
pub struct ManifestEntry {
    /// The record.
    pub record: AnyRecord,
    /// True for a file whose bytes are not in `objects/`.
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

/// `$HIPPO_HOME/mirror/<org_id>/<folder>/manifest.json`: what one stream's
/// mirror holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// `HIPPO_V1`
    pub protocol: Protocol,
    /// The API version.
    pub api: Count,
    /// The stream.
    pub stream: Stream,
    /// The last `seq` applied.
    pub seq: Count,
    /// When it was last brought up to date.
    pub synced_at: Time,
    /// One entry per object, ordered by id.
    pub entries: Vec<ManifestEntry>,
}

impl Shape for Manifest {
    fn check(&self) -> Result<(), ContractError> {
        ensure(self.stream.is_brain(), "a manifest mirrors a brain")?;
        let mut last: Option<&Ulid> = None;
        for entry in &self.entries {
            let id = entry.record.id();
            ensure(
                last.is_none_or(|l| l < id),
                "entries are ordered by id, one per object",
            )?;
            ensure(
                entry.record.brain() == &self.stream,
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

/// `export.json` at the top of `hippo org export`'s output.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Export {
    /// `HIPPO_V1`
    pub protocol: Protocol,
    /// The API version.
    pub api: Count,
    /// The org.
    pub org_id: Ulid,
    /// The stream exported.
    pub stream: Stream,
    /// The stream's newest `seq` at export.
    pub head: Count,
    /// When.
    pub exported_at: Time,
}

impl Shape for Export {
    fn check(&self) -> Result<(), ContractError> {
        ensure(self.stream.is_brain(), "an export holds a brain")
    }
}
