use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context as _, Result};
use cyber_core::records::Tool;
use cyber_core::sessions;

#[derive(clap::Subcommand)]
pub enum Command {
    #[command(about = "Write a declared session record, or reopen one")]
    Start {
        #[arg(help = "The tool the session runs in")]
        #[arg(long, value_enum)]
        tool: ToolName,
        #[arg(help = "The tool's session id")]
        #[arg(long)]
        session: String,
        #[arg(help = "What the session is for")]
        #[arg(long)]
        task: Option<String>,
        #[command(flatten)]
        pick: super::WorkspacePick,
    },
    #[command(about = "End a declared session")]
    End {
        #[arg(long)]
        session: String,
        #[arg(help = "A note the session touched, relative to the workspace (repeatable)")]
        #[arg(long = "note")]
        notes: Vec<PathBuf>,
        #[arg(help = "A Markdown handoff naming notes with [[...]] links: a file, or - for stdin")]
        #[arg(long)]
        handoff: Option<String>,
        #[arg(help = "Why the session changed no note")]
        #[arg(long)]
        no_change: Option<String>,
        #[command(flatten)]
        pick: super::WorkspacePick,
    },
}

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum ToolName {
    ClaudeCode,
    Codex,
    Dsh,
    #[value(name = "opencode")]
    OpenCode,
    Muse,
    CommandCode,
    Cursor,
    Gemini,
}

pub fn run(command: Command) -> Result<ExitCode> {
    match command {
        Command::Start {
            tool,
            session,
            task,
            pick,
        } => {
            let (_, workspace) = super::load_in(&pick)?;
            let tool = match tool {
                ToolName::ClaudeCode => Tool::ClaudeCode,
                ToolName::Codex => Tool::Codex,
                ToolName::Dsh => Tool::Dsh,
                ToolName::OpenCode => Tool::OpenCode,
                ToolName::Muse => Tool::Muse,
                ToolName::CommandCode => Tool::CommandCode,
                ToolName::Cursor => Tool::Cursor,
                ToolName::Gemini => Tool::Gemini,
            };
            sessions::start(&workspace, tool, &session, task.as_deref())?;
        }
        Command::End {
            session,
            notes,
            handoff,
            no_change,
            pick,
        } => {
            let (_, workspace) = super::load_in(&pick)?;
            let handoff = match handoff.as_deref() {
                None => None,
                Some("-") => {
                    let mut text = String::new();
                    io::stdin()
                        .read_to_string(&mut text)
                        .context("reading the handoff from stdin")?;
                    Some(text)
                }
                Some(file) => {
                    Some(fs::read_to_string(file).with_context(|| format!("reading {file}"))?)
                }
            };
            sessions::end(
                &workspace,
                &session,
                &notes,
                handoff.as_deref(),
                no_change.as_deref(),
            )?;
        }
    }
    Ok(ExitCode::SUCCESS)
}
