//! Where `hippo guard install` writes: each Claude Code account's user
//! settings (`<account>/settings.json`), Gemini CLI's
//! `~/.gemini/settings.json`, Codex's `$CODEX_HOME/hooks.json` and
//! Cursor's `~/.cursor/hooks.json`. Never a workspace's committed
//! `.claude/settings.json`: that would push the guard, its fail mode and
//! an absolute path onto every teammate.

use std::path::{Path, PathBuf};

use crate::hooks::{AgentDirs, GuardAgent};

/// Whether `dir` is a Claude Code profile: it holds `settings.json` or
/// `projects/`. An empty `~/.claude-*` folder is not one.
pub(crate) fn is_profile(dir: &Path) -> bool {
    dir.join("settings.json").is_file() || dir.join("projects").is_dir()
}

/// The `~/.claude-*` folders in the user's home, profiles or not.
fn claude_dash_folders(dirs: &AgentDirs) -> Vec<PathBuf> {
    let Some(home) = dirs.user_home.as_deref() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(home) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(".claude-"))
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect()
}

/// The Claude Code profile folders on this machine: `$CLAUDE_CONFIG_DIR`
/// when set and a folder, `~/.claude` when a folder, and every
/// `~/.claude-*` folder that holds `settings.json` or `projects/`.
pub fn claude_accounts(dirs: &AgentDirs) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(dir) = &dirs.claude_config_dir {
        if dir.is_dir() {
            out.push(dir.clone());
        }
    }
    if let Some(home) = &dirs.user_home {
        let default = home.join(".claude");
        if default.is_dir() {
            out.push(default);
        }
    }
    out.extend(
        claude_dash_folders(dirs)
            .into_iter()
            .filter(|p| is_profile(p)),
    );
    out.sort();
    out.dedup();
    out
}

/// The `~/.claude-*` folders [`claude_accounts`] leaves out, since they
/// hold neither `settings.json` nor `projects/`, for `status --all`.
pub fn claude_folders_skipped(dirs: &AgentDirs) -> Vec<PathBuf> {
    let kept = claude_accounts(dirs);
    let mut out: Vec<PathBuf> = claude_dash_folders(dirs)
        .into_iter()
        .filter(|p| !is_profile(p) && !kept.contains(p))
        .collect();
    out.sort();
    out
}

/// Every settings file the guard goes into for `agents`, with its agent.
pub fn targets(dirs: &AgentDirs, agents: &[GuardAgent]) -> Vec<(GuardAgent, PathBuf)> {
    let mut out = Vec::new();
    let in_home = |name: &str| {
        dirs.user_home
            .as_ref()
            .map(|h| h.join(name))
            .filter(|d| d.is_dir())
    };
    for agent in agents {
        match agent {
            GuardAgent::ClaudeCode => out.extend(
                claude_accounts(dirs)
                    .into_iter()
                    .map(|a| (*agent, crate::hooks::claude_settings_path(&a))),
            ),
            GuardAgent::Gemini => {
                if let Some(dir) = in_home(".gemini") {
                    out.push((*agent, dir.join("settings.json")));
                }
            }
            GuardAgent::Cursor => {
                if let Some(dir) = in_home(".cursor") {
                    out.push((*agent, dir.join("hooks.json")));
                }
            }
            GuardAgent::Codex => {
                if let Some(dir) = dirs.codex_home.as_ref().filter(|d| d.is_dir()) {
                    out.push((*agent, crate::hooks::codex_hooks_path(dir)));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn only_folders_that_are_profiles_count() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("home");
        for d in [
            ".claude",
            ".claude-empty",
            ".claude-work/projects",
            ".claude-client",
        ] {
            fs::create_dir_all(home.join(d)).unwrap();
        }
        fs::write(home.join(".claude-client/settings.json"), "{}").unwrap();
        // A file, not a folder.
        fs::write(home.join(".claude-notes"), "").unwrap();
        let configured = t.path().join("elsewhere/claude");
        fs::create_dir_all(&configured).unwrap();
        let dirs = AgentDirs {
            user_home: Some(home.clone()),
            claude_config_dir: Some(configured.clone()),
            codex_home: Some(t.path().join("no-codex")),
        };
        let mut want = vec![
            configured,
            home.join(".claude"),
            home.join(".claude-client"),
            home.join(".claude-work"),
        ];
        want.sort();
        assert_eq!(claude_accounts(&dirs), want);
        assert_eq!(claude_folders_skipped(&dirs), [home.join(".claude-empty")]);
        // No Codex home on disk, no `.gemini`: no target for them.
        let t = targets(&dirs, &[GuardAgent::Codex, GuardAgent::Gemini]);
        assert!(t.is_empty(), "{t:?}");
        // No home at all: nothing but the configured folder.
        let bare = AgentDirs {
            claude_config_dir: dirs.claude_config_dir.clone(),
            ..AgentDirs::default()
        };
        assert_eq!(claude_accounts(&bare).len(), 1);
        assert!(targets(&AgentDirs::default(), &GuardAgent::ALL).is_empty());
    }
}
