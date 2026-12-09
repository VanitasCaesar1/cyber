//! What the hub stores and serves (`contracts/org/schemas/record/`). Every
//! record carries the envelope of `docs/designs/org-brain.md`, repeated in
//! each type by [`record!`] because serde ignores `deny_unknown_fields` on a
//! struct with a flattened field.

use serde::{Deserialize, Serialize};

use super::common::{
    nullable, present, ContentType, Count, DraftedBy, FilePath, HippoVersion, MemberId, NotePath,
    Protocol, Repo, Sha256, Slug, Stream, Text, Time, Ulid, Via,
};
use super::{ensure, ContractError, Shape};

/// Declares a record type: the envelope's fields, then the record's own.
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
            /// `HIPPO_V1`
            pub protocol: Protocol,
            /// The object, the same across its versions.
            pub id: Ulid,
            /// The stream it lives in.
            pub brain: Stream,
            /// Its place in the stream.
            pub seq: Count,
            /// This version, from 1.
            pub version: Count,
            /// The version the writer saw; `null` for a new path.
            #[serde(deserialize_with = "nullable")]
            pub base_version: Option<Count>,
            /// The hub's time of the write.
            pub written_at: Time,
            /// The member who wrote it, or whose action made the hub write it.
            pub author: MemberId,
            /// How the write reached the hub.
            pub via: Via,
            /// Who drafted it.
            pub drafted_by: DraftedBy,
            /// The client's id for the request; absent on versions the hub
            /// made itself.
            #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
            pub request_id: Option<Ulid>,
            /// The writer's version, or `hub-` and the hub's.
            pub hippo_version: HippoVersion,
            $(
                $(#[$fmeta])*
                pub $field: $ty,
            )*
        }

        impl $name {
            /// The envelope's own rules: `seq` and `version` start at 1; a
            /// write that came through the hub (`hub`, `hub-page`, `mcp:`)
            /// carries the hub's `hub-` version and no other write does;
            /// a version the hub made itself has no `request_id` and was
            /// drafted by a person.
            fn check_envelope(&self) -> Result<(), ContractError> {
                ensure(self.seq.get() >= 1, "seq starts at 1")?;
                ensure(self.version.get() >= 1, "version starts at 1")?;
                let through_hub = matches!(self.via, Via::Hub | Via::HubPage | Via::Mcp(_));
                ensure(
                    self.hippo_version.as_str().starts_with("hub-") == through_hub,
                    "hippo_version is `hub-` and the hub's version exactly for writes via hub, hub-page or mcp:",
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

/// A purge: who removed a version's bytes, and when.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Purged {
    /// When.
    pub at: Time,
    /// Who.
    pub by: MemberId,
}

/// A plan's status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlanStatus {
    /// `draft`
    Draft,
    /// `active`
    Active,
    /// `done`
    Done,
    /// `dropped`
    Dropped,
}

/// What makes a note a plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    /// The plan owner.
    pub owner: MemberId,
    /// Its status.
    pub status: PlanStatus,
    /// The repositories it affects, at most 50.
    pub repos: Vec<Repo>,
    /// The members it affects, at most 200.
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
    /// A note, or a plan (a note with [`Plan`]).
    pub struct Note {
        /// Its path, ending in `.md`.
        pub path: NotePath,
        /// Whether this version deletes it.
        pub deleted: bool,
        /// The text's SHA-256; absent once purged.
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub sha256: Option<Sha256>,
        /// The text's size in bytes; absent once purged.
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub size: Option<Count>,
        /// Present when the note is a plan.
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub plan: Option<Plan>,
        /// Present when this version's bytes were purged.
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

/// Whether the hub's secret check read a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scan {
    /// `passed`
    Passed,
    /// `unscanned`: binary, or text over 1 MB.
    Unscanned,
}

record! {
    /// A file: any content but a note.
    pub struct File {
        /// Its path, not ending in `.md`.
        pub path: FilePath,
        /// Whether this version deletes it.
        pub deleted: bool,
        /// The bytes' SHA-256; absent once purged.
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub sha256: Option<Sha256>,
        /// The size in bytes; absent once purged.
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub size: Option<Count>,
        /// Its media type.
        pub content_type: ContentType,
        /// Whether the secret check read it.
        pub scan: Scan,
        /// Present when this version's bytes were purged.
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

/// A proposal's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProposalState {
    /// `open`
    Open,
    /// `accepted`
    Accepted,
    /// `declined`
    Declined,
    /// `withdrawn`
    Withdrawn,
}

record! {
    /// A change to a plan from someone other than its owner.
    pub struct Proposal {
        /// The plan's note id.
        pub plan_id: Ulid,
        /// The plan version the proposal was written against.
        pub plan_base_version: Count,
        /// The proposed text's SHA-256.
        pub sha256: Sha256,
        /// The proposed text's size in bytes.
        pub size: Count,
        /// Why, in 1 to 1,000 characters.
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub reason: Option<Text<1, 1000>>,
        /// Its state.
        pub state: ProposalState,
        /// Who accepted or declined it.
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub decided_by: Option<MemberId>,
        /// The plan version accepting it made.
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

/// Where a rule applies.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RuleScope {
    /// `{"team": true}`: every repository of the team.
    Team(TeamScope),
    /// `{"repos": [...]}`: 1 to 50 repositories.
    Repos(ReposScope),
}

/// `{"team": true}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeamScope {
    /// Always `true`.
    pub team: bool,
}

/// `{"repos": [...]}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReposScope {
    /// The repositories.
    pub repos: Vec<Repo>,
}

/// A rule's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleState {
    /// `pending`
    Pending,
    /// `confirmed`
    Confirmed,
    /// `declined`
    Declined,
    /// `removed`
    Removed,
}

