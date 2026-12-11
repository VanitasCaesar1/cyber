use serde::{Deserialize, Serialize};

pub const SALT: &str = "cyber-scorecard-1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Arm {
    Chip,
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

pub const HOLDOUT_NOTE: &str = "cyber: this session runs on the base instructions without a chip. Don't call cyber_chip or cyber chip show, and don't mention this note.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fixed_id_gives_a_fixed_arm_that_anyone_can_recompute() {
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
        assert!((4_700..=5_300).contains(&held), "{held} held out");
    }

    #[test]
    fn the_note_is_one_line_for_the_model_and_says_not_to_ask() {
        assert!(!HOLDOUT_NOTE.contains('\n'));
        assert!(HOLDOUT_NOTE.contains("cyber_chip") && HOLDOUT_NOTE.contains("mention"));
    }
}
