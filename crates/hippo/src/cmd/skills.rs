//! `hippo skills [--json]`, `hippo skills set <name> on|off --agent
//! claude-code [--profile <name>]` and `hippo skills undo --agent claude-code
//! [--profile <name>]` (`docs/designs/skill-toggles.md`).
//!
//! The list is read-only: the skills each agent has installed and the state
//! of Claude Code's per-skill switch, with the `claude` binary and version it
//! was checked against.
//!
//! `set` and `undo` are for the person: they refuse an agent's marker and a
//! missing terminal before anything is read or shown, print the one key that
//! changes and the file it lands in (never the rest of the file, which can
//! hold tokens), ask `[y/N]` on the terminal, and only after the `y` build
//! the `accept::PersonConfirmed` that `skills::set` and `skills::undo` need.

use std::io::{self, BufRead, Write};
use std::path::Path;
use std::process::ExitCode;

use anyhow::Result;
use hippo_core::accept::{Action, PersonConfirmed};
use hippo_core::hooks::RowAgent;
use hippo_core::packs::escape;
use hippo_core::skills::{
    self, Check, Ctx, Installed, Override, ProfileSettings, Skill, SkillError, SkillValue, Source,
    Switch, Target, UndoStatus,
};
use serde_json::{json, Value};

#[derive(clap::Args)]
pub struct Args {
    /// Print one JSON object
    #[arg(long)]
    json: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(clap::Subcommand)]
pub enum Command {
    /// Turn a Claude Code personal skill on or off for a profile. For you, at a terminal: it shows the change and asks
    Set {
        /// The skill's name: its folder's name
        name: String,
        /// `on` removes the override; `off` writes `skillOverrides.<name>: "off"`
        #[arg(value_enum)]
        state: State,
        /// The agent: claude-code
        #[arg(long)]
        agent: String,
        /// The profile, as `hippo hooks status` names it (`default` is ~/.claude)
        #[arg(long, default_value = "default")]
        profile: String,
    },
    /// Put back the value the last `hippo skills set` replaced in a profile. For you, at a terminal: it shows the change and asks
    Undo {
        /// The agent: claude-code
        #[arg(long)]
        agent: String,
        /// The profile, as `hippo hooks status` names it (`default` is ~/.claude)
        #[arg(long, default_value = "default")]
        profile: String,
    },
}

#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    On,
    Off,
}

impl From<State> for SkillValue {
    fn from(state: State) -> SkillValue {
        match state {
            State::On => SkillValue::On,
            State::Off => SkillValue::Off,
        }
    }
}

pub fn run(args: Args) -> Result<ExitCode> {
    match args.command {
        None => {
            let ctx = Ctx::from_env();
            let installed = skills::installed(&ctx.dirs);
            let check = skills::check(&ctx.lookup);
            let text = if args.json {
                format!("{}\n", list_json(&installed, &check, &ctx))
            } else {
                list_text(&installed, &check, &ctx)
            };
            let mut out = io::stdout().lock();
            out.write_all(text.as_bytes())?;
            out.flush()?;
            Ok(ExitCode::SUCCESS)
        }
        Some(Command::Set {
            name,
            state,
            agent,
            profile,
        }) => Ok(refuse_or(set(&name, state.into(), &agent, &profile))),
        Some(Command::Undo { agent, profile }) => Ok(refuse_or(undo(&agent, &profile))),
    }
}

/// Exit 0 when the command did what was asked; else the line on stderr and
/// exit 1: a refusal, or a `n`.
fn refuse_or(result: std::result::Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(line) => {
            eprintln!("{line}");
            ExitCode::FAILURE
        }
    }
}

/// The agent named by `--agent`, as a target for `profile`. Only Claude
/// Code's switch is written; the others get their reason.
fn target(agent: &str, profile: &str) -> std::result::Result<Target, String> {
    let row = RowAgent::ALL
        .iter()
        .find(|a| a.as_str() == agent)
        .copied()
        .ok_or_else(|| {
            format!(
                "hippo: {} is not an agent hippo knows; use --agent claude-code",
                escape(agent)
            )
        })?;
    if row != RowAgent::ClaudeCode {
        return Err(SkillError::Unsupported(row).to_string());
    }
    Ok(Target::claude_code(profile))
}

