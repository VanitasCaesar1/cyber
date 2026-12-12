use std::io::{self, Write};
use std::process::ExitCode;

use anyhow::Result;
use cyber_core::hooks::{self, RowAgent};
use cyber_core::loadouts::{self, Listed, Listing, Resolved};
use cyber_core::packs::escape;
use cyber_core::skills::{self, Cost, Ctx, ProfileCost, CODEX_PROFILE};
use serde_json::{json, Value};

#[derive(clap::Subcommand)]
pub enum Command {
    #[command(about = "List your loadouts and instincts, each with any problem")]
    List {
        #[arg(help = "Print one JSON object")]
        #[arg(long)]
        json: bool,
    },
    #[command(
        about = "Show the skills a loadout keeps and hides for an agent, the ones that stay visible and why, the bytes before and after, and the command a launcher would run"
    )]
    Show {
        #[arg(help = "The loadout's name: its file's name in loadouts/")]
        name: String,
        #[arg(help = "The agent to resolve it for")]
        #[arg(long, value_enum, default_value = "claude")]
        agent: AgentArg,
        #[arg(
            help = "The Claude Code profile, as `cyber hooks status` names it (default: the one in CLAUDE_CONFIG_DIR, else `default`)"
        )]
        #[arg(long)]
        profile: Option<String>,
        #[arg(help = "Print one JSON object")]
        #[arg(long)]
        json: bool,
    },
    #[command(
        about = "Read a session's transcript and compare the skills it listed with its loadout's list: exit 0 on a match, 1 on a mismatch, 2 when the listing can't be read"
    )]
    Check {
        #[arg(help = "The session's id, or the start of it (cyber fleet lists today's sessions)")]
        session: String,
        #[arg(help = "Print one JSON object")]
        #[arg(long)]
        json: bool,
    },
}

#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentArg {
    #[value(alias = "claude-code")]
    Claude,
    Codex,
}

impl AgentArg {
    fn word(self) -> &'static str {
        match self {
            AgentArg::Claude => "claude",
            AgentArg::Codex => "codex",
        }
    }
}

pub fn run(command: Command) -> Result<ExitCode> {
    if let Command::Check { session, json } = command {
        return Ok(check(&session, json));
    }
    let result = match command {
        Command::List { json } => list(json),
        Command::Show {
            name,
            agent,
            profile,
            json,
        } => show(&name, agent, profile.as_deref(), json),
        Command::Check { .. } => Ok(()),
    };
    match result {
        Ok(()) => Ok(ExitCode::SUCCESS),
        Err(line) => {
            eprintln!("{line}");
            Ok(ExitCode::FAILURE)
        }
    }
}

fn print(text: &str) -> std::result::Result<(), String> {
    let mut out = io::stdout().lock();
    out.write_all(text.as_bytes())
        .and_then(|()| out.flush())
        .map_err(|e| format!("cyber: can't write the output ({e})"))
}

fn list(json: bool) -> std::result::Result<(), String> {
    let ctx = Ctx::from_env();
    let listing = loadouts::list(&ctx.home);
    if json {
        print(&format!("{}\n", list_json(&listing)))
    } else {
        print(&list_text(&listing, &ctx.home))
    }
}

fn listed_json(found: &[Listed]) -> Vec<Value> {
    found
        .iter()
        .map(|l| {
            json!({
                "name": l.name,
                "path": l.path,
                "problem": l.problem,
            })
        })
        .collect()
}

fn list_json(listing: &Listing) -> Value {
    json!({
        "v": 1,
        "loadouts": listed_json(&listing.loadouts),
        "instincts": listed_json(&listing.instincts),
    })
}

fn list_text(listing: &Listing, home: &std::path::Path) -> String {
    if listing.is_empty() {
        return format!(
            "no loadouts or instincts yet. Write loadouts/<name>.toml and instincts/<name>.toml in {}\n",
            escape(&home.display().to_string())
        );
    }
    let mut out = String::new();
    let width = listing
        .loadouts
        .iter()
        .chain(&listing.instincts)
        .map(|l| escape(&l.name).chars().count())
        .max()
        .unwrap_or(0);
    section(&mut out, "Loadouts", "instincts", &listing.loadouts, width);
    section(&mut out, "Instincts", "skills", &listing.instincts, width);
    out
}

