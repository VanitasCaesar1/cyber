use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Result;
use cyber_core::config::Config;
use cyber_core::guard::INSTALLED_VAR;
use cyber_core::hooks::{self, GuardAgent};
use cyber_core::loadouts::first_party::{embedded, Files};
use cyber_core::loadouts::install::{self, Health};
use cyber_core::loadouts::{self, Choice, LoadoutSource, Program};
use cyber_core::packs::escape;
use cyber_core::skills::{self, Ctx, CODEX_PROFILE};

use super::loadout::{pick, visible_summary, AgentArg};

pub const CODEX_LOADOUTS: bool = false;
pub const CODEX_LOADOUTS_REASON: &str = "codex loadouts come in 1.2.2";

#[derive(clap::Args)]
#[command(disable_help_flag = true, disable_version_flag = true)]
pub struct Args {
    #[arg(
        help = "Start with this loadout's personal skills on and the rest hidden for this run, or `none` for no loadout (default: the loadout_defaults entry for the folder or profile)"
    )]
    #[arg(long, value_name = "NAME")]
    loadout: Option<String>,
    #[arg(help = "Leave out the line that says which skills are on, hidden and visible")]
    #[arg(long)]
    quiet: bool,
    #[arg(
        help = "Everything from the first argument that is neither of those goes to the agent unchanged, `-h`, `--help` and `--version` included"
    )]
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    #[arg(value_parser = clap::value_parser!(OsString))]
    rest: Vec<OsString>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Which {
    Claude,
    Codex,
}

impl Which {
    fn program(self) -> Program {
        match self {
            Which::Claude => Program::Claude,
            Which::Codex => Program::Codex,
        }
    }

    fn name(self) -> &'static str {
        self.program().name()
    }

    fn arg(self) -> AgentArg {
        match self {
            Which::Claude => AgentArg::Claude,
            Which::Codex => AgentArg::Codex,
        }
    }
}

pub struct World {
    pub ctx: Ctx,
    pub folder: PathBuf,
    pub path: String,
    pub own: Option<PathBuf>,
    pub pid: u32,
    pub parent: u32,
    pub launched: Option<String>,
    pub first_party: Files<'static>,
}

impl World {
    fn real() -> World {
        World {
            ctx: Ctx::from_env(),
            folder: std::env::current_dir().unwrap_or_default(),
            path: std::env::var("PATH").unwrap_or_default(),
            own: std::env::current_exe().ok(),
            pid: std::process::id(),
            parent: parent_id(),
            launched: std::env::var(loadouts::LAUNCHED_VAR).ok(),
            first_party: embedded(),
        }
    }
}

#[cfg(unix)]
fn parent_id() -> u32 {
    std::os::unix::process::parent_id()
}

#[cfg(not(unix))]
fn parent_id() -> u32 {
    0
}

#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub vars: Vec<(&'static str, String)>,
    pub notice: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Refused(pub String);

pub fn plan(which: Which, args: &Args, world: &World, codex_on: bool) -> Result<Plan, Refused> {
    let name = which.name();
    let looped = world
        .launched
        .as_deref()
        .and_then(|v| v.trim().parse::<u32>().ok())
        .is_some_and(|id| id == world.pid || id == world.parent);
    if looped {
        return Err(Refused(format!(
            "cyber: the {name} on PATH runs cyber {name} again; run the real {name} by its path"
        )));
    }
    let Some(real) = loadouts::find_agent(which.program(), &world.path, world.own.as_deref())
    else {
        return Err(Refused(format!("cyber: no {name} on PATH besides cyber")));
    };
    let plain = Plan {
        program: real,
        args: args.rest.clone(),
        vars: Vec::new(),
        notice: None,
    };
    let Some(choice) = chosen(which, args, world) else {
        return Ok(plain);
    };
    match apply(which, args, world, &choice, codex_on, &plain) {
        Ok(plan) => Ok(plan),
        Err(reason) => Ok(Plan {
            notice: Some(format!(
                "cyber: {} not applied: {reason}; starting {name} unchanged",
                escape(&choice.name)
            )),
            ..plain
        }),
    }
}

fn chosen(which: Which, args: &Args, world: &World) -> Option<Choice> {
    let defaults = match args.loadout {
        Some(_) => Vec::new(),
        None => Config::load_quiet_in(&world.ctx.home)
            .map(|c| c.remember.loadout_defaults)
            .unwrap_or_default(),
    };
    let profile = match which {
        Which::Codex => CODEX_PROFILE.to_owned(),
        Which::Claude => world
            .ctx
            .dirs
            .claude_config_dir
            .as_deref()
            .map_or_else(|| "default".to_owned(), hooks::profile_name),
    };
    loadouts::choose(
        args.loadout.as_deref(),
        &defaults,
        world.ctx.dirs.user_home.as_deref(),
        &profile,
        &world.folder,
    )
}

