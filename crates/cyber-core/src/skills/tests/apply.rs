use std::fs;
use std::time::{Duration, SystemTime};

use serde_json::json;

use super::super::read::parse_settings;
use super::super::write::{self, set_many_waiting};
use super::*;
use crate::person_log::Entry;

const WORK_LOADOUT: &str = "web";

fn hash() -> String {
    "a".repeat(64)
}

fn request(loadout: &str, hidden: &[&str]) -> ManyRequest {
    ManyRequest {
        loadout: loadout.to_owned(),
        hash: hash(),
        hidden: hidden.iter().map(|s| (*s).to_owned()).collect(),
    }
}

fn proof_apply(request: &ManyRequest) -> PersonConfirmed {
    PersonConfirmed::for_test(Action::LoadoutApply {
        agent: RowAgent::ClaudeCode,
        profile: "default".into(),
        loadout: request.loadout.clone(),
        hash: request.hash.clone(),
    })
}

fn canonical(text: &str) -> String {
    let tree = parse_settings(text.as_bytes()).unwrap();
    let mut out = String::new();
    tree.write(&mut out, 0);
    out.push('\n');
    out
}

impl World {
    fn with_skills(names: &[&str]) -> World {
        let w = World::new();
        for name in names {
            w.skill(".claude", name, None);
        }
        w
    }

    fn apply(&self, request: &ManyRequest) -> Result<SetMany, SkillError> {
        let plan = plan_set_many(&self.ctx, &self.target(), request)?;
        set_many(
            &self.ctx,
            &self.target(),
            request,
            &plan.expected,
            proof_apply(request),
        )
    }

    fn undo_loadout(&self) -> Result<LoadoutUndone, SkillError> {
        let plan = plan_undo_loadout(&self.ctx, &self.target())?;
        let proof = PersonConfirmed::for_test(plan.action());
        undo_loadout(&self.ctx, &self.target(), &plan.expected, proof)
    }

    fn applied(&self) -> LoadoutRecord {
        applied_loadout(&self.ctx.home, "default").expect("a loadout is applied")
    }
}

fn befores(record: &LoadoutRecord) -> Vec<(&str, Option<SkillValue>)> {
    record
        .skills
        .iter()
        .map(|s| (s.skill.as_str(), s.before))
        .collect()
}

#[test]
fn apply_then_undo_leaves_a_formatted_settings_file_byte_for_byte() {
    let w = World::with_skills(&["a", "b"]);
    let original = canonical("{\"model\": \"opus\", \"env\": {\"TOKEN\": \"secret\"}}");
    w.write_settings(&original);
    let done = w
        .apply(&request(WORK_LOADOUT, &["a", "b", "design"]))
        .unwrap();
    assert_eq!(done.off, ["a", "b", "design"]);
    assert_eq!(done.undo, UndoStatus::Recorded);
    assert_eq!(
        json(&w.read_settings())["skillOverrides"],
        json("{\"a\": \"off\", \"b\": \"off\", \"design\": \"off\"}")
    );
    let record = w.applied();
    assert_eq!(record.v, 2);
    assert!(record.added_parent);
    let undone = w.undo_loadout().unwrap();
    assert_eq!(undone.restored, ["a", "b", "design"]);
    assert!(undone.left_alone.is_empty());
    assert_eq!(w.read_settings(), original);
    assert!(!record_path(&w.ctx.home, "default").exists());
}

#[test]
fn apply_then_undo_on_an_existing_object_puts_each_key_back_as_it_was() {
    let w = World::with_skills(&["a", "b"]);
    let original =
        canonical("{\"skillOverrides\": {\"zed\": \"off\", \"a\": \"on\"}, \"model\": \"opus\"}");
    w.write_settings(&original);
    w.apply(&request(WORK_LOADOUT, &["a", "b"])).unwrap();
    let record = w.applied();
    assert_eq!(befores(&record), [("a", Some(SkillValue::On)), ("b", None)]);
    assert!(!record.added_parent);
    assert_eq!(
        json(&w.read_settings())["skillOverrides"],
        json("{\"zed\": \"off\", \"a\": \"off\", \"b\": \"off\"}")
    );
    w.undo_loadout().unwrap();
    assert_eq!(w.read_settings(), original);
}

