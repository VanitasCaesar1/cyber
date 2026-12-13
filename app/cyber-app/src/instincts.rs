use std::path::{Path, PathBuf};

use cyber_core::chips::{self, Miss};
use cyber_core::config::Config;
use cyber_core::hook_log::{self, Event};
use cyber_core::hooks::{self, AgentDirs};
use cyber_core::skills::{self, Record, Skill, Source, Switch};
use time::OffsetDateTime;
use time::macros::format_description;

use crate::data::Fix;
use crate::loadout::letter_for;

pub const ARM_LOOK_BACK_DAYS: i64 = 60;

pub const LAUNCHER_LINE: &str =
    "A launcher can set one default for what it starts with CYBER_CHIP=<name>.";

pub const HOLDOUT_WARNING: &str =
    "The holdout is on: changing a default alters the Scorecard's window.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BaseRow {
    pub name: String,
    pub path: PathBuf,
    pub shown: String,
    pub size: Option<u64>,
    pub open: Option<PathBuf>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HoldoutRow {
    pub on: bool,
    pub since: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefaultRow {
    pub entry: String,
    pub scope: String,
    pub chip: Option<String>,
    pub letter: Option<char>,
    pub problem: Option<String>,
    pub remove: Fix,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Control {
    Switch { on: bool },
    Words { words: String, why: String },
    Plugin { command: String },
    ReadOnly { why: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillRow {
    pub key: String,
    pub name: String,
    pub description: Option<String>,
    pub from: String,
    pub comes_from: Option<String>,
    pub seen_by: String,
    pub profile: Option<String>,
    pub control: Control,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstinctsData {
    pub bases: Vec<BaseRow>,
    pub holdout: HoldoutRow,
    pub defaults: Vec<DefaultRow>,
    pub skills: Vec<SkillRow>,
    pub unusable: Vec<String>,
    pub profiles: Vec<String>,
    pub undo: Vec<Record>,
    pub applied: Vec<String>,
}

impl InstinctsData {
    pub fn refresh_skills(&mut self, home: &Path, dirs: &AgentDirs) {
        self.apply_skills(read_skills(home, dirs));
    }

    pub fn apply_skills(&mut self, fresh: Skills) {
        self.bases.retain(|b| !b.name.starts_with("Claude Code"));
        let codex: Vec<BaseRow> = std::mem::take(&mut self.bases);
        self.bases = fresh.bases;
        self.bases.extend(codex);
        self.skills = fresh.skills;
        self.unusable = fresh.unusable;
        self.profiles = fresh.profiles;
        self.undo = fresh.undo;
        self.applied = fresh.applied;
    }

    pub fn undo_for(&self, profile: &str, name: &str, on: bool) -> bool {
        self.undo
            .iter()
            .any(|r| crate::skill_edit::undoable_here(r, profile, name, on))
    }
}

pub struct Skills {
    bases: Vec<BaseRow>,
    skills: Vec<SkillRow>,
    unusable: Vec<String>,
    profiles: Vec<String>,
    undo: Vec<Record>,
    applied: Vec<String>,
}

pub fn read_skills(home: &Path, dirs: &AgentDirs) -> Skills {
    let installed = skills::installed(dirs);
    let user_home = dirs.user_home.as_deref();
    let bases = installed
        .claude_code
        .iter()
        .map(|p| {
            base(
                format!("Claude Code ({})", p.name),
                p.dir.join("CLAUDE.md"),
                user_home,
            )
        })
        .collect();
    let unusable = installed
        .claude_code
        .iter()
        .filter_map(|p| match &p.state {
            skills::ProfileSettings::Unusable(why) => Some(format!(
                "Claude Code ({}): {} {}",
                p.name,
                hooks::shorten(&p.settings, user_home),
                why
            )),
            _ => None,
        })
        .collect();
    let mut undo = Vec::new();
    let mut applied = Vec::new();
    for p in &installed.claude_code {
        match skills::undo_record(home, &skills::Target::claude_code(&p.name)) {
            Ok(Some(skills::StoredRecord::One(record))) => undo.push(record),
            Ok(Some(skills::StoredRecord::Loadout(record))) => {
                applied.push(crate::skill_edit::say(
                    &skills::SkillError::LoadoutApplied {
                        loadout: record.loadout,
                        target: format!("Claude Code ({})", p.name),
                    },
                ));
            }
            _ => {}
        }
    }
    Skills {
        bases,
        skills: skill_rows(&installed, user_home),
        unusable,
        profiles: installed
            .claude_code
            .iter()
            .map(|p| p.name.clone())
            .collect(),
        undo,
        applied,
    }
}

pub fn load(home: &Path, cfg: &Config, dirs: &AgentDirs, now: OffsetDateTime) -> InstinctsData {
    let read = read_skills(home, dirs);
    let mut bases = read.bases;
    if let Some(codex) = dirs.codex_home.as_ref().filter(|d| d.is_dir()) {
        bases.push(base(
            "Codex".to_owned(),
            codex.join("AGENTS.md"),
            dirs.user_home.as_deref(),
        ));
    }
    let on = cfg.remember.scorecard_holdout;
    InstinctsData {
        bases,
        holdout: HoldoutRow {
            on,
            since: on.then(|| first_arm_day(home, now)).flatten(),
        },
        defaults: defaults(home, &cfg.remember.chip_defaults),
        skills: read.skills,
        unusable: read.unusable,
        profiles: read.profiles,
        undo: read.undo,
        applied: read.applied,
    }
}

fn base(name: String, path: PathBuf, user_home: Option<&Path>) -> BaseRow {
    let size = std::fs::metadata(&path)
        .ok()
        .filter(|m| m.is_file())
        .map(|m| m.len());
    BaseRow {
        name,
        shown: hooks::shorten(&path, user_home),
        open: size.and_then(|_| openable(&path)),
        size,
        path,
    }
}

pub fn openable(path: &Path) -> Option<PathBuf> {
    let target = std::fs::canonicalize(path).ok()?;
    let md = target
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("md"));
    (md && std::fs::metadata(&target).is_ok_and(|m| m.is_file())).then_some(target)
}

fn first_arm_day(home: &Path, now: OffsetDateTime) -> Option<String> {
    let since = now - time::Duration::days(ARM_LOOK_BACK_DAYS);
    let first = hook_log::read(home, since, &[Event::Prompt, Event::Start])
        .into_iter()
        .filter(|r| r.arm.is_some() && r.at >= since)
        .map(|r| r.at)
        .min()?;
    Some(
        first
            .to_offset(cyber_core::usage::local_offset_at(first))
            .format(format_description!("[day padding:none] [month repr:short]"))
            .unwrap_or_default(),
    )
}

pub fn defaults(home: &Path, entries: &[String]) -> Vec<DefaultRow> {
    entries
        .iter()
        .map(|entry| {
            let remove = Fix {
                label: format!("Remove default {entry}"),
                command: remove_default_command(entry),
            };
            if let Some(why) = chips::entry_problem(entry) {
                return DefaultRow {
                    entry: entry.clone(),
                    scope: entry.clone(),
                    chip: None,
                    letter: None,
                    problem: Some(format!("{why}, so it is skipped")),
                    remove,
                };
            }
            let (scope, chip) = entry.rsplit_once('=').unwrap_or((entry, ""));
            let chip = chips::name(chip.trim()).unwrap_or_default();
            let scope = scope.trim();
            let scope = match scope.strip_prefix("profile:") {
                Some(p) => format!("Profile {p}"),
                None => scope.strip_prefix("project:").unwrap_or(scope).to_owned(),
            };
            let problem = chips::read(home, &chip).err().map(|miss| {
                let listed = match miss {
                    Miss::NoSuchChip => chips::deliverable(home),
                    _ => Vec::new(),
                };
                let line = chips::miss_line(&chip, miss, &listed);
                capitalise(&crate::words::plain(&line))
            });
            DefaultRow {
                entry: entry.clone(),
                scope,
                letter: Some(letter_for(&chip)),
                chip: Some(chip),
                problem,
                remove,
            }
        })
        .collect()
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

pub fn remove_default_command(entry: &str) -> String {
    format!(
        "cyber config remove chip_defaults {} --yes",
        hooks::shell_quote(entry)
    )
}

pub const ADD_DEFAULT_COMMAND: &str =
    "cyber config add chip_defaults profile:<profile>=<chip> --yes";

pub fn holdout_command(on: bool) -> String {
    format!(
        "cyber config set scorecard_holdout {} --yes",
        if on { "off" } else { "on" }
    )
}

pub fn skill_rows(installed: &skills::Installed, user_home: Option<&Path>) -> Vec<SkillRow> {
    let mut rows: Vec<SkillRow> = Vec::new();
    for profile in &installed.claude_code {
        let who = format!("Claude Code ({})", profile.name);
        for s in &profile.skills {
            match &s.source {
                Source::Personal => rows.push(row(
                    s,
                    format!("claude/{}/{}", profile.name, s.folder),
                    "Your skills folder".to_owned(),
                    who.clone(),
                    Some(profile.name.clone()),
                    user_home,
                )),
                Source::Plugin { plugin } => {
                    let key = format!("plugin/{plugin}/{}", s.folder);
                    if let Some(existing) = rows.iter_mut().find(|r| r.key == key) {
                        existing.seen_by = format!("{}, {}", existing.seen_by, who);
                    } else {
                        rows.push(row(
                            s,
                            key,
                            format!("Plugin {plugin}"),
                            who.clone(),
                            None,
                            user_home,
                        ));
                    }
                }
                Source::CodexUser
                | Source::Project
                | Source::CodexProject
                | Source::CodexSystem
                | Source::CodexPlugin { .. } => {}
            }
        }
    }
    for s in &installed.codex {
        let place = hooks::shorten(
            s.path.parent().and_then(Path::parent).unwrap_or(&s.path),
            user_home,
        );
        let mut key = format!("codex/{}", s.folder);
        if rows.iter().any(|r| r.key == key) {
            key = format!("{key}@{place}");
        }
        let (place, who) = match &s.source {
            Source::CodexPlugin { plugin } => (format!("Codex plugin {plugin}"), "Codex"),
            _ => (place, "Codex and OpenCode"),
        };
        rows.push(row(s, key, place, who.to_owned(), None, user_home));
    }
    let rank = |r: &SkillRow| {
        if r.key.starts_with("claude/") {
            0
        } else if r.key.starts_with("plugin/") {
            1
        } else {
            2
        }
    };
    rows.sort_by(|a, b| {
        (rank(a), &a.seen_by, a.name.to_lowercase()).cmp(&(
            rank(b),
            &b.seen_by,
            b.name.to_lowercase(),
        ))
    });
    for r in &mut rows {
        if r.profile.as_deref() == Some("default") {
            r.seen_by = format!("{} and OpenCode", r.seen_by);
        }
    }
    rows
}

fn row(
    s: &Skill,
    key: String,
    from: String,
    seen_by: String,
    profile: Option<String>,
    user_home: Option<&Path>,
) -> SkillRow {
    let note = "Change it in Claude Code's /skills menu".to_owned();
    let control = match &s.switch {
        Switch::On => Control::Switch { on: true },
        Switch::Off => Control::Switch { on: false },
        Switch::Words(value) => Control::Words {
            words: value.words().to_owned(),
            why: note,
        },
        Switch::NameDiffers { frontmatter } => Control::Words {
            words: "Named differently".to_owned(),
            why: format!(
                "Its folder is {} and its name is {}. {note}",
                s.folder, frontmatter
            ),
        },
        Switch::Plugin { command } => Control::Plugin {
            command: command.clone(),
        },
        Switch::Unavailable(why) => Control::ReadOnly { why: why.clone() },
    };
    SkillRow {
        key,
        name: s.name.clone(),
        description: s.description.clone(),
        from,
        comes_from: s
            .comes_from
            .as_deref()
            .map(|p| hooks::shorten(p, user_home)),
        seen_by,
        profile,
        control,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_commands_are_the_clis_with_the_yes_that_skips_its_question() {
        assert_eq!(
            holdout_command(true),
            "cyber config set scorecard_holdout off --yes"
        );
        assert_eq!(
            holdout_command(false),
            "cyber config set scorecard_holdout on --yes"
        );
        assert_eq!(
            remove_default_command("profile:default=craft"),
            "cyber config remove chip_defaults profile:default=craft --yes"
        );
        assert!(ADD_DEFAULT_COMMAND.starts_with("cyber config add chip_defaults "));
    }

    #[test]
    fn an_entry_that_does_not_parse_says_why_and_is_skipped() {
        let rows = defaults(Path::new("/nonexistent-cyber-home"), &["craft".to_owned()]);
        assert_eq!(rows.len(), 1);
        assert!(rows[0].chip.is_none());
        assert!(
            rows[0]
                .problem
                .as_deref()
                .is_some_and(|p| p.ends_with("so it is skipped")),
            "{:?}",
            rows[0].problem
        );
    }
}
