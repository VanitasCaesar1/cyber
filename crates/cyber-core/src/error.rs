use std::path::{Path, PathBuf};

#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("context over budget: {required_bytes} > {budget}")]
    OverBudget {
        required_bytes: usize,
        budget: usize,
    },

    #[error("proposal file does not match the receipt's proposal_hash")]
    ProposalHashMismatch,

    #[error("receipt verdict is not confirm")]
    VerdictNotConfirm,

    #[error("note changed since the proposal: expected {expected}, found {actual}")]
    NoteChanged { expected: String, actual: String },

    #[error("not a note inside notes_dir: {}", .0.display())]
    PathOutsideNotes(PathBuf),

    #[error("old text occurs {0} times; replace needs exactly one")]
    OldNotUnique(usize),

    #[error("replace too large: old + new is {change} bytes, over half of the note's {note}")]
    ReplaceOverCap { change: usize, note: usize },

    #[error("no notes folder yet; run cyber init --workspace <dir> --notes-dir <dir> --entry-note <note>")]
    NoWorkspace,

    #[error("cyber is not set up yet (no {}): run cyber to find your agents' history and index it", .0.display())]
    NotSetUp(PathBuf),

    #[error("{0}")]
    Refused(String),

    #[error("runners: {0}")]
    Runners(String),

    #[error("{0}")]
    ModelLimit(String),

    #[error("{0}")]
    FullIngestRefused(String),

    #[error("no index; run cyber ingest")]
    MissingIndex,

    #[error(
        "expected protocol {}, found {}",
        crate::PROTOCOL,
        .found.as_deref().unwrap_or("none")
    )]
    Protocol { found: Option<String> },

    #[error("invalid session id {0:?}")]
    InvalidSessionId(String),

    #[error("no declared session {0}")]
    NoDeclaredSession(String),

    #[error("invalid proposal: {0}")]
    InvalidProposal(String),

    #[error("{0}")]
    Record(String),

    #[error("{0}")]
    Setting(String),

    #[error("model error: {0}")]
    Model(String),

    #[error("eval set: {0}")]
    EvalSet(String),

    #[error("{0}")]
    Pack(String),

    #[error(transparent)]
    Io(#[from] std::io::Error),

    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),

    #[error(transparent)]
    Json(#[from] serde_json::Error),

    #[error(transparent)]
    Toml(#[from] toml::de::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub(crate) fn io_at(path: &Path, err: std::io::Error) -> Error {
        Error::Io(std::io::Error::new(
            err.kind(),
            format!("{}: {err}", path.display()),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_the_design_fixes() {
        let over = Error::OverBudget {
            required_bytes: 30000,
            budget: 25600,
        };
        assert_eq!(over.to_string(), "context over budget: 30000 > 25600");
        assert_eq!(
            Error::MissingIndex.to_string(),
            "no index; run cyber ingest"
        );
        assert_eq!(
            Error::NoDeclaredSession("ab12".into()).to_string(),
            "no declared session ab12"
        );
        assert_eq!(
            Error::EvalSet("recall question 3: no expected turn".into()).to_string(),
            "eval set: recall question 3: no expected turn"
        );
        let old = Error::Protocol {
            found: Some("CYBER_V0".into()),
        };
        assert_eq!(
            old.to_string(),
            "expected protocol CYBER_V1, found CYBER_V0"
        );
        let missing = Error::Protocol { found: None };
        assert_eq!(
            missing.to_string(),
            "expected protocol CYBER_V1, found none"
        );
    }
}
