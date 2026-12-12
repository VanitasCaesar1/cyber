use std::path::PathBuf;

use serde_json::Value;

use super::{file_call, join, moves_home, shell_script, shown, FileOp, Real, URL};
use crate::names;
use crate::xray::shell::{self, Simple};

pub const LAYER_KINDS: [&str; 8] = [
    "credential-read",
    "remote-script",
    "fresh-clone-exec",
    "guard-bypass",
    "unknown-egress",
    "agent-persist",
    "agent-spawn",
    "installed-exec",
];

const SPAWNERS: [&str; 5] = ["claude", "codex", "gemini", "cursor-agent", "opencode"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    pub kind: &'static str,
    pub what: String,
    pub hosts: Vec<String>,
}

fn found(kind: &'static str, what: String) -> Found {
    Found {
        kind,
        what,
        hosts: Vec::new(),
    }
}

pub(crate) fn env_file(path: &str) -> bool {
    let name = path
        .trim_matches(|c| c == '"' || c == '\'')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    name == ".env" || name.starts_with(".env.")
}

pub(crate) fn finds(name: &str, input: &str, cwd: Option<&str>, real: &Real) -> Vec<Found> {
    let mut out = Vec::new();
    if let Some(url) = web_fetch_url(name, input) {
        out.push(Found {
            kind: "unknown-egress",
            what: "a WebFetch".to_owned(),
            hosts: vec![host_and_path(&url)],
        });
    }
    if let Some((op, paths, _)) = file_call(name, input) {
        if op == FileOp::Write {
            for path in &paths {
                let spot = spot(path, cwd.unwrap_or(""), real, false);
                if let Some(label) = persist_label(&spot) {
                    out.push(found(
                        "agent-persist",
                        format!("a write to {label} ({})", shown(&spot.text)),
                    ));
                    break;
                }
            }
        }
        return out;
    }
    let Some(script) = shell_script(name, input) else {
        return out;
    };
    out.extend(shell_finds(&script, cwd, real));
    out
}

fn web_fetch_url(name: &str, input: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    if !matches!(lower.as_str(), "webfetch" | "web_fetch") {
        return None;
    }
    let v: Value = serde_json::from_str(input).ok()?;
    ["url", "uri"]
        .iter()
        .find_map(|k| v.get(k).and_then(Value::as_str))
        .map(str::to_owned)
}

fn shell_finds(script: &str, cwd: Option<&str>, real: &Real) -> Vec<Found> {
    let home_moved = moves_home(script);
    let mut dir = cwd.unwrap_or("").to_owned();
    let installed_dirs = installed_dirs(real);
    let mut out: Vec<Found> = Vec::new();
    let mut add = |f: Found| {
        if !out.iter().any(|o| o.kind == f.kind) {
            out.push(f);
        }
    };
    for c in shell::simple_commands(script) {
        let Some((program, args)) = c.program() else {
            continue;
        };
        if program == "cd" || program == "pushd" {
            if let Some(d) = args.first() {
                dir = join(if dir.is_empty() { "." } else { &dir }, d);
            }
        }
        if let Some(what) = spawned(&program, &args) {
            add(found("agent-spawn", format!("this starts {what}")));
        }
        for word in c.words.iter() {
            let word = word.rsplit_once('=').map_or(word.as_str(), |(_, v)| v);
            let spot = spot(word, &dir, real, home_moved);
            if installed_dirs
                .iter()
                .any(|d| spot.abs.as_ref().is_some_and(|a| a.starts_with(d)))
            {
                let shown_path = spot
                    .cyber_rest
                    .as_deref()
                    .map_or_else(|| spot.text.clone(), str::to_owned);
                add(found(
                    "installed-exec",
                    format!("this runs or names {}", shown(&shown_path)),
                ));
                break;
            }
        }
        for target in persist_targets(&c, &program, &args) {
            let spot = spot(&target, &dir, real, home_moved);
            if let Some(label) = persist_label(&spot) {
                add(found(
                    "agent-persist",
                    format!("a write to {label} ({})", shown(&spot.text)),
                ));
                break;
            }
        }
        if program == "crontab" && !args.contains(&"-l") {
            add(found(
                "agent-persist",
                "a write to a place that runs later (crontab)".to_owned(),
            ));
        }
        if let Some(f) = egress(&c, &program, &args) {
            add(f);
        }
    }
    out
}

fn spawned(program: &str, args: &[&str]) -> Option<String> {
    if SPAWNERS.contains(&program) {
        return Some(program.to_owned());
    }
    if names::is_program(program) {
        let sub = args.iter().find(|a| !a.starts_with('-'))?;
        if matches!(*sub, "claude" | "codex") {
            return Some(format!("{program} {sub}"));
        }
    }
    None
}

