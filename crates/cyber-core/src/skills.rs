use serde::{Deserialize, Serialize};

mod claude;
mod cost;
mod read;
mod write;

pub use claude::{
    check, claude_binary, claude_version, Check, Failure, Lookup, Version, MIN_VERSION,
};
pub(crate) use claude::{run as run_version, tilde};
pub use cost::{cost, Bucket, Cost, Counted, ProfileCost, BUILT_IN_NOT_COUNTED, CODEX_PROFILE};
pub use read::{
    hideable, installed, installed_in, leftovers, profile_dir, Installed, Override, Profile,
    ProfileSettings, Skill, Source, Switch, Why,
};
pub(crate) use write::{lock_for_write, ProfileLock};
pub use write::{
    lock_path, plan_set, plan_undo, read_settings, record_path, set, sweep, undo, undo_dir,
    undo_record, Ctx, Expected, Record, Set, SetPlan, Settings, SkillError, Target, UndoPlan,
    UndoStatus, Undone, SESSIONS_LINE,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SkillValue {
    On,
    Off,
}

#[cfg(test)]
mod tests;
