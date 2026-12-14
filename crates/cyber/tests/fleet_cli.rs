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
        self.add_rule_for("git", "push.*--force", reason)
    }

    fn add_rule_for(&self, command: &str, args: &str, reason: &str) -> String {
        let spec = json!({
            "command": [command],
            "args": args,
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
        let bundled = held.marks.get(key).and_then(|m| m.bundled.clone());
        let rule_id = held
            .marks
            .get(key)
            .map(|m| m.rule_id.clone())
            .unwrap_or_else(|| {
                Ulid::try_from(format!(
                    "01J00000000000000000000R{:02}",
                    held.marks.len() + 1
                ))
                .unwrap()
            });
        held.marks.insert(
            key.to_owned(),
            Mark {
                rule_id,
                answer,
                kept_at: Time::try_from(OffsetDateTime::now_utc() - time::Duration::days(2))
                    .unwrap(),
                version: 1,
                bundled,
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

fn claude_profile(s: &Setup) -> PathBuf {
    let dir = s.base.join("home/.claude");
    fs::create_dir_all(dir.join("projects")).unwrap();
    dir
}

fn primary_bundle(p: &Setup, name: &str) -> PathBuf {
    let out = p.base.join(name);
    p.ok(&["fleet", "bundle", "--out", &out.display().to_string()]);
    out
}

fn path_arg(path: &Path) -> String {
    path.display().to_string()
}

fn node_toml(n: &Setup) -> toml::Table {
    toml::from_str(&fs::read_to_string(n.cyber_home().join("fleet/node.toml")).unwrap()).unwrap()
}

fn first_bundle() -> (Setup, PathBuf, String) {
    let p = Setup::new();
    let key = p.add_rule("No force pushes.");
    p.mark_as(&key, Answer::Fleet);
    let bundle = primary_bundle(&p, "one.jsonl");
    (p, bundle, key)
}

fn applied_node() -> (Setup, Setup, String) {
    let (p, bundle, key) = first_bundle();
    let n = Setup::new();
    claude_profile(&n);
    let out = n.run(&["fleet", "apply", &path_arg(&bundle), "--unattended"], &[]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    (p, n, key)
}

#[test]
fn first_apply_pins_the_node_writes_the_copy_and_installs_the_guard_failing_closed() {
    let (p, bundle, _) = first_bundle();
    let fleet_id = lines(&bundle)[0]["org_id"].as_str().unwrap().to_owned();
    let n = Setup::new();
    let profile = claude_profile(&n);
    let out = n.run(&["fleet", "apply", &path_arg(&bundle), "--unattended"], &[]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let said = text(&out.stdout);
    assert!(
        said.contains("Applied 1 record as the local copy: seq 1, hash "),
        "{said}"
    );
    assert!(said.contains("This node is unattended (node "), "{said}");
    assert!(said.contains("failing closed"), "{said}");

    let pins = node_toml(&n);
    assert_eq!(pins["attended"].as_bool(), Some(false));
    assert_eq!(pins["org_id"].as_str(), Some(fleet_id.as_str()));
    assert_eq!(pins["node_id"].as_str().map(str::len), Some(26));
    assert!(read_copy(&n.cyber_home(), CopySource::Local)
        .unwrap()
        .is_some());
    let rejected = fs::read_to_string(n.cyber_home().join("fleet/local/rejected.json")).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&rejected).unwrap(), json!([]));

    let settings: Value =
        serde_json::from_str(&fs::read_to_string(profile.join("settings.json")).unwrap()).unwrap();
    let guard = &settings["hooks"]["PreToolUse"][0]["hooks"][0];
    assert!(
        guard["command"]
            .as_str()
            .unwrap()
            .contains("guard check --agent claude-code"),
        "{settings}"
    );
    assert_eq!(guard["onFailure"], "block", "{settings}");
    assert!(settings["hooks"]["SessionStart"].is_array(), "{settings}");

    let v = json_of(&n.ok(&["fleet", "status", "--json"]));
    assert_eq!(v["rejected"], json!([]));
    drop(p);
}

#[test]
fn first_apply_says_what_the_node_is_and_refuses_under_an_agent() {
    let (_p, bundle, _) = first_bundle();
    let n = Setup::new();
    claude_profile(&n);
    let neither = n.run(&["fleet", "apply", &path_arg(&bundle)], &[]);
    assert!(!neither.status.success());
    let why = text(&neither.stderr);
    assert!(
        why.contains("--unattended") && why.contains("--attended"),
        "{why}"
    );

    let both = n.run(
        &[
            "fleet",
            "apply",
            &path_arg(&bundle),
            "--unattended",
            "--attended",
        ],
        &[],
    );
    assert_eq!(both.status.code(), Some(2));

    let agent = n.run(
        &["fleet", "apply", &path_arg(&bundle), "--unattended"],
        &[("CLAUDECODE", "1")],
    );
    assert!(!agent.status.success());
    let why = text(&agent.stderr);
    assert!(
        why.contains("CLAUDECODE") && why.contains("not for an agent"),
        "{why}"
    );
    assert!(!n.cyber_home().join("fleet/node.toml").exists());
    assert!(!n.cyber_home().join("fleet/local").exists());
}

#[test]
fn first_apply_on_a_machine_with_interactive_sessions_needs_a_terminal() {
    let (_p, bundle, _) = first_bundle();
    let n = Setup::new();
    claude_bash_call(&n);
    n.ok(&["ingest"]);
    let out = n.run(&["fleet", "apply", &path_arg(&bundle), "--unattended"], &[]);
    assert!(!out.status.success());
    let why = text(&out.stderr);
    assert!(
        why.contains("interactive sessions") && why.contains("terminal"),
        "{why}"
    );
    assert!(!n.cyber_home().join("fleet/node.toml").exists());
}

#[test]
fn a_bad_or_empty_bundle_is_refused_naming_the_line() {
    let n = Setup::new();
    let bad = n.base.join("bad.jsonl");
    fs::write(&bad, "\nnot json\n").unwrap();
    let out = n.run(&["fleet", "apply", &path_arg(&bad), "--unattended"], &[]);
    assert!(!out.status.success());
    assert!(
        text(&out.stderr).contains("line 2"),
        "{}",
        text(&out.stderr)
    );
    let empty = n.base.join("empty.jsonl");
    fs::write(&empty, "\n").unwrap();
    let out = n.run(&["fleet", "apply", &path_arg(&empty), "--unattended"], &[]);
    assert!(!out.status.success());
    assert!(
        text(&out.stderr).contains("no records"),
        "{}",
        text(&out.stderr)
    );
    assert!(!n.cyber_home().join("fleet/node.toml").exists());
}

#[test]
fn a_later_apply_that_only_adds_works_from_a_script_and_one_that_drops_is_kept_out() {
    let (p, n, key) = applied_node();
    let before = node_toml(&n);
    let key2 = p.add_rule_for("curl", "bash", "No curl to bash.");
    p.mark_as(&key2, Answer::Fleet);
    let two = primary_bundle(&p, "two.jsonl");
    let out = n.run(&["fleet", "apply", &path_arg(&two)], &[("CLAUDECODE", "1")]);
    assert!(
        out.status.success(),
        "{}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    assert!(
        text(&out.stdout).contains("Applied 2 records"),
        "{}",
        text(&out.stdout)
    );
    assert_eq!(node_toml(&n), before);
    assert_eq!(
        json_of(&n.ok(&["fleet", "status", "--json"]))["local"]["records"],
        2
    );

    p.mark_as(&key, Answer::ThisMachine);
    let three = primary_bundle(&p, "three.jsonl");
    let out = n.run(&["fleet", "apply", &path_arg(&three)], &[]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "{}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    let said = text(&out.stdout);
    assert!(said.contains("unsigned_loosening"), "{said}");
    assert!(
        said.contains("cyber fleet apply") && said.contains("--replace"),
        "{said}"
    );
    let v = json_of(&n.ok(&["fleet", "status", "--json"]));
    assert_eq!(v["rejected"].as_array().unwrap().len(), 1, "{v}");
    assert_eq!(v["rejected"][0]["reason"], "unsigned_loosening");
    assert!(v["rejected"][0]["seq"].as_u64().unwrap() >= 1);
    assert_eq!(v["local"]["records"], 2);
    let plain = text(&n.ok(&["fleet", "status"]).stdout);
    assert!(plain.contains("Kept out of the last apply:"), "{plain}");
    assert!(plain.contains("unsigned_loosening"), "{plain}");
}

#[test]
fn attended_on_an_unattended_node_and_another_fleet_need_replace() {
    let (p, n, _) = applied_node();
    let before = node_toml(&n);
    let (_other_primary, other, _) = first_bundle();

    let out = n.run(&["fleet", "apply", &path_arg(&other)], &[]);
    assert!(!out.status.success());
    let why = text(&out.stderr);
    assert!(
        why.contains("belongs to fleet") && why.contains("bundle is for fleet"),
        "{why}"
    );
    assert!(why.contains("--replace"), "{why}");

    let same = primary_bundle(&p, "same.jsonl");
    let out = n.run(&["fleet", "apply", &path_arg(&same), "--attended"], &[]);
    assert!(!out.status.success());
    let why = text(&out.stderr);
    assert!(
        why.contains("loosens") && why.contains("--replace"),
        "{why}"
    );
    assert_eq!(node_toml(&n), before);

    let out = n.run(
        &[
            "fleet",
            "apply",
            &path_arg(&same),
            "--attended",
            "--replace",
        ],
        &[],
    );
    assert!(!out.status.success());
    assert!(
        text(&out.stderr).contains("needs a terminal"),
        "{}",
        text(&out.stderr)
    );
    assert_eq!(node_toml(&n), before);
}

#[test]
fn replace_and_remove_need_a_terminal_and_refuse_under_an_agent() {
    let (_p, n, _) = applied_node();
    for args in [
        vec!["fleet", "apply", "--remove"],
        vec!["fleet", "apply", "x.jsonl", "--replace"],
    ] {
        let out = n.run(&args, &[]);
        assert!(!out.status.success(), "{args:?}");
        assert!(
            text(&out.stderr).contains("needs a terminal"),
            "{}",
            text(&out.stderr)
        );
        let out = n.run(&args, &[("CODEX_THREAD_ID", "t")]);
        assert!(!out.status.success(), "{args:?}");
        assert!(
            text(&out.stderr).contains("is for the person"),
            "{}",
            text(&out.stderr)
        );
    }
    assert!(n.cyber_home().join("fleet/local/manifest.json").exists());
    let with_file = n.run(&["fleet", "apply", "x.jsonl", "--remove"], &[]);
    assert_eq!(with_file.status.code(), Some(2));
}

#[test]
fn doctor_shows_the_fleet_row_on_a_node_and_nothing_on_a_plain_machine() {
    let (_p, n, _) = applied_node();
    let out = n.run(&["doctor"], &[]);
    let said = text(&out.stdout);
    let row = said
        .lines()
        .find(|l| l.starts_with("fleet | "))
        .unwrap_or_else(|| panic!("no fleet row in {said}"));
    assert!(row.contains("unattended"), "{row}");
    assert!(row.contains("local copy seq 1 (1 record)"), "{row}");
    assert!(
        said.lines().any(|l| l.starts_with("fleet unguarded | ")),
        "{said}"
    );

    let plain = Setup::new();
    let out = plain.run(&["doctor"], &[]);
    let said = text(&out.stdout);
    assert!(!said.lines().any(|l| l.starts_with("fleet")), "{said}");
}
