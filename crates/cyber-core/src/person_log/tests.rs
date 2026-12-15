use std::os::unix::fs::MetadataExt as _;

use time::macros::datetime;

use super::*;

fn chip_write() -> Entry {
    Entry::ChipWrite {
        name: "craft".into(),
        before: None,
        after: Digest::of(b"# Craft\n"),
    }
}

#[test]
fn a_line_has_the_envelope_then_the_actions_own_fields() {
    let home = tempfile::tempdir().unwrap();
    let at = datetime!(2026-12-10 14:02:03 UTC);
    append(home.path(), at, Via::Cli, &chip_write()).unwrap();
    let path = month_path(home.path(), at);
    assert_eq!(path.file_name().unwrap(), "person-2026-12.jsonl");
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.ends_with('\n'));
    let v: Value = serde_json::from_str(text.trim_end()).unwrap();
    assert_eq!(v["v"], 1);
    assert_eq!(v["at"], "2026-12-10T14:02:03Z");
    assert_eq!(v["action"], "chip-write");
    assert_eq!(v["target"], "craft");
    assert_eq!(v["via"], "cli");
    assert!(v["chip_before"].is_null());
    assert_eq!(v["chip_after"]["bytes"], 8);
    assert_eq!(v["chip_after"]["sha256"].as_str().unwrap().len(), 64);
    assert!(!text.contains("Craft"), "sizes and hashes only");
    assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
    assert_eq!(
        fs::metadata(logs_dir(home.path())).unwrap().mode() & 0o777,
        0o700
    );
}

#[test]
fn the_month_is_the_month_in_utc() {
    let home = tempfile::tempdir().unwrap();
    let at = datetime!(2026-12-31 23:30 -5);
    assert_eq!(
        month_path(home.path(), at).file_name().unwrap(),
        "person-2027-01.jsonl"
    );
}

#[test]
fn lines_append_and_read_back_in_order() {
    let home = tempfile::tempdir().unwrap();
    let a = datetime!(2026-11-30 23:59:59 UTC);
    let b = datetime!(2026-12-01 00:00:01 UTC);
    append(home.path(), a, Via::Cli, &chip_write()).unwrap();
    let undo = Entry::ChipUndo {
        name: "craft".into(),
        before: Digest::of(b"# Craft\n"),
        after: None,
    };
    append(home.path(), b, Via::App, &undo).unwrap();
    append(home.path(), b, Via::App, &chip_write()).unwrap();
    let lines = read(home.path());
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0].entry, chip_write());
    assert_eq!(lines[0].via, Via::Cli);
    assert_eq!(lines[1].entry, undo);
    assert_eq!(lines[1].via, Via::App);
    assert_eq!(lines[1].at, b);
    assert!(month_path(home.path(), a).exists());
    assert!(month_path(home.path(), b).exists());
}

#[test]
fn a_reader_skips_a_greater_version_an_unknown_action_and_junk() {
    let home = tempfile::tempdir().unwrap();
    let at = datetime!(2026-12-10 14:02:03 UTC);
    append(home.path(), at, Via::Cli, &chip_write()).unwrap();
    let path = month_path(home.path(), at);
    let mut text = fs::read_to_string(&path).unwrap();
    let known: Value = serde_json::from_str(text.trim_end()).unwrap();
    let mut newer = known.clone();
    newer["v"] = 2.into();
    let mut other = known.clone();
    other["action"] = "skill-set".into();
    other["value_before"] = Value::Null;
    let mut skill = known.clone();
    skill["action"] = "something-new".into();
    text.push_str(&format!("{newer}\n{other}\n{skill}\nnot json\n\n[1]\n"));
    text.push_str(&format!("{known}\n"));
    fs::write(&path, text).unwrap();
    let lines = read(home.path());
    assert_eq!(lines.len(), 2);
    assert!(lines.iter().all(|l| l.entry == chip_write()));
}

