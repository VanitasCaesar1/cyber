//! Adapters: one tool's transcript files into sessions and turns.
//!
//! The adapters walk every transcript root and claim files by name, so a
//! root may hold any tool's files: Codex takes `rollout-*.jsonl`, dsh takes
//! its session logs (`session.v<N>.jsonl`, optionally `.zstd`, in a
//! session folder of a project folder), and Claude Code takes every other
//! `*.jsonl` but Cursor's (under `agent-transcripts/`), Gemini CLI's (under
//! `.gemini/`) and Command Code's,
//! and OpenCode takes its database (`opencode.db`), which holds
//! many sessions ([`Adapter::sessions_in`]). Every transcript belongs to the
//! one configured workspace.

pub mod claude_code;
pub mod codex;
pub mod command_code;
pub mod cursor;
pub mod dsh;
pub mod gemini;
pub mod muse;
pub mod opencode;

use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};

use serde_json::Value;
use time::format_description::well_known::Rfc3339;
use time::{OffsetDateTime, UtcOffset};

use crate::config::{expand_tilde, Config};
use crate::error::{Error, Result};
pub use crate::records::Tool;

/// Who produced a turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
    /// A tool call or a tool result.
    Tool,
}

impl Role {
    /// `user`, `assistant` or `tool`, as the index stores it.
    pub fn as_str(self) -> &'static str {
        match self {
            Role::User => "user",
            Role::Assistant => "assistant",
            Role::Tool => "tool",
        }
    }
}

/// One content block of a transcript, before redaction: a text block, a
/// tool call or a tool result. Reasoning blocks are never turns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawTurn {
    /// Counts emitted turns from 0.
    pub ordinal: u32,
    pub role: Role,
    /// The containing record's timestamp.
    pub ts: OffsetDateTime,
    /// Set for `tool` turns.
    pub tool_name: Option<String>,
    pub text: String,
}

/// One transcript file, parsed as one session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    /// The session id per Conventions.
    pub id: String,
    pub tool: Tool,
    pub started: OffsetDateTime,
    pub turns: Vec<RawTurn>,
}

/// One session inside a file that holds many (OpenCode's database), as
/// [`Adapter::sessions_in`] lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// The session's own path, `<file>#<session id>`: what the index stores
    /// as its transcript path, and what [`Adapter::parse`] is given.
    pub path: PathBuf,
    /// A value that changes whenever the session does. The index stores it
    /// as the session's file hash, so an unchanged session is not read.
    pub stamp: String,
    /// When the session last changed.
    pub modified: Option<OffsetDateTime>,
}

/// Every id an adapter's `revision` can return, as one string. Change it
/// with any such id: the ingest keys its stat pre-check on it, so a build
/// whose parser changed reads every file once more, release or not.
pub const PARSER_REVISIONS: &str = "claude-code:queued-1";

/// Reads one tool's transcripts.
pub trait Adapter {
    fn tool(&self) -> Tool;
    /// The directories to walk for this tool's files.
    fn roots(&self, cfg: &Config) -> Vec<PathBuf>;
    /// Whether a file under a root is this tool's transcript.
    fn file_matches(&self, path: &Path) -> bool;
    /// Parses a matching file found under `root`.
    fn parse(&self, root: &Path, path: &Path) -> Result<Parsed>;
    /// A revision of the parser that this file's bytes need, when they hold
    /// records an earlier parser skipped: the ingest stores the file's hash
    /// with it, so an older index reads the file again once.
    fn revision(&self, _bytes: &[u8]) -> Option<&'static str> {
        None
    }
    /// The directory session `id`, parsed from `path`, ran in, when its
    /// transcript names one (`session_meta::origin`): which workspace it
    /// belongs to.
    fn cwd(&self, id: &str, path: &Path) -> Option<PathBuf> {
        crate::session_meta::origin(id, self.tool().as_str(), path).cwd
    }
    /// The sessions inside a matching file that holds many, each ingested
    /// as if it were a file of its own ([`Listed`]); `None`, the default,
    /// for a file that is one transcript. An error (the file cannot be
    /// opened, or is in a format this adapter does not read) is recorded as
    /// the file's parse failure.
    fn sessions_in(&self, _path: &Path) -> Option<Result<Vec<Listed>>> {
        None
    }
}

