use std::path::Path;

use cyber_core::accept::{Action, PersonConfirmed};
use cyber_core::fleet::marks::{self, FleetAnswer, MarkOutcome};
use time::OffsetDateTime;

use crate::loadout_edit::Person;

pub fn confirm_mark(
    home: &Path,
    lesson: impl std::fmt::Display,
    answer: FleetAnswer,
    person: &Person,
) -> Result<MarkOutcome, String> {
    let action = Action::FleetMark {
        content_key: marks::lesson_key(lesson),
        answer,
    };
    let proof = PersonConfirmed::sheet(action, person.agent, person.headless)?;
    marks::mark(home, &proof, OffsetDateTime::now_utc()).map_err(|e| e.to_string())
}
