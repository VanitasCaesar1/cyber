use serde_json::{json, Value};
use time::macros::datetime;
use time::OffsetDateTime;

use super::apply::{
    apply, apply_at, apply_with, manifest_path, read_copy, CopySource, Mode, Reason,
};
use super::loosening::{classify, Class, LooseningKind};
use super::records::{Envelope, FleetKind};
use super::{paths, unattended, Node, Set};
use crate::error::Error;
use crate::org::common::{Count, HttpsUrl, Time, Ulid};
use crate::org::record::AnyRecord;

const ORG: &str = "01J000000000000000000000A1";
const NOW: OffsetDateTime = datetime!(2026-12-12 09:00 UTC);

fn id(n: u32) -> String {
    format!("01J{n:023}")
}

fn ulid(n: u32) -> Ulid {
    Ulid::try_from(id(n)).unwrap()
}

fn count(n: u64) -> Count {
    Count::new(n).unwrap()
}

fn envelope(kind: &str, record: u32, seq: u64, version: u64, body: Value) -> Envelope {
    serde_json::from_value(json!({
        "protocol": "CYBER_V1",
        "id": id(record),
        "org_id": ORG,
        "kind": kind,
        "seq": seq,
        "version": version,
        "base_version": if version > 1 { json!(version - 1) } else { Value::Null },
        "written_at": "2026-12-12T09:00:00.000Z",
        "cyber_version": "1.0.0",
        "min_cyber_version": "1.0.0",
        "author": {"kind": "person", "id": id(1)},
        "deleted": false,
        "body": body,
    }))
    .unwrap()
}

fn rule_body(rule: u32, action: &str, pattern: &str) -> Value {
    json!({
        "rule_id": id(rule),
        "action": action,
        "match": pattern,
        "reason": "Stopped fleet-wide.",
        "measured": {"calls": 12, "share": 0.5, "days": 30},
    })
}

fn rule(record: u32, seq: u64, version: u64, action: &str, pattern: &str) -> Envelope {
    envelope(
        "fleet-rule",
        record,
        seq,
        version,
        rule_body(record, action, pattern),
    )
}

fn rule_with(record: u32, seq: u64, version: u64, change: impl FnOnce(&mut Value)) -> Envelope {
    let mut body = rule_body(record, "block", "git push --force");
    change(&mut body);
    envelope("fleet-rule", record, seq, version, body)
}

fn command_rule(record: u32, seq: u64, version: u64) -> Envelope {
    let body = json!({
        "rule_id": id(record),
        "action": "block",
        "command": ["git"],
        "args": "push",
        "unless": "--dry-run",
        "repo": ["github.com/example/shop"],
        "reason": "No pushes.",
        "measured": {"calls": 12, "share": 0.5, "days": 30},
    });
    envelope("fleet-rule", record, seq, version, body)
}

fn lesson(record: u32, seq: u64, version: u64, text: &str) -> Envelope {
    envelope(
        "fleet-lesson",
        record,
        seq,
        version,
        json!({"lesson_id": id(record), "text": text}),
    )
}

fn stop(record: u32, seq: u64, version: u64, target: Value, ends_at: Option<&str>) -> Envelope {
    let mut body = json!({"target": target, "reason": "Deploys are paused."});
    if let Some(end) = ends_at {
        body["ends_at"] = json!(end);
    }
    envelope("fleet-stop", record, seq, version, body)
}

fn settings(record: u32, seq: u64, version: u64, bound: u64, removal: u64, on: &str) -> Envelope {
    envelope(
        "fleet-settings",
        record,
        seq,
        version,
        json!({"bound_secs": bound, "removal_bound_secs": removal, "on_stale": on}),
    )
}

fn keyset(record: u32, seq: u64, version: u64, label: &str) -> Envelope {
    let key = |n: u32| {
        json!({
            "key_id": id(n),
            "public_key": format!("BA{}A", "A".repeat(84)),
            "alg": "ES256",
            "scope": "fleet",
            "label": label,
        })
    };
    envelope(
        "fleet-keyset",
        record,
        seq,
        version,
        json!({
            "keys": [key(50)],
            "recovery": {"public_key": format!("BI{}g", "A".repeat(84)), "alg": "ES256"},
            "signed_by": "recovery",
            "sig": "A".repeat(86),
        }),
    )
}

fn deleted(mut envelope: Envelope) -> Envelope {
    envelope.deleted = true;
    envelope
}

fn record(envelope: &Envelope) -> AnyRecord {
    envelope.into_record().unwrap()
}

fn set(envelopes: &[Envelope]) -> Set {
    let mut set = Set::default();
    for e in envelopes {
        set.insert(record(e));
    }
    set
}

fn class_of(copy: &[Envelope], new: Envelope) -> Class {
    classify(&set(copy), &record(&new))
}

fn loosening(kind: LooseningKind) -> Class {
    Class::Loosening(kind)
}

fn home() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn applied(
    home: &tempfile::TempDir,
    source: CopySource,
    records: Vec<Envelope>,
) -> Vec<(u64, Reason)> {
    apply_at(home.path(), source, Mode::Keep, records, NOW)
        .unwrap()
        .rejected
        .into_iter()
        .map(|(seq, reason)| (seq.get(), reason))
        .collect()
}

fn copy(home: &tempfile::TempDir, source: CopySource) -> Set {
    Set::from_manifest(&read_copy(home.path(), source).unwrap().unwrap())
}

fn held_version(home: &tempfile::TempDir, source: CopySource, record: u32) -> Option<u64> {
    copy(home, source)
        .get(&ulid(record))
        .map(|r| r.version().get())
}