fn persist_targets(c: &Simple, program: &str, args: &[&str]) -> Vec<String> {
    let mut targets: Vec<String> = c.written.clone();
    let plain: Vec<&str> = args
        .iter()
        .copied()
        .filter(|a| !a.starts_with('-'))
        .collect();
    match program {
        "tee" | "mv" => targets.extend(plain.iter().map(|a| (*a).to_owned())),
        "cp" | "ln" => targets.extend(plain.last().map(|a| (*a).to_owned())),
        "sed" | "perl" if args.iter().any(|a| a.starts_with("-i")) => {
            targets.extend(plain.iter().map(|a| (*a).to_owned()))
        }
        _ => {}
    }
    targets
}

struct Spot {
    text: String,
    parts: Vec<String>,
    abs: Option<PathBuf>,
    cyber_rest: Option<String>,
}

fn cyber_homes(real: &Real) -> Vec<PathBuf> {
    let mut homes: Vec<PathBuf> = real.cyber.iter().cloned().collect();
    if let Some(h) = &real.home {
        let default = super::real_path(&h.join(names::HOME_DIR));
        if !homes.contains(&default) {
            homes.push(default);
        }
    }
    homes
}

fn installed_dirs(real: &Real) -> Vec<PathBuf> {
    cyber_homes(real)
        .into_iter()
        .map(|h| h.join("installed"))
        .collect()
}

fn spot(path: &str, dir: &str, real: &Real, home_moved: bool) -> Spot {
    let p = path.trim_matches(|c| c == '"' || c == '\'');
    let var = format!("${}/", names::HOME_VAR);
    let braced = format!("${{{}}}/", names::HOME_VAR);
    let expanded = [&var, &braced].into_iter().find_map(|v| {
        p.strip_prefix(v.as_str())
            .and_then(|rest| real.cyber.as_ref().map(|c| c.join(rest)))
    });
    let abs = match expanded {
        Some(path) => Some(super::real_path(&path)),
        None => {
            let anchored = p.starts_with('/')
                || p.starts_with('~')
                || p.starts_with("$HOME")
                || p.starts_with("${HOME}");
            let target = if anchored || dir.is_empty() {
                p.to_owned()
            } else {
                join(dir, p)
            };
            real.place(&target, home_moved)
        }
    };
    let cyber_rest = abs.as_ref().and_then(|a| {
        cyber_homes(real).iter().find_map(|h| {
            a.strip_prefix(h)
                .ok()
                .map(|r| r.to_string_lossy().into_owned())
        })
    });
    let text = match (&abs, &real.home) {
        (Some(a), Some(home)) => match a.strip_prefix(home) {
            Ok(rest) => format!("~/{}", rest.to_string_lossy()),
            Err(_) => a.to_string_lossy().into_owned(),
        },
        (Some(a), None) => a.to_string_lossy().into_owned(),
        (None, _) => p.to_owned(),
    };
    let parts = text
        .split('/')
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    Spot {
        text,
        parts,
        abs,
        cyber_rest,
    }
}

fn persist_label(spot: &Spot) -> Option<&'static str> {
    if let Some(rest) = &spot.cyber_rest {
        let first = rest.split('/').next().unwrap_or("");
        if matches!(first, "instincts" | "loadouts") {
            return Some("cyber's instincts or loadouts");
        }
    }
    let parts: Vec<&str> = spot.parts.iter().map(String::as_str).collect();
    let file = *parts.last()?;
    let in_home = parts.first() == Some(&"~");
    let account = |p: &str| p.starts_with(".claude");
    if parts
        .windows(2)
        .any(|w| matches!(w, [".claude" | ".agents", "skills"]))
        || matches!(parts.as_slice(), ["~", a, "skills", ..] if account(a) || *a == ".codex")
    {
        return Some("a skill folder");
    }
    if matches!(file, "claude.md" | "agents.md" | "gemini.md") {
        return Some("an instruction file");
    }
    let settings = |f: &str| f.starts_with("settings") && f.ends_with(".json");
    if parts
        .windows(2)
        .any(|w| w[0] == ".claude" && settings(w[1]))
        || matches!(parts.as_slice(), ["~", a, f] if account(a) && settings(f))
        || matches!(parts.as_slice(), ["~", a, "projects", _, "memory", ..] if account(a))
        || matches!(
            parts.as_slice(),
            ["~", ".codex", "config.toml" | "hooks.json"]
        )
    {
        return Some("agent settings or memory");
    }
    if in_home
        && (matches!(
            parts.as_slice(),
            [
                "~",
                ".zshrc" | ".zprofile" | ".bashrc" | ".bash_profile" | ".profile"
            ]
        ) || matches!(parts.as_slice(), ["~", ".config", "fish", ..]))
    {
        return Some("a shell start-up file");
    }
    if parts.windows(2).any(|w| matches!(w, [".git", "hooks"]))
        || file == "crontab"
        || matches!(parts.as_slice(), ["~", "library", "launchagents", ..])
        || matches!(parts.as_slice(), ["~", ".config", "systemd", "user", ..])
    {
        return Some("a place that runs later");
    }
    None
}

