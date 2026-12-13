use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;
use time::OffsetDateTime;

use super::*;
use crate::adapters::Role;
use crate::fleet::managed::{claude_drop_in, NodeMap};
use crate::guard::{self, CallState};
use crate::hooks::{self, claude_settings_path};
use crate::index::{Index, SessionSource, Turn};
use crate::records::Tool;
use crate::redact::redact;

const DAY: &str = "2026-12-01";

struct NoAccounts;

impl AccountsByUid for NoAccounts {
    fn home_of(&self, _: u32) -> Option<PathBuf> {
        None
    }
}

struct NoPlists;

impl PlistReader for NoPlists {
    fn read(&self, _: &Path) -> Option<Value> {
        None
    }
}

fn hooked() -> Standings {
    GuardAgent::ALL
        .iter()
        .map(|a| (a.name(), Standing::Hooked))
        .collect()
}

fn world() -> (tempfile::TempDir, Index) {
    let home = tempfile::tempdir().unwrap();
    let index = Index::open(home.path(), true).unwrap();
    (home, index)
}

fn put(index: &mut Index, id: &str, tool: Tool, day: &str, names: &[&str]) {
    let at = OffsetDateTime::parse(
        &format!("{day}T10:00:00Z"),
        &time::format_description::well_known::Rfc3339,
    )
    .unwrap();
    let mut turns = vec![Turn {
        ordinal: 0,
        role: Role::User,
        ts: at,
        tool_name: None,
        text: redact("please do it"),
    }];
    for name in names {
        for text in [format!("{name} {{\"x\":1}}"), "ok".to_owned()] {
            turns.push(Turn {
                ordinal: turns.len() as u32,
                role: Role::Tool,
                ts: at,
                tool_name: Some((*name).to_owned()),
                text: redact(&text),
            });
        }
    }
    let path = format!("/t/{id}.jsonl");
    let source = SessionSource {
        id,
        tool,
        transcript_path: Path::new(&path),
        file_hash: "h",
    };
    index.replace_session(&source, &turns).unwrap();
}

fn answer(home: &Path, day: &str, session: &str, n: usize) {
    let file = guard::sessions_path(home, day).join(session);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, ".".repeat(n)).unwrap();
}

fn row<'a>(counted: &'a Counted, agent: &str) -> &'a UnguardedRow {
    counted.rows.iter().find(|r| r.agent == agent).unwrap()
}

#[test]
fn five_matcher_calls_and_three_answered_bytes_leave_two_unguarded() {
    let (home, mut index) = world();
    put(
        &mut index,
        "s1",
        Tool::ClaudeCode,
        DAY,
        &["Bash", "Read", "Edit", "WebFetch", "mcp__fs__read"],
    );
    answer(home.path(), DAY, "s1", 3);
    let counted = count_with(home.path(), &index, DAY, &hooked()).unwrap();
    let r = row(&counted, "claude-code");
    assert_eq!(r.checked, 3);
    assert_eq!(r.unguarded.total(), 2);
    assert_eq!(r.unguarded.unknown, 2);
    assert!(counted.mismatched.is_empty());
}

#[test]
fn glob_grep_task_and_lookalike_names_are_not_counted() {
    let (home, mut index) = world();
    put(
        &mut index,
        "s1",
        Tool::ClaudeCode,
        DAY,
        &["Glob", "Grep", "Task", "TodoWrite", "NotebookRead", "Bash"],
    );
    let counted = count_with(home.path(), &index, DAY, &hooked()).unwrap();
    let r = row(&counted, "claude-code");
    assert_eq!(r.checked, 0);
    assert_eq!(r.unguarded.total(), 1);
}

#[test]
fn calls_on_another_day_and_other_agents_use_their_own_matchers() {
    let (home, mut index) = world();
    put(&mut index, "a", Tool::ClaudeCode, "2026-12-02", &["Bash"]);
    put(
        &mut index,
        "c",
        Tool::Codex,
        DAY,
        &["exec_command", "apply_patch", "mcp__x__y", "update_plan"],
    );
    put(
        &mut index,
        "g",
        Tool::Gemini,
        DAY,
        &["run_shell_command", "read_file", "list_directory"],
    );
    let counted = count_with(home.path(), &index, DAY, &hooked()).unwrap();
    assert_eq!(counted.rows.len(), 2);
    assert_eq!(row(&counted, "codex").unguarded.total(), 3);
    assert_eq!(row(&counted, "gemini").unguarded.total(), 2);
}

#[test]
fn more_answered_than_transcript_is_clamped_and_listed() {
    let (home, mut index) = world();
    put(&mut index, "s1", Tool::ClaudeCode, DAY, &["Bash", "Read"]);
    answer(home.path(), DAY, "s1", 5);
    let counted = count_with(home.path(), &index, DAY, &hooked()).unwrap();
    let r = row(&counted, "claude-code");
    assert_eq!(r.checked, 5);
    assert_eq!(r.unguarded.total(), 0);
    assert_eq!(
        counted.mismatched,
        vec![Mismatch {
            session: "s1".into(),
            agent: "claude-code".into(),
            transcript: 2,
            answered: 5,
        }]
    );
}

