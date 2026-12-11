use super::common::{is_space, Repo};
use super::ContractError;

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
        let host_start = origin.find([':', '[']).unwrap_or(origin.len());
        let user_host = match origin[..host_start].rfind('@') {
            Some(at) if !origin[..at].contains('/') => &origin[at + 1..],
            _ => origin.as_str(),
        };
        let (host, path) = split_host(user_host).ok_or_else(refuse)?;
        let path = path.ok_or_else(refuse)?;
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

fn split_host(s: &str) -> Option<(&str, Option<&str>)> {
    if s.starts_with('[') {
        let end = s.find(']')?;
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
