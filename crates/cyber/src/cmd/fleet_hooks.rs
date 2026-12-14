use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use cyber_core::accept::DEFAULT_TIMEOUT_MS;
use cyber_core::fleet::hooks_cli::{self, Deep, InstallRequest, Out, StatusInputs};
use cyber_core::fleet::local_apply;
use cyber_core::fleet::managed::{
    self, Env, ManagedAgent, Paths, PlutilReader, SystemAccounts, UserArg,
};

use super::visible;

const HOME_ROOTS: [&str; 2] = ["/home", "/Users"];

#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentArg {
    ClaudeCode,
    Codex,
}

impl AgentArg {
    fn managed(self) -> ManagedAgent {
        match self {
            AgentArg::ClaudeCode => ManagedAgent::ClaudeCode,
            AgentArg::Codex => ManagedAgent::Codex,
        }
    }
}

#[derive(clap::Args)]
pub struct InstallArgs {
    #[arg(
        help = "A user whose agents the managed hooks guard (repeat for several); the uid and home folder come from the password database"
    )]
    #[arg(long = "user", value_name = "NAME", required = true)]
    users: Vec<String>,
    #[arg(
        help = "Use this Cyber home for a listed user instead of <home folder>/.cyber (repeat for several)"
    )]
    #[arg(long = "home", value_name = "NAME=PATH", value_parser = parse_home)]
    homes: Vec<(String, PathBuf)>,
    #[arg(help = "Write only this agent's files (default: both); never removes the other's")]
    #[arg(long = "agent", value_enum)]
    agents: Vec<AgentArg>,
    #[arg(
        help = "The guard's time limit on this node, in milliseconds",
        value_name = "MS",
        default_value_t = DEFAULT_TIMEOUT_MS
    )]
    #[arg(long = "guard-timeout")]
    guard_timeout: u64,
    #[arg(help = "Write nothing: print each file's diff and exit 1 if anything would change")]
    #[arg(long)]
    check: bool,
}

#[derive(clap::Subcommand)]
pub enum Command {
    #[command(
        about = "Write the managed hooks, the plugin folder and the node map (run with sudo; the root step)"
    )]
    Install(InstallArgs),
    #[command(
        about = "Take users out of the node map; with none left, remove the files Cyber wrote (run with sudo)"
    )]
    Uninstall {
        #[arg(help = "A user to take out of the node map (repeat for several)")]
        #[arg(long = "user", value_name = "NAME", required = true)]
        users: Vec<String>,
    },
    #[command(
        about = "Whether the managed hooks are installed and allowed, and anything that disagrees; exits 1 if not"
    )]
    Status {
        #[arg(help = "Check one mapped user only")]
        #[arg(long = "user", value_name = "NAME")]
        user: Option<String>,
        #[arg(help = "Print one JSON object")]
        #[arg(long)]
        json: bool,
    },
}

fn parse_home(text: &str) -> Result<(String, PathBuf), String> {
    match text.split_once('=') {
        Some((name, path)) if !name.is_empty() && !path.is_empty() => {
            Ok((name.to_owned(), PathBuf::from(path)))
        }
        _ => Err("expected NAME=PATH".to_owned()),
    }
}

fn emit(out: &Out) -> ExitCode {
    for line in out.stdout.lines() {
        println!("{}", visible(line));
    }
    for line in out.stderr.lines() {
        eprintln!("{}", visible(line));
    }
    ExitCode::from(out.code)
}

fn binary() -> Result<PathBuf> {
    std::env::current_exe()
        .and_then(|path| path.canonicalize())
        .context("finding the path of this binary")
}

fn user_args(users: &[String], homes: &[(String, PathBuf)]) -> Result<Vec<UserArg>> {
    for (name, _) in homes {
        if !users.contains(name) {
            bail!("--home {name}=... names a user that no --user lists");
        }
    }
    Ok(users
        .iter()
        .map(|name| UserArg {
            name: name.clone(),
            home: homes
                .iter()
                .rev()
                .find(|(n, _)| n == name)
                .map(|(_, p)| p.clone()),
        })
        .collect())
}

pub fn run(command: Command) -> Result<ExitCode> {
    match command {
        Command::Install(args) => install(&args),
        Command::Uninstall { users } => Ok(emit(&hooks_cli::uninstall(
            &Paths::system(),
            Env::production(),
            &SystemAccounts,
            &PlutilReader,
            &users,
        ))),
        Command::Status { user, json } => status(user.as_deref(), json),
    }
}

fn install(args: &InstallArgs) -> Result<ExitCode> {
    let users = match user_args(&args.users, &args.homes) {
        Ok(users) => users,
        Err(e) => {
            eprintln!("{e}");
            return Ok(ExitCode::from(hooks_cli::REFUSED));
        }
    };
    let agents: Vec<ManagedAgent> = args.agents.iter().map(|a| a.managed()).collect();
    let bin = binary()?;
    Ok(emit(&hooks_cli::install(
        &Paths::system(),
        Env::production(),
        &SystemAccounts,
        &PlutilReader,
        &bin,
        &InstallRequest {
            users: &users,
            agents: &agents,
            guard_timeout_ms: args.guard_timeout,
            check: args.check,
        },
    )))
}

fn status(user: Option<&str>, json: bool) -> Result<ExitCode> {
    let paths = Paths::system();
    let bin = binary()?;
    let roots: Vec<PathBuf> = HOME_ROOTS.iter().map(PathBuf::from).collect();
    let deep = paths.node_map.exists().then(|| Deep {
        sudo: &managed::sudo_without_password,
        home_roots: &roots,
        root: local_apply::is_root(),
    });
    let read = hooks_cli::read_status(&StatusInputs {
        paths: &paths,
        accounts: &SystemAccounts,
        by_uid: &SystemAccounts,
        plist: &PlutilReader,
        bin: &bin,
        user,
        deep,
    });
    let status = match read {
        Ok(status) => status,
        Err(refusal) => {
            eprintln!("{refusal}");
            return Ok(ExitCode::from(hooks_cli::REFUSED));
        }
    };
    if json {
        println!("{}", serde_json::to_string(&status)?);
        return Ok(ExitCode::from(u8::from(!status.ok)));
    }
    Ok(emit(&hooks_cli::render_status(&status, &paths)))
}

pub fn summary_lines() -> Vec<String> {
    let paths = Paths::system();
    if !paths.node_map.exists() {
        return Vec::new();
    }
    summary_at(&paths)
}

fn summary_at(paths: &Paths) -> Vec<String> {
    let Ok(bin) = binary() else {
        return Vec::new();
    };
    hooks_cli::read_status(&StatusInputs {
        paths,
        accounts: &SystemAccounts,
        by_uid: &SystemAccounts,
        plist: &PlutilReader,
        bin: &bin,
        user: None,
        deep: None,
    })
    .map(|status| hooks_cli::summary(&status))
    .unwrap_or_default()
}

pub fn root_step_note(map: &Path, uid: u32) -> Option<String> {
    let user = local_apply::mapped_user(map, uid)?;
    Some(format!(
        "The managed hooks stay: they are a separate step. Take this node out of the fleet with sudo cyber fleet hooks uninstall --user {}.",
        visible(&user.name)
    ))
}
