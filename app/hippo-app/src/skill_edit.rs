//! Turning a Claude Code personal skill on or off from Settings, and undoing it
//! (`docs/designs/desktop.md`, Settings › "Instincts, chips and skills"; `docs/designs/skill-toggles.md`).
//!
//! The app writes a skill's switch in two places only, both here: `skills::set` after the
//! switch's sheet confirm button, and `skills::undo` after the undo sheet's. Each takes the proof
//! of the person that only that button's handler builds (`PersonConfirmed::sheet`), bound to this
//! skill, this profile and this value (or the undo record the sheet showed), and is the same
//! function `hippo skills set` and `hippo skills undo` call. The plans (what a sheet shows) come
//! from `skills::plan_set` and `skills::plan_undo`, which read the file once and write nothing;
//! the bytes they read are the bytes the write compares, so a `settings.json` changed while the
//! sheet was open is refused, never overwritten. `app/clippy.toml` bans every `std::fs` write.
//!
//! Which `claude` the check found, and its version, decide whether the page offers the switch at
//! all (2.1.129 or later). The check runs when the page opens (`State::check_claude`), in the
//! background, and again inside every plan and every write.

use std::time::Instant;

use hippo_core::accept::PersonConfirmed;
use hippo_core::hooks::RowAgent;
use hippo_core::skills::{
    self, Check, Ctx, Record, SESSIONS_LINE, SetPlan, SkillError, SkillValue, Target, UndoPlan,
};

use crate::State;
use crate::loadout_edit::{Confirm, Person, Sheet};
use crate::ui::console::Label;

/// The version check is run again after this long, when the page is open.
pub const CHECK_EVERY: std::time::Duration = std::time::Duration::from_secs(300);

/// What looking for Claude Code found, and when.
#[derive(Clone, Debug)]
pub struct Found {
    pub check: Check,
    pub at: Instant,
}

/// A refusal as one plain sentence for the page: without the CLI's "hippo:" and its advice to
/// run the command again, and ending "Nothing was written." or "Nothing was undone."
pub fn say(e: &SkillError) -> String {
    let line = crate::words::plain(&e.to_string());
    let (head, tail) = match line.split_once("; nothing ") {
        Some((head, rest)) if rest.starts_with("undone") => (head, " Nothing was undone."),
        Some((head, _)) => (head, " Nothing was written."),
        None => (line.as_str(), ""),
    };
    let head = head.trim_end_matches('.');
    let mut c = head.chars();
    let head: String = c
        .next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default();
    format!("{head}.{tail}")
}

/// Why a confirmed switch or undo did nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// No proof of the person: an agent started the app, or it has no window.
    Refused(String),
    /// A write's own refusal: the file changed, the record changed, the version, the lock.
    Write(SkillError),
}

impl Failure {
    pub fn sentence(&self) -> String {
        match self {
            Failure::Refused(why) => why.clone(),
            Failure::Write(e) => say(e),
        }
    }
}

/// The switch sheet's confirm button: builds the proof for this skill, this profile and this
/// value, then writes with `skills::set`, passing the bytes the plan read.
pub fn confirm_set(ctx: &Ctx, plan: &SetPlan, person: &Person) -> Result<skills::Set, Failure> {
    let action = hippo_core::accept::Action::SkillSet {
        agent: plan.target.agent,
        profile: plan.target.profile.clone(),
        name: plan.name.clone(),
        value: plan.value,
    };
    let proof =
        PersonConfirmed::sheet(action, person.agent, person.headless).map_err(Failure::Refused)?;
    skills::set(
        ctx,
        &plan.target,
        &plan.name,
        plan.value,
        &plan.expected,
        proof,
    )
    .map_err(Failure::Write)
}

/// The undo sheet's confirm button: the proof carries the record the sheet showed (skill, before
/// and after), so a record another set replaced meanwhile is refused.
pub fn confirm_undo(
    ctx: &Ctx,
    plan: &UndoPlan,
    person: &Person,
) -> Result<skills::Undone, Failure> {
    let proof = PersonConfirmed::sheet(plan.action(), person.agent, person.headless)
        .map_err(Failure::Refused)?;
    skills::undo(ctx, &plan.target, &plan.expected, proof).map_err(Failure::Write)
}

/// `on` or `off`, as the CLI spells a value.
pub fn word(value: SkillValue) -> &'static str {
    match value {
        SkillValue::On => "on",
        SkillValue::Off => "off",
    }
}

/// The sheet's title: "Turn off design for Claude Code (default)".
pub fn set_title(plan: &SetPlan) -> String {
    format!(
        "Turn {} {} for Claude Code ({})",
        word(plan.value),
        plan.name,
        plan.target.profile
    )
}

