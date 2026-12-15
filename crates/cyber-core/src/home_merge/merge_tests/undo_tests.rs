use std::collections::BTreeSet;

use super::*;
use crate::lessons::groups::{Group, Store};

const LATER: OffsetDateTime = datetime!(2026-12-16 09:30:00 UTC);
const LATER_ID: &str = "merge-20261216T093000Z";
const SECOND_RULE: &str = "Write the why in commit bodies.";
const GROUP_A: u32 = 801;
const GROUP_C: u32 = 803;

fn undo_proof(id: &str) -> PersonConfirmed {
    PersonConfirmed::for_test(Action::HomeMergeUndo {
        merge_id: id.to_owned(),
    })
}

fn undo_now(w: &World, id: Option<&str>, force: bool) -> Result<UndoOutcome> {
    let plan = undo_plan(&w.target, id)?;
    undo(&w.target, id, force, &undo_proof(plan.id()))
}

fn comparable(files: BTreeMap<String, Vec<u8>>) -> BTreeMap<String, Vec<u8>> {
    let mut files = without_locks(files);
    files.retain(|name, _| {
        !name.starts_with("home-merge")
            && !name.starts_with("logs")
            && !name.starts_with("cache")
            && name != "index.sqlite"
            && name != "format.json"
            && name != "lessons/kept.jsonl"
            && name != "rollup.pending"
    });
    files
}

fn same(before: &BTreeMap<String, Vec<u8>>, after: &BTreeMap<String, Vec<u8>>) {
    let names: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    let differ: Vec<&String> = names
        .into_iter()
        .filter(|n| before.get(*n) != after.get(*n))
        .collect();
    assert!(differ.is_empty(), "these differ: {differ:?}");
}

fn second_source(w: &World) -> PathBuf {
    let ws = make_workspace(&w.root, "source2-ws", 3);
    let home = w.root.join("source2");
    write_home(&home, &format!("workspace = \"{}\"\n", ws.display()));
    person(&home, 21, "pending", SECOND_RULE);
    home
}

fn merge_second(w: &World, home: &Path, now: OffsetDateTime) -> Result<Outcome> {
    let plan = plan_with(home, &w.target, &w.dirs)?;
    let proof = PersonConfirmed::for_test(Action::HomeMerge {
        source: home.to_path_buf(),
        plan_sha256: plan.id(),
    });
    merge_with(home, &w.target, &w.dirs, &plan, &proof, now)
}

fn edit(home: &Path, n: u32, change: impl FnOnce(&mut Lesson)) {
    let path = lessons::dir(home).join(format!("{}.json", lesson_id(n)));
    let mut lesson = Lesson::load(&path).unwrap();
    change(&mut lesson);
    lesson.save(home).unwrap();
}

fn read_manifest_of(w: &World, id: &str) -> Manifest {
    super::super::undo::read_manifest(&w.target.join(apply::FOLDER).join(id)).unwrap()
}

fn group(n: u32, lesson: u32) -> Group {
    Group {
        id: lesson_id(n).parse().unwrap(),
        reverses: None,
        lesson: Some(lesson_id(lesson).parse().unwrap()),
        members: Vec::new(),
        created: NOW,
    }
}

#[test]
fn undo_straight_after_a_merge_puts_every_replaced_and_created_file_back() {
    let Rich { w, .. } = rich();
    let before = comparable(snapshot(&w.target));
    let ids_before = indexed(&w.target);
    let source_before = snapshot(&w.source);
    w.merge();
    assert_eq!(indexed(&w.target), ["s-gone", "s-kept", "s-present"]);
    let kept_log = fs::read(lessons::kept_log(&w.target)).unwrap();
    let out = undo_now(&w, None, false).unwrap();
    assert_eq!(out.id, MERGE_ID);
    assert!(out.forced.is_empty());
    assert_eq!(out.sessions_deleted, 2);
    same(&before, &comparable(snapshot(&w.target)));
    assert_eq!(indexed(&w.target), ids_before);
    assert_eq!(
        kept_log,
        fs::read(lessons::kept_log(&w.target)).unwrap(),
        "the kept log keeps the lines the merge appended"
    );
    assert!(w.target.join("format.json").exists(), "format.json stays");
    assert_eq!(config::home_format(&w.target).format, config::HOME_FORMAT);
    let manifest = read_manifest_of(&w, MERGE_ID);
    assert_eq!(manifest.state, "undone");
    assert!(manifest.undone.is_some());
    assert!(w
        .target
        .join("home-merge")
        .join(MERGE_ID)
        .join("files")
        .is_dir());
    assert_eq!(
        source_before,
        snapshot(&w.source),
        "the source is never touched"
    );
    let again = undo_plan(&w.target, None).unwrap_err().to_string();
    assert!(again.contains("no merge to undo"), "{again}");
}