#[test]
fn apply_on_a_file_not_in_the_writers_form_keeps_the_same_keys_and_values() {
    let w = World::with_skills(&["a"]);
    w.write_settings("{\"permissions\":{\"allow\":[\"Bash(ls:*)\"]},   \"model\":\"opus\"}");
    let before = json(&w.read_settings());
    let plan = plan_set_many(&w.ctx, &w.target(), &request(WORK_LOADOUT, &["a"])).unwrap();
    assert!(plan.reformats);
    assert!(plan.shown.contains("This also reformats the file."));
    w.apply(&request(WORK_LOADOUT, &["a"])).unwrap();
    w.undo_loadout().unwrap();
    assert_eq!(json(&w.read_settings()), before);
}

#[test]
fn a_missing_file_is_created_and_undo_leaves_an_empty_object() {
    let w = World::with_skills(&["a"]);
    assert!(!w.settings().exists());
    let plan = plan_set_many(&w.ctx, &w.target(), &request(WORK_LOADOUT, &["a"])).unwrap();
    assert!(plan
        .shown
        .contains("The file doesn't exist yet; cyber creates it."));
    w.apply(&request(WORK_LOADOUT, &["a"])).unwrap();
    assert_eq!(
        json(&w.read_settings()),
        json("{\"skillOverrides\": {\"a\": \"off\"}}")
    );
    w.undo_loadout().unwrap();
    assert_eq!(json(&w.read_settings()), json("{}"));
}

#[test]
fn a_skill_already_off_is_left_out_of_the_record_and_stays_off_after_undo() {
    let w = World::with_skills(&["a", "b"]);
    w.write_settings("{\"skillOverrides\": {\"b\": \"off\"}}");
    let plan = plan_set_many(&w.ctx, &w.target(), &request(WORK_LOADOUT, &["a", "b"])).unwrap();
    assert_eq!(plan.off, ["a"]);
    assert_eq!(plan.already_off, ["b"]);
    w.apply(&request(WORK_LOADOUT, &["a", "b"])).unwrap();
    assert_eq!(befores(&w.applied()), [("a", None)]);
    w.undo_loadout().unwrap();
    assert_eq!(
        json(&w.read_settings()),
        json("{\"skillOverrides\": {\"b\": \"off\"}}")
    );
}

#[test]
fn a_loadout_that_switches_nothing_off_writes_nothing() {
    let w = World::with_skills(&["a"]);
    w.write_settings("{\"skillOverrides\": {\"a\": \"off\"}}");
    let err = plan_set_many(&w.ctx, &w.target(), &request(WORK_LOADOUT, &["a"])).unwrap_err();
    assert!(
        matches!(err, SkillError::NothingToSwitchOff { .. }),
        "{err}"
    );
    assert!(err.to_string().contains("switches no skill off"), "{err}");
    let err = plan_set_many(&w.ctx, &w.target(), &request(WORK_LOADOUT, &[])).unwrap_err();
    assert!(
        matches!(err, SkillError::NothingToSwitchOff { .. }),
        "{err}"
    );
    assert!(!record_path(&w.ctx.home, "default").exists());
}

#[test]
fn a_skill_set_cannot_switch_off_is_refused_by_the_writer() {
    let w = World::with_skills(&["a", "folder-b", "words"]);
    w.skill(".claude", "differs", Some("other-name"));
    w.write_settings("{\"skillOverrides\": {\"words\": \"name-only\"}}");
    let differs = plan_set_many(
        &w.ctx,
        &w.target(),
        &request(WORK_LOADOUT, &["a", "differs"]),
    );
    assert!(
        matches!(differs, Err(SkillError::NameDiffers { .. })),
        "{differs:?}"
    );
    let words = plan_set_many(&w.ctx, &w.target(), &request(WORK_LOADOUT, &["a", "words"]));
    assert!(matches!(words, Err(SkillError::Fixed { .. })), "{words:?}");
    let missing = plan_set_many(
        &w.ctx,
        &w.target(),
        &request(WORK_LOADOUT, &["a", "nowhere"]),
    );
    assert!(
        matches!(missing, Err(SkillError::NotFound { .. })),
        "{missing:?}"
    );
    assert!(!record_path(&w.ctx.home, "default").exists());
}

