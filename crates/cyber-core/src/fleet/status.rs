use std::path::Path;

use serde::Serialize;
use time::OffsetDateTime;

use super::apply::{copy_hash, read_copy, CopySource};
use super::local_apply::{read_rejected, Rejected};
use super::marks::{self, Answer, Marks};
use super::unguarded::{self, Mismatch, UnguardedRow};
use super::{Node, Set};
use crate::guard;
use crate::index::Index;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Pins {
    pub node_id: String,
    pub attended: bool,
    pub org_id: Option<String>,
    pub hub: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CopyStatus {
    pub present: bool,
    pub copy_seq: Option<u64>,
    pub copy_hash: Option<String>,
    pub records: Option<usize>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Primary {
    pub fleet_id: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Doubtful {
    pub session: String,
    pub agent: String,
    pub transcript_calls: u64,
    pub answered_calls: u64,
}

impl From<&Mismatch> for Doubtful {
    fn from(m: &Mismatch) -> Doubtful {
        Doubtful {
            session: m.session.clone(),
            agent: m.agent.clone(),
            transcript_calls: m.transcript,
            answered_calls: m.answered,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnguardedToday {
    pub day: String,
    pub rows: Vec<UnguardedRow>,
    pub does_not_add_up: Vec<Doubtful>,
    pub unread: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Status {
    pub node: Option<Pins>,
    pub node_error: Option<String>,
    pub primary: Option<Primary>,
    pub local: CopyStatus,
    pub hub: CopyStatus,
    pub pending_marks: usize,
    pub rejected: Vec<Rejected>,
    pub rejected_error: Option<String>,
    pub unguarded: Option<UnguardedToday>,
    pub unguarded_error: Option<String>,
}

fn copy(home: &Path, source: CopySource) -> CopyStatus {
    match read_copy(home, source) {
        Ok(None) => CopyStatus::default(),
        Ok(Some(manifest)) => CopyStatus {
            present: true,
            copy_seq: Some(manifest.seq.get()),
            copy_hash: Some(
                copy_hash(&Set::from_manifest(&manifest))
                    .as_str()
                    .to_owned(),
            ),
            records: Some(manifest.entries.len()),
            error: None,
        },
        Err(e) => CopyStatus {
            error: Some(e.to_string()),
            ..CopyStatus::default()
        },
    }
}

pub fn read(home: &Path, index: Option<&Index>) -> Status {
    read_at(home, index, OffsetDateTime::now_utc())
}

pub fn read_at(home: &Path, index: Option<&Index>, now: OffsetDateTime) -> Status {
    let (node, node_error) = match Node::read(home) {
        Ok(node) => (
            node.map(|n| Pins {
                node_id: n.node_id.as_str().to_owned(),
                attended: n.attended,
                org_id: n.org_id.as_ref().map(|o| o.as_str().to_owned()),
                hub: n.hub.as_ref().map(|h| h.as_str().to_owned()),
            }),
            None,
        ),
        Err(e) => (None, Some(e.to_string())),
    };
    let (primary, pending_marks) = if marks::is_primary(home) {
        match Marks::load(home) {
            Ok(Some(held)) => (
                Some(Primary {
                    fleet_id: Some(held.fleet_id.as_str().to_owned()),
                    error: None,
                }),
                held.marks
                    .values()
                    .filter(|m| m.answer == Answer::Undecided)
                    .count(),
            ),
            Ok(None) => (None, 0),
            Err(e) => (
                Some(Primary {
                    fleet_id: None,
                    error: Some(e.to_string()),
                }),
                0,
            ),
        }
    } else {
        (None, 0)
    };
    let day = guard::day_of(now);
    let (unguarded, unguarded_error) = match index {
        None => (None, None),
        Some(index) => match unguarded::count(home, index, &day) {
            Ok(counted) => (
                Some(UnguardedToday {
                    day,
                    rows: counted.rows,
                    does_not_add_up: counted.mismatched.iter().map(Doubtful::from).collect(),
                    unread: counted.unread,
                }),
                None,
            ),
            Err(e) => (None, Some(e.to_string())),
        },
    };
    let (rejected, rejected_error) = match read_rejected(home) {
        Ok(rows) => (rows, None),
        Err(e) => (Vec::new(), Some(e.to_string())),
    };
    Status {
        node,
        node_error,
        primary,
        local: copy(home, CopySource::Local),
        hub: copy(home, CopySource::Hub),
        pending_marks,
        rejected,
        rejected_error,
        unguarded,
        unguarded_error,
    }
}
