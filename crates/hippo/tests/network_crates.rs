//! hippo's engine has no network code (docs/designs/org-contracts.md, "The
//! network test"). This reads `Cargo.lock`, and the desktop app's `app/Cargo.lock`, and walks
//! the dependency graph from every workspace member except the one that
//! is meant to talk to a network (`hippo-sync`), and fails if any of the
//! others reaches an HTTP or WebSocket crate. It needs no network and
//! runs no `cargo` subcommand.
//!
//! A lockfile lists a member's normal, build and dev dependencies
//! together, so a networked test-only crate fails it too. Crates that only
//! describe HTTP, such as `http`, are allowed.

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

/// Crates that move bytes over HTTP or WebSocket. Most clients and servers
/// reach one of the first eleven; the rest speak the protocols on their own
/// sockets. `httparse` is a backstop: almost every hand-written HTTP/1 or
/// WebSocket handshake parses with it.
const BANNED: [&str; 40] = [
    "reqwest",
    "hyper",
    "h2",
    "ureq",
    "isahc",
    "curl",
    "attohttpc",
    "surf",
    "tungstenite",
    "tokio-tungstenite",
    "async-tungstenite",
    "minreq",
    "http_req",
    "tiny_http",
    "async-h1",
    "awc",
    "tokio-websockets",
    "fastwebsockets",
    "ws",
    "soketto",
    "websocket-lite",
    "actix-http",
    "h3",
    "ntex",
    "ntex-http",
    "ntex-h2",
    "xitca-http",
    "trillium-http",
    "wtx",
    "hreq",
    "hreq-h1",
    "hreq-h2",
    "ratchet_rs",
    "reqwless",
    "oxhttp",
    "quiche",
    "websocket-codec",
    "websocket-base",
    "may_minihttp",
    "httparse",
];

/// Whether `name` is banned. Cargo treats `-` and `_` in names alike.
fn is_banned(name: &str) -> bool {
    let name = name.replace('_', "-");
    BANNED.iter().any(|b| b.replace('_', "-") == name)
}

/// Workspace members that are meant to use the network.
const EXEMPT: [&str; 1] = ["hippo-sync"];

/// One `[[package]]` of a lockfile.
struct Package {
    name: String,
    version: String,
    /// `registry+…`, `git+…`, or empty for a path or workspace package.
    source: String,
    /// Each entry as written: `name`, `name version` or
    /// `name version (source)`.
    dependencies: Vec<String>,
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the repository root")
}

