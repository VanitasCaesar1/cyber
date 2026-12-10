//! Which `claude` is installed and which version it is
//! (`docs/designs/skill-toggles.md`, "The version check").
//!
//! A macOS app started from Finder gets launchd's `PATH`, which holds no
//! `claude`, so the lookup tries fixed install paths first and the person's
//! login shell last. Every program it runs has a timeout. hippo sends
//! nothing: the only thing it does is run `<claude> --version` and read one
//! line. A `claude` it can't find, can't run in time or can't read is a
//! reason to leave the skills read-only, never a guess.

use std::fmt;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use wait_timeout::ChildExt as _;

/// A Claude Code version, `X.Y.Z`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

/// The release whose changelog says "`skillOverrides` setting now works".
/// Below it hippo never writes the key.
pub const MIN_VERSION: Version = Version {
    major: 2,
    minor: 1,
    patch: 129,
};

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl Version {
    /// The version in `X.Y.Z (Claude Code)`; `None` for any other text.
    pub(super) fn parse_line(line: &str) -> Option<Version> {
        let (number, rest) = line.trim().split_once(' ')?;
        if rest.trim() != "(Claude Code)" {
            return None;
        }
        let mut parts = number.split('.');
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
}

/// Where to look for `claude`, and how long to wait. [`Lookup::system`] is
/// this machine's; tests give their own, so nothing reads the real install.
#[derive(Debug, Clone)]
pub struct Lookup {
    /// The user's home folder: `~/.local/bin/claude` and
    /// `~/.claude/local/claude` are under it.
    pub user_home: Option<PathBuf>,
    /// Homebrew's and npm's usual global folders, tried after
    /// `~/.local/bin`.
    pub fixed: Vec<PathBuf>,
    /// The person's login shell, asked last.
    pub shell: Option<PathBuf>,
    /// The longest any one program may run.
    pub timeout: Duration,
}

impl Lookup {
    /// The lookup for this machine: `$SHELL`, the two fixed folders and a
    /// 2-second timeout.
    pub fn system() -> Lookup {
        Lookup {
            user_home: crate::config::user_home(),
            fixed: vec![
                PathBuf::from("/opt/homebrew/bin/claude"),
                PathBuf::from("/usr/local/bin/claude"),
            ],
            shell: std::env::var_os("SHELL")
                .filter(|s| !s.is_empty())
                .map(PathBuf::from),
            timeout: Duration::from_secs(2),
        }
    }
}

/// Why the version of a `claude` that was found couldn't be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// It didn't answer within the timeout.
    Timeout,
    /// It didn't run, or ran and failed.
    Run(String),
    /// Its output has no `X.Y.Z (Claude Code)` line.
    Unreadable,
}

/// What looking for Claude Code found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Check {
    /// A `claude` at `path` that says it is `version`, 2.1.129 or later.
    Ready { path: PathBuf, version: Version },
    /// No `claude` at any of the places looked.
    NotFound,
    /// A `claude` that is older than [`MIN_VERSION`].
    TooOld { path: PathBuf, version: Version },
    /// A `claude` whose version couldn't be read.
    Failed { path: PathBuf, why: Failure },
}

impl Check {
    /// Whether the switch may be offered and written.
    pub fn ready(&self) -> bool {
        matches!(self, Check::Ready { .. })
    }

    /// The binary checked and its version, as the page names them:
    /// `Claude Code 2.1.340 at ~/.local/bin/claude`. `None` when nothing was
    /// found or read.
    pub fn found(&self, user_home: Option<&Path>) -> Option<String> {
        match self {
            Check::Ready { path, version } | Check::TooOld { path, version } => Some(format!(
                "Claude Code {version} at {}",
                crate::packs::escape(&tilde(path, user_home))
            )),
            _ => None,
        }
    }