#[test]
fn a_merge_that_stopped_partway_is_undone_the_same_way() {
    use std::os::unix::fs::PermissionsExt as _;
    let Rich { w, .. } = rich();
    let guard_dir = w.target.join("guard");
    let before = comparable(snapshot(&w.target));
    let ids_before = indexed(&w.target);
    let plan = w.plan();
    fs::set_permissions(&guard_dir, fs::Permissions::from_mode(0o500)).unwrap();
    let probe = guard_dir.join("probe");
    if fs::write(&probe, "").is_ok() {
        fs::remove_file(&probe).unwrap();
        fs::set_permissions(&guard_dir, fs::Permissions::from_mode(0o700)).unwrap();
        return;
    }
    let stopped = w.try_merge(&plan);
    let said = stopped.unwrap_err().to_string();
    assert!(said.contains("stopped partway"), "{said}");
    assert!(
        w.has_lesson(&w.target, 7),
        "lessons were written before the stop"
    );
    assert!(w.target.join("chips/alpha.md").exists());
    assert_eq!(read_manifest_of(&w, MERGE_ID).state, "applying");
    let result = undo_now(&w, None, false);
    fs::set_permissions(&guard_dir, fs::Permissions::from_mode(0o700)).unwrap();
    let out = result.unwrap();
    assert_eq!(out.id, MERGE_ID);
    same(&before, &comparable(snapshot(&w.target)));
    assert_eq!(indexed(&w.target), ids_before);
    assert_eq!(read_manifest_of(&w, MERGE_ID).state, "undone");
}

#[test]
fn a_lessons_pass_and_a_days_sessions_do_not_block_the_undo_and_stay() {
    let Rich { w, .. } = rich();
    let before = comparable(snapshot(&w.target));
    w.merge();
    for n in [7, 9] {
        edit(&w.target, n, |l| {
            l.links.group = Some(lesson_id(GROUP_A + n).parse().unwrap());
            l.seen.sessions += 4;
        });
    }
    let store = Store {
        groups: vec![
            group(GROUP_A + 7, 7),
            group(GROUP_A + 9, 9),
            group(GROUP_C, 1),
        ],
        ..Store::default()
    };
    store.save(&w.target).unwrap();
    let today = w.root.join("transcripts/today.jsonl");
    sessions(&w.target, &[("s-today", today.as_path())]);
    fs::create_dir_all(w.target.join("hook-state")).unwrap();
    fs::write(w.target.join("hook-state/claimed"), "1").unwrap();
    fs::create_dir_all(w.target.join("logs")).unwrap();
    fs::write(w.target.join("logs/hook.jsonl"), "{}\n").unwrap();
    let out = undo_now(&w, None, false).unwrap();
    assert!(out.forced.is_empty());
    assert_eq!(out.groups_cleaned, 2);
    let all = snapshot(&w.target);
    let mut after = comparable(all.clone());
    for kept in ["groups.json", "hook-state/", "hook-state/claimed"] {
        assert!(after.remove(kept).is_some(), "{kept} stays");
    }
    assert!(all.contains_key("logs/hook.jsonl"), "the hooks' log stays");
    same(&before, &after);
    assert_eq!(indexed(&w.target), ["s-present", "s-today"]);
    let store = Store::load(&w.target).unwrap();
    let linked: Vec<Option<String>> = store
        .groups
        .iter()
        .map(|g| g.lesson.map(|l| l.to_string()))
        .collect();
    assert_eq!(linked, [None, None, Some(lesson_id(1))]);
}

