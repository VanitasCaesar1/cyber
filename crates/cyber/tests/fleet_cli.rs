use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use cyber_core::fleet::apply::{apply, read_copy, CopySource};
use cyber_core::fleet::marks::{self, Answer, Mark, Marks};
use cyber_core::fleet::records::Envelope;
use cyber_core::guard;
use cyber_core::org::common::{Time, Ulid};
use serde_json::{json, Value};
use time::OffsetDateTime;

struct Setup {
    _dir: tempfile::TempDir,
    base: PathBuf,
}

impl Setup {
    fn new() -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let base = fs::canonicalize(dir.path()).unwrap();
        let ws = base.join("ws");
        fs::create_dir_all(ws.join("notes")).unwrap();
        fs::write(ws.join("notes/START HERE.md"), "# Start here\n").unwrap();
        fs::create_dir_all(base.join("home")).unwrap();
        let s = Setup { _dir: dir, base };
        let ws = ws.display().to_string();
        let out = s.run(
            &[
                "init",
                "--workspace",
                &ws,
                "--notes-dir",
                "notes",
                "--entry-note",
                "notes/START HERE.md",
            ],
            &[],
        );
        assert!(out.status.success(), "{}", text(&out.stderr));
        s
    }

    fn cyber_home(&self) -> PathBuf {
        self.base.join("cyber")
    }

    fn run(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_cyber"));
        for (marker, _) in cyber_core::accept::AGENT_MARKERS {
            cmd.env_remove(marker);
        }
        cmd.args(args)
            .current_dir(self.base.join("ws"))
            .env("HOME", self.base.join("home"))
            .env("CYBER_HOME", self.cyber_home())
            .env("CODEX_HOME", self.base.join("codex"))
            .env("XDG_CONFIG_HOME", self.base.join("xdg/config"))
            .env("XDG_DATA_HOME", self.base.join("xdg/data"))
            .env("PATH", "/usr/bin:/bin")
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("RUST_LOG")
            .envs(env.iter().copied())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        cmd.output().unwrap()
    }

    fn ok(&self, args: &[&str]) -> Output {
        let out = self.run(args, &[]);
        assert!(out.status.success(), "{args:?}: {}", text(&out.stderr));
        out
    }

    fn add_rule(&self, reason: &str) -> String {
        let spec = json!({
            "command": ["git"],
            "args": "push.*--force",
            "action": "block",
            "reason": reason,
        });
        let table: toml::Table = toml::from_str(&toml::to_string(&spec).unwrap()).unwrap();
        guard::append_machine_rule(&self.cyber_home(), &table).unwrap();
        let rule = marks::machine_rules(&self.cyber_home())
            .into_iter()
            .find(|r| r.reason.as_deref() == Some(reason))
            .unwrap();
        marks::rule_key(&rule)
    }

    fn mark_as(&self, key: &str, answer: Answer) {
        let home = self.cyber_home();
        let mut held = Marks::load(&home).unwrap().unwrap_or_else(Marks::minted);
        held.marks.insert(
            key.to_owned(),
            Mark {
                rule_id: Ulid::try_from("01J00000000000000000000R01".to_owned()).unwrap(),
                answer,
                kept_at: Time::try_from(OffsetDateTime::now_utc() - time::Duration::days(2))
                    .unwrap(),
                version: 1,
                bundled: None,
            },
        );
        held.save(&home).unwrap();
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

fn json_of(out: &Output) -> Value {
    serde_json::from_str(text(&out.stdout).trim()).unwrap()
}

fn lines(path: &Path) -> Vec<Value> {
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

#[test]
fn plain_fleet_json_keeps_its_shape_beside_the_subcommands() {
    let s = Setup::new();
    let v = json_of(&s.ok(&["fleet", "--json"]));
    for key in ["headroom", "sessions", "recent", "use_next", "usage_cached"] {
        assert!(v.get(key).is_some(), "{key} is missing: {v}");
    }
    let plain = text(&s.ok(&["fleet"]).stdout);
    assert!(plain.contains("headroom"), "{plain}");
}

#[test]
fn bundle_writes_the_marked_rule_on_a_primary_and_refuses_elsewhere() {
    let s = Setup::new();
    let out = s.base.join("fleet.jsonl");
    let refused = s.run(
        &["fleet", "bundle", "--out", &out.display().to_string()],
        &[],
    );
    assert!(!refused.status.success());
    let why = text(&refused.stderr);
    assert!(
        why.contains("not a primary") && why.contains("cyber fleet mark"),
        "{why}"
    );
    assert!(!out.exists());

    let key = s.add_rule("No force pushes.");
    s.mark_as(&key, Answer::Fleet);
    let done = s.ok(&["fleet", "bundle", "--out", &out.display().to_string()]);
    let said = text(&done.stdout);
    assert!(said.contains("Wrote 1 rule and 0 lessons"), "{said}");
    assert!(said.contains("fewer than 200 calls measured"), "{said}");
    let written = lines(&out);
    assert_eq!(written.len(), 1);
    assert_eq!(written[0]["seq"], 1);
    assert_eq!(written[0]["body"]["reason"], "No force pushes.");
}

#[test]
fn mark_needs_a_terminal_and_refuses_under_an_agent_marker() {
    let s = Setup::new();
    let key = s.add_rule("No force pushes.");
    let id = marks::short_id(&key);
    let out = s.run(&["fleet", "mark", &id, "--fleet"], &[]);
    assert!(!out.status.success());
    let why = text(&out.stderr);
    assert!(why.contains("needs a terminal"), "{why}");
    let out = s.run(
        &["fleet", "mark", &id, "--this-machine"],
        &[("CLAUDECODE", "1")],
    );
    assert!(!out.status.success());
    let why = text(&out.stderr);
    assert!(
        why.contains("CLAUDECODE") && why.contains("is for the person"),
        "{why}"
    );
    assert!(!s.cyber_home().join("fleet/marks.json").exists());

    let both = s.run(&["fleet", "mark", &id, "--fleet", "--this-machine"], &[]);
    assert_eq!(both.status.code(), Some(2));
    let neither = s.run(&["fleet", "mark", &id], &[]);
    assert_eq!(neither.status.code(), Some(2));
}

#[test]
fn rules_pending_lists_an_undecided_rule_and_says_plainly_when_none_wait() {
    let s = Setup::new();
    let none = s.ok(&["fleet", "rules", "pending"]);
    assert_eq!(
        text(&none.stdout),
        "Nothing is waiting for a fleet decision.\n"
    );
    assert_eq!(
        json_of(&s.ok(&["fleet", "rules", "pending", "--json"]))["pending"],
        json!([])
    );

    s.ok(&["ingest"]);
    let key = s.add_rule("No force pushes.");
    s.mark_as(&key, Answer::Undecided);
    let id = marks::short_id(&key);
    let v = json_of(&s.ok(&["fleet", "rules", "pending", "--json"]));
    let rows = v["pending"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{v}");
    assert_eq!(rows[0]["id"], id.as_str());
    assert_eq!(rows[0]["key"], key.as_str());
    assert_eq!(rows[0]["days_waited"], 2);
    assert_eq!(rows[0]["automated_or_subagent_matches"], 0);
    assert_eq!(
        rows[0]["mark_fleet"],
        format!("cyber fleet mark {id} --fleet")
    );
    let plain = text(&s.ok(&["fleet", "rules", "pending"]).stdout);
    assert!(
        plain.contains(&format!("cyber fleet mark {id} --this-machine")),
        "{plain}"
    );
    assert!(plain.contains("waiting 2 days"), "{plain}");
}

fn claude_bash_call(s: &Setup) {
    let at = OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    let dir = s.base.join("home/.claude/projects/p");
    fs::create_dir_all(&dir).unwrap();
    let rows = [
        json!({"type": "user", "sessionId": "s1", "timestamp": at,
               "message": {"role": "user", "content": "go"}}),
        json!({"type": "assistant", "sessionId": "s1", "timestamp": at,
               "message": {"role": "assistant", "content": [
                   {"type": "tool_use", "id": "t", "name": "Bash", "input": {"command": "ls"}}]}}),
    ];
    let body: String = rows.iter().map(|r| format!("{r}\n")).collect();
    fs::write(dir.join("s1.jsonl"), body).unwrap();
}

#[test]
fn flush_writes_only_unguarded_count_rows_to_a_file_or_to_stdout() {
    let s = Setup::new();
    claude_bash_call(&s);
    let file = s.base.join("report.jsonl");
    let out = s.ok(&["fleet", "flush", "--out", &file.display().to_string()]);
    assert!(text(&out.stdout).is_empty());
    assert!(
        text(&out.stderr).contains("report.jsonl"),
        "{}",
        text(&out.stderr)
    );
    let rows = lines(&file);
    assert!(!rows.is_empty());
    for row in &rows {
        assert_eq!(row["kind"], "unguarded_count", "{row}");
    }
    let claude = rows.iter().find(|r| r["agent"] == "claude-code").unwrap();
    assert_eq!(
        claude["unguarded"]["unknown"].as_u64().unwrap_or(0)
            + claude["unguarded"]["no_hook"].as_u64().unwrap_or(0)
            + claude["unguarded"]["policy"].as_u64().unwrap_or(0)
            + claude["unguarded"]["failed_ran"].as_u64().unwrap_or(0),
        1
    );

    let piped = s.ok(&["fleet", "flush"]);
    let printed: Vec<Value> = text(&piped.stdout)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(printed, rows);
}

#[test]
fn status_says_not_a_node_and_then_shows_the_applied_local_copy() {
    let s = Setup::new();
    let v = json_of(&s.ok(&["fleet", "status", "--json"]));
    assert!(v["node"].is_null(), "{v}");
    assert!(v["primary"].is_null(), "{v}");
    assert_eq!(v["local"]["present"], false);
    assert_eq!(v["hub"]["present"], false);
    assert_eq!(v["pending_marks"], 0);
    let plain = text(&s.ok(&["fleet", "status"]).stdout);
    assert!(plain.contains("not a node"), "{plain}");
    assert!(plain.contains("Local copy: none"), "{plain}");

    let key = s.add_rule("No force pushes.");
    s.mark_as(&key, Answer::Fleet);
    let bundle = s.base.join("fleet.jsonl");
    s.ok(&["fleet", "bundle", "--out", &bundle.display().to_string()]);
    let envelopes: Vec<Envelope> = fs::read_to_string(&bundle)
        .unwrap()
        .lines()
        .map(|l| Envelope::parse(l).unwrap())
        .collect();
    let applied = apply(&s.cyber_home(), CopySource::Local, envelopes).unwrap();
    assert!(applied.rejected.is_empty());
    assert!(read_copy(&s.cyber_home(), CopySource::Local)
        .unwrap()
        .is_some());

    let v = json_of(&s.ok(&["fleet", "status", "--json"]));
    assert_eq!(v["local"]["present"], true);
    assert_eq!(v["local"]["copy_seq"], applied.copy_seq.get());
    assert_eq!(v["local"]["copy_hash"], applied.copy_hash.as_str());
    assert_eq!(v["local"]["records"], 1);
    assert_eq!(v["primary"]["fleet_id"].as_str().map(str::len), Some(26));
    assert_eq!(v["hub"]["present"], false);
    let plain = text(&s.ok(&["fleet", "status"]).stdout);
    assert!(plain.contains("Local copy: seq 1, hash "), "{plain}");
}

#[test]
fn status_counts_undecided_marks_and_todays_unguarded_calls() {
    let s = Setup::new();
    claude_bash_call(&s);
    s.ok(&["ingest"]);
    let key = s.add_rule("No force pushes.");
    s.mark_as(&key, Answer::Undecided);
    let v = json_of(&s.ok(&["fleet", "status", "--json"]));
    assert_eq!(v["pending_marks"], 1);
    let today = &v["unguarded"];
    assert!(today["rows"].is_array(), "{v}");
    assert!(today["does_not_add_up"].is_array(), "{v}");
    assert!(today["unread"].is_array(), "{v}");
}
