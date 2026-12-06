//! The bodies `hippo-sync` exchanges with the hub
//! (`contracts/org/schemas/wire/`). `org-hub.md` puts them on endpoints.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::common::{
    nullable, present, ContentType, Count, DraftedBy, HttpsUrl, MemberId, OrgPath, Sha256, Stream,
    Text, Time, Ulid, Version,
};
use super::record::{Kind, Tagged};
use super::{ensure, ContractError, Shape};

/// `hello`: who the hub is and who the caller is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hello {
    /// The API version the hub serves.
    pub api: Count,
    /// The org's id, pinned at join.
    pub org_id: Ulid,
    /// The caller.
    pub member_id: MemberId,
    /// The Lullaby issuer the hub signs people in with, pinned at join.
    pub lullaby_issuer: HttpsUrl,
    /// The hub's version, as records write it after `hub-`.
    pub hub_version: Version,
}

impl Shape for Hello {}

/// `changes_request`: what a mirror asks for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangesRequest {
    /// The stream.
    pub stream: Stream,
    /// The last `seq` the client has.
    pub after: Count,
    /// Only each object's newest version, for a new mirror.
    pub snapshot: bool,
    /// 1 to 1,000; the hub's default is 500.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub limit: Option<u32>,
}

impl Shape for ChangesRequest {
    fn check(&self) -> Result<(), ContractError> {
        ensure(
            self.limit.is_none_or(|l| (1..=1000).contains(&l)),
            "limit is 1 to 1,000",
        )
    }
}

/// `changes`: one page of a stream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Changes {
    /// The stream.
    pub stream: Stream,
    /// The stream's newest `seq`.
    pub head: Count,
    /// Records in `seq` order.
    pub changes: Vec<Tagged>,
    /// Present when there is more: the next request's `after`.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub next_after: Option<Count>,
}

impl Shape for Changes {
    fn check(&self) -> Result<(), ContractError> {
        let mut last = None;
        for change in &self.changes {
            ensure(
                change.0.brain() == &self.stream,
                "every change belongs to the page's stream",
            )?;
            let seq = change.0.seq();
            ensure(
                last.is_none_or(|l| l < seq),
                "changes are in increasing seq order",
            )?;
            ensure(seq <= self.head, "no change is past the head")?;
            last = Some(seq);
        }
        Ok(())
    }
}

/// `notice`: what the hub sends on the socket.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Notice {
    /// A stream has a new `seq`.
    Seq {
        /// The stream.
        stream: Stream,
        /// Its new `seq`.
        seq: Count,
    },
    /// The directory has a new version.
    Directory {
        /// The new version.
        version: Count,
    },
}

impl Shape for Notice {}

/// `put`: starts a note or file write.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Put {
    /// The client's id for the write.
    pub request_id: Ulid,
    /// The brain.
    pub stream: Stream,
    /// The path; one ending in `.md` is a note.
    pub path: OrgPath,
    /// The version the writer saw; `null` for a new path.
    #[serde(deserialize_with = "nullable")]
    pub base_version: Option<Count>,
    /// The content's SHA-256.
    pub sha256: Sha256,
    /// Its size in bytes.
    pub size: Count,
    /// A file's media type; absent for a note.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub content_type: Option<ContentType>,
    /// Who drafted it.
    pub drafted_by: DraftedBy,
}

impl Shape for Put {
    fn check(&self) -> Result<(), ContractError> {
        ensure(self.stream.is_brain(), "a put goes to a brain")?;
        ensure(
            self.path.is_note() == self.content_type.is_none(),
            "a file has a content_type and a note has none",
        )
    }
}

/// Where to upload a put's bytes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Upload {
    /// The signed URL.
    pub url: HttpsUrl,
    /// Always `PUT`.
    pub method: String,
    /// Headers to send, such as the checksum the bucket enforces.
    pub headers: BTreeMap<String, String>,
    /// When the URL stops working.
    pub expires_at: Time,
}

