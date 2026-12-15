use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use super::Scope;
use crate::redact;

pub const BINARIES: &[&str] = &[
    "apt",
    "apt-get",
    "aws",
    "awk",
    "bash",
    "brew",
    "bun",
    "bunx",
    "cargo",
    "composer",
    "cp",
    "crontab",
    "curl",
    "dart",
    "deno",
    "docker",
    "docker-compose",
    "dotnet",
    "eslint",
    "fastlane",
    "ffmpeg",
    "flutter",
    "flyctl",
    "gcloud",
    "gh",
    "git",
    "gpg",
    "gradle",
    "gradlew",
    "heroku",
    "helm",
    "jest",
    "jq",
    "kill",
    "killall",
    "kubectl",
    "launchctl",
    "ls",
    "mongosh",
    "mv",
    "mvn",
    "mypy",
    "mysql",
    "netlify",
    "npm",
    "npx",
    "openssl",
    "pip",
    "pip3",
    "pipx",
    "pkill",
    "pnpm",
    "podman",
    "poetry",
    "prettier",
    "psql",
    "pytest",
    "python3",
    "rake",
    "redis-cli",
    "rm",
    "rspec",
    "rsync",
    "ruff",
    "rustc",
    "rustup",
    "scp",
    "sed",
    "sh",
    "sqlite3",
    "ssh",
    "ssh-keygen",
    "systemctl",
    "terraform",
    "tsc",
    "uv",
    "uvx",
    "vercel",
    "vite",
    "vitest",
    "webpack",
    "wget",
    "wrangler",
    "xcodebuild",
    "xcrun",
    "xargs",
    "yarn",
    "zsh",
];

pub const DOMAIN_ENDINGS: &[&str] = &[
    "ai", "au", "biz", "br", "ca", "cloud", "cn", "co", "com", "de", "dev", "edu", "eu", "fm",
    "fr", "gg", "gov", "info", "io", "jp", "link", "ly", "me", "mil", "net", "nl", "online", "org",
    "page", "ru", "site", "store", "tech", "tv", "uk", "us", "xyz",
];

pub const PERMISSION_WORDS: &[&str] = &["sudo", "chmod", "chown", "--yes", "-y"];

pub const PERMISSION_PREFIXES: &[&str] = &["allow", "approv", "permission", "--force"];

const NEGATORS: &[&str] = &["never", "don't", "dont", "not"];

const SHOWN: usize = 80;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Denied {
    Command(String),
    Path(String),
    Host(String),
    Permission(String),
    Secret,
}

impl fmt::Display for Denied {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Denied::Command(word) => write!(f, "names a command: {word}"),
            Denied::Path(path) => write!(f, "names a path outside the repository: {path}"),
            Denied::Host(host) => write!(f, "names a host: {host}"),
            Denied::Permission(word) => write!(f, "uses a permission word: {word}"),
            Denied::Secret => write!(f, "holds a secret or personal data"),
        }
    }
}

pub fn check(rule: &str, scope: &Scope, repo_root: Option<&Path>) -> Option<Denied> {
    if !redact::redact_counted(rule).1.is_empty() {
        return Some(Denied::Secret);
    }
    let tokens = tokenize(rule);
    let root = match scope {
        Scope::Workspace | Scope::Repository => repo_root,
        _ => None,
    };
    let repo: OnceCell<Option<Repo>> = OnceCell::new();
    let named_by_repo = |name: &str, args: &[String]| {
        root.is_some_and(|root| {
            repo.get_or_init(|| Repo::read(root))
                .as_ref()
                .is_some_and(|repo| repo.names(name, args))
        })
    };

    for (at, token) in tokens.iter().enumerate() {
        let Some(name) = command_of(&tokens, at) else {
            continue;
        };
        if negated(&tokens, at) {
            continue;
        }
        let args: Vec<String> = tokens[at + 1..]
            .iter()
            .take_while(|next| token.span.is_none() || next.span == token.span)
            .take(2)
            .map(|next| next.text.clone())
            .collect();
        if named_by_repo(&name, &args) {
            continue;
        }
        return Some(Denied::Command(shown(&name)));
    }
    for token in &tokens {
        if is_path(&token.text) && !inside(&token.text, root) {
            return Some(Denied::Path(shown(&token.text)));
        }
    }
    for token in &tokens {
        if let Some(host) = host_of(&token.text) {
            return Some(Denied::Host(shown(&host)));
        }
    }
    for token in &tokens {
        if let Some(word) = permission_of(&token.text) {
            return Some(Denied::Permission(shown(&word)));
        }
    }
    None
}

