use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::LazyLock;
use std::thread;
use std::time::{Duration, Instant};

use regex::Regex;
use wait_timeout::ChildExt;
use walkdir::WalkDir;

use super::escape;
use super::files::{self, PackFiles, MAX_FILES, MAX_FILE_BYTES, MAX_PACK_BYTES};
use super::manifest::is_pack_name;
use crate::error::{Error, Result};
use crate::model::{clip, drain_capped};

const FILTER: &str = "blob:limit=65537";

const DRAIN_GRACE: Duration = Duration::from_secs(5);

const MAX_SKIPPED: usize = 100;

const MAX_STDOUT: usize = 8 * 1024 * 1024;

const MAX_STDERR: usize = 64 * 1024;

const MAX_FETCH_BYTES: u64 = 16 * 1024 * 1024;

const SIZE_POLL: Duration = Duration::from_millis(200);

const TICK: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Path(PathBuf),
    Git {
        url: String,
        path: String,
        git_ref: Option<String>,
    },
    Registry {
        name: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched {
    pub files: PackFiles,
    pub commit: Option<String>,
    pub skipped: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct GitOptions {
    pub allow_file: bool,
    pub timeout: Duration,
}

impl GitOptions {
    pub const HTTPS: GitOptions = GitOptions {
        allow_file: false,
        timeout: Duration::from_secs(120),
    };
}

#[derive(Debug, Clone)]
pub struct GitOutput {
    pub status: i32,
    pub stdout: Vec<u8>,
}

static GIT_URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^https://[A-Za-z0-9.-]+(:[0-9]+)?(/[A-Za-z0-9._~-]+)+$")
        .expect("the git URL pattern is valid")
});

static GIT_REF: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._/-]{0,99}$").expect("the git ref pattern is valid")
});

fn pack_err(message: impl Into<String>) -> Error {
    Error::Pack(escape(&message.into()))
}

pub fn parse(arg: &str, cwd: &Path, user_home: Option<&Path>) -> Result<Source> {
    if arg.starts_with('/') || arg.starts_with("./") || arg.starts_with("../") {
        return parse_path(arg, PathBuf::from(arg), cwd);
    }
    if let Some(rest) = arg.strip_prefix("~/") {
        let Some(home) = user_home else {
            return Err(pack_err(format!(
                "{arg}: cannot find the home directory; set HOME"
            )));
        };
        return parse_path(arg, home.join(rest), cwd);
    }
    if arg.starts_with("https://") {
        return parse_git(arg);
    }
    if is_pack_name(arg) {
        return Ok(Source::Registry {
            name: arg.to_owned(),
        });
    }
    Err(pack_err(format!(
        "not a pack source: {arg}; use a path (./dir), an https git URL (https://host/repo[//dir][@ref]) or a registry name with --registry <path to index.json>"
    )))
}

fn parse_path(arg: &str, path: PathBuf, cwd: &Path) -> Result<Source> {
    let joined = if path.is_absolute() {
        path
    } else {
        cwd.join(path)
    };
    let canonical = std::fs::canonicalize(&joined).map_err(|e| pack_err(format!("{arg}: {e}")))?;
    Ok(Source::Path(canonical))
}

fn parse_git(arg: &str) -> Result<Source> {
    let bad = |why: &str| pack_err(format!("{arg}: {why}"));
    let mut at = arg.split('@');
    let head = at.next().unwrap_or_default();
    let git_ref = at.next();
    if at.next().is_some() {
        return Err(bad("more than one @"));
    }
    let after_scheme = &head["https://".len()..];
    let (location, path) = match after_scheme.find("//") {
        Some(i) if i + 2 == after_scheme.len() => {
            return Err(bad("the directory after // is empty"));
        }
        Some(i) => (&after_scheme[..i], &after_scheme[i + 2..]),
        None => (after_scheme, ""),
    };
    let url = format!("https://{location}");
    check_git_source(&url, path, git_ref, false).map_err(|why| bad(&why))?;
    Ok(Source::Git {
        url,
        path: path.to_owned(),
        git_ref: git_ref.map(str::to_owned),
    })
}

pub fn check_git_source(
    url: &str,
    path: &str,
    git_ref: Option<&str>,
    allow_file: bool,
) -> std::result::Result<(), String> {
    if let Some(r) = git_ref {
        if !GIT_REF.is_match(r) || r.contains("..") {
            return Err("the ref is not a branch, tag or commit name".to_owned());
        }
    }
    let plain_file = allow_file
        && url.starts_with("file://")
        && !url.chars().any(char::is_control)
        && !url.contains(['?', '#', '%']);
    if !plain_file {
        if !GIT_URL.is_match(url) {
            return Err(
                "the repository URL must be https://host/path with no user name, query, fragment or percent sign"
                    .to_owned(),
            );
        }
        let location = &url["https://".len()..];
        let after_host = location.split_once('/').map_or("", |(_, p)| p);
        if after_host.split('/').any(|s| s == "." || s == "..") {
            return Err("the repository URL has a . or .. segment".to_owned());
        }
    }
    if !path.is_empty() {
        files::check_path(path)?;
    }
    Ok(())
}

pub fn read_path(dir: &Path) -> Result<Fetched> {
    let (files, skipped) = files::read_dir(dir)?;
    Ok(Fetched {
        files,
        commit: None,
        skipped,
    })
}

