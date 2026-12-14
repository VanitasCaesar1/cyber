use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use serde_json::{json, Value};
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};

const MARKERS: [&str; 12] = [
    "CLAUDECODE",
    "CLAUDE_CODE_ENTRYPOINT",
    "CODEX_SANDBOX",
    "CODEX_THREAD_ID",
    "OPENCODE",
    "OPENCODE_SESSION_ID",
    "AI_AGENT",
    "AGENT",
    "GEMINI_CLI",
    "CURSOR_AGENT",
    "COPILOT_CLI",
    "JUNIE_DATA",
];

struct Setup {
    _dir: tempfile::TempDir,
    base: PathBuf,
    ws: PathBuf,
}

struct Seed<'a> {
    n: u32,
    status: &'a str,
    machine: bool,
    updated: OffsetDateTime,
    kept_at: Option<OffsetDateTime>,
    sessions: u32,
    extra: Value,
}

impl<'a> Seed<'a> {
    fn new(n: u32, status: &'a str, updated: OffsetDateTime) -> Seed<'a> {
        Seed {
            n,
            status,
            machine: true,
            updated,
            kept_at: None,
            sessions: 2,
            extra: json!({}),
        }
    }

    fn workspace(mut self) -> Seed<'a> {
        self.machine = false;
        self
    }

    fn kept(mut self, at: OffsetDateTime, by: &str) -> Seed<'a> {
        self.kept_at = Some(at);
        self.extra["kept_by"] = json!(by);
        self
    }

    fn sessions(mut self, n: u32) -> Seed<'a> {
        self.sessions = n;
        self
    }

    fn with(mut self, key: &str, value: Value) -> Seed<'a> {
        self.extra[key] = value;
        self
    }
}

fn id(n: u32) -> String {
    format!("01JF{n:022}")
}

fn stamp(t: OffsetDateTime) -> String {
    t.format(&Rfc3339).unwrap()
}

fn at(text: &str) -> OffsetDateTime {
    OffsetDateTime::parse(text, &Rfc3339).unwrap()
}

impl Setup {
    fn new() -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let base = fs::canonicalize(dir.path()).unwrap();
        let ws = base.join("ws");
        fs::create_dir_all(ws.join("notes")).unwrap();
        fs::write(ws.join("notes/START HERE.md"), "# Start here\n").unwrap();
        fs::create_dir_all(base.join("home/.claude/projects")).unwrap();
        fs::write(base.join("home/.claude/settings.json"), "{}\n").unwrap();
        let s = Setup {
            _dir: dir,
            base,
            ws,
        };
        let ws = s.ws.display().to_string();
        let out = s.run(&[
            "init",
            "--workspace",
            &ws,
            "--notes-dir",
            "notes",
            "--entry-note",
            "notes/START HERE.md",
        ]);
        assert!(out.status.success(), "{}", text(&out.stderr));
        s
    }

    fn cyber_home(&self) -> PathBuf {
        self.base.join("cyber")
    }

    fn run(&self, args: &[&str]) -> Output {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_cyber"));
        cmd.args(args)
            .current_dir(&self.ws)
            .env("HOME", self.base.join("home"))
            .env("CYBER_HOME", self.cyber_home())
            .env("CODEX_HOME", self.base.join("codex"))
            .env("XDG_CONFIG_HOME", self.base.join("xdg/config"))
            .env("XDG_DATA_HOME", self.base.join("xdg/data"))
            .env("PATH", "/usr/bin:/bin")
            .env("TZ", "UTC")
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("RUST_LOG");
        for m in MARKERS {
            cmd.env_remove(m);
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert!(out.status.success(), "{}", text(&out.stderr));
        text(&out.stdout)
    }

    fn json(&self, args: &[&str]) -> Value {
        let mut all = vec!["digest", "--json"];
        all.extend_from_slice(args);
        serde_json::from_str(&self.ok(&all)).unwrap()
    }

    fn seed(&self, seed: Seed<'_>) {
        let machine = seed.machine;
        let mut record = json!({
            "protocol": "CYBER_V1",
            "id": id(seed.n),
            "kind": "correction",
            "key": format!("k{}", seed.n),
            "terms": ["alpha", "beta"],
            "title": format!("Title {}", seed.n),
            "rule": format!("Rule number {}.", seed.n),
            "evidence": [],
            "seen": {
                "sessions": seed.sessions,
                "profiles": [],
                "first": "2026-11-01T00:00:00Z",
                "last": format!("2026-11-{:02}T00:00:00Z", 1 + seed.n % 27),
            },
            "status": seed.status,
            "created": "2026-11-01T00:00:00Z",
            "updated": stamp(seed.updated),
        });
        if machine {
            record["scope"] = json!("machine");
            record["target"] = Value::Null;
        } else {
            record["scope"] = json!("workspace");
            record["target"] = json!({"note": "notes/Rules.md"});
        }
        if let Some(kept_at) = seed.kept_at {
            let mut kept = json!({
                "receipt": "01JF0000000000000000009999",
                "at": stamp(kept_at),
                "edited": false,
            });
            if let Some(by) = seed.extra.get("kept_by") {
                kept["by"] = by.clone();
            }
            record["kept"] = kept;
        }
        for (key, value) in seed.extra.as_object().unwrap() {
            if key != "kept_by" {
                record[key] = value.clone();
            }
        }
        let dir = self.cyber_home().join("lessons");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(format!("{}.json", id(seed.n))), record.to_string()).unwrap();
    }

    fn health(&self, health: Value) {
        let dir = self.cyber_home().join("state");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("health.json"), health.to_string()).unwrap();
    }

    fn digest_file(&self) -> PathBuf {
        self.cyber_home().join("state/digest.json")
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn ids(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap().to_owned())
        .collect()
}

