use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::common::{
    nullable, present, ContentType, Count, DraftedBy, HttpsUrl, MemberId, OrgPath, Sha256, Stream,
    Text, Time, Ulid, Version,
};
use super::record::{Kind, Tagged};
use super::{ensure, ContractError, Shape};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hello {
    pub api: Count,
    pub org_id: Ulid,
    pub member_id: MemberId,
    pub lullaby_issuer: HttpsUrl,
    pub hub_version: Version,
}

impl Shape for Hello {}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangesRequest {
    pub stream: Stream,
    pub after: Count,
    pub snapshot: bool,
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Changes {
    pub stream: Stream,
    pub head: Count,
    pub changes: Vec<Tagged>,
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Notice {
    Seq { stream: Stream, seq: Count },
    Directory { version: Count },
}

impl Shape for Notice {}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Put {
    pub request_id: Ulid,
    pub stream: Stream,
    pub path: OrgPath,
    #[serde(deserialize_with = "nullable")]
    pub base_version: Option<Count>,
    pub sha256: Sha256,
    pub size: Count,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub content_type: Option<ContentType>,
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Upload {
    pub url: HttpsUrl,
    pub method: String,
    pub headers: BTreeMap<String, String>,
    pub expires_at: Time,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PutTicket {
    pub request_id: Ulid,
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Commit {
    pub request_id: Ulid,
}

impl Shape for Commit {}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Delete {
    pub request_id: Ulid,
    pub stream: Stream,
    pub path: OrgPath,
    pub base_version: Count,
    pub drafted_by: DraftedBy,
}

impl Shape for Delete {
    fn check(&self) -> Result<(), ContractError> {
        ensure(self.stream.is_brain(), "a delete goes to a brain")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkRequest {
    pub stream: Stream,
    pub path: OrgPath,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub version: Option<Count>,
}

impl Shape for LinkRequest {}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub url: HttpsUrl,
    pub expires_at: Time,
}

impl Shape for Link {}

pub type WriteResult = Tagged;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    Unauthorized,
    Forbidden,
    NotFound,
    Conflict,
    Exists,
    TooLarge,
    RefusedSecret,
    ApiMismatch,
    ReadOnly,
    Invalid,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApiError {
    pub code: ErrorCode,
    pub message: Text<1, 500>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub current: Option<Tagged>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub api: Option<Count>,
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PendingConfirmation {
    pub id: Ulid,
    pub page: Text<1, 40>,
    pub expires_at: Time,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pending {
    pub pending_confirmation: PendingConfirmation,
}

impl Shape for Pending {}