pub fn run_git(
    dir: Option<&Path>,
    args: &[&str],
    stdin: Option<&[u8]>,
    options: &GitOptions,
) -> Result<GitOutput> {
    run(dir, args, stdin, options, &Limits::default()).map(|(output, _)| output)
}

struct Limits {
    stdout: usize,
    stderr: usize,
    watch: Option<(PathBuf, u64, String)>,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            stdout: MAX_STDOUT,
            stderr: MAX_STDERR,
            watch: None,
        }
    }
}

fn dir_bytes(dir: &Path) -> u64 {
    WalkDir::new(dir)
        .follow_links(false)
        .into_iter()
        .filter_map(std::result::Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .filter_map(|entry| entry.metadata().ok())
        .map(|meta| meta.len())
        .sum()
}

fn git_command(options: &GitOptions) -> Command {
    let mut command = Command::new("git");
    for (name, _) in std::env::vars_os() {
        if name
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("GIT_")
        {
            command.env_remove(name);
        }
    }
    command.args([
        "-c",
        "protocol.allow=never",
        "-c",
        "protocol.https.allow=always",
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "core.fsmonitor=false",
    ]);
    if options.allow_file {
        command.args(["-c", "protocol.file.allow=always"]);
    }
    command
        .env("GIT_TERMINAL_PROMPT", "0")
        .env(
            "GIT_ALLOW_PROTOCOL",
            if options.allow_file {
                "https:file"
            } else {
                "https"
            },
        )
        .env("GIT_NO_LAZY_FETCH", "1");
    command
}

fn run(
    dir: Option<&Path>,
    args: &[&str],
    stdin: Option<&[u8]>,
    options: &GitOptions,
    limits: &Limits,
) -> Result<(GitOutput, Vec<u8>)> {
    let subcommand = args.first().copied().unwrap_or("git");
    let mut command = git_command(options);
    if let Some(dir) = dir {
        command.arg("-C").arg(dir);
    }
    command
        .args(args)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|e| pack_err(format!("cannot run git: {e}")))?;
    if let (Some(mut pipe), Some(input)) = (child.stdin.take(), stdin) {
        let input = input.to_vec();
        thread::spawn(move || {
            let _ = pipe.write_all(&input);
        });
    }
    let (stdout, stdout_over) = drain_capped(child.stdout.take(), limits.stdout);
    let (stderr, stderr_over) = drain_capped(child.stderr.take(), limits.stderr);
    let started = Instant::now();
    let mut last_poll = started;
    let kill = |child: &mut std::process::Child| {
        let _ = child.kill();
        let _ = child.wait();
    };
    let status = loop {
        if let Some(status) = child
            .wait_timeout(TICK)
            .map_err(|e| pack_err(format!("waiting for git {subcommand}: {e}")))?
        {
            break status;
        }
        for (over, cap) in [(&stdout_over, limits.stdout), (&stderr_over, limits.stderr)] {
            if over.load(Ordering::SeqCst) {
                kill(&mut child);
                return Err(pack_err(format!(
                    "git {subcommand} printed more than {cap} bytes"
                )));
            }
        }
        if let Some((watched, max, message)) = &limits.watch {
            if last_poll.elapsed() >= SIZE_POLL {
                last_poll = Instant::now();
                if dir_bytes(watched) > *max {
                    kill(&mut child);
                    return Err(pack_err(message.clone()));
                }
            }
        }
        if started.elapsed() >= options.timeout {
            kill(&mut child);
            return Err(pack_err(format!(
                "git {subcommand} timed out after {} s",
                options.timeout.as_secs()
            )));
        }
    };
    for (over, cap) in [(&stdout_over, limits.stdout), (&stderr_over, limits.stderr)] {
        if over.load(Ordering::SeqCst) {
            return Err(pack_err(format!(
                "git {subcommand} printed more than {cap} bytes"
            )));
        }
    }
    let stdout = stdout.recv_timeout(DRAIN_GRACE).unwrap_or_default();
    let stderr = stderr.recv_timeout(DRAIN_GRACE).unwrap_or_default();
    let output = GitOutput {
        status: status.code().unwrap_or(-1),
        stdout,
    };
    Ok((output, stderr))
}

pub fn run_git_ok(
    dir: Option<&Path>,
    args: &[&str],
    stdin: Option<&[u8]>,
    options: &GitOptions,
) -> Result<Vec<u8>> {
    run_git_ok_limited(dir, args, stdin, options, &Limits::default())
}

fn run_git_ok_limited(
    dir: Option<&Path>,
    args: &[&str],
    stdin: Option<&[u8]>,
    options: &GitOptions,
    limits: &Limits,
) -> Result<Vec<u8>> {
    let (output, stderr) = run(dir, args, stdin, options, limits)?;
    if output.status == 0 {
        return Ok(output.stdout);
    }
    let text = String::from_utf8_lossy(&stderr);
    let last = text
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .unwrap_or("no message");
    Err(pack_err(format!(
        "git {} failed: {}",
        args.first().copied().unwrap_or("git"),
        escape(&clip(last))
    )))
}