fn find(list: &Value, n: u32) -> &Value {
    list.as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == json!(id(n)))
        .unwrap()
}

fn scopes(list: &Value) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["id"].as_str().unwrap().to_owned(),
                c["scope"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    found.sort();
    found
}

fn both_scopes(list: &Value) {
    assert_eq!(
        scopes(list),
        vec![
            (id(1), "machine".to_owned()),
            (id(2), "workspace".to_owned())
        ]
    );
}

#[test]
fn kept_lists_machine_and_workspace_rules_with_who_and_the_undo() {
    let s = Setup::new();
    let now = OffsetDateTime::now_utc();
    let recent = now - Duration::days(1);
    s.seed(Seed::new(1, "kept", recent).kept(recent, "agent"));
    s.seed(
        Seed::new(2, "kept", recent)
            .workspace()
            .kept(recent, "auto"),
    );
    s.seed(Seed::new(3, "kept", now - Duration::days(30)).kept(now - Duration::days(30), "person"));
    let found = s.json(&[]);
    both_scopes(&found["kept"]);
    let first = find(&found["kept"], 1);
    assert_eq!(
        first["reverse"],
        json!(format!("cyber lessons undo {}", id(1)))
    );
    assert_eq!(first["by"], json!("agent"));
    assert_eq!(find(&found["kept"], 2)["by"], json!("auto"));
    for other in ["undone", "replaced", "dismissed", "retired", "declined"] {
        assert_eq!(found[other], json!([]), "{other}");
    }
}

#[test]
fn undone_lists_a_kept_rule_the_person_took_back() {
    let s = Setup::new();
    let recent = OffsetDateTime::now_utc() - Duration::days(1);
    let kept = recent - Duration::days(2);
    s.seed(Seed::new(1, "dismissed", recent).kept(kept, "agent"));
    s.seed(
        Seed::new(2, "dismissed", recent)
            .workspace()
            .kept(kept, "person"),
    );
    let found = s.json(&[]);
    both_scopes(&found["undone"]);
    assert_eq!(found["kept"], json!([]));
    assert_eq!(found["dismissed"], json!([]));
    assert_eq!(
        find(&found["undone"], 1)["reverse"],
        json!(format!(
            "cyber lessons restore {0}, then cyber lessons keep {0}",
            id(1)
        ))
    );
}

