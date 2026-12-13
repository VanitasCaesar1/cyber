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
pub use write::{
    applied_loadout, lock_path, plan_set, plan_set_many, plan_undo, plan_undo_loadout,
    read_settings, record_path, set, set_many, sweep, undo, undo_dir, undo_loadout, undo_record,
    Ctx, Expected, LoadoutRecord, LoadoutSkill, LoadoutUndoPlan, LoadoutUndone, ManyRequest,
    Record, Set, SetMany, SetManyPlan, SetPlan, Settings, SkillError, StoredRecord, Target,
    UndoPlan, UndoStatus, Undone, SESSIONS_LINE,
};
pub(crate) use write::{lock_for_write, ProfileLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SkillValue {
    On,
    Off,
}

#[cfg(test)]
mod tests;