#[test]
fn the_record_is_the_second_form_with_one_line_in_the_person_log() {
    let w = World::with_skills(&["a"]);
    w.write_settings("{\"skillOverrides\": {\"a\": \"on\"}}");
    let done = w.apply(&request(WORK_LOADOUT, &["a", "design"])).unwrap();
    assert_eq!(done.log_error, None);
    let path = record_path(&w.ctx.home, "default");
    let record = json(&fs::read_to_string(&path).unwrap());
    assert_eq!(record["v"], 2);
    assert_eq!(record["agent"], "claude-code");
    assert_eq!(record["profile"], "default");
    assert_eq!(record["loadout"], WORK_LOADOUT);
    assert_eq!(record["hash"], hash());
    assert_eq!(record["added_parent"], false);
    assert_eq!(
        record["skills"],
        json!([
            {"skill": "a", "before": "on", "after": "off"},
            {"skill": "design", "before": null, "after": "off"}
        ])
    );
    assert!(record["at"].is_string());
    assert_eq!(record.as_object().unwrap().len(), 8);
    assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
    let lines = crate::person_log::read(&w.ctx.home);
    assert_eq!(lines.len(), 1);
    assert_eq!(
        lines[0].entry,
        Entry::LoadoutApply {
            profile: "default".into(),
            loadout: WORK_LOADOUT.into(),
            hash: hash(),
            skills: 2,
        }
    );
    assert_eq!(lines[0].entry.target(), "claude-code/default/web");
    w.undo_loadout().unwrap();
    let lines = crate::person_log::read(&w.ctx.home);
    assert_eq!(lines.len(), 2);
    assert_eq!(
        lines[1].entry,
        Entry::LoadoutUndo {
            profile: "default".into(),
            loadout: WORK_LOADOUT.into(),
            hash: hash(),
            skills: 2,
        }
    );
}

#[test]
fn a_second_apply_restores_the_first_lists_skills_and_keeps_the_first_before_values() {
    let w = World::with_skills(&["a", "b", "c", "d"]);
    let original = canonical("{\"skillOverrides\": {\"a\": \"on\"}, \"model\": \"opus\"}");
    w.write_settings(&original);
    w.apply(&request("web", &["a", "b", "c"])).unwrap();
    let plan = plan_set_many(&w.ctx, &w.target(), &request("ios", &["a", "d"])).unwrap();
    assert_eq!(plan.replaces.as_deref(), Some("web"));
    assert_eq!(plan.off, ["a", "d"]);
    assert_eq!(plan.restored, ["b", "c"]);
    let done = w.apply(&request("ios", &["a", "d"])).unwrap();
    assert_eq!(done.off, ["a", "d"]);
    assert_eq!(done.restored, ["b", "c"]);
    let record = w.applied();
    assert_eq!(record.loadout, "ios");
    assert_eq!(befores(&record), [("a", Some(SkillValue::On)), ("d", None)]);
    assert_eq!(
        json(&w.read_settings())["skillOverrides"],
        json("{\"a\": \"off\", \"d\": \"off\"}")
    );
    w.undo_loadout().unwrap();
    assert_eq!(w.read_settings(), original);
}

#[test]
fn a_second_apply_keeps_the_parent_the_first_added_so_undo_returns_to_the_start() {
    let w = World::with_skills(&["a", "b"]);
    let original = canonical("{\"model\": \"opus\"}");
    w.write_settings(&original);
    w.apply(&request("web", &["a"])).unwrap();
    assert!(w.applied().added_parent);
    w.apply(&request("ios", &["b"])).unwrap();
    assert!(w.applied().added_parent);
    w.undo_loadout().unwrap();
    assert_eq!(w.read_settings(), original);
}

#[test]
fn a_second_apply_leaves_a_skill_the_person_changed_since_and_names_it() {
    let w = World::with_skills(&["a", "b", "c"]);
    w.apply(&request("web", &["a", "b"])).unwrap();
    w.write_settings("{\"skillOverrides\": {\"a\": \"on\", \"b\": \"off\"}}");
    let plan = plan_set_many(&w.ctx, &w.target(), &request("ios", &["c"])).unwrap();
    assert_eq!(plan.restored, ["b"]);
    assert_eq!(plan.left_alone, ["a"]);
    let done = w.apply(&request("ios", &["c"])).unwrap();
    assert_eq!(done.left_alone, ["a"]);
    assert_eq!(
        json(&w.read_settings())["skillOverrides"],
        json("{\"a\": \"on\", \"c\": \"off\"}")
    );
}