    /// Why the skills are read-only, in a sentence; `None` when [`ready`].
    ///
    /// [`ready`]: Check::ready
    pub fn why_read_only(&self, user_home: Option<&Path>) -> Option<String> {
        let at = |p: &Path| crate::packs::escape(&tilde(p, user_home));
        match self {
            Check::Ready { .. } => None,
            Check::NotFound => Some("hippo found no Claude Code (claude) to check".to_owned()),
            Check::TooOld { path, version } => Some(format!(
                "Claude Code {version} at {} is older than {MIN_VERSION}, the release where skillOverrides works",
                at(path)
            )),
            Check::Failed { path, why } => Some(match why {
                Failure::Timeout => format!(
                    "{} did not say its version within a moment",
                    at(path)
                ),
                Failure::Run(e) => format!(
                    "{} could not be run: {}",
                    at(path),
                    crate::packs::escape(e)
                ),
                Failure::Unreadable => {
                    format!("{} did not say a version hippo can read", at(path))
                }
            }),
        }
    }
}

/// `path` with the user's home folder written `~`.
pub(crate) fn tilde(path: &Path, user_home: Option<&Path>) -> String {
    match user_home.and_then(|h| path.strip_prefix(h).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

/// Whether `path` is a file (a link is followed) with an execute bit.
fn is_executable(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        meta.is_file()
    }
}

/// The first `claude` that is an executable file, looked for in this order:
/// `~/.local/bin/claude`, the fixed folders, `~/.claude/local/claude`, then
/// the login shell's answer to `command -v claude`.
pub fn claude_binary(lookup: &Lookup) -> Option<PathBuf> {
    let home = lookup.user_home.as_deref();
    let mut candidates = Vec::new();
    candidates.extend(home.map(|h| h.join(".local/bin/claude")));
    candidates.extend(lookup.fixed.iter().cloned());
    candidates.extend(home.map(|h| h.join(".claude/local/claude")));
    if let Some(found) = candidates.into_iter().find(|p| is_executable(p)) {
        return Some(found);
    }
    let shell = lookup.shell.as_deref()?;
    let out = run(shell, &["-lc", "command -v claude"], lookup.timeout).ok()?;
    // The shell's startup files may print before the answer; the answer is
    // the last line, and only an absolute path to an executable counts (an
    // alias or a function prints a word or a definition).
    String::from_utf8_lossy(&out)
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && is_executable(p))
}

/// The version `claude` at `path` says it is: runs `<path> --version` with
/// the lookup's timeout and reads its `X.Y.Z (Claude Code)` line.
pub fn claude_version(path: &Path, lookup: &Lookup) -> Result<Version, Failure> {
    let out = run(path, &["--version"], lookup.timeout)?;
    String::from_utf8_lossy(&out)
        .lines()
        .find_map(Version::parse_line)
        .ok_or(Failure::Unreadable)
}

/// Finds `claude` and reads its version: the one check the switch's every
/// offer and write begins with.
pub fn check(lookup: &Lookup) -> Check {
    let Some(path) = claude_binary(lookup) else {
        return Check::NotFound;
    };
    match claude_version(&path, lookup) {
        Ok(version) if version >= MIN_VERSION => Check::Ready { path, version },
        Ok(version) => Check::TooOld { path, version },
        Err(why) => Check::Failed { path, why },
    }
}

/// The most output read from a program: a version line, or a path.
const OUTPUT_MAX: usize = 64 * 1024;

/// Runs `program args` with no input, and returns what it wrote to its
/// standard output when it exited 0 within `timeout`. A program still
/// running at the timeout is killed. The output is read on a thread and
/// collected for a moment after the exit, so a program that leaves a
/// background process holding the pipe can't hold this call.
fn run(program: &Path, args: &[&str], timeout: Duration) -> Result<Vec<u8>, Failure> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| Failure::Run(e.to_string()))?;
    let mut stdout = child.stdout.take().ok_or(Failure::Unreadable)?;
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        while let Ok(n) = stdout.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let status = match child.wait_timeout(timeout) {
        Ok(Some(status)) => status,
        Ok(None) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Failure::Timeout);
        }
        Err(e) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Failure::Run(e.to_string()));
        }
    };
    let mut out = Vec::new();
    while out.len() < OUTPUT_MAX {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(chunk) => out.extend(chunk),
            Err(_) => break,
        }
    }
    if status.success() {
        Ok(out)
    } else {
        Err(Failure::Run(format!("it exited with {status}")))
    }
}