#[test]
fn a_rule_deleted_is_a_loosening_only_when_the_copy_holds_it() {
    let held = rule(10, 1, 1, "block", "git push");
    let gone = deleted(rule(10, 2, 2, "block", "git push"));
    assert_eq!(
        class_of(std::slice::from_ref(&held), gone.clone()),
        loosening(LooseningKind::Deleted)
    );
    assert_eq!(class_of(&[], gone.clone()), Class::Tightening);
    assert_eq!(class_of(&[deleted(held)], gone), Class::Tightening);
}

#[test]
fn a_rule_added_or_added_back_is_a_tightening() {
    let held = rule(10, 1, 1, "block", "git push");
    assert_eq!(class_of(&[], held.clone()), Class::Tightening);
    let gone = deleted(rule(10, 2, 2, "block", "git push"));
    assert_eq!(
        class_of(&[gone], rule(10, 3, 3, "warn", "git push")),
        Class::Tightening
    );
}

#[test]
fn an_action_lowered_is_a_loosening_and_raised_a_tightening() {
    let held = |action: &str| vec![rule(10, 1, 1, action, "git push")];
    for (from, to) in [("block", "ask"), ("block", "warn"), ("ask", "warn")] {
        assert_eq!(
            class_of(&held(from), rule(10, 2, 2, to, "git push")),
            loosening(LooseningKind::ActionLowered),
            "{from} to {to}"
        );
    }
    for (from, to) in [
        ("warn", "ask"),
        ("warn", "block"),
        ("ask", "block"),
        ("ask", "ask"),
    ] {
        assert_eq!(
            class_of(&held(from), rule(10, 2, 2, to, "git push")),
            Class::Tightening,
            "{from} to {to}"
        );
    }
}

#[test]
fn an_edit_to_match_command_args_unless_or_repo_is_a_loosening() {
    let held = [command_rule(10, 1, 1)];
    let edits: [(&str, Value); 4] = [
        ("command", json!(["git", "gh"])),
        ("args", json!("push --force")),
        ("unless", json!("--dry-run --verbose")),
        ("repo", json!(["github.com/example/api"])),
    ];
    for (key, value) in edits {
        let mut body = command_rule(10, 2, 2).body;
        body[key] = value;
        let new = envelope("fleet-rule", 10, 2, 2, body);
        assert_eq!(
            class_of(&held, new),
            loosening(LooseningKind::RuleEdited),
            "{key}"
        );
    }
    let matched = [rule(10, 1, 1, "block", "git push")];
    assert_eq!(
        class_of(&matched, rule(10, 2, 2, "block", "git push --force")),
        loosening(LooseningKind::RuleEdited)
    );
}

#[test]
fn removing_an_optional_key_is_an_edit_and_an_edit_with_a_raised_action_is_still_a_loosening() {
    let held = [command_rule(10, 1, 1)];
    let mut body = command_rule(10, 2, 2).body;
    body.as_object_mut().unwrap().remove("unless");
    assert_eq!(
        class_of(&held, envelope("fleet-rule", 10, 2, 2, body)),
        loosening(LooseningKind::RuleEdited)
    );
    let warn = [rule(10, 1, 1, "warn", "git push")];
    assert_eq!(
        class_of(&warn, rule(10, 2, 2, "block", "git pull")),
        loosening(LooseningKind::RuleEdited)
    );
}

#[test]
fn a_new_reason_or_measurement_is_a_tightening() {
    let held = [rule(10, 1, 1, "block", "git push")];
    let new = rule_with(10, 2, 2, |b| {
        b["match"] = json!("git push");
        b["reason"] = json!("A longer reason.");
        b["measured"] = json!({"calls": 99, "share": 0.25, "days": 7});
    });
    assert_eq!(class_of(&held, new), Class::Tightening);
}

#[test]
fn a_stop_ended_earlier_lifted_or_retargeted_is_a_loosening() {
    let target = json!({"kind": "remote-script"});
    let held = [stop(
        20,
        1,
        1,
        target.clone(),
        Some("2026-12-12T11:00:00.000Z"),
    )];
    assert_eq!(
        class_of(
            &held,
            stop(20, 2, 2, target.clone(), Some("2026-12-12T10:00:00.000Z"))
        ),
        loosening(LooseningKind::StopEndsEarlier)
    );
    assert_eq!(
        class_of(
            &held,
            deleted(stop(
                20,
                2,
                2,
                target.clone(),
                Some("2026-12-12T11:00:00.000Z")
            ))
        ),
        loosening(LooseningKind::Deleted)
    );
    assert_eq!(
        class_of(
            &held,
            stop(
                20,
                2,
                2,
                json!({"kind": "credential-read"}),
                Some("2026-12-12T11:00:00.000Z")
            )
        ),
        loosening(LooseningKind::StopRetargeted)
    );
    let open = [stop(20, 1, 1, target.clone(), None)];
    assert_eq!(
        class_of(
            &open,
            stop(20, 2, 2, target, Some("2026-12-12T10:00:00.000Z"))
        ),
        loosening(LooseningKind::StopEndsEarlier)
    );
}

#[test]
fn a_stop_sent_extended_or_opened_is_a_tightening() {
    let target = json!({"rule_id": id(10)});
    let held = [stop(
        20,
        1,
        1,
        target.clone(),
        Some("2026-12-12T11:00:00.000Z"),
    )];
    assert_eq!(
        class_of(&[], stop(20, 1, 1, target.clone(), None)),
        Class::Tightening
    );
    for ends in [
        Some("2026-12-12T11:00:00.000Z"),
        Some("2026-12-12T12:00:00.000Z"),
        None,
    ] {
        assert_eq!(
            class_of(&held, stop(20, 2, 2, target.clone(), ends)),
            Class::Tightening
        );
    }
}