/// [`set_title`] for the sheet's title row: the skill's name and the profile keep their case.
pub fn set_label(plan: &SetPlan) -> Label {
    Label::words(format!("Turn {} ", word(plan.value)))
        .then_verbatim(plan.name.clone())
        .then(" for Claude Code (")
        .then_verbatim(plan.target.profile.clone())
        .then(")")
}

/// The sheet's one sentence: what changes and where, as desktop.md words it.
pub fn set_lead(plan: &SetPlan, shown_file: &str) -> String {
    let after = match plan.after {
        Some(v) => format!("sets skillOverrides.{} to \"{}\"", plan.name, word(v)),
        None => format!("removes skillOverrides.{}", plan.name),
    };
    format!("{} {after} in {shown_file}.", set_title(plan))
}

/// The undo sheet's title: "Put back design for Claude Code (default)".
pub fn undo_title(plan: &UndoPlan) -> String {
    format!(
        "Put back {} for Claude Code ({})",
        plan.record.skill, plan.target.profile
    )
}

/// [`undo_title`] for the sheet's title row.
pub fn undo_label(plan: &UndoPlan) -> Label {
    Label::words("Put back ")
        .then_verbatim(plan.record.skill.clone())
        .then(" for Claude Code (")
        .then_verbatim(plan.target.profile.clone())
        .then(")")
}

/// What the undo sheet asks: the question the CLI asks, without its `[y/N]`.
pub fn undo_lead(plan: &UndoPlan) -> String {
    let asked = plan
        .question
        .trim_end()
        .trim_end_matches("[y/N]")
        .trim_end();
    crate::words::plain(asked)
}

/// What the sheet says about sessions, which is only what Claude Code documents.
pub fn sessions_line(profile: &str) -> String {
    SESSIONS_LINE.replace("{profile}", profile)
}

/// The CLI command a switch is the same as.
pub fn set_command(name: &str, value: SkillValue, profile: &str) -> String {
    format!(
        "cyber skills set {name} {} --agent claude-code --profile {profile}",
        word(value)
    )
}

/// The CLI command an undo is the same as.
pub fn undo_command(profile: &str) -> String {
    format!("cyber skills undo --agent claude-code --profile {profile}")
}

impl State {
    /// What the writes and their plans need: hippo's home, the agents' folders and where to look
    /// for `claude`.
    pub fn skill_ctx(&self) -> Ctx {
        Ctx {
            home: self.home.clone(),
            dirs: self.dirs.clone(),
            lookup: self.lookup.clone(),
        }
    }

    /// Whether the switch is offered: `claude` was found and says 2.1.129 or later.
    pub fn switch_offered(&self) -> bool {
        self.claude.as_ref().is_some_and(|f| f.check.ready())
    }

    /// Looks for `claude` now, on this thread: for the headless scenes and the tests, which have
    /// no time to wait. The window uses [`State::check_claude`].
    pub fn check_claude_now(&mut self) {
        self.claude = Some(Found {
            check: skills::check(&self.lookup),
            at: Instant::now(),
        });
    }

    /// Takes a landed check, and starts a new one when the page is open and the last is old or
    /// there is none (it runs `claude --version`, and maybe the login shell, so never while the
    /// page is closed). Whether anything changed.
    pub fn check_claude(&mut self) -> bool {
        let mut changed = false;
        if let Some(check) = self.check_loader.take() {
            self.claude = Some(Found {
                check,
                at: Instant::now(),
            });
            changed = true;
        }
        let shown = self.section == crate::shell::Section::Settings
            && self.pane == crate::settings_view::Pane::Instincts;
        let due = self
            .claude
            .as_ref()
            .is_none_or(|f| f.at.elapsed() >= CHECK_EVERY);
        if !self.paused && shown && due && !self.check_loader.is_pending() {
            let lookup = self.lookup.clone();
            self.check_loader
                .request(lookup, |lookup| skills::check(&lookup));
        }
        changed
    }

    /// The skill rows and bases read again now: after a write, so the page shows what landed.
    pub fn reload_skills(&mut self) {
        let dirs = self.dirs.clone();
        let home = self.home.clone();
        if let Some(d) = self.data.as_mut() {
            d.settings.instincts.refresh_skills(&home, &dirs);
        }
    }

    /// A switch pressed: opens the confirmation sheet for turning `name` in `profile` the other
    /// way from `on`. Nothing is written yet.
    pub fn open_skill_sheet(&mut self, profile: &str, name: &str, on: bool) {
        self.skill_problem = None;
        if self.confirm.is_some() || self.person.why_not().is_some() || !self.switch_offered() {
            return;
        }
        let value = if on { SkillValue::Off } else { SkillValue::On };
        let target = Target::claude_code(profile);
        match skills::plan_set(&self.skill_ctx(), &target, name, value) {
            Ok(plan) => {
                self.confirm = Some(Confirm {
                    sheet: Sheet::SkillSet(plan),
                    problem: None,
                    refused: false,
                });
            }
            Err(e) => self.skill_problem = Some(say(&e)),
        }
    }

