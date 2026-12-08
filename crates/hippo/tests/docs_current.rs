//! No document describes a removed part as present. This lists the
//! repository's tracked Markdown and HTML files with `git ls-files`, run in
//! the repository root, and fails on any removed name, listing the file and
//! line (docs/designs/cuts.md, "The docs check"). Untracked and ignored files
//! (`.egm/`, `.hippo/`, `target/`, a local site build) are never read. It
//! skips with a note when `git` is missing or the root is not a checkout.

use std::fs;
use std::path::Path;
use std::process::Command;

/// Names of removed parts: exact, case-sensitive substrings of a line. One
/// per line with a trailing comma, so that a pull request that adds or
/// reverts a name touches no other pull request's lines.
#[rustfmt::skip]
const REMOVED: [&str; 7] = [
    "hippo-feed",
    "hippo_feed",
    "feed-local",
    "app/hippo-app",
    "hippo card",
    "#hippo-card",
    "LICENSE-DejaVu",
];

/// Folders whose files are not read, relative to the root, with a trailing
/// slash. Decisions keep their words (`docs/designs/`), and a pack's files
/// are recorded by hash in registry reviews (`packs/`).
const SKIPPED_DIRS: [&str; 2] = ["packs/", "docs/designs/"];

/// Files that are not read, relative to the root. History keeps its words,
/// and notes that say a part was removed live here.
const SKIPPED_FILES: [&str; 1] = ["CHANGELOG.md"];

/// The tracked Markdown and HTML files under `root`, as paths relative to it
/// and without the skipped ones. `None` when `git` cannot list them.
fn documents(root: &Path) -> Option<Vec<String>> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "-z", "--", "*.md", "*.html"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let mut found: Vec<String> = out
        .stdout
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| String::from_utf8_lossy(p).into_owned())
        .filter(|p| {
            !SKIPPED_FILES.contains(&p.as_str()) && !SKIPPED_DIRS.iter().any(|d| p.starts_with(d))
        })
        .collect();
    found.sort();
    Some(found)
}

/// One `path:line: name` entry for every removed name in a listed document.
/// A listed file that is gone from the working tree (a deletion not yet
/// committed) is not read.
fn mentions(root: &Path, files: &[String], names: &[&str]) -> Vec<String> {
    let mut hits = Vec::new();
    for rel in files {
        let Ok(text) = fs::read_to_string(root.join(rel)) else {
            continue;
        };
        for (i, line) in text.lines().enumerate() {
            for name in names {
                if line.contains(name) {
                    hits.push(format!("{rel}:{}: {name}", i + 1));
                }
            }
        }
    }
    hits
}

#[test]
fn no_document_names_a_removed_part() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let Some(files) = documents(&root) else {
        eprintln!("skipped: git cannot list the tracked files here");
        return;
    };
    let hits = mentions(&root, &files, &REMOVED);
    assert!(
        hits.is_empty(),
        "these documents name a part that was removed; reword them:\n{}",
        hits.join("\n")
    );
}

#[test]
fn a_planted_mention_is_found_and_the_skipped_places_are_not() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let git = |args: &[&str]| {
        Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    };
    if !git(&["init", "-q"]) {
        eprintln!("skipped: git is not available");
        return;
    }
    let write = |rel: &str, text: &str| {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    let mut tracked = vec![
        "README.md",
        "docs/site/page.html",
        "docs/clean.md",
        "docs/notes.txt",
    ];
    write("README.md", "one\ntwo\nrun `hippo-feed` here\n");
    write("docs/site/page.html", "<p>see feed-local</p>\n");
    write("docs/clean.md", "nothing to see\n");
    write("docs/notes.txt", "hippo-feed in a file of another kind\n");
    for skipped in [
        "CHANGELOG.md",
        "docs/designs/cuts.md",
        "packs/paper/README.md",
    ] {
        write(skipped, "hippo-feed hippo_feed feed-local\n");
        tracked.push(skipped);
    }
    // Present on disk but never added: `.egm/`, `.hippo/` and local build
    // output are not tracked, so they are not read.
    for untracked in [
        ".egm/brief.md",
        ".hippo/reports/dream.md",
        "docs/site/book/commands.html",
        "target/doc/a.html",
        "new.md",
    ] {
        write(untracked, "hippo-feed hippo_feed feed-local\n");
    }
    assert!(git(&[&["add", "--"], tracked.as_slice()].concat()));

    let files = documents(root).expect("git lists the planted files");
    let mut hits = mentions(root, &files, &REMOVED);
    hits.sort();
    assert_eq!(
        hits,
        [
            "README.md:3: hippo-feed",
            "docs/site/page.html:1: feed-local"
        ]
    );
}
