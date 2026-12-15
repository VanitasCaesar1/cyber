pub mod accept;
pub mod add;
pub mod add_loadout;
pub mod app;
pub mod ask;
pub mod brief;
pub mod chip;
pub mod context;
pub mod detect;
pub mod digest;
pub mod doctor;
pub mod dream;
pub mod eval;
pub mod fleet;
pub mod fleet_admin;
pub mod fleet_hooks;
pub mod guard;
pub mod home;
pub mod hook;
pub mod hooks;
pub mod incidents;
pub mod ingest;
pub mod init;
pub mod launch;
pub mod lessons;
pub mod loadout;
pub mod log;
pub mod mcp;
pub mod onboard;
pub mod packs;
pub mod recall;
pub mod remember;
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
pub mod verbs;
pub mod view;
pub mod xray;

use anyhow::{bail, Result};
use cyber_core::config::{self, Config, Workspace};
use cyber_core::packs::install;

#[derive(clap::Args, Clone, Debug, Default)]
pub struct WorkspacePick {
    #[arg(
        help = "The workspace to work in, one of the home's (the one serving the current folder, else the only one, when not given)"
    )]
    #[arg(long = "workspace", value_name = "PATH")]
    pub workspace: Option<std::path::PathBuf>,
}

fn listed(entries: &[config::Entry]) -> String {
    entries
        .iter()
        .map(|e| format!("  {}", visible(&e.path.display().to_string())))
        .collect::<Vec<_>>()
        .join("\n")
}

fn same_folder(a: &std::path::Path, b: &std::path::Path) -> bool {
    a == b
        || matches!(
            (std::fs::canonicalize(a), std::fs::canonicalize(b)),
            (Ok(a), Ok(b)) if a == b
        )
}

impl WorkspacePick {
    pub fn named(path: &std::path::Path) -> WorkspacePick {
        WorkspacePick {
            workspace: Some(path.to_path_buf()),
        }
    }

    fn pick<'a>(
        &self,
        config: &'a Config,
        cwd: &std::path::Path,
    ) -> Result<Option<&'a config::Entry>> {
        let entries = &config.workspaces;
        if let Some(given) = &self.workspace {
            let given = match given.to_str() {
                Some(text) => config::expand_tilde_in(text, config::user_home().as_deref())
                    .unwrap_or_else(|| given.clone()),
                None => given.clone(),
            };
            return match entries.iter().find(|e| same_folder(&e.path, &given)) {
                Some(entry) => Ok(Some(entry)),
                None if entries.is_empty() => bail!(
                    "{} is not a workspace of this home: no workspace is set up (cyber init sets one up)",
                    visible(&given.display().to_string())
                ),
                None => bail!(
                    "{} is not a workspace of this home; --workspace takes one of:\n{}",
                    visible(&given.display().to_string()),
                    listed(entries)
                ),
            };
        }
        match entries.len() {
            0 => return Ok(None),
            1 => return Ok(entries.first()),
            _ => {}
        }
        let serving = cyber_core::scope::resolve(entries, cwd, config::user_home().as_deref())
            .workspace
            .and_then(|path| entries.iter().find(|e| e.path == path));
        match serving {
            Some(entry) => Ok(Some(entry)),
            None => bail!(
                "this home has {} workspaces and none serves {}; name one with --workspace <path>:\n{}",
                entries.len(),
                visible(&cwd.display().to_string()),
                listed(entries)
            ),
        }
    }

    pub fn entry(&self, config: &Config, cwd: &std::path::Path) -> Result<Option<config::Entry>> {
        Ok(self.pick(config, cwd)?.cloned())
    }
}

fn load_config_for(
    pick: &WorkspacePick,
    cwd: &std::path::Path,
) -> Result<(Config, Option<config::Entry>)> {
    let mut config = Config::load()?;
    let entry = pick.entry(&config, cwd)?;
    if let Some(entry) = &entry {
        config.workspace = Some(entry.path.clone());
    }
    Ok((config, entry))
}

pub fn load_in(pick: &WorkspacePick) -> Result<(Config, Workspace)> {
    load_at(pick, &std::env::current_dir().unwrap_or_default())
}

pub fn load_at(pick: &WorkspacePick, cwd: &std::path::Path) -> Result<(Config, Workspace)> {
    let (config, entry) = load_config_for(pick, cwd)?;
    let entry = entry.ok_or(cyber_core::error::Error::NoWorkspace)?;
    let workspace = Workspace::load_entry(&config, &entry)?;
    Ok((config, workspace))
}

pub fn load() -> Result<(Config, Workspace)> {
    load_in(&WorkspacePick::default())
}