#[test]
fn sub_agent_transcripts_count_against_their_parent_session() {
    let (home, mut index) = world();
    put(&mut index, "p1", Tool::ClaudeCode, DAY, &["Bash"]);
    put(
        &mut index,
        "p1-agent-a7",
        Tool::ClaudeCode,
        DAY,
        &["Bash", "Read"],
    );
    answer(home.path(), DAY, "p1", 3);
    let counted = count_with(home.path(), &index, DAY, &hooked()).unwrap();
    let r = row(&counted, "claude-code");
    assert_eq!((r.checked, r.unguarded.total()), (3, 0));
    assert!(counted.mismatched.is_empty());
}

#[test]
fn an_unsafe_session_id_is_looked_up_by_its_safe_name() {
    let (home, mut index) = world();
    let id = "../odd id";
    put(&mut index, id, Tool::ClaudeCode, DAY, &["Bash", "Bash"]);
    guard::count_call(home.path(), Some(id), CallState::Answered);
    let day = guard::day_of(OffsetDateTime::now_utc());
    let moved = guard::sessions_path(home.path(), &day);
    fs::rename(&moved, guard::sessions_path(home.path(), DAY)).unwrap();
    let counted = count_with(home.path(), &index, DAY, &hooked()).unwrap();
    let r = row(&counted, "claude-code");
    assert_eq!((r.checked, r.unguarded.total()), (1, 1));
}

#[test]
fn no_hook_policy_failed_ran_and_unknown_follow_their_order() {
    let (home, mut index) = world();
    for id in ["a", "b", "c"] {
        put(&mut index, id, Tool::ClaudeCode, DAY, &["Bash", "Bash"]);
    }
    put(&mut index, "x", Tool::Codex, DAY, &["apply_patch"]);
    put(&mut index, "y", Tool::Gemini, DAY, &["read_file"]);
    let failure = format!("{DAY}T09:00:00Z");
    let lines = [
        serde_json::json!({"at": failure, "agent": "claude-code", "session": "b", "failure": "x", "call": "proceeded (fail = open)"}),
        serde_json::json!({"at": failure, "agent": "claude-code", "session": "c", "failure": "x", "call": "refused (fail = closed)"}),
    ];
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    fs::create_dir_all(home.path().join("guard")).unwrap();
    fs::write(guard::failures_path(home.path()), text).unwrap();
    let mut standing = hooked();
    standing.insert("codex", Standing::NoHook);
    standing.insert("gemini", Standing::Policy);
    let counted = count_with(home.path(), &index, DAY, &standing).unwrap();
    assert_eq!(
        row(&counted, "claude-code").unguarded,
        Unguarded {
            no_hook: 0,
            policy: 0,
            failed_ran: 2,
            unknown: 4
        }
    );
    assert_eq!(row(&counted, "codex").unguarded.no_hook, 1);
    assert_eq!(row(&counted, "gemini").unguarded.policy, 1);
}

#[test]
fn a_failure_on_another_day_is_not_this_days_failed_ran() {
    let (home, mut index) = world();
    put(&mut index, "a", Tool::ClaudeCode, DAY, &["Bash"]);
    fs::create_dir_all(home.path().join("guard")).unwrap();
    fs::write(
        guard::failures_path(home.path()),
        "{\"at\":\"2026-11-30T09:00:00Z\",\"session\":\"a\",\"call\":\"proceeded (fail = open)\"}\n",
    )
    .unwrap();
    let counted = count_with(home.path(), &index, DAY, &hooked()).unwrap();
    assert_eq!(row(&counted, "claude-code").unguarded.unknown, 1);
}

#[test]
fn cursor_is_listed_as_unread_and_never_counted() {
    let (home, mut index) = world();
    put(&mut index, "u", Tool::Cursor, DAY, &["Shell", "Read"]);
    let counted = count_with(home.path(), &index, DAY, &hooked()).unwrap();
    assert!(counted.rows.is_empty());
    assert_eq!(counted.unread, vec!["cursor".to_owned()]);
}

struct Node {
    dir: tempfile::TempDir,
    dirs: AgentDirs,
    paths: Paths,
}

fn node() -> Node {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    fs::create_dir_all(home.join(".claude")).unwrap();
    let dirs = AgentDirs {
        user_home: Some(home),
        claude_config_dir: None,
        codex_home: None,
    };
    let paths = Paths::under_for(&dir.path().join("root"), false);
    Node { dir, dirs, paths }
}

impl Node {
    fn standing(&self) -> Standing {
        standings(&self.dirs, &self.paths, &NoAccounts, &NoPlists)["claude-code"]
    }

    fn user_guard(&self) {
        let path = claude_settings_path(&self.dir.path().join("home/.claude"));
        let plan =
            hooks::guard_plan(&path, GuardAgent::ClaudeCode, "/opt/cyber", 2000, false).unwrap();
        fs::write(path, plan.text).unwrap();
    }

