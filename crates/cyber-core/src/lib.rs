//! cyber-core: the memory engine behind the `cyber` CLI.
//!
//! Module tree:
//!
//! - [`error`]: the crate's [`Error`](error::Error) and
//!   [`Result`](error::Result).
//! - [`adapters`]: Claude Code and Codex transcripts into sessions and
//!   turns.
//! - [`chips`]: the person's instructions for a kind of work, one file
//!   each in `$CYBER_HOME/chips/`, and the chip each session had.
//! - [`config`]: `$CYBER_HOME/config.toml`, the workspace's
//!   `.cyber/cyber.toml`, and `init`.
//! - [`records`]: `CYBER_V1` records with protocol-checked `save` and
//!   `load`, and the [`Confirmed`](records::Confirmed) gate of Invariant 1.
//! - [`notes`]: Markdown notes, links, the linter, snapshots, and
//!   [`apply`](notes::apply), the only dreaming write path.
//! - [`redact`]: [`redact`](redact::redact), the only way text enters the
//!   index.
//! - [`index`]: the transcript index, SQLite full-text search over
//!   redacted turns, rebuildable from the transcripts.
//! - [`ingest`]: walks the transcript roots under a lock, redacts, indexes
//!   and derives session records.
//! - [`rollup`]: a rebuildable cache of what each session did and how it
//!   ended, by 15-minute bucket, for fast per-day summaries.
//! - [`sessions`]: session records, declared and derived, and the session
//!   log.
//! - [`scorecard`]: the holdout's arm: a hash of a session's id, and the note
//!   a held-out session gets.
//! - [`scope`]: where a session worked: its repository, the workspace or
//!   neither, from its folder alone, the one rule the hook and ingest share.
//! - [`session_meta`]: a session's origin (working directory, parent,
//!   who started it), its title and what kind each turn is.
//! - [`context`]: the budgeted context block for session start.
//! - [`detect`]: what agent history this machine holds, before any index.
//! - [`doctor`]: the health checks of `cyber doctor`.
//! - [`packs`]: passes, prompts and personas as data, the `core` pack, pack
//!   formats, validation, sources, origins, the pack review, install, fixture
//!   tests and registry types.
//! - [`theme`]: the desktop theme format, its lenient reading of a user's
//!   file and the strict check of a theme pack's `theme.json`.
//! - [`hooks`]: the three Claude Code hooks in a workspace's
//!   `.claude/settings.json`, merged with what is there.
//! - [`model`]: isolated model invocation through `model_command`.
//! - [`perms`]: `$CYBER_HOME` private: 0700 directories, 0600 files.
//! - [`person_log`]: the log of what the person changed through cyber
//!   (`logs/person-<yyyy-mm>.jsonl`).
//! - [`dream`]: the nightly run, from the window to the report, and
//!   [`revert`](dream::revert).
//! - [`eval`]: `cyber eval`, the three suites over a synthetic set.
//! - [`skills`]: the agents' installed skills, and the person-only switch
//!   that turns a Claude Code personal skill on or off
//!   (`skillOverrides` in a profile's `settings.json`).
//! - [`org`]: the org brain's shared contracts with the hub, as typed
//!   shapes (`contracts/org/`).

pub mod accept;
pub mod adapters;
pub mod ask;
pub mod brief;
pub mod chips;
pub mod config;
pub mod context;
pub mod coverage;
pub mod detect;
pub mod doctor;
pub mod dream;
pub mod error;
pub mod eval;
mod full_guard;
pub mod guard;
pub mod hook_log;
pub mod hooks;
pub mod incidents;
pub mod index;
pub mod ingest;
pub mod lessons;
pub mod log_notes;
pub mod model;
pub mod names;
pub mod notes;
pub mod org;
pub mod packs;
pub mod perms;
pub mod person_log;
pub mod records;
pub mod redact;
#[cfg(test)]
mod redact_reference;
pub mod resume;
pub mod rollup;
pub mod runners;
pub mod scope;
pub mod scorecard;
pub mod session_meta;
pub mod sessions;
pub mod settings;
pub mod skills;
pub mod theme;
pub mod usage;
mod util;
pub use util::default_sigpipe;
pub mod xray;

/// Protocol version written into every record this crate produces.
pub const PROTOCOL: &str = "CYBER_V1";

/// The lowercase hex SHA-256 of `bytes`, the form hashes take in records.
pub fn hash(bytes: &[u8]) -> String {
    util::hex(&util::sha256(bytes))
}

/// Default hard budget for injected context, in bytes.
pub const DEFAULT_CONTEXT_BUDGET: usize = 25 * 1024;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_is_versioned() {
        assert!(PROTOCOL.ends_with("V1"));
    }

    #[test]
    fn hash_is_lowercase_hex_sha256() {
        assert_eq!(
            hash(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(hash(b"").len(), 64);
    }
}
