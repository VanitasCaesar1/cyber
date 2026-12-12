use std::collections::BTreeSet;
use std::fmt;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::{parse_version, CYBER_VERSION};
use crate::guard::Action;
use crate::org::common::{
    nullable, present, Count, CyberVersion, Protocol, Repo, Sha256, Text, Time, Ulid, Version,
};
use crate::org::record::AnyRecord;
use crate::org::{ensure, ContractError, Shape};

pub const DEFAULT_BOUND_SECS: u32 = 900;
pub const DEFAULT_REMOVAL_BOUND_SECS: u32 = 86_400;
pub const MAX_STOP_SECS: i64 = 86_400;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum FleetKind {
    #[serde(rename = "fleet-rule")]
    Rule,
    #[serde(rename = "fleet-lesson")]
    Lesson,
    #[serde(rename = "fleet-stop")]
    Stop,
    #[serde(rename = "fleet-settings")]
    Settings,
    #[serde(rename = "fleet-keyset")]
    Keyset,
}

impl FleetKind {
    pub fn name(self) -> &'static str {
        match self {
            FleetKind::Rule => "fleet-rule",
            FleetKind::Lesson => "fleet-lesson",
            FleetKind::Stop => "fleet-stop",
            FleetKind::Settings => "fleet-settings",
            FleetKind::Keyset => "fleet-keyset",
        }
    }

    pub fn parse(name: &str) -> Option<FleetKind> {
        [
            FleetKind::Rule,
            FleetKind::Lesson,
            FleetKind::Stop,
            FleetKind::Settings,
            FleetKind::Keyset,
        ]
        .into_iter()
        .find(|k| k.name() == name)
    }
}