/// Where a rule came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleSource {
    /// `lesson`
    Lesson,
    /// `direct`
    Direct,
    /// `imported`
    Imported,
}

/// The lessons reviewer's verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleVerdict {
    /// `confirm`
    Confirm,
    /// `reject`
    Reject,
}

record! {
    /// A team rule, pending or decided.
    pub struct Rule {
        /// 1 to 120 characters.
        pub title: Text<1, 120>,
        /// The rule itself, 1 to 2,000 characters.
        pub rule: Text<1, 2000>,
        /// The note it belongs in.
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub target: Option<NotePath>,
        /// 1 to 20 match terms.
        pub terms: Vec<Text<1, 40>>,
        /// Where it applies.
        pub scope: RuleScope,
        /// Its state.
        pub state: RuleState,
        /// Where it came from.
        pub source: RuleSource,
        /// The lessons reviewer's verdict.
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub verdict: Option<RuleVerdict>,
        /// The leader who decided it.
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

/// Who a Message was sent to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recipient {
    /// `member:<member id>`
    Member(MemberId),
    /// `team:<slug>`
    Team(Slug),
    /// `org`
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

/// A Message's kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageKind {
    /// `info`
    Info,
    /// `needs_answer`
    NeedsAnswer,
}

/// One recipient's state of a Message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MessageState {
    /// `unread`
    Unread,
    /// `read`
    Read,
    /// `accepted`
    Accepted,
    /// `declined`
    Declined,
    /// `expired`
    Expired,
    /// `undeliverable`
    Undeliverable,
}

/// What a Message refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RefKind {
    /// `note`
    Note,
    /// `file`
    File,
    /// `proposal`
    Proposal,
    /// `rule`
    Rule,
}

/// A reference from a Message to an object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MessageRef {
    /// What it is.
    pub kind: RefKind,
    /// Its id.
    pub id: Ulid,
    /// A version of it.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub version: Option<Count>,
}