/// The adapters ingest runs, in order.
pub fn all() -> Vec<Box<dyn Adapter>> {
    vec![
        Box::new(claude_code::ClaudeCode),
        Box::new(codex::Codex),
        Box::new(dsh::Dsh),
        Box::new(opencode::OpenCode),
        Box::new(muse::Muse),
        Box::new(command_code::CommandCode),
        Box::new(cursor::Cursor),
        Box::new(gemini::Gemini),
    ]
}

/// The configured `transcript_roots` with `~` expanded and globs matched:
/// every existing directory they name, sorted. A pattern that is not a
/// valid glob is skipped with a warning.
pub fn transcript_roots(cfg: &Config) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for pattern in &cfg.transcript_roots {
        let pattern = expand_tilde(pattern);
        match glob::glob(&pattern) {
            Ok(paths) => roots.extend(paths.filter_map(|path| path.ok()).filter(|p| p.is_dir())),
            Err(err) => tracing::warn!("skipping transcript root {pattern:?}: {err}"),
        }
    }
    let excluded: Vec<PathBuf> = cfg
        .exclude_roots
        .iter()
        .map(|e| PathBuf::from(expand_tilde(e)))
        .collect();
    roots.retain(|r| !is_excluded(r, &excluded));
    roots.sort();
    roots.dedup();
    roots
}

/// Whether `path` is read by ingest: a configured `transcript_roots` entry
/// covers it and no `exclude_roots` entry does. A pattern covers a folder
/// when it matches the folder or one above it, so a literal root covers
/// what lies under it; the match is on the path alone, whether or not the
/// folder exists yet, and `*` never crosses a `/`. A `~` in a root expands
/// against `user_home`; with no home, a root that starts with `~` covers
/// nothing and an exclusion that does is ignored.
pub fn root_covers(cfg: &Config, user_home: Option<&Path>, path: &Path) -> bool {
    let options = glob::MatchOptions {
        require_literal_separator: true,
        ..glob::MatchOptions::new()
    };
    let excluded: Vec<PathBuf> = cfg
        .exclude_roots
        .iter()
        .filter_map(|e| crate::config::expand_tilde_in(e, user_home))
        .collect();
    if is_excluded(path, &excluded) {
        return false;
    }
    cfg.transcript_roots
        .iter()
        .filter_map(|r| crate::config::expand_tilde_in(r, user_home))
        .any(|root| {
            if path.starts_with(&root) {
                return true;
            }
            let Ok(pattern) = glob::Pattern::new(&root.to_string_lossy()) else {
                return false;
            };
            path.ancestors()
                .any(|a| pattern.matches_path_with(a, options))
        })
}

/// Whether a walk of a transcript root goes into `entry`: everywhere but
/// the folders inside OpenCode's data folder (its snapshots and cloned
/// repositories), whose files are not transcripts.
pub fn descend(entry: &walkdir::DirEntry) -> bool {
    !(entry.depth() > 0
        && entry.file_type().is_dir()
        && entry.path().parent().is_some_and(opencode::is_data_dir))
}

/// The id hippo gives a session that `agent`'s hook names `raw`, the same
/// id its adapter gives the transcript: Claude Code's as given; Codex's,
/// Gemini CLI's and Cursor's as `<agent>-<raw>`; OpenCode's and dsh's as
/// `<agent>-<id part>` ([`dsh::id_part`]). `None` for another agent.
pub fn session_id(agent: &str, raw: &str) -> Option<String> {
    match agent {
        "claude-code" => Some(raw.to_owned()),
        "codex" | "gemini" | "cursor" => Some(format!("{agent}-{raw}")),
        "opencode" | "dsh" => Some(format!("{agent}-{}", dsh::id_part(raw))),
        _ => None,
    }
}

/// Whether `dir` equals or lies below one of `excluded`.
pub fn is_excluded(dir: &Path, excluded: &[PathBuf]) -> bool {
    excluded
        .iter()
        .any(|e| !e.as_os_str().is_empty() && dir.starts_with(e))
}

fn has_extension_jsonl(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "jsonl")
}

/// A Claude Code Workflow's journal, `…/workflows/<run>/journal.jsonl`:
/// a log of the run's agents, not a transcript. The agents' own
/// transcripts beside it are.
fn is_workflow_journal(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name == "journal.jsonl")
        && path
            .parent()
            .and_then(Path::parent)
            .and_then(Path::file_name)
            .is_some_and(|dir| dir == "workflows")
}

fn is_rollout(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.as_encoded_bytes().starts_with(b"rollout-"))
}