#[test]
fn a_second_apply_replacing_a_one_skill_record_says_so() {
    let w = World::with_skills(&["a"]);
    w.set("design", SkillValue::Off).unwrap();
    let plan = plan_set_many(&w.ctx, &w.target(), &request(WORK_LOADOUT, &["a"])).unwrap();
    assert!(plan.replaces.is_none());
    assert_eq!(plan.replaces_skill.as_deref(), Some("design"));
    assert!(plan
        .shown
        .contains("This replaces the undo of your last cyber skills set (design)."));
    w.apply(&request(WORK_LOADOUT, &["a"])).unwrap();
    assert_eq!(w.applied().skills.len(), 1);
}

#[test]
fn undo_leaves_a_skill_the_person_changed_since_and_names_it() {
    let w = World::with_skills(&["a", "b"]);
    w.apply(&request(WORK_LOADOUT, &["a", "b"])).unwrap();
    w.write_settings("{\"skillOverrides\": {\"a\": \"on\", \"b\": \"off\"}}");
    let plan = plan_undo_loadout(&w.ctx, &w.target()).unwrap();
    assert_eq!(plan.restored, ["b"]);
    assert_eq!(plan.left_alone, ["a"]);
    let undone = w.undo_loadout().unwrap();
    assert_eq!(undone.restored, ["b"]);
    assert_eq!(undone.left_alone, ["a"]);
    assert_eq!(
        json(&w.read_settings()),
        json("{\"skillOverrides\": {\"a\": \"on\"}}")
    );
    assert!(!record_path(&w.ctx.home, "default").exists());
}

#[test]
fn undo_when_every_skill_changed_writes_no_file_and_drops_the_record() {
    let w = World::with_skills(&["a"]);
    w.apply(&request(WORK_LOADOUT, &["a"])).unwrap();
    w.write_settings("{\"skillOverrides\": {}}");
    let before = w.read_settings();
    let undone = w.undo_loadout().unwrap();
    assert!(undone.restored.is_empty());
    assert_eq!(undone.left_alone, ["a"]);
    assert_eq!(w.read_settings(), before);
    assert!(!record_path(&w.ctx.home, "default").exists());
}

#[test]
fn a_one_skill_record_is_still_read_and_undone_and_is_not_a_loadout() {
    let w = World::new();
    w.set("design", SkillValue::Off).unwrap();
    assert!(matches!(
        undo_record(&w.ctx.home, &w.target()),
        Ok(Some(StoredRecord::One(_)))
    ));
    assert!(applied_loadout(&w.ctx.home, "default").is_none());
    let err = plan_undo_loadout(&w.ctx, &w.target()).unwrap_err();
    assert!(matches!(err, SkillError::NoLoadoutApplied { .. }), "{err}");
    assert_eq!(
        err.to_string(),
        "cyber: no loadout is applied in Claude Code (default); nothing undone."
    );
    w.undo().unwrap();
    assert_eq!(json(&w.read_settings()), json("{}"));
    assert!(matches!(
        plan_undo_loadout(&w.ctx, &w.target()),
        Err(SkillError::NoLoadoutApplied { .. })
    ));
}

const APPLIED_LINE: &str =
    "cyber: loadout web is applied in Claude Code (default); undo it with cyber loadout apply --undo first.";

#[test]
fn skills_set_and_undo_refuse_while_a_loadout_is_applied() {
    let w = World::with_skills(&["a"]);
    w.apply(&request(WORK_LOADOUT, &["a"])).unwrap();
    let file = w.read_settings();
    let record = fs::read(record_path(&w.ctx.home, "default")).unwrap();
    for value in [SkillValue::On, SkillValue::Off] {
        let err = plan_set(&w.ctx, &w.target(), "design", value).unwrap_err();
        assert_eq!(err.to_string(), APPLIED_LINE);
        let err = w.set("design", value).unwrap_err();
        assert_eq!(err.to_string(), APPLIED_LINE);
    }
    let err = plan_undo(&w.ctx, &w.target()).unwrap_err();
    assert_eq!(err.to_string(), APPLIED_LINE);
    let proof = PersonConfirmed::for_test(Action::SkillUndo {
        agent: RowAgent::ClaudeCode,
        profile: "default".into(),
        skill: "a".into(),
        before: None,
        after: Some(SkillValue::Off),
    });
    let err = undo(&w.ctx, &w.target(), &w.expected(), proof).unwrap_err();
    assert_eq!(err.to_string(), APPLIED_LINE);
    assert_eq!(w.read_settings(), file);
    assert_eq!(
        fs::read(record_path(&w.ctx.home, "default")).unwrap(),
        record
    );
}

