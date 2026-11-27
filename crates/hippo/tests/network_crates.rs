//! hippo's engine has no network code (docs/designs/org-contracts.md, "The
//! network test"). This reads `Cargo.lock` and `app/Cargo.lock` and walks
//! the dependency graph from every workspace member except the ones that
//! are meant to talk to a network (`hippo-feed`, the community feed
//! server, and `hippo-sync`), and fails if any of them reaches an HTTP or
//! WebSocket crate. It needs no network and runs no `cargo` subcommand.
//!
//! A lockfile lists a member's normal, build and dev dependencies
//! together, so a networked test-only crate fails it too. Crates that only
//! describe HTTP, such as `http` and Zed's `http_client` interface (which
//! Hippo.app reaches through gpui), are allowed.

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

/// Crates that move bytes over HTTP or WebSocket.
const BANNED: [&str; 11] = [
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
];

/// Workspace members that are meant to use the network.
const EXEMPT: [&str; 2] = ["hippo-feed", "hippo-sync"];

/// One `[[package]]` of a lockfile.
struct Package {
    name: String,
    version: String,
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
    // `name`, `name version` or `name version (source)`.
    let resolve = |entry: &str| -> Option<usize> {
        let mut words = entry.split_whitespace();
        let name = words.next()?;
        let candidates = by_name.get(name)?;
        match words.next() {
            Some(version) => candidates
                .iter()
                .copied()
                .find(|&i| packages[i].version == version),
            None => candidates.first().copied(),
        }
    };

    let mut found = Vec::new();
    for root in roots {
        let Some(&start) = by_name.get(root.as_str()).and_then(|c| c.first()) else {
            continue;
        };
        let mut parent: BTreeMap<usize, usize> = BTreeMap::new();
        let mut seen: HashSet<usize> = HashSet::from([start]);
        let mut queue = VecDeque::from([start]);
        while let Some(at) = queue.pop_front() {
            if BANNED.contains(&packages[at].name.as_str()) {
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
                if let Some(next) = resolve(dep) {
                    if seen.insert(next) {
                        parent.insert(next, at);
                        queue.push_back(next);
                    }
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
    let root = repo_root();
    let mut problems = Vec::new();
    for dir in [root.clone(), root.join("app")] {
        let members = checked_members(&dir);
        assert!(
            !members.is_empty(),
            "{}: no workspace members found",
            dir.display()
        );
        let lock = read_toml(&dir.join("Cargo.lock"));
        let packages = packages(&lock);
        for path in banned_paths(&packages, &members) {
            problems.push(format!(
                "{}: {}",
                dir.join("Cargo.lock").display(),
                path.join(" -> ")
            ));
        }
    }
    assert!(
        problems.is_empty(),
        "these workspace members reach a network crate; only hippo-feed and hippo-sync may:\n{}",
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
}