fn apply(
    which: Which,
    args: &Args,
    world: &World,
    choice: &Choice,
    codex_on: bool,
    plain: &Plan,
) -> Result<Plan, String> {
    let installed = match loadouts::source(&world.ctx.home, &choice.name) {
        LoadoutSource::Both => {
            return Err(loadouts::Error::Both {
                name: choice.name.clone(),
            }
            .to_string())
        }
        LoadoutSource::Installed => true,
        LoadoutSource::Personal => false,
    };
    if installed && which == Which::Codex {
        return Err(loadouts::CODEX_INSTALLED_REASON.to_owned());
    }
    if which == Which::Codex && !codex_on {
        return Err(CODEX_LOADOUTS_REASON.to_owned());
    }
    if let Some(reason) = conflict(which, &args.rest) {
        return Err(reason.to_owned());
    }
    if installed {
        installed_ready(world, &choice.name)?;
    }
    let measured = skills::cost(&world.ctx.dirs, &world.folder);
    let row = pick(&measured, &world.ctx, which.arg(), None)?;
    let resolved =
        loadouts::resolve(&world.ctx.home, &choice.name, &row).map_err(|e| e.to_string())?;
    let launch = loadouts::launch_args(&resolved, &row)?;
    let mut all: Vec<OsString> = launch.into_iter().skip(1).map(OsString::from).collect();
    all.extend(plain.args.iter().cloned());
    let counted = match resolved.installed.len() {
        0 if resolved.plugin_dir.is_none() => String::new(),
        n => format!(" ({n} installed)"),
    };
    let notice = format!(
        "cyber: {}: {} skills on{counted}, {} hidden, {}",
        escape(&resolved.loadout),
        resolved.on.len() + resolved.installed.len(),
        resolved.hidden.len(),
        visible_summary(&resolved)
    );
    let mut vars = vec![
        (loadouts::LOADOUT_VAR, resolved.loadout.clone()),
        (loadouts::HASH_VAR, resolved.hash.clone()),
        (loadouts::VIA_VAR, choice.via.as_str().to_owned()),
    ];
    if resolved.plugin_dir.is_some() {
        vars.push((INSTALLED_VAR, resolved.loadout.clone()));
    }
    vars.push((loadouts::LAUNCHED_VAR, world.pid.to_string()));
    Ok(Plan {
        program: plain.program.clone(),
        args: all,
        vars,
        notice: (!args.quiet).then_some(notice),
    })
}

fn installed_ready(world: &World, name: &str) -> Result<(), String> {
    let guarded = hooks::default_claude_profile(&world.ctx.dirs)
        .map(|dir| hooks::claude_settings_path(&dir))
        .is_some_and(|settings| {
            matches!(
                hooks::guard_installed(&settings, GuardAgent::ClaudeCode),
                Ok(Some(_))
            )
        });
    if !guarded {
        return Err("installed skills need the guard in this profile".to_owned());
    }
    let index = install::built_in_index(world.first_party).map_err(|why| {
        format!(
            "this build's loadout index does not read ({})",
            escape(&why)
        )
    })?;
    let changed = || {
        format!(
            "installed loadout {} changed on disk; cyber add {} reinstalls it",
            escape(name),
            escape(name)
        )
    };
    let dir = install::loadout_dir(&world.ctx.home, name);
    if !std::fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
        return Err(changed());
    }
    match install::inspect(&world.ctx.home, name, &index).health {
        health @ Health::Withdrawn { .. } => Err(health.line(name).unwrap_or_default()),
        Health::Broken(_) => Err(changed()),
        Health::Current | Health::Behind | Health::NotListed => Ok(()),
    }
}

fn conflict(which: Which, rest: &[OsString]) -> Option<&'static str> {
    match which {
        Which::Claude => rest
            .iter()
            .any(|a| {
                let a = a.to_string_lossy();
                a == "--settings" || a.starts_with("--settings=")
            })
            .then_some("your --settings is passed as given"),
        Which::Codex => {
            let skills = |v: &OsStr| {
                let v = v.to_string_lossy();
                v.starts_with("skills.") || v.starts_with("skills=")
            };
            let mut at = 0;
            while at < rest.len() {
                let a = rest[at].to_string_lossy();
                let value: Option<&OsStr> = if a == "-c" || a == "--config" {
                    at += 1;
                    rest.get(at).map(OsString::as_os_str)
                } else {
                    None
                };
                if value.is_some_and(skills) {
                    return Some("your skills config is passed as given");
                }
                let inline = a
                    .strip_prefix("--config=")
                    .or_else(|| a.strip_prefix("-c="))
                    .or_else(|| a.strip_prefix("-c").filter(|r| !r.is_empty()));
                if inline.is_some_and(|v| skills(OsStr::new(v))) {
                    return Some("your skills config is passed as given");
                }
                at += 1;
            }
            None
        }
    }
}

#[cfg(unix)]
pub fn run(which: Which, args: Args, old_umask: u32) -> Result<ExitCode> {
    let launch = match plan(which, &args, &World::real(), CODEX_LOADOUTS) {
        Ok(launch) => launch,
        Err(Refused(line)) => {
            eprintln!("{line}");
            return Ok(ExitCode::from(127));
        }
    };
    if let Some(notice) = &launch.notice {
        eprintln!("{notice}");
    }
    cyber_core::perms::restore_umask(old_umask);
    if cfg!(feature = "stop-before-exec") {
        return Ok(ExitCode::SUCCESS);
    }
    use std::os::unix::process::CommandExt as _;

    let mut command = std::process::Command::new(&launch.program);
    command.arg0(which.name()).args(&launch.args);
    for (key, value) in &launch.vars {
        command.env(key, value);
    }
    let failed = command.exec();
    eprintln!(
        "cyber: can't start {}: {failed}",
        escape(&launch.program.display().to_string())
    );
    Ok(ExitCode::from(126))
}

#[cfg(not(unix))]
pub fn run(which: Which, _args: Args, _old_umask: u32) -> Result<ExitCode> {
    eprintln!(
        "cyber: cyber {} starts the agent by replacing itself, which needs macOS or Linux",
        which.name()
    );
    Ok(ExitCode::FAILURE)
}

#[cfg(all(test, unix))]
mod tests;
