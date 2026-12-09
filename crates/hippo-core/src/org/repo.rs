//! A git `origin` into a [`Repo`], the rule of `org-contracts.md` that the
//! org hooks and the hub both follow (`contracts/org/fixtures/vectors/
//! repo-url.json` holds the cases).
//!
//! The one reader of a git config's `origin` URL is `scope::origin_url`;
//! `scope` normalises it with [`normalise`] for a session's repository key.
//! `guard::check` (for allow entries) and `rollup::work` (for a project's
//! name) read the same raw value but keep their own rules on top of it, so
//! changing `normalise` doesn't change what existing allow entries match.

use super::common::{is_space, Repo};
use super::ContractError;

/// Normalises a git remote address:
///
/// 1. Surrounding whitespace is dropped (`git remote get-url` ends with a
///    newline), and everything is lower-cased.
/// 2. `https://`, `http://`, `ssh://`, `git://` or scp-style
///    `[user@]host:path`; anything else, and a query, fragment, backslash
///    or inner whitespace, is refused.
/// 3. The scheme, user, password and port of a URL are dropped; a port must
///    be digits. The user ends at the last `@` before the host, as ssh
///    reads it. Only an IPv6 address may be in brackets, and it keeps them;
///    a bracket anywhere else in a host is refused. In an scp-style address
///    everything after the host's `:` is the path, and its leading `/`
///    characters are dropped. An address that starts with one ASCII letter
///    and `:` is a Windows drive and is refused.
/// 4. Trailing `/`, then a trailing `.git`, then trailing `/` again, are
///    dropped.
pub fn normalise(origin: &str) -> Result<Repo, ContractError> {
    let refuse = || ContractError(format!("not a repository address: {origin:?}"));
    let origin = origin.trim_matches(is_space).to_lowercase();
    if origin.is_empty() || origin.contains(['?', '#', '\\']) || origin.contains(is_space) {
        return Err(refuse());
    }

    let (host, path) = if let Some((scheme, rest)) = origin.split_once("://") {
        if !["https", "http", "ssh", "git"].contains(&scheme) {
            return Err(refuse());
        }
        let (authority, path) = rest.split_once('/').ok_or_else(refuse)?;
        let host_port = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
        let (host, port) = split_host(host_port).ok_or_else(refuse)?;
        if port.is_some_and(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit())) {
            return Err(refuse());
        }
        (host, path)
    } else {
        // scp-style. With no `:` after the host it is a local path. The
        // user is everything before the last `@` ahead of the host.
        let host_start = origin.find([':', '[']).unwrap_or(origin.len());
        let user_host = match origin[..host_start].rfind('@') {
            Some(at) if !origin[..at].contains('/') => &origin[at + 1..],
            _ => origin.as_str(),
        };
        let (host, path) = split_host(user_host).ok_or_else(refuse)?;
        let path = path.ok_or_else(refuse)?;
        // An address that starts with one ASCII letter and `:` is a Windows
        // drive (`c:/users/…`), as git on Windows reads it. After a user
        // (`git@c:…`) it is a one-letter host.
        let drive = origin.len() >= 2
            && origin.as_bytes()[0].is_ascii_alphabetic()
            && origin.as_bytes()[1] == b':';
        if host.contains('/') || drive {
            return Err(refuse());
        }
        (host, path.trim_start_matches('/'))
    };

    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let path = path.trim_end_matches('/');
    if host.is_empty() || path.is_empty() {
        return Err(refuse());
    }
    Repo::try_from(format!("{host}/{path}")).map_err(|_| refuse())
}

/// `host` or `host:rest`, where a host in brackets may hold `:`. Returns
/// the host, with any brackets, and what follows its `:`.
fn split_host(s: &str) -> Option<(&str, Option<&str>)> {
    if s.starts_with('[') {
        let end = s.find(']')?;
        // Only an IPv6 address goes in brackets.
        if s[1..end].parse::<std::net::Ipv6Addr>().is_err() {
            return None;
        }
        let (host, rest) = s.split_at(end + 1);
        if rest.is_empty() {
            Some((host, None))
        } else {
            rest.strip_prefix(':').map(|after| (host, Some(after)))
        }
    } else {
        let (host, after) = match s.split_once(':') {
            Some((host, after)) => (host, Some(after)),
            None => (s, None),
        };
        (!host.contains(['[', ']'])).then_some((host, after))
    }
}