#[test]
fn a_raised_bound_is_a_loosening_and_a_lowered_one_a_tightening() {
    let held = [settings(30, 1, 1, 900, 86400, "matched")];
    assert_eq!(
        class_of(&held, settings(30, 2, 2, 901, 86400, "matched")),
        loosening(LooseningKind::BoundRaised)
    );
    assert_eq!(
        class_of(&held, settings(30, 2, 2, 60, 86400, "matched")),
        Class::Tightening
    );
    assert_eq!(
        class_of(&held, settings(30, 2, 2, 900, 86400, "matched")),
        Class::Tightening
    );
}

#[test]
fn a_raised_removal_bound_is_a_loosening() {
    let held = [settings(30, 1, 1, 900, 86400, "matched")];
    assert_eq!(
        class_of(&held, settings(30, 2, 2, 900, 86401, "matched")),
        loosening(LooseningKind::RemovalBoundRaised)
    );
    assert_eq!(
        class_of(&held, settings(30, 2, 2, 900, 3600, "matched")),
        Class::Tightening
    );
}

#[test]
fn on_stale_lowered_is_a_loosening_and_raised_a_tightening() {
    let all = [settings(30, 1, 1, 900, 86400, "all")];
    assert_eq!(
        class_of(&all, settings(30, 2, 2, 900, 86400, "matched")),
        loosening(LooseningKind::OnStaleLowered)
    );
    let matched = [settings(30, 1, 1, 900, 86400, "matched")];
    assert_eq!(
        class_of(&matched, settings(30, 2, 2, 900, 86400, "all")),
        Class::Tightening
    );
}

#[test]
fn settings_are_measured_against_the_defaults_when_the_copy_holds_none() {
    assert_eq!(
        class_of(&[], settings(30, 1, 1, 901, 86400, "matched")),
        loosening(LooseningKind::BoundRaised)
    );
    assert_eq!(
        class_of(&[], settings(30, 1, 1, 900, 86400, "matched")),
        Class::Tightening
    );
    assert_eq!(
        class_of(&[], settings(30, 1, 1, 600, 3600, "all")),
        Class::Tightening
    );
}

#[test]
fn settings_under_another_id_are_measured_against_every_settings_record_held() {
    let held = [settings(30, 1, 1, 300, 3600, "all")];
    assert_eq!(
        class_of(&held, settings(31, 2, 1, 900, 3600, "all")),
        loosening(LooseningKind::BoundRaised)
    );
    assert_eq!(
        class_of(&held, settings(31, 2, 1, 300, 3600, "matched")),
        loosening(LooseningKind::OnStaleLowered)
    );
    assert_eq!(
        class_of(&held, settings(31, 2, 1, 120, 3600, "all")),
        Class::Tightening
    );
}

#[test]
fn settings_deleted_are_a_loosening() {
    let held = [settings(30, 1, 1, 900, 86400, "matched")];
    assert_eq!(
        class_of(&held, deleted(settings(30, 2, 2, 900, 86400, "matched"))),
        loosening(LooseningKind::Deleted)
    );
}

#[test]
fn a_lesson_added_or_changed_is_a_loosening() {
    assert_eq!(
        class_of(&[], lesson(40, 1, 1, "Run the tests.")),
        loosening(LooseningKind::Lesson)
    );
    let held = [lesson(40, 1, 1, "Run the tests.")];
    assert_eq!(
        class_of(&held, lesson(40, 2, 2, "Run the tests twice.")),
        loosening(LooseningKind::Lesson)
    );
    assert_eq!(
        class_of(&held, lesson(41, 2, 1, "Run the tests.")),
        loosening(LooseningKind::Lesson)
    );
    assert_eq!(
        class_of(&held, deleted(lesson(40, 2, 2, "Run the tests."))),
        loosening(LooseningKind::Deleted)
    );
}

#[test]
fn a_lesson_that_did_not_change_is_a_tightening() {
    let held = [lesson(40, 1, 1, "Run the tests.")];
    assert_eq!(
        class_of(&held, lesson(40, 2, 2, "Run the tests.")),
        Class::Tightening
    );
}

#[test]
fn a_key_set_change_needs_its_own_signature() {
    assert_eq!(class_of(&[], keyset(50, 1, 1, "laptop")), Class::Tightening);
    let held = [keyset(50, 1, 1, "laptop")];
    assert_eq!(
        class_of(&held, keyset(50, 2, 2, "desktop")),
        loosening(LooseningKind::KeySet)
    );
    assert_eq!(
        class_of(&held, keyset(51, 2, 1, "desktop")),
        loosening(LooseningKind::KeySet)
    );
    assert_eq!(
        class_of(&held, keyset(50, 2, 2, "laptop")),
        Class::Tightening
    );
    assert_eq!(
        class_of(&held, deleted(keyset(50, 2, 2, "laptop"))),
        loosening(LooseningKind::Deleted)
    );
}

#[test]
fn a_record_that_is_not_a_fleet_record_is_a_loosening() {
    let text = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../contracts/org/fixtures/valid/record/rule/minimal.json"),
    )
    .unwrap();
    let rule: crate::org::record::Rule = crate::org::parse(&text).unwrap();
    assert_eq!(
        classify(&Set::default(), &AnyRecord::Rule(rule)),
        loosening(LooseningKind::Foreign)
    );
}

#[test]
fn a_fresh_copy_takes_every_record() {
    let home = home();
    let records = vec![
        rule(10, 1, 1, "block", "git push --force"),
        command_rule(11, 2, 1),
        stop(
            12,
            3,
            1,
            json!({"kind": "remote-script"}),
            Some("2026-12-12T10:00:00.000Z"),
        ),
        settings(13, 4, 1, 3600, 172800, "all"),
        keyset(14, 5, 1, "laptop"),
    ];
    let result = apply_at(home.path(), CopySource::Hub, Mode::Keep, records, NOW).unwrap();
    assert!(result.rejected.is_empty());
    assert_eq!(result.copy_seq, count(5));
    let copy = copy(&home, CopySource::Hub);
    assert_eq!(copy.len(), 5);
    for n in 10..=14 {
        assert_eq!(copy.get(&ulid(n)).unwrap().version(), count(1));
    }
    let manifest = read_copy(home.path(), CopySource::Hub).unwrap().unwrap();
    assert_eq!(manifest.seq, count(5));
    assert_eq!(manifest.stream.to_string(), format!("fleet:{ORG}"));
    assert!(!manifest_path(home.path(), CopySource::Local).exists());
}