/// The error for a file that opened but is not a transcript its adapter can
/// use. There is no parse-specific `Error` variant, so it is an
/// `InvalidData` I/O error that names `path`.
fn invalid_data(path: &Path, what: &str) -> Error {
    Error::io_at(path, io::Error::new(io::ErrorKind::InvalidData, what))
}

/// Calls `visit` with each line of the JSON Lines file at `path` that holds
/// a JSON value, in file order.
///
/// Blank lines are passed over. A line that is not valid JSON, such as a
/// partly written last line, is skipped with a warning that names the file
/// and the line number and quotes none of the content. Only a failure to
/// open or read the file is an error.
fn each_json_line(path: &Path, visit: impl FnMut(Value)) -> Result<()> {
    let file = File::open(path).map_err(|err| Error::io_at(path, err))?;
    each_json_line_in(BufReader::with_capacity(1 << 18, file), path, visit)
}

/// [`each_json_line`] over lines already open: `path` only names them in
/// warnings and errors.
fn each_json_line_in(
    mut reader: impl BufRead,
    path: &Path,
    mut visit: impl FnMut(Value),
) -> Result<()> {
    let at = |err| Error::io_at(path, err);
    let mut line = Vec::new();
    for number in 1usize.. {
        line.clear();
        if reader.read_until(b'\n', &mut line).map_err(at)? == 0 {
            break;
        }
        let text = line.trim_ascii();
        if text.is_empty() {
            continue;
        }
        match serde_json::from_slice(text) {
            Ok(value) => visit(value),
            Err(err) => tracing::warn!(
                "{}:{number}: skipping a line that is not valid JSON: {err}",
                path.display()
            ),
        }
    }
    Ok(())
}

/// The RFC 3339 timestamp in a JSON field, as UTC. `None` when the field is
/// missing, is not a string, or is not RFC 3339.
fn timestamp(field: Option<&Value>) -> Option<OffsetDateTime> {
    let ts = OffsetDateTime::parse(field?.as_str()?, &Rfc3339).ok()?;
    Some(ts.to_offset(UtcOffset::UTC))
}

