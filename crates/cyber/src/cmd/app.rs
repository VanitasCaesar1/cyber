use std::process::ExitCode;

use anyhow::Result;
use clap::{Args, Subcommand};

#[derive(Subcommand)]
pub enum Command {
    #[command(
        about = "Install Cyber.app in /Applications from the latest release (or --version), checked against the Cyber project's Developer ID; an app cyber did not install is replaced only after a yes"
    )]
    Install(InstallArgs),
    #[command(
        about = "Replace Cyber.app with the latest release (or --version) after the same checks; the old app is kept for rollback"
    )]
    Update(UpdateArgs),
    #[command(about = "Put the previous Cyber.app back, once")]
    Rollback,
    #[command(
        about = "Show the installed version, who owns it, its signature, the previous copy, any unfinished change and the engine on PATH (reads only)"
    )]
    Status,
    #[command(
        about = "Remove the Cyber.app this home installed, its previous copy and its record; --forget removes only the record and the previous copy"
    )]
    Uninstall(UninstallArgs),
}

#[derive(Args)]
pub struct InstallArgs {
    #[arg(
        long,
        value_name = "VERSION",
        help = "Install this release (N.N.N) instead of the latest"
    )]
    pub version: Option<String>,
    #[arg(
        long,
        help = "Replace an app cyber did not install without asking (needed without a terminal)"
    )]
    pub replace: bool,
}

#[derive(Args)]
pub struct UpdateArgs {
    #[arg(
        long,
        value_name = "VERSION",
        help = "Move to this release (N.N.N) instead of the latest; an older one asks first"
    )]
    pub version: Option<String>,
}

#[derive(Args)]
pub struct UninstallArgs {
    #[arg(
        long,
        help = "Remove only the record and the previous copy, and leave Cyber.app (for an app Homebrew has taken over)"
    )]
    pub forget: bool,
}

#[cfg(not(target_os = "macos"))]
pub fn run(command: Command) -> Result<ExitCode> {
    match command {
        Command::Install(args) => {
            let _ = (&args.version, args.replace);
        }
        Command::Update(args) => {
            let _ = &args.version;
        }
        Command::Uninstall(args) => {
            let _ = args.forget;
        }
        Command::Rollback | Command::Status => {}
    }
    eprintln!("cyber app is for macOS: Cyber.app runs only there.");
    Ok(ExitCode::FAILURE)
}

#[cfg(target_os = "macos")]
pub fn run(command: Command) -> Result<ExitCode> {
    mac::run(command)
}

#[cfg(target_os = "macos")]
mod mac {
    use std::io::{BufRead as _, IsTerminal as _, Write as _};
    use std::process::ExitCode;

    use anyhow::{bail, Result};
    use cyber_core::app_install::fetch::BASE_VAR;
    use cyber_core::app_install::{
        self, Done, Env, InstallOptions, Paths, Reply, Source, SystemTools, Timing,
    };

    use super::Command;

    impl Command {
        fn name(&self) -> &'static str {
            match self {
                Command::Install(_) => "install",
                Command::Update(_) => "update",
                Command::Rollback => "rollback",
                Command::Status => "status",
                Command::Uninstall(_) => "uninstall",
            }
        }

        fn changes_the_mac(&self) -> bool {
            !matches!(self, Command::Status)
        }
    }

    fn refusal(command: &Command, marker: impl Fn(&str) -> Option<String>) -> Option<String> {
        if !command.changes_the_mac() {
            return None;
        }
        cyber_core::accept::agent_marker(marker).map(|(var, agent)| {
            format!(
                "cyber app {} is for the person, not an agent: {var} is set, so {agent} is running this. Nothing was changed.",
                command.name()
            )
        })
    }

    fn terminal() -> bool {
        std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
    }

    fn ask(question: &str) -> Reply {
        if !terminal() {
            return Reply::NoTerminal;
        }
        print!("{question} ");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        if std::io::stdin().lock().read_line(&mut line).is_err() {
            return Reply::No;
        }
        match line.trim().to_ascii_lowercase().as_str() {
            "y" | "yes" => Reply::Yes,
            _ => Reply::No,
        }
    }

    fn print(done: &Done) {
        for line in &done.lines {
            println!("{line}");
        }
    }

    pub fn run(command: Command) -> Result<ExitCode> {
        if let Some(line) = refusal(&command, |name| std::env::var(name).ok()) {
            bail!("{line}");
        }
        let home = cyber_core::config::home();
        let paths = Paths::system(&home);
        let source = Source::from_value(std::env::var(BASE_VAR).ok().as_deref())?;
        let env = Env {
            paths: &paths,
            tools: &SystemTools,
            answer: &ask,
            source,
            timing: Timing::default(),
        };
        let done = match command {
            Command::Install(args) => app_install::install(
                &env,
                &InstallOptions {
                    version: args.version,
                    replace: args.replace,
                },
            )?,
            Command::Update(args) => app_install::update(&env, args.version.as_deref())?,
            Command::Rollback => app_install::rollback(&env)?,
            Command::Status => Done {
                lines: app_install::status(&env)?,
            },
            Command::Uninstall(args) => app_install::uninstall(&env, args.forget)?,
        };
        print(&done);
        Ok(ExitCode::SUCCESS)
    }

    #[cfg(test)]
    mod tests {
        use super::{refusal, Command};
        use crate::cmd::app::{InstallArgs, UninstallArgs, UpdateArgs};

        fn all() -> Vec<Command> {
            vec![
                Command::Install(InstallArgs {
                    version: None,
                    replace: false,
                }),
                Command::Update(UpdateArgs { version: None }),
                Command::Rollback,
                Command::Status,
                Command::Uninstall(UninstallArgs { forget: false }),
            ]
        }

        #[test]
        fn the_four_commands_that_change_the_mac_refuse_under_an_agent_marker_and_status_does_not()
        {
            let marker = |name: &str| (name == "CLAUDECODE").then(|| "1".to_owned());
            for command in all() {
                let line = refusal(&command, marker);
                if command.changes_the_mac() {
                    let line = line.unwrap();
                    assert_eq!(
                        line,
                        format!(
                            "cyber app {} is for the person, not an agent: CLAUDECODE is set, so Claude Code is running this. Nothing was changed.",
                            command.name()
                        )
                    );
                } else {
                    assert_eq!(command.name(), "status");
                    assert!(line.is_none());
                }
            }
            assert!(refusal(&Command::Rollback, |_| None).is_none());
        }
    }
}