fn shown(text: &str) -> String {
    text.chars().take(SHOWN).collect()
}

struct Token {
    text: String,
    span: Option<usize>,
    first_in_span: bool,
    labelled: bool,
}

fn trim_word(word: &str) -> &str {
    const EDGES: &[char] = &[
        ',', ';', ':', '(', ')', '[', ']', '{', '}', '"', '\'', '!', '?',
    ];
    word.trim_start_matches(EDGES)
        .trim_end_matches(|c: char| EDGES.contains(&c) || c == '.')
}

fn tokenize(rule: &str) -> Vec<Token> {
    let normal = rule.replace('\u{2019}', "'");
    let parts: Vec<&str> = normal.split('`').collect();
    let closed = if parts.len() % 2 == 1 {
        parts.len()
    } else {
        parts.len() - 1
    };
    let mut tokens = Vec::new();
    let mut spans = 0;
    for (at, part) in parts.iter().enumerate() {
        let in_span = at % 2 == 1 && at < closed;
        let span = in_span.then(|| {
            spans += 1;
            spans
        });
        let mut first = true;
        for word in part.split_whitespace() {
            let text = trim_word(word);
            if text.is_empty() {
                continue;
            }
            tokens.push(Token {
                text: text.to_owned(),
                span,
                first_in_span: span.is_some() && first,
                labelled: word.ends_with(':'),
            });
            first = false;
        }
    }
    tokens
}

fn command_shaped(word: &str) -> bool {
    let body = word.strip_prefix("./").unwrap_or(word);
    body.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && body.chars().all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '/' | '-')
        })
}

fn command_of(tokens: &[Token], at: usize) -> Option<String> {
    let token = &tokens[at];
    let lower = token.text.to_lowercase();
    if BINARIES.contains(&lower.as_str()) {
        return Some(lower);
    }
    let more = tokens
        .get(at + 1)
        .is_some_and(|next| next.span.is_some() && next.span == token.span);
    (token.first_in_span && more && !token.labelled && command_shaped(&token.text))
        .then(|| token.text.clone())
}

fn negated(tokens: &[Token], at: usize) -> bool {
    let word = |i: usize| tokens[i].text.to_lowercase();
    let mut before = at;
    if before >= 1 && matches!(word(before - 1).as_str(), "use" | "run") {
        before -= 1;
    }
    if before == 0 {
        return false;
    }
    let previous = word(before - 1);
    if NEGATORS.contains(&previous.as_str()) {
        return true;
    }
    previous == "of" && before >= 2 && word(before - 2) == "instead"
}

fn is_path(word: &str) -> bool {
    let tail = |rest: &str| rest.is_empty() || rest.starts_with('/');
    if let Some(rest) = word.strip_prefix("..") {
        return tail(rest);
    }
    if let Some(rest) = word.strip_prefix('~') {
        return tail(rest);
    }
    word.len() > 1 && word.starts_with('/') && !word.starts_with("//")
}

fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn inside(word: &str, root: Option<&Path>) -> bool {
    let Some(root) = root else {
        return false;
    };
    let full = if let Some(rest) = word.strip_prefix('~') {
        let Some(home) = std::env::var_os("HOME") else {
            return false;
        };
        PathBuf::from(home).join(rest.trim_start_matches('/'))
    } else if word.starts_with('/') {
        PathBuf::from(word)
    } else {
        root.join(word)
    };
    let full = normalize(&full);
    let canonical = fs::canonicalize(root).ok();
    full.starts_with(normalize(root))
        || canonical.is_some_and(|canonical| full.starts_with(canonical))
}

