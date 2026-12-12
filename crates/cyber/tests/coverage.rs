use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use cyber_core::adapters::Role;
use cyber_core::hook_log::{self, Event, HookRun, Outcome as Ran, Why};
use cyber_core::index::{Index, SessionSource, Turn};
use cyber_core::records::Tool;
use cyber_core::redact::redact;
use cyber_core::rollup;
use serde_json::Value;
use time::{Duration, OffsetDateTime};

const CYBER: &str = env!("CARGO_BIN_EXE_cyber");
const NO_WORKSPACE: &str = "# workspace = none yet: `cyber init` sets it\n";

fn ago(hours: i64) -> OffsetDateTime {
    OffsetDateTime::now_utc() - Duration::hours(hours)
}

fn days(n: i64) -> i64 {
    n * 24
}

struct World {
    _dir: tempfile::TempDir,
    user: PathBuf,
    home: PathBuf,
    index: Index,
}

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let user = dir.path().canonicalize().unwrap().join("u");
        let home = user.join(".cyber");
        fs::create_dir_all(&home).unwrap();
        fs::write(home.join("config.toml"), NO_WORKSPACE).unwrap();
        let index = Index::open(&home, true).unwrap();
        World {
            _dir: dir,
            user,
            home,
            index,
        }
    }

    fn config(&self, extra: &str) {
        fs::write(
            self.home.join("config.toml"),
            format!("{NO_WORKSPACE}{extra}\n"),
        )
        .unwrap();
    }

    fn cmd(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        let mut cmd = Command::new(CYBER);
        cmd.env_clear()
            .env("HOME", &self.user)
            .env("CYBER_HOME", &self.home)
            .env("PATH", "/usr/bin:/bin")
            .env("TZ", "UTC");
        for (k, v) in env {
            cmd.env(k, v);
        }
        cmd.args(args)
            .current_dir(&self.user)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        let out = self.cmd(args, &[]);
        assert!(out.status.success(), "{args:?}: {}", said(&out));
        String::from_utf8(out.stdout).unwrap()
    }

    fn profile(&self, name: &str) -> PathBuf {
        let dir = self.user.join(name);
        fs::create_dir_all(dir.join("projects")).unwrap();
        dir
    }

    fn install(&self, agent: &str, hours: i64) {
        self.ok(&["hooks", "install", "--agent", agent]);
        self.backdate(hours);
    }

    fn backdate(&self, hours: i64) {
        let path = self.home.join("installed-hooks.json");
        let mut record: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        let at = ago(hours)
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap();
        for row in record["rows"].as_array_mut().unwrap() {
            row["at"] = at.clone().into();
        }
        fs::write(path, record.to_string()).unwrap();
    }

    fn repoint(&self, file: &Path, new: &Path) {
        let text = fs::read_to_string(file).unwrap();
        fs::write(file, text.replace(CYBER, &new.display().to_string())).unwrap();
    }

    fn session(&mut self, id: &str, tool: Tool, path: &Path, ts: OffsetDateTime) {
        let turn = |ordinal: u32, role: Role, ts: OffsetDateTime| Turn {
            ordinal,
            role,
            ts,
            tool_name: None,
            text: redact("a synthetic turn"),
        };
        let source = SessionSource {
            id,
            tool,
            transcript_path: path,
            file_hash: id,
        };
        self.index
            .replace_session(
                &source,
                &[
                    turn(0, Role::User, ts),
                    turn(1, Role::Assistant, ts + Duration::minutes(1)),
                ],
            )
            .unwrap();
    }

    fn claude(&mut self, id: &str, profile: &Path, ts: OffsetDateTime) {
        let path = profile.join(format!("projects/p/{id}.jsonl"));
        self.session(id, Tool::ClaudeCode, &path, ts);
    }

    fn codex(&mut self, name: &str, source: &str, ts: OffsetDateTime) {
        let path = self
            .user
            .join(format!(".codex/sessions/rollout-{name}.jsonl"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            format!(
                "{{\"timestamp\":\"2026-12-01T08:00:00.000Z\",\"type\":\"session_meta\",\"payload\":{{\"id\":\"{name}\",\"cwd\":\"/work/app\",\"source\":{source}}}}}\n"
            ),
        )
        .unwrap();
        self.session(&format!("codex-{name}"), Tool::Codex, &path, ts);
    }

    fn log(
        &self,
        agent: &str,
        id: &str,
        at: OffsetDateTime,
        outcome: Ran,
        why: Option<Why>,
        source: &str,
    ) {
        let mut run = HookRun::new(at, agent, id, Event::Start);
        run.outcome = outcome;
        run.why = why;
        run.source = Some(source.to_owned());
        run.ms = 38;
        hook_log::append(&self.home, &run, true);
    }

    fn deliver(&self, id: &str, ts: OffsetDateTime) {
        self.log(
            "claude-code",
            id,
            ts + Duration::minutes(1),
            Ran::Delivered,
            None,
            "startup",
        );
    }

    fn open_window(&self, hours: i64) {
        self.log(
            "claude-code",
            "opened",
            ago(hours),
            Ran::Empty,
            None,
            "startup",
        );
    }

    fn sessions(&mut self, prefix: &str, profile: &Path, n: usize, delivered: usize) {
        for i in 0..n {
            let id = format!("{prefix}{i}");
            let ts = ago(days(1) + i as i64);
            self.claude(&id, profile, ts);
            if i < delivered {
                self.deliver(&id, ts);
            }
        }
    }

    fn refresh(&self) {
        rollup::refresh(&self.home, None, &self.index).unwrap();
    }

    fn report(&self, extra: &[&str]) -> Value {
        self.report_with(extra, &[])
    }

    fn report_with(&self, extra: &[&str], env: &[(&str, &str)]) -> Value {
        self.refresh();
        let mut args = vec!["doctor", "--coverage", "--json"];
        args.extend(extra);
        let out = self.cmd(&args, env);
        assert!(
            matches!(out.status.code(), Some(0 | 1)),
            "{args:?}: {}",
            said(&out)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }

    fn coverage(&self, extra: &[&str]) -> (Option<i32>, String) {
        self.coverage_with(extra, &[])
    }

    fn coverage_with(&self, extra: &[&str], env: &[(&str, &str)]) -> (Option<i32>, String) {
        self.refresh();
        self.coverage_no_ingest(extra, env)
    }

    fn coverage_no_ingest(&self, extra: &[&str], env: &[(&str, &str)]) -> (Option<i32>, String) {
        let mut args = vec!["doctor", "--coverage"];
        args.extend(extra);
        let out = self.cmd(&args, env);
        (out.status.code(), said(&out))
    }

    fn row(&self) -> (String, String) {
        let out = self.cmd(&["doctor"], &[]);
        let table = said(&out);
        let line = table
            .lines()
            .find_map(|l| l.strip_prefix("coverage | "))
            .unwrap_or_else(|| panic!("no coverage row in\n{table}"));
        let (status, detail) = line.split_once(" | ").unwrap();
        (status.to_owned(), detail.to_owned())
    }

    fn row_after_ingest(&self) -> (String, String) {
        self.refresh();
        self.row()
    }
}

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn miss<'a>(v: &'a Value, id: &str) -> &'a Value {
    v["misses"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["session"] == id)
        .unwrap_or_else(|| panic!("no miss for {id} in {}", v["misses"]))
}