#[test]
fn a_loadout_applied_between_the_question_and_the_yes_stops_a_skills_set() {
    let w = World::new();
    let plan = plan_set(&w.ctx, &w.target(), "design", SkillValue::Off).unwrap();
    w.apply(&request(WORK_LOADOUT, &["design"])).unwrap();
    let file = w.read_settings();
    let err = set(
        &w.ctx,
        &w.target(),
        "design",
        SkillValue::Off,
        &plan.expected,
        proof_set("design", SkillValue::Off),
    )
    .unwrap_err();
    assert_eq!(err.to_string(), APPLIED_LINE);
    assert_eq!(w.read_settings(), file);
}

#[test]
fn a_loadout_record_is_kept_by_the_sweep_however_old_and_a_one_skill_record_is_not() {
    let w = World::with_skills(&["a"]);
    w.apply(&request(WORK_LOADOUT, &["a"])).unwrap();
    let record = record_path(&w.ctx.home, "default");
    let long_ago = SystemTime::now() + Duration::from_secs(400 * 86_400);
    sweep(&w.ctx.home, long_ago);
    assert!(record.exists(), "a loadout record is kept");
    assert!(lock_path(&w.ctx.home, "default").exists());
    w.undo_loadout().unwrap();
    w.set("design", SkillValue::Off).unwrap();
    assert!(
        super::swept_soon(&record, || sweep(&w.ctx.home, long_ago)),
        "a one-skill record is swept"
    );
}

#[test]
fn a_proof_for_another_loadout_hash_profile_or_action_is_refused() {
    let w = World::with_skills(&["a"]);
    let req = request(WORK_LOADOUT, &["a"]);
    let plan = plan_set_many(&w.ctx, &w.target(), &req).unwrap();
    let wrong = [
        Action::LoadoutApply {
            agent: RowAgent::ClaudeCode,
            profile: "default".into(),
            loadout: "ios".into(),
            hash: hash(),
        },
        Action::LoadoutApply {
            agent: RowAgent::ClaudeCode,
            profile: "default".into(),
            loadout: WORK_LOADOUT.into(),
            hash: "b".repeat(64),
        },
        Action::LoadoutApply {
            agent: RowAgent::ClaudeCode,
            profile: "work".into(),
            loadout: WORK_LOADOUT.into(),
            hash: hash(),
        },
        Action::LoadoutApply {
            agent: RowAgent::Codex,
            profile: "default".into(),
            loadout: WORK_LOADOUT.into(),
            hash: hash(),
        },
        Action::SkillSet {
            agent: RowAgent::ClaudeCode,
            profile: "default".into(),
            name: "a".into(),
            value: SkillValue::Off,
        },
    ];
    for action in wrong {
        let err = set_many(
            &w.ctx,
            &w.target(),
            &req,
            &plan.expected,
            PersonConfirmed::for_test(action),
        )
        .unwrap_err();
        assert_eq!(err, SkillError::WrongLoadoutProof);
    }
    assert!(!w.settings().exists());
    assert!(!record_path(&w.ctx.home, "default").exists());
    w.apply(&req).unwrap();
    let plan = plan_undo_loadout(&w.ctx, &w.target()).unwrap();
    let wrong_undo = [
        Action::LoadoutUndo {
            agent: RowAgent::ClaudeCode,
            profile: "default".into(),
            loadout: "ios".into(),
            record_sha256: plan.record_sha256.clone(),
        },
        Action::LoadoutUndo {
            agent: RowAgent::ClaudeCode,
            profile: "default".into(),
            loadout: WORK_LOADOUT.into(),
            record_sha256: "0".repeat(64),
        },
        Action::LoadoutUndo {
            agent: RowAgent::ClaudeCode,
            profile: "work".into(),
            loadout: WORK_LOADOUT.into(),
            record_sha256: plan.record_sha256.clone(),
        },
    ];
    let file = w.read_settings();
    for action in wrong_undo {
        let err = undo_loadout(
            &w.ctx,
            &w.target(),
            &plan.expected,
            PersonConfirmed::for_test(action),
        )
        .unwrap_err();
        assert!(
            matches!(
                err,
                SkillError::WrongLoadoutProof | SkillError::RecordChanged { .. }
            ),
            "{err}"
        );
    }
    assert_eq!(w.read_settings(), file);
    assert!(record_path(&w.ctx.home, "default").exists());
}