fn section(out: &mut String, title: &str, members: &str, found: &[Listed], width: usize) {
    if found.is_empty() {
        return;
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str(&format!("{title} ({})\n", found.len()));
    for l in found {
        let note = match (&l.problem, &l.description) {
            (Some(_), _) => "has a problem".to_owned(),
            (None, Some(d)) => one_line(d),
            (None, None) => String::new(),
        };
        out.push_str(&format!(
            "  {:width$}  {note}\n",
            escape(&l.name),
            width = width
        ));
        match &l.problem {
            Some(problem) => out.push_str(&format!("    problem: {problem}\n")),
            None if l.members.is_empty() => out.push_str(&format!("    no {members}\n")),
            None => out.push_str(&format!(
                "    {members}: {}\n",
                l.members
                    .iter()
                    .map(|m| escape(m))
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        }
    }
}

fn one_line(text: &str) -> String {
    escape(&text.split_whitespace().collect::<Vec<_>>().join(" "))
}

pub(super) fn pick(
    measured: &Cost,
    ctx: &Ctx,
    agent: AgentArg,
    profile: Option<&str>,
) -> std::result::Result<ProfileCost, String> {
    match agent {
        AgentArg::Codex => {
            if let Some(profile) = profile.filter(|p| *p != CODEX_PROFILE) {
                return Err(format!(
                    "Codex has no profiles; {} is not one (leave --profile out)",
                    escape(profile)
                ));
            }
            Ok(measured
                .profiles
                .iter()
                .find(|p| p.agent == RowAgent::Codex)
                .cloned()
                .unwrap_or_else(|| ProfileCost {
                    agent: RowAgent::Codex,
                    profile: CODEX_PROFILE.to_owned(),
                    skills: Vec::new(),
                }))
        }
        AgentArg::Claude => {
            let wanted = match profile {
                Some(p) => p.to_owned(),
                None => ctx
                    .dirs
                    .claude_config_dir
                    .as_deref()
                    .map_or_else(|| "default".to_owned(), hooks::profile_name),
            };
            let claude: Vec<&ProfileCost> = measured
                .profiles
                .iter()
                .filter(|p| p.agent == RowAgent::ClaudeCode)
                .collect();
            match claude.iter().find(|p| p.profile == wanted) {
                Some(found) => Ok((*found).clone()),
                None if claude.is_empty() => Err(format!(
                    "no Claude Code profile named {}; no Claude Code profile was found",
                    escape(&wanted)
                )),
                None => Err(format!(
                    "no Claude Code profile named {}; profiles: {}",
                    escape(&wanted),
                    claude
                        .iter()
                        .map(|p| escape(&p.profile))
                        .collect::<Vec<_>>()
                        .join(", ")
                )),
            }
        }
    }
}

fn show(
    name: &str,
    agent: AgentArg,
    profile: Option<&str>,
    json: bool,
) -> std::result::Result<(), String> {
    let ctx = Ctx::from_env();
    let folder = std::env::current_dir()
        .map_err(|e| format!("cyber: can't read the current folder ({e})"))?;
    let measured = skills::cost(&ctx.dirs, &folder);
    let row = pick(&measured, &ctx, agent, profile).map_err(|e| format!("cyber: {e}"))?;
    let resolved = loadouts::resolve(&ctx.home, name, &row).map_err(|e| format!("cyber: {e}"))?;
    let command = loadouts::launch_args(&resolved, &row);
    if json {
        print(&format!("{}\n", show_json(&resolved, &command)))
    } else {
        let description = loadouts::read_loadout(&ctx.home, name)
            .ok()
            .and_then(|l| l.description);
        print(&show_text(&resolved, &command, agent, description))
    }
}

fn show_json(r: &Resolved, command: &std::result::Result<Vec<String>, String>) -> Value {
    json!({
        "v": 1,
        "loadout": r.loadout,
        "agent": r.agent.as_str(),
        "profile": r.profile,
        "hash": r.hash,
        "on": r.on,
        "hidden": r.hidden,
        "visible": r.visible.iter().map(|(name, why)| json!({
            "name": name,
            "why": why.word(),
        })).collect::<Vec<_>>(),
        "missing": r.missing,
        "bytes_before": r.bytes_before,
        "bytes_after": r.bytes_after,
        "command": command.as_ref().cloned().unwrap_or_default(),
        "command_problem": command.as_ref().err(),
    })
}

fn who(r: &Resolved) -> String {
    match r.agent {
        RowAgent::Codex => "Codex".to_owned(),
        _ => format!("Claude Code ({})", escape(&r.profile)),
    }
}

pub(super) fn visible_summary(r: &Resolved) -> String {
    let mut counts: Vec<(&'static str, usize)> = Vec::new();
    for (_, why) in &r.visible {
        match counts.iter_mut().find(|(word, _)| *word == why.word()) {
            Some((_, n)) => *n += 1,
            None => counts.push((why.word(), 1)),
        }
    }
    if counts.is_empty() {
        return "nothing visible".to_owned();
    }
    let parts: Vec<String> = counts.iter().map(|(w, n)| format!("{w}: {n}")).collect();
    format!("{} visible ({})", r.visible.len(), parts.join(", "))
}

fn show_text(
    r: &Resolved,
    command: &std::result::Result<Vec<String>, String>,
    agent: AgentArg,
    description: Option<String>,
) -> String {
    let mut out = format!(
        "{} for {}: {} skills on, {} hidden, {}\n",
        escape(&r.loadout),
        who(r),
        r.on.len(),
        r.hidden.len(),
        visible_summary(r)
    );
    if let Some(description) = description {
        out.push_str(&format!("{}\n", one_line(&description)));
    }
    out.push('\n');
    names(&mut out, "On", &r.on);
    names(&mut out, "Hidden", &r.hidden);
    if !r.visible.is_empty() {
        out.push_str(&format!(
            "Visible, which Cyber can't hide ({}); naming one in an instinct changes nothing:\n",
            r.visible.len()
        ));
        for (name, why) in &r.visible {
            out.push_str(&format!("  {}  {}\n", escape(name), why.word()));
        }
    }
    names(&mut out, &format!("Not on {}", agent.word()), &r.missing);
    let removed = r.bytes_before - r.bytes_after;
    let share = (removed * 100).checked_div(r.bytes_before).unwrap_or(0);
    out.push_str(&format!(
        "\nBytes: {} before, {} after, {removed} fewer ({share}%)\n",
        r.bytes_before, r.bytes_after
    ));
    match command {
        Ok(args) => out.push_str(&format!(
            "Command: {}\n",
            args.iter().map(|a| quote(a)).collect::<Vec<_>>().join(" ")
        )),
        Err(why) => out.push_str(&format!("Command: none, {why}\n")),
    }
    out.push_str(&format!(
        "Hash: {}\n",
        r.hash.chars().take(12).collect::<String>()
    ));
    out
}

fn names(out: &mut String, title: &str, found: &[String]) {
    if found.is_empty() {
        return;
    }
    out.push_str(&format!("{title} ({}):\n", found.len()));
    let mut line = String::from(" ");
    for (i, name) in found.iter().enumerate() {
        let word = format!(
            " {}{}",
            escape(name),
            if i + 1 < found.len() { "," } else { "" }
        );
        if line.chars().count() + word.chars().count() > 78 && line.trim() != "" {
            out.push_str(&line);
            out.push('\n');
            line = String::from(" ");
        }
        line.push_str(&word);
    }
    out.push_str(&line);
    out.push('\n');
}

fn quote(arg: &str) -> String {
    let plain = !arg.is_empty()
        && arg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./=:@%+,".contains(c));
    if plain {
        arg.to_owned()
    } else {
        format!("'{}'", escape(arg).replace('\'', "'\\''"))
    }
}

fn check(session: &str, json: bool) -> ExitCode {
    match checked(session, json) {
        Ok(code) => code,
        Err(line) => {
            eprintln!("{line}");
            ExitCode::from(2)
        }
    }
}

fn checked(session: &str, json: bool) -> std::result::Result<ExitCode, String> {
    let ctx = Ctx::from_env();
    let config = cyber_core::config::Config::load().map_err(|e| format!("cyber: {e}"))?;
    let index = cyber_core::index::Index::open(&config.home, false)
        .map_err(|e| format!("cyber: can't open the index ({e})"))?;
    let id = super::resolve_session(&index, session).map_err(|e| format!("cyber: {e}"))?;
    let (tool, transcript) = index
        .source(&id)
        .map_err(|e| format!("cyber: {e}"))?
        .ok_or_else(|| format!("cyber: {} is not in the index", escape(&id)))?;
    let turns = index
        .turns_for_session(&id)
        .map_err(|e| format!("cyber: {e}"))?;
    let logged = loadouts::session_loadout(&config.home, &id, &turns).ok_or_else(|| {
        format!(
            "cyber: the hook log has no loadout for session {}; it started without one, or before the launcher logged it",
            escape(&id)
        )
    })?;
    let agent = match tool.as_str() {
        "claude-code" => RowAgent::ClaudeCode,
        "codex" => RowAgent::Codex,
        other => {
            return Err(format!(
                "cyber: loadouts hide skills in Claude Code and Codex, not {}",
                escape(other)
            ))
        }
    };
    let origin = cyber_core::session_meta::origin(&id, &tool, &transcript);
    let folder = origin
        .cwd
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_default();
    let measured = skills::cost(&ctx.dirs, &folder);
    let (arg, profile) = match agent {
        RowAgent::Codex => (AgentArg::Codex, None),
        _ => (
            AgentArg::Claude,
            Some(
                hooks::claude_profile_dir(&transcript)
                    .map(|d| hooks::profile_name(&d))
                    .unwrap_or_else(|| "default".to_owned()),
            ),
        ),
    };
    let row = pick(&measured, &ctx, arg, profile.as_deref()).map_err(|e| format!("cyber: {e}"))?;
    let resolved =
        loadouts::resolve(&ctx.home, &logged.loadout, &row).map_err(|e| format!("cyber: {e}"))?;
    let changed = resolved.hash != logged.hash;
    let listed = match loadouts::listing(agent, &transcript) {
        Ok(listed) => listed,
        Err(why) => {
            let unread = json!({
                "v": 1,
                "session": id,
                "agent": agent.as_str(),
                "loadout": logged.loadout,
                "expected_hash": resolved.hash,
                "listed": Vec::<String>::new(),
                "unexpected": Vec::<String>::new(),
                "absent": Vec::<String>::new(),
                "result": loadouts::Outcome::Unreadable.as_str(),
            });
            if json {
                print(&format!("{unread}\n"))?;
            }
            return Err(format!("cyber: {why}; nothing was compared"));
        }
    };
    let found = loadouts::compare(&resolved, listed);
    if json {
        print(&format!(
            "{}\n",
            json!({
                "v": 1,
                "session": id,
                "agent": agent.as_str(),
                "loadout": logged.loadout,
                "expected_hash": resolved.hash,
                "listed": found.listed,
                "unexpected": found.unexpected,
                "absent": found.absent,
                "result": found.result.as_str(),
            })
        ))?;
        if changed {
            eprintln!("{}", changed_line(&logged.hash, &resolved.hash));
        }
    } else {
        print(&check_text(&id, agent, &logged, &resolved, &found, changed))?;
    }
    Ok(match found.result {
        loadouts::Outcome::Pass => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    })
}

fn changed_line(logged: &str, today: &str) -> String {
    format!(
        "cyber: the loadout's files or the skills changed since this session (logged {}, today {}); compared with today's list",
        logged.chars().take(12).collect::<String>(),
        today.chars().take(12).collect::<String>()
    )
}

fn check_text(
    id: &str,
    agent: RowAgent,
    logged: &loadouts::Launched,
    resolved: &Resolved,
    found: &loadouts::Checked,
    changed: bool,
) -> String {
    let mut out = format!(
        "session {} ({}), loadout {} ({})\n",
        escape(id),
        agent.as_str(),
        escape(&logged.loadout),
        logged.via.as_str()
    );
    if changed {
        out.push_str(&format!("{}\n", changed_line(&logged.hash, &resolved.hash)));
    }
    out.push_str(&format!(
        "result: {}\nlisted {} skills; the loadout keeps {} and hides {}\n",
        found.result.as_str(),
        found.listed.len(),
        resolved.on.len(),
        resolved.hidden.len()
    ));
    names(
        &mut out,
        "Listed but hidden by the loadout",
        &found.unexpected,
    );
    names(
        &mut out,
        "Kept by the loadout but not listed",
        &found.absent,
    );
    out
}