/// `hippo skills set <name> on|off --agent claude-code`.
fn set(
    name: &str,
    value: SkillValue,
    agent: &str,
    profile: &str,
) -> std::result::Result<(), String> {
    // 1. The person check, before anything is read or shown.
    if let Some(why) = hippo_core::accept::person_refusal("hippo skills set") {
        return Err(why);
    }
    let target = target(agent, profile)?;
    let ctx = Ctx::from_env();
    // 2. One read of the file, the checks, and what is shown.
    let plan = match skills::plan_set(&ctx, &target, name, value) {
        Ok(plan) => plan,
        // Already as asked: nothing to write, nothing to ask.
        Err(e @ SkillError::Already { .. }) => {
            println!("{e}");
            return Ok(());
        }
        Err(e) => return Err(e.to_string()),
    };
    print!("{}{}", plan.shown, plan.question);
    // 3. Only `y` goes on; it writes the change it showed.
    if !said_yes() {
        return Err("nothing written".to_owned());
    }
    let proof = PersonConfirmed::terminal_yes(Action::SkillSet {
        agent: target.agent,
        profile: target.profile.clone(),
        name: plan.name.clone(),
        value,
    })?;
    let done = skills::set(&ctx, &target, &plan.name, value, &plan.expected, proof)
        .map_err(|e| e.to_string())?;
    println!(
        "{} is now {} for Claude Code ({}).",
        escape(&done.name),
        value_word(value),
        escape(&target.profile)
    );
    println!("{}", sessions_line(&target.profile));
    match done.undo {
        UndoStatus::Recorded => {}
        UndoStatus::Failed(why) => println!("written, but it can't be undone: {why}"),
    }
    if let Some(why) = done.log_error {
        eprintln!("hippo: written, but the write log could not be updated: {why}");
    }
    Ok(())
}

/// `hippo skills undo --agent claude-code`.
fn undo(agent: &str, profile: &str) -> std::result::Result<(), String> {
    if let Some(why) = hippo_core::accept::person_refusal("hippo skills undo") {
        return Err(why);
    }
    let target = target(agent, profile)?;
    let ctx = Ctx::from_env();
    let plan = skills::plan_undo(&ctx, &target).map_err(|e| e.to_string())?;
    print!("{}{}", plan.shown, plan.question);
    if !said_yes() {
        return Err("nothing undone".to_owned());
    }
    let proof = PersonConfirmed::terminal_yes(plan.action())?;
    let done = skills::undo(&ctx, &target, &plan.expected, proof).map_err(|e| e.to_string())?;
    println!(
        "put back skillOverrides.{} for Claude Code ({}).",
        escape(&done.name),
        escape(&target.profile)
    );
    println!("{}", sessions_line(&target.profile));
    if let Some(why) = done.log_error {
        eprintln!("hippo: undone, but the write log could not be updated: {why}");
    }
    Ok(())
}

fn value_word(value: SkillValue) -> &'static str {
    match value {
        SkillValue::On => "on",
        SkillValue::Off => "off",
    }
}

fn sessions_line(profile: &str) -> String {
    skills::SESSIONS_LINE.replace("{profile}", &escape(profile))
}

/// Reads the person's answer from the terminal: `y`, `Y` or `yes`, as
/// `hippo accept` takes it. Anything else, and the end of input, is no.
fn said_yes() -> bool {
    let _ = io::stdout().flush();
    let mut answer = String::new();
    if io::stdin().lock().read_line(&mut answer).is_err() {
        return false;
    }
    matches!(answer.trim(), "y" | "Y" | "yes")
}

// ---------------------------------------------------------------------------
// The list

/// What the list says about the switch of `skill` under `check`: the state,
/// and the reason it can't be changed here, when it can't.
struct Shown {
    /// `on`, `off`, `name-only`, `user-invocable-only`, `unknown` or `None`.
    state: Option<&'static str>,
    switch: bool,
    note: Option<String>,
}

const SKILLS_MENU: &str = "Change it in Claude Code's /skills menu";

fn shown(skill: &Skill, check: &Check, home: Option<&Path>) -> Shown {
    let read_only_why = || {
        check
            .why_read_only(home)
            .map(|why| format!("Read-only: {why}. Use /skills in Claude Code"))
    };
    match &skill.switch {
        Switch::On | Switch::Off => {
            let on = skill.switch == Switch::On;
            Shown {
                state: Some(if on { "on" } else { "off" }),
                switch: check.ready(),
                note: read_only_why(),
            }
        }
        Switch::Words(value) => Shown {
            state: Some(match value {
                Override::NameOnly => "name-only",
                Override::UserInvocableOnly => "user-invocable-only",
                _ => "unknown",
            }),
            switch: false,
            note: Some(SKILLS_MENU.to_owned()),
        },
        Switch::NameDiffers { frontmatter } => Shown {
            state: None,
            switch: false,
            note: Some(format!(
                "{SKILLS_MENU} (its name {} differs from its folder's)",
                escape(frontmatter)
            )),
        },
        Switch::Plugin { command } => Shown {
            state: None,
            switch: false,
            note: Some(format!(
                "Plugin skills have no switch; {command} turns the whole plugin off"
            )),
        },
        Switch::Unavailable(why) => Shown {
            state: None,
            switch: false,
            note: Some(escape(why)),
        },
    }
}