#[test]
fn a_line_missing_a_field_its_action_needs_is_skipped() {
    let home = tempfile::tempdir().unwrap();
    let at = datetime!(2026-12-10 14:02:03 UTC);
    append(home.path(), at, Via::Cli, &chip_write()).unwrap();
    let path = month_path(home.path(), at);
    let line: Value = serde_json::from_str(fs::read_to_string(&path).unwrap().trim_end()).unwrap();
    let mut no_after = line.clone();
    no_after["chip_after"] = Value::Null;
    let mut no_via = line.clone();
    no_via["via"] = "carrier-pigeon".into();
    let mut file = fs::read_to_string(&path).unwrap();
    file.push_str(&format!("{no_after}\n{no_via}\n"));
    fs::write(&path, file).unwrap();
    assert_eq!(read(home.path()).len(), 1);
}

#[test]
fn a_line_is_under_4_kib() {
    let name = "a".repeat(32);
    let entry = Entry::ChipUndo {
        name,
        before: Digest::of(&[1; 9_000]),
        after: Some(Digest::of(&[2; 9_000])),
    };
    let line = encode(OffsetDateTime::now_utc(), Via::App, &entry).unwrap();
    assert!(line.len() < MAX_LINE, "{}", line.len());
    let huge = Entry::ChipWrite {
        name: "x".repeat(MAX_LINE),
        before: None,
        after: Digest::of(b"x"),
    };
    assert!(encode(OffsetDateTime::now_utc(), Via::Cli, &huge).is_err());
}

#[test]
fn sweep_keeps_105_weeks_by_the_end_of_the_month() {
    let home = tempfile::tempdir().unwrap();
    let old = datetime!(2024-01-15 00:00 UTC);
    let recent = datetime!(2026-11-15 00:00 UTC);
    append(home.path(), old, Via::Cli, &chip_write()).unwrap();
    append(home.path(), recent, Via::Cli, &chip_write()).unwrap();
    let hooks = logs_dir(home.path()).join("hooks-2024-01.jsonl");
    fs::write(&hooks, "").unwrap();
    let secs = |at: OffsetDateTime| {
        SystemTime::UNIX_EPOCH + Duration::from_secs(at.unix_timestamp() as u64)
    };
    use std::time::Duration;
    sweep(home.path(), secs(datetime!(2026-02-05 00:00 UTC)));
    assert!(month_path(home.path(), old).exists(), "inside 105 weeks");
    sweep(home.path(), secs(datetime!(2026-02-07 00:00 UTC)));
    assert!(!month_path(home.path(), old).exists());
    assert!(month_path(home.path(), recent).exists());
    assert!(hooks.exists());
    append(home.path(), old, Via::Cli, &chip_write()).unwrap();
    crate::hook_log::sweep(home.path(), secs(datetime!(2026-02-07 00:00 UTC)));
    assert!(!month_path(home.path(), old).exists());
}

#[test]
fn a_file_that_only_looks_like_a_month_is_not_one() {
    for name in [
        "person-2026-13.jsonl",
        "person-26-12.jsonl",
        "person-2026-1.jsonl",
        "person-2026-12.json",
        "hooks-2026-12.jsonl",
    ] {
        assert_eq!(parse_month(name), None, "{name}");
    }
    assert_eq!(parse_month("person-2026-12.jsonl"), Some((2026, 12)));
}

