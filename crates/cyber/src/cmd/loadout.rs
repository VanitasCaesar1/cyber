use std::io::{self, BufRead, Write};
use std::path::Path;
use std::process::ExitCode;

use anyhow::Result;
use cyber_core::accept::{person_refusal, Action, PersonConfirmed};
use cyber_core::hooks::{self, RowAgent};
use cyber_core::loadouts::first_party::embedded;
use cyber_core::loadouts::install::{self, CatalogEntry};
use cyber_core::loadouts::{self, Kind, Listed, Listing, Resolved};
use cyber_core::packs::escape;
use cyber_core::skills::{
    self, Cost, Ctx, ManyRequest, ProfileCost, SetManyPlan, Target, Why, CODEX_PROFILE,
};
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
        about = "Switch a Claude Code profile's personal skills outside a loadout off, for apps that start the agent themselves, or put them back with --undo. For you, at a terminal: it lists the change and asks"
    )]
    Apply {
        #[arg(help = "The loadout's name: its file's name in loadouts/")]
        #[arg(required_unless_present = "undo", conflicts_with = "undo")]
        name: Option<String>,
        #[arg(help = "The profile, as `cyber hooks status` names it (`default` is ~/.claude)")]
        #[arg(long)]
        profile: String,
        #[arg(help = "Put each skill back as it was before the loadout was applied")]
        #[arg(long)]
        undo: bool,
    },
    #[command(about = "Remove an installed first-party loadout (for you, at a terminal)")]
    Remove {
        #[arg(help = "The installed loadout's name (cyber loadout list shows them)")]
        name: String,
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
        Command::Apply {
            name,
            profile,
            undo,
        } => match (undo, name) {
            (true, _) => undo_applied(&profile),
            (false, Some(name)) => apply(&name, &profile),
            (false, None) => Err("cyber: name a loadout to apply".to_owned()),
        },
        Command::Remove { name } => remove(&name),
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
    let index = install::built_in_index(embedded()).map_err(|why| {
        format!(
            "cyber: this build's loadout index does not read ({})",
            escape(&why)
        )
    })?;
    let catalog = install::catalog(&ctx.home, &index);
    if json {
        print(&format!("{}\n", list_json(&listing, &catalog, &ctx.home)))
    } else {
        print(&list_text(&listing, &catalog, &ctx.home))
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

fn installed_json(entry: &CatalogEntry) -> Value {
    match entry.installed.as_ref().and_then(|i| i.origin.as_ref()) {
        Some(origin) => json!({"hash": origin.pack_hash, "version": origin.version}),
        None => Value::Null,
    }
}

fn catalog_json(catalog: &[CatalogEntry], home: &Path) -> Vec<Value> {
    catalog
        .iter()
        .map(|e| {
            json!({
                "name": e.name,
                "path": e.installed.as_ref().map(|_| install::loadout_dir(home, &e.name)),
                "problem": e.installed.as_ref().and_then(|i| i.health.line(&e.name)),
                "state": if e.installed.is_some() { "installed" } else { "available" },
                "installed": installed_json(e),
                "description": e.listing.as_ref().map(|l| &l.description),
                "skills": e.listing.as_ref().map(|l| l.skills),
                "bytes": e.listing.as_ref().map(|l| l.bytes),
                "agents": e.listing.as_ref().map(|l| &l.agents),
                "reviewed": e.listing.as_ref().map(|l| &l.reviewed),
            })
        })
        .collect()
}

fn list_json(listing: &Listing, catalog: &[CatalogEntry], home: &Path) -> Value {
    let mut loadouts = listed_json(&listing.loadouts);
    for entry in &mut loadouts {
        entry["installed"] = Value::Null;
    }
    loadouts.extend(catalog_json(catalog, home));
    json!({
        "v": 1,
        "loadouts": loadouts,
        "instincts": listed_json(&listing.instincts),
    })
}

fn list_text(listing: &Listing, catalog: &[CatalogEntry], home: &Path) -> String {
    if listing.is_empty() && catalog.is_empty() {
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
        .chain(catalog.iter().map(|e| escape(&e.name).chars().count()))
        .max()
        .unwrap_or(0);
    section(&mut out, "Loadouts", "instincts", &listing.loadouts, width);
    catalog_section(&mut out, catalog, width);
    section(&mut out, "Instincts", "skills", &listing.instincts, width);
    out
}

fn catalog_section(out: &mut String, catalog: &[CatalogEntry], width: usize) {
    if catalog.is_empty() {
        return;
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str(&format!("First-party loadouts ({})\n", catalog.len()));
    for e in catalog {
        let state = if e.installed.is_some() {
            "installed"
        } else {
            "available"
        };
        let description = e
            .listing
            .as_ref()
            .map(|l| one_line(&l.description))
            .unwrap_or_default();
        out.push_str(&format!(
            "  {:width$}  {state:9}  {description}\n",
            escape(&e.name),
            width = width
        ));
        if let Some(l) = &e.listing {
            out.push_str(&format!(
                "    {} skills, {} bytes of names and descriptions, {}, reviewed {}\n",
                l.skills,
                l.bytes,
                l.agents
                    .iter()
                    .map(|a| escape(a))
                    .collect::<Vec<_>>()
                    .join(", "),
                escape(&l.reviewed)
            ));
        }
        if let Some(line) = e.installed.as_ref().and_then(|i| i.health.line(&e.name)) {
            out.push_str(&format!("    problem: {line}\n"));
        }
    }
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
    let personal =
        std::fs::symlink_metadata(loadouts::path(&ctx.home, Kind::Loadout, name)).is_ok();
    if !personal {
        if let Some(done) = show_installed(&ctx.home, name, json) {
            return done;
        }
    }
    let folder = std::env::current_dir()
        .map_err(|e| format!("cyber: can't read the current folder ({e})"))?;
    let measured = skills::cost(&ctx.dirs, &folder);
    let row = pick(&measured, &ctx, agent, profile).map_err(|e| format!("cyber: {e}"))?;
    let resolved = loadouts::resolve(&ctx.home, name, &row).map_err(|e| format!("cyber: {e}"))?;
    let command = loadouts::launch_args(&resolved, &row);
    if json {
        let installed = installed_of(&ctx.home, name);
        print(&format!("{}\n", show_json(&resolved, &command, installed)))
    } else {
        let description = loadouts::read_loadout(&ctx.home, name)
            .ok()
            .and_then(|l| l.description);
        print(&show_text(&resolved, &command, agent, description))
    }
}

fn installed_of(home: &Path, name: &str) -> Value {
    match install::read_origin(&install::loadout_dir(home, name)) {
        Ok(origin) => json!({"hash": origin.pack_hash, "version": origin.version}),
        Err(_) => Value::Null,
    }
}

fn show_installed(home: &Path, name: &str, json: bool) -> Option<std::result::Result<(), String>> {
    let index = match install::built_in_index(embedded()) {
        Ok(index) => index,
        Err(why) => {
            return Some(Err(format!(
                "cyber: this build's loadout index does not read ({})",
                escape(&why)
            )))
        }
    };
    if !install::names(home).iter().any(|n| n == name) {
        return index.listing(name).map(|_| {
            Err(format!(
                "cyber: {} is a first-party loadout that is not installed; cyber add {} installs it",
                escape(name),
                escape(name)
            ))
        });
    }
    let info = install::inspect(home, name, &index);
    let view = install::view(home, name);
    let listing = index.listing(name);
    let installed = match info.origin.as_ref() {
        Some(origin) => json!({"hash": origin.pack_hash, "version": origin.version}),
        None => Value::Null,
    };
    let problem = info.health.line(name);
    if json {
        let (description, instincts) = match &view {
            Ok(v) => (
                v.description.clone(),
                v.instincts
                    .iter()
                    .map(|(n, skills)| json!({"name": n, "skills": skills}))
                    .collect::<Vec<_>>(),
            ),
            Err(_) => (None, Vec::new()),
        };
        let skills: usize = instincts
            .iter()
            .map(|i| i["skills"].as_array().map_or(0, Vec::len))
            .sum();
        return Some(print(&format!(
            "{}\n",
            json!({
                "v": 1,
                "loadout": name,
                "state": "installed",
                "installed": installed,
                "status": info.health.word(),
                "problem": problem,
                "description": description,
                "instincts": instincts,
                "skills": skills,
                "bytes": listing.map(|l| l.bytes),
                "agents": listing.map(|l| &l.agents),
                "reviewed": listing.map(|l| &l.reviewed),
            })
        )));
    }
    let mut out = format!(
        "{} (installed{}{})\n",
        escape(name),
        info.release()
            .map(|r| format!(", from cyber {}", escape(r)))
            .unwrap_or_default(),
        info.hash()
            .map(|h| format!(", hash {}", h.chars().take(12).collect::<String>()))
            .unwrap_or_default()
    );
    match &view {
        Ok(v) => {
            if let Some(description) = &v.description {
                out.push_str(&format!("{}\n", one_line(description)));
            }
            out.push_str(&format!("\nInstincts ({}):\n", v.instincts.len()));
            for (instinct, skills) in &v.instincts {
                out.push_str(&format!(
                    "  {}: {}\n",
                    escape(instinct),
                    skills
                        .iter()
                        .map(|s| escape(s))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            let total: usize = v.instincts.iter().map(|(_, s)| s.len()).sum();
            out.push_str(&format!("Skills: {total}\n"));
        }
        Err(why) => out.push_str(&format!("\nIts files can't be read: {why}\n")),
    }
    if let Some(l) = listing {
        out.push_str(&format!(
            "{} bytes of names and descriptions; {}; reviewed {}\n",
            l.bytes,
            l.agents
                .iter()
                .map(|a| escape(a))
                .collect::<Vec<_>>()
                .join(", "),
            escape(&l.reviewed)
        ));
    }
    match problem {
        Some(line) => out.push_str(&format!("Problem: {line}\n")),
        None => out.push_str("Status: the installed copy is the one this cyber carries\n"),
    }
    out.push_str("Only cyber claude can add an installed loadout's skills to a session.\n");
    Some(print(&out))
}

fn show_json(
    r: &Resolved,
    command: &std::result::Result<Vec<String>, String>,
    installed: Value,
) -> Value {
    json!({
        "v": 1,
        "loadout": r.loadout,
        "installed": installed,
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

fn said_yes() -> bool {
    let _ = io::stdout().flush();
    let mut answer = String::new();
    if io::stdin().lock().read_line(&mut answer).is_err() {
        return false;
    }
    matches!(answer.trim(), "y" | "Y" | "yes")
}

fn remove(name: &str) -> std::result::Result<(), String> {
    if let Some(why) = person_refusal("cyber loadout remove") {
        return Err(why);
    }
    let ctx = Ctx::from_env();
    if !install::names(&ctx.home).iter().any(|n| n == name) {
        return Err(format!(
            "cyber: no installed loadout named {}; cyber loadout list shows the installed ones",
            escape(name)
        ));
    }
    let what = install::read_origin(&install::loadout_dir(&ctx.home, name))
        .map(|o| format!(" (from cyber {})", escape(&o.version)))
        .unwrap_or_default();
    print!(
        "Remove the installed loadout {}{what}? Nothing else changes. [y/N] ",
        escape(name)
    );
    if !said_yes() {
        return Err("nothing removed".to_owned());
    }
    let proof = PersonConfirmed::terminal_yes(Action::LoadoutRemove {
        name: name.to_owned(),
    })?;
    let done = install::remove(&ctx.home, name, proof).map_err(|e| format!("cyber: {e}"))?;
    for line in &done.recovered {
        println!("{line}");
    }
    println!("removed installed/loadouts/{}/", escape(name));
    if let Some(why) = done.log_error {
        eprintln!("cyber: removed, but the write log could not be updated: {why}");
    }
    Ok(())
}

pub(super) struct Prepared {
    pub resolved: Resolved,
    pub request: ManyRequest,
    pub plan: SetManyPlan,
    pub cannot: Vec<(String, Why)>,
}

pub(super) fn prepare_apply(
    ctx: &Ctx,
    folder: &std::path::Path,
    name: &str,
    profile: &str,
) -> std::result::Result<Prepared, String> {
    if loadouts::source(&ctx.home, name) == loadouts::LoadoutSource::Installed {
        return Err(format!(
            "cyber: {} is installed, and only cyber claude can add its skills",
            escape(name)
        ));
    }
    let measured = skills::cost(&ctx.dirs, folder);
    let row =
        pick(&measured, ctx, AgentArg::Claude, Some(profile)).map_err(|e| format!("cyber: {e}"))?;
    let resolved = loadouts::resolve(&ctx.home, name, &row).map_err(|e| format!("cyber: {e}"))?;
    let request = ManyRequest {
        loadout: resolved.loadout.clone(),
        hash: resolved.hash.clone(),
        hidden: resolved.hidden.clone(),
    };
    let plan = skills::plan_set_many(ctx, &Target::claude_code(profile), &request)
        .map_err(|e| e.to_string())?;
    let cannot = resolved
        .visible
        .iter()
        .filter(|(_, why)| *why != Why::Project)
        .cloned()
        .collect();
    Ok(Prepared {
        resolved,
        request,
        plan,
        cannot,
    })
}

pub(super) fn apply_text(p: &Prepared) -> String {
    let r = &p.resolved;
    let plan = &p.plan;
    let mut out = format!(
        "Loadout {} for {}: {} skills stay on, {} to switch off\n\n",
        escape(&r.loadout),
        who(r),
        r.on.len(),
        plan.off.len()
    );
    if let Some(previous) = &plan.replaces {
        out.push_str(&format!(
            "Loadout {} is applied now. Applying {} puts back the skills only {} switched off, in the same write.\n",
            escape(previous),
            escape(&r.loadout),
            escape(previous)
        ));
        names(&mut out, "Put back", &plan.restored);
        names(
            &mut out,
            "Left as they are, because you changed them since",
            &plan.left_alone,
        );
        out.push('\n');
    }
    names(&mut out, "Switch off", &plan.off);
    names(&mut out, "Already off, left as they are", &plan.already_off);
    if !p.cannot.is_empty() {
        out.push_str(&format!(
            "Cyber can't switch these off, so they stay visible ({}):\n",
            p.cannot.len()
        ));
        for (name, why) in &p.cannot {
            out.push_str(&format!("  {}  {}\n", escape(name), why.word()));
        }
    }
    out.push_str("Project skills in a folder stay visible whatever the profile.\n\n");
    out.push_str(&plan.shown);
    out
}

fn apply(name: &str, profile: &str) -> std::result::Result<(), String> {
    if let Some(why) = person_refusal("cyber loadout apply") {
        return Err(why);
    }
    let ctx = Ctx::from_env();
    let folder = std::env::current_dir()
        .map_err(|e| format!("cyber: can't read the current folder ({e})"))?;
    let prepared = prepare_apply(&ctx, &folder, name, profile)?;
    print!("{}{}", apply_text(&prepared), prepared.plan.question);
    if !said_yes() {
        return Err("nothing written".to_owned());
    }
    let target = Target::claude_code(profile);
    let proof = PersonConfirmed::terminal_yes(Action::LoadoutApply {
        agent: target.agent,
        profile: target.profile.clone(),
        loadout: prepared.request.loadout.clone(),
        hash: prepared.request.hash.clone(),
    })?;
    let done = skills::set_many(
        &ctx,
        &target,
        &prepared.request,
        &prepared.plan.expected,
        proof,
    )
    .map_err(|e| e.to_string())?;
    println!(
        "loadout {} is applied in Claude Code ({}): {} skills switched off.",
        escape(&done.loadout),
        escape(&target.profile),
        done.off.len()
    );
    if !done.restored.is_empty() {
        println!(
            "put back {} skills the previous loadout had switched off.",
            done.restored.len()
        );
    }
    if !done.left_alone.is_empty() {
        let mut out = String::new();
        names(
            &mut out,
            "Left as you changed them since the previous loadout",
            &done.left_alone,
        );
        print!("{out}");
    }
    println!(
        "{}",
        skills::SESSIONS_LINE.replace("{profile}", &escape(&target.profile))
    );
    println!(
        "Undo with cyber loadout apply --undo --profile {}.",
        escape(&target.profile)
    );
    match done.undo {
        skills::UndoStatus::Recorded => {}
        skills::UndoStatus::Failed(why) => println!("written, but it can't be undone: {why}"),
    }
    if let Some(why) = done.log_error {
        eprintln!("cyber: written, but the write log could not be updated: {why}");
    }
    Ok(())
}

fn undo_applied(profile: &str) -> std::result::Result<(), String> {
    if let Some(why) = person_refusal("cyber loadout apply --undo") {
        return Err(why);
    }
    let ctx = Ctx::from_env();
    let target = Target::claude_code(profile);
    let plan = skills::plan_undo_loadout(&ctx, &target).map_err(|e| e.to_string())?;
    let mut shown = format!(
        "Loadout {} is applied in Claude Code ({}).\n\n",
        escape(&plan.record.loadout),
        escape(profile)
    );
    names(&mut shown, "Put back", &plan.restored);
    names(
        &mut shown,
        "Left as they are, because you changed them since",
        &plan.left_alone,
    );
    print!("{shown}\n{}{}", plan.shown, plan.question);
    if !said_yes() {
        return Err("nothing undone".to_owned());
    }
    let proof = PersonConfirmed::terminal_yes(plan.action())?;
    let done =
        skills::undo_loadout(&ctx, &target, &plan.expected, proof).map_err(|e| e.to_string())?;
    println!(
        "put back {} skills for Claude Code ({}); loadout {} is no longer applied.",
        done.restored.len(),
        escape(profile),
        escape(&done.loadout)
    );
    if !done.left_alone.is_empty() {
        let mut out = String::new();
        names(&mut out, "Left as you changed them since", &done.left_alone);
        print!("{out}");
    }
    println!(
        "{}",
        skills::SESSIONS_LINE.replace("{profile}", &escape(profile))
    );
    if let Some(why) = done.log_error {
        eprintln!("cyber: undone, but the write log could not be updated: {why}");
    }
    Ok(())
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

#[cfg(test)]
mod tests;