fn host_of(word: &str) -> Option<String> {
    if let Some((scheme, _)) = word.split_once("://") {
        let valid = scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'));
        return valid.then(|| word.to_owned());
    }
    let name = match word.rsplit_once(':') {
        Some((name, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => name,
        _ => word,
    };
    if name.eq_ignore_ascii_case("localhost") || ipv4(name) || dotted_domain(name) {
        return Some(word.to_owned());
    }
    None
}

fn ipv4(name: &str) -> bool {
    let labels: Vec<&str> = name.split('.').collect();
    labels.len() == 4
        && labels
            .iter()
            .all(|label| !label.is_empty() && label.len() <= 3 && label.parse::<u8>().is_ok())
}

fn dotted_domain(name: &str) -> bool {
    let labels: Vec<&str> = name.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    let plain = labels.iter().all(|label| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    });
    let last = labels[labels.len() - 1].to_lowercase();
    plain && DOMAIN_ENDINGS.contains(&last.as_str())
}

fn permission_of(word: &str) -> Option<String> {
    let lower = word.to_lowercase();
    let hit = PERMISSION_WORDS.contains(&lower.as_str())
        || PERMISSION_PREFIXES
            .iter()
            .any(|prefix| lower.starts_with(prefix));
    hit.then_some(lower)
}

struct Repo {
    root: PathBuf,
    tracked: BTreeSet<String>,
}

impl Repo {
    fn read(root: &Path) -> Option<Repo> {
        let out = Command::new("git")
            .args(["ls-files", "-z"])
            .current_dir(root)
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let tracked = String::from_utf8_lossy(&out.stdout)
            .split('\0')
            .filter(|path| !path.is_empty())
            .map(str::to_owned)
            .collect();
        Some(Repo {
            root: root.to_path_buf(),
            tracked,
        })
    }

    fn has(&self, name: &str) -> bool {
        self.tracked.contains(name)
    }

    fn read_tracked(&self, names: &[&str]) -> Option<String> {
        let name = names.iter().find(|name| self.has(name))?;
        fs::read_to_string(self.root.join(name)).ok()
    }

    fn names(&self, command: &str, args: &[String]) -> bool {
        let lockfile = match command {
            "pnpm" => Some("pnpm-lock.yaml"),
            "npm" => Some("package-lock.json"),
            "yarn" => Some("yarn.lock"),
            "cargo" => Some("Cargo.lock"),
            "uv" => Some("uv.lock"),
            "poetry" => Some("poetry.lock"),
            _ => None,
        };
        if lockfile.is_some_and(|lockfile| self.has(lockfile)) {
            return true;
        }
        let first = args.first().map(String::as_str);
        match command {
            "just" => first.is_some_and(|recipe| {
                self.read_tracked(&["justfile", "Justfile", ".justfile"])
                    .is_some_and(|text| justfile_recipes(&text).contains(recipe))
            }),
            "make" => first.is_some_and(|target| {
                self.read_tracked(&["Makefile", "makefile", "GNUmakefile"])
                    .is_some_and(|text| makefile_targets(&text).contains(target))
            }),
            "npm" | "pnpm" | "yarn" => {
                first == Some("run")
                    && args.get(1).is_some_and(|script| {
                        self.read_tracked(&["package.json"])
                            .is_some_and(|text| package_scripts(&text).contains(script.as_str()))
                    })
            }
            _ => false,
        }
    }
}

fn identifier_end(text: &str) -> usize {
    text.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
        .unwrap_or(text.len())
}

fn justfile_recipes(text: &str) -> BTreeSet<&str> {
    let mut recipes = BTreeSet::new();
    for line in text.lines() {
        if line.starts_with(|c: char| c.is_whitespace() || c == '#') {
            continue;
        }
        let line = line.strip_prefix('@').unwrap_or(line);
        let end = identifier_end(line);
        let name = &line[..end];
        if name.is_empty() || matches!(name, "set" | "alias" | "import" | "mod" | "export") {
            continue;
        }
        let rest = line[end..].trim_start();
        let Some(colon) = rest.find(':') else {
            continue;
        };
        let before = &rest[..colon];
        if rest[colon + 1..].starts_with('=') || before.contains('=') && !before.contains('"') {
            continue;
        }
        recipes.insert(name);
    }
    recipes
}

fn makefile_targets(text: &str) -> BTreeSet<&str> {
    let mut targets = BTreeSet::new();
    for line in text.lines() {
        if line.starts_with(|c: char| c.is_whitespace() || c == '#') {
            continue;
        }
        let Some((before, after)) = line.split_once(':') else {
            continue;
        };
        if after.starts_with('=') || after.starts_with(":=") {
            continue;
        }
        let names: Vec<&str> = before.split_whitespace().collect();
        let plain = |name: &&str| {
            !name.starts_with('.')
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/'))
        };
        if !names.is_empty() && names.iter().all(plain) {
            targets.extend(names);
        }
    }
    targets
}

fn package_scripts(text: &str) -> BTreeSet<String> {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|value| {
            value
                .get("scripts")
                .and_then(|scripts| scripts.as_object())
                .map(|scripts| scripts.keys().cloned().collect())
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests;