#[test]
fn a_fresh_copy_takes_the_looser_values_of_the_current_set_but_not_a_hub_lesson() {
    let home = home();
    let records = vec![
        settings(13, 1, 1, 604800, 2592000, "matched"),
        deleted(rule(10, 2, 2, "block", "git push")),
        lesson(40, 3, 1, "Run the tests."),
    ];
    let rejected = applied(&home, CopySource::Hub, records);
    assert_eq!(rejected, vec![(3, Reason::UnsignedLoosening)]);
    let copy = copy(&home, CopySource::Hub);
    assert!(copy.get(&ulid(13)).is_some());
    assert!(copy.get(&ulid(40)).is_none());
}

#[test]
fn a_loosening_from_the_hub_is_held_and_the_stricter_copy_stays() {
    let home = home();
    applied(
        &home,
        CopySource::Hub,
        vec![rule(10, 1, 1, "block", "git push")],
    );
    let rejected = applied(
        &home,
        CopySource::Hub,
        vec![rule(10, 2, 2, "warn", "git push")],
    );
    assert_eq!(rejected, vec![(2, Reason::UnsignedLoosening)]);
    assert_eq!(held_version(&home, CopySource::Hub, 10), Some(1));
    let rejected = applied(
        &home,
        CopySource::Hub,
        vec![deleted(rule(10, 3, 3, "block", "git push"))],
    );
    assert_eq!(rejected, vec![(3, Reason::UnsignedLoosening)]);
    assert_eq!(held_version(&home, CopySource::Hub, 10), Some(1));
}

#[test]
fn a_tightening_from_the_hub_applies_unsigned() {
    let home = home();
    applied(
        &home,
        CopySource::Hub,
        vec![rule(10, 1, 1, "warn", "git push")],
    );
    let rejected = applied(
        &home,
        CopySource::Hub,
        vec![
            rule(10, 2, 2, "block", "git push"),
            rule(11, 3, 1, "warn", "rm -rf"),
            settings(13, 4, 1, 300, 86400, "all"),
        ],
    );
    assert!(rejected.is_empty());
    assert_eq!(held_version(&home, CopySource::Hub, 10), Some(2));
    assert_eq!(held_version(&home, CopySource::Hub, 11), Some(1));
}

#[test]
fn a_hub_lesson_and_a_key_set_change_are_held_on_a_copy_that_has_records() {
    let home = home();
    applied(&home, CopySource::Hub, vec![keyset(14, 1, 1, "laptop")]);
    let rejected = applied(
        &home,
        CopySource::Hub,
        vec![
            lesson(40, 2, 1, "Run the tests."),
            keyset(14, 3, 2, "desktop"),
        ],
    );
    assert_eq!(
        rejected,
        vec![
            (2, Reason::UnsignedLoosening),
            (3, Reason::UnsignedLoosening)
        ]
    );
    assert_eq!(held_version(&home, CopySource::Hub, 14), Some(1));
    assert_eq!(held_version(&home, CopySource::Hub, 40), None);
}

#[test]
fn records_after_a_rejected_one_still_apply() {
    let home = home();
    let mut unreadable = rule(10, 1, 1, "block", "git push");
    unreadable.body["surprise"] = json!(true);
    let mut too_new = rule(11, 2, 1, "block", "git push");
    too_new.min_cyber_version =
        crate::org::common::Version::try_from("99.0.0".to_string()).unwrap();
    let records = vec![
        unreadable,
        too_new,
        rule(12, 3, 1, "block", "(unclosed"),
        stop(13, 4, 1, json!({"kind": "remote-script"}), None),
        rule(14, 5, 1, "block", "git push"),
    ];
    let rejected = applied(&home, CopySource::Hub, records);
    assert_eq!(
        rejected,
        vec![
            (1, Reason::Unreadable),
            (2, Reason::TooNew),
            (3, Reason::Compile)
        ]
    );
    let copy = copy(&home, CopySource::Hub);
    assert!(copy.get(&ulid(13)).is_some());
    assert!(copy.get(&ulid(14)).is_some());
    assert_eq!(copy.len(), 2);
}

#[test]
fn a_record_whose_version_is_not_above_the_copys_is_ignored() {
    let home = home();
    applied(
        &home,
        CopySource::Hub,
        vec![rule(10, 1, 3, "block", "git push")],
    );
    let before = copy(&home, CopySource::Hub);
    for version in [1, 2, 3] {
        let rejected = applied(
            &home,
            CopySource::Hub,
            vec![rule(10, 2, version, "block", "git push --force")],
        );
        assert!(rejected.is_empty(), "version {version}");
        assert_eq!(copy(&home, CopySource::Hub), before);
    }
}

#[test]
fn an_old_version_is_ignored_even_if_it_is_too_new_or_unreadable() {
    let home = home();
    applied(
        &home,
        CopySource::Hub,
        vec![rule(10, 1, 3, "block", "git push")],
    );
    let mut old = rule(10, 2, 2, "block", "git push");
    old.body["surprise"] = json!(true);
    assert!(applied(&home, CopySource::Hub, vec![old]).is_empty());
}

