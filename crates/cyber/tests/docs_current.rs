use std::fs;
use std::path::Path;
use std::process::Command;

#[rustfmt::skip]
const REMOVED: [&str; 7] = [
    "cyber-feed",
    "cyber_feed",
    "feed-local",
    "app/cyber-app",
    "cyber card",
    "#cyber-card",
    "LICENSE-DejaVu",
];

const SKIPPED_DIRS: [&str; 3] = ["packs/", "loadouts/", "docs/designs/"];

const SKIPPED_FILES: [&str; 1] = ["CHANGELOG.md"];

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
    write("README.md", "one\ntwo\nrun `cyber-feed` here\n");
    write("docs/site/page.html", "<p>see feed-local</p>\n");
    write("docs/clean.md", "nothing to see\n");
    write("docs/notes.txt", "cyber-feed in a file of another kind\n");
    for skipped in [
        "CHANGELOG.md",
        "docs/designs/cuts.md",
        "packs/paper/README.md",
    ] {
        write(skipped, "cyber-feed cyber_feed feed-local\n");
        tracked.push(skipped);
    }
    for untracked in [
        ".egm/brief.md",
        ".cyber/reports/dream.md",
        "docs/site/book/commands.html",
        "target/doc/a.html",
        "new.md",
    ] {
        write(untracked, "cyber-feed cyber_feed feed-local\n");
    }
    assert!(git(&[&["add", "--"], tracked.as_slice()].concat()));

    let files = documents(root).expect("git lists the planted files");
    let mut hits = mentions(root, &files, &REMOVED);
    hits.sort();
    assert_eq!(
        hits,
        [
            "README.md:3: cyber-feed",
            "docs/site/page.html:1: feed-local"
        ]
    );
}
