//! `hippo`, the command line of the hippo memory engine. Errors print to
//! stderr and exit 1, except where a command says otherwise; `RUST_LOG`
//! sets the log level (warnings by default).

// First, so its `println!` family is the one every module below uses.
#[macro_use]
mod person;

mod cmd;

use std::process::ExitCode;

use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use tracing_subscriber::EnvFilter;

use person::Voice;

#[derive(Parser)]
#[command(
    name = "hippo",
    version,
    about = "One brain for all your coding agents. hippo reads everything they did, keeps your notes true, and briefs every new session."
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

/// The commands as `hippo --help` groups them, each
/// once; a test checks that every subcommand is in a group.
const GROUPS: [(&str, &[&str]); 6] = [
    ("Start here", &["start", "setup", "detect"]),
    (
        "Every day",
        &[
            "ask",
            "recall",
            "fleet",
            "incidents",
            "xray",
            "show",
            "view",
            "resume",
            "brief",
            "chip",
            "skills",
        ],
    ),
    (
        "Notes and dreaming",
        &[
            "context", "dream", "lessons", "stats", "review", "revert", "eval",
        ],
    ),
    ("Packs", &["add", "packs"]),
    (
        "Setup and checks",
        &[
            "init", "ingest", "config", "accept", "runners", "doctor", "schedule", "hooks",
            "guard", "mcp",
        ],
    ),
    (
        "Run by hippo itself (hooks and jobs call these)",
        &["hook", "session", "log"],
    ),
];

/// The grouped command list for `--help`: `hippo` alone first, then each
/// group with its commands' one-line help.
fn grouped_help(cmd: &clap::Command) -> String {
    let about = |name: &str| {
        cmd.find_subcommand(name)
            .and_then(|c| c.get_about())
            .map(|a| a.to_string())
            .unwrap_or_default()
    };
    let width = GROUPS
        .iter()
        .flat_map(|(_, names)| names.iter())
        .map(|n| n.len())
        .max()
        .unwrap_or(0)
        .max(6);
    let mut out = String::new();
    for (title, names) in GROUPS {
        out.push_str(&format!("\n{}:\n", person::say(title)));
        if title == "Start here" {
            out.push_str(&format!(
                "  {:<width$}  On its own: find your agents' history and index it; once set up, show the last active day\n",
                hippo_core::names::invoked()
            ));
        }
        for name in names {
            out.push_str(&format!("  {name:<width$}  {}\n", about(name)));
        }
    }
    // The template reads `{…}` as tags.
    out.replace('{', "{{").replace('}', "}}")
}

#[derive(Subcommand)]
enum Command {
    /// Find your agents' history and index it (history only); --yes skips the question
    Start(cmd::start::Args),
    /// Set hippo up: notes folder, every agent's hooks (or one with --agent), the first index; prints the steps, runs them with --yes
    Setup(cmd::setup::Args),
    /// Write $HIPPO_HOME/config.toml and the workspace's .hippo/
    Init(cmd::init::Args),
    /// Copy a pack into the workspace from git or a path, after a review
    Add(cmd::add::Args),
    /// List the agent history on this machine, before anything is indexed
    Detect(cmd::detect::Args),
    /// Index the transcripts under the transcript roots
    Ingest(cmd::ingest::Args),
    /// Search every indexed transcript turn
    Recall(cmd::recall::Args),
    /// Has any agent already solved this? Ranked sources, and an answer that cites them
    Ask(cmd::ask::Args),
    /// Today's sessions (live, stopped at a usage limit, finished) and headroom per profile
    Fleet(cmd::fleet::Args),
    /// Print the command that resumes a session, with a short handoff
    Resume(cmd::fleet::ResumeArgs),
    /// What context a session was given and used, what it searched for, and its claims' evidence
    Xray(cmd::xray::Args),
    /// What went wrong, which agent did it, at which step, and why when a rule says so
    Incidents(cmd::incidents::Args),
    /// Print the context block an agent sees at session start
    Context(cmd::context::Args),
    /// The start block for a new agent on a task: required and relevant notes, past sessions, kept rules
    Brief(cmd::brief::Args),
    /// Your instructions for a kind of work, from $HIPPO_HOME/chips/: list them, show one, or write or undo one (write and undo are for you, at a terminal)
    #[command(subcommand)]
    Chip(cmd::chip::Command),
    /// The skills your agents have installed, and a switch for Claude Code's personal ones: list them, or turn one on or off, or undo it (set and undo are for you, at a terminal)
    Skills(cmd::skills::Args),
    /// Start or end a declared session record
    #[command(subcommand)]
    Session(cmd::session::Command),
    /// Run as a Claude Code hook, reading the hook's JSON on stdin
    #[command(subcommand)]
    Hook(cmd::hook::Command),
    /// Install, remove or check hippo's hooks in every agent's user-level settings (--workspace: a project copy)
    #[command(subcommand)]
    Hooks(cmd::hooks::Command),
    /// Show or change one setting in config.toml or hippo.toml; prints the change, writes it with --yes
    #[command(subcommand)]
    Config(cmd::settings::Command),
    /// The guard in each agent's pre-tool hook: check, test, install, allow, status (warn-only)
    #[command(subcommand)]
    Guard(cmd::guard::Command),
    /// Accept, on this machine, a loosened security setting that waits (needs you at a terminal)
    Accept(cmd::accept::Args),
    /// List the runners hippo's own model calls use; add, remove or migrate them
    Runners(cmd::runners::Args),
    /// Print a session's turns, a proposal with its evidence, or a note's lint and receipts
    #[command(subcommand)]
    Show(cmd::show::Command),
    /// What the night's Morning, Brain and Guard show, as text or JSON (read-only)
    #[command(subcommand)]
    View(cmd::view::Command),
    /// Write the session log
    Log(cmd::log::Args),
    /// Check the setup and the last runs; exits 1 on any problem
    Doctor(cmd::doctor::Args),
    /// Run the dreaming passes over the window once; exits 2 on failure
    Dream(cmd::dream::Args),
    /// Corrections and repeated failures proposed as rules: list, scan, keep, dismiss
    Lessons(cmd::lessons::Args),
    /// Numbers to check hippo by on your own history: repeats of rules you already gave
    #[command(subcommand)]
    Stats(cmd::stats::Command),
    /// Mark applied dreaming changes as read and right (--ok)
    Review(cmd::review::Args),
    /// Undo an applied dreaming change from its snapshot
    Revert(cmd::revert::Args),
    /// Measure context, recall and dreaming on an eval set
    Eval(cmd::eval::Args),
    /// Work with packs
    #[command(subcommand)]
    Packs(cmd::packs::Command),
    /// Schedule ingest and dreaming: launchd jobs on macOS, cron or systemd lines to copy elsewhere
    #[command(subcommand)]
    Schedule(cmd::schedule::Command),
    /// Serve hippo's tools to any MCP client over stdio; `hippo mcp install` configures a client
    Mcp(cmd::mcp::Args),
}