pub fn home_workspace(config: &Config) -> Option<Workspace> {
    let cwd = std::env::current_dir().unwrap_or_default();
    let entry = WorkspacePick::default()
        .entry(config, &cwd)
        .ok()
        .flatten()
        .or_else(|| config.workspace_entries().into_iter().next())?;
    Workspace::load_entry(config, &entry).ok()
}

pub fn loaded_workspaces(config: &Config) -> (Vec<Workspace>, Vec<String>) {
    let mut loaded = Vec::new();
    let mut skipped = Vec::new();
    for (entry, result) in Workspace::load_all(config) {
        match result {
            Ok(ws) => loaded.push(ws),
            Err(err) => skipped.push(format!(
                "{} skipped: {}",
                visible(&entry.path.display().to_string()),
                visible(&err.to_string())
            )),
        }
    }
    (loaded, skipped)
}

pub const RECEIPTS_LISTED: &str =
    "cyber view morning lists the changes applied overnight with their receipts, and cyber show note <path> lists a note's";

pub fn parse_id(text: &str, kind: &str, lists: &str) -> Result<ulid::Ulid> {
    text.parse().map_err(|_| {
        anyhow::anyhow!(
            "not a {kind} id: {text}; a {kind} id is 26 letters and digits, such as 01M6X6VZNTGPYXYWFBCW5RQFXH, and {lists}"
        )
    })
}

pub fn one_line(text: &str) -> String {
    visible(&text.split_whitespace().collect::<Vec<_>>().join(" "))
}

pub use cyber_view::text::visible;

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
        n => bail!("{n} sessions start with {id}; {}", more_of_the_id(&found)),
    }
}

const CANDIDATES_SHOWN: usize = 5;

fn more_of_the_id(found: &[String]) -> String {
    let shown: Vec<String> = found
        .iter()
        .take(CANDIDATES_SHOWN)
        .map(|id| one_line(&short_id(id, found)))
        .collect();
    let more = match found.len().saturating_sub(CANDIDATES_SHOWN) {
        0 => String::new(),
        n => format!(" and {n} more"),
    };
    format!("give more of the id, such as {}{more}", shown.join(", "))
}

pub fn load_history_in(pick: &WorkspacePick) -> Result<(Config, Option<Workspace>)> {
    let cwd = std::env::current_dir().unwrap_or_default();
    let (config, entry) = load_config_for(pick, &cwd)?;
    let workspace = match entry {
        Some(entry) => Some(Workspace::load_entry(&config, &entry)?),
        None => None,
    };
    Ok((config, workspace))
}

pub fn load_history() -> Result<(Config, Option<Workspace>)> {
    let config = Config::load()?;
    let workspace = Workspace::load_optional(&config)?;
    Ok((config, workspace))
}

pub fn load_for_write_in(pick: &WorkspacePick) -> Result<(Config, Workspace)> {
    let (config, workspace) = load_in(pick)?;
    workspace.check_can_write()?;
    Ok((config, workspace))
}

pub fn load_for_write() -> Result<(Config, Workspace)> {
    load_for_write_in(&WorkspacePick::default())
}

pub fn load_recovered_for_write_in(pick: &WorkspacePick) -> Result<(Config, Workspace)> {
    let (_, workspace) = load_in(pick)?;
    workspace.check_can_write()?;
    load_recovered_in(pick)
}

pub fn load_recovered_in(pick: &WorkspacePick) -> Result<(Config, Workspace)> {
    let (config, workspace) = load_in(pick)?;
    for line in install::recover(&workspace)? {
        println!("{line}");
    }
    Ok((config, workspace))
}

pub fn print_schedule_warning() {
    if !cfg!(target_os = "macos") {
        return;
    }
    let (Some(home), Ok(exe)) = (config::user_home(), std::env::current_exe()) else {
        return;
    };
    let exe = std::fs::canonicalize(&exe).unwrap_or(exe);
    let agents = home.join("Library").join("LaunchAgents");
    if let Some(text) = install::schedule_warning(&agents, &exe) {
        println!("warning: {text}");
    }
}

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
    use super::{more_of_the_id, short_id};

    #[test]
    fn an_ambiguous_prefix_lists_a_few_candidates_and_counts_the_rest() {
        let few: Vec<String> = ["demo-aaaa1111", "demo-bbbb2222"]
            .map(String::from)
            .to_vec();
        assert_eq!(
            more_of_the_id(&few),
            "give more of the id, such as demo-aaa, demo-bbb"
        );
        let many: Vec<String> = (0..8).map(|n| format!("demo-session-{n}")).collect();
        assert_eq!(
            more_of_the_id(&many),
            "give more of the id, such as demo-session-0, demo-session-1, demo-session-2, demo-session-3, demo-session-4 and 3 more"
        );
        let hostile = vec!["demo-\u{1b}[2Jx".to_owned(), "demo-y".to_owned()];
        assert!(!more_of_the_id(&hostile).contains('\u{1b}'));
    }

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
