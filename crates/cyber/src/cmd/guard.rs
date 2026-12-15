use super::visible;
use std::io::{self, Read as _, Write as _};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use cyber_core::accept::Fail;
use cyber_core::config::{self, Config, Workspace};
use cyber_core::fleet::managed::{self, Course, Gate, Mapped};
use cyber_core::guard::{self, Action, Decision};
use cyber_core::hooks::{self, GuardAgent};
use cyber_core::lessons;
use time::OffsetDateTime;

#[derive(clap::ValueEnum, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InstallAgent {
    #[value(help = "Every Claude Code account's settings.json")]
    #[default]
    Claude,
    #[value(help = "Gemini CLI's ~/.gemini/settings.json")]
    Gemini,
    #[value(help = "Codex's $CODEX_HOME/hooks.json")]
    Codex,
    #[value(help = "Cursor's ~/.cursor/hooks.json")]
    Cursor,
}

impl InstallAgent {
    fn agent(self) -> GuardAgent {
        match self {
            InstallAgent::Claude => GuardAgent::ClaudeCode,
            InstallAgent::Gemini => GuardAgent::Gemini,
            InstallAgent::Codex => GuardAgent::Codex,
            InstallAgent::Cursor => GuardAgent::Cursor,
        }
    }
}

#[derive(clap::Subcommand)]
pub enum Command {
    #[command(
        about = "Run as an agent's pre-tool hook: read one pending call as JSON on stdin and print the answer"
    )]
    Check {
        #[arg(help = "The agent whose payload and answer format to use")]
        #[arg(long, value_parser = guard::AGENTS)]
        agent: String,
        #[arg(
            help = "As a managed hook on a shared machine: answer only for a user in the node map, with that user's rules and home, and block when the node is broken"
        )]
        #[arg(long)]
        managed: bool,
    },
    #[command(
        about = "Count what the rules would have flagged in your indexed history, without acting"
    )]
    Test {
        #[arg(help = "How many days back")]
        #[arg(long, default_value_t = 30)]
        days: i64,
        #[arg(help = "Print one JSON object")]
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        pick: super::WorkspacePick,
    },
    #[command(
        about = "Add the guard to every Claude Code account (or Gemini CLI, Codex or Cursor); lists each file, writes with --yes"
    )]
    Install {
        #[arg(long, value_enum, default_value_t)]
        agent: InstallAgent,
        #[arg(long)]
        yes: bool,
    },
    #[command(
        about = "Remove the guard from every Claude Code account (or Gemini CLI, Codex or Cursor); writes with --yes"
    )]
    Uninstall {
        #[arg(long, value_enum, default_value_t)]
        agent: InstallAgent,
        #[arg(long)]
        yes: bool,
    },
    #[command(
        about = "Add an allow entry (host, origin, keychain service or credential path) to your machine rules, or the team's note with --note; writes with --yes, and waits for cyber accept"
    )]
    Allow {
        #[arg(
            help = "host (for remote-script), origin (for fresh-clone-exec), keychain or path (for credential-read)"
        )]
        #[arg(value_parser = ["host", "origin", "keychain", "path"])]
        what: String,
        #[arg(
            help = "The host with an optional path prefix, the clone origin, the keychain service, or a path glob (~ for home)"
        )]
        value: String,
        #[arg(
            help = "Write to the workspace's guard note instead of $CYBER_HOME/guard/machine.toml"
        )]
        #[arg(long)]
        note: bool,
        #[arg(long)]
        yes: bool,
        #[command(flatten)]
        pick: super::WorkspacePick,
    },
    #[command(
        about = "Add the guard rule of a lesson to your machine rules (you, at a terminal): replays it first, prints it, and writes with --yes"
    )]
    Add {
        #[arg(help = "The lesson whose guard rule to add")]
        #[arg(long)]
        lesson: String,
        #[arg(help = "Use this action instead of the proposal's")]
        #[arg(long, value_parser = ["warn", "ask", "block"])]
        action: Option<String>,
        #[arg(long)]
        yes: bool,
        #[command(flatten)]
        pick: super::WorkspacePick,
    },
    #[command(
        about = "Where the guard is installed, the rules in force, what waits, and the last day's failures"
    )]
    Status {
        #[command(flatten)]
        pick: super::WorkspacePick,
    },
    #[command(about = "The same as cyber accept")]
    Accept(super::accept::Args),
}