fn main() -> ExitCode {
    hippo_core::default_sigpipe();
    // Everything hippo creates is the person's alone: 0700 directories and
    // 0600 files (docs/designs/common.md, rule 4).
    hippo_core::perms::private_umask();
    let mut command = in_the_name_run_as(Cli::command());
    let groups = grouped_help(&command);
    command = command.help_template(format!(
        "{{before-help}}{{about-with-newline}}\n{{usage-heading}} {{usage}}\n{groups}\nOptions:\n{{options}}{{after-help}}"
    ));
    let cli = Cli::from_arg_matches(&command.get_matches()).unwrap_or_else(|e| e.exit());
    // A hook's stderr is the agent's: nothing a library logs may reach it,
    // whatever RUST_LOG says (docs/designs/coverage.md, Goal 7).
    let filter = if matches!(cli.command, Some(Command::Hook(_))) {
        EnvFilter::new("off")
    } else {
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn"))
    };
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
    let Some(command) = cli.command else {
        person::set(Voice::Person);
        return finish(cmd::start::bare());
    };
    person::set(voice(&command));
    let result = match command {
        Command::Start(args) => cmd::start::run(args),
        Command::Setup(args) => cmd::setup::run(args),
        Command::Init(args) => cmd::init::run(args),
        Command::Add(args) => cmd::add::run(args),
        Command::Detect(args) => cmd::detect::run(args),
        Command::Ingest(args) => cmd::ingest::run(args),
        Command::Recall(args) => cmd::recall::run(args),
        Command::Ask(args) => cmd::ask::run(args),
        Command::Fleet(args) => cmd::fleet::run(args),
        Command::Resume(args) => cmd::fleet::resume(args),
        Command::Xray(args) => cmd::xray::run(args),
        Command::Incidents(args) => cmd::incidents::run(args),
        Command::Context(args) => cmd::context::run(args),
        Command::Brief(args) => cmd::brief::run(args),
        Command::Chip(command) => cmd::chip::run(command),
        Command::Skills(args) => cmd::skills::run(args),
        Command::Session(command) => cmd::session::run(command),
        Command::Hook(command) => return cmd::hook::run(command),
        Command::Hooks(command) => cmd::hooks::run(command),
        Command::Config(command) => cmd::settings::run(command),
        Command::Accept(args) => cmd::accept::run(args),
        Command::Guard(command) => cmd::guard::run(command),
        Command::Runners(args) => cmd::runners::run(args),
        Command::Show(command) => cmd::show::run(command),
        Command::View(command) => cmd::view::run(command),
        Command::Log(args) => cmd::log::run(args),
        Command::Doctor(args) => cmd::doctor::run(args),
        Command::Dream(args) => return cmd::dream::run(args),
        Command::Lessons(args) => cmd::lessons::run(args),
        Command::Stats(command) => cmd::stats::run(command),
        Command::Review(args) => cmd::review::run(args),
        Command::Revert(args) => cmd::revert::run(args),
        Command::Eval(args) => cmd::eval::run(args),
        Command::Packs(command) => cmd::packs::run(command),
        Command::Schedule(command) => cmd::schedule::run(command),
        Command::Mcp(args) => cmd::mcp::run(args),
    };
    finish(result)
}

