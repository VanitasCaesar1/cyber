use std::path::{Path, PathBuf};

use serde::Serialize;
use time::OffsetDateTime;
use walkdir::WalkDir;

use crate::adapters;
use crate::config::expand_tilde;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Dir {
    pub path: PathBuf,
    pub display: String,
    pub tool: &'static str,
    pub profile: Option<String>,
    pub files: u64,
    pub bytes: u64,
    #[serde(with = "time::serde::rfc3339::option")]
    pub newest: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub oldest: Option<OffsetDateTime>,
    pub excluded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Root {
    pub pattern: String,
    pub dirs: Vec<Dir>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Unsupported {
    pub name: &'static str,
    pub path: &'static str,
    pub present: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Detected {
    pub roots: Vec<Root>,
    pub unsupported: Vec<Unsupported>,
}

impl Detected {
    pub fn mark_excluded(&mut self, exclude_roots: &[String]) {
        let excluded: Vec<PathBuf> = exclude_roots
            .iter()
            .map(|e| PathBuf::from(expand_tilde(e)))
            .collect();
        for root in &mut self.roots {
            for dir in &mut root.dirs {
                dir.excluded = adapters::is_excluded(&dir.path, &excluded);
            }
        }
    }
}

const UNSUPPORTED: [(&str, &str); 0] = [];

pub fn detect(patterns: &[String], cyber_home: &Path, user_home: Option<&Path>) -> Detected {
    let adapters = adapters::all();
    let model_runs = cyber_home.join("model-runs");
    let tilde = |path: &Path| -> String {
        match user_home.and_then(|home| path.strip_prefix(home).ok()) {
            Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
            Some(rest) => format!("~/{}", rest.display()),
            None => path.display().to_string(),
        }
    };
    let mut seen: Vec<PathBuf> = Vec::new();
    let mut roots = Vec::new();
    for pattern in patterns {
        let expanded = expand_tilde(pattern);
        let mut matched: Vec<PathBuf> = match glob::glob(&expanded) {
            Ok(paths) => paths.flatten().filter(|p| p.is_dir()).collect(),
            Err(_) => Vec::new(),
        };
        matched.sort();
        let mut dirs = Vec::new();
        for path in matched {
            if seen.contains(&path) {
                continue;
            }
            seen.push(path.clone());
            let mut dir = Dir {
                display: tilde(&path),
                tool: tool_of(&path),
                profile: None,
                files: 0,
                bytes: 0,
                newest: None,
                oldest: None,
                excluded: false,
                path,
            };
            let (mut claude, mut codex, mut dsh, mut opencode) = (0u64, 0u64, 0u64, 0u64);
            let (mut muse, mut command_code, mut cursor, mut gemini) = (0u64, 0u64, 0u64, 0u64);
            let entries = WalkDir::new(&dir.path)
                .into_iter()
                .filter_entry(|e| !e.path().starts_with(&model_runs) && adapters::descend(e));
            for entry in entries.flatten() {
                if !entry.file_type().is_file() {
                    continue;
                }
                let Some(adapter) = adapters.iter().find(|a| a.file_matches(entry.path())) else {
                    continue;
                };
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                let times: Vec<Option<OffsetDateTime>> = match adapter.sessions_in(entry.path()) {
                    Some(listed) => listed
                        .map(|l| l.into_iter().map(|l| l.modified).collect())
                        .unwrap_or_default(),
                    None => vec![meta.modified().ok().map(OffsetDateTime::from)],
                };
                let n = times.len() as u64;
                match adapter.tool().as_str() {
                    "codex" => codex += n,
                    "dsh" => dsh += n,
                    "opencode" => opencode += n.max(1),
                    "muse" => muse += n,
                    "command-code" => command_code += n,
                    "cursor" => cursor += n,
                    "gemini" => gemini += n,
                    _ => claude += n,
                }
                dir.files += n;
                dir.bytes += meta.len();
                for at in times.into_iter().flatten() {
                    dir.newest = Some(dir.newest.map_or(at, |n| n.max(at)));
                    dir.oldest = Some(dir.oldest.map_or(at, |o| o.min(at)));
                }
            }
            let others = claude + codex + dsh + muse + command_code + cursor + gemini;
            if opencode + others > 0 {
                dir.tool = if opencode > 0 && others == 0 {
                    "opencode"
                } else if gemini
                    > claude
                        .max(codex)
                        .max(dsh)
                        .max(muse)
                        .max(command_code)
                        .max(cursor)
                {
                    "gemini"
                } else if cursor > claude.max(codex).max(dsh).max(muse).max(command_code) {
                    "cursor"
                } else if command_code > claude.max(codex).max(dsh).max(muse) {
                    "command-code"
                } else if muse > claude.max(codex).max(dsh) {
                    "muse"
                } else if dsh > claude.max(codex) {
                    "dsh"
                } else if codex > claude {
                    "codex"
                } else {
                    "claude-code"
                };
            }
            if dir.tool == "claude-code" {
                dir.profile = crate::rollup::profile_of("claude-code", &dir.path);
            }
            dirs.push(dir);
        }
        roots.push(Root {
            pattern: pattern_display(pattern, user_home),
            dirs,
        });
    }
    let unsupported = UNSUPPORTED
        .iter()
        .map(|&(name, path)| Unsupported {
            name,
            path,
            present: Path::new(&expand_tilde(path)).is_dir(),
        })
        .collect();
    Detected { roots, unsupported }
}

fn tool_of(path: &Path) -> &'static str {
    if path.components().any(|c| c.as_os_str() == ".codex") {
        "codex"
    } else if path.components().any(|c| c.as_os_str() == ".dsh") {
        "dsh"
    } else if path.components().any(|c| c.as_os_str() == ".commandcode") {
        "command-code"
    } else if path.components().any(|c| c.as_os_str() == ".gemini") {
        "gemini"
    } else if path.components().any(|c| c.as_os_str() == ".cursor") {
        "cursor"
    } else if path.file_name().is_some_and(|n| n == "opencode") {
        "opencode"
    } else if path.file_name().is_some_and(|n| n == "sessions")
        && path
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|n| n == "muse")
    {
        "muse"
    } else {
        "claude-code"
    }
}

fn pattern_display(pattern: &str, user_home: Option<&Path>) -> String {
    match user_home.and_then(|h| h.to_str()) {
        Some(home) if !home.is_empty() => match pattern.strip_prefix(home) {
            Some(rest) if rest.starts_with('/') => format!("~{rest}"),
            _ => pattern.to_owned(),
        },
        _ => pattern.to_owned(),
    }
}

impl Detected {
    pub fn dirs(&self) -> impl Iterator<Item = &Dir> {
        self.roots.iter().flat_map(|r| r.dirs.iter())
    }

    pub fn files(&self) -> u64 {
        self.dirs().map(|d| d.files).sum()
    }

    pub fn bytes(&self) -> u64 {
        self.dirs().map(|d| d.bytes).sum()
    }

    pub fn span(&self) -> Option<(OffsetDateTime, OffsetDateTime)> {
        let oldest = self.dirs().filter_map(|d| d.oldest).min()?;
        let newest = self.dirs().filter_map(|d| d.newest).max()?;
        Some((oldest, newest))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn counts_transcripts_per_profile() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let claude = home.join(".claude/projects/-w");
        let work = home.join(".claude-work/projects/-w/abc/subagents");
        let codex = home.join(".codex/sessions/2026/11/09");
        let empty = home.join(".claude-empty/projects");
        let dsh = home.join(".dsh/sessions/--w--/s1");
        for d in [&claude, &work, &codex, &empty, &dsh] {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(claude.join("a.jsonl"), "12345").unwrap();
        fs::write(claude.join("notes.txt"), "not a transcript").unwrap();
        fs::write(work.join("agent-1.jsonl"), "1").unwrap();
        fs::write(work.join("../../b.jsonl"), "12").unwrap();
        fs::write(codex.join("rollout-2026-11-09T01-00-00-x.jsonl"), "123").unwrap();
        fs::write(dsh.join("session.v4.jsonl.zstd"), "1234").unwrap();
        fs::write(dsh.join("session.v3.jsonl"), "older").unwrap();
        fs::write(dsh.join("session.lock"), "").unwrap();
        let cyber = home.join(".claude-cyber");
        fs::create_dir_all(cyber.join("projects/model-runs")).unwrap();
        fs::write(cyber.join("projects/model-runs/m.jsonl"), "x").unwrap();
        fs::create_dir_all(home.join(".gemini")).unwrap();

        let patterns = [
            format!("{}/.claude*/projects", home.display()),
            format!("{}/.codex/sessions", home.display()),
            format!("{}/.dsh/sessions", home.display()),
        ];
        let found = detect(&patterns, &cyber.join("projects"), Some(home));
        assert_eq!(found.roots.len(), 3);
        assert_eq!(found.roots[0].pattern, "~/.claude*/projects");
        let rows: Vec<(&str, Option<&str>, u64, u64)> = found
            .dirs()
            .map(|d| (d.display.as_str(), d.profile.as_deref(), d.files, d.bytes))
            .collect();
        assert_eq!(
            rows,
            [
                ("~/.claude/projects", Some("default"), 1, 5),
                ("~/.claude-cyber/projects", Some("cyber"), 0, 0),
                ("~/.claude-empty/projects", Some("empty"), 0, 0),
                ("~/.claude-work/projects", Some("work"), 2, 3),
                ("~/.codex/sessions", None, 1, 3),
                ("~/.dsh/sessions", None, 1, 4),
            ]
        );
        assert_eq!(found.roots[1].dirs[0].tool, "codex");
        assert_eq!(found.roots[2].dirs[0].tool, "dsh");
        assert_eq!(found.files(), 5);
        assert_eq!(found.bytes(), 15);
        assert!(found.span().is_some());
        assert!(found.unsupported.is_empty());
        let json = serde_json::to_value(&found).unwrap();
        assert_eq!(json["roots"][0]["dirs"][0]["files"], 1);
    }

    #[test]
    fn an_opencode_database_counts_its_sessions() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let db = crate::adapters::opencode::tests::sessions(&home.join(".local/share"));
        let repo = db.parent().unwrap().join("repos/r");
        fs::create_dir_all(&repo).unwrap();
        fs::write(repo.join("x.jsonl"), "{}").unwrap();
        let patterns = [format!("{}/.local/share/opencode", home.display())];
        let found = detect(&patterns, &home.join(".cyber"), Some(home));
        let dir = &found.roots[0].dirs[0];
        assert_eq!(dir.display, "~/.local/share/opencode");
        assert_eq!(dir.tool, "opencode");
        assert_eq!(dir.profile, None);
        assert_eq!(dir.files, 7);
        assert_eq!(dir.bytes, fs::metadata(&db).unwrap().len());
        assert!(dir.newest.is_some() && dir.oldest < dir.newest);
        assert!(!found.unsupported.iter().any(|u| u.name == "OpenCode"));
    }
}