pub fn fetch_git(
    url: &str,
    path: &str,
    git_ref: Option<&str>,
    options: &GitOptions,
) -> Result<Fetched> {
    let tmp = tempfile::tempdir().map_err(Error::Io)?;
    let repo = tmp.path().join("repo.git");
    let commit = fetch_into(&repo, url, git_ref, options)?;
    read_tree(&repo, &commit, path, options)
}

pub(crate) fn fetch_into(
    repo: &Path,
    url: &str,
    git_ref: Option<&str>,
    options: &GitOptions,
) -> Result<String> {
    fetch_into_limited(repo, url, git_ref, options, MAX_FETCH_BYTES)
}

fn fetch_into_limited(
    repo: &Path,
    url: &str,
    git_ref: Option<&str>,
    options: &GitOptions,
    max_bytes: u64,
) -> Result<String> {
    if url.starts_with('-') || git_ref.is_some_and(|r| r.starts_with('-')) {
        return Err(pack_err("a URL or ref may not start with -"));
    }
    let repo_arg = repo.to_string_lossy();
    run_git_ok(
        None,
        &["init", "--bare", "--quiet", "--template=", &repo_arg],
        None,
        options,
    )?;
    let git = |args: &[&str]| run_git_ok(Some(repo), args, None, options);
    git(&["remote", "add", "origin", url])?;
    git(&["config", "remote.origin.promisor", "true"])?;
    git(&["config", "remote.origin.partialclonefilter", FILTER])?;
    let filter = format!("--filter={FILTER}");
    let limits = Limits {
        watch: Some((
            repo.to_path_buf(),
            max_bytes,
            format!(
                "the fetch passed {}; the server may not honour the size filter",
                size_text(max_bytes)
            ),
        )),
        ..Limits::default()
    };
    run_git_ok_limited(
        Some(repo),
        &[
            "fetch",
            "--quiet",
            "--depth",
            "1",
            "--no-tags",
            &filter,
            "origin",
            git_ref.unwrap_or("HEAD"),
        ],
        None,
        options,
        &limits,
    )?;
    git(&["remote", "remove", "origin"])?;
    let out = git(&["rev-parse", "--verify", "FETCH_HEAD^{commit}"])?;
    Ok(String::from_utf8_lossy(&out).trim().to_owned())
}

fn size_text(bytes: u64) -> String {
    if bytes > 0 && bytes.is_multiple_of(1024 * 1024) {
        format!("{} MiB", bytes / (1024 * 1024))
    } else {
        format!("{bytes} bytes")
    }
}

struct Entry {
    path: String,
    oid: String,
}

