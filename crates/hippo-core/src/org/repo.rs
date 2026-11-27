//! A git `origin` into a [`Repo`], the rule of `org-contracts.md` that the
//! org hooks and the hub both follow (`contracts/org/fixtures/vectors/
//! repo-url.json` holds the cases).
//!
//! hippo reads origins in two other places with their own rules
//! (`guard::check` for allow entries and `rollup::work`). They are left
//! alone: changing them would change what existing allow entries match.

use super::common::Repo;
use super::ContractError;

/// Normalises a git remote address:
///
/// 1. `https://`, `http://`, `ssh://`, `git://` or scp-style
///    `[user@]host:path`; anything else, and a query or fragment, is refused.
/// 2. The scheme, user, password and any port of a URL are dropped. In an
///    scp-style address everything after the `:` is the path.
/// 3. Everything is lower-cased.
/// 4. Trailing `/`, then a trailing `.git`, then trailing `/` again, are
///    dropped.
pub fn normalise(origin: &str) -> Result<Repo, ContractError> {
    let refuse = || ContractError(format!("not a repository address: {origin:?}"));
    let origin = origin.trim();
    if origin.is_empty()
        || origin.contains(['?', '#', '\\'])
        || origin.contains(char::is_whitespace)
    {
        return Err(refuse());
    }

    let (host, path) = if let Some((scheme, rest)) = origin.split_once("://") {
        if !["https", "http", "ssh", "git"].contains(&scheme.to_ascii_lowercase().as_str()) {
            return Err(refuse());
        }
        let (authority, path) = rest.split_once('/').ok_or_else(refuse)?;
        let host_port = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
        let host = host_port.split_once(':').map_or(host_port, |(h, _)| h);
        (host, path)
    } else {
        // scp-style: `[user@]host:path`, where the host has no `/` and the
        // path doesn't start with one (that would be a local path).
        let (before, path) = origin.split_once(':').ok_or_else(refuse)?;
        if before.contains('/') || path.starts_with('/') {
            return Err(refuse());
        }
        let host = before.rsplit_once('@').map_or(before, |(_, h)| h);
        (host, path)
    };

    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let path = path.trim_end_matches('/');
    if host.is_empty() || path.is_empty() {
        return Err(refuse());
    }
    Repo::try_from(format!("{host}/{path}").to_lowercase()).map_err(|_| refuse())
}