pub fn run(command: Command) -> Result<ExitCode> {
    match command {
        Command::Check { agent, managed } => Ok(check(&agent, managed)),
        Command::Test { days, json, pick } => test(days, json, &pick),
        Command::Install { agent, yes } => install(agent.agent(), yes, false),
        Command::Uninstall { agent, yes } => install(agent.agent(), yes, true),
        Command::Allow {
            what,
            value,
            note,
            yes,
            pick,
        } => allow(&what, &value, note, yes, &pick),
        Command::Add {
            lesson,
            action,
            yes,
            pick,
        } => add(&lesson, action.as_deref(), yes, &pick),
        Command::Status { pick } => status(&pick),
        Command::Accept(args) => super::accept::run(args),
    }
}

fn answer_once(answered: &AtomicBool, text: &str) -> bool {
    if answered.swap(true, Ordering::SeqCst) {
        return false;
    }
    if !text.is_empty() {
        let mut out = io::stdout().lock();
        let _ = writeln!(out, "{text}");
        let _ = out.flush();
    }
    true
}

fn failed(agent: &str, fail: Fail, unattended: bool, installed: bool, why: &str) -> String {
    let closed_by = if unattended {
        "this is an unattended fleet node"
    } else {
        "fail = \"closed\""
    };
    match (fail, installed) {
        (Fail::Open, false) => guard::respond(agent, &guard::decide(Vec::new(), false)),
        (Fail::Open, true) => guard::respond(
            agent,
            &Decision {
                action: Some(Action::Block),
                configured: Some(Action::Block),
                message: format!(
                    "cyber guard could not check this call ({why}) and this is an installed session, so it is refused. Tell the person."
                ),
                hits: Vec::new(),
            },
        ),
        (Fail::Closed, _) => guard::respond(
            agent,
            &Decision {
                action: Some(Action::Block),
                configured: Some(Action::Block),
                message: format!(
                    "cyber guard could not check this call ({why}) and {closed_by}, so it is refused. Tell the person."
                ),
                hits: Vec::new(),
            },
        ),
    }
}

fn panic_answer(agent: &str) -> String {
    failed(agent, Fail::Closed, true, true, "the guard panicked")
}

fn answer_on_panic(agent: &str, answered: &Arc<AtomicBool>) {
    let agent = agent.to_owned();
    let answered = Arc::clone(answered);
    std::panic::set_hook(Box::new(move |_| {
        answer_once(&answered, &panic_answer(&agent));
        std::process::exit(0);
    }));
}

fn check(agent: &str, managed: bool) -> ExitCode {
    let answered = Arc::new(AtomicBool::new(false));
    if managed {
        answer_on_panic(agent, &answered);
    }
    let mapped = match managed::production().course(Gate::Guard, managed) {
        Course::Silent => return ExitCode::SUCCESS,
        Course::Refuse(why) => {
            answer_once(&answered, &failed(agent, Fail::Closed, true, true, &why));
            return ExitCode::SUCCESS;
        }
        Course::Run(mapped) => mapped,
    };
    if let Some(mapped) = &mapped {
        mapped.apply_env();
    }
    check_as(agent, mapped.as_ref(), answered)
}