record! {
    /// One recipient's copy of a Message, in their inbox stream.
    pub struct InboxMessage {
        /// The Message, the same for every recipient.
        pub message_id: Ulid,
        /// The sender.
        pub from: MemberId,
        /// Who it was sent to.
        pub to: Recipient,
        /// `info` or `needs_answer`.
        pub kind: MessageKind,
        /// 1 to 120 characters.
        pub subject: Text<1, 120>,
        /// 1 to 8,000 characters.
        pub text: Text<1, 8000>,
        /// Up to 20 references.
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub refs: Option<Vec<MessageRef>>,
        /// When it was sent.
        pub sent_at: Time,
        /// This recipient's state.
        pub state: MessageState,
        /// When it was read.
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub read_at: Option<Time>,
        /// When it was answered.
        #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
        pub answered_at: Option<Time>,
        /// When an unanswered `needs_answer` Message expires.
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

/// The kind of a record, as `{kind, record}` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// `note`
    Note,
    /// `file`
    File,
    /// `proposal`
    Proposal,
    /// `rule`
    Rule,
    /// `inbox_message`
    InboxMessage,
}

/// Any record.
#[derive(Debug, Clone, PartialEq)]
pub enum AnyRecord {
    /// A note.
    Note(Note),
    /// A file.
    File(File),
    /// A proposal.
    Proposal(Proposal),
    /// A rule.
    Rule(Rule),
    /// A Message copy.
    InboxMessage(InboxMessage),
}

impl AnyRecord {
    /// Its kind.
    pub fn kind(&self) -> Kind {
        match self {
            AnyRecord::Note(_) => Kind::Note,
            AnyRecord::File(_) => Kind::File,
            AnyRecord::Proposal(_) => Kind::Proposal,
            AnyRecord::Rule(_) => Kind::Rule,
            AnyRecord::InboxMessage(_) => Kind::InboxMessage,
        }
    }

    /// Its object id.
    pub fn id(&self) -> &Ulid {
        match self {
            AnyRecord::Note(r) => &r.id,
            AnyRecord::File(r) => &r.id,
            AnyRecord::Proposal(r) => &r.id,
            AnyRecord::Rule(r) => &r.id,
            AnyRecord::InboxMessage(r) => &r.id,
        }
    }

    /// Its stream.
    pub fn brain(&self) -> &Stream {
        match self {
            AnyRecord::Note(r) => &r.brain,
            AnyRecord::File(r) => &r.brain,
            AnyRecord::Proposal(r) => &r.brain,
            AnyRecord::Rule(r) => &r.brain,
            AnyRecord::InboxMessage(r) => &r.brain,
        }
    }

    /// Its `seq`.
    pub fn seq(&self) -> Count {
        match self {
            AnyRecord::Note(r) => r.seq,
            AnyRecord::File(r) => r.seq,
            AnyRecord::Proposal(r) => r.seq,
            AnyRecord::Rule(r) => r.seq,
            AnyRecord::InboxMessage(r) => r.seq,
        }
    }

    /// The record's own checks.
    pub fn check(&self) -> Result<(), ContractError> {
        match self {
            AnyRecord::Note(r) => r.check(),
            AnyRecord::File(r) => r.check(),
            AnyRecord::Proposal(r) => r.check(),
            AnyRecord::Rule(r) => r.check(),
            AnyRecord::InboxMessage(r) => r.check(),
        }
    }

    /// Reads `record` as a `kind`, with the same checks as
    /// [`from_value`](super::from_value): it refuses a record its type would
    /// write back differently, such as one written as an array.
    pub fn from_parts(kind: Kind, record: serde_json::Value) -> Result<Self, ContractError> {
        let parsed = match kind {
            Kind::Note => AnyRecord::Note(serde_json::from_value(record.clone())?),
            Kind::File => AnyRecord::File(serde_json::from_value(record.clone())?),
            Kind::Proposal => AnyRecord::Proposal(serde_json::from_value(record.clone())?),
            Kind::Rule => AnyRecord::Rule(serde_json::from_value(record.clone())?),
            Kind::InboxMessage => AnyRecord::InboxMessage(serde_json::from_value(record.clone())?),
        };
        parsed.check()?;
        ensure(
            parsed.to_value() == record,
            "not written as the contract writes it: a number not in plain digits, or an object written as an array",
        )?;
        Ok(parsed)
    }

    /// The record alone, as JSON.
    pub fn to_value(&self) -> serde_json::Value {
        let value = match self {
            AnyRecord::Note(r) => serde_json::to_value(r),
            AnyRecord::File(r) => serde_json::to_value(r),
            AnyRecord::Proposal(r) => serde_json::to_value(r),
            AnyRecord::Rule(r) => serde_json::to_value(r),
            AnyRecord::InboxMessage(r) => serde_json::to_value(r),
        };
        value.expect("a record is always JSON")
    }
}

/// `{kind, record}`: a record with its kind, as `changes`, `result` and
/// `error` carry it.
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