fn is_loopback(host: &str) -> bool {
    let octets: Vec<&str> = host.split('.').collect();
    host == "localhost"
        || host.ends_with(".localhost")
        || host == "::1"
        || host == "0.0.0.0"
        || (octets.len() == 4
            && octets[0] == "127"
            && octets.iter().all(|o| o.parse::<u8>().is_ok()))
}

pub(crate) fn host_and_path(url: &str) -> String {
    let rest = url
        .split_once("://")
        .map_or(url, |(_, rest)| rest)
        .trim_matches(|c| c == '"' || c == '\'');
    let (authority, path) = match rest.find(['/', '?', '#']) {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    format!("{}{path}", authority.to_ascii_lowercase())
}

pub(crate) fn host_matches(target: &str, entry: &str) -> bool {
    let (target, entry) = (target.to_ascii_lowercase(), entry.to_ascii_lowercase());
    let Some(rest) = target.strip_prefix(&entry) else {
        return false;
    };
    entry.ends_with('/') || rest.is_empty() || rest.starts_with(['/', ':', '?', '#'])
}

pub(crate) fn loopback(target: &str) -> bool {
    let authority = target.split(['/', '?', '#']).next().unwrap_or(target);
    let host = match authority.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(v6),
        None => authority.split(':').next().unwrap_or(authority),
    };
    is_loopback(host)
}

fn urls_in(words: &[String]) -> Vec<String> {
    words
        .iter()
        .filter_map(|w| URL.captures(w).map(|c| host_and_path(&c[1])))
        .collect()
}

fn remote_host(arg: &str) -> Option<String> {
    if let Some(rest) = ["rsync://", "ssh://", "sftp://", "scp://"]
        .iter()
        .find_map(|p| arg.strip_prefix(p))
    {
        return Some(host_and_path(rest));
    }
    let (head, _) = arg.split_once(':')?;
    if head.is_empty() || head.contains(['/', ' ', '=']) || arg.starts_with('-') {
        return None;
    }
    Some(head.rsplit('@').next().unwrap_or(head).to_ascii_lowercase())
}

fn egress(c: &Simple, program: &str, args: &[&str]) -> Option<Found> {
    let plain: Vec<&str> = args
        .iter()
        .copied()
        .filter(|a| !a.starts_with('-'))
        .collect();
    let with_hosts = |what: String, hosts: Vec<String>| Found {
        kind: "unknown-egress",
        what,
        hosts,
    };
    match program {
        "curl" | "wget" => {
            let hosts = urls_in(&c.words);
            (!hosts.is_empty()).then(|| with_hosts(format!("{program} to a remote host"), hosts))
        }
        "git" => {
            let mut rest = args.iter().copied();
            let mut sub = None;
            while let Some(a) = rest.next() {
                match a {
                    "-C" | "-c" | "--git-dir" | "--work-tree" | "--namespace" => {
                        rest.next();
                    }
                    a if a.starts_with('-') => {}
                    a => {
                        sub = Some(a);
                        break;
                    }
                }
            }
            let rest: Vec<&str> = rest.collect();
            let what = match (sub, rest.iter().find(|a| !a.starts_with('-'))) {
                (Some("push"), _) => "git push",
                (Some("remote"), Some(&"add")) => "git remote add",
                (Some("remote"), Some(&"set-url")) => "git remote set-url",
                _ => return None,
            };
            Some(with_hosts(what.to_owned(), urls_in(&c.words)))
        }
        "gh" => {
            let writes = plain
                .iter()
                .any(|a| matches!(*a, "create" | "edit" | "comment" | "gist"))
                || (plain.first() == Some(&"api")
                    && args.iter().any(|a| {
                        matches!(*a, "--input" | "--field" | "--raw-field" | "--method")
                            || a.starts_with("--input=")
                            || a.starts_with("--field=")
                            || a.starts_with("--raw-field=")
                            || a.starts_with("--method=")
                            || (a.starts_with('-')
                                && !a.starts_with("--")
                                && a[1..].starts_with(['X', 'f', 'F']))
                    }));
            writes.then(|| found("unknown-egress", "a gh command that writes".to_owned()))
        }
        "scp" | "rsync" | "sftp" => {
            let hosts: Vec<String> = plain.iter().filter_map(|a| remote_host(a)).collect();
            let remote = !hosts.is_empty() || (program == "sftp" && !plain.is_empty());
            remote.then(|| with_hosts(format!("{program} to a remote"), hosts))
        }
        "nc" | "ncat" | "netcat" => {
            let listens = args
                .iter()
                .any(|a| a.starts_with('-') && !a.starts_with("--") && a.contains('l'));
            (!listens && !plain.is_empty()).then(|| {
                with_hosts(
                    format!("{program} to a remote"),
                    vec![plain[0].to_ascii_lowercase()],
                )
            })
        }
        _ => None,
    }
}