#[test]
fn replaced_lists_a_rule_with_a_newer_one_and_how_to_get_it_back() {
    let s = Setup::new();
    let recent = OffsetDateTime::now_utc() - Duration::days(1);
    let newer = json!(id(9));
    s.seed(
        Seed::new(1, "dismissed", recent)
            .kept(recent - Duration::days(3), "agent")
            .with("superseded_by", newer.clone()),
    );
    s.seed(
        Seed::new(2, "dismissed", recent)
            .workspace()
            .with("superseded_by", newer),
    );
    let found = s.json(&[]);
    both_scopes(&found["replaced"]);
    assert_eq!(found["undone"], json!([]));
    assert_eq!(found["dismissed"], json!([]));
    let reverse = find(&found["replaced"], 1)["reverse"].as_str().unwrap();
    assert!(
        reverse.starts_with(&format!("cyber lessons undo {}, then ", id(9))),
        "{reverse}"
    );
}

#[test]
fn dismissed_lists_a_waiting_rule_the_person_turned_down() {
    let s = Setup::new();
    let recent = OffsetDateTime::now_utc() - Duration::days(1);
    s.seed(Seed::new(1, "dismissed", recent));
    s.seed(Seed::new(2, "dismissed", recent).workspace());
    let found = s.json(&[]);
    both_scopes(&found["dismissed"]);
    assert_eq!(found["undone"], json!([]));
    assert_eq!(found["dismissed"][0]["by"], Value::Null);
    assert!(find(&found["dismissed"], 1)["reverse"]
        .as_str()
        .unwrap()
        .starts_with("cyber lessons restore "));
}

#[test]
fn retired_lists_a_rule_whose_source_was_retired_with_no_undo() {
    let s = Setup::new();
    let recent = OffsetDateTime::now_utc() - Duration::days(1);
    s.seed(Seed::new(1, "retired", recent).with("retired_reason", json!("source-file")));
    s.seed(Seed::new(2, "retired", recent).workspace());
    let found = s.json(&[]);
    both_scopes(&found["retired"]);
    assert_eq!(find(&found["retired"], 1)["reverse"], Value::Null);
    let reasons: Vec<&Value> = found["retired"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| &c["reason"])
        .collect();
    assert!(reasons.contains(&&json!("source-file")));
}

#[test]
fn declined_lists_what_the_reviewer_refused_and_never_the_drafters_no_lesson() {
    let s = Setup::new();
    let recent = OffsetDateTime::now_utc() - Duration::days(1);
    let review = json!({
        "reviewer": "lesson-reviewer",
        "invocation": "test",
        "verdict": "reject",
        "notes": "The rule names a host.",
        "at": stamp(recent),
    });
    s.seed(Seed::new(1, "rejected", recent).with("review", review.clone()));
    s.seed(
        Seed::new(2, "rejected", recent)
            .workspace()
            .with("review", review),
    );
    s.seed(Seed::new(3, "declined", recent));
    let found = s.json(&[]);
    both_scopes(&found["declined"]);
    assert_eq!(
        found["declined"][0]["reason"],
        json!("The rule names a host.")
    );
    assert_eq!(found["declined"][0]["reverse"], Value::Null);
    let everywhere = found.to_string();
    assert!(!everywhere.contains(&id(3)));
}

#[test]
fn waiting_comes_in_the_asks_order_and_instruction_file_rules_are_counted() {
    let s = Setup::new();
    let now = OffsetDateTime::now_utc();
    s.seed(Seed::new(1, "pending", now).sessions(1));
    s.seed(Seed::new(2, "pending", now).sessions(5).workspace());
    s.seed(Seed::new(3, "pending", now).sessions(3));
    s.seed(
        Seed::new(4, "pending", now)
            .sessions(9)
            .with("source", json!("AGENTS.md")),
    );
    s.seed(
        Seed::new(5, "pending", now)
            .sessions(2)
            .with("source", json!("CLAUDE.md")),
    );
    let found = s.json(&[]);
    assert_eq!(ids(&found["waiting"]), vec![id(2), id(3), id(1)]);
    assert_eq!(found["from_sources"], json!(2));
    assert_eq!(found["waiting"][0]["sessions"], json!(5));
    let words = s.ok(&["digest", "--since", "2020-01-01"]);
    assert!(words.contains("Waiting for you (3)"), "{words}");
    assert!(words.contains("2 pending lessons came from agents' memory files"));
    assert!(words.contains("cyber lessons retire-sources"));
    assert!(!words.contains("Title 4"));
}

