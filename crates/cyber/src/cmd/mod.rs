//! One module per command.

pub mod accept;
pub mod add;
pub mod ask;
pub mod brief;
pub mod chip;
pub mod context;
pub mod detect;
pub mod doctor;
pub mod dream;
pub mod eval;
pub mod fleet;
pub mod guard;
pub mod hook;
pub mod hooks;
pub mod incidents;
pub mod ingest;
pub mod init;
pub mod lessons;
pub mod log;
pub mod mcp;
pub mod packs;
pub mod recall;
pub mod revert;
pub mod review;
pub mod runners;
pub mod schedule;
pub mod session;
pub mod settings;
pub mod setup;
pub mod show;
pub mod skills;
pub mod start;
pub mod stats;
pub mod view;
pub mod xray;

use anyhow::{bail, Result};
use cyber_core::config::{self, Config, Workspace};
use cyber_core::packs::install;

/// The configuration in `$CYBER_HOME` and the workspace it names: every
/// command finds the workspace this way, never from the current directory.
pub fn load() -> Result<(Config, Workspace)> {
    let config = Config::load()?;
    let workspace = Workspace::load(&config)?;
    Ok((config, workspace))
}

/// `text` with every run of whitespace, line breaks included, as one space.
pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The shortest prefix of session `id`, at least 8 characters, that no
/// other top-level session in `ids` starts with: what `cyber xray`, `cyber
/// show session` and `cyber resume` accept.
pub fn short_id(id: &str, ids: &[String]) -> String {
    let chars: Vec<(usize, char)> = id.char_indices().collect();
    for n in 8..chars.len() {
        let prefix = &id[..chars[n].0];
        let shared = ids
            .iter()
            .any(|o| o != id && !o.contains("-agent-") && o.starts_with(prefix));
        if !shared {
            return prefix.to_owned();
        }
    }
    id.to_owned()
}

/// A full session id, from an id or a unique prefix of an indexed
/// top-level session's id: the one rule of `cyber show session`, `cyber
/// xray` and `cyber resume`.
pub fn resolve_session(index: &cyber_core::index::Index, id: &str) -> Result<String> {
    if index.source(id)?.is_some() {
        return Ok(id.to_owned());
    }
    let mut found: Vec<String> = index
        .sources()?
        .into_keys()
        .filter(|k| k.starts_with(id) && !k.contains("-agent-"))
        .collect();
    found.sort();
    match found.len() {
        1 => Ok(found.remove(0)),
        0 => bail!(
            "no indexed session {id} (cyber fleet lists today's sessions, cyber show day <date> a day's)"
        ),
        n => bail!("{n} sessions start with {id}; give more of the id"),
    }
}

/// The configuration and its workspace when it names one: for the commands
/// that work on the agents' history alone (`ingest`, `show session`, `show
/// day`), which a history-only configuration supports.
pub fn load_history() -> Result<(Config, Option<Workspace>)> {
    let config = Config::load()?;
    let workspace = Workspace::load_optional(&config)?;
    Ok((config, workspace))
}

/// [`load`] for a command that writes a note or a shared record, or calls
/// a model: refused when the workspace's `cyber.toml` asks for a newer
/// cyber (`min_cyber_version`, or keys this one does not know).
pub fn load_for_write() -> Result<(Config, Workspace)> {
    let (config, workspace) = load()?;
    workspace.check_can_write()?;
    Ok((config, workspace))
}

/// [`load_recovered`] for a command that writes: refused as
/// [`load_for_write`] is, before any recovery runs.
pub fn load_recovered_for_write() -> Result<(Config, Workspace)> {
    let (_, workspace) = load()?;
    workspace.check_can_write()?;
    load_recovered()
}

/// [`load`], then finishes an interrupted pack update and prints what it
/// did: the first step of `cyber add` and of every `cyber packs` command
/// that works on installed packs.
pub fn load_recovered() -> Result<(Config, Workspace)> {
    let (config, workspace) = load()?;
    for line in install::recover(&workspace)? {
        println!("{line}");
    }
    Ok((config, workspace))
}

/// Prints `warning: <text>` when the dream job runs another binary than
/// this one (macOS only).
pub fn print_schedule_warning() {
    if !cfg!(target_os = "macos") {
        return;
    }
    let (Some(home), Ok(exe)) = (config::user_home(), std::env::current_exe()) else {
        return;
    };
    // Run through the `cyber` link, `exe` is the link on macOS: compare, and
    // name, the real file.
    let exe = std::fs::canonicalize(&exe).unwrap_or(exe);
    let agents = home.join("Library").join("LaunchAgents");
    if let Some(text) = install::schedule_warning(&agents, &exe) {
        println!("warning: {text}");
    }
}

/// Writes the path hooks name (`hooks::chosen_binary`: a stable link to
/// this binary, else its real path) to `$CYBER_HOME/bin-path` for the
/// plugins, saying so when it changed, and warning when no stable link
/// was found. A failure is a warning: the plugins then find cyber through
/// `PATH`, and `doctor` says so.
pub fn write_bin_path() {
    let home = cyber_core::config::home();
    match cyber_core::hooks::chosen_binary(&home) {
        Ok((bin, warning)) => {
            match cyber_core::hooks::write_bin_path(&home, &bin) {
                Ok(true) => println!(
                    "wrote {} ({})",
                    cyber_core::hooks::bin_path_file(&home).display(),
                    bin.display()
                ),
                Ok(false) => {}
                Err(e) => eprintln!("cyber: could not write bin-path: {e}"),
            }
            if let Some(cyber_core::hooks::Warning::UnlinkedBinary { path }) = warning {
                println!(
                    "warning: bin-path and the hooks cyber installs name {}, which may be a versioned folder an upgrade removes; link it into ~/.local/bin",
                    path.display()
                );
            }
        }
        Err(e) => eprintln!("cyber: could not find this binary's path: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::short_id;

    #[test]
    fn a_short_id_is_the_shortest_unique_prefix_of_eight_or_more() {
        let ids: Vec<String> = [
            "demo-t3-parent",
            "demo-t3-child1",
            "abcdef12-3456",
            "abcdef12-3456-agent-x",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(short_id("abcdef12-3456", &ids), "abcdef12");
        assert_eq!(short_id("demo-t3-parent", &ids), "demo-t3-p");
        assert_eq!(short_id("short", &ids), "short");
    }
}
