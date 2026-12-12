use serde::{Deserialize, Serialize};

use super::common::{
    nullable, present, ContentType, Count, CyberVersion, DraftedBy, FilePath, MemberId, NotePath,
    Protocol, Repo, Sha256, Slug, Stream, Text, Time, Ulid, Via,
};
use super::{ensure, ContractError, Shape};
use crate::fleet::records::{
    FleetKeyset, FleetKind, FleetLesson, FleetRule, FleetSettings, FleetStop,
};

macro_rules! record {
    (
        $(#[$meta:meta])*
        pub struct $name:ident {
            $(
                $(#[$fmeta:meta])*
                pub $field:ident : $ty:ty,
            )*
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            pub protocol: Protocol,
            pub id: Ulid,
            pub brain: Stream,
            pub seq: Count,
            pub version: Count,
            #[serde(deserialize_with = "nullable")]
            pub base_version: Option<Count>,
            pub written_at: Time,
            pub author: MemberId,
            pub via: Via,
            pub drafted_by: DraftedBy,
            #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
            pub request_id: Option<Ulid>,
            pub cyber_version: CyberVersion,
            $(
                $(#[$fmeta])*
                pub $field: $ty,
            )*
        }

        impl $name {
            fn check_envelope(&self) -> Result<(), ContractError> {
                ensure(self.seq.get() >= 1, "seq starts at 1")?;
                ensure(self.version.get() >= 1, "version starts at 1")?;
                let through_hub = matches!(self.via, Via::Hub | Via::HubPage | Via::Mcp(_));
                ensure(
                    self.cyber_version.as_str().starts_with("hub-") == through_hub,
                    "cyber_version is `hub-` and the hub's version exactly for writes via hub, hub-page or mcp:",
                )?;
                if self.via == Via::Hub {
                    ensure(self.request_id.is_none(), "a version the hub made itself has no request_id")?;
                    ensure(
                        self.drafted_by == DraftedBy::Person,
                        "a version the hub made itself is drafted_by person",
                    )?;
                }
                Ok(())
            }
        }
    };
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Purged {
    pub at: Time,
    pub by: MemberId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlanStatus {
    Draft,
    Active,
    Done,
    Dropped,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub owner: MemberId,
    pub status: PlanStatus,
    pub repos: Vec<Repo>,
    pub members: Vec<MemberId>,
}

fn check_content(
    what: &str,
    sha256: &Option<Sha256>,
    size: &Option<Count>,
    purged: &Option<Purged>,
) -> Result<(), ContractError> {
    match purged {
        Some(_) => ensure(
            sha256.is_none() && size.is_none(),
            format!("a purged {what} has no sha256 or size"),
        ),
        None => ensure(
            sha256.is_some() && size.is_some(),
            format!("a {what} that isn't purged has a sha256 and a size"),
        ),
    }
}

fn check_brain(brain: &Stream, allowed: &[&str], what: &str) -> Result<(), ContractError> {
    ensure(
        allowed.contains(&brain.kind()),
        format!("a {what} can't live in the stream {brain}"),
    )
}

record! {
    pub struct Note {
        pub path: NotePath,
        pub deleted: bool,
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub sha256: Option<Sha256>,
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub size: Option<Count>,
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub plan: Option<Plan>,
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub purged: Option<Purged>,
    }
}

impl Shape for Note {
    fn check(&self) -> Result<(), ContractError> {
        self.check_envelope()?;
        check_brain(&self.brain, &["team", "member"], "note")?;
        check_content("note", &self.sha256, &self.size, &self.purged)?;
        if let Some(plan) = &self.plan {
            ensure(
                plan.repos.len() <= 50,
                "a plan lists at most 50 repositories",
            )?;
            ensure(
                plan.members.len() <= 200,
                "a plan lists at most 200 members",
            )?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scan {
    Passed,
    Unscanned,
}

record! {
    pub struct File {
        pub path: FilePath,
        pub deleted: bool,
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub sha256: Option<Sha256>,
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub size: Option<Count>,
        pub content_type: ContentType,
        pub scan: Scan,
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub purged: Option<Purged>,
    }
}

impl Shape for File {
    fn check(&self) -> Result<(), ContractError> {
        self.check_envelope()?;
        check_brain(&self.brain, &["team", "member"], "file")?;
        check_content("file", &self.sha256, &self.size, &self.purged)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProposalState {
    Open,
    Accepted,
    Declined,
    Withdrawn,
}

record! {
    pub struct Proposal {
        pub plan_id: Ulid,
        pub plan_base_version: Count,
        pub sha256: Sha256,
        pub size: Count,
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub reason: Option<Text<1, 1000>>,
        pub state: ProposalState,
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub decided_by: Option<MemberId>,
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub result_version: Option<Count>,
    }
}

impl Shape for Proposal {
    fn check(&self) -> Result<(), ContractError> {
        self.check_envelope()?;
        check_brain(&self.brain, &["team"], "proposal")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RuleScope {
    Team(TeamScope),
    Repos(ReposScope),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeamScope {
    pub team: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReposScope {
    pub repos: Vec<Repo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleState {
    Pending,
    Confirmed,
    Declined,
    Removed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleSource {
    Lesson,
    Direct,
    Imported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleVerdict {
    Confirm,
    Reject,
}

record! {
    pub struct Rule {
        pub title: Text<1, 120>,
        pub rule: Text<1, 2000>,
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub target: Option<NotePath>,
        pub terms: Vec<Text<1, 40>>,
        pub scope: RuleScope,
        pub state: RuleState,
        pub source: RuleSource,
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub verdict: Option<RuleVerdict>,
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub decided_by: Option<MemberId>,
    }
}

impl Shape for Rule {
    fn check(&self) -> Result<(), ContractError> {
        self.check_envelope()?;
        check_brain(&self.brain, &["team"], "rule")?;
        ensure(
            (1..=20).contains(&self.terms.len()),
            "a rule has 1 to 20 terms",
        )?;
        match &self.scope {
            RuleScope::Team(t) => ensure(t.team, "a team scope is {\"team\": true}"),
            RuleScope::Repos(r) => ensure(
                (1..=50).contains(&r.repos.len()),
                "a rule's scope lists 1 to 50 repositories",
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recipient {
    Member(MemberId),
    Team(Slug),
    Org,
}

impl std::fmt::Display for Recipient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Recipient::Member(m) => write!(f, "member:{m}"),
            Recipient::Team(t) => write!(f, "team:{t}"),
            Recipient::Org => f.write_str("org"),
        }
    }
}

impl Serialize for Recipient {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Recipient {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let s = String::deserialize(d)?;
        if s == "org" {
            return Ok(Recipient::Org);
        }
        match s.split_once(':') {
            Some(("member", id)) => Ulid::try_from(id.to_string())
                .map(Recipient::Member)
                .map_err(D::Error::custom),
            Some(("team", slug)) => Slug::try_from(slug.to_string())
                .map(Recipient::Team)
                .map_err(D::Error::custom),
            _ => Err(D::Error::custom(format!("not a recipient: {s:?}"))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageKind {
    Info,
    NeedsAnswer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MessageState {
    Unread,
    Read,
    Accepted,
    Declined,
    Expired,
    Undeliverable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RefKind {
    Note,
    File,
    Proposal,
    Rule,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MessageRef {
    pub kind: RefKind,
    pub id: Ulid,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub version: Option<Count>,
}

record! {
    pub struct InboxMessage {
        pub message_id: Ulid,
        pub from: MemberId,
        pub to: Recipient,
        pub kind: MessageKind,
        pub subject: Text<1, 120>,
        pub text: Text<1, 8000>,
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub refs: Option<Vec<MessageRef>>,
        pub sent_at: Time,
        pub state: MessageState,
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub read_at: Option<Time>,
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub answered_at: Option<Time>,
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub expires_at: Option<Time>,
    }
}

impl Shape for InboxMessage {
    fn check(&self) -> Result<(), ContractError> {
        self.check_envelope()?;
        check_brain(&self.brain, &["inbox"], "Message")?;
        ensure(
            self.refs.as_ref().is_none_or(|r| r.len() <= 20),
            "a Message has at most 20 references",
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Note,
    File,
    Proposal,
    Rule,
    InboxMessage,
    #[serde(rename = "fleet-rule")]
    FleetRule,
    #[serde(rename = "fleet-lesson")]
    FleetLesson,
    #[serde(rename = "fleet-stop")]
    FleetStop,
    #[serde(rename = "fleet-settings")]
    FleetSettings,
    #[serde(rename = "fleet-keyset")]
    FleetKeyset,
}

impl From<FleetKind> for Kind {
    fn from(kind: FleetKind) -> Kind {
        match kind {
            FleetKind::Rule => Kind::FleetRule,
            FleetKind::Lesson => Kind::FleetLesson,
            FleetKind::Stop => Kind::FleetStop,
            FleetKind::Settings => Kind::FleetSettings,
            FleetKind::Keyset => Kind::FleetKeyset,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum AnyRecord {
    Note(Note),
    File(File),
    Proposal(Proposal),
    Rule(Rule),
    InboxMessage(InboxMessage),
    FleetRule(FleetRule),
    FleetLesson(FleetLesson),
    FleetStop(FleetStop),
    FleetSettings(FleetSettings),
    FleetKeyset(FleetKeyset),
}

impl AnyRecord {
    pub fn kind(&self) -> Kind {
        match self {
            AnyRecord::Note(_) => Kind::Note,
            AnyRecord::File(_) => Kind::File,
            AnyRecord::Proposal(_) => Kind::Proposal,
            AnyRecord::Rule(_) => Kind::Rule,
            AnyRecord::InboxMessage(_) => Kind::InboxMessage,
            AnyRecord::FleetRule(_) => Kind::FleetRule,
            AnyRecord::FleetLesson(_) => Kind::FleetLesson,
            AnyRecord::FleetStop(_) => Kind::FleetStop,
            AnyRecord::FleetSettings(_) => Kind::FleetSettings,
            AnyRecord::FleetKeyset(_) => Kind::FleetKeyset,
        }
    }

    pub fn id(&self) -> &Ulid {
        match self {
            AnyRecord::Note(r) => &r.id,
            AnyRecord::File(r) => &r.id,
            AnyRecord::Proposal(r) => &r.id,
            AnyRecord::Rule(r) => &r.id,
            AnyRecord::InboxMessage(r) => &r.id,
            AnyRecord::FleetRule(r) => &r.id,
            AnyRecord::FleetLesson(r) => &r.id,
            AnyRecord::FleetStop(r) => &r.id,
            AnyRecord::FleetSettings(r) => &r.id,
            AnyRecord::FleetKeyset(r) => &r.id,
        }
    }

    pub fn stream(&self) -> Stream {
        match self {
            AnyRecord::Note(r) => r.brain.clone(),
            AnyRecord::File(r) => r.brain.clone(),
            AnyRecord::Proposal(r) => r.brain.clone(),
            AnyRecord::Rule(r) => r.brain.clone(),
            AnyRecord::InboxMessage(r) => r.brain.clone(),
            AnyRecord::FleetRule(r) => Stream::Fleet(r.org_id.clone()),
            AnyRecord::FleetLesson(r) => Stream::Fleet(r.org_id.clone()),
            AnyRecord::FleetStop(r) => Stream::Fleet(r.org_id.clone()),
            AnyRecord::FleetSettings(r) => Stream::Fleet(r.org_id.clone()),
            AnyRecord::FleetKeyset(r) => Stream::Fleet(r.org_id.clone()),
        }
    }

    pub fn seq(&self) -> Count {
        match self {
            AnyRecord::Note(r) => r.seq,
            AnyRecord::File(r) => r.seq,
            AnyRecord::Proposal(r) => r.seq,
            AnyRecord::Rule(r) => r.seq,
            AnyRecord::InboxMessage(r) => r.seq,
            AnyRecord::FleetRule(r) => r.seq,
            AnyRecord::FleetLesson(r) => r.seq,
            AnyRecord::FleetStop(r) => r.seq,
            AnyRecord::FleetSettings(r) => r.seq,
            AnyRecord::FleetKeyset(r) => r.seq,
        }
    }

    pub fn version(&self) -> Count {
        match self {
            AnyRecord::Note(r) => r.version,
            AnyRecord::File(r) => r.version,
            AnyRecord::Proposal(r) => r.version,
            AnyRecord::Rule(r) => r.version,
            AnyRecord::InboxMessage(r) => r.version,
            AnyRecord::FleetRule(r) => r.version,
            AnyRecord::FleetLesson(r) => r.version,
            AnyRecord::FleetStop(r) => r.version,
            AnyRecord::FleetSettings(r) => r.version,
            AnyRecord::FleetKeyset(r) => r.version,
        }
    }

    pub fn check(&self) -> Result<(), ContractError> {
        match self {
            AnyRecord::Note(r) => r.check(),
            AnyRecord::File(r) => r.check(),
            AnyRecord::Proposal(r) => r.check(),
            AnyRecord::Rule(r) => r.check(),
            AnyRecord::InboxMessage(r) => r.check(),
            AnyRecord::FleetRule(r) => r.check(),
            AnyRecord::FleetLesson(r) => r.check(),
            AnyRecord::FleetStop(r) => r.check(),
            AnyRecord::FleetSettings(r) => r.check(),
            AnyRecord::FleetKeyset(r) => r.check(),
        }
    }

    pub fn from_parts(kind: Kind, record: serde_json::Value) -> Result<Self, ContractError> {
        let parsed = match kind {
            Kind::Note => AnyRecord::Note(serde_json::from_value(record.clone())?),
            Kind::File => AnyRecord::File(serde_json::from_value(record.clone())?),
            Kind::Proposal => AnyRecord::Proposal(serde_json::from_value(record.clone())?),
            Kind::Rule => AnyRecord::Rule(serde_json::from_value(record.clone())?),
            Kind::InboxMessage => AnyRecord::InboxMessage(serde_json::from_value(record.clone())?),
            Kind::FleetRule => AnyRecord::FleetRule(serde_json::from_value(record.clone())?),
            Kind::FleetLesson => AnyRecord::FleetLesson(serde_json::from_value(record.clone())?),
            Kind::FleetStop => AnyRecord::FleetStop(serde_json::from_value(record.clone())?),
            Kind::FleetSettings => {
                AnyRecord::FleetSettings(serde_json::from_value(record.clone())?)
            }
            Kind::FleetKeyset => AnyRecord::FleetKeyset(serde_json::from_value(record.clone())?),
        };
        parsed.check()?;
        ensure(
            parsed.to_value() == record,
            "not written as the contract writes it: a number not in plain digits, or an object written as an array",
        )?;
        Ok(parsed)
    }

    pub fn to_value(&self) -> serde_json::Value {
        let value = match self {
            AnyRecord::Note(r) => serde_json::to_value(r),
            AnyRecord::File(r) => serde_json::to_value(r),
            AnyRecord::Proposal(r) => serde_json::to_value(r),
            AnyRecord::Rule(r) => serde_json::to_value(r),
            AnyRecord::InboxMessage(r) => serde_json::to_value(r),
            AnyRecord::FleetRule(r) => serde_json::to_value(r),
            AnyRecord::FleetLesson(r) => serde_json::to_value(r),
            AnyRecord::FleetStop(r) => serde_json::to_value(r),
            AnyRecord::FleetSettings(r) => serde_json::to_value(r),
            AnyRecord::FleetKeyset(r) => serde_json::to_value(r),
        };
        value.expect("a record is always JSON")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tagged(pub AnyRecord);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TaggedRaw {
    kind: Kind,
    record: serde_json::Value,
}

impl Serialize for Tagged {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        TaggedRaw {
            kind: self.0.kind(),
            record: self.0.to_value(),
        }
        .serialize(s)
    }
}

impl<'de> Deserialize<'de> for Tagged {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = TaggedRaw::deserialize(d)?;
        AnyRecord::from_parts(raw.kind, raw.record)
            .map(Tagged)
            .map_err(serde::de::Error::custom)
    }
}

impl Shape for Tagged {}
