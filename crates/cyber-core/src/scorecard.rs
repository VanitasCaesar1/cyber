//! The Scorecard's holdout (`docs/designs/scorecard.md`): which arm a
//! default pick is drawn into.
//!
//! The arm is a hash of the session's id, so two copies of the hook on one
//! prompt agree on it and anyone can recompute every arm from the hook
//! log. The salt is published: nobody knows a session's id before the
//! session exists, so a secret key would protect nothing.

use serde::{Deserialize, Serialize};

/// The published salt, in the design and in `docs/eval/scorecard-method.md`.
pub const SALT: &str = "cyber-scorecard-1";

/// The arm a default pick is drawn into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Arm {
    /// The default chip is delivered.
    Chip,
    /// The base and a one-line note, in the chip's place.
    Holdout,
}

impl Arm {
    pub fn as_str(self) -> &'static str {
        match self {
            Arm::Chip => "chip",
            Arm::Holdout => "holdout",
        }
    }
}

/// The arm of `session`: `holdout` when the first 8 bytes of
/// `SHA-256(SALT ‖ session id)`, read as a big-endian number, are even;
/// `chip` otherwise. `session` is the id the hook log records.
pub fn arm(session: &str) -> Arm {
    let mut input = Vec::with_capacity(SALT.len() + session.len());
    input.extend_from_slice(SALT.as_bytes());
    input.extend_from_slice(session.as_bytes());
    let digest = crate::util::sha256(&input);
    let head = u64::from_be_bytes(digest[..8].try_into().expect("8 of 32 bytes"));
    if head % 2 == 0 {
        Arm::Holdout
    } else {
        Arm::Chip
    }
}

/// The note a held-out session gets in place of its chip: for the model
/// only. It asks the agent not to mention it, so the person isn't prompted
/// to restart the session for a chip, which would trade a held-out session
/// for a new one with a fresh arm.
pub const HOLDOUT_NOTE: &str = "cyber: this session runs on the base instructions without a chip. Don't call cyber_chip or cyber chip show, and don't mention this note.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fixed_id_gives_a_fixed_arm_that_anyone_can_recompute() {
        // SHA-256("cyber-scorecard-1" ‖ id), computed outside this code:
        //   printf 'cyber-scorecard-1%s' <id> | shasum -a 256
        // The first 8 bytes' parity is the arm.
        for (id, want) in [
            ("00000000-0000-0000-0000-000000000000", Arm::Holdout),
            ("11111111-1111-1111-1111-111111111111", Arm::Holdout),
            ("s1", Arm::Holdout),
            ("s2", Arm::Holdout),
            ("s3", Arm::Holdout),
            ("s4", Arm::Chip),
            ("s6", Arm::Chip),
            ("s8", Arm::Chip),
        ] {
            assert_eq!(arm(id), want, "{id}");
            assert_eq!(arm(id), arm(id));
        }
    }

    #[test]
    fn about_half_of_ten_thousand_ids_are_held_out() {
        let held = (0..10_000)
            .filter(|n| arm(&format!("sess-{n}")) == Arm::Holdout)
            .count();
        // 5 000 expected, a standard deviation of 50: 4 700 is six of them.
        assert!((4_700..=5_300).contains(&held), "{held} held out");
    }

    #[test]
    fn the_note_is_one_line_for_the_model_and_says_not_to_ask() {
        assert!(!HOLDOUT_NOTE.contains('\n'));
        assert!(HOLDOUT_NOTE.contains("cyber_chip") && HOLDOUT_NOTE.contains("mention"));
    }
}
