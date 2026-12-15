#[cfg(doctest)]
#[doc = include_str!("../tests/compile_fail.md")]
pub struct CompileFail;

pub mod accept;
pub mod adapters;
pub mod app_install;
pub mod ask;
pub mod brief;
pub mod changes;
pub mod chips;
pub mod config;
pub mod context;
pub mod coverage;
pub mod detect;
pub mod doctor;
pub mod dream;
pub mod error;
pub mod eval;
pub mod fleet;
mod full_guard;
pub mod guard;
pub mod home_merge;
pub mod hook_log;
pub mod hooks;
pub mod incidents;
pub mod index;
pub mod ingest;
pub mod lessons;
pub mod loadouts;
pub mod log_notes;
pub mod model;
pub mod names;
pub mod notes;
pub mod onboard;
pub mod org;
pub mod packs;
pub mod perms;
pub mod person_log;
pub mod prompts;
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
pub mod skill_loads;
pub mod skills;
pub mod theme;
pub mod usage;
mod util;
pub use util::default_sigpipe;
pub mod xray;

pub const PROTOCOL: &str = "CYBER_V1";

pub fn hash(bytes: &[u8]) -> String {
    util::hex(&util::sha256(bytes))
}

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
