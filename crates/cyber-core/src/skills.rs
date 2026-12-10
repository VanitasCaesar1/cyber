//! Skills: what each agent has installed, and the person-only switch that
//! turns a Claude Code personal skill on or off
//! (`docs/designs/skill-toggles.md`).
//!
//! - [`installed`] is the read path: each Claude Code profile's personal and
//!   plugin skills, with the state of each one's switch, and Codex's user
//!   skills. It reads names and descriptions, writes nothing and runs
//!   nothing.
//! - [`check`] finds `claude` and reads its version, which decides whether a
//!   switch is offered at all (2.1.129 or later).
//! - [`set`] and [`undo`] are the only code that writes
//!   `skillOverrides.<name>` in a profile's `settings.json`. Each takes an
//!   `accept::PersonConfirmed`, keeps the previous value for one undo, and
//!   refuses when the file changed since it was read. They take the
//!   profile's lock, which cyber's other writers of that file take too
//!   (`hooks::install_file`, `hooks::uninstall_file` and
//!   `SettingsPlan::apply`).
//!
//! cyber writes `"off"`, or removes the key (absent is documented as
//! `"on"`), and puts back what a set replaced. It never writes
//! `"name-only"` or `"user-invocable-only"`, and never a permission rule.

use serde::{Deserialize, Serialize};

mod claude;
mod read;
mod write;

pub use claude::{
    check, claude_binary, claude_version, Check, Failure, Lookup, Version, MIN_VERSION,
};
pub use read::{
    installed, leftovers, profile_dir, Installed, Override, Profile, ProfileSettings, Skill,
    Source, Switch,
};
pub(crate) use write::{lock_for_write, ProfileLock};
pub use write::{
    lock_path, plan_set, plan_undo, read_settings, record_path, set, sweep, undo, undo_dir,
    undo_record, Ctx, Expected, Record, Set, SetPlan, Settings, SkillError, Target, UndoPlan,
    UndoStatus, Undone, SESSIONS_LINE,
};

/// A value cyber writes to `skillOverrides.<name>`, or restores. Claude Code
/// has two more, `"name-only"` and `"user-invocable-only"`; there is no way
/// to say them here, so no path of cyber's can write them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SkillValue {
    On,
    Off,
}

#[cfg(test)]
mod tests;