fn check_as(agent: &str, mapped: Option<&Mapped>, answered: Arc<AtomicBool>) -> ExitCode {
    let started = Instant::now();
    let home = config::home();
    let installed = guard::installed_session();
    let refuse = installed.is_some();
    let pinned = mapped.is_some_and(|m| m.unattended);
    let cap = |ms: u64| mapped.map_or(ms, |m| m.timeout_ms(ms));
    let compiled = guard::for_check(&home, None).map(|c| match mapped {
        Some(m) => m.shape(c),
        None => c,
    });
    let (fail, unattended, timeout_ms) = match &compiled {
        Ok(c) => (c.fail, c.unattended, c.timeout_ms),
        Err(_) => {
            let unattended = pinned || cyber_core::fleet::unattended(&home);
            let fail = if unattended { Fail::Closed } else { Fail::Open };
            (
                fail,
                unattended,
                cap(cyber_core::accept::DEFAULT_TIMEOUT_MS),
            )
        }
    };
    let limits = Arc::new(Mutex::new((fail, unattended, timeout_ms)));
    let seen: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    {
        let answered = Arc::clone(&answered);
        let seen = Arc::clone(&seen);
        let limits = Arc::clone(&limits);
        let agent = agent.to_owned();
        let home = home.clone();
        std::thread::spawn(move || {
            let current = || limits.lock().map_or((fail, unattended, timeout_ms), |l| *l);
            loop {
                let left = Duration::from_millis(current().2).saturating_sub(started.elapsed());
                if left.is_zero() {
                    break;
                }
                std::thread::sleep(left);
            }
            let (fail, unattended, timeout_ms) = current();
            let text = failed(
                &agent,
                fail,
                unattended,
                refuse,
                &format!("no answer within {timeout_ms} ms"),
            );
            if answer_once(&answered, &text) {
                let session = seen.lock().ok().and_then(|s| s.clone());
                guard::log_failure(
                    &home,
                    &agent,
                    session.as_deref(),
                    &format!("timeout after {timeout_ms} ms"),
                    fail,
                    refuse,
                );
                std::process::exit(0);
            }
        });
    }
    let mut agent = agent;
    let mut session: Option<String> = None;
    let mut input = String::new();
    let result = (|| -> Result<(String, Option<(guard::Call, Decision)>)> {
        let mut compiled = compiled.map_err(|e| anyhow::anyhow!("rules: {e}"))?;
        io::stdin().read_to_string(&mut input)?;
        let payload: serde_json::Value = serde_json::from_str(&input)?;
        session = guard::payload_session(&payload);
        if let Ok(mut slot) = seen.lock() {
            slot.clone_from(&session);
        }
        let from = guard::payload_agent(agent, &payload);
        if from != agent {
            if cursor_guard_installed() {
                return Ok(("{}".to_owned(), None));
            }
            agent = from;
        }
        let Some(mut call) = guard::parse_call(agent, &payload) else {
            if refuse {
                anyhow::bail!("the payload names no tool");
            }
            return Ok((
                guard::respond(agent, &guard::decide(Vec::new(), false)),
                None,
            ));
        };
        call.installed = installed.clone();
        if compiled.table_for(call.cwd.as_deref()).is_some() {
            let picked = guard::for_check(&home, call.cwd.as_deref())
                .map_err(|e| anyhow::anyhow!("rules: {e}"))?;
            compiled = match mapped {
                Some(m) => m.shape(picked),
                None => picked,
            };
            if let Ok(mut slot) = limits.lock() {
                *slot = (compiled.fail, compiled.unattended, compiled.timeout_ms);
            }
        }
        let decision = guard::decide(
            guard::evaluate(&compiled, &call),
            call.headless || compiled.unattended,
        );
        Ok((guard::respond(agent, &decision), Some((call, decision))))
    })();
    match result {
        Ok((text, logged)) => {
            if answer_once(&answered, &text) {
                let key = logged
                    .as_ref()
                    .and_then(|(call, _)| call.tool_use_id.as_deref())
                    .map_or(guard::ClaimKey::Payload(input.as_bytes()), |id| {
                        guard::ClaimKey::Call(id)
                    });
                guard::record_answer(
                    &home,
                    agent,
                    session.as_deref(),
                    mapped.map(|_| key),
                    logged.as_ref().map(|(call, decision)| (call, decision)),
                );
            }
        }
        Err(err) => {
            let why = one_line(&format!("{err:#}"));
            if answer_once(&answered, &failed(agent, fail, unattended, refuse, &why)) {
                guard::log_failure(&home, agent, session.as_deref(), &why, fail, refuse);
            }
        }
    }
    ExitCode::SUCCESS
}