#[test]
fn a_file_changed_since_the_question_is_never_overwritten_by_apply_or_undo() {
    let w = World::with_skills(&["a"]);
    w.write_settings("{\"model\": \"opus\"}");
    let req = request(WORK_LOADOUT, &["a"]);
    let plan = plan_set_many(&w.ctx, &w.target(), &req).unwrap();
    w.write_settings("{\"model\": \"sonnet\"}");
    let err = set_many(&w.ctx, &w.target(), &req, &plan.expected, proof_apply(&req)).unwrap_err();
    assert!(matches!(err, SkillError::Changed { .. }), "{err}");
    assert_eq!(json(&w.read_settings()), json("{\"model\": \"sonnet\"}"));
    assert!(!record_path(&w.ctx.home, "default").exists());
    w.apply(&req).unwrap();
    let plan = plan_undo_loadout(&w.ctx, &w.target()).unwrap();
    let mut edited = w.read_settings();
    edited.push('\n');
    w.write_settings(&edited);
    let proof = PersonConfirmed::for_test(plan.action());
    let err = undo_loadout(&w.ctx, &w.target(), &plan.expected, proof).unwrap_err();
    assert!(matches!(err, SkillError::Changed { .. }), "{err}");
    assert!(record_path(&w.ctx.home, "default").exists());
}

#[test]
fn an_undo_record_replaced_after_the_question_is_refused() {
    let w = World::with_skills(&["a", "b"]);
    w.apply(&request("web", &["a"])).unwrap();
    let plan = plan_undo_loadout(&w.ctx, &w.target()).unwrap();
    w.apply(&request("ios", &["b"])).unwrap();
    let proof = PersonConfirmed::for_test(plan.action());
    let err = undo_loadout(&w.ctx, &w.target(), &w.expected(), proof).unwrap_err();
    assert!(matches!(err, SkillError::RecordChanged { .. }), "{err}");
    assert!(record_path(&w.ctx.home, "default").exists());
}

#[test]
fn a_busy_lock_stops_apply_without_writing() {
    let w = World::with_skills(&["a"]);
    let req = request(WORK_LOADOUT, &["a"]);
    let plan = plan_set_many(&w.ctx, &w.target(), &req).unwrap();
    let held = write::lock(&w.ctx.home, "default", Duration::from_secs(1)).unwrap();
    let err = set_many_waiting(
        &w.ctx,
        &w.target(),
        &req,
        &plan.expected,
        proof_apply(&req),
        Duration::from_millis(200),
    )
    .unwrap_err();
    assert!(matches!(err, SkillError::Busy { .. }), "{err}");
    assert!(!w.settings().exists());
    drop(held);
    assert!(w.apply(&req).is_ok());
}

#[test]
fn a_record_that_cannot_be_written_is_reported_and_leaves_no_record() {
    let w = World::with_skills(&["a"]);
    FAIL_RECORD.with(|f| f.set(true));
    let done = w.apply(&request(WORK_LOADOUT, &["a"])).unwrap();
    assert!(matches!(done.undo, UndoStatus::Failed(_)));
    assert!(!record_path(&w.ctx.home, "default").exists());
}

#[test]
fn only_claude_code_takes_a_loadout() {
    let w = World::new();
    let target = Target {
        agent: RowAgent::Codex,
        profile: "default".into(),
    };
    let err = plan_set_many(&w.ctx, &target, &request(WORK_LOADOUT, &["design"])).unwrap_err();
    assert!(
        matches!(err, SkillError::Unsupported(RowAgent::Codex)),
        "{err}"
    );
}

fn record_json(edit: impl FnOnce(&mut serde_json::Value)) -> String {
    let mut value = json!({
        "v": 2,
        "at": "2026-12-13T09:30:00Z",
        "agent": "claude-code",
        "profile": "default",
        "loadout": "web",
        "hash": hash(),
        "skills": [
            {"skill": "a", "before": null, "after": "off"},
            {"skill": "b", "before": "on", "after": "off"}
        ],
        "added_parent": false,
    });
    edit(&mut value);
    value.to_string()
}

fn reads(w: &World, body: &str) -> bool {
    write_record(w, body);
    matches!(
        undo_record(&w.ctx.home, &w.target()),
        Ok(Some(StoredRecord::Loadout(_)))
    )
}