#[test]
fn a_skill_line_has_the_target_and_the_two_values_and_nothing_else() {
    use crate::skills::SkillValue;
    let home = tempfile::tempdir().unwrap();
    let at = datetime!(2026-12-10 14:02:03 UTC);
    let set = Entry::SkillSet {
        profile: "default".into(),
        skill: "design".into(),
        before: None,
        after: Some(SkillValue::Off),
    };
    let undo = Entry::SkillUndo {
        profile: "work".into(),
        skill: "design".into(),
        before: Some(SkillValue::Off),
        after: Some(SkillValue::On),
    };
    append(home.path(), at, Via::Cli, &set).unwrap();
    append(home.path(), at, Via::Cli, &undo).unwrap();
    let text = fs::read_to_string(month_path(home.path(), at)).unwrap();
    let first: Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    assert_eq!(first["action"], "skill-set");
    assert_eq!(first["target"], "claude-code/default/design");
    assert!(first["value_before"].is_null());
    assert_eq!(first["value_after"], "off");
    assert_eq!(first.as_object().unwrap().len(), 7, "{first}");
    let second: Value = serde_json::from_str(text.lines().nth(1).unwrap()).unwrap();
    assert_eq!(second["action"], "skill-undo");
    assert_eq!(second["target"], "claude-code/work/design");
    let back: Vec<Entry> = read(home.path()).into_iter().map(|l| l.entry).collect();
    assert_eq!(back, vec![set, undo]);
}

#[test]
fn a_skill_line_with_a_target_or_value_it_cannot_read_is_skipped() {
    let home = tempfile::tempdir().unwrap();
    let at = datetime!(2026-12-10 14:02:03 UTC);
    fs::create_dir_all(logs_dir(home.path())).unwrap();
    let line = |target: &str, before: &str| {
        format!(
            "{{\"v\":1,\"at\":\"2026-12-10T14:02:03Z\",\"action\":\"skill-set\",\"target\":\"{target}\",\"via\":\"cli\",\"value_before\":{before},\"value_after\":\"off\"}}"
        )
    };
    let text = [
        line("claude-code/default/design", "null"),
        line("design", "null"),
        line("claude-code/default", "null"),
        line("claude-code/default/design", "\"name-only\""),
        line("claude-code/default/design", "3"),
    ]
    .join("\n");
    fs::write(month_path(home.path(), at), text).unwrap();
    assert_eq!(read(home.path()).len(), 1);
}

#[test]
fn a_loadout_line_has_the_name_and_the_two_hashes_and_round_trips() {
    let home = tempfile::tempdir().unwrap();
    let at = datetime!(2026-12-12 14:02:03 UTC);
    let install = Entry::LoadoutInstall {
        name: "web".into(),
        before: None,
        after: "a".repeat(64),
    };
    let update = Entry::LoadoutInstall {
        name: "web".into(),
        before: Some("a".repeat(64)),
        after: "b".repeat(64),
    };
    let remove = Entry::LoadoutRemove {
        name: "web".into(),
        before: "b".repeat(64),
    };
    for entry in [&install, &update, &remove] {
        append(home.path(), at, Via::Cli, entry).unwrap();
    }
    let text = fs::read_to_string(month_path(home.path(), at)).unwrap();
    let first: Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    assert_eq!(first["action"], "loadout-install");
    assert_eq!(first["target"], "web");
    assert!(first["hash_before"].is_null());
    assert_eq!(first["hash_after"], "a".repeat(64));
    assert_eq!(first.as_object().unwrap().len(), 7, "{first}");
    let third: Value = serde_json::from_str(text.lines().nth(2).unwrap()).unwrap();
    assert_eq!(third["action"], "loadout-remove");
    assert!(third["hash_after"].is_null());
    let back: Vec<Entry> = read(home.path()).into_iter().map(|l| l.entry).collect();
    assert_eq!(back, [install, update, remove]);
}