fn cursor_guard_installed() -> bool {
    config::user_home()
        .map(|h| h.join(".cursor").join("hooks.json"))
        .is_some_and(|p| matches!(hooks::guard_installed(&p, GuardAgent::Cursor), Ok(Some(_))))
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn load() -> Result<(Config, Option<Workspace>)> {
    let cfg = Config::load()?;
    let ws = Workspace::load_optional(&cfg)?;
    Ok((cfg, ws))
}

fn test(days: i64, json: bool, pick: &super::WorkspacePick) -> Result<ExitCode> {
    if days < 1 {
        bail!("--days must be at least 1");
    }
    let (cfg, ws) = super::load_history_in(pick)?;
    let compiled = guard::current(&cfg, ws.as_ref())?;
    let installed = guard::installed_session();
    let (counts, calls) = guard::test_history_in(&cfg.home, &compiled, days, installed.as_deref())?;
    let index = cyber_core::index::Index::open(&cfg.home, false)?;
    let scopes = index.scopes()?;
    drop(index);
    let fresh = guard::measure(&cfg.home, &compiled, &guard::measurable(&compiled), &scopes)?;
    let mut measured = guard::Measured::load(&cfg.home);
    measured.rules.extend(fresh.rules.clone());
    measured.save(&cfg.home)?;
    let share_of = |c: &cyber_core::guard::TestCount| -> Option<(String, guard::Measure)> {
        let rule = compiled.candidate.rules.iter().find(|r| {
            r.label() == c.rule || (r.kind.is_some() && r.kind.as_deref() == Some(c.rule.as_str()))
        });
        let own = rule.map(guard::measure_key);
        let key = match own {
            Some(k) if fresh.rules.contains_key(&k) => k,
            _ => guard::kind_key(&c.rule),
        };
        fresh.rules.get(&key).map(|m| (key, m.clone()))
    };
    if json {
        let rules: Vec<serde_json::Value> = counts
            .iter()
            .map(|c| {
                let mut v = serde_json::to_value(c).unwrap_or_default();
                if let (Some((_, m)), Some(o)) = (share_of(c), v.as_object_mut()) {
                    o.insert("share".into(), serde_json::json!(m.share));
                    o.insert("calls".into(), serde_json::json!(m.calls));
                    o.insert("fires".into(), serde_json::json!(m.fires));
                }
                v
            })
            .collect();
        println!(
            "{}",
            serde_json::json!({"days": days, "calls": calls, "rules": rules})
        );
        return Ok(ExitCode::SUCCESS);
    }
    println!(
        "{calls} tool calls in the last {days} days; nothing was blocked or changed. Counts are what each rule does at its written action; a rule still measuring or over the bar warns until it is measured under it or accepted."
    );
    if installed.is_some() {
        println!(
            "{} is set, so every call was also read as in an installed session: the installed layer's rules are listed as installed:<kind>",
            guard::INSTALLED_VAR
        );
    }
    if counts.is_empty() {
        println!("no rule would have fired");
    }
    for c in &counts {
        let share = match share_of(c) {
            Some((_, m)) => format!(
                " ({:.2}% of {} calls in its scope)",
                m.share * 100.0,
                m.calls
            ),
            None => String::new(),
        };
        println!(
            "{}: {} warn, {} ask, {} block{share}",
            visible(&c.rule),
            c.warn,
            c.ask,
            c.block
        );
        for r in c.repeats.iter().filter(|r| r.calls > 1) {
            let shown: String = r.reason.chars().take(140).collect();
            println!("    {}× {}", r.calls, visible(&shown));
        }
        for e in &c.examples {
            let shown: String = e.chars().take(140).collect();
            println!("    {}", visible(&shown));
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub fn install_present() -> Result<Vec<&'static str>> {
    let dirs = hooks::AgentDirs::from_env();
    let mut installed = Vec::new();
    for agent in GuardAgent::ALL {
        if cyber_core::guard::install::targets(&dirs, &[agent]).is_empty() {
            continue;
        }
        if install(agent, true, false)? != ExitCode::SUCCESS {
            anyhow::bail!("the guard for {} was not installed", agent.name());
        }
        installed.push(agent.name());
    }
    Ok(installed)
}

fn install(agent: GuardAgent, yes: bool, remove: bool) -> Result<ExitCode> {
    let dirs = hooks::AgentDirs::from_env();
    if dirs.user_home.is_none() {
        bail!("no home folder");
    }
    let targets = cyber_core::guard::install::targets(&dirs, &[agent]);
    if targets.is_empty() {
        match agent {
            GuardAgent::ClaudeCode => bail!(
                "no Claude Code profile found ($CLAUDE_CONFIG_DIR, ~/.claude, or a ~/.claude-* folder holding settings.json or projects/)"
            ),
            GuardAgent::Gemini => bail!("no ~/.gemini folder found"),
            GuardAgent::Cursor => bail!("no ~/.cursor folder found"),
            GuardAgent::Codex => bail!("no Codex home found ($CODEX_HOME or ~/.codex)"),
        }
    }
    let home = config::home();
    let (timeout_ms, fail) = match load() {
        Ok((cfg, ws)) => {
            let c = guard::current(&cfg, ws.as_ref())?;
            (c.timeout_ms, c.fail)
        }
        Err(_) => (cyber_core::accept::DEFAULT_TIMEOUT_MS, Fail::Open),
    };
    let closed = fail == Fail::Closed || cyber_core::fleet::unattended(&home);
    let (bin, bin_warning) = hooks::chosen_binary(&home)?;
    let bin_text = bin.to_string_lossy().into_owned();
    if let (Some(hooks::Warning::UnlinkedBinary { path }), false) = (&bin_warning, remove) {
        println!(
            "warning: the hook names {}, which may be a versioned folder an upgrade removes; link it into ~/.local/bin and run this again",
            path.display()
        );
    }
    let mut plans = Vec::new();
    for (agent, path) in &targets {
        let plan = if remove {
            hooks::guard_remove_plan(path, *agent)?
        } else {
            hooks::guard_plan(path, *agent, &bin_text, timeout_ms, closed)?
        };
        let shown = match plan.change {
            "add" => format!("add {}", agent_event(*agent)),
            "update" => format!("update {}", agent_event(*agent)),
            "remove" => format!("remove {}", agent_event(*agent)),
            _ => "no change".to_owned(),
        };
        println!("{}: {shown}", path.display());
        plans.push(plan);
    }
    if !remove {
        println!("the hook runs: {}", agent.command(&bin_text));
        if closed && fail == Fail::Open {
            println!("this is an unattended fleet node, so the hook refuses calls when cyber is missing or fails");
        }
    }
    if plans.iter().all(|p| p.change == "none") {
        return Ok(ExitCode::SUCCESS);
    }
    if !yes {
        println!("nothing written; add --yes to write these files");
        return Ok(ExitCode::SUCCESS);
    }
    for plan in &plans {
        plan.apply()?;
    }
    if !remove {
        hooks::write_bin_path(&home, &bin)?;
    }
    if agent == GuardAgent::Codex && !remove {
        println!("written; Codex lists the new hook for review at its next start (or in /hooks): trust it there, and new sessions use it");
    } else {
        println!("written; new sessions use it");
    }
    Ok(ExitCode::SUCCESS)
}

fn agent_event(agent: GuardAgent) -> &'static str {
    match agent {
        GuardAgent::ClaudeCode => "the PreToolUse guard hook",
        GuardAgent::Gemini => "the BeforeTool guard hook",
        GuardAgent::Cursor => "the preToolUse guard hook",
        GuardAgent::Codex => "the PreToolUse guard hook",
    }
}

fn allow(
    what: &str,
    value: &str,
    note: bool,
    yes: bool,
    pick: &super::WorkspacePick,
) -> Result<ExitCode> {
    let (cfg, ws) = super::load_history_in(pick)?;
    let value = value
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    if value.is_empty()
        || value
            .chars()
            .any(|c| c.is_whitespace() || c == '"' || c.is_control())
    {
        bail!("{what}: {value:?} is not a host, origin, keychain service or path");
    }
    let key = match what {
        "host" => "hosts",
        "keychain" => "keychain",
        "path" => "paths",
        _ => "clone_origins",
    };
    let path: PathBuf = if note {
        let Some(ws) = &ws else {
            bail!("no workspace, so no guard note");
        };
        ws.guard_note_path()
    } else {
        guard::machine_path(&cfg.home)
    };
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let block = format!("[allow]\n{key} = [\"{value}\"]\n");
    let new = if note {
        format!(
            "{}\n```cyber-guard\n{block}```\n",
            if text.is_empty() {
                "# Guard\n".to_owned()
            } else {
                text.trim_end().to_owned() + "\n"
            }
        )
    } else if text.trim().is_empty() {
        block.clone()
    } else {
        let mut parsed: toml::Table = toml::from_str(&text)?;
        let allow = parsed
            .entry("allow")
            .or_insert_with(|| toml::Value::Table(toml::Table::new()));
        let Some(table) = allow.as_table_mut() else {
            bail!("{}: allow is not a table", path.display());
        };
        let list = table
            .entry(key)
            .or_insert_with(|| toml::Value::Array(Vec::new()));
        let Some(items) = list.as_array_mut() else {
            bail!("{}: allow.{key} is not a list", path.display());
        };
        if items.iter().any(|v| v.as_str() == Some(value)) {
            println!("{}: {value} is already allowed", path.display());
            return Ok(ExitCode::SUCCESS);
        }
        items.push(toml::Value::String(value.to_owned()));
        toml::to_string(&parsed)?
    };
    println!("{}", path.display());
    println!("+ {key} = [\"{value}\"] (in [allow])");
    if !yes {
        println!("nothing written; add --yes to write it");
        return Ok(ExitCode::SUCCESS);
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&path, new)?;
    println!(
        "written. An allow entry loosens the rules: it takes effect after you run cyber accept{}",
        if note {
            " on each machine, once the note is committed and pulled"
        } else {
            ""
        }
    );
    Ok(ExitCode::SUCCESS)
}

fn add(
    lesson: &str,
    action: Option<&str>,
    yes: bool,
    pick: &super::WorkspacePick,
) -> Result<ExitCode> {
    if let Some(why) = cyber_core::accept::person_refusal("cyber guard add") {
        bail!(why);
    }
    let id = super::parse_id(lesson, "lesson", "cyber lessons --all lists the lessons")?;
    let action = match action {
        Some("warn") => Some(Action::Warn),
        Some("ask") => Some(Action::Ask),
        Some("block") => Some(Action::Block),
        _ => None,
    };
    let (cfg, ws) = super::load_history_in(pick)?;
    if let Some(ws) = &ws {
        ws.check_can_write()?;
    }
    let plan = lessons::route::plan_add(&cfg.home, id, action)?;
    println!("{}", guard::machine_path(&cfg.home).display());
    println!("name: {}", visible(&plan.name));
    println!("reason: {}", visible(&plan.reason));
    println!("replay: {}", lessons::route::replay_line(&plan.replay));
    print!("{}", visible(&plan.text()?));
    if !yes {
        println!("nothing written; add --yes to write it");
        return Ok(ExitCode::SUCCESS);
    }
    lessons::route::apply_add(&cfg, ws.as_ref(), plan.clone(), OffsetDateTime::now_utc())?;
    println!("written: lesson {id} is kept and its guard rule is in machine.toml (cyber undo {id} takes it out)");
    if !plan.measured() {
        println!(
            "measured on {} calls; the guard needs {} before an ask or block rule acts, so it warns until then",
            plan.replay.other_calls,
            guard::MIN_CALLS
        );
    } else {
        println!(
            "it is under the {}% bar, so it acts at once",
            guard::BAR_WRITTEN * 100.0
        );
    }
    println!(
        "for a team's guard note, the same rule without repo:\n{}",
        visible(&plan.team_text()?)
    );
    Ok(ExitCode::SUCCESS)
}

fn status(pick: &super::WorkspacePick) -> Result<ExitCode> {
    let (cfg, ws) = super::load_history_in(pick)?;
    let compiled = guard::current(&cfg, ws.as_ref())?;
    let dirs = hooks::AgentDirs::from_env();
    if dirs.user_home.is_none() {
        anyhow::bail!("no home folder");
    }
    for (agent, path) in cyber_core::guard::install::targets(&dirs, &GuardAgent::ALL) {
        let state = match hooks::guard_installed(&path, agent) {
            Ok(Some(command)) => format!("installed: {command}"),
            Ok(None) => "not installed".to_owned(),
            Err(e) => format!("unreadable: {e}"),
        };
        println!("{}: {state}", path.display());
    }
    let managed = cyber_core::fleet::managed::Paths::system();
    for agent in [GuardAgent::ClaudeCode, GuardAgent::Codex] {
        if let Ok(Some(entry)) = hooks::managed_guard_entry(&managed, agent) {
            let file = hooks::managed_guard_file(&managed, agent).unwrap_or_default();
            let failure = match (agent, entry.on_failure.as_deref()) {
                (GuardAgent::ClaudeCode, Some(v)) => format!("; onFailure {}", visible(v)),
                (GuardAgent::ClaudeCode, None) => "; onFailure not set".to_owned(),
                _ => String::new(),
            };
            println!(
                "{}: installed (managed): {}{failure}",
                file.display(),
                visible(&entry.command)
            );
        }
    }
    println!("dsh and OpenCode: the plugin's guard: true option");
    println!(
        "rules in force: {}; fail = {}, timeout {} ms",
        guard::summary(&compiled.in_force),
        compiled.fail,
        compiled.timeout_ms
    );
    let in_force = match guard::installed_session() {
        Some(name) if cyber_core::loadouts::valid_name(&name) => {
            format!("in force in this session (installed loadout {name})")
        }
        Some(_) => "in force in this session".to_owned(),
        None => format!(
            "not in force in this session ({} is not set)",
            guard::INSTALLED_VAR
        ),
    };
    println!(
        "installed layer: {}; asks first, and every failure refuses, in a session the launcher started with an installed loadout; {in_force}",
        guard::INSTALLED_KINDS.join(", ")
    );
    for w in &compiled.waiting {
        if guard::is_holding(w) {
            println!("{}", visible(w));
        } else {
            println!("loosening waiting: {}", visible(w));
        }
    }
    for p in &compiled.problems {
        println!("problem: {}", visible(p));
    }
    let a = guard::activity(&cfg.home);
    println!(
        "today: {} calls checked; last day: {} matched a rule, {} failures",
        a.checked_today, a.matched_day, a.failures_day
    );
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_answers_with_a_block_in_each_agents_format() {
        let word = |agent: &str, key: &str, value: &str| {
            let v: serde_json::Value = serde_json::from_str(&panic_answer(agent)).unwrap();
            v.pointer(key).and_then(|x| x.as_str()).map(str::to_owned) == Some(value.to_owned())
        };
        assert!(word(
            "claude-code",
            "/hookSpecificOutput/permissionDecision",
            "deny"
        ));
        assert!(word(
            "codex",
            "/hookSpecificOutput/permissionDecision",
            "deny"
        ));
        assert!(word("cursor", "/permission", "deny"));
        assert!(word("gemini", "/decision", "deny"));
        assert!(word("opencode", "/decision", "block"));
        assert!(word("dsh", "/decision", "block"));
        assert!(panic_answer("claude-code").contains("panicked"));
    }

    #[test]
    fn the_panic_answer_and_a_timer_answer_are_written_once() {
        let answered = AtomicBool::new(false);
        assert!(answer_once(&answered, &panic_answer("claude-code")));
        assert!(!answer_once(&answered, &panic_answer("claude-code")));
    }
}