#[test]
fn undo_refuses_after_a_decision_changed_naming_the_lesson_and_force_goes_on() {
    let Rich { w, .. } = rich();
    let before = comparable(snapshot(&w.target));
    w.merge();
    edit(&w.target, 7, |l| l.status = Status::Kept);
    edit(&w.target, 9, |l| l.seen.sessions += 1);
    let frozen = snapshot(&w.target);
    let said = undo_now(&w, None, false).unwrap_err().to_string();
    assert!(
        said.contains(&format!("lessons/{}.json", lesson_id(7))),
        "{said}"
    );
    assert!(said.contains("status is now kept"), "{said}");
    assert!(said.contains("--force"), "{said}");
    assert!(!said.contains(&lesson_id(9)), "{said}");
    assert_eq!(frozen, snapshot(&w.target), "a refusal changes nothing");
    let out = undo_now(&w, None, true).unwrap();
    assert_eq!(out.forced.len(), 1);
    assert_eq!(out.forced[0].item, format!("lessons/{}.json", lesson_id(7)));
    assert!(!w.has_lesson(&w.target, 7));
    same(&before, &comparable(snapshot(&w.target)));
}

#[test]
fn an_edited_rule_or_a_changed_settings_file_also_blocks_the_undo() {
    let Rich { w, .. } = rich();
    w.merge();
    edit(&w.target, 7, |l| {
        l.rule = "A rule the person rewrote.".to_owned()
    });
    let config = w.target.join("config.toml");
    let mut text = fs::read_to_string(&config).unwrap();
    text.push_str("dream_at = \"04:45\"\n");
    fs::write(&config, &text).unwrap();
    let plan = undo_plan(&w.target, None).unwrap();
    let items: Vec<&str> = plan.changed.iter().map(|c| c.item.as_str()).collect();
    assert_eq!(items.len(), 2, "{items:?}");
    assert!(items.contains(&"config.toml"), "{items:?}");
    assert!(plan
        .changed
        .iter()
        .any(|c| c.reason.contains("rule was edited")));
    let said = undo_now(&w, None, false).unwrap_err().to_string();
    assert!(said.contains("config.toml"), "{said}");
    undo_now(&w, None, true).unwrap();
    assert!(!fs::read_to_string(&config).unwrap().contains("04:45"));
}

#[test]
fn two_merges_are_undone_newest_first_and_an_older_id_is_refused() {
    let Rich { w, .. } = rich();
    let original = comparable(snapshot(&w.target));
    w.merge();
    let middle = comparable(snapshot(&w.target));
    let second = second_source(&w);
    merge_second(&w, &second, LATER).unwrap();
    assert!(w.has_lesson(&w.target, 21));
    let said = undo_now(&w, Some(MERGE_ID), false).unwrap_err().to_string();
    assert!(said.contains(&format!("undo {LATER_ID} first")), "{said}");
    assert!(w.has_lesson(&w.target, 21));
    let said = undo_now(&w, Some("merge-19990101T000000Z"), false)
        .unwrap_err()
        .to_string();
    assert!(said.contains("has no merge"), "{said}");
    let out = undo_now(&w, None, false).unwrap();
    assert_eq!(out.id, LATER_ID);
    assert!(!w.has_lesson(&w.target, 21));
    same(&middle, &comparable(snapshot(&w.target)));
    let said = undo_now(&w, Some(LATER_ID), false).unwrap_err().to_string();
    assert!(said.contains("already undone"), "{said}");
    let out = undo_now(&w, Some(MERGE_ID), false).unwrap();
    assert_eq!(out.id, MERGE_ID);
    same(&original, &comparable(snapshot(&w.target)));
    assert!(undo_now(&w, None, false).is_err());
}

#[test]
fn a_second_merge_in_the_same_second_is_refused_before_it_can_overwrite_the_first() {
    let Rich { w, .. } = rich();
    w.merge();
    let second = second_source(&w);
    let said = merge_second(&w, &second, NOW).unwrap_err().to_string();
    assert!(said.contains("already exists"), "{said}");
    assert!(w
        .target
        .join("home-merge")
        .join(MERGE_ID)
        .join("manifest.json")
        .is_file());
    assert!(!w.has_lesson(&w.target, 21));
}