#[test]
fn a_record_that_needs_a_newer_cyber_is_held_whatever_it_says() {
    let home = home();
    let mut newer = rule(10, 1, 1, "block", "git push");
    newer.min_cyber_version = crate::org::common::Version::try_from("1.0.1".to_string()).unwrap();
    let mut snapshot = rule(11, 2, 1, "block", "git push");
    snapshot.kind = "fleet-snapshot".to_string();
    snapshot.min_cyber_version =
        crate::org::common::Version::try_from("99.0.0".to_string()).unwrap();
    let rejected = applied(&home, CopySource::Hub, vec![newer, snapshot]);
    assert_eq!(rejected, vec![(1, Reason::TooNew), (2, Reason::TooNew)]);
    assert!(copy(&home, CopySource::Hub).is_empty());
}

#[test]
fn an_unknown_kind_that_this_build_could_read_is_unreadable() {
    let home = home();
    let mut snapshot = rule(11, 1, 1, "block", "git push");
    snapshot.kind = "fleet-snapshot".to_string();
    let rejected = applied(&home, CopySource::Hub, vec![snapshot]);
    assert_eq!(rejected, vec![(1, Reason::Unreadable)]);
}

#[test]
fn a_kind_that_changes_under_one_id_is_unreadable() {
    let home = home();
    applied(
        &home,
        CopySource::Hub,
        vec![rule(10, 1, 1, "block", "git push")],
    );
    let rejected = applied(
        &home,
        CopySource::Hub,
        vec![lesson(10, 2, 2, "Run the tests.")],
    );
    assert_eq!(rejected, vec![(2, Reason::Unreadable)]);
    assert_eq!(held_version(&home, CopySource::Hub, 10), Some(1));
}

#[test]
fn a_record_of_another_fleet_is_unreadable() {
    let home = home();
    applied(
        &home,
        CopySource::Hub,
        vec![rule(10, 1, 1, "block", "git push")],
    );
    let mut other = rule(11, 2, 1, "block", "git push");
    other.org_id = ulid(77);
    assert_eq!(
        applied(&home, CopySource::Hub, vec![other]),
        vec![(2, Reason::Unreadable)]
    );
    assert_eq!(copy(&home, CopySource::Hub).len(), 1);
}

#[test]
fn a_rule_the_guard_cannot_compile_is_kept_out() {
    let home = home();
    let records = vec![
        rule(10, 1, 1, "block", "("),
        rule_with(11, 2, 1, |b| {
            b.as_object_mut().unwrap().remove("match");
            b["command"] = json!(["git"]);
            b["args"] = json!("(");
        }),
        rule_with(12, 3, 1, |b| {
            b.as_object_mut().unwrap().remove("match");
            b["command"] = json!(["git"]);
            b["unless"] = json!("[");
        }),
        rule(13, 4, 1, "block", "git push"),
    ];
    assert_eq!(
        applied(&home, CopySource::Hub, records),
        vec![
            (1, Reason::Compile),
            (2, Reason::Compile),
            (3, Reason::Compile)
        ]
    );
    assert_eq!(copy(&home, CopySource::Hub).len(), 1);
}

#[test]
fn a_deleted_rule_is_not_compiled() {
    let home = home();
    applied(
        &home,
        CopySource::Local,
        vec![rule(10, 1, 1, "block", "git push")],
    );
    let gone = deleted(rule(10, 2, 2, "block", "("));
    let result = apply_at(
        home.path(),
        CopySource::Local,
        Mode::Replace,
        vec![gone],
        NOW,
    )
    .unwrap();
    assert!(result.rejected.is_empty());
}

#[test]
fn a_stop_on_a_kind_this_build_does_not_know_is_kept_out() {
    let home = home();
    let records = vec![
        stop(10, 1, 1, json!({"kind": "teleport"}), None),
        stop(11, 2, 1, json!({"kind": "credential-read"}), None),
        stop(12, 3, 1, json!({"rule_id": id(99)}), None),
    ];
    assert_eq!(
        applied(&home, CopySource::Hub, records),
        vec![(1, Reason::Compile)]
    );
}

#[test]
fn a_stop_is_cut_to_twenty_four_hours() {
    let home = home();
    let target = json!({"kind": "remote-script"});
    let records = vec![
        stop(10, 1, 1, target.clone(), None),
        stop(11, 2, 1, target.clone(), Some("2026-12-14T00:00:00.000Z")),
        stop(12, 3, 1, target.clone(), Some("2026-12-13T09:00:00.001Z")),
        stop(13, 4, 1, target.clone(), Some("2026-12-12T10:00:00.000Z")),
        stop(14, 5, 1, target, Some("2026-12-13T09:00:00.000Z")),
    ];
    assert!(applied(&home, CopySource::Hub, records).is_empty());
    let copy = copy(&home, CopySource::Hub);
    let end = |n: u32| match copy.get(&ulid(n)).unwrap() {
        AnyRecord::FleetStop(s) => s.body.ends_at.unwrap(),
        _ => unreachable!(),
    };
    let day = Time::try_from(datetime!(2026-12-13 09:00 UTC)).unwrap();
    assert_eq!(end(10), day);
    assert_eq!(end(11), day);
    assert_eq!(end(12), day);
    assert_eq!(
        end(13),
        Time::try_from(datetime!(2026-12-12 10:00 UTC)).unwrap()
    );
    assert_eq!(end(14), day);
}

#[test]
fn a_lifted_stop_keeps_no_end() {
    let home = home();
    let target = json!({"kind": "remote-script"});
    applied(
        &home,
        CopySource::Local,
        vec![stop(10, 1, 1, target.clone(), None)],
    );
    let lifted = deleted(stop(10, 2, 2, target, None));
    let result = apply_at(
        home.path(),
        CopySource::Local,
        Mode::Replace,
        vec![lifted],
        NOW,
    )
    .unwrap();
    assert!(result.rejected.is_empty());
    match copy(&home, CopySource::Local).get(&ulid(10)).unwrap() {
        AnyRecord::FleetStop(s) => {
            assert!(s.deleted);
            assert!(s.body.ends_at.is_none());
        }
        _ => unreachable!(),
    }
}

