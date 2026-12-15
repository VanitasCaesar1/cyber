#![allow(clippy::disallowed_methods)]

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use cyber_core::accept::AGENT_MARKERS;
use serde_json::{json, Value};

const CYBER: &str = env!("CARGO_BIN_EXE_cyber");
const NEWER: &str = "01JF00000000000000000000N1";

struct World {
    _dir: tempfile::TempDir,
    user: PathBuf,
    home: PathBuf,
    ws: Option<PathBuf>,
}

struct Out {
    ok: bool,
    stdout: String,
    stderr: String,
}

fn id(n: u32) -> String {
    format!("01JF{n:022}")
}

impl World {
    fn base() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let user = dir.path().canonicalize().unwrap().join("u");
        fs::create_dir_all(user.join(".claude/projects")).unwrap();
        (dir, user)
    }

    fn bare() -> World {
        let (dir, user) = World::base();
        let home = user.join(".cyber");
        fs::create_dir_all(&home).unwrap();
        fs::write(home.join("config.toml"), "").unwrap();
        World {
            _dir: dir,
            user,
            home,
            ws: None,
        }
    }

    fn with_workspace() -> World {
        let (dir, user) = World::base();
        let ws = user.join("ws");
        fs::create_dir_all(ws.join("notes")).unwrap();
        fs::write(ws.join("notes/START HERE.md"), "# Start here\n").unwrap();
        fs::write(
            ws.join("notes/Rules.md"),
            format!("# Rules\n\n{}", "Agents read this note first.\n".repeat(20)),
        )
        .unwrap();
        let w = World {
            home: user.join(".cyber"),
            user,
            ws: Some(ws.clone()),
            _dir: dir,
        };
        let shown = ws.display().to_string();
        let out = w.run(
            &[
                "init",
                "--workspace",
                &shown,
                "--notes-dir",
                "notes",
                "--entry-note",
                "notes/START HERE.md",
            ],
            None,
        );
        assert!(out.ok, "{}", out.stderr);
        w
    }

    fn run(&self, args: &[&str], agent: Option<&str>) -> Out {
        let mut cmd = Command::new(CYBER);
        cmd.args(args)
            .current_dir(self.ws.as_deref().unwrap_or(&self.user))
            .env_clear()
            .env("HOME", &self.user)
            .env("CYBER_HOME", &self.home)
            .env("PATH", "/usr/bin:/bin")
            .env("TZ", "UTC");
        if let Some(var) = agent {
            cmd.env(var, "1");
        }
        let out = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .unwrap();
        Out {
            ok: out.status.success(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    }

    fn lesson_path(&self, id: &str) -> PathBuf {
        self.home.join("lessons").join(format!("{id}.json"))
    }

    fn seed(&self, id: &str, status: &str, extra: Value) {
        let mut record = json!({
            "protocol": "CYBER_V1",
            "id": id,
            "kind": "correction",
            "key": format!("k-{id}"),
            "terms": ["alpha", "beta"],
            "title": format!("Title {id}"),
            "rule": format!("Rule {id}."),
            "evidence": [],
            "seen": {
                "sessions": 2,
                "profiles": [],
                "first": "2026-11-01T00:00:00Z",
                "last": "2026-11-02T00:00:00Z",
            },
            "status": status,
            "created": "2026-11-01T00:00:00Z",
            "updated": "2026-11-02T00:00:00Z",
            "scope": "machine",
            "target": Value::Null,
        });
        for (key, value) in extra.as_object().unwrap() {
            record[key] = value.clone();
        }
        fs::create_dir_all(self.home.join("lessons")).unwrap();
        fs::write(self.lesson_path(id), record.to_string()).unwrap();
    }

    fn waiting(&self, id: &str) {
        self.seed(id, "pending", json!({}));
    }

    fn kept(&self, id: &str) {
        self.seed(id, "kept", json!({"kept": kept_by("person")}));
    }

    fn dismissed(&self, id: &str) {
        self.seed(id, "dismissed", json!({"closed_sessions": 2}));
    }

    fn undone(&self, id: &str) {
        self.seed(
            id,
            "dismissed",
            json!({"closed_sessions": 2, "kept": kept_by("person")}),
        );
    }

    fn asked(&self, id: &str) {
        let at = time::OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap();
        fs::write(
            self.home.join("lessons-asked.json"),
            json!({ id: at }).to_string(),
        )
        .unwrap();
    }

    fn record(&self, id: &str) -> Value {
        serde_json::from_slice(&fs::read(self.lesson_path(id)).unwrap()).unwrap()
    }

    fn status(&self, id: &str) -> String {
        self.record(id)["status"].as_str().unwrap().to_owned()
    }
}

fn kept_by(by: &str) -> Value {
    json!({
        "receipt": "01JF0000000000000000009999",
        "at": "2026-11-02T00:00:00Z",
        "edited": false,
        "by": by,
    })
}

fn refused(out: &Out) -> &str {
    assert!(!out.ok, "expected a refusal, got: {}", out.stdout);
    &out.stderr
}

fn same(world: &World, id: &str, before: &Value) {
    assert_eq!(&world.record(id), before, "the lesson changed");
}

#[test]
fn a_waiting_lesson_is_kept_dismissed_and_has_nothing_to_undo() {
    let w = World::bare();
    w.waiting(&id(1));
    w.waiting(&id(2));
    let before = w.record(&id(1));

    let out = w.run(&["undo", &id(1)], None);
    assert!(refused(&out).contains("nothing to undo"), "{}", out.stderr);
    same(&w, &id(1), &before);

    let out = w.run(&["keep", &id(1)], None);
    assert!(out.ok, "{}", out.stderr);
    assert!(
        out.stdout.contains("kept as a machine rule"),
        "{}",
        out.stdout
    );
    assert_eq!(w.status(&id(1)), "kept");
    assert_eq!(w.record(&id(1))["kept"]["by"], "person");

    let out = w.run(&["dismiss", &id(2)], None);
    assert!(out.ok, "{}", out.stderr);
    assert!(out.stdout.contains("dismissed"), "{}", out.stdout);
    assert_eq!(w.status(&id(2)), "dismissed");
}

#[test]
fn keep_takes_the_options_of_the_long_form() {
    let w = World::bare();
    w.waiting(&id(1));
    let out = w.run(
        &[
            "keep",
            &id(1),
            "--text",
            "Edited rule.",
            "--title",
            "Edited",
        ],
        None,
    );
    assert!(out.ok, "{}", out.stderr);
    let record = w.record(&id(1));
    assert_eq!(record["rule"], "Edited rule.");
    assert_eq!(record["title"], "Edited");
    assert_eq!(record["kept"]["edited"], true);
}

#[test]
fn a_kept_lesson_is_taken_back_and_refuses_keep_and_dismiss() {
    let w = World::bare();
    w.kept(&id(1));
    let before = w.record(&id(1));

    let out = w.run(&["keep", &id(1)], None);
    assert!(refused(&out).contains("already kept"), "{}", out.stderr);
    let out = w.run(&["dismiss", &id(1)], None);
    assert!(refused(&out).contains("cyber undo"), "{}", out.stderr);
    same(&w, &id(1), &before);

    let out = w.run(&["undo", &id(1)], None);
    assert!(out.ok, "{}", out.stderr);
    assert!(out.stdout.contains("taken back"), "{}", out.stdout);
    assert_eq!(w.status(&id(1)), "dismissed");
}

#[test]
fn a_dismissed_or_undone_lesson_is_restored_then_kept_or_put_back_to_waiting() {
    let w = World::bare();
    w.dismissed(&id(1));
    w.undone(&id(2));
    w.dismissed(&id(3));
    w.undone(&id(4));

    for n in [1, 2] {
        let out = w.run(&["dismiss", &id(n)], None);
        assert!(
            refused(&out).contains("already dismissed"),
            "{}",
            out.stderr
        );
        assert_eq!(w.status(&id(n)), "dismissed");
    }

    for n in [1, 2] {
        let out = w.run(&["keep", &id(n)], None);
        assert!(out.ok, "{}", out.stderr);
        assert_eq!(w.status(&id(n)), "kept");
        assert_eq!(w.record(&id(n))["kept"]["by"], "person");
    }

    for n in [3, 4] {
        let out = w.run(&["undo", &id(n)], None);
        assert!(out.ok, "{}", out.stderr);
        assert!(out.stdout.contains("waiting again"), "{}", out.stdout);
        assert_eq!(w.status(&id(n)), "pending");
    }
}

#[test]
fn a_failed_keep_after_a_restore_leaves_the_lesson_dismissed() {
    let w = World::bare();
    w.seed(
        &id(1),
        "dismissed",
        json!({
            "closed_sessions": 2,
            "kept": kept_by("person"),
            "scope": "workspace",
            "target": {"note": "notes/Rules.md"},
        }),
    );
    let out = w.run(&["keep", &id(1)], None);
    assert!(!out.ok, "{}", out.stdout);
    let after = w.record(&id(1));
    assert_eq!(after["closed_sessions"], 2);
    assert_eq!(after["kept"]["by"], "person");
    assert_eq!(after["updated"], "2026-11-02T00:00:00Z");
    assert_eq!(w.status(&id(1)), "dismissed");

    let out = w.run(&["keep", &id(1), "--text", " "], None);
    assert!(!out.ok);
    assert_eq!(w.status(&id(1)), "dismissed");
}

#[test]
fn a_replaced_lesson_refuses_all_three_and_names_the_newer_rule() {
    let w = World::bare();
    w.kept(NEWER);
    w.seed(
        &id(1),
        "dismissed",
        json!({"closed_sessions": 2, "kept": kept_by("person"), "superseded_by": NEWER}),
    );
    let before = w.record(&id(1));

    let out = w.run(&["keep", &id(1)], None);
    let said = refused(&out);
    assert!(said.contains(&format!("cyber undo {NEWER}")), "{said}");
    let out = w.run(&["undo", &id(1)], None);
    assert!(refused(&out).contains(NEWER), "{}", out.stderr);
    let out = w.run(&["dismiss", &id(1)], None);
    assert!(
        refused(&out).contains("already dismissed"),
        "{}",
        out.stderr
    );
    same(&w, &id(1), &before);

    let out = w.run(&["undo", NEWER], None);
    assert!(out.ok, "{}", out.stderr);
    let out = w.run(&["keep", &id(1)], None);
    assert!(out.ok, "{}", out.stderr);
    assert_eq!(w.status(&id(1)), "kept");
}

#[test]
fn retired_declined_rejected_and_unknown_lessons_are_refused_with_their_reason() {
    let w = World::bare();
    w.seed(&id(1), "retired", json!({"retired_reason": "source-file"}));
    w.seed(
        &id(2),
        "rejected",
        json!({"review": {
            "verdict": "reject",
            "notes": "the rule is too vague",
            "reviewer": "lesson-reviewer",
            "invocation": "test",
            "at": "2026-11-02T00:00:00Z",
        }}),
    );
    w.seed(&id(3), "declined", json!({}));
    w.seed(&id(4), "frozen", json!({}));
    let reasons = [
        (1, "retired: source-file"),
        (2, "too vague"),
        (3, "declined"),
        (4, "frozen"),
    ];
    for (n, reason) in reasons {
        let before = w.record(&id(n));
        for verb in ["keep", "dismiss", "undo"] {
            let out = w.run(&[verb, &id(n)], None);
            let said = refused(&out);
            assert!(said.contains(reason), "{verb} {n}: {said}");
            same(&w, &id(n), &before);
        }
    }
}

#[test]
fn an_agent_keeps_or_dismisses_only_what_the_person_was_asked_about() {
    let w = World::bare();
    w.waiting(&id(1));
    w.waiting(&id(2));
    for (var, _) in AGENT_MARKERS {
        for verb in ["keep", "dismiss"] {
            let out = w.run(&[verb, &id(1)], Some(var));
            let said = refused(&out);
            assert!(
                said.contains("did not ask the person"),
                "{var} {verb}: {said}"
            );
            assert_eq!(w.status(&id(1)), "pending");
        }
    }

    w.asked(&id(1));
    let out = w.run(&["keep", &id(1)], Some("CLAUDECODE"));
    assert!(out.ok, "{}", out.stderr);
    assert_eq!(w.status(&id(1)), "kept");
    assert_eq!(w.record(&id(1))["kept"]["by"], "agent");

    let out = w.run(&["dismiss", &id(2)], Some("CODEX_THREAD_ID"));
    assert!(!out.ok, "{}", out.stdout);
    w.asked(&id(2));
    let out = w.run(&["dismiss", &id(2)], Some("CODEX_THREAD_ID"));
    assert!(out.ok, "{}", out.stderr);
    assert_eq!(w.status(&id(2)), "dismissed");
}

#[test]
fn an_agent_may_undo_a_kept_rule_but_restoring_needs_the_ask() {
    let w = World::bare();
    w.kept(&id(1));
    w.dismissed(&id(2));
    w.undone(&id(3));
    w.waiting(&id(4));

    let out = w.run(&["undo", &id(1)], Some("CLAUDECODE"));
    assert!(out.ok, "{}", out.stderr);
    assert_eq!(w.status(&id(1)), "dismissed");

    for n in [2, 3] {
        for verb in ["undo", "keep"] {
            let out = w.run(&[verb, &id(n)], Some("CLAUDECODE"));
            let said = refused(&out);
            assert!(
                said.contains("did not ask the person"),
                "{verb} {n}: {said}"
            );
            assert_eq!(w.status(&id(n)), "dismissed");
        }
        let out = w.run(&["dismiss", &id(n)], Some("CLAUDECODE"));
        assert!(refused(&out).contains("already dismissed"));
    }

    w.asked(&id(2));
    let out = w.run(&["undo", &id(2)], Some("CLAUDECODE"));
    assert!(out.ok, "{}", out.stderr);
    assert_eq!(w.status(&id(2)), "pending");

    w.asked(&id(3));
    let out = w.run(&["keep", &id(3)], Some("CLAUDECODE"));
    assert!(out.ok, "{}", out.stderr);
    assert_eq!(w.status(&id(3)), "kept");
    assert_eq!(w.record(&id(3))["kept"]["by"], "agent");

    let out = w.run(&["undo", &id(4)], Some("CLAUDECODE"));
    assert!(refused(&out).contains("nothing to undo"));
}

#[test]
fn undoing_a_rule_whose_guard_rule_was_added_needs_the_person_at_a_terminal() {
    let w = World::bare();
    w.seed(
        &id(1),
        "kept",
        json!({
            "kept": kept_by("person"),
            "applied": {"receipt": "01JF0000000000000000008888", "at": "2026-11-02T00:00:00Z"},
        }),
    );
    let before = w.record(&id(1));
    for agent in [Some("CLAUDECODE"), None] {
        let out = w.run(&["undo", &id(1)], agent);
        let said = refused(&out);
        assert!(
            said.contains("cyber undo of a lesson whose guard rule was added"),
            "{said}"
        );
        same(&w, &id(1), &before);
    }
    let out = w.run(&["lessons", "undo", &id(1)], Some("CLAUDECODE"));
    assert!(
        refused(&out).contains("cyber lessons undo of a lesson whose guard rule was added"),
        "{}",
        out.stderr
    );
}

#[test]
fn ids_that_are_not_a_lessons_are_refused_with_the_command_that_acts_on_them() {
    let w = World::with_workspace();
    let ws = w.ws.as_ref().unwrap();
    let proposal = "01JF0000000000000000000P01";
    let receipt = "01JF0000000000000000000R01";
    fs::create_dir_all(ws.join(".cyber/proposals")).unwrap();
    fs::create_dir_all(ws.join(".cyber/receipts")).unwrap();
    fs::write(ws.join(format!(".cyber/proposals/{proposal}.json")), "{}").unwrap();
    fs::write(ws.join(format!(".cyber/receipts/{receipt}.json")), "{}").unwrap();
    w.waiting(&id(1));

    for verb in ["keep", "dismiss", "undo"] {
        let out = w.run(&[verb, "L-abc123"], None);
        let said = refused(&out);
        assert!(
            said.contains("cyber lessons keep") && said.contains("cyber lessons dismiss"),
            "{verb}: {said}"
        );

        let out = w.run(&[verb, proposal], None);
        let said = refused(&out);
        assert!(
            said.contains("proposal") && said.contains("cyber review"),
            "{verb}: {said}"
        );

        let out = w.run(&[verb, receipt], None);
        let said = refused(&out);
        assert!(
            said.contains("receipt") && said.contains(&format!("cyber revert {receipt}")),
            "{verb}: {said}"
        );

        let out = w.run(&[verb, &id(77)], None);
        assert!(
            refused(&out).contains("no lesson"),
            "{verb}: {}",
            out.stderr
        );

        let out = w.run(&[verb, "not-an-id"], None);
        assert!(
            refused(&out).contains("not a lesson id"),
            "{verb}: {}",
            out.stderr
        );
    }
    assert_eq!(w.status(&id(1)), "pending");
}

#[test]
fn an_agent_is_refused_an_l_id_before_anything_else() {
    let w = World::with_workspace();
    let out = w.run(&["keep", "L-abc123"], Some("CLAUDECODE"));
    assert!(refused(&out).contains("cyber lessons"), "{}", out.stderr);
}

#[test]
fn the_verbs_work_in_a_home_with_no_workspace() {
    let w = World::bare();
    assert!(w.ws.is_none());
    assert_eq!(fs::read_to_string(w.home.join("config.toml")).unwrap(), "");
    w.waiting(&id(1));
    w.waiting(&id(2));
    w.kept(&id(3));
    w.dismissed(&id(4));
    w.undone(&id(5));

    let ran = [
        ("keep", 1, "kept"),
        ("dismiss", 2, "dismissed"),
        ("undo", 3, "dismissed"),
        ("keep", 4, "kept"),
        ("undo", 5, "pending"),
    ];
    for (verb, n, status) in ran {
        let out = w.run(&[verb, &id(n)], None);
        assert!(out.ok, "{verb} {n}: {}", out.stderr);
        assert_eq!(w.status(&id(n)), status, "{verb} {n}");
    }

    let long = w.run(&["lessons", "restore", &id(3)], None);
    assert!(
        !long.ok && long.stderr.contains("workspace"),
        "the long form of restore still needs a workspace: {}",
        long.stderr
    );
}

fn blank_ids(text: &str, keep: &str) -> String {
    text.split(' ')
        .map(|word| {
            let bare = word.trim_matches(|c: char| !c.is_ascii_alphanumeric());
            if bare.len() == 26 && bare != keep {
                word.replace(bare, "<ulid>")
            } else {
                word.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn stable(mut record: Value) -> Value {
    record["updated"] = json!("-");
    if let Some(kept) = record.get_mut("kept").filter(|k| k.is_object()) {
        kept["receipt"] = json!("-");
        kept["at"] = json!("-");
    }
    record
}

#[test]
fn the_old_forms_give_the_same_results() {
    let pairs: [(&[&str], &[&str], &str); 8] = [
        (&["keep"], &["lessons", "keep"], "waiting"),
        (&["dismiss"], &["lessons", "dismiss"], "waiting"),
        (&["undo"], &["lessons", "undo"], "kept"),
        (&["undo"], &["lessons", "restore"], "dismissed"),
        (&["undo"], &["lessons", "restore"], "undone"),
        (&["keep"], &["lessons", "keep"], "kept"),
        (&["dismiss"], &["lessons", "dismiss"], "dismissed"),
        (&["undo"], &["lessons", "undo"], "waiting"),
    ];
    for (short, long, state) in pairs {
        for agent in [None, Some("CLAUDECODE")] {
            let results: Vec<(Out, Value)> = [short, long]
                .iter()
                .map(|verb| {
                    let w = World::with_workspace();
                    match state {
                        "waiting" => w.waiting(&id(1)),
                        "kept" => w.kept(&id(1)),
                        "dismissed" => w.dismissed(&id(1)),
                        _ => w.undone(&id(1)),
                    }
                    w.asked(&id(1));
                    let mut args: Vec<&str> = verb.to_vec();
                    let shown = id(1);
                    args.push(&shown);
                    let out = w.run(&args, agent);
                    let record = stable(w.record(&id(1)));
                    (out, record)
                })
                .collect();
            let [(a, a_record), (b, b_record)] = &results[..] else {
                unreachable!()
            };
            let label = format!("{short:?} vs {long:?} on {state} (agent {agent:?})");
            assert_eq!(a.ok, b.ok, "{label}: {} / {}", a.stderr, b.stderr);
            if a.ok {
                assert_eq!(
                    blank_ids(&a.stdout, &id(1)),
                    blank_ids(&b.stdout, &id(1)),
                    "{label}"
                );
            }
            assert_eq!(a_record, b_record, "{label}");
        }
    }
}

#[test]
fn a_kept_rule_in_a_note_is_taken_back_the_same_way_by_both_forms() {
    for verb in [&["undo"][..], &["lessons", "undo"][..]] {
        let w = World::with_workspace();
        w.seed(
            &id(1),
            "pending",
            json!({"scope": "workspace", "target": {"note": "notes/Rules.md"}}),
        );
        let out = w.run(&["keep", &id(1)], None);
        assert!(out.ok, "{}", out.stderr);
        assert!(
            out.stdout.contains("kept in notes/Rules.md"),
            "{}",
            out.stdout
        );
        let note = fs::read_to_string(w.ws.as_ref().unwrap().join("notes/Rules.md")).unwrap();
        assert!(note.contains(&format!("Rule {}.", id(1))), "{note}");

        let mut args = verb.to_vec();
        let shown = id(1);
        args.push(&shown);
        let out = w.run(&args, None);
        assert!(out.ok, "{verb:?}: {}", out.stderr);
        assert!(out.stdout.contains("taken back"), "{}", out.stdout);
        let note = fs::read_to_string(w.ws.as_ref().unwrap().join("notes/Rules.md")).unwrap();
        assert!(!note.contains(&format!("Rule {}.", id(1))), "{note}");
        assert_eq!(w.status(&id(1)), "dismissed");
    }
}