#[test]
fn the_second_forms_valid_records_read() {
    let w = World::new();
    assert!(reads(&w, &record_json(|_| {})));
    assert!(reads(
        &w,
        &record_json(|v| v["added_parent"] = json!(false))
    ));
    assert!(reads(
        &w,
        &record_json(|v| {
            v["skills"] = json!([{"skill": "a", "before": null, "after": "off"}]);
            v["added_parent"] = json!(true);
        })
    ));
    let Ok(Some(StoredRecord::Loadout(record))) = undo_record(&w.ctx.home, &w.target()) else {
        panic!("a loadout record");
    };
    assert_eq!(record.loadout, "web");
    assert_eq!(record.hash, hash());
    assert_eq!(record.skills.len(), 1);
}

#[test]
fn the_second_forms_validity_rules_each_refuse_a_bad_record() {
    let w = World::new();
    let bad: Vec<(&str, String)> = vec![
        ("v is 1", record_json(|v| v["v"] = json!(1))),
        ("v is 3", record_json(|v| v["v"] = json!(3))),
        ("v is text", record_json(|v| v["v"] = json!("2"))),
        ("no skills", record_json(|v| v["skills"] = json!([]))),
        (
            "a skill twice",
            record_json(|v| {
                v["skills"] = json!([
                    {"skill": "a", "before": null, "after": "off"},
                    {"skill": "a", "before": "on", "after": "off"}
                ])
            }),
        ),
        (
            "after is on",
            record_json(|v| v["skills"][0]["after"] = json!("on")),
        ),
        (
            "after is absent",
            record_json(|v| v["skills"][0]["after"] = json!(null)),
        ),
        (
            "off to off",
            record_json(|v| v["skills"][0]["before"] = json!("off")),
        ),
        (
            "a value cyber never writes",
            record_json(|v| v["skills"][0]["before"] = json!("name-only")),
        ),
        (
            "a skill with no name",
            record_json(|v| v["skills"][0]["skill"] = json!("")),
        ),
        (
            "added_parent with an explicit before",
            record_json(|v| v["added_parent"] = json!(true)),
        ),
        ("an unknown field", record_json(|v| v["extra"] = json!(1))),
        (
            "an unknown field in a skill",
            record_json(|v| v["skills"][0]["extra"] = json!(1)),
        ),
        (
            "no hash",
            record_json(|v| {
                v.as_object_mut().unwrap().remove("hash");
            }),
        ),
        (
            "no before in a skill",
            record_json(|v| {
                v["skills"][0].as_object_mut().unwrap().remove("before");
            }),
        ),
        (
            "no after in a skill",
            record_json(|v| {
                v["skills"][0].as_object_mut().unwrap().remove("after");
            }),
        ),
        ("a short hash", record_json(|v| v["hash"] = json!("abc"))),
        (
            "an upper-case hash",
            record_json(|v| v["hash"] = json!("A".repeat(64))),
        ),
        (
            "a loadout name that is not one",
            record_json(|v| v["loadout"] = json!("Web Front")),
        ),
        (
            "another profile",
            record_json(|v| v["profile"] = json!("work")),
        ),
        (
            "another agent",
            record_json(|v| v["agent"] = json!("codex")),
        ),
        ("not a time", record_json(|v| v["at"] = json!("soon"))),
        ("not an object", "[]".to_owned()),
        ("not json", "{".to_owned()),
    ];
    for (why, body) in bad {
        write_record(&w, &body);
        assert!(
            matches!(
                undo_record(&w.ctx.home, &w.target()),
                Err(SkillError::BadRecord { .. })
            ),
            "{why}: {body}"
        );
        assert!(applied_loadout(&w.ctx.home, "default").is_none(), "{why}");
    }
}

#[test]
fn a_bad_loadout_record_does_not_block_a_skills_set_and_cannot_be_undone_as_a_loadout() {
    let w = World::new();
    write_record(&w, &record_json(|v| v["v"] = json!(3)));
    assert!(matches!(
        plan_undo_loadout(&w.ctx, &w.target()),
        Err(SkillError::BadRecord { .. })
    ));
    assert!(matches!(
        plan_undo(&w.ctx, &w.target()),
        Err(SkillError::BadRecord { .. })
    ));
    w.set("design", SkillValue::Off).unwrap();
    assert!(matches!(
        undo_record(&w.ctx.home, &w.target()),
        Ok(Some(StoredRecord::One(_)))
    ));
}