/// Appends a turn, numbered after the turns already emitted.
fn push_turn(
    turns: &mut Vec<RawTurn>,
    role: Role,
    ts: OffsetDateTime,
    tool_name: Option<String>,
    text: String,
) {
    let ordinal = u32::try_from(turns.len()).unwrap_or(u32::MAX);
    turns.push(RawTurn {
        ordinal,
        role,
        ts,
        tool_name,
        text,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hook_names_a_session_as_its_adapter_does() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
        let id = |a: &dyn Adapter, root: &Path, file: &Path| a.parse(root, file).unwrap().id;

        let cc = fixtures.join("claude-code");
        assert_eq!(
            session_id("claude-code", "stub-1").as_deref(),
            Some(id(&claude_code::ClaudeCode, &cc, &cc.join("synthetic.jsonl")).as_str())
        );
        let codex = fixtures.join("codex");
        assert_eq!(
            session_id("codex", "01900000-c0de-7000-8000-000000000001").as_deref(),
            Some(
                id(
                    &codex::Codex,
                    &codex,
                    &codex.join("rollout-synthetic.jsonl")
                )
                .as_str()
            )
        );
        let gem = fixtures.join("gemini/.gemini/tmp/work-example");
        assert_eq!(
            session_id("gemini", "5e550000-0000-4000-8000-000000000001").as_deref(),
            Some(
                id(
                    &gemini::Gemini,
                    &gem,
                    &gem.join("chats/session-2026-11-01T09-00-5e550000.jsonl")
                )
                .as_str()
            )
        );
        let dsh_root = fixtures.join("dsh");
        let s1 = "11111111-1111-4111-8111-111111111111";
        let log = dsh_root
            .join("--home-synthetic-shop--")
            .join(s1)
            .join("session.v4.jsonl");
        assert_eq!(
            session_id("dsh", s1).as_deref(),
            Some(id(&dsh::Dsh, &dsh_root, &log).as_str())
        );
        // An id that isn't a plain file name part is hashed, as the
        // adapters hash it.
        assert_eq!(
            session_id("opencode", "ses/../x"),
            Some(format!("opencode-{}", dsh::id_part("ses/../x")))
        );
        assert!(session_id("opencode", "ses/../x")
            .unwrap()
            .starts_with("opencode-h"));
        assert_eq!(session_id("cursor", "c1").as_deref(), Some("cursor-c1"));
        assert_eq!(session_id("muse", "x"), None);
    }
    use std::fs;

    use serde_json::json;

    use crate::redact::redact;

    const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures");

    #[test]
    fn parser_revisions_name_every_revision_id() {
        let id = claude_code::revision(b"{\"type\":\"queued_command\"}").unwrap();
        assert!(
            PARSER_REVISIONS.contains(id),
            "add {id} to PARSER_REVISIONS"
        );
    }

    /// The redaction kinds, in the order they are applied.
    const KINDS: [&str; 10] = [
        "pem", "aws", "github", "provider", "jwt", "auth", "kv", "email", "aadhaar", "phone",
    ];

    /// The lines of `fixtures/redaction/leaks.txt`.
    fn leaks() -> Vec<String> {
        let text = fs::read_to_string(format!("{FIXTURES}/redaction/leaks.txt")).unwrap();
        text.lines().map(str::to_owned).collect()
    }

    /// The turns of each adapter's synthetic transcripts, parsed with
    /// `fixtures/` as the root: Claude Code's two files, then Codex's, then
    /// dsh's normal session, then OpenCode's, from a database built from
    /// the fixture's SQL, then Muse's, then Command Code's, then Cursor's, then Gemini CLI's.
    fn fixture_turns() -> [(&'static str, Vec<RawTurn>); 8] {
        let root = Path::new(FIXTURES);
        let claude_code = [
            "claude-code/synthetic.jsonl",
            "claude-code/stub-1/subagents/agent-a1.jsonl",
        ]
        .into_iter()
        .flat_map(|name| {
            let path = root.join(name);
            assert!(claude_code::ClaudeCode.file_matches(&path), "{name}");
            claude_code::ClaudeCode.parse(root, &path).unwrap().turns
        })
        .collect();
        let path = root.join("codex/rollout-synthetic.jsonl");
        assert!(codex::Codex.file_matches(&path));
        let codex = codex::Codex.parse(root, &path).unwrap().turns;
        let dsh_root = root.join("dsh");
        let path = dsh_root
            .join("--home-synthetic-shop--/11111111-1111-4111-8111-111111111111/session.v4.jsonl");
        assert!(dsh::Dsh.file_matches(&path));
        let dsh = dsh::Dsh.parse(&dsh_root, &path).unwrap().turns;
        let dir = tempfile::tempdir().unwrap();
        let db = opencode::tests::sessions(dir.path());
        assert!(opencode::OpenCode.file_matches(&db));
        let path = opencode::session_path(&db, "ses_1111synthetic0000000001");
        let opencode = opencode::OpenCode.parse(dir.path(), &path).unwrap().turns;
        let path = root.join("muse/2026/11/01/01a1d0f0-0000-7000-8000-000000000001/session.jsonl");
        assert!(muse::Muse.file_matches(&path));
        let muse = muse::Muse.parse(&root.join("muse"), &path).unwrap().turns;
        let path = root.join(
            "command-code/.commandcode/projects/work-example/ee000000-0000-4000-8000-000000000001.jsonl",
        );
        assert!(command_code::CommandCode.file_matches(&path));
        let command_code = command_code::CommandCode
            .parse(&root.join("command-code"), &path)
            .unwrap()
            .turns;
        let cursor_root = root.join("cursor/projects/work-example/agent-transcripts");
        let path = cursor_root.join(
            "aa000000-0000-4000-8000-000000000001/aa000000-0000-4000-8000-000000000001.jsonl",
        );
        assert!(cursor::Cursor.file_matches(&path));
        let cursor = cursor::Cursor.parse(&cursor_root, &path).unwrap().turns;
        let gemini_root = root.join("gemini/.gemini/tmp");
        let path = gemini_root.join("work-example/chats/session-2026-11-01T09-00-5e550000.jsonl");
        assert!(gemini::Gemini.file_matches(&path));
        let gemini = gemini::Gemini.parse(&gemini_root, &path).unwrap().turns;
        [
            ("claude-code", claude_code),
            ("codex", codex),
            ("dsh", dsh),
            ("opencode", opencode),
            ("muse", muse),
            ("command-code", command_code),
            ("cursor", cursor),
            ("gemini", gemini),
        ]
    }

    #[test]
    fn every_leak_is_embedded_verbatim_in_each_adapters_fixture() {
        let leaks = leaks();
        assert_eq!(leaks.len(), 17);
        for (adapter, turns) in fixture_turns() {
            for leak in &leaks {
                assert!(
                    turns.iter().any(|turn| turn.text.contains(leak.as_str())),
                    "no {adapter} turn holds {leak:?}"
                );
            }
        }
    }

    #[test]
    fn redaction_leaves_no_leak_and_every_kind_in_each_adapters_fixture() {
        let leaks = leaks();
        for kind in KINDS {
            let label = format!("{kind} ");
            assert!(
                leaks.iter().any(|leak| leak.starts_with(&label)),
                "leaks.txt has no {kind} line"
            );
        }
        for (adapter, turns) in fixture_turns() {
            let redacted: Vec<String> = turns
                .iter()
                .map(|turn| redact(&turn.text).as_str().to_owned())
                .collect();
            for text in &redacted {
                for leak in &leaks {
                    // The whole line, and the secret without its label.
                    let (_, secret) = leak.split_once(' ').unwrap();
                    assert!(
                        !text.contains(leak.as_str()),
                        "{adapter}: {leak:?} survived"
                    );
                    assert!(!text.contains(secret), "{adapter}: {secret:?} survived");
                }
            }
            for kind in KINDS {
                let marker = format!("[redacted:{kind}]");
                assert!(
                    redacted.iter().any(|text| text.contains(&marker)),
                    "{adapter}: no turn holds {marker}"
                );
            }
        }
    }

    #[test]
    fn json_lines_skip_blank_and_bad_lines() {
        let dir = tempfile::tempdir().unwrap();
        let read = |name: &str, bytes: &[u8]| {
            let path = dir.path().join(name);
            fs::write(&path, bytes).unwrap();
            let mut seen = Vec::new();
            each_json_line(&path, |value| seen.push(value)).unwrap();
            seen
        };
        // CRLF, blank lines, text, invalid UTF-8, a cut-off object and a
        // last line with no newline.
        let whole = read(
            "whole.jsonl",
            b"{\"n\":1}\r\n\r\n  \t\n\
              not json\n\xff\xfe{\"n\":2}\n{\"n\":\n{\"n\":3}\n[4]",
        );
        assert_eq!(whole, [json!({"n": 1}), json!({"n": 3}), json!([4])]);
        // A partly written last line is skipped, not an error.
        let cut = read("cut.jsonl", b"{\"n\":1}\n{\"n\":2,\"text\":\"par");
        assert_eq!(cut, [json!({"n": 1})]);
        assert!(read("empty.jsonl", b"").is_empty());

        let err = each_json_line(&dir.path().join("gone.jsonl"), |_| {}).unwrap_err();
        assert!(
            matches!(&err, Error::Io(e) if e.kind() == io::ErrorKind::NotFound),
            "{err}"
        );
        assert!(err.to_string().contains("gone.jsonl"), "{err}");
    }

    #[test]
    fn timestamps_are_rfc_3339_in_utc() {
        let ts = |text: &str| timestamp(Some(&json!(text)));
        let utc = ts("2026-11-01T10:00:00.5Z").unwrap();
        assert_eq!(utc, time::macros::datetime!(2026-11-01 10:00:00.5 UTC));
        let shifted = ts("2026-11-01T19:30:00.5+09:30").unwrap();
        assert_eq!(shifted, utc);
        assert_eq!(shifted.offset(), UtcOffset::UTC);
        // The offset is required.
        for bad in [
            "",
            "yesterday",
            "2026-11-01",
            "2026-11-01T10:00:00",
            "1762000000",
        ] {
            assert_eq!(ts(bad), None, "{bad:?}");
        }
        assert_eq!(timestamp(Some(&json!(1_762_000_000))), None);
        assert_eq!(timestamp(Some(&Value::Null)), None);
        assert_eq!(timestamp(None), None);
    }

    #[test]
    fn turns_are_numbered_in_the_order_they_are_pushed() {
        let ts = time::macros::datetime!(2026-11-01 10:00:00 UTC);
        let mut turns = Vec::new();
        push_turn(&mut turns, Role::User, ts, None, "a".into());
        push_turn(&mut turns, Role::Tool, ts, Some("Read".into()), "b".into());
        let numbered: Vec<_> = turns
            .iter()
            .map(|turn| (turn.ordinal, turn.role, turn.tool_name.as_deref()))
            .collect();
        assert_eq!(
            numbered,
            [(0, Role::User, None), (1, Role::Tool, Some("Read"))]
        );
    }

    #[test]
    fn roots_expand_globs_to_existing_directories() {
        let dir = tempfile::tempdir().unwrap();
        for profile in [".claude", ".claude-work"] {
            fs::create_dir_all(dir.path().join(profile).join("projects")).unwrap();
        }
        fs::write(dir.path().join(".claude-file"), "").unwrap();
        let home = dir.path().to_str().unwrap();
        let cfg = Config {
            home: dir.path().join(".hippo"),
            workspace: Some(dir.path().to_path_buf()),
            transcript_roots: vec![
                format!("{home}/.claude*/projects"),
                format!("{home}/missing"),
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
        let roots = transcript_roots(&cfg);
        assert_eq!(
            roots,
            [
                dir.path().join(".claude/projects"),
                dir.path().join(".claude-work/projects")
            ]
        );
        // A root turned off is skipped.
        let cfg = Config {
            exclude_roots: vec![format!("{home}/.claude-work")],
            ..cfg
        };
        assert_eq!(
            transcript_roots(&cfg),
            [dir.path().join(".claude/projects")]
        );
    }

    #[test]
    fn files_are_claimed_by_name() {
        let claude = claude_code::ClaudeCode;
        let codex = codex::Codex;
        for (path, claude_takes, codex_takes) in [
            ("p/abc.jsonl", true, false),
            ("p/abc/subagents/agent-1.jsonl", true, false),
            ("p/abc/subagents/workflows/wf_1/agent-a1.jsonl", true, false),
            ("p/abc/subagents/workflows/wf_1/journal.jsonl", false, false),
            ("p/abc/journal.jsonl", true, false),
            (
                "2026/11/01/rollout-2026-11-01T03-36-53-x.jsonl",
                false,
                true,
            ),
            ("p/notes.json", false, false),
            ("p/rollout-notes.md", false, false),
        ] {
            let path = Path::new(path);
            assert_eq!(
                claude.file_matches(path),
                claude_takes,
                "{}",
                path.display()
            );
            assert_eq!(codex.file_matches(path), codex_takes, "{}", path.display());
        }
    }

    fn roots(roots: &[&str], exclude: &[&str]) -> Config {
        let mut cfg = Config::defaults_in(Path::new("/u/.hippo"));
        cfg.transcript_roots = roots.iter().map(|r| (*r).to_owned()).collect();
        cfg.exclude_roots = exclude.iter().map(|r| (*r).to_owned()).collect();
        cfg
    }

    #[test]
    fn root_covers_the_default_roots_against_the_given_home() {
        let cfg = Config::defaults_in(Path::new("/u/.hippo"));
        let home = Some(Path::new("/u"));
        assert!(root_covers(&cfg, home, Path::new("/u/.claude/projects")));
        assert!(root_covers(
            &cfg,
            home,
            Path::new("/u/.claude-work/projects")
        ));
        assert!(root_covers(&cfg, home, Path::new("/u/.codex/sessions")));
        // Under a root, and a folder that doesn't exist.
        assert!(root_covers(
            &cfg,
            home,
            Path::new("/u/.codex/sessions/2026/12")
        ));
        assert!(!root_covers(&cfg, home, Path::new("/tmp/x")));
        assert!(!root_covers(
            &cfg,
            home,
            Path::new("/elsewhere/codex/sessions")
        ));
        // With no home a `~` root covers nothing.
        assert!(!root_covers(&cfg, None, Path::new("/u/.claude/projects")));
    }

    #[test]
    fn root_covers_stops_a_star_at_a_slash() {
        let cfg = roots(&["~/a*/projects"], &[]);
        let home = Some(Path::new("/u"));
        assert!(root_covers(&cfg, home, Path::new("/u/ab/projects")));
        assert!(!root_covers(&cfg, home, Path::new("/u/a/b/projects")));
    }

    #[test]
    fn root_covers_a_literal_root_and_what_lies_under_it_unless_excluded() {
        let cfg = roots(&["/data/claude"], &["/data/claude/old"]);
        assert!(root_covers(&cfg, None, Path::new("/data/claude")));
        assert!(root_covers(&cfg, None, Path::new("/data/claude/projects")));
        assert!(!root_covers(
            &cfg,
            None,
            Path::new("/data/claude/old/projects")
        ));
        assert!(!root_covers(&cfg, None, Path::new("/data/claudex")));
    }
}