#[test]
fn a_loadout_apply_line_has_the_profile_loadout_hash_and_count_and_round_trips() {
    let home = tempfile::tempdir().unwrap();
    let at = datetime!(2026-12-13 09:30:00 UTC);
    let apply = Entry::LoadoutApply {
        profile: "work".into(),
        loadout: "web".into(),
        hash: "c".repeat(64),
        skills: 41,
    };
    let undo = Entry::LoadoutUndo {
        profile: "work".into(),
        loadout: "web".into(),
        hash: "c".repeat(64),
        skills: 40,
    };
    append(home.path(), at, Via::Cli, &apply).unwrap();
    append(home.path(), at, Via::Cli, &undo).unwrap();
    let text = fs::read_to_string(month_path(home.path(), at)).unwrap();
    let first: Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    assert_eq!(first["action"], "loadout-apply");
    assert_eq!(first["target"], "claude-code/work/web");
    assert_eq!(first["hash"], "c".repeat(64));
    assert_eq!(first["skills"], 41);
    assert_eq!(first.as_object().unwrap().len(), 7, "{first}");
    let second: Value = serde_json::from_str(text.lines().nth(1).unwrap()).unwrap();
    assert_eq!(second["action"], "loadout-undo");
    let back: Vec<Entry> = read(home.path()).into_iter().map(|l| l.entry).collect();
    assert_eq!(back, [apply, undo]);
}

#[test]
fn a_fleet_mark_line_has_the_key_and_both_answers_and_round_trips() {
    let home = tempfile::tempdir().unwrap();
    let at = datetime!(2026-12-13 09:30:00 UTC);
    let first = Entry::FleetMark {
        key: "rule:abc".into(),
        before: None,
        after: "fleet".into(),
    };
    let second = Entry::FleetMark {
        key: "rule:abc".into(),
        before: Some("fleet".into()),
        after: "this-machine".into(),
    };
    append(home.path(), at, Via::Cli, &first).unwrap();
    append(home.path(), at, Via::App, &second).unwrap();
    let text = fs::read_to_string(month_path(home.path(), at)).unwrap();
    let line: Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    assert_eq!(line["action"], "fleet-mark");
    assert_eq!(line["target"], "rule:abc");
    assert!(line["answer_before"].is_null());
    assert_eq!(line["answer_after"], "fleet");
    let back: Vec<Entry> = read(home.path()).into_iter().map(|l| l.entry).collect();
    assert_eq!(back, [first, second]);
}

#[test]
fn a_home_merge_line_has_the_source_the_counts_and_the_merge_id_and_round_trips() {
    let home = tempfile::tempdir().unwrap();
    let at = datetime!(2026-12-15 09:30:00 UTC);
    let entry = Entry::HomeMerge {
        id: "merge-20261215T093000Z".into(),
        source: "/h/other".into(),
        counts: MergeCounts {
            lessons: 14,
            sessions: 2,
            ..MergeCounts::default()
        },
    };
    append(home.path(), at, Via::Cli, &entry).unwrap();
    let text = fs::read_to_string(month_path(home.path(), at)).unwrap();
    let line: Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    assert_eq!(line["action"], "home-merge");
    assert_eq!(line["target"], "merge-20261215T093000Z");
    assert_eq!(line["source"], "/h/other");
    assert_eq!(line["counts"]["lessons"], 14);
    assert_eq!(line["counts"]["sessions"], 2);
    let back: Vec<Entry> = read(home.path()).into_iter().map(|l| l.entry).collect();
    assert_eq!(back, [entry]);
}

#[test]
fn a_loadout_apply_line_that_does_not_parse_is_skipped() {
    let home = tempfile::tempdir().unwrap();
    let at = datetime!(2026-12-13 09:30:00 UTC);
    fs::create_dir_all(logs_dir(home.path())).unwrap();
    let line = |target: &str, hash: &str, skills: &str| {
        format!(
            "{{\"v\":1,\"at\":\"2026-12-13T09:30:00Z\",\"action\":\"loadout-apply\",\"target\":\"{target}\",\"via\":\"cli\",\"hash\":{hash},\"skills\":{skills}}}"
        )
    };
    let text = [
        line("claude-code/work/web", "\"abc\"", "3"),
        line("work/web", "\"abc\"", "3"),
        line("claude-code/work", "\"abc\"", "3"),
        line("claude-code/work/web", "null", "3"),
        line("claude-code/work/web", "\"abc\"", "\"3\""),
    ]
    .join("\n");
    fs::write(month_path(home.path(), at), text).unwrap();
    assert_eq!(read(home.path()).len(), 1);
}
