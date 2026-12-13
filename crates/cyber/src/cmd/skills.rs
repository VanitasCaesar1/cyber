use std::io::{self, BufRead, Write};
use std::path::Path;
use std::process::ExitCode;

use anyhow::Result;
use cyber_core::accept::{Action, PersonConfirmed};
use cyber_core::hooks::RowAgent;
use cyber_core::loadouts::{self, Resolved};
use cyber_core::packs::escape;
use cyber_core::skills::{
    self, Check, Ctx, Installed, Override, ProfileCost, ProfileSettings, Skill, SkillError,
    SkillValue, Source, Switch, Target, UndoStatus,
};
use serde_json::{json, Value};

#[derive(clap::Args)]
pub struct Args {
    #[arg(help = "Print one JSON object")]
    #[arg(long)]
    json: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(clap::Subcommand)]
pub enum Command {
    #[command(
        about = "Turn a Claude Code personal skill on or off for a profile. For you, at a terminal: it shows the change and asks"
    )]
    Set {
        #[arg(help = "The skill's name: its folder's name")]
        name: String,
        #[arg(help = "`on` removes the override; `off` writes `skillOverrides.<name>: \"off\"`")]
        #[arg(value_enum)]
        state: State,
        #[arg(help = "The agent: claude-code")]
        #[arg(long)]
        agent: String,
        #[arg(help = "The profile, as `cyber hooks status` names it (`default` is ~/.claude)")]
        #[arg(long, default_value = "default")]
        profile: String,
    },
    #[command(
        about = "Put back the value the last `cyber skills set` replaced in a profile. For you, at a terminal: it shows the change and asks"
    )]
    Undo {
        #[arg(help = "The agent: claude-code")]
        #[arg(long)]
        agent: String,
        #[arg(help = "The profile, as `cyber hooks status` names it (`default` is ~/.claude)")]
        #[arg(long, default_value = "default")]
        profile: String,
    },
    #[command(
        about = "The bytes of skill names and descriptions a session starts with in this folder, per Claude Code profile and for Codex, split into the skills Cyber can hide and the ones it can't"
    )]
    Cost {
        #[arg(help = "Also show the bytes this loadout would leave (`none` for no loadout)")]
        #[arg(long)]
        loadout: Option<String>,
        #[arg(help = "Print one JSON object")]
        #[arg(long)]
        json: bool,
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
        Some(Command::Cost { loadout, json }) => Ok(refuse_or(cost(loadout.as_deref(), json))),
    }
}

fn cost(loadout: Option<&str>, json: bool) -> std::result::Result<(), String> {
    let ctx = Ctx::from_env();
    let folder = std::env::current_dir()
        .map_err(|e| format!("cyber: can't read the current folder ({e})"))?;
    let measured = skills::cost(&ctx.dirs, &folder);
    let mut rows = Vec::new();
    for profile in &measured.profiles {
        let resolved = match loadout {
            Some(name) => {
                loadouts::selected(&ctx.home, name, profile).map_err(|e| format!("cyber: {e}"))?
            }
            None => None,
        };
        rows.push((profile, resolved));
    }
    let text = if json {
        format!("{}\n", cost_json(&rows, &measured))
    } else {
        cost_text(&rows, &measured)
    };
    let mut out = io::stdout().lock();
    out.write_all(text.as_bytes())
        .and_then(|()| out.flush())
        .map_err(|e| format!("cyber: can't write the output ({e})"))
}

type CostRow<'a> = (&'a ProfileCost, Option<Resolved>);

fn cost_json(rows: &[CostRow], measured: &skills::Cost) -> Value {
    let profiles: Vec<Value> = rows
        .iter()
        .map(|(p, resolved)| {
            json!({
                "agent": p.agent.as_str(),
                "profile": p.profile,
                "skills": p.skill_count(),
                "bytes": p.bytes(),
                "hideable_bytes": p.hideable_bytes(),
                "visible": p.visible().iter().map(|b| json!({
                    "why": b.why.word(),
                    "skills": b.skills,
                    "bytes": b.bytes,
                })).collect::<Vec<_>>(),
                "loadout": resolved.as_ref().map(|r| json!({
                    "name": r.loadout,
                    "bytes_after": r.bytes_after,
                })),
            })
        })
        .collect();
    json!({"v": 1, "profiles": profiles, "not_counted": measured.not_counted})
}