/// `put_ticket`: the hub's answer to a `put`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PutTicket {
    /// The put's id.
    pub request_id: Ulid,
    /// `null` when the bucket already holds this content in this brain.
    #[serde(deserialize_with = "nullable")]
    pub upload: Option<Upload>,
}

impl Shape for PutTicket {
    fn check(&self) -> Result<(), ContractError> {
        ensure(
            self.upload.as_ref().is_none_or(|u| u.method == "PUT"),
            "an upload's method is PUT",
        )
    }
}

/// `commit`: finishes a put, after any upload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Commit {
    /// The put's id.
    pub request_id: Ulid,
}

impl Shape for Commit {}

/// `delete`: deletes a note or file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Delete {
    /// The client's id for the write.
    pub request_id: Ulid,
    /// The brain.
    pub stream: Stream,
    /// The path.
    pub path: OrgPath,
    /// The version the writer saw.
    pub base_version: Count,
    /// Who drafted it.
    pub drafted_by: DraftedBy,
}

impl Shape for Delete {
    fn check(&self) -> Result<(), ContractError> {
        ensure(self.stream.is_brain(), "a delete goes to a brain")
    }
}

/// `link_request`: asks for a download link.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkRequest {
    /// The brain.
    pub stream: Stream,
    /// The path.
    pub path: OrgPath,
    /// A version; the newest when absent.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub version: Option<Count>,
}

impl Shape for LinkRequest {}

/// `link`: a download link.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    /// The signed URL.
    pub url: HttpsUrl,
    /// When it stops working.
    pub expires_at: Time,
}

impl Shape for Link {}

/// `result`: the version a write made, as `{kind, record}`.
pub type WriteResult = Tagged;

/// An error's code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// `unauthorized`
    Unauthorized,
    /// `forbidden`
    Forbidden,
    /// `not_found`
    NotFound,
    /// `conflict`: `base_version` is not the current version.
    Conflict,
    /// `exists`: a new path that already exists.
    Exists,
    /// `too_large`
    TooLarge,
    /// `refused_secret`
    RefusedSecret,
    /// `api_mismatch`
    ApiMismatch,
    /// `read_only`
    ReadOnly,
    /// `invalid`
    Invalid,
}

/// `error`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApiError {
    /// What went wrong.
    pub code: ErrorCode,
    /// For people, 1 to 500 characters.
    pub message: Text<1, 500>,
    /// With `conflict`: the current record.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub current: Option<Tagged>,
    /// With `api_mismatch`: the API the hub serves.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub api: Option<Count>,
    /// With `refused_secret`: the redaction kinds found.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub kinds: Option<Vec<Text<1, 20>>>,
}

impl Shape for ApiError {
    fn check(&self) -> Result<(), ContractError> {
        let code = self.code;
        ensure(
            self.current.is_some() == (code == ErrorCode::Conflict),
            "current comes with conflict, and only with it",
        )?;
        ensure(
            self.api.is_some() == (code == ErrorCode::ApiMismatch),
            "api comes with api_mismatch, and only with it",
        )?;
        ensure(
            self.kinds.is_some() == (code == ErrorCode::RefusedSecret),
            "kinds come with refused_secret, and only with it",
        )?;
        if let Some(current) = &self.current {
            ensure(
                matches!(current.0.kind(), Kind::Note | Kind::File),
                "a conflict's current record is a note or a file",
            )?;
        }
        Ok(())
    }
}

/// What a wide action is waiting for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PendingConfirmation {
    /// The pending action.
    pub id: Ulid,
    /// The hub page to confirm it on.
    pub page: Text<1, 40>,
    /// When it lapses.
    pub expires_at: Time,
}

/// `pending`: the write waits for a confirmation on a hub page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pending {
    /// What it waits for.
    pub pending_confirmation: PendingConfirmation,
}

impl Shape for Pending {}
