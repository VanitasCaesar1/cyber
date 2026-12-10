//! What the Instincts, chips and skills page shows, read through `hippo-core`
//! (`docs/designs/desktop.md`, Settings › "Instincts, chips and skills").
//!
//! Everything here is read from disk: the base file each agent treats as its own (CLAUDE.md in a
//! Claude Code profile, AGENTS.md in Codex's home), the holdout switch and the first day an arm
//! was logged, the `chip_defaults` entries, and the skills each agent has installed
//! (`skills::installed`). Nothing is written and no program is run: the version check of
//! `claude` is `skill_edit.rs`'s, run when the page is open.
//!
//! Left out because nothing backs it yet: the holdout's counts and its "Enough sessions" or "no
//! verdict yet" line (they come from `hippo stats scorecard`, scorecard.md's PR 4, which has not
//! merged), and the skills a chip expects (1.x).

use std::path::{Path, PathBuf};

use hippo_core::chips::{self, Miss};
use hippo_core::config::Config;
use hippo_core::hook_log::{self, Event};
use hippo_core::hooks::{self, AgentDirs};
use hippo_core::skills::{self, Record, Skill, Source, Switch};
use time::OffsetDateTime;
use time::macros::format_description;

use crate::data::Fix;
use crate::loadout::letter_for;

/// How far back the first logged arm is looked for.
pub const ARM_LOOK_BACK_DAYS: i64 = 60;

/// The words that explain a launcher's default (desktop.md, "Default chips").
pub const LAUNCHER_LINE: &str =
    "A launcher can set one default for what it starts with CYBER_CHIP=<name>.";

/// What the Loadout row says while the holdout is on and a default changes.
pub const HOLDOUT_WARNING: &str =
    "The holdout is on: changing a default alters the Scorecard's window.";

/// The base file one agent or profile treats as its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BaseRow {
    /// "Claude Code (default)", "Codex".
    pub name: String,
    pub path: PathBuf,
    /// The path with `~` for the user's folder.
    pub shown: String,
    /// The file's size in bytes; none when there is no such file.
    pub size: Option<u64>,
    /// The file the system would open: a regular Markdown file, after following a link.
    pub open: Option<PathBuf>,
}

/// The Scorecard's holdout, as `config.toml` has it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HoldoutRow {
    pub on: bool,
    /// "10 Dec": the first day an arm was logged, when one was; the hover text says it.
    pub since: Option<String>,
}

/// One `chip_defaults` entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefaultRow {
    /// As written in `config.toml`.
    pub entry: String,
    /// "Profile default", "~/code/site".
    pub scope: String,
    /// The chip it names, when the entry parses.
    pub chip: Option<String>,
    pub letter: Option<char>,
    /// Why the entry has no chip to show: it doesn't parse, or the chip can't be delivered.
    pub problem: Option<String>,
    /// The command that removes it.
    pub remove: Fix,
}

/// What a skill's control is, from its switch and the version check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Control {
    /// A switch: on or off, offered while the check of `claude` passes.
    Switch { on: bool },
    /// Read-only, in words, for the reason given: "Name only", "You only", "Unknown value", a
    /// name that differs from its folder's, a profile whose settings can't be used.
    Words { words: String, why: String },
    /// A plugin's skill: Claude Code's command that turns the whole plugin off.
    Plugin { command: String },
    /// Read-only, for the reason given (Codex's switch comes later).
    ReadOnly { why: String },
}

/// One skill, as one row of the page: a name and a source, with the agent and profile that see it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillRow {
    /// A key that is the same for the same row whatever the order of the folders.
    pub key: String,
    pub name: String,
    pub description: Option<String>,
    /// "Your skills folder", "Plugin review-kit@market", "~/.agents/skills".
    pub from: String,
    /// The folder a link points to, when the skill's folder is one.
    pub comes_from: Option<String>,
    /// "Claude Code (default)", "Codex and OpenCode".
    pub seen_by: String,
    /// The Claude Code profile a switch would write; none for a skill without one.
    pub profile: Option<String>,
    pub control: Control,
}

/// Everything the page draws that is not the chips (the Loadout's data holds them).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstinctsData {
    pub bases: Vec<BaseRow>,
    pub holdout: HoldoutRow,
    pub defaults: Vec<DefaultRow>,
    pub skills: Vec<SkillRow>,
    /// A profile's `settings.json` that can't be used, as "Claude Code (work): <path> has a
    /// duplicate key": its skills are read-only and the sentence says why.
    pub unusable: Vec<String>,
    /// The profiles whose skills the page found, by name: the ones the switch can write.
    pub profiles: Vec<String>,
    /// Each profile's undo record, when one exists that an undo would accept.
    pub undo: Vec<Record>,
}