#[test]
fn the_health_line_shows_only_when_health_is_off() {
    let s = Setup::new();
    let now = OffsetDateTime::now_utc();
    let stamped = |at: OffsetDateTime, covered: u32| {
        json!({
            "at": stamp(at),
            "eligible": 100,
            "covered": covered,
            "rate": f64::from(covered) / 100.0,
            "below_target": covered < 99,
            "ended": "finished",
        })
    };
    assert_eq!(s.json(&[])["health"], Value::Null);
    let quiet = s.ok(&["digest"]);
    assert!(!quiet.contains("nightly pass") && !quiet.contains("coverage"));

    s.health(stamped(now - Duration::hours(2), 100));
    assert_eq!(s.json(&[])["health"], Value::Null);
    assert!(!s.ok(&["digest"]).contains("nightly pass"));

    s.health(stamped(now - Duration::hours(35), 100));
    assert_eq!(s.json(&[])["health"], Value::Null);

    s.health(stamped(now - Duration::hours(37), 100));
    let stale = s.json(&[]);
    assert_eq!(stale["health"]["ended"], json!("finished"));
    let words = s.ok(&["digest"]);
    assert!(
        words.contains("Cyber's nightly pass hasn't run since"),
        "{words}"
    );

    s.health(stamped(now - Duration::hours(2), 93));
    assert_eq!(s.json(&[])["health"]["below_target"], json!(true));
    let words = s.ok(&["digest"]);
    assert!(
        words.contains("Cyber's coverage is 93%, below 99%; `cyber doctor --coverage` says why."),
        "{words}"
    );

    let mut failed = stamped(now - Duration::hours(2), 100);
    failed["ended"] = json!("failed");
    s.health(failed);
    assert_eq!(s.json(&[])["health"]["ended"], json!("failed"));
    let words = s.ok(&["digest"]);
    assert!(
        words.contains("Cyber's nightly pass failed on")
            && words.contains("`cyber dream` shows why."),
        "{words}"
    );

    let mut limited = stamped(now - Duration::hours(2), 100);
    limited["ended"] = json!("usage-limit");
    s.health(limited);
    let words = s.ok(&["digest"]);
    assert!(
        words.contains("Cyber's nightly pass stopped at the model's usage limit on"),
        "{words}"
    );
}

#[test]
fn a_range_leaves_last_seen_alone_and_no_range_moves_it() {
    let s = Setup::new();
    let before = json!({"seen_at": "2026-12-01T00:00:00Z"}).to_string();
    fs::create_dir_all(s.cyber_home().join("state")).unwrap();
    fs::write(s.digest_file(), &before).unwrap();
    for args in [
        vec!["digest", "--since", "2026-11-20"],
        vec!["digest", "--until", "2026-12-20"],
        vec![
            "digest",
            "--json",
            "--since",
            "2026-11-20",
            "--until",
            "2026-12-20",
        ],
    ] {
        s.ok(&args);
        assert_eq!(fs::read_to_string(s.digest_file()).unwrap(), before);
    }
    let started = OffsetDateTime::now_utc();
    s.ok(&["digest"]);
    let moved: Value = serde_json::from_str(&fs::read_to_string(s.digest_file()).unwrap()).unwrap();
    let seen = at(moved["seen_at"].as_str().unwrap());
    assert!(seen >= started - Duration::seconds(2));
    assert!(seen <= OffsetDateTime::now_utc() + Duration::seconds(2));
    let keys: Vec<&String> = moved.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["seen_at"]);
}

