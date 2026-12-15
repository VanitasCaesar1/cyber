use std::fs;
use std::path::{Path, PathBuf};

use cyber_core::config::{Config, Workspace};
use cyber_core::index::Index;
use cyber_core::ingest::{ingest, IngestSummary};
use cyber_core::records::{IngestState, Session, Tool};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures");

const CLAUDE: &str = "stub-1";
const SUBAGENT: &str = "stub-1-agent-a1";
const CODEX: &str = "codex-01900000-c0de-7000-8000-000000000001";

const KINDS: [&str; 10] = [
    "pem", "aws", "github", "provider", "jwt", "auth", "kv", "email", "aadhaar", "phone",
];

fn leaks() -> Vec<String> {
    let text = fs::read_to_string(Path::new(FIXTURES).join("redaction/leaks.txt")).unwrap();
    text.lines().map(str::to_owned).collect()
}

fn fixtures_in(to: &Path, cwd: &Path) {
    fn copy(from: &Path, to: &Path, cwd: &str) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy(&entry.path(), &target, cwd);
            } else {
                let text = fs::read_to_string(entry.path()).unwrap();
                fs::write(target, text.replace("/work/example", cwd)).unwrap();
            }
        }
    }
    let cwd = cwd.display().to_string();
    for tool in ["claude-code", "codex"] {
        copy(&Path::new(FIXTURES).join(tool), &to.join(tool), &cwd);
    }
}

fn setup(home: &Path, workspace: &Path) -> (Config, Workspace) {
    let copies = home.join("transcripts");
    fixtures_in(&copies, workspace);
    let config = Config {
        home: home.to_path_buf(),
        workspace: Some(workspace.to_path_buf()),
        workspaces: Vec::new(),
        transcript_roots: vec![
            copies.join("claude-code").display().to_string(),
            copies.join("codex").display().to_string(),
        ],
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
    let ws = Workspace {
        root: workspace.to_path_buf(),
        notes_dir: "brain".into(),
        entry_note: "brain/START HERE.md".into(),
        required_notes: Vec::new(),
        budget_bytes: cyber_core::DEFAULT_CONTEXT_BUDGET,
        log_path: "brain/Session log.md".into(),
        sample_tasks: Vec::new(),
        passes_off: Vec::new(),
        lessons: true,
        snapshot_keep_days: None,
        log_notes: None,
        min_cyber_version: None,
        unknown_keys: Vec::new(),
        ..Default::default()
    };
    (config, ws)
}

fn record(ws: &Workspace, id: &str) -> Session {
    let path: PathBuf = ws.cyber_dir().join("sessions").join(format!("{id}.json"));
    Session::load(&path).unwrap()
}

fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[test]
fn ingest_indexes_the_fixtures_and_recall_finds_them_without_leaks() {
    let _one = one_at_a_time();
    let home = tempfile::tempdir().unwrap();
    std::env::set_var("CYBER_HOME", home.path());
    let workspace = tempfile::tempdir().unwrap();
    let (config, ws) = setup(home.path(), workspace.path());

    let first = ingest(&config, Some(&ws), false).unwrap();
    assert_eq!(
        first,
        IngestSummary::Done {
            indexed: 3,
            skipped: 0,
            derived: 3,
            removed: 0
        }
    );
    assert_eq!(
        first.to_string(),
        "indexed 3 files, skipped 0, derived 3 sessions"
    );

    let index = Index::open(&config.home, false).unwrap();

    let mut rows = Vec::new();
    for id in index.turn_counts().unwrap().into_keys() {
        rows.extend(index.redactions(&id).unwrap());
    }
    assert!(!rows.is_empty(), "no redaction rows");
    assert!(rows
        .iter()
        .all(|r| ["person", "assistant", "tool call", "tool result"].contains(&r.role.as_str())));
    for leak in leaks() {
        assert!(
            rows.iter().all(|r| !format!("{r:?}").contains(&leak)),
            "a row holds {leak:?}"
        );
    }
    assert_eq!(index.redactions_since().unwrap(), None);
    for (id, turns) in [(CLAUDE, 13), (SUBAGENT, 5), (CODEX, 4)] {
        assert_eq!(index.turns_for_session(id).unwrap().len(), turns, "{id}");
    }
    assert!(index.failed_files().unwrap().is_empty());
    let db = rusqlite::Connection::open(config.home.join("index.sqlite")).unwrap();
    let count = |sql: &str| db.query_row(sql, [], |row| row.get::<_, i64>(0)).unwrap();
    assert_eq!(count("SELECT COUNT(*) FROM sessions"), 3);
    assert_eq!(count("SELECT COUNT(*) FROM turns"), 22);
    let tools: Vec<(String, String)> = db
        .prepare("SELECT id, tool FROM sessions ORDER BY id")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(
        tools,
        [
            (CODEX.to_owned(), Tool::Codex.as_str().to_owned()),
            (CLAUDE.to_owned(), Tool::ClaudeCode.as_str().to_owned()),
            (SUBAGENT.to_owned(), Tool::ClaudeCode.as_str().to_owned()),
        ]
    );

    let hits = index.recall("retry backoff", 20, false).unwrap();
    assert!(hits.iter().any(|hit| hit.session == CODEX), "{hits:?}");
    assert!(index
        .recall("AKIAFAKEFAKEFAKE0000", 20, false)
        .unwrap()
        .is_empty());

    let texts: Vec<String> = db
        .prepare("SELECT text FROM turns")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let all = texts.join("\n");
    for leak in leaks() {
        let found = index.recall(&leak, 200, false).unwrap();
        assert!(found.is_empty(), "recall found {leak:?}: {found:?}");
        assert!(!all.contains(&leak), "indexed text holds {leak:?}");
    }
    for kind in KINDS {
        assert!(
            all.contains(&format!("[redacted:{kind}]")),
            "no [redacted:{kind}]"
        );
    }

    for id in [CLAUDE, SUBAGENT] {
        let session = record(&ws, id);
        assert!(session.derived && session.handoff.is_none(), "{id}");
    }
    let codex = record(&ws, CODEX);
    assert!(codex.derived && codex.handoff_derived);
    assert!(codex.ended.is_some());
    let handoff = codex.handoff.unwrap();
    assert!(handoff.contains("[redacted:auth]") && handoff.contains("[redacted:kv]"));
    for leak in leaks() {
        assert!(!handoff.contains(&leak), "handoff holds {leak:?}");
    }

    let state = IngestState::load(&config.home.join("ingest-state.json")).unwrap();
    assert_eq!((state.files_seen, state.files_indexed), (3, 3));

    let second = ingest(&config, Some(&ws), false).unwrap();
    assert_eq!(
        second,
        IngestSummary::Done {
            indexed: 0,
            skipped: 3,
            derived: 0,
            removed: 0
        }
    );
}

#[test]
fn sessions_that_ran_in_a_model_run_folder_are_not_indexed() {
    let _one = one_at_a_time();
    let home = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let (mut config, ws) = setup(home.path(), workspace.path());
    let copies = home.path().join("own-calls");
    fixtures_in(&copies, &home.path().join("model-runs").join("01RUN"));
    config.transcript_roots = vec![
        copies.join("claude-code").display().to_string(),
        copies.join("codex").display().to_string(),
    ];
    let summary = ingest(&config, Some(&ws), false).unwrap();
    assert_eq!(
        summary,
        IngestSummary::Done {
            indexed: 0,
            skipped: 3,
            derived: 0,
            removed: 0
        }
    );
}