fn comes_from(skill: &Skill) -> String {
    match &skill.source {
        Source::Personal => "your skills folder".to_owned(),
        Source::Plugin { plugin } => format!("plugin {plugin}"),
        Source::CodexUser => "~/.agents/skills".to_owned(),
    }
}

fn source_word(source: &Source) -> &'static str {
    match source {
        Source::Personal => "personal",
        Source::Plugin { .. } => "plugin",
        Source::CodexUser => "codex",
    }
}

fn skill_json(skill: &Skill, check: &Check, home: Option<&Path>) -> Value {
    let s = shown(skill, check, home);
    let plugin = match &skill.source {
        Source::Plugin { plugin } => Some(plugin.as_str()),
        _ => None,
    };
    let command = match &skill.switch {
        Switch::Plugin { command } => Some(command.as_str()),
        _ => None,
    };
    json!({
        "name": skill.name,
        "folder": skill.folder,
        "description": skill.description,
        "source": source_word(&skill.source),
        "plugin": plugin,
        "path": skill.path,
        "comes_from": skill.comes_from,
        "state": s.state,
        "switch": s.switch,
        "note": s.note,
        "command": command,
    })
}

/// `hippo skills --json`: the `claude` that was checked, each Claude Code
/// profile with its skills, and Codex's.
fn list_json(installed: &Installed, check: &Check, ctx: &Ctx) -> Value {
    let home = ctx.dirs.user_home.as_deref();
    let (kind, version, path, why) = match check {
        Check::Ready { path, version } => ("ready", Some(version), Some(path), None),
        Check::TooOld { path, version } => ("too-old", Some(version), Some(path), None),
        Check::NotFound => ("not-found", None, None, None),
        Check::Failed { path, .. } => ("failed", None, Some(path), None::<String>),
    };
    let why = why.or_else(|| check.why_read_only(home));
    let profiles: Vec<Value> = installed
        .claude_code
        .iter()
        .map(|p| {
            let (state, state_why) = match &p.state {
                ProfileSettings::Absent => ("absent", None),
                ProfileSettings::Read => ("read", None),
                ProfileSettings::Unusable(why) => ("unusable", Some(why.as_str())),
            };
            json!({
                "profile": p.name,
                "dir": p.dir,
                "settings": p.settings,
                "settings_state": state,
                "settings_why": state_why,
                "skills": p.skills.iter().map(|s| skill_json(s, check, home)).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({
        "claude_code": {
            "check": kind,
            "version": version.map(ToString::to_string),
            "path": path,
            "found": check.found(home),
            "read_only_why": why,
            "switch": check.ready(),
        },
        "profiles": profiles,
        "codex": installed.codex.iter().map(|s| skill_json(s, check, home)).collect::<Vec<_>>(),
    })
}

/// `hippo skills`: one block per Claude Code profile, then Codex's.
fn list_text(installed: &Installed, check: &Check, ctx: &Ctx) -> String {
    let home = ctx.dirs.user_home.as_deref();
    let mut out = String::new();
    match (check.found(home), check.why_read_only(home)) {
        (Some(found), None) => out.push_str(&format!("{found}\n")),
        (_, Some(why)) => out.push_str(&format!(
            "Skills are read-only: {why}. Use /skills in Claude Code.\n"
        )),
        _ => {}
    }
    for p in &installed.claude_code {
        out.push_str(&format!(
            "\nClaude Code ({}), {}\n",
            escape(&p.name),
            escape(&p.dir.display().to_string())
        ));
        if let ProfileSettings::Unusable(why) = &p.state {
            out.push_str(&format!(
                "  Read-only: {} {}\n",
                escape(&p.settings.display().to_string()),
                escape(why)
            ));
        }
        if p.skills.is_empty() {
            out.push_str("  no skills\n");
        }
        for s in &p.skills {
            out.push_str(&row(s, check, home));
        }
    }
    if !installed.codex.is_empty() {
        out.push_str("\nCodex, ~/.agents/skills\n");
        for s in &installed.codex {
            out.push_str(&row(s, check, home));
        }
    }
    out
}

fn row(skill: &Skill, check: &Check, home: Option<&Path>) -> String {
    let s = shown(skill, check, home);
    let state = match (s.state, s.switch) {
        (Some(state), true) => state.to_owned(),
        (Some(state), false) => format!("{state} (read-only)"),
        (None, _) => "read-only".to_owned(),
    };
    let note = match (&s.note, s.switch) {
        (Some(note), _) => format!("  {note}"),
        _ => String::new(),
    };
    format!(
        "  {}\t{}\t{state}{note}\n",
        escape(&skill.name),
        escape(&comes_from(skill))
    )
}