fn cost_text(rows: &[CostRow], measured: &skills::Cost) -> String {
    let mut out = String::new();
    if rows.is_empty() {
        out.push_str("no skills found for Claude Code or Codex\n");
    }
    for (p, resolved) in rows {
        let who = match p.agent {
            RowAgent::Codex => "Codex".to_owned(),
            _ => format!("Claude Code ({})", escape(&p.profile)),
        };
        out.push_str(&format!(
            "{who}: {} skills, {} bytes\n",
            p.skill_count(),
            p.bytes()
        ));
        let hideable = p.hideable_bytes();
        let visible = p.visible();
        out.push_str(&format!(
            "  Cyber can hide: {} bytes\n  Cyber can't hide: {} bytes\n",
            hideable,
            p.bytes() - hideable
        ));
        for b in &visible {
            out.push_str(&format!(
                "    {}: {} skills, {} bytes\n",
                b.why.word(),
                b.skills,
                b.bytes
            ));
        }
        if let Some(r) = resolved {
            let removed = r.bytes_before - r.bytes_after;
            let share = (removed * 100).checked_div(r.bytes_before).unwrap_or(0);
            out.push_str(&format!(
                "  with loadout {}: {} bytes, {removed} fewer ({share}%)\n",
                escape(&r.loadout),
                r.bytes_after
            ));
        }
    }
    out.push_str(
        "\nBytes are the name and description of each skill, counted from its SKILL.md before any cut the host makes. A skill switched off in its profile isn't counted.\n",
    );
    for line in &measured.not_counted {
        out.push_str(&format!("Not counted: {line}.\n"));
    }
    out
}

fn refuse_or(result: std::result::Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(line) => {
            eprintln!("{line}");
            ExitCode::FAILURE
        }
    }
}

fn target(agent: &str, profile: &str) -> std::result::Result<Target, String> {
    let row = RowAgent::ALL
        .iter()
        .find(|a| a.as_str() == agent)
        .copied()
        .ok_or_else(|| {
            format!(
                "cyber: {} is not an agent cyber knows; use --agent claude-code",
                escape(agent)
            )
        })?;
    if row != RowAgent::ClaudeCode {
        return Err(SkillError::Unsupported(row).to_string());
    }
    Ok(Target::claude_code(profile))
}

fn set(
    name: &str,
    value: SkillValue,
    agent: &str,
    profile: &str,
) -> std::result::Result<(), String> {
    if let Some(why) = cyber_core::accept::person_refusal("cyber skills set") {
        return Err(why);
    }
    let target = target(agent, profile)?;
    let ctx = Ctx::from_env();
    let plan = match skills::plan_set(&ctx, &target, name, value) {
        Ok(plan) => plan,
        Err(e @ SkillError::Already { .. }) => {
            println!("{e}");
            return Ok(());
        }
        Err(e) => return Err(e.to_string()),
    };
    print!("{}{}", plan.shown, plan.question);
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
        eprintln!("cyber: written, but the write log could not be updated: {why}");
    }
    Ok(())
}

fn undo(agent: &str, profile: &str) -> std::result::Result<(), String> {
    if let Some(why) = cyber_core::accept::person_refusal("cyber skills undo") {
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
        eprintln!("cyber: undone, but the write log could not be updated: {why}");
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

fn said_yes() -> bool {
    let _ = io::stdout().flush();
    let mut answer = String::new();
    if io::stdin().lock().read_line(&mut answer).is_err() {
        return false;
    }
    matches!(answer.trim(), "y" | "Y" | "yes")
}

struct Shown {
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
        Source::CodexUser => "~/.agents/skills or $CODEX_HOME/skills".to_owned(),
        Source::CodexPlugin { plugin } => format!("Codex plugin {plugin}"),
        Source::Project => "this folder's .claude/skills".to_owned(),
        Source::CodexProject => "this folder's .agents/skills".to_owned(),
        Source::CodexSystem => "Codex's system skills".to_owned(),
    }
}

fn source_word(source: &Source) -> &'static str {
    match source {
        Source::Personal => "personal",
        Source::Plugin { .. } => "plugin",
        Source::CodexUser => "codex",
        Source::CodexPlugin { .. } => "codex-plugin",
        Source::Project => "project",
        Source::CodexProject => "codex-project",
        Source::CodexSystem => "codex-system",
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
        out.push_str("\nCodex\n");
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