fn assert_has_every_key(v: &Value) {
    for key in [
        "window_days",
        "window_start",
        "eligible",
        "covered",
        "rate",
        "by_agent",
        "by_profile",
        "by_repository",
        "automated",
        "outside_target",
        "unmatched_profiles",
        "rows",
        "open",
        "misses",
        "days",
        "p95_start_ms",
    ] {
        assert!(v.get(key).is_some(), "no {key} in {v}");
    }
}

fn kinds(v: &Value) -> Vec<String> {
    v["open"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["kind"].as_str().unwrap().to_owned())
        .collect()
}

fn row_of<'a>(v: &'a Value, agent: &str, profile: Option<&str>) -> &'a Value {
    v["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["agent"] == agent && r["profile"] == profile.map_or(Value::Null, Into::into))
        .unwrap_or_else(|| panic!("no {agent} row in {}", v["rows"]))
}

#[test]
fn ten_sessions_with_one_missing_run_plus_subagents_and_an_automated_one() {
    let mut w = World::new();
    let claude = w.profile(".claude");
    w.install("claude-code", days(10));
    w.open_window(days(9));
    for i in 0..10 {
        let id = format!("s{i}");
        let ts = ago(days(1) + i);
        w.claude(&id, &claude, ts);
        if i != 3 {
            w.deliver(&id, ts);
        }
    }
    w.codex("sub-a", r#"{"subagent":"review"}"#, ago(30));
    w.codex(
        "sub-b",
        r#"{"subagent":{"thread_spawn":{"parent_thread_id":"p"}}}"#,
        ago(31),
    );
    w.codex("exec", r#""exec""#, ago(32));

    let v = w.report(&[]);
    assert_eq!(
        (v["eligible"].as_u64(), v["covered"].as_u64()),
        (Some(10), Some(9))
    );
    assert_eq!(v["rate"], 0.9);
    assert_eq!(v["window_days"], 14);
    assert_eq!(v["automated"]["eligible"], 1);
    assert_eq!(v["automated"]["covered"], 0);
    let agents = v["by_agent"].as_array().unwrap();
    assert_eq!(agents.len(), 1);
    assert_eq!(agents[0]["name"], "claude-code");
    assert_eq!(v["misses"].as_array().unwrap().len(), 1);
    assert_eq!(miss(&v, "s3")["reason"], "no-hook-run");

    let (code, text) = w.coverage(&[]);
    assert_eq!(code, Some(0), "{text}");
    assert!(
        text.starts_with("coverage   90% of 10 sessions, "),
        "{text}"
    );
    assert!(text.contains("no hook run"), "{text}");
}

#[test]
fn a_session_whose_only_line_is_an_error_and_a_compact_that_failed_after_a_delivery() {
    let mut w = World::new();
    let claude = w.profile(".claude");
    w.install("claude-code", days(10));
    w.open_window(days(5));
    let t = ago(30);
    w.claude("only-error", &claude, t);
    w.log(
        "claude-code",
        "only-error",
        t,
        Ran::Error,
        Some(Why::Io),
        "startup",
    );
    w.claude("then-compact", &claude, t);
    w.log(
        "claude-code",
        "then-compact",
        t,
        Ran::Delivered,
        None,
        "startup",
    );
    w.log(
        "claude-code",
        "then-compact",
        t + Duration::hours(2),
        Ran::Error,
        Some(Why::Budget),
        "compact",
    );
    w.claude("forgiven", &claude, t);
    w.log(
        "claude-code",
        "forgiven",
        t,
        Ran::Error,
        Some(Why::Timeout),
        "startup",
    );
    w.log(
        "claude-code",
        "forgiven",
        t + Duration::seconds(1),
        Ran::Delivered,
        None,
        "startup",
    );

    let v = w.report(&[]);
    assert_eq!(
        (v["eligible"].as_u64(), v["covered"].as_u64()),
        (Some(3), Some(1))
    );
    assert_eq!(miss(&v, "only-error")["reason"], "hook-error");
    assert_eq!(miss(&v, "only-error")["why"], "io");
    let later = miss(&v, "then-compact");
    assert_eq!(later["reason"], "hook-error");
    assert_eq!(later["why"], "budget");
    assert_eq!(later["source"], "compact");
    assert!(v["misses"]
        .as_array()
        .unwrap()
        .iter()
        .all(|m| m["session"] != "forgiven"));
    let (_, text) = w.coverage(&[]);
    assert!(text.contains("hook error (budget, on compact)"), "{text}");
}

#[test]
fn with_no_hook_log_line_and_no_record_the_window_has_not_opened() {
    let mut w = World::new();
    let claude = w.profile(".claude");
    w.ok(&["hooks", "install", "--agent", "claude-code"]);
    fs::remove_file(w.home.join("installed-hooks.json")).unwrap();
    w.config(&format!(
        "transcript_roots = [\"{}\"]",
        w.user.join("elsewhere").display()
    ));
    w.claude("early", &claude, ago(5));

    let v = w.report(&[]);
    assert!(v["window_start"].is_null());
    assert!(v["rate"].is_null());
    assert_eq!(v["eligible"], 0);
    assert!(v["days"].as_array().unwrap().is_empty());
    assert_eq!(kinds(&v), ["hooked-not-read"]);
    assert!(v["open"][0]["command"].is_null());
    assert!(v["open"][0]["fix"]
        .as_str()
        .unwrap()
        .contains("to transcript_roots in config.toml"));
    let (status, detail) = w.row_after_ingest();
    assert_eq!(status, "warn");
    assert!(
        detail.starts_with("coverage: measuring; 1 open: "),
        "{detail}"
    );
    let (_, text) = w.coverage(&[]);
    assert!(text.starts_with("coverage   not measured yet"), "{text}");
}

#[test]
fn the_shown_percentage_is_floored_and_the_command_fails_below_the_target() {
    let mut w = World::new();
    let claude = w.profile(".claude");
    w.install("claude-code", days(10));
    w.open_window(days(9));
    w.sessions("s", &claude, 90, 89);
    let (code, text) = w.coverage(&[]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.starts_with("coverage   98% of 90 sessions"), "{text}");
    let v = w.report(&[]);
    assert!(v["rate"].as_f64().unwrap() < 0.99);

    w.sessions("t", &claude, 10, 10);
    let (code, text) = w.coverage(&[]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.starts_with("coverage   99% of 100 sessions"), "{text}");
}

#[test]
fn under_twenty_sessions_the_row_is_ok_and_the_command_passes_whatever_the_rate() {
    let mut w = World::new();
    let claude = w.profile(".claude");
    w.install("claude-code", days(10));
    w.open_window(days(9));
    w.sessions("s", &claude, 10, 9);
    let (code, text) = w.coverage(&[]);
    assert_eq!(code, Some(0), "{text}");
    let (status, detail) = w.row_after_ingest();
    assert_eq!(
        (status.as_str(), detail.as_str()),
        ("ok", "coverage: measuring")
    );
}

#[test]
fn nineteen_sessions_are_measuring_and_twenty_with_one_miss_are_below_the_target() {
    let mut w = World::new();
    let claude = w.profile(".claude");
    w.install("claude-code", days(10));
    w.open_window(days(9));
    w.sessions("s", &claude, 19, 18);
    let (code, text) = w.coverage(&[]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.starts_with("coverage   94% of 19 sessions"), "{text}");
    assert_eq!(w.row(), ("ok".to_owned(), "coverage: measuring".to_owned()));

    let mut w = World::new();
    let claude = w.profile(".claude");
    w.install("claude-code", days(10));
    w.open_window(days(9));
    w.sessions("s", &claude, 20, 19);
    let (code, text) = w.coverage(&[]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.starts_with("coverage   95% of 20 sessions"), "{text}");
    assert_eq!(
        w.row(),
        ("ok".to_owned(), "coverage 95% of 20 sessions".to_owned())
    );
}

#[test]
fn sessions_from_before_the_first_log_line_are_outside_the_window() {
    let mut w = World::new();
    let claude = w.profile(".claude");
    w.install("claude-code", days(3));
    w.open_window(days(3));
    w.claude("old", &claude, ago(days(5)));
    w.claude("new", &claude, ago(days(1)));
    w.deliver("new", ago(days(1)));
    let v = w.report(&[]);
    assert_eq!(v["eligible"], 1);
    assert!(v["misses"].as_array().unwrap().is_empty());
    assert!(!v["window_start"].is_null());
}

#[test]
fn a_profile_hooked_but_not_ingested_and_one_ingested_but_not_hooked() {
    let mut w = World::new();
    w.profile(".claude");
    w.install("claude-code", days(10));
    let other = w.profile(".claude-other");
    w.open_window(days(9));
    w.sessions("o", &other, 3, 0);
    let v = w.report(&[]);
    let unmatched = v["unmatched_profiles"].as_array().unwrap();
    assert!(
        unmatched
            .iter()
            .any(|u| u["profile"] == "default" && u["hooked"] == true && u["indexed"] == 0),
        "{unmatched:?}"
    );
    assert!(
        unmatched
            .iter()
            .any(|u| u["profile"] == "other" && u["hooked"] == false && u["indexed"] == 3),
        "{unmatched:?}"
    );
    let (_, text) = w.coverage(&[]);
    assert!(text.contains("default: hooked, no sessions read"), "{text}");
    assert!(text.contains("other: 3 sessions read, no hook"), "{text}");
}

#[test]
fn cursor_is_outside_the_target_with_its_id_match_share() {
    let mut w = World::new();
    w.profile(".claude");
    w.install("claude-code", days(10));
    w.open_window(days(9));
    let dir = w.user.join(".cursor/projects/p");
    for i in 0..50 {
        let id = format!("cursor-{i}");
        if i < 29 {
            w.session(&id, Tool::Cursor, &dir.join(format!("{i}.jsonl")), ago(10));
        }
        w.log("cursor", &id, ago(10), Ran::Delivered, None, "startup");
    }
    let v = w.report(&[]);
    assert_eq!(v["eligible"], 0);
    let outside = &v["outside_target"][0];
    assert_eq!(outside["agent"], "cursor");
    assert_eq!(outside["sessions"], 29);
    assert_eq!(outside["id_match"], 0.58);
    let (_, text) = w.coverage(&[]);
    assert!(
        text.contains("outside the target: cursor 29 (id match 58%)"),
        "{text}"
    );
}

#[test]
fn a_missing_hook_opens_a_gap_and_installing_closes_it_with_the_rate_unchanged() {
    let mut w = World::new();
    let claude = w.profile(".claude");
    w.open_window(days(9));
    w.sessions("s", &claude, 4, 0);
    let before = w.report(&[]);
    assert_eq!(kinds(&before), ["hook-missing"]);
    let gap = &before["open"][0];
    assert_eq!(
        gap["command"],
        serde_json::json!(["hooks", "install", "--agent", "claude-code"])
    );
    assert_eq!(
        gap["sentence"],
        "default profile: no hook, 4 sessions without memory"
    );
    assert_eq!(
        gap["menu"],
        "default profile: sessions start without memory"
    );
    assert_eq!(gap["fix"], "run cyber hooks install --agent claude-code");
    let (status, detail) = w.row_after_ingest();
    assert_eq!(status, "warn");
    assert_eq!(
        detail,
        "coverage: measuring; 1 open: default profile: sessions start without memory; fix: cyber hooks install --agent claude-code"
    );

    w.install("claude-code", 0);
    let after = w.report(&[]);
    assert!(after["open"].as_array().unwrap().is_empty());
    assert_eq!(after["rate"], before["rate"]);
    assert_eq!(after["eligible"], before["eligible"]);
    let (status, detail) = w.row_after_ingest();
    assert_eq!(
        (status.as_str(), detail.as_str()),
        ("ok", "coverage: measuring")
    );
}

#[test]
fn the_row_reads_the_rate_then_one_gap_with_its_command() {
    let mut w = World::new();
    let claude = w.profile(".claude");
    w.install("claude-code", days(10));
    w.open_window(days(9));
    w.sessions("s", &claude, 21, 21);
    let (status, detail) = w.row_after_ingest();
    assert_eq!(
        (status.as_str(), detail.as_str()),
        ("ok", "coverage 100% of 21 sessions")
    );
    let a = w.profile(".claude-a");
    w.sessions("a", &a, 1, 0);
    w.refresh();
    let (status, detail) = w.row();
    assert_eq!(status, "warn");
    assert_eq!(
        detail,
        "coverage 95% of 22 sessions; 1 open: a profile: sessions start without memory; fix: cyber hooks install --agent claude-code"
    );
}

#[test]
fn the_row_names_the_first_of_three_gaps_of_three_agents_and_its_command() {
    let mut w = World::new();
    let claude = w.profile(".claude");
    w.install("claude-code", days(10));
    w.open_window(days(9));
    w.sessions("s", &claude, 21, 21);
    let a = w.profile(".claude-a");
    w.sessions("a", &a, 2, 0);
    w.codex("x", r#""cli""#, ago(30));
    w.codex("y", r#""cli""#, ago(31));
    let dir = w.user.join(".local/share/opencode");
    w.session("oc-x", Tool::OpenCode, &dir.join("x.json"), ago(10));
    w.session("oc-y", Tool::OpenCode, &dir.join("y.json"), ago(9));
    let v = w.report(&[]);
    let rows: Vec<&str> = v["open"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["row"].as_str().unwrap())
        .collect();
    assert_eq!(rows.len(), 3, "{rows:?}");
    assert!(rows[0].starts_with("claude-code:"), "{rows:?}");
    assert!(rows[1].starts_with("codex:"), "{rows:?}");
    assert_eq!(rows[2], "opencode");
    assert!(v["open"][2]["command"].is_null());
    let (status, detail) = w.row_after_ingest();
    assert_eq!(status, "warn");
    assert_eq!(
        detail,
        "coverage 77% of 27 sessions; 3 open: a profile: sessions start without memory and 2 more; fix: cyber hooks install --agent claude-code"
    );
    let (_, text) = w.coverage(&[]);
    assert_eq!(text.matches("\nopen ").count(), 3, "{text}");
    assert!(text.contains("cyber hooks install --agent codex"), "{text}");
    assert!(
        text.contains("install or update the cyber plugin for opencode"),
        "{text}"
    );
}

#[test]
fn with_no_rollup_the_row_is_not_measured_and_a_broken_hook_warns() {
    let w = World::new();
    let claude = w.profile(".claude");
    let (status, detail) = w.row();
    assert_eq!(status, "ok");
    assert_eq!(detail, "coverage: not measured yet (run cyber ingest)");

    w.install("claude-code", days(2));
    w.repoint(&claude.join("settings.json"), &w.user.join("gone/cyber"));
    let (status, detail) = w.row();
    assert_eq!(status, "warn");
    assert!(
        detail.starts_with("coverage: not measured yet; 1 open: default profile: hook points at a missing cyber; fix: cyber hooks install --agent claude-code"),
        "{detail}"
    );
}

#[test]
fn with_no_rollup_the_command_passes_and_names_the_same_gap_as_the_row() {
    let w = World::new();
    let claude = w.profile(".claude");
    w.install("claude-code", days(2));
    w.repoint(&claude.join("settings.json"), &w.user.join("gone/cyber"));
    assert!(!w.home.join("rollup.sqlite").exists());

    let (code, text) = w.coverage_no_ingest(&[], &[]);
    assert_eq!(code, Some(0), "{text}");
    assert!(
        text.starts_with("coverage   not measured yet (run cyber ingest)\n"),
        "{text}"
    );
    assert!(
        text.contains("open       default profile: the hook's cyber is gone    cyber hooks install --agent claude-code\n"),
        "{text}"
    );
    assert!(
        text.contains("row        claude-code default  broken"),
        "{text}"
    );

    let (code, json) = w.coverage_no_ingest(&["--json"], &[]);
    assert_eq!(code, Some(0), "{json}");
    let v: Value = serde_json::from_str(&json).unwrap();
    assert_has_every_key(&v);
    assert!(v["window_start"].is_null() && v["rate"].is_null() && v["p95_start_ms"].is_null());
    assert_eq!(
        (v["eligible"].as_u64(), v["covered"].as_u64()),
        (Some(0), Some(0))
    );
    for list in [
        "by_agent",
        "by_profile",
        "by_repository",
        "outside_target",
        "unmatched_profiles",
        "misses",
        "days",
    ] {
        assert!(v[list].as_array().unwrap().is_empty(), "{list}");
    }
    assert_eq!(kinds(&v), ["hook-missing"]);
    let gap = &v["open"][0];
    assert!(gap["reason"].is_null());
    assert_eq!(gap["profile"], "default");
    assert_eq!(
        gap["command"],
        serde_json::json!(["hooks", "install", "--agent", "claude-code"])
    );
    let row = row_of(&v, "claude-code", Some("default"));
    assert_eq!(row["state"], "broken");
    assert_eq!(row["eligible"], 0);

    let (status, detail) = w.row();
    assert_eq!(status, "warn");
    assert_eq!(
        detail,
        format!(
            "coverage: not measured yet; 1 open: {}; fix: cyber hooks install --agent claude-code",
            gap["menu"].as_str().unwrap()
        )
    );
}

#[test]
fn a_rollup_of_another_format_is_named_as_such_by_the_command_and_the_row() {
    let mut w = World::new();
    let claude = w.profile(".claude");
    w.install("claude-code", days(10));
    w.open_window(days(9));
    w.sessions("s", &claude, 3, 3);
    w.refresh();
    let path = w.home.join("rollup.sqlite");
    let mut bytes = fs::read(&path).unwrap();
    bytes[60..64].copy_from_slice(&1u32.to_be_bytes());
    fs::write(&path, bytes).unwrap();

    let (code, text) = w.coverage_no_ingest(&[], &[]);
    assert_eq!(code, Some(0), "{text}");
    assert!(
        text.starts_with(
            "coverage   not measured yet (the rollup is from another version; run cyber ingest)\n"
        ),
        "{text}"
    );
    let (status, detail) = w.row();
    assert_eq!(status, "ok");
    assert_eq!(
        detail,
        "coverage: not measured yet (the rollup is from another version; run cyber ingest)"
    );
}

#[test]
fn the_row_and_the_command_leave_the_rollup_file_as_it_was() {
    let mut w = World::new();
    let claude = w.profile(".claude");
    w.install("claude-code", days(10));
    w.open_window(days(9));
    w.sessions("s", &claude, 5, 5);
    w.refresh();
    let path = w.home.join("rollup.sqlite");
    let state = || {
        (
            fs::read(&path).unwrap(),
            fs::metadata(&path).unwrap().modified().unwrap(),
        )
    };
    let before = state();
    for _ in 0..2 {
        let (status, detail) = w.row();
        assert_eq!(
            (status.as_str(), detail.as_str()),
            ("ok", "coverage: measuring")
        );
        let (code, text) = w.coverage_no_ingest(&[], &[]);
        assert_eq!(code, Some(0), "{text}");
        assert!(text.starts_with("coverage   100% of 5 sessions"), "{text}");
        assert!(state() == before, "the rollup file changed");
    }
}

#[test]
fn a_hooked_row_no_root_covers_warns_with_no_rollup_too() {
    let w = World::new();
    w.profile(".claude");
    w.install("claude-code", days(2));
    w.config(&format!(
        "transcript_roots = [\"{}\"]",
        w.user.join("elsewhere").display()
    ));
    let (status, detail) = w.row();
    assert_eq!(status, "warn");
    assert!(
        detail.starts_with("coverage: not measured yet; 1 open: "),
        "{detail}"
    );
    assert!(detail.contains("sessions aren't read"), "{detail}");
    assert!(
        detail.contains("to transcript_roots in config.toml"),
        "{detail}"
    );
}

#[test]
fn a_broken_row_and_a_missing_one_the_record_holds_open_gaps_with_no_sessions() {
    let w = World::new();
    let claude = w.profile(".claude");
    w.install("claude-code", days(5));
    w.open_window(days(4));
    w.repoint(&claude.join("settings.json"), &w.user.join("gone/cyber"));
    let v = w.report(&[]);
    assert_eq!(kinds(&v), ["hook-missing"]);
    assert_eq!(
        v["open"][0]["sentence"],
        "default profile: the hook's cyber is gone"
    );
    assert_eq!(
        row_of(&v, "claude-code", Some("default"))["state"],
        "broken"
    );

    fs::remove_file(claude.join("settings.json")).unwrap();
    let v = w.report(&[]);
    assert_eq!(
        row_of(&v, "claude-code", Some("default"))["state"],
        "missing"
    );
    assert_eq!(kinds(&v), ["hook-missing"]);
    assert_eq!(v["open"][0]["sentence"], "default profile: no hook");

    let w = World::new();
    w.profile(".claude");
    w.open_window(days(4));
    assert!(w.report(&[])["open"].as_array().unwrap().is_empty());
}

#[test]
fn misses_before_the_install_open_no_gap_and_two_after_it_do() {
    let mut w = World::new();
    let claude = w.profile(".claude");
    w.open_window(days(8));
    w.install("claude-code", days(5));
    w.claude("b1", &claude, ago(days(6)));
    w.claude("b2", &claude, ago(days(6) + 1));
    let v = w.report(&[]);
    assert_eq!(miss(&v, "b1")["reason"], "no-hook-installed");
    assert!(v["open"].as_array().unwrap().is_empty());
    w.claude("a1", &claude, ago(days(2)));
    w.claude("a2", &claude, ago(days(1)));
    let v = w.report(&[]);
    assert_eq!(miss(&v, "a1")["reason"], "no-hook-run");
    assert_eq!(kinds(&v), ["missed-since-install"]);
    assert_eq!(v["open"][0]["reason"], "no-hook-run");
    assert_eq!(
        v["open"][0]["sentence"],
        "default profile: 4 sessions missed, no hook run"
    );
    w.claude("a3", &claude, ago(3));
    w.deliver("a3", ago(3));
    assert!(w.report(&[])["open"].as_array().unwrap().is_empty());
}

#[test]
fn a_row_recorded_off_shows_hooks_off_and_opens_no_gap() {
    let mut w = World::new();
    let claude = w.profile(".claude");
    w.install("claude-code", days(5));
    w.ok(&["hooks", "uninstall", "--agent", "claude-code"]);
    w.open_window(days(4));
    w.sessions("s", &claude, 3, 0);
    let v = w.report(&[]);
    assert_eq!(row_of(&v, "claude-code", Some("default"))["state"], "off");
    assert_eq!(miss(&v, "s0")["reason"], "hooks-off");
    assert!(v["open"].as_array().unwrap().is_empty());
}

#[test]
fn a_hook_that_never_ran_still_opens_a_window_from_its_on_time() {
    let mut w = World::new();
    let claude = w.profile(".claude");
    w.install("claude-code", days(3));
    w.claude("quiet", &claude, ago(days(1)));
    let v = w.report(&[]);
    assert!(!v["window_start"].is_null());
    assert_eq!(v["eligible"], 1);
    assert_eq!(miss(&v, "quiet")["reason"], "no-hook-run");
}

#[test]
fn sessions_that_keep_missing_open_a_gap_a_run_of_covered_ones_closes() {
    let mut w = World::new();
    let claude = w.profile(".claude");
    w.install("claude-code", days(10));
    w.open_window(days(9));
    for i in 0..10i64 {
        let id = format!("k{i}");
        let ts = ago(days(6) - i * 4);
        w.claude(&id, &claude, ts);
        if i % 2 == 0 {
            w.deliver(&id, ts);
        } else {
            let why = if i % 4 == 1 { Why::Io } else { Why::Timeout };
            w.log("claude-code", &id, ts, Ran::Error, Some(why), "startup");
        }
    }
    let v = w.report(&[]);
    assert_eq!(kinds(&v), ["keep-missing"]);
    assert_eq!(v["open"][0]["reason"], "hook-error");
    for i in 0..8i64 {
        let id = format!("r{i}");
        let ts = ago(days(1) - i);
        w.claude(&id, &claude, ts);
        w.deliver(&id, ts);
    }
    assert!(w.report(&[])["open"].as_array().unwrap().is_empty());
}

#[test]
fn narrowed_installs_keep_each_agents_gap_and_its_no() {
    let mut w = World::new();
    w.profile(".claude");
    w.ok(&["hooks", "uninstall", "--all"]);
    w.ok(&["hooks", "install", "--agent", "claude-code"]);
    w.backdate(days(10));
    let fresh = w.profile(".claude-fresh");
    w.open_window(days(9));
    w.sessions("f", &fresh, 2, 0);
    let v = w.report(&[]);
    assert_eq!(kinds(&v), ["hook-missing"]);
    assert_eq!(
        v["open"][0]["command"],
        serde_json::json!(["hooks", "install", "--agent", "claude-code"])
    );
    w.ok(&["hooks", "uninstall", "--agent", "claude-code"]);
    let v = w.report(&[]);
    assert_eq!(row_of(&v, "claude-code", Some("fresh"))["state"], "off");
    assert!(v["open"].as_array().unwrap().is_empty());
}

#[test]
fn a_profile_folder_named_through_claude_config_dir_joins_its_sessions_with_the_variable_unset() {
    let mut w = World::new();
    let work = w.user.join("work/claude");
    fs::create_dir_all(work.join("projects")).unwrap();
    let work_text = work.display().to_string();
    w.config(&format!("transcript_roots = [\"{work_text}/projects\"]"));
    let out = w.cmd(
        &["hooks", "install", "--all"],
        &[("CLAUDE_CONFIG_DIR", work_text.as_str())],
    );
    assert!(out.status.success(), "{}", said(&out));
    w.backdate(days(10));
    w.open_window(days(9));
    w.sessions("w", &work, 3, 3);
    let v = w.report(&[]);
    assert_eq!(v["eligible"], 3);
    let row = row_of(&v, "claude-code", Some("claude"));
    assert_eq!(row["state"], "installed");
    assert_eq!(row["eligible"], 3);
    assert!(v["open"].as_array().unwrap().is_empty());
    assert_eq!(v["by_profile"][0]["name"], "claude");
}

#[test]
fn opencode_and_dsh_rows_come_from_indexed_sessions_alone() {
    let mut w = World::new();
    w.open_window(days(3));
    let dir = w.user.join(".local/share/opencode");
    w.session("oc-a", Tool::OpenCode, &dir.join("a.json"), ago(10));
    w.session("oc-b", Tool::OpenCode, &dir.join("b.json"), ago(9));
    w.session("dsh-a", Tool::Dsh, &w.user.join(".dsh/a.jsonl"), ago(8));
    let v = w.report(&[]);
    let oc = row_of(&v, "opencode", None);
    assert_eq!(oc["state"], "no-plugin-hook");
    assert!(oc["file"].is_null());
    assert_eq!(miss(&v, "oc-a")["reason"], "plugin-not-updated");
    assert_eq!(row_of(&v, "dsh", None)["state"], "no-plugin-hook");
    assert_eq!(kinds(&v), ["missed-since-install"]);
    let gap = &v["open"][0];
    assert_eq!(gap["row"], "opencode");
    assert!(gap["command"].is_null());
    assert_eq!(
        gap["fix"],
        "install or update the cyber plugin for opencode, or update cyber if the plugin is current"
    );
    assert_eq!(
        gap["sentence"],
        "opencode: 2 sessions missed, the plugin doesn't call cyber"
    );
    let (_, text) = w.coverage(&[]);
    assert!(
        text.contains("the plugin doesn't call cyber    install or update the cyber plugin"),
        "{text}"
    );
}

#[test]
fn an_opencode_row_with_start_lines_is_plugin_and_two_misses_open_a_gap() {
    let mut w = World::new();
    w.open_window(days(3));
    let dir = w.user.join(".local/share/opencode");
    w.session("ok", Tool::OpenCode, &dir.join("ok.json"), ago(20));
    w.log("opencode", "ok", ago(20), Ran::Delivered, None, "startup");
    w.session("x", Tool::OpenCode, &dir.join("x.json"), ago(10));
    w.session("y", Tool::OpenCode, &dir.join("y.json"), ago(9));
    let v = w.report(&[]);
    assert_eq!(row_of(&v, "opencode", None)["state"], "plugin");
    assert_eq!(kinds(&v), ["missed-since-install"]);
    assert!(row_of(&v, "opencode", None)["on_at"].is_null());
}

#[test]
fn an_opencode_row_recorded_off_shows_hooks_off_and_opens_no_gap() {
    let mut w = World::new();
    w.ok(&["hooks", "uninstall", "--agent", "opencode"]);
    w.open_window(days(3));
    let dir = w.user.join(".local/share/opencode");
    w.session("x", Tool::OpenCode, &dir.join("x.json"), ago(10));
    w.session("y", Tool::OpenCode, &dir.join("y.json"), ago(9));
    let v = w.report(&[]);
    assert_eq!(row_of(&v, "opencode", None)["state"], "off");
    assert_eq!(miss(&v, "x")["reason"], "hooks-off");
    assert!(v["open"].as_array().unwrap().is_empty());
}

#[test]
fn excluded_sessions_are_neither_eligible_nor_misses_and_open_no_gap() {
    let mut w = World::new();
    let claude = w.profile(".claude");
    w.install("claude-code", days(10));
    w.open_window(days(9));
    for i in 0..3 {
        let id = format!("x{i}");
        let ts = ago(days(1) + i);
        w.claude(&id, &claude, ts);
        w.log(
            "claude-code",
            &id,
            ts,
            Ran::Skipped,
            Some(Why::Excluded),
            "startup",
        );
    }
    let v = w.report(&[]);
    assert_eq!(v["eligible"], 0);
    assert!(v["misses"].as_array().unwrap().is_empty());
    assert!(v["open"].as_array().unwrap().is_empty());
}

#[test]
fn the_other_reasons_come_from_their_lines() {
    let mut w = World::new();
    let claude = w.profile(".claude");
    w.install("claude-code", days(10));
    w.open_window(days(9));
    let t = ago(days(2));
    for id in ["no-config", "elsewhere", "claimed", "engine-old"] {
        w.claude(id, &claude, t);
    }
    w.log(
        "claude-code",
        "no-config",
        t,
        Ran::Skipped,
        Some(Why::NoConfig),
        "startup",
    );
    w.log(
        "claude-code",
        "elsewhere",
        t,
        Ran::Skipped,
        Some(Why::HookedElsewhere),
        "startup",
    );
    w.log(
        "claude-code",
        "claimed",
        t,
        Ran::Skipped,
        Some(Why::Claimed),
        "startup",
    );
    w.log(
        "claude-code",
        "engine-old",
        t,
        Ran::EngineTooOld,
        None,
        "startup",
    );
    let v = w.report(&[]);
    assert_eq!(miss(&v, "no-config")["reason"], "not-configured");
    assert_eq!(miss(&v, "elsewhere")["reason"], "no-hook-run");
    assert_eq!(miss(&v, "claimed")["reason"], "claimed-not-delivered");
    assert_eq!(miss(&v, "engine-old")["reason"], "engine-too-old");
    assert!(v["open"]
        .as_array()
        .unwrap()
        .iter()
        .all(|g| g["command"].is_null() || g["command"][1] == "install"));
}

#[test]
fn an_excluded_profile_and_a_not_a_profile_folder_open_no_gap() {
    let mut w = World::new();
    let claude = w.profile(".claude");
    let kept_out = w.profile(".claude-private");
    w.install("claude-code", days(10));
    w.open_window(days(9));
    fs::create_dir_all(w.user.join(".claude-backup")).unwrap();
    w.config(&format!("exclude_roots = [\"{}\"]", kept_out.display()));
    w.sessions("s", &claude, 2, 2);
    w.sessions("p", &kept_out, 2, 0);
    let v = w.report(&[]);
    assert_eq!(
        row_of(&v, "claude-code", Some("private"))["state"],
        "excluded"
    );
    assert!(v["open"].as_array().unwrap().is_empty());
    assert!(v["rows"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["profile"] != "backup" || r["state"] == "not-a-profile"));
}

#[test]
fn json_holds_every_key_and_the_text_rows_come_in_the_designs_order() {
    let mut w = World::new();
    let claude = w.profile(".claude");
    w.install("claude-code", days(10));
    w.open_window(days(9));
    w.sessions("s", &claude, 5, 4);
    let client = w.profile(".claude-client");
    w.sessions("c", &client, 2, 0);
    w.session(
        "cursor-a",
        Tool::Cursor,
        &w.user.join(".cursor/projects/p/a.jsonl"),
        ago(10),
    );
    w.log(
        "cursor",
        "cursor-a",
        ago(10),
        Ran::Delivered,
        None,
        "startup",
    );
    w.codex("exec", r#""exec""#, ago(20));
    w.session(
        "oc",
        Tool::OpenCode,
        &w.user.join(".local/share/opencode/a.json"),
        ago(8),
    );
    let v = w.report(&[]);
    assert_has_every_key(&v);
    for (key, keys) in [
        ("by_agent", &["name", "eligible", "covered", "rate"][..]),
        (
            "by_profile",
            &["name", "dir", "eligible", "covered", "rate"][..],
        ),
        (
            "rows",
            &[
                "agent",
                "profile",
                "dir",
                "file",
                "state",
                "notes",
                "on_at",
                "eligible",
                "covered",
                "last_covered",
            ][..],
        ),
        (
            "open",
            &[
                "agent", "profile", "dir", "row", "kind", "reason", "sentence", "menu", "fix",
                "command",
            ][..],
        ),
        (
            "misses",
            &[
                "session", "agent", "profile", "dir", "client", "folder", "started", "reason",
                "why", "source",
            ][..],
        ),
        ("days", &["date", "eligible", "covered"][..]),
        ("outside_target", &["agent", "sessions", "id_match"][..]),
        (
            "by_repository",
            &["name", "key", "eligible", "covered", "rate"][..],
        ),
        ("unmatched_profiles", &["profile", "hooked", "indexed"][..]),
    ] {
        let first = &v[key][0];
        for k in keys {
            assert!(first.get(*k).is_some(), "no {k} in {key}: {first}");
        }
    }
    for k in ["eligible", "covered", "rate"] {
        assert!(v["automated"].get(k).is_some(), "no {k} in automated");
    }
    assert_eq!(
        row_of(&v, "claude-code", Some("default"))["notes"],
        serde_json::json!([])
    );
    assert!(row_of(&v, "opencode", None)["notes"].is_null());
    assert_eq!(v["p95_start_ms"], 38);

    let (code, text) = w.coverage(&[]);
    assert_eq!(code, Some(0), "{text}");
    let labels: Vec<&str> = text
        .lines()
        .map(|l| l.split_whitespace().next().unwrap())
        .collect();
    let order = [
        "coverage",
        "open",
        "agent",
        "profile",
        "repository",
        "automated",
        "unmatched",
        "row",
        "missed",
        "p95",
    ];
    let mut last = 0;
    for label in labels {
        let at = order
            .iter()
            .position(|o| *o == label)
            .unwrap_or_else(|| panic!("unexpected line label {label} in\n{text}"));
        assert!(at >= last, "{label} is out of order in\n{text}");
        last = at;
    }
    assert!(text.contains("client profile: no hook, 2 sessions without memory    cyber hooks install --agent claude-code"), "{text}");
    assert!(text.contains("p95        38 ms per start"), "{text}");
    assert!(text.contains("claude-code default"), "{text}");
}

#[test]
fn days_runs_one_to_ninety_one_and_json_and_days_need_coverage() {
    let w = World::new();
    w.open_window(days(2));
    for good in ["1", "14", "91"] {
        let v = w.report(&["--days", good]);
        assert_eq!(v["window_days"], good.parse::<i64>().unwrap());
    }
    for bad in ["0", "92", "-1", "x"] {
        let out = w.cmd(&["doctor", "--coverage", "--days", bad], &[]);
        assert_eq!(out.status.code(), Some(2), "--days {bad}: {}", said(&out));
    }
    for args in [["doctor", "--json"], ["doctor", "--days"]] {
        let mut args = args.to_vec();
        if args[1] == "--days" {
            args.push("3");
        }
        let out = w.cmd(&args, &[]);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {}", said(&out));
    }
    let (_, text) = w.coverage(&[]);
    assert!(!text.contains("check | status | detail"), "{text}");
}

fn zone_that_changed_three_days_ago() -> String {
    let day = |t: OffsetDateTime| {
        let n = i64::from(t.ordinal());
        if time::util::is_leap_year(t.year()) && n > 59 {
            n - 1
        } else {
            n
        }
    };
    let end = day(OffsetDateTime::now_utc() - Duration::days(3));
    let start = (end + 150 - 1) % 365 + 1;
    format!("AAA0BBB-1,J{start}/0,J{end}/0")
}

#[test]
fn a_sessions_day_is_its_local_date_on_both_sides_of_a_daylight_saving_change() {
    let mut w = World::new();
    let claude = w.profile(".claude");
    w.open_window(days(10));
    let change = OffsetDateTime::now_utc() - Duration::days(3);
    let at = |d: OffsetDateTime| d.replace_time(time::macros::time!(23:30));
    let before = at(change - Duration::days(2));
    let after = at(change + Duration::days(2));
    w.claude("before", &claude, before);
    w.claude("after", &claude, after);
    let tz = zone_that_changed_three_days_ago();
    let v = w.report_with(&["--days", "14"], &[("TZ", tz.as_str())]);
    let count = |date: time::Date| {
        v["days"]
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["date"] == date.to_string())
            .map(|d| d["eligible"].as_u64().unwrap())
    };
    assert_eq!(
        count(before.date() + Duration::days(1)),
        Some(1),
        "{}",
        v["days"]
    );
    assert_eq!(count(before.date()), Some(0), "{}", v["days"]);
    assert_eq!(count(after.date()), Some(1), "{}", v["days"]);
}

#[test]
fn the_text_form_shows_local_times_under_another_time_zone() {
    let mut w = World::new();
    let claude = w.profile(".claude");
    w.install("claude-code", days(10));
    w.open_window(days(9));
    let late =
        (OffsetDateTime::now_utc() - Duration::days(2)).replace_time(time::macros::time!(20:30));
    let early =
        (OffsetDateTime::now_utc() - Duration::days(3)).replace_time(time::macros::time!(21:15));
    w.claude("late", &claude, late);
    w.claude("early", &claude, early);
    w.deliver("early", early);
    let shown = |t: OffsetDateTime| {
        let format = time::macros::format_description!(
            "[day padding:none] [month repr:short] [hour]:[minute]"
        );
        (t + Duration::hours(5)).format(&format).unwrap()
    };
    let (code, text) = w.coverage_with(&[], &[("TZ", "Etc/GMT-5")]);
    assert_eq!(code, Some(0), "{text}");
    let missed = text.lines().find(|l| l.starts_with("missed")).unwrap();
    assert!(
        missed.contains(&format!("{}  claude-code default", shown(late))),
        "{text}"
    );
    let row = text.lines().find(|l| l.starts_with("row")).unwrap();
    assert!(
        row.ends_with(&format!(
            "1 of 2, last {}",
            shown(early + Duration::minutes(1))
        )),
        "{text}"
    );
    let v = w.report_with(&[], &[("TZ", "Etc/GMT-5")]);
    assert!(v["misses"][0]["started"].as_str().unwrap().ends_with('Z'));
}

#[test]
fn coverage_conflicts_with_the_model_check() {
    let w = World::new();
    let out = w.cmd(&["doctor", "--coverage", "--model"], &[]);
    assert_eq!(out.status.code(), Some(2), "{}", said(&out));
    assert!(said(&out).contains("cannot be used with"), "{}", said(&out));
}

#[test]
fn profiles_with_only_the_rules_only_hook_are_named_while_chips_are_on() {
    let w = World::new();
    let rules = w.profile(".claude-rules");
    w.profile(".claude-full");
    w.install("claude-code", 24);
    let settings = rules.join("settings.json");
    fs::write(&settings, "{}").unwrap();
    cyber_core::hooks::install_file(&settings, cyber_core::hooks::Agent::ClaudeCodeUser, CYBER)
        .unwrap();

    let json = |w: &World| -> Value {
        serde_json::from_str(&w.ok(&["doctor", "--coverage", "--json"])).unwrap()
    };
    assert!(json(&w).get("chips_ask_only").is_none());
    assert!(!w.ok(&["doctor", "--coverage"]).contains("chips"));

    fs::create_dir_all(w.home.join("chips")).unwrap();
    assert_eq!(json(&w)["chips_ask_only"], serde_json::json!(["rules"]));
    let text = w.ok(&["doctor", "--coverage"]);
    assert!(
        text.lines()
            .any(|l| l.trim_end() == "chips      by asking only: rules"),
        "{text}"
    );
}

fn loadout_line(w: &World, id: &str, at: OffsetDateTime, loadout: Option<&str>) {
    let mut run = HookRun::new(at, "claude-code", id, Event::Start);
    run.outcome = Ran::Delivered;
    run.source = Some("startup".to_owned());
    if let Some(name) = loadout {
        run.loadout = Some(name.to_owned());
        run.loadout_hash = Some("a".repeat(64));
        run.loadout_via = Some(hook_log::LoggedLoadoutVia::Profile);
    }
    hook_log::append(&w.home, &run, true);
}

#[test]
fn sessions_started_without_a_loadout_are_counted_where_a_default_applies() {
    let mut w = World::new();
    let claude = w.profile(".claude");
    w.install("claude-code", days(10));
    w.open_window(days(9));
    for i in 0..4 {
        let id = format!("s{i}");
        let ts = ago(days(1) + i);
        w.claude(&id, &claude, ts);
        loadout_line(&w, &id, ts + Duration::minutes(1), (i < 3).then_some("web"));
    }
    let v = w.report(&[]);
    assert!(v.get("without_loadout").is_none(), "{v}");
    assert!(!w
        .ok(&["doctor", "--coverage"])
        .contains("without a loadout"));

    w.config("loadout_defaults = [\"profile:default=web\"]");
    let v = w.report(&[]);
    assert_eq!(
        v["without_loadout"],
        serde_json::json!({"sessions": 4, "without": 1})
    );
    let text = w.ok(&["doctor", "--coverage"]);
    assert!(
        text.lines().any(|l| l.trim_end()
            == "loadouts   started without a loadout: 1 of 4 sessions in a folder or profile with a default"),
        "{text}"
    );

    w.config("loadout_defaults = [\"profile:other=web\"]");
    let v = w.report(&[]);
    assert_eq!(
        v["without_loadout"],
        serde_json::json!({"sessions": 0, "without": 0})
    );
}
