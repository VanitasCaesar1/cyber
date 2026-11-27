//! A git `origin` into a [`Repo`], the rule of `org-contracts.md` that the
//! org hooks and the hub both follow (`contracts/org/fixtures/vectors/
//! repo-url.json` holds the cases).
//!
//! hippo reads origins in two other places with their own rules
//! (`guard::check` for allow entries and `rollup::work`). They are left
//! alone: changing them would change what existing allow entries match.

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
///    be digits. A host in brackets (IPv6) keeps its brackets. In an
///    scp-style address everything after the host's `:` is the path, and
///    its leading `/` characters are dropped.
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
        // scp-style. With no `:` after the host it is a local path.
        let user_host = match origin.split_once('@') {
            Some((user, rest)) if !user.contains([':', '/', '[']) => rest,
            _ => origin.as_str(),
        };
        let (host, path) = split_host(user_host).ok_or_else(refuse)?;
        let path = path.ok_or_else(refuse)?;
        // A one-letter host is a Windows drive (`c:/users/…`), as git reads it.
        if host.contains('/') || host.len() == 1 {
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
        let inner = &s[1..end];
        if inner.is_empty()
            || !inner
                .bytes()
                .all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.')
        {
            return None;
        }
        let (host, rest) = s.split_at(end + 1);
        if rest.is_empty() {
            Some((host, None))
        } else {
            rest.strip_prefix(':').map(|after| (host, Some(after)))
        }
    } else {
        Some(match s.split_once(':') {
            Some((host, after)) => (host, Some(after)),
            None => (s, None),
        })
    }
}