#[test]
fn a_bundle_on_an_empty_local_copy_takes_everything_including_lessons() {
    let home = home();
    let records = vec![
        rule(10, 1, 1, "block", "git push"),
        lesson(40, 2, 1, "Run the tests."),
        settings(13, 3, 1, 604800, 2592000, "matched"),
    ];
    assert!(applied(&home, CopySource::Local, records).is_empty());
    assert_eq!(copy(&home, CopySource::Local).len(), 3);
    assert!(!manifest_path(home.path(), CopySource::Hub).exists());
}

#[test]
fn a_bundle_that_loosens_or_changes_a_lesson_needs_replace() {
    let home = home();
    applied(
        &home,
        CopySource::Local,
        vec![
            rule(10, 1, 1, "block", "git push"),
            lesson(40, 2, 1, "Run the tests."),
        ],
    );
    let next = || {
        vec![
            rule(10, 1, 2, "warn", "git push"),
            lesson(40, 2, 2, "Run the tests twice."),
            lesson(41, 3, 1, "Read the diff."),
            rule(11, 4, 1, "block", "rm -rf"),
        ]
    };
    let kept = apply_at(home.path(), CopySource::Local, Mode::Keep, next(), NOW).unwrap();
    let kept: Vec<_> = kept
        .rejected
        .into_iter()
        .map(|(s, r)| (s.get(), r))
        .collect();
    assert_eq!(
        kept,
        vec![
            (1, Reason::UnsignedLoosening),
            (2, Reason::UnsignedLoosening),
            (3, Reason::UnsignedLoosening)
        ]
    );
    assert_eq!(held_version(&home, CopySource::Local, 10), Some(1));
    assert_eq!(held_version(&home, CopySource::Local, 11), Some(1));

    let replaced = apply_with(home.path(), CopySource::Local, Mode::Replace, next()).unwrap();
    assert!(replaced.rejected.is_empty());
    assert_eq!(held_version(&home, CopySource::Local, 10), Some(2));
    assert_eq!(held_version(&home, CopySource::Local, 40), Some(2));
    assert_eq!(held_version(&home, CopySource::Local, 41), Some(1));
}

#[test]
fn a_bundle_that_only_adds_or_raises_applies_without_replace() {
    let home = home();
    applied(
        &home,
        CopySource::Local,
        vec![rule(10, 1, 1, "warn", "git push")],
    );
    let rejected = applied(
        &home,
        CopySource::Local,
        vec![
            rule(10, 1, 2, "block", "git push"),
            rule(11, 2, 1, "ask", "rm -rf"),
        ],
    );
    assert!(rejected.is_empty());
    assert_eq!(held_version(&home, CopySource::Local, 10), Some(2));
}

#[test]
fn replace_does_not_let_the_hub_loosen() {
    let home = home();
    applied(
        &home,
        CopySource::Hub,
        vec![rule(10, 1, 1, "block", "git push")],
    );
    let result = apply_with(
        home.path(),
        CopySource::Hub,
        Mode::Replace,
        vec![
            rule(10, 2, 2, "warn", "git push"),
            lesson(40, 3, 1, "Run the tests."),
        ],
    )
    .unwrap();
    let rejected: Vec<_> = result
        .rejected
        .into_iter()
        .map(|(s, r)| (s.get(), r))
        .collect();
    assert_eq!(
        rejected,
        vec![
            (2, Reason::UnsignedLoosening),
            (3, Reason::UnsignedLoosening)
        ]
    );
}

#[test]
fn the_hub_and_local_copies_are_apart() {
    let home = home();
    applied(
        &home,
        CopySource::Hub,
        vec![rule(10, 1, 1, "block", "git push")],
    );
    applied(
        &home,
        CopySource::Local,
        vec![rule(11, 1, 1, "block", "rm -rf")],
    );
    assert!(copy(&home, CopySource::Hub).get(&ulid(11)).is_none());
    assert!(copy(&home, CopySource::Local).get(&ulid(10)).is_none());
    assert!(manifest_path(home.path(), CopySource::Hub).starts_with(paths(home.path()).hub));
    assert!(manifest_path(home.path(), CopySource::Local).starts_with(paths(home.path()).local));
}

#[test]
fn reapplying_the_same_records_changes_nothing() {
    let home = home();
    let records = || {
        vec![
            rule(10, 1, 1, "block", "git push"),
            stop(
                12,
                2,
                1,
                json!({"kind": "remote-script"}),
                Some("2026-12-12T10:00:00.000Z"),
            ),
        ]
    };
    let first = apply_at(home.path(), CopySource::Hub, Mode::Keep, records(), NOW).unwrap();
    let second = apply_at(home.path(), CopySource::Hub, Mode::Keep, records(), NOW).unwrap();
    assert!(second.rejected.is_empty());
    assert_eq!(first.copy_hash, second.copy_hash);
    assert_eq!(first.copy_seq, second.copy_seq);
}

#[test]
fn the_copys_hash_follows_its_content_and_not_the_order_it_arrived_in() {
    let (a, b, c) = (home(), home(), home());
    let r10 = || rule(10, 1, 1, "block", "git push");
    let r11 = || rule(11, 2, 1, "block", "rm -rf");
    let one = apply_at(
        a.path(),
        CopySource::Hub,
        Mode::Keep,
        vec![r10(), r11()],
        NOW,
    )
    .unwrap();
    let two = apply_at(
        b.path(),
        CopySource::Hub,
        Mode::Keep,
        vec![r11(), r10()],
        NOW,
    )
    .unwrap();
    let other = apply_at(c.path(), CopySource::Hub, Mode::Keep, vec![r10()], NOW).unwrap();
    assert_eq!(one.copy_hash, two.copy_hash);
    assert_ne!(one.copy_hash, other.copy_hash);
}