impl InstinctsData {
    /// The skills and the bases read again, keeping the holdout and the defaults: after a
    /// switch lands, so the page shows what the file holds.
    pub fn refresh_skills(&mut self, home: &Path, dirs: &AgentDirs) {
        let fresh = read_skills(home, dirs);
        self.bases.retain(|b| !b.name.starts_with("Claude Code"));
        let codex: Vec<BaseRow> = std::mem::take(&mut self.bases);
        self.bases = fresh.bases;
        self.bases.extend(codex);
        self.skills = fresh.skills;
        self.unusable = fresh.unusable;
        self.profiles = fresh.profiles;
        self.undo = fresh.undo;
    }

    /// The undo record for the skill `name` in `profile`, when the row can offer Undo for it.
    pub fn undo_for(&self, profile: &str, name: &str, on: bool) -> bool {
        self.undo
            .iter()
            .any(|r| crate::skill_edit::undoable_here(r, profile, name, on))
    }
}

/// The skills-related parts of the page: the Claude Code bases, the skills, the unusable
/// settings files and the undo records.
struct Skills {
    bases: Vec<BaseRow>,
    skills: Vec<SkillRow>,
    unusable: Vec<String>,
    profiles: Vec<String>,
    undo: Vec<Record>,
}

fn read_skills(home: &Path, dirs: &AgentDirs) -> Skills {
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
    let undo = installed
        .claude_code
        .iter()
        .filter_map(|p| {
            skills::undo_record(home, &skills::Target::claude_code(&p.name))
                .ok()
                .flatten()
        })
        .collect();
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
    }
}

/// Reads the page's parts. `now` is the day the holdout's arms are looked back from.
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

/// The file the system would open for `path`: after following a link, a regular file whose name
/// ends in `.md`. A link to anything else (an app, a script) is never opened.
pub fn openable(path: &Path) -> Option<PathBuf> {
    let target = std::fs::canonicalize(path).ok()?;
    let md = target
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("md"));
    (md && std::fs::metadata(&target).is_ok_and(|m| m.is_file())).then_some(target)
}

/// The first day, in the local time zone, a session's arm was logged in the look-back window.
fn first_arm_day(home: &Path, now: OffsetDateTime) -> Option<String> {
    let since = now - time::Duration::days(ARM_LOOK_BACK_DAYS);
    let first = hook_log::read(home, since, &[Event::Prompt, Event::Start])
        .into_iter()
        .filter(|r| r.arm.is_some() && r.at >= since)
        .map(|r| r.at)
        .min()?;
    Some(
        first
            .to_offset(hippo_core::usage::local_offset_at(first))
            .format(format_description!("[day padding:none] [month repr:short]"))
            .unwrap_or_default(),
    )
}

/// The `chip_defaults` entries as rows, in the order `config.toml` lists them.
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
                capitalise(line.strip_prefix("hippo: ").unwrap_or(&line))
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

/// `hippo config remove chip_defaults <entry> --yes`: the person-only key, so it runs in a
/// terminal.
pub fn remove_default_command(entry: &str) -> String {
    format!(
        "hippo config remove chip_defaults {} --yes",
        hooks::shell_quote(entry)
    )
}

/// `hippo config add chip_defaults <entry> --yes`, with the placeholder the page shows.
pub const ADD_DEFAULT_COMMAND: &str =
    "hippo config add chip_defaults profile:<profile>=<chip> --yes";

/// `hippo config set scorecard_holdout on|off --yes`, to the side the holdout is not on.
pub fn holdout_command(on: bool) -> String {
    format!(
        "hippo config set scorecard_holdout {} --yes",
        if on { "off" } else { "on" }
    )
}

// ------------------------------------------------------------------- skills

/// The rows of every installed skill, one per name and source: a Claude Code personal skill per
/// profile (its folder is the source), a plugin's skill once with every profile that enables it,
/// and Codex's user skills once, seen by Codex and by OpenCode.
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
                    // A plugin's skill is one row, seen by every profile that enables it.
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
                Source::CodexUser => {}
            }
        }
    }
    for s in &installed.codex {
        rows.push(row(
            s,
            format!("codex/{}", s.folder),
            hooks::shorten(
                s.path.parent().and_then(Path::parent).unwrap_or(&s.path),
                user_home,
            ),
            "Codex and OpenCode".to_owned(),
            None,
            user_home,
        ));
    }
    // A profile's own skills first, then plugins', then Codex's, each by name.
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
    // OpenCode reads `~/.claude/skills` too, and the switch doesn't reach it.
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
            "hippo config set scorecard_holdout off --yes"
        );
        assert_eq!(
            holdout_command(false),
            "hippo config set scorecard_holdout on --yes"
        );
        assert_eq!(
            remove_default_command("profile:default=craft"),
            "hippo config remove chip_defaults profile:default=craft --yes"
        );
        assert!(ADD_DEFAULT_COMMAND.starts_with("hippo config add chip_defaults "));
    }

    #[test]
    fn an_entry_that_does_not_parse_says_why_and_is_skipped() {
        let rows = defaults(Path::new("/nonexistent-hippo-home"), &["craft".to_owned()]);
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