    fn managed_guard(&self) {
        fs::create_dir_all(&self.paths.drop_in_dir).unwrap();
        fs::write(
            &self.paths.drop_in,
            claude_drop_in("/opt/cyber/bin/cyber", 2000),
        )
        .unwrap();
        fs::create_dir_all(self.paths.node_map.parent().unwrap()).unwrap();
        fs::write(&self.paths.node_map, NodeMap::new(2000).render()).unwrap();
    }

    fn disable_hooks(&self) {
        fs::write(
            &self.paths.claude_managed_settings,
            "{\"disableAllHooks\": true}",
        )
        .unwrap();
    }
}

#[test]
fn a_node_with_no_guard_installed_is_no_hook() {
    let n = node();
    assert_eq!(n.standing(), Standing::NoHook);
}

#[test]
fn a_user_level_guard_or_an_allowed_managed_guard_is_hooked() {
    let n = node();
    n.user_guard();
    assert_eq!(n.standing(), Standing::Hooked);
    let m = node();
    m.managed_guard();
    assert_eq!(m.standing(), Standing::Hooked);
}

#[test]
fn managed_hooks_that_an_administrator_switched_off_are_policy() {
    let n = node();
    n.managed_guard();
    n.disable_hooks();
    assert_eq!(n.standing(), Standing::Policy);
    n.user_guard();
    assert_eq!(n.standing(), Standing::Hooked);
}

#[test]
fn a_users_own_off_switch_is_not_policy_so_it_counts_as_unknown() {
    let (home, mut index) = world();
    put(&mut index, "x", Tool::Codex, DAY, &["apply_patch"]);
    let n = node();
    n.managed_guard();
    let standing = standings(&n.dirs, &n.paths, &NoAccounts, &NoPlists);
    assert_eq!(standing["codex"], Standing::NoHook);
    let mut standing = standing;
    standing.insert("codex", Standing::Hooked);
    let counted = count_with(home.path(), &index, DAY, &standing).unwrap();
    assert_eq!(row(&counted, "codex").unguarded.unknown, 1);
}

#[test]
fn a_flushed_report_holds_only_the_listed_fields() {
    let (home, mut index) = world();
    let today = guard::day_of(OffsetDateTime::now_utc());
    let secret_session = "sess-4f1c-secret";
    put(
        &mut index,
        secret_session,
        Tool::ClaudeCode,
        &today,
        &["Bash", "Read", "Glob"],
    );
    answer(home.path(), &today, secret_session, 1);
    put(&mut index, "c1", Tool::Codex, &today, &["apply_patch"]);
    let out = home.path().join("report.jsonl");
    let mut standing = hooked();
    standing.insert("codex", Standing::NoHook);
    let summary = flush_with(home.path(), &index, &standing, Some(&out)).unwrap();
    assert_eq!(summary.written.as_deref(), Some(out.as_path()));
    let text = fs::read_to_string(&out).unwrap();
    assert_eq!(text, summary.report);
    let lines: Vec<Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 2);
    let top: BTreeSet<&str> = ["kind", "day", "agent", "checked", "unguarded"].into();
    let inner: BTreeSet<&str> = ["no_hook", "policy", "failed_ran", "unknown"].into();
    for line in &lines {
        let keys: BTreeSet<&str> = line
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, top);
        let keys: BTreeSet<&str> = line["unguarded"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, inner);
        assert_eq!(line["kind"], "unguarded_count");
        assert_eq!(line["day"], today.as_str());
    }
    assert!(!text.contains(secret_session));
    assert!(!text.contains(home.path().to_str().unwrap()));
    let claude = lines.iter().find(|l| l["agent"] == "claude-code").unwrap();
    assert_eq!(claude["checked"], 1);
    assert_eq!(claude["unguarded"]["unknown"], 1);
    let codex = lines.iter().find(|l| l["agent"] == "codex").unwrap();
    assert_eq!(codex["unguarded"]["no_hook"], 1);
}

#[test]
fn flush_without_a_file_returns_the_report_and_writes_nothing() {
    let (home, mut index) = world();
    let today = guard::day_of(OffsetDateTime::now_utc());
    put(&mut index, "s", Tool::ClaudeCode, &today, &["Bash"]);
    let summary = flush_with(home.path(), &index, &hooked(), None).unwrap();
    assert!(summary.written.is_none());
    assert_eq!(summary.report.lines().count(), 1);
    assert_eq!(summary.days, vec![today]);
    assert_eq!(summary.unread, vec!["cursor".to_owned()]);
}

#[test]
fn flush_skips_days_older_than_the_window() {
    let (home, mut index) = world();
    put(&mut index, "old", Tool::ClaudeCode, "2020-01-01", &["Bash"]);
    answer(home.path(), "2020-01-01", "old", 1);
    let summary = flush_with(home.path(), &index, &hooked(), None).unwrap();
    assert!(summary.rows.is_empty() && summary.days.is_empty());
}

#[test]
fn a_bad_day_is_refused() {
    let (home, index) = world();
    assert!(count_with(home.path(), &index, "yesterday", &hooked()).is_err());
}