    /// Undo on a row or in a toast: opens the undo sheet for `profile`'s last switch.
    pub fn open_skill_undo_sheet(&mut self, profile: &str) {
        self.skill_problem = None;
        if self.confirm.is_some() || self.person.why_not().is_some() {
            return;
        }
        let target = Target::claude_code(profile);
        match skills::plan_undo(&self.skill_ctx(), &target) {
            Ok(plan) => {
                self.confirm = Some(Confirm {
                    sheet: Sheet::SkillUndo(plan),
                    problem: None,
                    refused: false,
                });
            }
            Err(e) => self.skill_problem = Some(say(&e)),
        }
    }

    /// The switch sheet's confirm button.
    pub fn confirm_skill_set(&mut self) {
        let Some(Confirm {
            sheet: Sheet::SkillSet(plan),
            ..
        }) = &self.confirm
        else {
            return;
        };
        let plan = plan.clone();
        match confirm_set(&self.skill_ctx(), &plan, &self.person) {
            Ok(done) => {
                self.confirm = None;
                self.reload_skills();
                let profile = plan.target.profile.clone();
                let undoable = matches!(done.undo, skills::UndoStatus::Recorded);
                let mut detail = format!(
                    "{} Same as `{}`.",
                    sessions_line(&profile),
                    set_command(&plan.name, plan.value, &profile)
                );
                if let skills::UndoStatus::Failed(why) = &done.undo {
                    detail = format!("Written, but it can't be undone: {why}.");
                }
                self.push_skill_toast(
                    format!("Turned {} {}", word(plan.value), plan.name),
                    detail,
                    undoable.then_some(profile),
                );
            }
            Err(f) => self.fail_skill(f),
        }
    }

    /// The undo sheet's confirm button.
    pub fn confirm_skill_undo(&mut self) {
        let Some(Confirm {
            sheet: Sheet::SkillUndo(plan),
            ..
        }) = &self.confirm
        else {
            return;
        };
        let plan = plan.clone();
        match confirm_undo(&self.skill_ctx(), &plan, &self.person) {
            Ok(_) => {
                self.confirm = None;
                self.reload_skills();
                let profile = plan.target.profile.clone();
                self.push_skill_toast(
                    "Undone".to_owned(),
                    format!(
                        "{} Same as `{}`.",
                        sessions_line(&profile),
                        undo_command(&profile)
                    ),
                    None,
                );
            }
            Err(f) => {
                // The record changed, or the key did: the sheet says so and only closes.
                let refused = matches!(f, Failure::Write(_));
                self.fail_skill(f);
                if let Some(c) = self.confirm.as_mut() {
                    c.refused = refused;
                }
            }
        }
    }

    /// A confirmed action that did nothing: the sheet stays and says why.
    fn fail_skill(&mut self, f: Failure) {
        if let Some(c) = self.confirm.as_mut() {
            c.problem = Some(f.sentence());
        }
    }

    /// A toast after a switch, with Undo while its record exists.
    fn push_skill_toast(&mut self, title: String, detail: String, undo_profile: Option<String>) {
        self.push_toast(title, Some(detail), None);
        if let Some(t) = self.toasts.last_mut() {
            t.undo_skill = undo_profile;
            if t.undo_skill.is_some() {
                t.secs = crate::loadout_edit::TOAST_UNDO_SECS;
            }
        }
    }
}

/// Whether `record` is the last switch of the skill `name` in `profile`, and the key still holds
/// what it wrote: the row offers Undo for it. `on` is the switch as the page reads it now.
pub fn undoable_here(record: &Record, profile: &str, name: &str, on: bool) -> bool {
    record.agent == RowAgent::ClaudeCode
        && record.profile == profile
        && record.skill == name
        && match record.after {
            Some(SkillValue::Off) => !on,
            Some(SkillValue::On) => on,
            None => on,
        }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_reads_as_one_plain_sentence() {
        let e = SkillError::Changed {
            file: "~/.claude/settings.json".to_owned(),
        };
        assert_eq!(
            say(&e),
            "~/.claude/settings.json changed since it was read. Nothing was written."
        );
    }

    #[test]
    fn the_sessions_line_names_the_profile_and_claims_no_more_than_the_docs() {
        let line = sessions_line("default");
        assert_eq!(
            line,
            "New Claude Code sessions in default use this. A running session may not; restart it to be sure."
        );
    }
}
