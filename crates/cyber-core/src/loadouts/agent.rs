use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::model::candidates_on;
use crate::packs::escape;
use crate::skills::{claude_version, run_version, Failure, Lookup, Version, MIN_VERSION};

pub const MIN_CODEX: Version = Version {
    major: 0,
    minor: 177,
    patch: 3,
};

const VERSION_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Program {
    Claude,
    Codex,
}

impl Program {
    pub const ALL: [Program; 2] = [Program::Claude, Program::Codex];

    pub fn name(self) -> &'static str {
        match self {
            Program::Claude => "claude",
            Program::Codex => "codex",
        }
    }

    pub fn minimum(self) -> Version {
        match self {
            Program::Claude => MIN_VERSION,
            Program::Codex => MIN_CODEX,
        }
    }
}

pub fn find(program: Program, path: &str, own: Option<&Path>) -> Option<PathBuf> {
    let own = own.map(|p| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()));
    candidates_on(program.name(), path)
        .filter(|candidate| executable(candidate))
        .find(|candidate| match &own {
            Some(own) => std::fs::canonicalize(candidate).is_ok_and(|real| real != *own),
            None => true,
        })
}

fn executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    NotFound,
    Ready { path: PathBuf, version: Version },
    TooOld { path: PathBuf, version: Version },
    Unreadable { path: PathBuf, why: String },
}

pub fn status(program: Program, path: &str, own: Option<&Path>) -> Status {
    let Some(found) = find(program, path, own) else {
        return Status::NotFound;
    };
    let version = match program {
        Program::Claude => claude_version(
            &found,
            &Lookup {
                user_home: None,
                fixed: Vec::new(),
                shell: None,
                timeout: VERSION_TIMEOUT,
            },
        ),
        Program::Codex => codex_version(&found),
    };
    match version {
        Ok(version) if version >= program.minimum() => Status::Ready {
            path: found,
            version,
        },
        Ok(version) => Status::TooOld {
            path: found,
            version,
        },
        Err(why) => Status::Unreadable {
            path: found,
            why: match why {
                Failure::Timeout => "did not say its version within a moment".to_owned(),
                Failure::Run(e) => format!("could not be run: {}", escape(&e)),
                Failure::Unreadable => "did not say a version cyber can read".to_owned(),
            },
        },
    }
}

fn codex_version(path: &Path) -> Result<Version, Failure> {
    let out = run_version(path, &["--version"], VERSION_TIMEOUT)?;
    String::from_utf8_lossy(&out)
        .lines()
        .find_map(parse_codex_line)
        .ok_or(Failure::Unreadable)
}

pub fn parse_codex_line(line: &str) -> Option<Version> {
    let number = line.split_whitespace().last()?;
    let core = number.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let mut next = || -> Option<u32> {
        let part = parts.next()?;
        (!part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
            .then(|| part.parse().ok())
            .flatten()
    };
    let version = Version {
        major: next()?,
        minor: next()?,
        patch: next()?,
    };
    parts.next().is_none().then_some(version)
}
