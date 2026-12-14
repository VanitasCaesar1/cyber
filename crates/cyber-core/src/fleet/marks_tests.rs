use std::fs;
use std::path::Path;

use serde_json::{json, Value};
use time::macros::datetime;
use time::{Duration, OffsetDateTime};

use super::apply::{apply_at, read_copy, CopySource, Mode};
use super::bundle;
use super::marks::{self, Answer, FleetAnswer, Marks};
use super::pending;
use super::records::Envelope;
use super::{paths, Set};
use crate::accept::{Action, PersonConfirmed};
use crate::error::Error;
use crate::guard;
use crate::perms;

const NOW: OffsetDateTime = datetime!(2026-12-13 09:00 UTC);

fn home() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn add_rule(home: &Path, spec: Value) {
    let text = toml::to_string(&spec).unwrap();
    let table: toml::Table = toml::from_str(&text).unwrap();
    guard::append_machine_rule(home, &table).unwrap();
}

fn force_push() -> Value {
    json!({
        "command": ["git"],
        "args": "push.*--force",
        "action": "block",
        "reason": "No force pushes.",
    })
}

fn pattern_rule() -> Value {
    json!({
        "match": "rm -rf /",
        "action": "ask",
        "reason": "Never wipe the disk.",
    })
}

fn key_of(home: &Path, reason: &str) -> String {
    let rule = marks::machine_rules(home)
        .into_iter()
        .find(|r| r.reason.as_deref() == Some(reason))
        .expect("the rule is in machine.toml");
    marks::rule_key(&rule)
}

fn answer(home: &Path, key: &str, answer: FleetAnswer) -> Result<marks::MarkOutcome, Error> {
    let confirmed = PersonConfirmed::for_test(Action::FleetMark {
        content_key: key.to_owned(),
        answer,
    });
    marks::mark(home, &confirmed, NOW)
}

fn measure(home: &Path, reason: &str, calls: u64, share: f64) {
    let rule = marks::machine_rules(home)
        .into_iter()
        .find(|r| r.reason.as_deref() == Some(reason))
        .unwrap();
    let mut measured = guard::Measured::load(home);
    measured.rules.insert(
        guard::measure_key(&rule),
        guard::Measure {
            days: 30,
            calls,
            fires: 0,
            share,
            at: NOW,
        },
    );
    measured.save(home).unwrap();
}

fn lines(path: &Path) -> Vec<Value> {
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn with_reason(written: &[Value], reason: &str) -> Value {
    written
        .iter()
        .find(|l| l["body"]["reason"] == reason)
        .cloned()
        .unwrap_or_else(|| panic!("no line has the reason {reason}"))
}

fn envelopes(path: &Path) -> Vec<Envelope> {
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|l| Envelope::parse(l).unwrap())
        .collect()
}

fn apply_bundle(node: &Path, path: &Path) -> Vec<(u64, super::apply::Reason)> {
    apply_at(node, CopySource::Local, Mode::Keep, envelopes(path), NOW)
        .unwrap()
        .rejected
        .into_iter()
        .map(|(seq, reason)| (seq.get(), reason))
        .collect()
}