#[test]
fn a_digest_after_a_digest_covers_only_what_came_since() {
    let s = Setup::new();
    let now = OffsetDateTime::now_utc();
    let earlier = now - Duration::days(2);
    s.seed(Seed::new(1, "kept", earlier).kept(earlier, "agent"));
    assert_eq!(ids(&s.json(&[])["kept"]), vec![id(1)]);
    assert_eq!(s.json(&[])["kept"], json!([]));
    let later = OffsetDateTime::now_utc() + Duration::seconds(1);
    std::thread::sleep(std::time::Duration::from_millis(1100));
    s.seed(Seed::new(2, "kept", later).kept(later, "agent"));
    assert_eq!(ids(&s.json(&[])["kept"]), vec![id(2)]);
}

#[test]
fn a_range_takes_local_dates_since_inclusive_and_until_exclusive() {
    let s = Setup::new();
    let day = at("2026-12-10T12:00:00Z");
    s.seed(Seed::new(1, "kept", day).kept(day, "agent"));
    let edge = at("2026-12-11T00:00:00Z");
    s.seed(Seed::new(2, "kept", edge).kept(edge, "agent"));
    let range =
        |since: &str, until: &str| ids(&s.json(&["--since", since, "--until", until])["kept"]);
    assert_eq!(range("2026-12-10", "2026-12-11"), vec![id(1)]);
    assert_eq!(range("2026-12-10", "2026-12-12"), vec![id(2), id(1)]);
    assert_eq!(range("2026-12-11", "2026-12-12"), vec![id(2)]);
    assert!(range("2026-12-12", "2026-12-13").is_empty());
    assert!(range("2026-12-09", "2026-12-10").is_empty());
    let found = s.json(&["--since", "2026-12-10", "--until", "2026-12-12"]);
    assert_eq!(found["since"], json!("2026-12-10T00:00:00Z"));
    assert_eq!(found["until"], json!("2026-12-12T00:00:00Z"));
}

#[test]
fn a_bad_or_empty_range_is_refused() {
    let s = Setup::new();
    let out = s.run(&["digest", "--since", "yesterday"]);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("--since takes a date such as 2026-12-14"));
    let out = s.run(&["digest", "--since", "2026-12-12", "--until", "2026-12-12"]);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("the range is empty"));
}

#[test]
fn with_no_digest_file_the_digest_covers_seven_days() {
    let s = Setup::new();
    let now = OffsetDateTime::now_utc();
    let inside = now - Duration::days(6);
    let outside = now - Duration::days(8);
    s.seed(Seed::new(1, "kept", inside).kept(inside, "agent"));
    s.seed(Seed::new(2, "kept", outside).kept(outside, "agent"));
    assert!(!s.digest_file().exists());
    let found = s.json(&[]);
    assert_eq!(ids(&found["kept"]), vec![id(1)]);
    let since = at(found["since"].as_str().unwrap());
    let seven = now - Duration::days(7);
    assert!((since - seven).abs() < Duration::minutes(1));
}

#[test]
fn with_a_digest_file_the_digest_covers_since_last_seen() {
    let s = Setup::new();
    let now = OffsetDateTime::now_utc();
    let seen = now - Duration::days(2);
    let before = now - Duration::days(3);
    let after = now - Duration::days(1);
    s.seed(Seed::new(1, "kept", before).kept(before, "agent"));
    s.seed(Seed::new(2, "kept", after).kept(after, "agent"));
    fs::create_dir_all(s.cyber_home().join("state")).unwrap();
    fs::write(s.digest_file(), json!({"seen_at": stamp(seen)}).to_string()).unwrap();
    assert_eq!(ids(&s.json(&[])["kept"]), vec![id(2)]);
}