fn read_toml(path: &Path) -> toml::Table {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.parse::<toml::Table>()
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn packages(lock: &toml::Table) -> Vec<Package> {
    let Some(list) = lock.get("package").and_then(|p| p.as_array()) else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|p| p.as_table())
        .map(|p| Package {
            name: p["name"].as_str().unwrap_or_default().to_string(),
            version: p
                .get("version")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            source: p
                .get("source")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            dependencies: p
                .get("dependencies")
                .and_then(|d| d.as_array())
                .map(|d| {
                    d.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
        })
        .collect()
}

/// The package names of a workspace's `members`, read from each member's
/// own `Cargo.toml`.
fn member_names(workspace_dir: &Path) -> Vec<String> {
    let manifest = read_toml(&workspace_dir.join("Cargo.toml"));
    let members = manifest["workspace"]["members"]
        .as_array()
        .expect("workspace members");
    members
        .iter()
        .map(|m| {
            let dir = workspace_dir.join(m.as_str().expect("a member path"));
            let own = read_toml(&dir.join("Cargo.toml"));
            own["package"]["name"]
                .as_str()
                .expect("a package name")
                .to_string()
        })
        .collect()
}

/// For every banned crate reached from `roots`, the path that reaches it,
/// as package names from the root to the banned crate.
fn banned_paths(packages: &[Package], roots: &[String]) -> Vec<Vec<String>> {
    let mut by_name: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, p) in packages.iter().enumerate() {
        by_name.entry(p.name.as_str()).or_default().push(i);
    }
    // `name`, `name version` or `name version (source)`. Cargo writes the
    // source only when two packages share a name and a version, and writes
    // a git source there without the `#commit` its package has.
    let resolve = |entry: &str| -> Option<usize> {
        let mut words = entry.splitn(3, ' ');
        let name = words.next()?;
        let version = words.next();
        let source = words
            .next()
            .and_then(|s| s.strip_prefix('(')?.strip_suffix(')'));
        let candidates = by_name.get(name)?;
        candidates.iter().copied().find(|&i| {
            version.is_none_or(|v| packages[i].version == v)
                && source.is_none_or(|s| {
                    let own = &packages[i].source;
                    own == s || own.split_once('#').is_some_and(|(base, _)| base == s)
                })
        })
    };

    let mut found = Vec::new();
    for root in roots {
        // A workspace member has no source, which tells it from a published
        // crate of the same name.
        let Some(start) = by_name
            .get(root.as_str())
            .and_then(|c| c.iter().copied().find(|&i| packages[i].source.is_empty()))
        else {
            found.push(vec![format!("{root} (not in the lockfile)")]);
            continue;
        };
        let mut parent: BTreeMap<usize, usize> = BTreeMap::new();
        let mut seen: HashSet<usize> = HashSet::from([start]);
        let mut queue = VecDeque::from([start]);
        while let Some(at) = queue.pop_front() {
            if is_banned(&packages[at].name) {
                let mut path = vec![packages[at].name.clone()];
                let mut step = at;
                while let Some(&up) = parent.get(&step) {
                    path.push(packages[up].name.clone());
                    step = up;
                }
                path.reverse();
                found.push(path);
                continue;
            }
            for dep in &packages[at].dependencies {
                // An entry that matches no package would hide a subgraph, so
                // it fails the walk instead of being skipped.
                let Some(next) = resolve(dep) else {
                    found.push(vec![format!(
                        "{} -> {dep} (no such package)",
                        packages[at].name
                    )]);
                    continue;
                };
                if seen.insert(next) {
                    parent.insert(next, at);
                    queue.push_back(next);
                }
            }
        }
    }
    found
}

/// The members of the workspace at `dir` that must stay off the network.
fn checked_members(dir: &Path) -> Vec<String> {
    member_names(dir)
        .into_iter()
        .filter(|m| !EXEMPT.contains(&m.as_str()))
        .collect()
}

#[test]
fn the_engine_reaches_no_network_crate() {
    let dir = repo_root();
    let members = checked_members(&dir);
    assert!(
        !members.is_empty(),
        "{}: no workspace members found",
        dir.display()
    );
    let lock = read_toml(&dir.join("Cargo.lock"));
    let packages = packages(&lock);
    let problems: Vec<String> = banned_paths(&packages, &members)
        .into_iter()
        .map(|path| {
            format!(
                "{}: {}",
                dir.join("Cargo.lock").display(),
                path.join(" -> ")
            )
        })
        .collect();
    assert!(
        problems.is_empty(),
        "these workspace members reach a network crate; only hippo-sync may:\n{}",
        problems.join("\n")
    );
}

/// The desktop app is its own Cargo workspace (`app/`), so the walk above
/// never sees its lockfile; invariant 6 of `docs/designs/hippo-1.0.md` says
/// it is walked as well. Rune, wgpu and the rest of its tree must reach no
/// HTTP or WebSocket crate either.
#[test]
fn the_app_reaches_no_network_crate() {
    let dir = repo_root().join("app");
    let members = checked_members(&dir);
    assert!(
        !members.is_empty(),
        "{}: no workspace members found",
        dir.display()
    );
    let lock = read_toml(&dir.join("Cargo.lock"));
    let packages = packages(&lock);
    assert!(
        packages.iter().any(|p| p.name == "hippo-app"),
        "{}: the app is not in its lockfile",
        dir.join("Cargo.lock").display()
    );
    let problems: Vec<String> = banned_paths(&packages, &members)
        .into_iter()
        .map(|path| {
            format!(
                "{}: {}",
                dir.join("Cargo.lock").display(),
                path.join(" -> ")
            )
        })
        .collect();
    assert!(
        problems.is_empty(),
        "the app reaches a network crate; only hippo-sync may:\n{}",
        problems.join("\n")
    );
}

#[test]
fn the_walk_finds_a_banned_crate_through_another_crate() {
    let lock: toml::Table = r#"
        version = 4

        [[package]]
        name = "member"
        version = "0.1.0"
        dependencies = ["helper 1.0.0 (registry+https://github.com/rust-lang/crates.io-index)", "serde"]

        [[package]]
        name = "helper"
        version = "1.0.0"
        source = "registry+https://github.com/rust-lang/crates.io-index"
        dependencies = ["ureq"]

        [[package]]
        name = "helper"
        version = "2.0.0"
        source = "registry+https://github.com/rust-lang/crates.io-index"

        [[package]]
        name = "serde"
        version = "1.0.0"
        source = "registry+https://github.com/rust-lang/crates.io-index"

        [[package]]
        name = "ureq"
        version = "3.0.0"
        source = "registry+https://github.com/rust-lang/crates.io-index"
    "#
    .parse()
    .unwrap();
    assert_eq!(
        banned_paths(&packages(&lock), &["member".to_string()]),
        vec![vec![
            "member".to_string(),
            "helper".to_string(),
            "ureq".to_string()
        ]]
    );
    // The other version of `helper` reaches nothing.
    let clean: toml::Table = r#"
        [[package]]
        name = "member"
        version = "0.1.0"
        dependencies = ["helper 2.0.0", "serde"]

        [[package]]
        name = "helper"
        version = "2.0.0"

        [[package]]
        name = "serde"
        version = "1.0.0"
    "#
    .parse()
    .unwrap();
    assert!(banned_paths(&packages(&clean), &["member".to_string()]).is_empty());

    // A crate spelled with `_` where the list has `-` is matched, an entry
    // that matches no package fails the walk, and so does a member missing
    // from the lockfile.
    let odd: toml::Table = r#"
        [[package]]
        name = "member"
        version = "0.1.0"
        dependencies = ["tokio_tungstenite", "ghost 9.9.9"]

        [[package]]
        name = "tokio_tungstenite"
        version = "0.1.0"
    "#
    .parse()
    .unwrap();
    let paths = banned_paths(
        &packages(&odd),
        &["member".to_string(), "absent".to_string()],
    );
    assert!(paths.contains(&vec!["member".to_string(), "tokio_tungstenite".to_string()]));
    assert!(paths
        .iter()
        .any(|p| p[0].contains("ghost 9.9.9 (no such package)")));
    assert!(paths.contains(&vec!["absent (not in the lockfile)".to_string()]));

    // Two `fork 1.0.0`s from different sources: the member depends on the
    // registry one, which reaches `hyper`, and the git one comes first.
    let forked: toml::Table = r#"
        [[package]]
        name = "member"
        version = "0.1.0"
        dependencies = ["fork 1.0.0 (registry+https://github.com/rust-lang/crates.io-index)"]

        [[package]]
        name = "fork"
        version = "1.0.0"
        source = "git+https://example.com/fork#0000000000000000000000000000000000000000"

        [[package]]
        name = "fork"
        version = "1.0.0"
        source = "registry+https://github.com/rust-lang/crates.io-index"
        dependencies = ["hyper"]

        [[package]]
        name = "hyper"
        version = "1.0.0"
        source = "registry+https://github.com/rust-lang/crates.io-index"
    "#
    .parse()
    .unwrap();
    assert_eq!(
        banned_paths(&packages(&forked), &["member".to_string()]),
        vec![vec![
            "member".to_string(),
            "fork".to_string(),
            "hyper".to_string()
        ]]
    );

    // The member depends on the git copy, written as Cargo writes it: the
    // source without the package's `#commit`.
    let git: toml::Table = r#"
        [[package]]
        name = "member"
        version = "0.1.0"
        dependencies = ["fork 1.0.0 (git+https://example.com/fork?rev=0000000)"]

        [[package]]
        name = "fork"
        version = "1.0.0"
        source = "registry+https://github.com/rust-lang/crates.io-index"

        [[package]]
        name = "fork"
        version = "1.0.0"
        source = "git+https://example.com/fork?rev=0000000#0000000000000000000000000000000000000000"
        dependencies = ["hyper"]

        [[package]]
        name = "hyper"
        version = "1.0.0"
        source = "registry+https://github.com/rust-lang/crates.io-index"
    "#
    .parse()
    .unwrap();
    assert_eq!(
        banned_paths(&packages(&git), &["member".to_string()]),
        vec![vec![
            "member".to_string(),
            "fork".to_string(),
            "hyper".to_string()
        ]]
    );
}
