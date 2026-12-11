use std::time::Instant;

use cyber_core::accept::PersonConfirmed;
use cyber_core::hooks::RowAgent;
use cyber_core::skills::{
    self, Check, Ctx, Record, SESSIONS_LINE, SetPlan, SkillError, SkillValue, Target, UndoPlan,
};

use crate::State;
use crate::loadout_edit::{Confirm, Person, Sheet};
use crate::ui::console::Label;

pub const CHECK_EVERY: std::time::Duration = std::time::Duration::from_secs(300);

#[derive(Clone, Debug)]
pub struct Found {
    pub check: Check,
    pub at: Instant,
}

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Refused(String),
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

pub fn confirm_set(ctx: &Ctx, plan: &SetPlan, person: &Person) -> Result<skills::Set, Failure> {
    let action = cyber_core::accept::Action::SkillSet {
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

pub fn confirm_undo(
    ctx: &Ctx,
    plan: &UndoPlan,
    person: &Person,
) -> Result<skills::Undone, Failure> {
    let proof = PersonConfirmed::sheet(plan.action(), person.agent, person.headless)
        .map_err(Failure::Refused)?;
    skills::undo(ctx, &plan.target, &plan.expected, proof).map_err(Failure::Write)
}

pub fn word(value: SkillValue) -> &'static str {
    match value {
        SkillValue::On => "on",
        SkillValue::Off => "off",
    }
}

pub fn set_title(plan: &SetPlan) -> String {
    let mut title = format!("Turn {} {} for Claude Code", word(plan.value), plan.name);
    if plan.target.profile != "default" {
        title.push_str(&format!(" ({})", plan.target.profile));
    }
    title
}

pub fn set_label(plan: &SetPlan) -> Label {
    let label = Label::words(format!("Turn {} ", word(plan.value)))
        .then_verbatim(plan.name.clone())
        .then(" for Claude Code");
    if plan.target.profile == "default" {
        label
    } else {
        label
            .then(" (")
            .then_verbatim(plan.target.profile.clone())
            .then(")")
    }
}

fn sessions_in(profile: &str) -> String {
    if profile == "default" {
        "New Claude Code sessions".to_owned()
    } else {
        format!("New Claude Code sessions in {profile}")
    }
}

pub fn set_lead(plan: &SetPlan) -> String {
    let who = sessions_in(&plan.target.profile);
    match plan.value {
        SkillValue::Off => format!("{who} won't load it."),
        SkillValue::On => format!("{who} will load it."),
    }
}

pub fn set_detail(plan: &SetPlan, shown_file: &str) -> String {
    let after = match plan.after {
        Some(v) => format!("sets skillOverrides.{} to \"{}\"", plan.name, word(v)),
        None => format!("removes skillOverrides.{}", plan.name),
    };
    format!("It {after} in {shown_file}.")
}

pub fn undo_label(plan: &UndoPlan) -> Label {
    let label = Label::words("Put back ")
        .then_verbatim(plan.record.skill.clone())
        .then(" for Claude Code");
    if plan.target.profile == "default" {
        label
    } else {
        label
            .then(" (")
            .then_verbatim(plan.target.profile.clone())
            .then(")")
    }
}

pub fn undo_lead(plan: &UndoPlan) -> String {
    let who = sessions_in(&plan.target.profile);
    let skill = &plan.record.skill;
    match plan.record.before {
        Some(SkillValue::Off) => format!("{who} won't load {skill}, as before."),
        _ => format!("{who} will load {skill} again."),
    }
}

pub fn undo_question(plan: &UndoPlan) -> String {
    let asked = plan
        .question
        .trim_end()
        .trim_end_matches("[y/N]")
        .trim_end();
    crate::words::plain(asked)
}

pub fn sessions_line(profile: &str) -> String {
    SESSIONS_LINE.replace("{profile}", profile)
}

pub fn set_command(name: &str, value: SkillValue, profile: &str) -> String {
    format!(
        "cyber skills set {name} {} --agent claude-code --profile {profile}",
        word(value)
    )
}

pub fn undo_command(profile: &str) -> String {
    format!("cyber skills undo --agent claude-code --profile {profile}")
}

impl State {
    pub fn skill_ctx(&self) -> Ctx {
        Ctx {
            home: self.home.clone(),
            dirs: self.dirs.clone(),
            lookup: self.lookup.clone(),
        }
    }

    pub fn switch_offered(&self) -> bool {
        self.claude.as_ref().is_some_and(|f| f.check.ready())
    }

    pub fn check_claude_now(&mut self) {
        self.claude = Some(Found {
            check: skills::check(&self.lookup),
            at: Instant::now(),
        });
    }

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

    pub fn claude_wait(&self) -> Option<std::time::Duration> {
        let shown = self.section == crate::shell::Section::Settings
            && self.pane == crate::settings_view::Pane::Instincts;
        if self.paused || !shown || self.check_loader.is_pending() {
            return None;
        }
        let found = self.claude.as_ref()?;
        Some(CHECK_EVERY.saturating_sub(found.at.elapsed()))
    }

    pub fn reload_skills(&mut self) {
        let dirs = self.dirs.clone();
        let home = self.home.clone();
        self.skills_loader.request((home, dirs), |(home, dirs)| {
            crate::instincts::read_skills(&home, &dirs)
        });
    }

    pub fn reload_skills_now(&mut self) {
        let dirs = self.dirs.clone();
        let home = self.home.clone();
        if let Some(Ok(settings)) = self.home_data_mut().map(|d| &mut d.settings) {
            settings.instincts.refresh_skills(&home, &dirs);
        }
    }

    pub fn land_skills(&mut self) -> bool {
        let Some(fresh) = self.skills_loader.take() else {
            return false;
        };
        let Some(Ok(settings)) = self.home_data_mut().map(|d| &mut d.settings) else {
            return false;
        };
        settings.instincts.apply_skills(fresh);
        true
    }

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
                    details: false,
                });
            }
            Err(e) => self.skill_problem = Some(say(&e)),
        }
    }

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
                    details: false,
                });
            }
            Err(e) => self.skill_problem = Some(say(&e)),
        }
    }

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
                let refused = matches!(f, Failure::Write(_));
                self.fail_skill(f);
                if let Some(c) = self.confirm.as_mut() {
                    c.refused = refused;
                }
            }
        }
    }

    fn fail_skill(&mut self, f: Failure) {
        if let Some(c) = self.confirm.as_mut() {
            c.problem = Some(f.sentence());
        }
    }

    fn push_skill_toast(&mut self, title: String, detail: String, undo_profile: Option<String>) {
        match undo_profile {
            Some(profile) => {
                let entry = crate::ui::toast::Undo::sheet(move |s: &mut State| {
                    s.open_skill_undo_sheet(&profile);
                });
                self.toast(crate::ui::toast::Toast::undo(title, entry).detail(detail));
            }
            None => self.toast(crate::ui::toast::Toast::info(title).detail(detail)),
        }
    }
}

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