fn refusal(result: Result<marks::MarkOutcome, Error>) -> String {
    match result {
        Err(Error::Refused(why)) => why,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn the_first_mark_creates_a_private_marks_file_with_a_fleet_id() {
    let home = home();
    add_rule(home.path(), force_push());
    let key = key_of(home.path(), "No force pushes.");
    assert!(!marks::is_primary(home.path()));
    assert!(Marks::load(home.path()).unwrap().is_none());

    let first = answer(home.path(), &key, FleetAnswer::Fleet).unwrap();
    assert!(first.minted_fleet);
    assert!(marks::is_primary(home.path()));
    let fleet = paths(home.path());
    assert_eq!(perms::mode(&fleet.marks).unwrap() & 0o077, 0);
    assert_eq!(perms::mode(&fleet.root).unwrap() & 0o077, 0);
    let held = Marks::load(home.path()).unwrap().unwrap();
    assert_eq!(held.fleet_id, first.fleet_id);
    assert_ne!(held.fleet_id, held.author_id);
    let mark = &held.marks[&key];
    assert_eq!(mark.answer, Answer::Fleet);
    assert_eq!((mark.version, mark.bundled.clone()), (1, None));

    add_rule(home.path(), pattern_rule());
    let second_key = key_of(home.path(), "Never wipe the disk.");
    let second = answer(home.path(), &second_key, FleetAnswer::ThisMachine).unwrap();
    assert!(!second.minted_fleet);
    assert_eq!(second.fleet_id, first.fleet_id);
    let held = Marks::load(home.path()).unwrap().unwrap();
    assert_eq!(held.marks[&second_key].answer, Answer::ThisMachine);
    assert_ne!(held.marks[&second_key].rule_id, held.marks[&key].rule_id);
    let logged = crate::person_log::read(home.path());
    assert_eq!(logged.len(), 2);
}

#[test]
fn an_undecided_mark_is_a_no_op_without_the_file_and_never_overwrites_an_answer() {
    let home = home();
    marks::record_undecided(home.path(), "lesson:01J000000000000000000000A1", NOW).unwrap();
    assert!(!paths(home.path()).root.exists());

    add_rule(home.path(), force_push());
    let key = key_of(home.path(), "No force pushes.");
    answer(home.path(), &key, FleetAnswer::ThisMachine).unwrap();
    let before = Marks::load(home.path()).unwrap().unwrap();
    marks::record_undecided(home.path(), &key, NOW + Duration::days(1)).unwrap();
    assert_eq!(Marks::load(home.path()).unwrap().unwrap(), before);

    marks::record_undecided(home.path(), "lesson:01J000000000000000000000A1", NOW).unwrap();
    let after = Marks::load(home.path()).unwrap().unwrap();
    let new = &after.marks["lesson:01J000000000000000000000A1"];
    assert_eq!(new.answer, Answer::Undecided);
    assert_eq!(new.kept_at.get(), NOW);
    assert_eq!(after.marks[&key], before.marks[&key]);
}

#[test]
fn a_rule_with_a_folder_a_pattern_off_the_menu_or_a_secret_is_refused_for_the_fleet() {
    let home = home();
    let mut folder = force_push();
    folder["repo"] = json!(["/Users/someone/shop"]);
    folder["reason"] = json!("Folder rule.");
    let mut tilde = force_push();
    tilde["repo"] = json!(["~/shop"]);
    tilde["reason"] = json!("Tilde rule.");
    let mut leaky = force_push();
    leaky["reason"] = json!(format!("Use {}{}", "AKIA", "IOSFODNN7EXAMPLE"));
    let mut leaky_args = force_push();
    leaky_args["reason"] = json!("Args rule.");
    leaky_args["args"] = json!(format!("push {}{}", "AKIA", "IOSFODNN7EXAMPLE"));
    let by_kind = json!({"kind": "remote-script", "action": "ask", "reason": "Kind rule."});
    let by_path = json!({"path": "**/.env", "action": "block", "reason": "Path rule."});
    let mut long = force_push();
    long["reason"] = json!("x".repeat(121));
    let mut none = force_push();
    none.as_object_mut().unwrap().remove("reason");
    for spec in [
        &folder,
        &tilde,
        &leaky,
        &leaky_args,
        &by_kind,
        &by_path,
        &long,
        &none,
    ] {
        add_rule(home.path(), spec.clone());
    }
    let rules = marks::machine_rules(home.path());
    assert_eq!(rules.len(), 8);
    for rule in &rules {
        let why = refusal(answer(
            home.path(),
            &marks::rule_key(rule),
            FleetAnswer::Fleet,
        ));
        assert!(why.contains("cannot go to the fleet"), "{why}");
    }
    assert!(!marks::is_primary(home.path()), "a refusal marks nothing");

    let why = refusal(answer(
        home.path(),
        &key_of(home.path(), "Folder rule."),
        FleetAnswer::Fleet,
    ));
    assert!(why.contains("folder") && why.contains("remote"), "{why}");
    let why = refusal(answer(
        home.path(),
        &key_of(home.path(), "Tilde rule."),
        FleetAnswer::Fleet,
    ));
    assert!(why.contains("folder"), "{why}");
    let why = refusal(answer(
        home.path(),
        &key_of(home.path(), "Args rule."),
        FleetAnswer::Fleet,
    ));
    assert!(why.contains("redaction"), "{why}");
    let why = refusal(answer(
        home.path(),
        &key_of(home.path(), "Kind rule."),
        FleetAnswer::Fleet,
    ));
    assert!(why.contains("built-in kind"), "{why}");
    let why = refusal(answer(
        home.path(),
        &key_of(home.path(), "Path rule."),
        FleetAnswer::Fleet,
    ));
    assert!(why.contains("file path"), "{why}");
    let why = refusal(answer(
        home.path(),
        &key_of(home.path(), &"x".repeat(121)),
        FleetAnswer::Fleet,
    ));
    assert!(why.contains("reason is too long"), "{why}");

    for rule in &rules {
        answer(
            home.path(),
            &marks::rule_key(rule),
            FleetAnswer::ThisMachine,
        )
        .unwrap();
    }
    let held = Marks::load(home.path()).unwrap().unwrap();
    assert_eq!(held.marks.len(), 8);
    assert!(held.marks.values().all(|m| m.answer == Answer::ThisMachine));
}

#[test]
fn an_allow_entry_an_unknown_key_and_a_missing_rule_cannot_be_marked() {
    let home = home();
    let why = refusal(answer(
        home.path(),
        "allow:host:paste.example",
        FleetAnswer::Fleet,
    ));
    assert!(why.contains("[allow]"), "{why}");
    let why = refusal(answer(
        home.path(),
        "allow:host:paste.example",
        FleetAnswer::ThisMachine,
    ));
    assert!(why.contains("[allow]"), "{why}");
    let why = refusal(answer(home.path(), "banana", FleetAnswer::Fleet));
    assert!(why.contains("not a rule or lesson key"), "{why}");
    let why = refusal(answer(home.path(), "rule:00", FleetAnswer::Fleet));
    assert!(why.contains("no rule"), "{why}");
    assert!(!marks::is_primary(home.path()));
}

#[test]
fn the_key_of_a_rule_does_not_depend_on_its_layer_or_action() {
    let rule = guard::machine_rule_from(
        toml::from_str(
            r#"command = ["git"]
action = "block"
reason = "No force pushes.""#,
        )
        .unwrap(),
        "machine",
    )
    .unwrap();
    let moved = guard::Rule {
        layer: "workspace".into(),
        action: guard::Action::Warn,
        ..rule.clone()
    };
    assert_eq!(guard::content_key(&rule), guard::content_key(&moved));
    assert_ne!(guard::measure_key(&rule), guard::measure_key(&moved));
    let other = guard::Rule {
        reason: Some("Another.".into()),
        ..rule.clone()
    };
    assert_ne!(guard::content_key(&rule), guard::content_key(&other));
}

#[test]
fn a_bundle_is_refused_when_nothing_was_ever_marked() {
    let home = home();
    let out = home.path().join("fleet.jsonl");
    let why = bundle::write_at(home.path(), &out, NOW)
        .unwrap_err()
        .to_string();
    assert!(why.contains("cyber fleet mark"), "{why}");
    assert!(!out.exists());
}

fn marked_home() -> (tempfile::TempDir, String, String) {
    let home = home();
    add_rule(home.path(), force_push());
    add_rule(home.path(), pattern_rule());
    measure(home.path(), "No force pushes.", 5000, 0.001);
    measure(home.path(), "Never wipe the disk.", 5000, 0.0);
    let first = key_of(home.path(), "No force pushes.");
    let second = key_of(home.path(), "Never wipe the disk.");
    answer(home.path(), &first, FleetAnswer::Fleet).unwrap();
    answer(home.path(), &second, FleetAnswer::Fleet).unwrap();
    (home, first, second)
}

fn keep_lesson(home: &Path, text: &str) -> ulid::Ulid {
    let id = ulid::Ulid::generate();
    let lesson: crate::lessons::Lesson = serde_json::from_value(json!({
        "id": id.to_string(),
        "kind": "correction",
        "key": "k",
        "title": "Use pnpm",
        "rule": text,
        "target": null,
        "evidence": [],
        "seen": {"sessions": 3, "profiles": [], "first": "2026-11-10T10:00:00Z", "last": "2026-11-10T10:00:00Z"},
        "status": "kept",
        "closed_sessions": 0,
        "created": "2026-11-10T10:00:00Z",
        "updated": "2026-11-10T10:00:00Z",
        "scope": "machine"
    }))
    .unwrap();
    lesson.save(home).unwrap();
    id
}

#[test]
fn a_bundle_round_trips_through_apply_with_no_rejection() {
    let (home, first, second) = marked_home();
    let lesson = keep_lesson(home.path(), "Use pnpm, never npm.");
    answer(home.path(), &marks::lesson_key(lesson), FleetAnswer::Fleet).unwrap();
    let out = home.path().join("fleet.jsonl");
    let summary = bundle::write_at(home.path(), &out, NOW).unwrap();
    assert_eq!((summary.rules, summary.lessons), (2, 1));
    assert!(
        summary.skipped.is_empty() && summary.at_warn.is_empty(),
        "{summary:?}"
    );

    let held = Marks::load(home.path()).unwrap().unwrap();
    let written = lines(&out);
    assert_eq!(written.len(), 3);
    for (n, line) in written.iter().enumerate() {
        assert_eq!(line["seq"], n as u64 + 1);
        assert_eq!(line["org_id"], held.fleet_id.as_str());
        assert_eq!(
            line["author"],
            json!({"kind": "person", "id": held.author_id.as_str()})
        );
        assert_eq!(line["version"], 1);
        assert!(line["base_version"].is_null());
        assert_eq!(line["deleted"], false);
    }
    let force = with_reason(&written, "No force pushes.");
    let wipe = with_reason(&written, "Never wipe the disk.");
    assert_eq!(force["id"], held.marks[&first].rule_id.as_str());
    assert_eq!(wipe["id"], held.marks[&second].rule_id.as_str());
    assert_eq!(
        written[2]["id"],
        held.marks[&marks::lesson_key(lesson)].rule_id.as_str()
    );
    assert_eq!(force["kind"], "fleet-rule");
    assert_eq!(force["body"]["action"], "block");
    assert_eq!(force["body"]["command"], json!(["git"]));
    assert_eq!(force["body"]["measured"]["calls"], 5000);
    assert_eq!(wipe["body"]["match"], "rm -rf /");
    assert_eq!(written[2]["kind"], "fleet-lesson");
    assert_eq!(written[2]["body"]["text"], "Use pnpm, never npm.");

    let node = tempfile::tempdir().unwrap();
    assert_eq!(apply_bundle(node.path(), &out), vec![]);
    let copy = Set::from_manifest(&read_copy(node.path(), CopySource::Local).unwrap().unwrap());
    assert_eq!(copy.len(), 3);
}

#[test]
fn a_rule_under_two_hundred_calls_is_bundled_at_warn() {
    let (home, _, _) = marked_home();
    measure(home.path(), "No force pushes.", 199, 0.0);
    let out = home.path().join("fleet.jsonl");
    let summary = bundle::write_at(home.path(), &out, NOW).unwrap();
    assert_eq!(summary.rules, 2);
    assert_eq!(summary.at_warn.len(), 1);
    assert!(
        summary.at_warn[0].contains("command git"),
        "{:?}",
        summary.at_warn
    );
    let written = lines(&out);
    let force = with_reason(&written, "No force pushes.");
    assert_eq!(force["body"]["action"], "warn");
    assert_eq!(force["body"]["measured"]["calls"], 199);
    assert_eq!(
        with_reason(&written, "Never wipe the disk.")["body"]["action"],
        "ask"
    );
    let node = tempfile::tempdir().unwrap();
    assert_eq!(apply_bundle(node.path(), &out), vec![]);
}

#[test]
fn a_rule_with_no_measurement_is_bundled_at_warn_with_zero_calls() {
    let home = home();
    add_rule(home.path(), force_push());
    let key = key_of(home.path(), "No force pushes.");
    answer(home.path(), &key, FleetAnswer::Fleet).unwrap();
    let out = home.path().join("fleet.jsonl");
    let summary = bundle::write_at(home.path(), &out, NOW).unwrap();
    assert_eq!((summary.rules, summary.at_warn.len()), (1, 1));
    let written = lines(&out);
    assert_eq!(written[0]["body"]["action"], "warn");
    assert_eq!(
        written[0]["body"]["measured"],
        json!({"calls": 0, "share": 0.0, "days": 30})
    );
}

#[test]
fn a_rule_over_the_written_bar_is_left_out_and_reported() {
    let (home, _, _) = marked_home();
    measure(home.path(), "No force pushes.", 600, 0.2);
    let out = home.path().join("fleet.jsonl");
    let summary = bundle::write_at(home.path(), &out, NOW).unwrap();
    assert_eq!(summary.rules, 1);
    assert_eq!(summary.skipped.len(), 1);
    assert!(
        summary.skipped[0].1.contains("20.0%"),
        "{:?}",
        summary.skipped
    );
    let written = lines(&out);
    assert_eq!(written.len(), 1);
    assert_eq!(written[0]["body"]["match"], "rm -rf /");
    assert_eq!(written[0]["seq"], 1);
}

#[test]
fn a_body_change_bumps_the_version_and_a_second_apply_takes_it() {
    let (home, first, _) = marked_home();
    measure(home.path(), "No force pushes.", 100, 0.0);
    let out = home.path().join("one.jsonl");
    bundle::write_at(home.path(), &out, NOW).unwrap();
    let force_line = |path: &Path| with_reason(&lines(path), "No force pushes.");
    assert_eq!(force_line(&out)["body"]["action"], "warn");
    let node = tempfile::tempdir().unwrap();
    assert_eq!(apply_bundle(node.path(), &out), vec![]);
    let id = force_line(&out)["id"].as_str().unwrap().to_owned();
    let held = |node: &Path| {
        let copy = read_copy(node, CopySource::Local).unwrap().unwrap();
        let entry = copy
            .entries
            .iter()
            .find(|e| e.record.id().as_str() == id)
            .unwrap();
        (
            entry.record.version().get(),
            entry.record.to_value()["body"]["action"].clone(),
        )
    };
    assert_eq!(held(node.path()), (1, json!("warn")));

    let again = home.path().join("again.jsonl");
    bundle::write_at(home.path(), &again, NOW + Duration::hours(1)).unwrap();
    assert_eq!(force_line(&again)["version"], 1);
    assert_eq!(
        Marks::load(home.path()).unwrap().unwrap().marks[&first].version,
        1
    );

    measure(home.path(), "No force pushes.", 900, 0.001);
    let two = home.path().join("two.jsonl");
    bundle::write_at(home.path(), &two, NOW + Duration::hours(2)).unwrap();
    let rule = force_line(&two);
    assert_eq!(rule["version"], 2);
    assert_eq!(rule["base_version"], 1);
    assert_eq!(rule["body"]["action"], "block");
    assert_eq!(
        with_reason(&lines(&two), "Never wipe the disk.")["version"],
        1
    );
    let saved = Marks::load(home.path()).unwrap().unwrap();
    assert_eq!(saved.marks[&first].version, 2);
    assert!(saved.marks[&first].bundled.is_some());

    assert_eq!(apply_bundle(node.path(), &two), vec![]);
    assert_eq!(held(node.path()), (2, json!("block")));
}

#[test]
fn a_lesson_whose_text_changed_bumps_its_version() {
    let home = home();
    let lesson = keep_lesson(home.path(), "Use pnpm, never npm.");
    answer(home.path(), &marks::lesson_key(lesson), FleetAnswer::Fleet).unwrap();
    let one = home.path().join("one.jsonl");
    bundle::write_at(home.path(), &one, NOW).unwrap();
    assert_eq!(lines(&one)[0]["version"], 1);
    let mut changed = crate::lessons::get(home.path(), lesson).unwrap();
    changed.rule = "Use pnpm only.".to_owned();
    changed.save(home.path()).unwrap();
    let two = home.path().join("two.jsonl");
    bundle::write_at(home.path(), &two, NOW).unwrap();
    let line = &lines(&two)[0];
    assert_eq!(
        (line["version"].clone(), line["body"]["text"].clone()),
        (json!(2), json!("Use pnpm only."))
    );
}

#[test]
fn a_marked_rule_that_is_gone_is_left_out_and_reported() {
    let (home, first, _) = marked_home();
    let gone = marks::machine_rules(home.path())
        .into_iter()
        .find(|r| marks::rule_key(r) == first)
        .unwrap();
    let kept: String = fs::read_to_string(guard::machine_path(home.path()))
        .unwrap()
        .split("\n\n")
        .filter(|block| !block.contains(gone.reason.as_deref().unwrap()))
        .collect::<Vec<_>>()
        .join("\n\n");
    fs::write(guard::machine_path(home.path()), kept).unwrap();
    let missing = keep_lesson(home.path(), "Gone soon.");
    answer(home.path(), &marks::lesson_key(missing), FleetAnswer::Fleet).unwrap();
    fs::remove_dir_all(crate::lessons::dir(home.path())).unwrap();
    let out = home.path().join("fleet.jsonl");
    let summary = bundle::write_at(home.path(), &out, NOW).unwrap();
    assert_eq!(summary.rules, 1);
    assert_eq!(summary.lessons, 0);
    let mut keys: Vec<&str> = summary.skipped.iter().map(|(k, _)| k.as_str()).collect();
    keys.sort();
    let lesson_key = marks::lesson_key(missing);
    assert_eq!(keys, [lesson_key.as_str(), first.as_str()]);
    assert!(summary
        .skipped
        .iter()
        .any(|(k, why)| *k == first && why.contains("no longer in machine.toml")));
    assert_eq!(lines(&out).len(), 1);
}

#[test]
fn a_mark_that_no_longer_passes_the_refusals_is_left_out_at_bundle_time() {
    let home = home();
    let mut folder = force_push();
    folder["repo"] = json!(["/Users/someone/shop"]);
    add_rule(home.path(), folder);
    let key = key_of(home.path(), "No force pushes.");
    answer(home.path(), &key, FleetAnswer::ThisMachine).unwrap();
    let mut held = Marks::load(home.path()).unwrap().unwrap();
    held.marks.get_mut(&key).unwrap().answer = Answer::Fleet;
    held.save(home.path()).unwrap();
    let out = home.path().join("fleet.jsonl");
    let summary = bundle::write_at(home.path(), &out, NOW).unwrap();
    assert_eq!(summary.rules, 0);
    assert!(
        summary.skipped[0].1.contains("folder"),
        "{:?}",
        summary.skipped
    );
    assert!(lines(&out).is_empty());
}

#[test]
fn undecided_and_this_machine_marks_stay_out_of_the_bundle() {
    let (home, first, _) = marked_home();
    answer(home.path(), &first, FleetAnswer::ThisMachine).unwrap();
    marks::record_undecided(home.path(), "lesson:01J000000000000000000000A1", NOW).unwrap();
    let out = home.path().join("fleet.jsonl");
    let summary = bundle::write_at(home.path(), &out, NOW).unwrap();
    assert_eq!((summary.rules, summary.lessons), (1, 0));
    assert!(summary.skipped.is_empty());
}

fn transcript(dir: &Path, id: &str, entrypoint: &str) -> std::path::PathBuf {
    let path = dir.join(format!("{id}.jsonl"));
    fs::write(
        &path,
        format!(
            "{{\"cwd\":\"/work/shop\",\"sessionId\":\"{id}\",\"entrypoint\":\"{entrypoint}\"}}\n"
        ),
    )
    .unwrap();
    path
}

fn session(
    s: &crate::dream::tests::Setup,
    dir: &Path,
    id: &str,
    entrypoint: &str,
    commands: &[&str],
) {
    use crate::adapters::{RawTurn, Role};
    use crate::index::{SessionSource, Turn};
    let start = OffsetDateTime::now_utc() - Duration::hours(2);
    let turns: Vec<Turn> = commands
        .iter()
        .enumerate()
        .map(|(k, command)| {
            Turn::from_raw(RawTurn {
                ordinal: k as u32,
                role: Role::Tool,
                ts: start + Duration::minutes(k as i64),
                tool_name: Some("Bash".to_owned()),
                text: format!("Bash {}", json!({ "command": command })),
            })
        })
        .collect();
    let path = transcript(dir, id, entrypoint);
    s.index()
        .replace_session(
            &SessionSource {
                id,
                tool: crate::records::Tool::ClaudeCode,
                transcript_path: &path,
                file_hash: id,
            },
            &turns,
        )
        .unwrap();
}

#[test]
fn pending_lists_unattended_matches_first_then_the_oldest() {
    let s = crate::dream::tests::Setup::new();
    let home = s.home.path();
    let sessions = tempfile::tempdir().unwrap();
    add_rule(home, force_push());
    add_rule(home, pattern_rule());
    add_rule(
        home,
        json!({"command": ["npm"], "args": "publish", "action": "ask", "reason": "No publishing."}),
    );
    add_rule(
        home,
        json!({"command": ["rm"], "args": "-rf", "action": "ask", "reason": "No rm."}),
    );
    session(
        &s,
        sessions.path(),
        "auto",
        "sdk-cli",
        &["git push --force origin main", "git push --force"],
    );
    session(&s, sessions.path(), "person", "cli", &["npm publish"]);

    let force = key_of(home, "No force pushes.");
    let wipe = key_of(home, "Never wipe the disk.");
    let publish = key_of(home, "No publishing.");
    let rm = key_of(home, "No rm.");
    let lesson = keep_lesson(home, "Use pnpm.");
    let lesson_key = marks::lesson_key(lesson);
    let seed = Marks::minted();
    seed.save(home).unwrap();
    for (key, days) in [
        (&wipe, 10),
        (&force, 2),
        (&lesson_key, 20),
        (&publish, 5),
        (&rm, 7),
    ] {
        marks::record_undecided(home, key, NOW - Duration::days(days)).unwrap();
    }
    answer(home, &rm, FleetAnswer::Fleet).unwrap();

    let index = s.index();
    let waiting = pending::pending_at(home, &index, NOW).unwrap();
    let order: Vec<(&str, u64, Option<u64>)> = waiting
        .iter()
        .map(|p| (p.content_key.as_str(), p.days_waited, p.unattended_matches))
        .collect();
    assert_eq!(
        order,
        [
            (force.as_str(), 2, Some(2)),
            (lesson_key.as_str(), 20, None),
            (wipe.as_str(), 10, Some(0)),
            (publish.as_str(), 5, Some(0)),
        ]
    );
    assert!(
        waiting[1].label.starts_with("lesson "),
        "{}",
        waiting[1].label
    );
}

#[test]
fn pending_is_empty_without_marks() {
    let s = crate::dream::tests::Setup::new();
    let index = s.index();
    assert!(pending::pending_at(s.home.path(), &index, NOW)
        .unwrap()
        .is_empty());
}

fn live_ids(node: &Path) -> Vec<String> {
    let copy = Set::from_manifest(&read_copy(node, CopySource::Local).unwrap().unwrap());
    copy.live().map(|r| r.id().as_str().to_owned()).collect()
}

fn strip_time(mut written: Vec<Value>) -> Vec<Value> {
    for line in &mut written {
        line.as_object_mut().unwrap().remove("written_at");
    }
    written
}

#[test]
fn an_unmarked_rule_goes_out_deleted_and_only_a_replace_removes_it_from_a_node() {
    let (home, first, second) = marked_home();
    let one = home.path().join("one.jsonl");
    bundle::write_at(home.path(), &one, NOW).unwrap();
    let node = tempfile::tempdir().unwrap();
    assert_eq!(apply_bundle(node.path(), &one), vec![]);
    let id = with_reason(&lines(&one), "No force pushes.")["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(live_ids(node.path()).contains(&id));

    answer(home.path(), &first, FleetAnswer::ThisMachine).unwrap();
    let two = home.path().join("two.jsonl");
    let summary = bundle::write_at(home.path(), &two, NOW + Duration::hours(1)).unwrap();
    assert_eq!(summary.removed, std::slice::from_ref(&first));
    assert_eq!(summary.rules, 1);
    let written = lines(&two);
    assert_eq!(written.len(), 2);
    let gone = with_reason(&written, "No force pushes.");
    assert_eq!(gone["id"], id.as_str());
    assert_eq!(gone["kind"], "fleet-rule");
    assert_eq!(gone["deleted"], true);
    assert_eq!(gone["version"], 2);
    assert_eq!(gone["base_version"], 1);
    assert_eq!(gone["body"]["command"], json!(["git"]));
    let kept = with_reason(&written, "Never wipe the disk.");
    assert_eq!(
        (kept["version"].clone(), kept["deleted"].clone()),
        (json!(1), json!(false))
    );
    assert_eq!(
        Marks::load(home.path()).unwrap().unwrap().marks[&second].version,
        1
    );

    let gone_seq = gone["seq"].as_u64().unwrap();
    assert_eq!(
        apply_bundle(node.path(), &two),
        vec![(gone_seq, super::apply::Reason::UnsignedLoosening)]
    );
    assert!(live_ids(node.path()).contains(&id));

    let replaced = apply_at(
        node.path(),
        CopySource::Local,
        Mode::Replace,
        envelopes(&two),
        NOW,
    )
    .unwrap();
    assert!(replaced.rejected.is_empty());
    assert!(!live_ids(node.path()).contains(&id));
    assert_eq!(live_ids(node.path()).len(), 1);

    let fresh = tempfile::tempdir().unwrap();
    assert_eq!(apply_bundle(fresh.path(), &two), vec![]);
    assert!(!live_ids(fresh.path()).contains(&id));
}

#[test]
fn an_edited_rule_has_a_new_key_and_the_old_record_goes_out_deleted() {
    let (home, first, _) = marked_home();
    let one = home.path().join("one.jsonl");
    bundle::write_at(home.path(), &one, NOW).unwrap();
    let old_id = with_reason(&lines(&one), "No force pushes.")["id"].clone();

    let text = fs::read_to_string(guard::machine_path(home.path())).unwrap();
    fs::write(
        guard::machine_path(home.path()),
        text.replace("No force pushes.", "No forced pushes."),
    )
    .unwrap();
    let two = home.path().join("two.jsonl");
    let summary = bundle::write_at(home.path(), &two, NOW).unwrap();
    assert_eq!(summary.removed, std::slice::from_ref(&first));
    assert!(summary.skipped.iter().any(|(k, _)| *k == first));
    let written = lines(&two);
    let gone = with_reason(&written, "No force pushes.");
    assert_eq!(gone["id"], old_id);
    assert_eq!(
        (gone["deleted"].clone(), gone["version"].clone()),
        (json!(true), json!(2))
    );
    assert!(written
        .iter()
        .all(|l| l["body"]["reason"] != "No forced pushes."));

    let again = home.path().join("again.jsonl");
    let summary = bundle::write_at(home.path(), &again, NOW).unwrap();
    assert!(summary.removed.is_empty());
    assert_eq!(strip_time(lines(&again)), strip_time(written));
}

#[test]
fn a_deleted_item_marked_for_the_fleet_again_goes_out_live_at_the_next_version() {
    let (home, first, _) = marked_home();
    let one = home.path().join("one.jsonl");
    bundle::write_at(home.path(), &one, NOW).unwrap();
    let node = tempfile::tempdir().unwrap();
    assert_eq!(apply_bundle(node.path(), &one), vec![]);
    answer(home.path(), &first, FleetAnswer::ThisMachine).unwrap();
    let two = home.path().join("two.jsonl");
    bundle::write_at(home.path(), &two, NOW).unwrap();
    answer(home.path(), &first, FleetAnswer::Fleet).unwrap();
    let three = home.path().join("three.jsonl");
    let summary = bundle::write_at(home.path(), &three, NOW).unwrap();
    assert!(summary.removed.is_empty());
    assert_eq!(summary.rules, 2);
    let line = with_reason(&lines(&three), "No force pushes.");
    assert_eq!(
        (
            line["deleted"].clone(),
            line["version"].clone(),
            line["base_version"].clone()
        ),
        (json!(false), json!(3), json!(2))
    );
    let marks = Marks::load(home.path()).unwrap().unwrap();
    assert!(!marks.marks[&first].bundled.as_ref().unwrap().deleted);
    assert_eq!(apply_bundle(node.path(), &three), vec![]);
}

#[test]
fn bundling_twice_with_nothing_changed_gives_the_same_records() {
    let (home, first, _) = marked_home();
    let lesson = keep_lesson(home.path(), "Use pnpm, never npm.");
    answer(home.path(), &marks::lesson_key(lesson), FleetAnswer::Fleet).unwrap();
    let one = home.path().join("one.jsonl");
    bundle::write_at(home.path(), &one, NOW).unwrap();
    answer(home.path(), &first, FleetAnswer::ThisMachine).unwrap();
    let two = home.path().join("two.jsonl");
    bundle::write_at(home.path(), &two, NOW + Duration::hours(1)).unwrap();
    let three = home.path().join("three.jsonl");
    let summary = bundle::write_at(home.path(), &three, NOW + Duration::hours(2)).unwrap();
    assert!(summary.removed.is_empty());
    assert_eq!(strip_time(lines(&two)), strip_time(lines(&three)));
    assert_eq!(lines(&three).len(), 3);
}

#[test]
fn an_id_resolves_from_a_short_form_a_prefix_or_the_whole_key_and_unknown_ones_name_the_lists() {
    let home = home();
    add_rule(home.path(), force_push());
    add_rule(home.path(), pattern_rule());
    let key = key_of(home.path(), "No force pushes.");
    let short = marks::short_id(&key);
    assert!(short.len() < key.len());
    assert_eq!(marks::resolve(home.path(), &short).unwrap(), key);
    assert_eq!(marks::resolve(home.path(), &key).unwrap(), key);
    let bare = short.strip_prefix(marks::RULE_PREFIX).unwrap();
    assert_eq!(marks::resolve(home.path(), bare).unwrap(), key);
    assert_eq!(
        marks::resolve(home.path(), &format!(" {short}\n")).unwrap(),
        key
    );

    for unknown in [
        "rule:ffffffffffff",
        "nope",
        "abc",
        "lesson:01J000000000000000000000A1",
    ] {
        let why = refusal_of(marks::resolve(home.path(), unknown));
        assert!(
            why.contains("cyber fleet rules pending") && why.contains("cyber lessons"),
            "{why}"
        );
    }
    let why = refusal_of(marks::resolve(home.path(), "allow:abcdef"));
    assert!(why.contains("[allow]"), "{why}");
}

fn refusal_of(result: crate::error::Result<String>) -> String {
    match result {
        Err(Error::Refused(why)) => why,
        other => panic!("expected a refusal, got {other:?}"),
    }
}