#[test]
fn the_copys_seq_moves_past_records_it_kept_out() {
    let home = home();
    let mut bad = rule(10, 7, 1, "block", "git push");
    bad.body["surprise"] = json!(true);
    let result = apply_at(home.path(), CopySource::Hub, Mode::Keep, vec![bad], NOW).unwrap();
    assert_eq!(result.copy_seq, count(7));
    let manifest = read_copy(home.path(), CopySource::Hub).unwrap().unwrap();
    assert_eq!(manifest.seq, count(7));
    assert!(manifest.entries.is_empty());
}

#[test]
fn nothing_is_written_for_no_records_and_no_copy() {
    let home = home();
    let result = apply_at(home.path(), CopySource::Hub, Mode::Keep, Vec::new(), NOW).unwrap();
    assert_eq!(result.copy_seq, count(0));
    assert!(result.rejected.is_empty());
    assert!(!manifest_path(home.path(), CopySource::Hub).exists());
}

#[test]
fn the_old_copy_survives_a_failed_apply() {
    let home = home();
    applied(
        &home,
        CopySource::Hub,
        vec![rule(10, 1, 1, "block", "git push")],
    );
    let path = manifest_path(home.path(), CopySource::Hub);
    let before = std::fs::read(&path).unwrap();
    std::fs::create_dir(path.with_file_name(".manifest.json.tmp")).unwrap();
    let failed = apply_at(
        home.path(),
        CopySource::Hub,
        Mode::Keep,
        vec![rule(11, 2, 1, "block", "rm -rf")],
        NOW,
    );
    assert!(failed.is_err());
    assert_eq!(std::fs::read(&path).unwrap(), before);
    std::fs::remove_dir(path.with_file_name(".manifest.json.tmp")).unwrap();
    assert!(applied(
        &home,
        CopySource::Hub,
        vec![rule(11, 2, 1, "block", "rm -rf")]
    )
    .is_empty());
    assert_eq!(copy(&home, CopySource::Hub).len(), 2);
}

#[test]
fn the_copy_is_replaced_in_one_step_with_no_temporary_file_left() {
    let home = home();
    applied(
        &home,
        CopySource::Hub,
        vec![rule(10, 1, 1, "block", "git push")],
    );
    applied(
        &home,
        CopySource::Hub,
        vec![rule(11, 2, 1, "block", "rm -rf")],
    );
    let names: Vec<String> = std::fs::read_dir(paths(home.path()).hub)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["manifest.json".to_string()]);
}