#[test]
fn a_copied_session_the_target_has_read_since_keeps_its_rows() {
    let Rich { w, kept, .. } = rich();
    w.merge();
    let mut index = Index::open(&w.target, false).unwrap();
    index
        .save_file_stats(
            &[(
                kept.to_string_lossy().into_owned(),
                crate::index::FileStat {
                    size: 1,
                    mtime_ns: 1,
                    inode: 1,
                    hash: "0".to_owned(),
                    parser: "test".to_owned(),
                    ignored: false,
                },
            )],
            &[],
        )
        .unwrap();
    drop(index);
    let out = undo_now(&w, None, false).unwrap();
    assert_eq!((out.sessions_deleted, out.sessions_kept), (1, 1));
    assert_eq!(indexed(&w.target), ["s-kept", "s-present"]);
    let index = Index::open_read_only(&w.target).unwrap();
    assert!(index.source("s-kept").unwrap().is_some());
    assert!(index.source("s-gone").unwrap().is_none());
}

#[test]
fn a_file_the_merge_skipped_is_not_the_undos_to_delete() {
    let Rich { w, .. } = rich();
    w.merge();
    let path = w
        .target
        .join("home-merge")
        .join(MERGE_ID)
        .join("manifest.json");
    let mut manifest: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    manifest["skipped"] = json!([{
        "item": format!("lessons/{}.json", lesson_id(7)),
        "reason": "the target already had it",
    }]);
    fs::write(&path, manifest.to_string()).unwrap();
    edit(&w.target, 7, |l| l.status = Status::Kept);
    let out = undo_now(&w, None, false).unwrap();
    assert!(out.forced.is_empty());
    assert!(!out.deleted.iter().any(|d| d.contains(&lesson_id(7))));
    assert_eq!(w.lesson(&w.target, 7).status, Status::Kept);
}

#[test]
fn a_missing_saved_copy_or_a_confirmation_for_another_merge_refuses_before_writing() {
    let Rich { w, .. } = rich();
    w.merge();
    let frozen = snapshot(&w.target);
    let wrong = undo(
        &w.target,
        None,
        false,
        &undo_proof("merge-19990101T000000Z"),
    )
    .unwrap_err()
    .to_string();
    assert!(wrong.contains("not for this undo"), "{wrong}");
    assert_eq!(frozen, snapshot(&w.target));
    let saved = w
        .target
        .join("home-merge")
        .join(MERGE_ID)
        .join("files/lessons")
        .join(format!("{}.json", lesson_id(3)));
    fs::remove_file(&saved).unwrap();
    let frozen = snapshot(&w.target);
    let said = undo_now(&w, None, true).unwrap_err().to_string();
    assert!(said.contains("saved copy"), "{said}");
    assert_eq!(frozen, snapshot(&w.target));
}

#[test]
fn a_held_lock_refuses_the_undo() {
    let Rich { w, .. } = rich();
    w.merge();
    let held = crate::ingest::lock_file(&w.target, crate::ingest::HOME_LOCK_FILE)
        .unwrap()
        .unwrap();
    let said = undo_now(&w, None, false).unwrap_err().to_string();
    assert!(said.contains("home.lock"), "{said}");
    drop(held);
    undo_now(&w, None, false).unwrap();
}

#[test]
fn doctor_lists_each_merge_copy_with_its_size_until_the_person_deletes_it() {
    let Rich { w, .. } = rich();
    let options = crate::doctor::ModelOptions::default();
    let report = crate::doctor::run_with_options(&w.target, &options);
    assert!(report.check("merge copies").is_none(), "{report}");
    w.merge();
    let report = crate::doctor::run_with_options(&w.target, &options);
    let row = report.check("merge copies").unwrap();
    assert_eq!(row.status, crate::doctor::Status::Ok);
    assert!(row.detail.contains(MERGE_ID), "{row:?}");
    assert!(row.detail.contains("applied"), "{row:?}");
    assert!(row.detail.contains("MiB"), "{row:?}");
    assert!(row.detail.contains("rm -r"), "{row:?}");
    undo_now(&w, None, false).unwrap();
    let report = crate::doctor::run_with_options(&w.target, &options);
    assert!(
        report
            .check("merge copies")
            .unwrap()
            .detail
            .contains("undone"),
        "{report}"
    );
    fs::remove_dir_all(w.target.join("home-merge")).unwrap();
    let report = crate::doctor::run_with_options(&w.target, &options);
    assert!(report.check("merge copies").is_none(), "{report}");
}