#[test]
fn the_json_object_is_the_changes_model_field_by_field() {
    let s = Setup::new();
    let kept_at = at("2026-12-05T09:30:00Z");
    s.seed(
        Seed::new(1, "kept", kept_at)
            .kept(kept_at, "agent")
            .workspace()
            .with("origin", json!("remember")),
    );
    s.seed(
        Seed::new(2, "pending", kept_at)
            .sessions(4)
            .with("wait_reason", json!("names a host: deploy.example.com")),
    );
    s.seed(Seed::new(3, "pending", kept_at).with("source", json!("AGENTS.md")));
    s.health(json!({
        "at": "2026-12-01T00:00:00Z",
        "eligible": 40,
        "covered": 30,
        "rate": 0.75,
        "below_target": true,
        "ended": "usage-limit",
    }));
    let found = s.json(&["--since", "2026-12-01", "--until", "2026-12-08"]);
    let expected = json!({
        "version": 1,
        "since": "2026-12-01T00:00:00Z",
        "until": "2026-12-08T00:00:00Z",
        "kept": [{
            "id": id(1),
            "title": "Title 1",
            "rule": "Rule number 1.",
            "scope": "workspace",
            "by": "agent",
            "origin": "remember",
            "at": "2026-12-05T09:30:00Z",
            "reverse": format!("cyber lessons undo {}", id(1)),
            "reason": null,
        }],
        "undone": [],
        "replaced": [],
        "dismissed": [],
        "retired": [],
        "declined": [],
        "waiting": [{
            "id": id(2),
            "title": "Title 2",
            "rule": "Rule number 2.",
            "sessions": 4,
            "origin": null,
            "reason": "names a host: deploy.example.com",
        }],
        "from_sources": 1,
        "health": {
            "at": "2026-12-01T00:00:00Z",
            "eligible": 40,
            "covered": 30,
            "rate": 0.75,
            "below_target": true,
            "ended": "usage-limit",
        },
    });
    assert_eq!(found, expected);
}

#[test]
fn the_text_form_leaves_out_empty_categories_and_names_each_undo() {
    let s = Setup::new();
    let now = OffsetDateTime::now_utc();
    let recent = now - Duration::hours(3);
    s.seed(
        Seed::new(1, "kept", recent)
            .kept(recent, "agent")
            .with("origin", json!("remember")),
    );
    let words = s.ok(&["digest"]);
    assert!(words.contains("Kept (1)"), "{words}");
    assert!(words.contains("by an agent, from your words"));
    assert!(words.contains(&format!("to reverse: cyber lessons undo {}", id(1))));
    for heading in [
        "Undone",
        "Replaced",
        "Dismissed",
        "Retired",
        "Declined",
        "Waiting",
    ] {
        assert!(!words.contains(heading), "{heading}: {words}");
    }
    let quiet = Setup::new();
    assert!(quiet
        .ok(&["digest"])
        .contains("Nothing changed in this range."));
}

#[test]
fn state_is_a_private_folder() {
    use std::os::unix::fs::PermissionsExt as _;
    let s = Setup::new();
    s.ok(&["digest"]);
    let mode = fs::metadata(s.cyber_home().join("state"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o077, 0, "{mode:o}");
}

#[test]
fn morning_lists_the_rule_cards_in_the_digests_waiting_order() {
    let s = Setup::new();
    let now = OffsetDateTime::now_utc();
    s.seed(Seed::new(1, "pending", now).sessions(1));
    s.seed(Seed::new(2, "pending", now).sessions(5));
    s.seed(Seed::new(3, "pending", now).sessions(3));
    let digest = ids(&s.json(&[])["waiting"]);
    let morning: Value = serde_json::from_str(&s.ok(&["view", "morning", "--json"])).unwrap();
    assert_eq!(ids(&morning["rules"]), digest);
    assert_eq!(digest, vec![id(2), id(3), id(1)]);
}

#[test]
fn the_nightly_pass_writes_the_health_stamp() {
    let s = Setup::new();
    assert!(!s.cyber_home().join("state/health.json").exists());
    let started = OffsetDateTime::now_utc();
    let out = s.run(&["dream"]);
    let stamp_file = s.cyber_home().join("state/health.json");
    assert!(
        stamp_file.exists(),
        "{}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    let stamped: Value = serde_json::from_str(&fs::read_to_string(stamp_file).unwrap()).unwrap();
    assert!(at(stamped["at"].as_str().unwrap()) >= started - Duration::seconds(2));
    assert!(["finished", "failed", "usage-limit"].contains(&stamped["ended"].as_str().unwrap()));
    assert_eq!(stamped["below_target"], json!(false));
    assert_eq!(stamped["eligible"], json!(0));
    let partial = Setup::new();
    partial.run(&["dream", "--no-lessons"]);
    assert!(!partial.cyber_home().join("state/health.json").exists());
}