impl fmt::Display for FleetKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AuthorKind {
    Person,
    Node,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Author {
    pub kind: AuthorKind,
    pub id: Ulid,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnvelopeAuthor {
    pub kind: AuthorKind,
    pub id: Ulid,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    pub protocol: Protocol,
    pub id: Ulid,
    pub org_id: Ulid,
    pub kind: String,
    pub seq: Count,
    pub version: Count,
    #[serde(deserialize_with = "nullable")]
    pub base_version: Option<Count>,
    pub written_at: Time,
    pub cyber_version: CyberVersion,
    pub min_cyber_version: Version,
    pub author: EnvelopeAuthor,
    pub deleted: bool,
    pub body: Value,
}

impl Envelope {
    pub fn parse(text: &str) -> Result<Envelope, ContractError> {
        Ok(serde_json::from_str(text)?)
    }

    pub fn too_new(&self) -> bool {
        too_new(self.min_cyber_version.as_str())
    }

    pub fn into_record(&self) -> Result<AnyRecord, ContractError> {
        let kind = FleetKind::parse(&self.kind)
            .ok_or_else(|| ContractError(format!("not a fleet kind: {:?}", self.kind)))?;
        let value = serde_json::to_value(self)?;
        AnyRecord::from_parts(kind.into(), value)
    }
}

pub fn too_new(min_cyber_version: &str) -> bool {
    match (
        parse_version(min_cyber_version),
        parse_version(CYBER_VERSION),
    ) {
        (Some(floor), Some(ours)) => floor > ours,
        _ => true,
    }
}

pub trait Body: Serialize + DeserializeOwned {
    const KIND: FleetKind;

    fn check(&self) -> Result<(), ContractError> {
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record<B> {
    pub protocol: Protocol,
    pub id: Ulid,
    pub org_id: Ulid,
    pub kind: FleetKind,
    pub seq: Count,
    pub version: Count,
    #[serde(deserialize_with = "nullable")]
    pub base_version: Option<Count>,
    pub written_at: Time,
    pub cyber_version: CyberVersion,
    pub min_cyber_version: Version,
    pub author: Author,
    pub deleted: bool,
    pub body: B,
}

impl<B: Body> Shape for Record<B> {
    fn check(&self) -> Result<(), ContractError> {
        ensure(self.seq.get() >= 1, "seq starts at 1")?;
        ensure(self.version.get() >= 1, "version starts at 1")?;
        ensure(
            self.kind == B::KIND,
            format!("a {} record has a {} body", self.kind, B::KIND),
        )?;
        self.body.check()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Measured {
    pub calls: Count,
    pub share: f64,
    pub days: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleBody {
    pub rule_id: Ulid,
    pub action: Action,
    #[serde(
        rename = "match",
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub pattern: Option<Text<1, 2000>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub command: Option<Vec<Text<1, 100>>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub args: Option<Text<1, 500>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub unless: Option<Text<1, 500>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub repo: Option<Vec<Repo>>,
    pub reason: Text<1, 120>,
    pub measured: Measured,
}

fn is_remote(entry: &Repo) -> bool {
    let first = entry.as_str().split('/').next().unwrap_or_default();
    let drive =
        first.len() == 2 && first.ends_with(':') && first.as_bytes()[0].is_ascii_alphabetic();
    !first.starts_with('~') && !drive
}

impl Body for RuleBody {
    const KIND: FleetKind = FleetKind::Rule;

    fn check(&self) -> Result<(), ContractError> {
        ensure(
            self.pattern.is_some() != self.command.is_some(),
            "a rule has a match or a command, and not both",
        )?;
        ensure(
            self.command.is_some() || (self.args.is_none() && self.unless.is_none()),
            "args and unless need a command",
        )?;
        if let Some(names) = &self.command {
            ensure(
                (1..=10).contains(&names.len()),
                "a command lists 1 to 10 program names",
            )?;
            ensure(
                names
                    .iter()
                    .all(|n| !n.as_str().contains(|c: char| c == '/' || c.is_whitespace())),
                "a program name has no folder and no space",
            )?;
        }
        if let Some(repos) = &self.repo {
            ensure(
                (1..=20).contains(&repos.len()),
                "a rule lists 1 to 20 repositories",
            )?;
            ensure(
                repos.iter().all(is_remote),
                "a fleet rule names a repository by its remote, never a folder",
            )?;
        }
        ensure(
            self.measured.share.is_finite() && (0.0..=1.0).contains(&self.measured.share),
            "measured share is 0 to 1",
        )?;
        ensure(
            (1..=365).contains(&self.measured.days),
            "measured days is 1 to 365",
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LessonBody {
    pub lesson_id: Ulid,
    pub text: Text<1, 2000>,
}

impl Body for LessonBody {
    const KIND: FleetKind = FleetKind::Lesson;
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleTarget {
    pub rule_id: Ulid,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KindTarget {
    pub kind: Text<1, 40>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum StopTarget {
    Rule(RuleTarget),
    Kind(KindTarget),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StopBody {
    pub target: StopTarget,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub ends_at: Option<Time>,
    pub reason: Text<1, 120>,
}

impl Body for StopBody {
    const KIND: FleetKind = FleetKind::Stop;

    fn check(&self) -> Result<(), ContractError> {
        if let StopTarget::Kind(k) = &self.target {
            let name = k.kind.as_str();
            ensure(
                name.starts_with(|c: char| c.is_ascii_lowercase())
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
                "a kind is lower-case words joined by hyphens",
            )?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OnStale {
    Matched,
    All,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingsBody {
    pub bound_secs: u32,
    pub removal_bound_secs: u32,
    pub on_stale: OnStale,
}

impl Default for SettingsBody {
    fn default() -> Self {
        SettingsBody {
            bound_secs: DEFAULT_BOUND_SECS,
            removal_bound_secs: DEFAULT_REMOVAL_BOUND_SECS,
            on_stale: OnStale::Matched,
        }
    }
}

impl Body for SettingsBody {
    const KIND: FleetKind = FleetKind::Settings;

    fn check(&self) -> Result<(), ContractError> {
        ensure(
            (60..=604_800).contains(&self.bound_secs),
            "bound_secs is 60 to 604800",
        )?;
        ensure(
            (3600..=2_592_000).contains(&self.removal_bound_secs),
            "removal_bound_secs is 3600 to 2592000",
        )
    }
}

fn base64url(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PublicKey(String);

impl PublicKey {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for PublicKey {
    type Error = ContractError;
    fn try_from(s: String) -> Result<Self, ContractError> {
        let ok = base64url(&s, 87)
            && s.starts_with('B')
            && s.as_bytes()[1] <= b'P'
            && s.as_bytes()[1] >= b'A'
            && s.ends_with(['A', 'Q', 'g', 'w']);
        if ok {
            Ok(PublicKey(s))
        } else {
            Err(ContractError(format!(
                "not an uncompressed P-256 point in base64url: {s:?}"
            )))
        }
    }
}

impl From<PublicKey> for String {
    fn from(key: PublicKey) -> String {
        key.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Signature(String);

impl Signature {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Signature {
    type Error = ContractError;
    fn try_from(s: String) -> Result<Self, ContractError> {
        if base64url(&s, 86) && s.ends_with(|c| "AEIMQUYcgkosw048".contains(c)) {
            Ok(Signature(s))
        } else {
            Err(ContractError(format!(
                "not a 64-byte signature in base64url: {s:?}"
            )))
        }
    }
}

impl From<Signature> for String {
    fn from(sig: Signature) -> String {
        sig.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Alg {
    #[serde(rename = "ES256")]
    Es256,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeyScope {
    Fleet,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyEntry {
    pub key_id: Ulid,
    pub public_key: PublicKey,
    pub alg: Alg,
    pub scope: KeyScope,
    pub label: Text<1, 64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveryKey {
    pub public_key: PublicKey,
    pub alg: Alg,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum SignedBy {
    Recovery,
    Key(Ulid),
}

impl TryFrom<String> for SignedBy {
    type Error = ContractError;
    fn try_from(s: String) -> Result<Self, ContractError> {
        if s == "recovery" {
            Ok(SignedBy::Recovery)
        } else {
            Ulid::try_from(s).map(SignedBy::Key)
        }
    }
}

impl From<SignedBy> for String {
    fn from(by: SignedBy) -> String {
        match by {
            SignedBy::Recovery => "recovery".to_string(),
            SignedBy::Key(id) => id.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeysetBody {
    pub keys: Vec<KeyEntry>,
    pub recovery: RecoveryKey,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub prev_keyset_hash: Option<Sha256>,
    pub signed_by: SignedBy,
    pub sig: Signature,
}

impl Body for KeysetBody {
    const KIND: FleetKind = FleetKind::Keyset;

    fn check(&self) -> Result<(), ContractError> {
        ensure(
            (1..=20).contains(&self.keys.len()),
            "a key set has 1 to 20 keys",
        )?;
        let ids: BTreeSet<&Ulid> = self.keys.iter().map(|k| &k.key_id).collect();
        ensure(ids.len() == self.keys.len(), "a key id appears once")?;
        ensure(
            self.prev_keyset_hash.is_some() || self.signed_by == SignedBy::Recovery,
            "the first version of a key set is signed by the recovery key",
        )
    }
}

pub type FleetRule = Record<RuleBody>;
pub type FleetLesson = Record<LessonBody>;
pub type FleetStop = Record<StopBody>;
pub type FleetSettings = Record<SettingsBody>;
pub type FleetKeyset = Record<KeysetBody>;
