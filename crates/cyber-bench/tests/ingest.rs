//! The generator's contract: the same seed gives the same bytes, S is
//! quick, and a real ingest indexes every session of S without a failure.

use std::path::Path;
use std::time::{Duration, Instant};

use cyber_bench::gen::{generate, tree_digest, Scale, GENERATOR_VERSION};
use cyber_core::config::Config;
use cyber_core::index::Index;
use cyber_core::ingest::{ingest, IngestSummary};

#[test]
fn the_same_seed_gives_the_same_bytes_and_another_seed_does_not() {
    let (a, b, c) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let started = Instant::now();
    let first = generate(Scale::S, 7, &a.path().join("t")).unwrap();
    let took = started.elapsed();
    let second = generate(Scale::S, 7, &b.path().join("t")).unwrap();
    let other = generate(Scale::S, 8, &c.path().join("t")).unwrap();
    assert!(took < Duration::from_secs(30), "S took {took:?}");
    assert_eq!(first, second);
    assert_ne!(first, other);
    let digest = tree_digest(&a.path().join("t")).unwrap();
    assert_eq!(digest, tree_digest(&b.path().join("t")).unwrap());
    assert_ne!(digest, tree_digest(&c.path().join("t")).unwrap());
}

/// The bytes of S with seed 7. They depend on the generator's code and also
/// on `fixtures/redaction/leaks.txt`, `fixtures/opencode/schema.sql` and the
/// bundled SQLite and `serde_json`, so this fails when any of them moves,
/// and CI on Linux and macOS checks that both write the same tree.
const S_SEED_7_DIGEST: &str = "541f08f1720f925176dc052b88399fc6c6bf000318aead6fbb5b7b0d3ca65159";

#[test]
fn the_bytes_of_s_are_pinned_to_the_generator_version() {
    let dir = tempfile::tempdir().unwrap();
    generate(Scale::S, 7, dir.path()).unwrap();
    let digest = tree_digest(dir.path()).unwrap();
    assert_eq!(
        digest, S_SEED_7_DIGEST,
        "the bytes of S (seed 7) changed: bump GENERATOR_VERSION (now {GENERATOR_VERSION}) \
         and update S_SEED_7_DIGEST to the new digest"
    );
}

#[test]
fn a_tree_is_only_written_into_an_empty_directory() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("keep"), "x").unwrap();
    assert!(generate(Scale::S, 7, dir.path()).is_err());
    assert_eq!(
        std::fs::read_to_string(dir.path().join("keep")).unwrap(),
        "x"
    );
}

/// Every transcript says it is synthetic on its first line.
#[test]
fn every_transcript_is_marked_synthetic() {
    let dir = tempfile::tempdir().unwrap();
    generate(Scale::S, 7, dir.path()).unwrap();
    let mut seen = 0;
    for entry in walk(dir.path()) {
        if entry.extension().is_some_and(|e| e == "jsonl") {
            let text = std::fs::read_to_string(&entry).unwrap();
            assert_eq!(
                text.lines().next(),
                Some("{\"synthetic\": true}"),
                "{entry:?}"
            );
            seen += 1;
        }
    }
    assert!(seen >= 50, "{seen} transcripts");
}

fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}

#[test]
fn ingest_indexes_every_session_of_s_with_no_failure() {
    let tree = tempfile::tempdir().unwrap();
    let summary = generate(Scale::S, 7, tree.path()).unwrap();
    let home = tempfile::tempdir().unwrap();
    std::env::set_var("CYBER_HOME", home.path());
    let roots = ["claude-code", "codex", "opencode"]
        .map(|r| tree.path().join(r).display().to_string())
        .to_vec();
    let config = Config {
        home: home.path().to_path_buf(),
        workspace: None,
        transcript_roots: roots,
        exclude_roots: Vec::new(),
        model_command: Vec::new(),
        ingest_interval_minutes: 10,
        dream_at: "03:30".into(),
        reviewer_command_override: None,
        member: None,
        share_lessons: None,
        remember: Default::default(),
        fallback: Default::default(),
        roles: Default::default(),
        runners: Default::default(),
    };
    let done = ingest(&config, None, false).unwrap();
    // A file that did not parse is a skip, so zero skips and every session
    // indexed is zero failures.
    assert_eq!(
        done,
        IngestSummary::Done {
            indexed: summary.sessions,
            skipped: 0,
            derived: 0,
            removed: 0,
        }
    );
    let index = Index::open(home.path(), false).unwrap();
    assert_eq!(index.session_count().unwrap(), summary.sessions);
    // Every generated turn is indexed, the secrets are gone from the text and
    // redaction has recorded its work.
    let db = rusqlite::Connection::open(home.path().join("index.sqlite")).unwrap();
    let turns: i64 = db
        .query_row("SELECT count(*) FROM turns", [], |r| r.get(0))
        .unwrap();
    assert_eq!(turns as u64, summary.turns);
    let all: Vec<String> = db
        .prepare("SELECT text FROM turns")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let all = all.join("\n");
    let leaks = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/redaction/leaks.txt"
    ))
    .unwrap();
    for line in leaks.lines().filter(|l| !l.is_empty()) {
        // A line is a label and a value; neither form may reach the index.
        let value = line.split_once(' ').map_or(line, |(_, v)| v);
        assert!(!all.contains(line), "indexed text holds {line:?}");
        assert!(!all.contains(value), "indexed text holds {value:?}");
    }
    let redactions: i64 = db
        .query_row("SELECT count(*) FROM redactions", [], |r| r.get(0))
        .unwrap();
    assert!(redactions > 0, "redaction recorded nothing");
    // A second ingest finds nothing new.
    let again = ingest(&config, None, false).unwrap();
    assert!(
        matches!(again, IngestSummary::Done { indexed: 0, .. }),
        "{again}"
    );
}