#[test]
fn a_copy_that_cannot_be_read_is_refused_and_never_taken_for_empty() {
    let home = home();
    applied(
        &home,
        CopySource::Hub,
        vec![rule(10, 1, 1, "block", "git push")],
    );
    let path = manifest_path(home.path(), CopySource::Hub);
    std::fs::write(&path, "{").unwrap();
    let failed = apply_at(
        home.path(),
        CopySource::Hub,
        Mode::Keep,
        vec![rule(10, 2, 2, "warn", "git push")],
        NOW,
    );
    assert!(matches!(failed, Err(Error::Refused(_))));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{");
}

#[test]
fn the_default_entry_point_applies_with_the_clock() {
    let home = home();
    let result = apply(
        home.path(),
        CopySource::Hub,
        vec![stop(10, 1, 1, json!({"kind": "remote-script"}), None)],
    )
    .unwrap();
    assert!(result.rejected.is_empty());
    match copy(&home, CopySource::Hub).get(&ulid(10)).unwrap() {
        AnyRecord::FleetStop(s) => {
            let end = s.body.ends_at.unwrap().get();
            let left = (end - OffsetDateTime::now_utc()).whole_seconds();
            assert!((86_390..=86_400).contains(&left), "{left}");
        }
        _ => unreachable!(),
    }
}

#[test]
fn an_envelope_with_a_field_this_build_does_not_know_still_reads() {
    let mut value = serde_json::to_value(rule(10, 1, 1, "block", "git push")).unwrap();
    value["hub_note"] = json!("added by a newer hub");
    value["author"]["display"] = json!("a newer field");
    let envelope = Envelope::parse(&value.to_string()).unwrap();
    assert!(envelope.into_record().is_ok());
    let home = home();
    assert!(applied(&home, CopySource::Hub, vec![envelope]).is_empty());
}

#[test]
fn an_envelope_missing_a_field_does_not_read() {
    let mut value = serde_json::to_value(rule(10, 1, 1, "block", "git push")).unwrap();
    value.as_object_mut().unwrap().remove("org_id");
    assert!(Envelope::parse(&value.to_string()).is_err());
    let mut value = serde_json::to_value(rule(10, 1, 1, "block", "git push")).unwrap();
    value["protocol"] = json!("CYBER_V0");
    assert!(Envelope::parse(&value.to_string()).is_err());
}

#[test]
fn a_body_is_read_strictly() {
    let mut loose = rule(10, 1, 1, "block", "git push");
    loose.body["measured"]["extra"] = json!(1);
    assert!(loose.into_record().is_err());
    let mut float = rule(10, 1, 1, "block", "git push");
    float.body["measured"]["calls"] = json!(12.0);
    assert!(float.into_record().is_err());
    let mut folder = rule(10, 1, 1, "block", "git push");
    folder.body["repo"] = json!(["~/code/shop"]);
    assert!(folder.into_record().is_err());
    let mut long = rule(10, 1, 1, "block", "git push");
    long.body["reason"] = json!("r".repeat(121));
    assert!(long.into_record().is_err());
}

#[test]
fn the_fleet_kinds_are_named_as_the_design_names_them() {
    for (kind, name) in [
        (FleetKind::Rule, "fleet-rule"),
        (FleetKind::Lesson, "fleet-lesson"),
        (FleetKind::Stop, "fleet-stop"),
        (FleetKind::Settings, "fleet-settings"),
        (FleetKind::Keyset, "fleet-keyset"),
    ] {
        assert_eq!(kind.name(), name);
        assert_eq!(FleetKind::parse(name), Some(kind));
        assert_eq!(serde_json::to_value(kind).unwrap(), json!(name));
    }
    assert_eq!(FleetKind::parse("fleet-signature"), None);
}

#[test]
fn the_reasons_are_the_fixed_list() {
    let all = [
        Reason::Unreadable,
        Reason::TooNew,
        Reason::Compile,
        Reason::UnsignedLoosening,
        Reason::BadSignature,
        Reason::Chain,
    ];
    let names: Vec<String> = all.iter().map(ToString::to_string).collect();
    assert_eq!(
        names,
        [
            "unreadable",
            "too_new",
            "compile",
            "unsigned_loosening",
            "bad_signature",
            "chain"
        ]
    );
}

#[test]
fn the_paths_are_under_one_fleet_folder() {
    let home = std::path::Path::new("/h");
    let fleet = paths(home);
    assert_eq!(fleet.root, home.join("fleet"));
    assert_eq!(fleet.node, home.join("fleet/node.toml"));
    assert_eq!(fleet.hub, home.join("fleet/hub"));
    assert_eq!(fleet.local, home.join("fleet/local"));
    assert_eq!(fleet.outbox, home.join("fleet/outbox"));
    assert_eq!(fleet.confirmed, home.join("fleet/confirmed.json"));
    assert_eq!(fleet.keys, home.join("fleet/keys"));
}

fn node(full: bool) -> Node {
    Node {
        node_id: ulid(5),
        attended: false,
        org_id: full.then(|| Ulid::try_from(ORG.to_string()).unwrap()),
        hub: full.then(|| HttpsUrl::try_from("https://hub.example.com".to_string()).unwrap()),
        keyset_fingerprint: full.then(|| "a".repeat(64)),
        joined_at: Time::try_from(NOW).unwrap(),
    }
}

#[test]
fn node_toml_round_trips_in_both_shapes() {
    for full in [false, true] {
        let home = home();
        assert_eq!(Node::read(home.path()).unwrap(), None);
        node(full).write(home.path()).unwrap();
        assert_eq!(Node::read(home.path()).unwrap(), Some(node(full)));
    }
}

#[test]
fn node_toml_leaves_out_what_is_not_pinned_yet() {
    let home = home();
    node(false).write(home.path()).unwrap();
    let text = std::fs::read_to_string(paths(home.path()).node).unwrap();
    assert!(text.contains("node_id"));
    assert!(text.contains("attended = false"));
    assert!(!text.contains("hub"));
    assert!(!text.contains("org_id"));
}

#[test]
fn a_node_is_unattended_when_its_file_says_so_or_cannot_be_read() {
    let home = home();
    assert!(!unattended(home.path()));
    node(false).write(home.path()).unwrap();
    assert!(unattended(home.path()));
    Node {
        attended: true,
        ..node(true)
    }
    .write(home.path())
    .unwrap();
    assert!(!unattended(home.path()));
    std::fs::write(paths(home.path()).node, "attended = true\n").unwrap();
    assert!(unattended(home.path()));
}

#[cfg(unix)]
#[test]
fn node_toml_is_private() {
    let home = home();
    node(true).write(home.path()).unwrap();
    let fleet = paths(home.path());
    assert_eq!(crate::perms::mode(&fleet.node), Some(0o600));
    assert_eq!(crate::perms::mode(&fleet.root), Some(0o700));

    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(&fleet.node, std::fs::Permissions::from_mode(0o644)).unwrap();
    node(false).write(home.path()).unwrap();
    assert_eq!(crate::perms::mode(&fleet.node), Some(0o600));
    assert_eq!(Node::read(home.path()).unwrap(), Some(node(false)));
}

#[test]
fn node_toml_refuses_a_field_it_does_not_know_and_a_bad_pin() {
    let home = home();
    node(true).write(home.path()).unwrap();
    let path = paths(home.path()).node;
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, format!("{text}extra = 1\n")).unwrap();
    assert!(Node::read(home.path()).is_err());
    std::fs::write(
        &path,
        text.replace("https://hub.example.com", "http://hub.example.com"),
    )
    .unwrap();
    assert!(Node::read(home.path()).is_err());
}

#[test]
fn only_the_local_copy_gives_live_fleet_lessons_oldest_first() {
    let home = tempfile::tempdir().unwrap();
    assert!(crate::context::fleet_lessons(home.path()).is_empty());
    let hub = lesson(4, 1, 1, "Hub lesson.");
    apply(home.path(), CopySource::Hub, vec![hub]).unwrap();
    assert!(crate::context::fleet_lessons(home.path()).is_empty());
    apply(
        home.path(),
        CopySource::Local,
        vec![
            lesson(2, 2, 1, "Second\n\n# Heading\n  lesson."),
            lesson(3, 3, 1, "Gone lesson."),
            lesson(1, 1, 1, "First lesson."),
            deleted(lesson(3, 4, 2, "Gone lesson.")),
        ],
    )
    .unwrap();
    assert_eq!(
        crate::context::fleet_lessons(home.path()),
        vec!["First lesson.", "Second # Heading lesson."]
    );
}

#[test]
fn an_unreadable_local_copy_gives_no_fleet_lessons() {
    let home = tempfile::tempdir().unwrap();
    let path = manifest_path(home.path(), CopySource::Local);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "not json").unwrap();
    assert!(crate::context::fleet_lessons(home.path()).is_empty());
}
