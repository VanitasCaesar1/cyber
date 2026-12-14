mod entry;
mod files;
mod map;
mod plan;
mod policy;
mod rule;
mod sudo;
mod write;

#[cfg(test)]
mod entry_tests;
#[cfg(test)]
mod policy_tests;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

pub use entry::{production, resolve, Course, Entry, Gate, Mapped};
pub use files::{
    claude_drop_in, claude_plugin_tree, codex_entries, codex_merge, codex_pin, codex_remove,
    is_managed_ours, ClaudePluginTree, CodexEntries, MARKETPLACE_NAME, PLUGIN_NAME, PLUGIN_ROOT,
};
pub use map::{Created, MappedUser, NodeMap};
pub use plan::{expected_hashes, plan, Change, ManagedPlan, UserArg};
pub use policy::{
    policy, AgentPolicy, PlistReader, PlutilReader, PolicyUser, PolicyWhy, PLUTIL, PLUTIL_TIMEOUT,
};
pub(crate) use rule::geteuid;
pub use rule::{Account, Accounts, AccountsByUid, SystemAccounts};
pub use sudo::{parse_sudo_list, sudo_without_password};
pub use write::{install, uninstall, InstallError, Installed, Uninstalled};

pub const NODE_MAP: &str = "/opt/cyber/managed.toml";

pub const BIN_DIR: &str = "/opt/cyber/bin";

pub const FILE_MODE: u32 = 0o644;

pub const DIR_MODE: u32 = 0o755;

const DROP_IN_NAME: &str = "50-cyber-fleet.json";
const MACOS_CLAUDE_DIR: &str = "Library/Application Support/ClaudeCode";
const LINUX_CLAUDE_DIR: &str = "etc/claude-code";
const SYSTEM_LINKS: [&str; 3] = ["etc", "var", "tmp"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ManagedAgent {
    ClaudeCode,
    Codex,
}

impl ManagedAgent {
    pub const ALL: [ManagedAgent; 2] = [ManagedAgent::ClaudeCode, ManagedAgent::Codex];

    pub fn name(self) -> &'static str {
        match self {
            ManagedAgent::ClaudeCode => "claude-code",
            ManagedAgent::Codex => "codex",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    pub root: PathBuf,
    pub system_links: bool,
    pub node_map: PathBuf,
    pub plugin_root: PathBuf,
    pub marketplace: PathBuf,
    pub plugin_json: PathBuf,
    pub plugin_hooks: PathBuf,
    pub claude_dir: PathBuf,
    pub claude_managed_settings: PathBuf,
    pub drop_in_dir: PathBuf,
    pub drop_in: PathBuf,
    pub codex_dir: PathBuf,
    pub codex_hooks: PathBuf,
    pub codex_pin: PathBuf,
    pub plist_dir: PathBuf,
}

impl Paths {
    pub fn under(root: &Path) -> Paths {
        Paths::under_for(root, cfg!(target_os = "macos"))
    }

    pub fn under_for(root: &Path, macos: bool) -> Paths {
        let at = |absolute: &str| root.join(absolute.trim_start_matches('/'));
        let claude_dir = root.join(if macos {
            MACOS_CLAUDE_DIR
        } else {
            LINUX_CLAUDE_DIR
        });
        let drop_in_dir = claude_dir.join("managed-settings.d");
        let plugin_root = at(files::PLUGIN_ROOT);
        let codex_dir = root.join("etc/codex");
        Paths {
            root: root.to_path_buf(),
            system_links: macos,
            node_map: at(NODE_MAP),
            marketplace: plugin_root.join(".claude-plugin/marketplace.json"),
            plugin_json: plugin_root
                .join(files::PLUGIN_NAME)
                .join(".claude-plugin/plugin.json"),
            plugin_hooks: plugin_root
                .join(files::PLUGIN_NAME)
                .join("hooks/hooks.json"),
            plugin_root,
            claude_managed_settings: claude_dir.join("managed-settings.json"),
            drop_in: drop_in_dir.join(DROP_IN_NAME),
            drop_in_dir,
            claude_dir,
            codex_hooks: codex_dir.join("hooks.json"),
            codex_pin: codex_dir.join("requirements.toml"),
            codex_dir,
            plist_dir: root.join("Library/Managed Preferences"),
        }
    }

    pub fn system() -> Paths {
        Paths::under(Path::new("/"))
    }

    pub fn claude_plist(&self) -> PathBuf {
        self.plist_dir.join("com.anthropic.claudecode.plist")
    }

    pub fn codex_plist(&self) -> PathBuf {
        self.plist_dir.join("com.openai.codex.plist")
    }

    pub fn user_plist(&self, user: &str, file: &str) -> PathBuf {
        self.plist_dir.join(user).join(file)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Env {
    pub euid: u32,
    pub trusted_owner: u32,
}

impl Env {
    pub fn production() -> Env {
        Env {
            euid: rule::geteuid(),
            trusted_owner: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error("this step must run as root")]
    NotRoot,
    #[error("no such user: {0}")]
    UnknownUser(String),
    #[error("the binary {} does not pass the path rule (it must be a root-owned regular file nobody else can write)", .0.display())]
    WritableBinary(PathBuf),
    #[error("{} is not owned by root or can be written by group or other", .0.display())]
    WritableFolder(PathBuf),
    #[error("{} is a symlink", .0.display())]
    Symlink(PathBuf),
    #[error("{} exists with content Cyber did not write", .0.display())]
    ForeignFile(PathBuf),
}