pub fn read_tree(repo: &Path, commit: &str, path: &str, options: &GitOptions) -> Result<Fetched> {
    if commit.starts_with('-') {
        return Err(pack_err("a commit may not start with -"));
    }
    if !path.is_empty() {
        files::check_path(path).map_err(pack_err)?;
    }
    let treeish = if path.is_empty() {
        format!("{commit}^{{tree}}")
    } else {
        format!("{commit}:{path}")
    };
    let listing = run_git(
        Some(repo),
        &["ls-tree", "-r", "-z", &treeish],
        None,
        options,
    )?;
    if listing.status != 0 {
        let what = if path.is_empty() {
            "the repository root"
        } else {
            path
        };
        return Err(pack_err(format!(
            "{what}: not a directory in the repository at {commit}"
        )));
    }

    let mut skipped = Vec::new();
    let mut more = 0usize;
    let mut candidates: Vec<Entry> = Vec::new();
    let mut first_error: Option<Error> = None;
    for record in listing.stdout.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let Some(tab) = record.iter().position(|b| *b == b'\t') else {
            return Err(pack_err("git ls-tree printed an entry without a path"));
        };
        let (meta, name) = (&record[..tab], &record[tab + 1..]);
        let meta = String::from_utf8_lossy(meta);
        let mut fields = meta.split(' ');
        let (mode, oid) = (
            fields.next().unwrap_or_default(),
            fields.nth(1).unwrap_or_default(),
        );
        let hidden = name
            .split(|b| *b == b'/')
            .any(|c| c.starts_with(b".") && c != b"." && c != b"..");
        if hidden || name == b"origin.json" {
            if skipped.len() < MAX_SKIPPED {
                skipped.push(String::from_utf8_lossy(name).into_owned());
            } else {
                more += 1;
            }
            continue;
        }
        let Ok(name) = std::str::from_utf8(name) else {
            first_error = Some(pack_err(format!(
                "{}: not UTF-8",
                escape(&String::from_utf8_lossy(name))
            )));
            break;
        };
        if let Err(message) = files::check_path(name) {
            first_error = Some(pack_err(escape(&message)));
            break;
        }
        match mode {
            "100644" | "100755" => {}
            "120000" => {
                first_error = Some(pack_err(format!(
                    "{name}: a symbolic link; packs may not contain links"
                )));
                break;
            }
            "160000" => {
                first_error = Some(pack_err(format!("{name}: a submodule")));
                break;
            }
            other => {
                first_error = Some(pack_err(format!("{name}: mode {other} is not a file")));
                break;
            }
        }
        candidates.push(Entry {
            path: name.to_owned(),
            oid: oid.to_owned(),
        });
        if candidates.len() > MAX_FILES {
            break;
        }
    }
    if more > 0 {
        skipped.push(format!("… and {more} more"));
    }

    let mut sizes = Vec::new();
    if !candidates.is_empty() {
        let input: String = candidates.iter().map(|e| format!("{}\n", e.oid)).collect();
        let out = run_git_ok(
            Some(repo),
            &["cat-file", "--batch-check=%(objectname) %(objectsize)"],
            Some(input.as_bytes()),
            options,
        )?;
        let text = String::from_utf8_lossy(&out);
        sizes = text.lines().map(str::to_owned).collect();
        if sizes.len() != candidates.len() {
            return Err(pack_err(
                "git cat-file answered a different number of lines",
            ));
        }
    }
    let mut total = 0usize;
    for (n, (entry, line)) in candidates.iter().zip(&sizes).enumerate() {
        let size = line.split(' ').nth(1).unwrap_or_default();
        if size == "missing" {
            return Err(pack_err(format!(
                "{}: over the {MAX_FILE_BYTES}-byte limit (the fetch left it out)",
                entry.path
            )));
        }
        let size: u64 = size
            .parse()
            .map_err(|_| pack_err(format!("{}: git printed no size", entry.path)))?;
        if size > MAX_FILE_BYTES {
            return Err(pack_err(format!(
                "{}: {size} bytes, over the {MAX_FILE_BYTES}-byte limit",
                entry.path
            )));
        }
        if n >= MAX_FILES {
            return Err(pack_err(format!("pack: more than {MAX_FILES} files")));
        }
        total += size as usize;
        if total > MAX_PACK_BYTES {
            return Err(pack_err(format!(
                "pack: {total} bytes, over the {MAX_PACK_BYTES}-byte limit"
            )));
        }
    }
    if let Some(error) = first_error {
        return Err(error);
    }

    let mut names = PackFiles::default();
    for entry in &candidates {
        names.insert(entry.path.clone(), Vec::new());
    }
    if let Some(collision) = files::check_layout(&names)
        .into_iter()
        .find(|m| m.ends_with("differ only in case"))
    {
        return Err(pack_err(collision));
    }

    let mut pack = PackFiles::default();
    for entry in candidates {
        let bytes = run_git_ok(Some(repo), &["cat-file", "blob", &entry.oid], None, options)?;
        pack.insert(entry.path, bytes);
    }
    Ok(Fetched {
        files: pack,
        commit: Some(commit.to_owned()),
        skipped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::serial;
    use std::fs;

    fn have_git() -> bool {
        let found = Command::new("git").arg("--version").output().is_ok();
        if !found {
            eprintln!("git is not on PATH; skipping");
        }
        found
    }

    fn options() -> GitOptions {
        GitOptions {
            allow_file: true,
            timeout: Duration::from_secs(60),
        }
    }

    fn git(dir: &Path, args: &[&str]) -> String {
        git_in(dir, args, None)
    }

    fn git_in(dir: &Path, args: &[&str], stdin: Option<&str>) -> String {
        let mut child = Command::new("git")
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "tag.gpgsign=false",
                "-C",
            ])
            .arg(dir)
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("git runs");
        let mut pipe = child.stdin.take().expect("stdin");
        if let Some(text) = stdin {
            pipe.write_all(text.as_bytes()).expect("write stdin");
        }
        drop(pipe);
        let out = child.wait_with_output().expect("git finishes");
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    fn new_repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        git(dir.path(), &["init", "--quiet", "-b", "main"]);
        git(dir.path(), &["config", "uploadpack.allowFilter", "true"]);
        git(
            dir.path(),
            &["config", "uploadpack.allowAnySHA1InWant", "true"],
        );
        dir
    }

    fn write(dir: &Path, path: &str, bytes: &[u8]) {
        let full = dir.join(path);
        fs::create_dir_all(full.parent().expect("parent")).expect("mkdir");
        fs::write(full, bytes).expect("write");
    }

    fn commit_all(dir: &Path, message: &str) -> String {
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "--quiet", "-m", message]);
        git(dir, &["rev-parse", "HEAD"])
    }

    fn url(dir: &Path) -> String {
        format!("file://{}", dir.display())
    }

    fn blob(dir: &Path, text: &str) -> String {
        git_in(dir, &["hash-object", "-w", "--stdin"], Some(text))
    }

    fn tree(dir: &Path, entries: &[(&str, &str, &str, &str)]) -> String {
        let input: String = entries
            .iter()
            .map(|(m, t, o, n)| format!("{m} {t} {o}\t{n}\n"))
            .collect();
        git_in(dir, &["mktree", "--missing"], Some(&input))
    }

    fn commit_tree(dir: &Path, tree: &str) -> String {
        let commit = git(dir, &["commit-tree", tree, "-m", "x"]);
        git(dir, &["update-ref", "refs/heads/main", &commit]);
        commit
    }

    fn fetch_err(repo: &Path, path: &str) -> String {
        match fetch_git(&url(repo), path, None, &options()) {
            Err(e) => e.to_string(),
            Ok(f) => panic!("expected a refusal, got {} files", f.files.len()),
        }
    }

    #[test]
    fn fetches_a_tag_a_branch_a_commit_the_default_branch_and_a_directory() {
        if !have_git() {
            return;
        }
        let _guard = serial();
        let repo = new_repo();
        write(repo.path(), "pack.toml", b"one");
        write(repo.path(), "sub/pack.toml", b"sub one");
        let first = commit_all(repo.path(), "one");
        git(repo.path(), &["tag", "v1"]);
        git(repo.path(), &["checkout", "--quiet", "-b", "feat"]);
        write(repo.path(), "pack.toml", b"feature");
        let feat = commit_all(repo.path(), "feat");
        git(repo.path(), &["checkout", "--quiet", "main"]);
        write(repo.path(), "pack.toml", b"two");
        write(repo.path(), "sub/pack.toml", b"sub two");
        let second = commit_all(repo.path(), "two");
        let u = url(repo.path());
        let o = options();

        let read = |git_ref: Option<&str>, path: &str| {
            let f = fetch_git(&u, path, git_ref, &o).expect("fetches");
            let bytes = f.files.get("pack.toml").expect("pack.toml").to_vec();
            (String::from_utf8(bytes).expect("utf8"), f.commit)
        };
        assert_eq!(read(Some("v1"), ""), ("one".into(), Some(first.clone())));
        assert_eq!(read(Some("feat"), ""), ("feature".into(), Some(feat)));
        assert_eq!(read(Some(&first), ""), ("one".into(), Some(first)));
        assert_eq!(read(None, ""), ("two".into(), Some(second.clone())));
        assert_eq!(read(None, "sub"), ("sub two".into(), Some(second)));
        let err = fetch_err(repo.path(), "nope");
        assert!(err.starts_with("nope: "), "{err}");
    }

    #[test]
    fn refuses_a_link_and_a_submodule() {
        if !have_git() {
            return;
        }
        let _guard = serial();
        let repo = new_repo();
        let target = blob(repo.path(), "../../etc/passwd");
        let file = blob(repo.path(), "x");
        let root = tree(
            repo.path(),
            &[
                ("100644", "blob", &file, "pack.toml"),
                ("120000", "blob", &target, "link"),
            ],
        );
        commit_tree(repo.path(), &root);
        assert_eq!(
            fetch_err(repo.path(), ""),
            "link: a symbolic link; packs may not contain links"
        );

        let gitlink = "1".repeat(40);
        let root = tree(
            repo.path(),
            &[
                ("100644", "blob", &file, "pack.toml"),
                ("160000", "commit", &gitlink, "sub"),
            ],
        );
        commit_tree(repo.path(), &root);
        assert_eq!(fetch_err(repo.path(), ""), "sub: a submodule");
    }

    #[test]
    fn the_size_limit_is_65536_bytes() {
        if !have_git() {
            return;
        }
        let _guard = serial();
        let repo = new_repo();
        write(repo.path(), "ok/pack.toml", &vec![b'a'; 65_536]);
        write(repo.path(), "big/pack.toml", &vec![b'a'; 65_537]);
        let commit = commit_all(repo.path(), "sizes");

        let f = fetch_git(&url(repo.path()), "ok", None, &options()).expect("fits");
        assert_eq!(f.files.get("pack.toml").map(<[u8]>::len), Some(65_536));
        assert_eq!(
            fetch_err(repo.path(), "big"),
            "pack.toml: over the 65536-byte limit (the fetch left it out)"
        );

        let err = read_tree(repo.path(), &commit, "big", &options()).expect_err("refused");
        assert_eq!(
            err.to_string(),
            "pack.toml: 65537 bytes, over the 65536-byte limit"
        );
    }

    #[test]
    fn the_fetch_leaves_out_big_files_outside_the_pack() {
        if !have_git() {
            return;
        }
        let _guard = serial();
        let repo = new_repo();
        write(repo.path(), "pack/pack.toml", b"x");
        let mut state = 0x9e37_79b9_u32;
        let noise: Vec<u8> = (0..200_000)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 24) as u8
            })
            .collect();
        write(repo.path(), "other/random.bin", &noise);
        commit_all(repo.path(), "mixed");
        let big = git(repo.path(), &["rev-parse", "HEAD:other/random.bin"]);

        let tmp = tempfile::tempdir().expect("tempdir");
        let fetched = tmp.path().join("repo.git");
        fetch_into(&fetched, &url(repo.path()), None, &options()).expect("fetches");
        let listing = run_git_ok(
            Some(&fetched),
            &["cat-file", "--batch-all-objects", "--batch-check"],
            None,
            &options(),
        )
        .expect("lists");
        let listing = String::from_utf8_lossy(&listing);
        assert!(listing.lines().count() >= 3, "{listing}");
        assert!(!listing.contains(&big), "{listing}");
        for line in listing.lines() {
            let size: u64 = line
                .split(' ')
                .nth(2)
                .expect("size")
                .parse()
                .expect("number");
            assert!(size < 65_537, "{line}");
        }
    }

    #[test]
    fn refuses_paths_that_cannot_exist_on_a_disk() {
        if !have_git() {
            return;
        }
        let _guard = serial();
        let repo = new_repo();
        let file = blob(repo.path(), "x");
        let other = blob(repo.path(), "y");
        let pack = ("100644", "blob", file.as_str(), "pack.toml");

        let inner = tree(repo.path(), &[("100644", "blob", &file, "x.md")]);
        let root = tree(repo.path(), &[pack, ("040000", "tree", &inner, "..")]);
        commit_tree(repo.path(), &root);
        let err = fetch_err(repo.path(), "");
        assert!(err.starts_with("../x.md: breaks the path rules"), "{err}");

        let root = tree(repo.path(), &[pack, ("100644", "blob", &file, "a\\b")]);
        commit_tree(repo.path(), &root);
        let err = fetch_err(repo.path(), "");
        assert!(err.starts_with("a\\b: breaks the path rules"), "{err}");

        let root = tree(
            repo.path(),
            &[
                pack,
                ("100644", "blob", &file, "A.md"),
                ("100644", "blob", &other, "a.md"),
            ],
        );
        commit_tree(repo.path(), &root);
        assert_eq!(
            fetch_err(repo.path(), ""),
            "A.md and a.md differ only in case"
        );
    }

    #[test]
    fn skips_hidden_entries_and_a_root_origin_record() {
        if !have_git() {
            return;
        }
        let _guard = serial();
        let repo = new_repo();
        let file = blob(repo.path(), "x");
        let target = blob(repo.path(), "/etc/passwd");
        let dir = tree(repo.path(), &[("100644", "blob", &file, "inner.md")]);
        let root = tree(
            repo.path(),
            &[
                ("100644", "blob", &file, "pack.toml"),
                ("120000", "blob", &target, ".hidden-link"),
                ("040000", "tree", &dir, ".git"),
                ("100644", "blob", &file, "origin.json"),
            ],
        );
        commit_tree(repo.path(), &root);
        let f = fetch_git(&url(repo.path()), "", None, &options()).expect("fetches");
        assert_eq!(f.files.paths().collect::<Vec<_>>(), ["pack.toml"]);
        let mut skipped = f.skipped.clone();
        skipped.sort();
        assert_eq!(skipped, [".git/inner.md", ".hidden-link", "origin.json"]);
    }

    #[test]
    fn a_failed_git_command_names_its_subcommand_and_a_hung_one_is_killed() {
        if !have_git() {
            return;
        }
        let _guard = serial();
        let dir = tempfile::tempdir().expect("tempdir");
        let err = run_git_ok(
            Some(dir.path()),
            &["rev-parse", "--verify", "nope"],
            None,
            &options(),
        )
        .expect_err("fails");
        assert!(
            err.to_string().starts_with("git rev-parse failed: "),
            "{err}"
        );
        let out = run_git(
            Some(dir.path()),
            &["rev-parse", "--verify", "nope"],
            None,
            &options(),
        )
        .expect("runs");
        assert_ne!(out.status, 0);
        let short = GitOptions {
            allow_file: true,
            timeout: Duration::from_secs(1),
        };
        let err = run_git(None, &["-c", "alias.slow=!sleep 5", "slow"], None, &short)
            .expect_err("killed");
        assert_eq!(err.to_string(), "git -c timed out after 1 s");
    }

    #[test]
    fn parse_reads_paths_and_git_urls() {
        let _guard = serial();
        let cwd = tempfile::tempdir().expect("tempdir");
        let home = tempfile::tempdir().expect("tempdir");
        fs::create_dir(cwd.path().join("x")).expect("mkdir");
        fs::create_dir(home.path().join("packs")).expect("mkdir");
        let cwd_path = cwd.path();

        let canon = |p: PathBuf| fs::canonicalize(p).expect("canonical");
        assert_eq!(
            parse("./x", cwd_path, None).expect("path"),
            Source::Path(canon(cwd_path.join("x")))
        );
        assert_eq!(
            parse("~/packs", cwd_path, Some(home.path())).expect("home"),
            Source::Path(canon(home.path().join("packs")))
        );
        let absolute = cwd_path.join("x");
        assert_eq!(
            parse(absolute.to_str().expect("utf8"), Path::new("/"), None).expect("abs"),
            Source::Path(canon(absolute))
        );

        assert_eq!(
            parse("https://github.com/alice/cyber-packs", cwd_path, None).expect("plain"),
            Source::Git {
                url: "https://github.com/alice/cyber-packs".into(),
                path: String::new(),
                git_ref: None,
            }
        );
        assert_eq!(
            parse(
                "https://github.com:443/alice/cyber-packs//glossary-terms@v1.0.0",
                cwd_path,
                None
            )
            .expect("full"),
            Source::Git {
                url: "https://github.com:443/alice/cyber-packs".into(),
                path: "glossary-terms".into(),
                git_ref: Some("v1.0.0".into()),
            }
        );

        for bad in [
            "http://h/x",
            "https://user@h/x",
            "https://h/x?y",
            "https://h/x#f",
            "https://h/x%20y",
            "https://h/../x",
            "https://h/./x",
            "https://h/x@a@b",
            "https://h/x@-v",
            "https://h/x@a..b",
            "https://h/x@",
            "https://h/x//",
            "https://h/x//../y",
            "https://h",
            "Glossary",
            "a_b",
            "",
        ] {
            let err = parse(bad, cwd_path, None).expect_err(bad);
            assert!(matches!(err, Error::Pack(_)), "{bad}: {err}");
        }
        assert_eq!(
            parse("glossary-terms", cwd_path, None).expect("name"),
            Source::Registry {
                name: "glossary-terms".into()
            }
        );
        assert_eq!(
            parse("Glossary", cwd_path, None).expect_err("bad name").to_string(),
            "not a pack source: Glossary; use a path (./dir), an https git URL (https://host/repo[//dir][@ref]) or a registry name with --registry <path to index.json>"
        );
        assert!(parse("./missing", cwd_path, None).is_err());
        assert!(parse("~/packs", cwd_path, None).is_err());
    }

    #[test]
    fn read_path_reads_a_directory() {
        let dir = tempfile::tempdir().expect("tempdir");
        write(dir.path(), "pack.toml", b"x");
        write(dir.path(), ".DS_Store", b"x");
        let f = read_path(dir.path()).expect("reads");
        assert_eq!(f.commit, None);
        assert_eq!(f.files.paths().collect::<Vec<_>>(), ["pack.toml"]);
        assert_eq!(f.skipped, [".DS_Store"]);
    }

    #[test]
    fn git_runs_with_a_clean_environment_and_leaves_the_callers_repository_alone() {
        const TEST: &str = "packs::source::tests::git_runs_with_a_clean_environment_and_leaves_the_callers_repository_alone";
        if crate::util::rerun::is_child(TEST) {
            let source = PathBuf::from(std::env::var_os("CYBER_TEST_SOURCE").unwrap());
            let fetched = fetch_git(&url(&source), "", None, &options()).expect("fetches");
            assert_eq!(fetched.files.paths().collect::<Vec<_>>(), ["pack.toml"]);
            return;
        }
        if !have_git() {
            return;
        }
        let _guard = serial();
        let source = new_repo();
        write(source.path(), "pack.toml", b"x");
        commit_all(source.path(), "pack");

        let theirs = new_repo();
        write(theirs.path(), "mine.txt", b"mine");
        commit_all(theirs.path(), "mine");
        let config = fs::read(theirs.path().join(".git/config")).expect("config");
        let objects = git(theirs.path(), &["count-objects", "-v"]);

        crate::util::rerun::alone(
            TEST,
            &[
                ("CYBER_TEST_SOURCE", source.path().as_os_str()),
                ("GIT_DIR", theirs.path().join(".git").as_os_str()),
                ("GIT_WORK_TREE", theirs.path().as_os_str()),
                ("GIT_EXEC_PATH", "/nonexistent/exec-path".as_ref()),
                ("GIT_CONFIG_COUNT", "1".as_ref()),
                ("GIT_CONFIG_KEY_0", "core.sshCommand".as_ref()),
                ("GIT_CONFIG_VALUE_0", "false".as_ref()),
            ],
        );

        assert_eq!(
            fs::read(theirs.path().join(".git/config")).expect("config"),
            config
        );
        assert!(!theirs.path().join(".git/FETCH_HEAD").exists());
        assert_eq!(git(theirs.path(), &["count-objects", "-v"]), objects);
        assert_eq!(git(theirs.path(), &["remote"]), "");
    }

    #[cfg(unix)]
    #[test]
    fn the_temporary_repository_is_made_without_the_users_templates_and_hooks() {
        const TEST: &str = "packs::source::tests::the_temporary_repository_is_made_without_the_users_templates_and_hooks";
        if crate::util::rerun::is_child(TEST) {
            let source = PathBuf::from(std::env::var_os("CYBER_TEST_SOURCE").unwrap());
            let tmp = tempfile::tempdir().expect("tempdir");
            let repo = tmp.path().join("repo.git");
            fetch_into(&repo, &url(&source), None, &options()).expect("fetches");
            assert!(!repo.join("hooks").join("reference-transaction").exists());
            return;
        }
        if !have_git() {
            return;
        }
        use std::os::unix::fs::PermissionsExt;
        let _guard = serial();
        let templates = tempfile::tempdir().expect("tempdir");
        fs::create_dir_all(templates.path().join("hooks")).expect("mkdir");
        let hook = templates.path().join("hooks/reference-transaction");
        fs::write(&hook, "#!/bin/sh\ntouch \"$0.ran\"\n").expect("write");
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).expect("chmod");
        let home = tempfile::tempdir().expect("tempdir");
        fs::write(
            home.path().join(".gitconfig"),
            format!(
                "[init]\n\ttemplateDir = {}\n[core]\n\thooksPath = {}\n",
                templates.path().display(),
                templates.path().join("hooks").display()
            ),
        )
        .expect("config");
        let source = new_repo();
        write(source.path(), "pack.toml", b"x");
        commit_all(source.path(), "pack");

        crate::util::rerun::alone(
            TEST,
            &[
                ("CYBER_TEST_SOURCE", source.path().as_os_str()),
                ("HOME", home.path().as_os_str()),
                ("XDG_CONFIG_HOME", home.path().join("xdg").as_os_str()),
            ],
        );
        assert!(!templates
            .path()
            .join("hooks/reference-transaction.ran")
            .exists());
    }

    #[test]
    fn git_that_prints_past_the_cap_is_killed() {
        if !have_git() {
            return;
        }
        let _guard = serial();
        let dir = tempfile::tempdir().expect("tempdir");
        let limits = Limits {
            stdout: 1000,
            ..Limits::default()
        };
        let started = Instant::now();
        let err = run(
            Some(dir.path()),
            &["-c", "alias.noisy=!yes", "noisy"],
            None,
            &options(),
            &limits,
        )
        .expect_err("killed");
        assert_eq!(err.to_string(), "git -c printed more than 1000 bytes");
        assert!(started.elapsed() < Duration::from_secs(30));

        let limits = Limits {
            stderr: 500,
            ..Limits::default()
        };
        let err = run(
            Some(dir.path()),
            &["-c", "alias.noisy=!yes >&2", "noisy"],
            None,
            &options(),
            &limits,
        )
        .expect_err("killed");
        assert_eq!(err.to_string(), "git -c printed more than 500 bytes");
    }

    #[test]
    fn a_repository_that_grows_past_the_limit_kills_the_fetch() {
        if !have_git() {
            return;
        }
        let _guard = serial();
        let dir = tempfile::tempdir().expect("tempdir");
        let limits = Limits {
            watch: Some((
                dir.path().to_path_buf(),
                50_000,
                "the fetch passed 50000 bytes; the server may not honour the size filter".into(),
            )),
            ..Limits::default()
        };
        let started = Instant::now();
        let err = run(
            Some(dir.path()),
            &[
                "-c",
                "alias.grow=!head -c 100000 /dev/zero > big; sleep 30",
                "grow",
            ],
            None,
            &options(),
            &limits,
        )
        .expect_err("killed");
        assert_eq!(
            err.to_string(),
            "the fetch passed 50000 bytes; the server may not honour the size filter"
        );
        assert!(started.elapsed() < Duration::from_secs(20));
        assert_eq!(size_text(16 * 1024 * 1024), "16 MiB");
        assert_eq!(size_text(50_000), "50000 bytes");
    }

    #[test]
    fn the_size_poll_counts_the_files_of_the_repository() {
        if !have_git() {
            return;
        }
        let _guard = serial();
        let source = new_repo();
        write(source.path(), "pack.toml", b"x");
        commit_all(source.path(), "pack");
        let tmp = tempfile::tempdir().expect("tempdir");
        let repo = tmp.path().join("repo.git");
        let commit = fetch_into(&repo, &url(source.path()), None, &options()).expect("fetches");
        assert_eq!(commit.len(), 40);
        assert!(dir_bytes(&repo) > 1);
        assert!(dir_bytes(&repo) < MAX_FETCH_BYTES);
        write(tmp.path(), "repo.git/extra", &[0u8; 1234]);
        assert!(dir_bytes(&repo) >= 1234);
    }

    #[test]
    fn more_than_the_file_limit_is_refused_without_reading_the_rest() {
        if !have_git() {
            return;
        }
        let _guard = serial();
        let repo = new_repo();
        for n in 0..=MAX_FILES + 5 {
            write(repo.path(), &format!("templates/t{n}.md"), b"x");
        }
        commit_all(repo.path(), "many");
        assert_eq!(
            fetch_err(repo.path(), ""),
            format!("pack: more than {MAX_FILES} files")
        );
    }

    #[test]
    fn text_from_git_is_escaped_in_errors() {
        if !have_git() {
            return;
        }
        let _guard = serial();
        let repo = new_repo();
        let file = blob(repo.path(), "x");
        let root = tree(
            repo.path(),
            &[
                ("100644", "blob", &file, "pack.toml"),
                ("100644", "blob", &file, "\u{1b}]0;pwned\u{7}"),
            ],
        );
        commit_tree(repo.path(), &root);
        let err = fetch_err(repo.path(), "");
        assert!(!err.contains('\u{1b}') && !err.contains('\u{7}'), "{err:?}");
        assert!(err.contains("\\u{1b}]0;pwned\\u{7}"), "{err}");

        let dir = tempfile::tempdir().expect("tempdir");
        let err = run_git_ok(
            Some(dir.path()),
            &[
                "-c",
                "alias.bad=!printf '\\033[2Jboom\\n' >&2; exit 1",
                "bad",
            ],
            None,
            &options(),
        )
        .expect_err("fails");
        let err = err.to_string();
        assert!(!err.contains('\u{1b}'), "{err:?}");
        assert!(err.ends_with("failed: \\u{1b}[2Jboom"), "{err}");
    }

    #[test]
    fn every_git_source_obeys_the_url_ref_and_path_rules() {
        let ok = |url: &str, path: &str, r: Option<&str>| check_git_source(url, path, r, false);
        assert!(ok("https://github.com/a/b", "dir", Some("v1")).is_ok());
        assert!(ok("https://github.com/a/b", "", None).is_ok());
        assert!(ok("https://u@github.com/a/b", "", None).is_err());
        assert!(ok("https://github.com/a/b?x", "", None).is_err());
        assert!(ok("https://github.com/a/../b", "", None).is_err());
        assert!(ok("http://github.com/a/b", "", None).is_err());
        assert!(ok("file:///tmp/x", "", None).is_err());
        assert!(ok("https://github.com/a/b", "../x", None).is_err());
        for bad in ["-x", "--upload-pack=x", "a..b", "a b", "a\nb", "a:b", ""] {
            assert!(
                ok("https://github.com/a/b", "", Some(bad)).is_err(),
                "{bad:?}"
            );
        }
        assert!(check_git_source("file:///tmp/x", "", None, true).is_ok());
        assert!(check_git_source("file:///tmp/x\n", "", None, true).is_err());
    }
}