/// Who `command`'s messages are for ([`person`]). Agents run `hook`, `guard`,
/// `mcp`, the start block and the searches, and the commands a person
/// types alone (`chip write`, `skills set`) refuse an agent in words an agent
/// reads: all of those say `hippo` whatever the name. `--json` is data, not a
/// message.
fn voice(command: &Command) -> Voice {
    let voice = match command {
        Command::Start(_)
        | Command::Setup(_)
        | Command::Init(_)
        | Command::Add(_)
        | Command::Detect(_)
        | Command::Ingest(_)
        | Command::Config(_)
        | Command::Accept(_)
        | Command::Runners(_)
        | Command::Doctor(_)
        | Command::Dream(_)
        | Command::Stats(_)
        | Command::Review(_)
        | Command::Revert(_)
        | Command::Eval(_)
        | Command::Packs(_)
        | Command::Schedule(_)
        | Command::Hooks(_) => Voice::Person,
        Command::Mcp(args) => args.voice(),
        Command::Fleet(_)
        | Command::Resume(_)
        | Command::Xray(_)
        | Command::Incidents(_)
        | Command::Show(_)
        | Command::View(_)
        | Command::Lessons(_) => Voice::Reader,
        Command::Recall(_)
        | Command::Ask(_)
        | Command::Context(_)
        | Command::Brief(_)
        | Command::Chip(_)
        | Command::Skills(_)
        | Command::Session(_)
        | Command::Hook(_)
        | Command::Guard(_)
        | Command::Log(_) => Voice::Agent,
    };
    if voice == Voice::Person && std::env::args_os().any(|a| a == "--json") {
        Voice::Reader
    } else {
        voice
    }
}

/// `command` and its subcommands, with the program named as it was run:
/// the usage line, `--version`, and every help text that names the program.
/// Run as `hippo`, it is `command` unchanged.
fn in_the_name_run_as(command: clap::Command) -> clap::Command {
    let program = hippo_core::names::invoked();
    if program == hippo_core::names::PROGRAMS[0] {
        return command;
    }
    say_in(command.bin_name(program).display_name(program))
}

fn say_in(mut command: clap::Command) -> clap::Command {
    let say = |text: &clap::builder::StyledStr| person::say(&text.to_string()).into_owned();
    if let Some(about) = command.get_about().map(say) {
        command = command.about(about);
    }
    if let Some(about) = command.get_long_about().map(say) {
        command = command.long_about(about);
    }
    command = command.mut_args(|mut arg| {
        if let Some(help) = arg.get_help().map(say) {
            arg = arg.help(help);
        }
        if let Some(help) = arg.get_long_help().map(say) {
            arg = arg.long_help(help);
        }
        arg
    });
    let names: Vec<String> = command
        .get_subcommands()
        .map(|c| c.get_name().to_owned())
        .collect();
    for name in names {
        command = command.mut_subcommand(name, say_in);
    }
    command
}

/// A command's exit code, or its error on stderr and exit 1.
fn finish(result: anyhow::Result<ExitCode>) -> ExitCode {
    match result {
        Ok(code) => code,
        Err(err) => {
            eprintln!("{}", error_text(&err));
            ExitCode::FAILURE
        }
    }
}

/// An error as one message, with every control and bidirectional character
/// but line feed and tab written as `\u{..}`: a message may carry a file
/// name, a git line or an index field, and none may move the cursor.
fn error_text(err: &anyhow::Error) -> String {
    hippo_core::packs::escape_block(&format!("{err:#}"))
}

#[cfg(test)]
mod tests {
    use super::{error_text, Cli, GROUPS};
    use clap::CommandFactory;

    #[test]
    fn help_groups_hold_every_command_once() {
        let cmd = Cli::command();
        let mut grouped: Vec<&str> = GROUPS.iter().flat_map(|(_, n)| n.iter().copied()).collect();
        grouped.sort_unstable();
        let before = grouped.len();
        grouped.dedup();
        assert_eq!(before, grouped.len(), "a command is in two groups");
        let mut all: Vec<&str> = cmd.get_subcommands().map(|c| c.get_name()).collect();
        all.sort_unstable();
        assert_eq!(grouped, all);
    }

    #[test]
    fn an_error_prints_without_terminal_control_sequences() {
        let err = anyhow::anyhow!("a\u{1b}]0;pwned\u{7}b\u{1b}[2J\u{202e}c\nnext\tline");
        let text = error_text(&err);
        assert_eq!(
            text,
            "a\\u{1b}]0;pwned\\u{7}b\\u{1b}[2J\\u{202e}c\nnext\tline"
        );
    }
}
