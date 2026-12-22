use std::time::SystemTime;

use serde_json::{json, Value};

use super::*;
use crate::dream::tests::Setup;

fn lesson(status: &str, title: &str, rule: &str, extra: Value) -> Lesson {
    let mut record = json!({
        "id": Ulid::generate().to_string(),
        "kind": "correction",
        "key": "k",
        "title": title,
        "rule": rule,
        "target": null,
        "evidence": [],
        "seen": {"sessions": 2, "profiles": [], "first": "2026-11-10T10:00:00Z", "last": "2026-11-10T10:00:00Z"},
        "status": status,
        "closed_sessions": 0,
        "created": "2026-11-10T10:00:00Z",
        "updated": "2026-11-10T10:00:00Z"
    });
    for (k, v) in extra.as_object().unwrap() {
        record[k] = v.clone();
    }
    serde_json::from_value(record).expect("a lesson")
}

fn age(home: &Path) {
    let old = SystemTime::now() - Duration::from_secs(3600);
    fs::File::open(dir(home))
        .unwrap()
        .set_modified(old)
        .unwrap();
}

fn reads() -> (usize, usize) {
    READS.with(std::cell::Cell::get)
}

fn reset() {
    READS.with(|r| r.set((0, 0)));
}

fn many(home: &Path) {
    for n in 0..400 {
        let status = if n % 10 == 0 { "kept" } else { "declined" };
        lesson(
            status,
            &format!("t{n}"),
            &format!("Rule number {n}."),
            json!({}),
        )
        .save(home)
        .unwrap();
    }
    age(home);
}

#[test]
fn a_warm_cache_decodes_no_lesson_and_a_save_a_delete_or_a_new_build_rebuilds_once() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    many(home);
    reset();
    let first = view_with(home, "b1", true);
    assert_eq!(reads().0, 400, "a miss reads every record");
    assert_eq!(first.rules(None, &SessionScope::person()).len(), 40);
    reset();
    let served = view_with(home, "b1", true);
    assert_eq!(reads().0, 0, "a warm cache decodes none");
    assert_eq!(served, first);

    lesson("kept", "new", "A new rule.", json!({}))
        .save(home)
        .unwrap();
    assert!(!cache_path(home).exists());
    age(home);
    reset();
    assert_eq!(
        view_with(home, "b1", true)
            .rules(None, &SessionScope::person())
            .len(),
        41
    );
    assert_eq!(reads().0, 401);
    reset();
    view_with(home, "b1", true);
    assert_eq!(reads().0, 0);

    let gone = json_files(&dir(home)).unwrap().remove(0);
    fs::remove_file(gone).unwrap();
    age(home);
    reset();
    view_with(home, "b1", true);
    assert_eq!(reads().0, 400, "a delete is a miss");
    age(home);
    view_with(home, "b1", true);
    reset();
    view_with(home, "b1", true);
    assert_eq!(reads().0, 0);

    reset();
    view_with(home, "b2", true);
    assert_eq!(reads().0, 400, "a new build is a miss");
}

#[test]
fn a_cache_inside_the_racy_window_or_with_a_changed_ctime_is_rebuilt() {
    use std::os::unix::fs::PermissionsExt as _;
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    for n in 0..5 {
        lesson("kept", "t", &format!("Rule {n}."), json!({}))
            .save(home)
            .unwrap();
    }
    view_with(home, "b", true);
    reset();
    view_with(home, "b", true);
    assert_eq!(reads().0, 5, "the racy window is not served");

    age(home);
    view_with(home, "b", true);
    reset();
    view_with(home, "b", true);
    assert_eq!(reads().0, 0);
    let mode = fs::metadata(dir(home)).unwrap().permissions().mode();
    fs::set_permissions(dir(home), fs::Permissions::from_mode(mode ^ 0o010)).unwrap();
    fs::set_permissions(dir(home), fs::Permissions::from_mode(mode)).unwrap();
    reset();
    view_with(home, "b", true);
    assert_eq!(reads().0, 5, "a changed ctime is a miss");
}

#[test]
fn the_racy_rule_goes_by_when_the_stamp_was_taken_not_when_the_file_was_written() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    lesson("kept", "t", "A rule.", json!({}))
        .save(home)
        .unwrap();
    let near = SystemTime::now() - Duration::from_secs(1);
    fs::File::open(dir(home))
        .unwrap()
        .set_modified(near)
        .unwrap();
    view_with(home, "b", true);
    let long_ago = SystemTime::now() - Duration::from_secs(3600);
    fs::File::open(cache_path(home))
        .unwrap()
        .set_modified(long_ago)
        .unwrap();
    reset();
    view_with(home, "b", true);
    assert_eq!(reads().0, 1, "a stamp taken inside the window is a miss");

    age(home);
    view_with(home, "b", true);
    reset();
    view_with(home, "b", true);
    assert_eq!(reads().0, 0);
}

#[test]
fn a_prompt_miss_a_missing_folder_and_an_unwritable_cache_write_nothing_and_still_answer() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    assert!(view_with(home, "b", true)
        .rules(None, &SessionScope::person())
        .is_empty());
    assert!(!home.join("cache").exists(), "no lessons folder, no cache");

    lesson("kept", "t", "A rule.", json!({}))
        .save(home)
        .unwrap();
    age(home);
    assert_eq!(
        view_with(home, "b", false)
            .rules(None, &SessionScope::person())
            .len(),
        1
    );
    assert!(!cache_path(home).exists(), "a prompt does not write");

    fs::write(home.join("cache"), "a file where the folder goes").unwrap();
    assert_eq!(
        view_with(home, "b", true)
            .rules(None, &SessionScope::person())
            .len(),
        1
    );

    fs::remove_file(home.join("cache")).unwrap();
    fs::create_dir(home.join("cache")).unwrap();
    fs::write(cache_path(home), "{not json").unwrap();
    assert_eq!(
        view_with(home, "b", true)
            .rules(None, &SessionScope::person())
            .len(),
        1
    );
    assert!(serde_json::from_slice::<Value>(&fs::read(cache_path(home)).unwrap()).is_ok());
}

#[test]
fn the_ask_and_the_rules_from_the_cache_equal_those_from_the_lessons() {
    let s = Setup::new();
    let home = s.home.path();
    let notes = s.workspace.path().join("notes");
    fs::create_dir_all(&notes).unwrap();
    let standing = lesson(
        "kept",
        "Use pnpm",
        "Use pnpm,  never npm.",
        json!({"scope": "workspace", "target": {"note": "notes/A.md"}, "terms": ["pnpm"]}),
    );
    let removed = lesson(
        "kept",
        "Tabs",
        "Indent with tabs.",
        json!({"scope": "workspace", "target": {"note": "notes/A.md"}}),
    );
    let machine = lesson("kept", "Be brief", "Answer briefly.", json!({}));
    fs::write(
        notes.join("A.md"),
        format!(
            "- Use pnpm, never npm. {}\n",
            team::marker(&team::dir_name(standing.id))
        ),
    )
    .unwrap();
    let shared = lesson("kept", "Shared", "A team rule.", json!({"shared": "L-1"}));
    let plain = lesson("kept", "Plain", "A plain rule.", json!({}));
    let over_shared = lesson(
        "pending",
        "x",
        "Reverse the team rule.",
        json!({"supersedes": [shared.id.to_string()]}),
    );
    let over_plain = lesson(
        "pending",
        "y",
        "Reverse the plain rule.",
        json!({"supersedes": [plain.id.to_string()]}),
    );
    let memory = lesson("pending", "m", "From memory.", json!({"source": "mem-1"}));
    let ordinary = lesson("pending", "o", "Ordinary rule.", json!({}));
    for l in [
        &standing,
        &removed,
        &machine,
        &shared,
        &plain,
        &over_shared,
        &over_plain,
        &memory,
        &ordinary,
    ] {
        l.save(home).unwrap();
    }
    age(home);
    let now = OffsetDateTime::now_utc();
    let direct = RulesView::build(&list(home).unwrap());
    let cold = view_with(home, "b", true);
    assert!(cache_path(home).exists());
    let cached = view_with(home, "b", true);
    assert_eq!(cached, direct);
    let served = SessionScope::new(&s.cfg, Some(&s.ws), None);
    for (ws, reach) in [(Some(&s.ws), &served), (None, &SessionScope::person())] {
        assert_eq!(cached.rules(ws, reach), kept_rules(home, ws, reach));
        assert_eq!(cold.rules(ws, reach), kept_rules(home, ws, reach));
    }
    let ids: Vec<Ulid> = kept_rules(home, Some(&s.ws), &served)
        .iter()
        .map(|r| r.id)
        .collect();
    assert!(
        ids.contains(&standing.id) && !ids.contains(&removed.id),
        "{ids:?}"
    );
    assert_eq!(
        kept_person_rules(home)
            .iter()
            .filter(|r| !r.scope.is_person())
            .count(),
        0
    );

    let (text, offered) = cached.ask(home, now, &served).unwrap();
    assert_eq!(
        (text.clone(), offered.clone()),
        ask(home, now, &served).unwrap()
    );
    assert!(
        !offered.contains(&over_shared.id),
        "never replaces a shared rule"
    );
    assert!(!offered.contains(&memory.id), "never a memory lesson");
    assert!(offered.contains(&over_plain.id) && offered.contains(&ordinary.id));
    assert!(text.contains("; replaces: \"Plain\""), "{text}");
}

#[test]
fn kept_rules_read_each_target_note_once() {
    let s = Setup::new();
    let home = s.home.path();
    let notes = s.workspace.path().join("notes");
    fs::create_dir_all(&notes).unwrap();
    let mut body = String::new();
    for n in 0..4 {
        let l = lesson(
            "kept",
            "t",
            &format!("Rule {n}."),
            json!({"scope": "workspace", "target": {"note": "notes/Shared.md"}}),
        );
        body.push_str(&format!(
            "- Rule {n}. {}\n",
            team::marker(&team::dir_name(l.id))
        ));
        l.save(home).unwrap();
    }
    fs::write(notes.join("Shared.md"), body).unwrap();
    reset();
    assert_eq!(
        kept_rules(
            home,
            Some(&s.ws),
            &SessionScope::new(&s.cfg, Some(&s.ws), None)
        )
        .len(),
        4
    );
    assert_eq!(reads().1, 1, "four rules, one note, one read");
}

#[test]
fn a_cache_of_the_old_format_is_rebuilt_and_carries_the_kind_route_and_applied_rule() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    lesson(
        "kept",
        "Targeted tests",
        "Run only the tests you touched.",
        json!({
            "route": "guard",
            "applied": {
                "at": "2026-11-11T10:00:00Z", "by": "person",
                "receipt": Ulid::generate().to_string(), "where": "machine",
                "rule": "abc123", "name": "Targeted tests"
            }
        }),
    )
    .save(home)
    .unwrap();
    lesson("kept", "Plain", "A plain rule.", json!({"kind": "failure"}))
        .save(home)
        .unwrap();
    age(home);
    let built = view_with(home, "b", true);
    let rules = built.rules(None, &SessionScope::person());
    assert_eq!(rules.len(), 2);
    let routed = rules
        .iter()
        .find(|r| r.applied_rule.is_some())
        .expect("the applied lesson");
    assert_eq!(routed.applied_rule.as_deref(), Some("abc123"));
    assert_eq!(routed.route, Some(Route::Guard));
    assert!(!routed.is_failure());
    assert!(rules
        .iter()
        .any(|r| r.applied_rule.is_none() && r.route.is_none() && r.is_failure()));
    assert_eq!(
        view_with(home, "b", false),
        built,
        "the kind is in the cache"
    );

    let mut file: Value = serde_json::from_slice(&fs::read(cache_path(home)).unwrap()).unwrap();
    assert_eq!(file["stamp"]["format"], FORMAT);
    file["stamp"]["format"] = json!(FORMAT - 1);
    fs::write(cache_path(home), serde_json::to_vec(&file).unwrap()).unwrap();
    reset();
    let again = view_with(home, "b", true);
    assert_eq!(reads().0, 2, "an old format is a miss");
    assert_eq!(again, built);
    let file: Value = serde_json::from_slice(&fs::read(cache_path(home)).unwrap()).unwrap();
    assert_eq!(file["stamp"]["format"], FORMAT);
}

#[test]
fn the_ask_names_a_guard_route_and_how_the_person_adds_it() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let proposal = json!({"guard": {"command": ["go"], "args": "^test\\b", "action": "block"}});
    let routed = lesson(
        "pending",
        "Targeted tests",
        "Run only the tests you touched.",
        json!({"route": "guard", "proposal": proposal}),
    );
    let prose = lesson(
        "pending",
        "Brief",
        "Answer briefly.",
        json!({"route": "prose"}),
    );
    let no_proposal = lesson(
        "pending",
        "Bare",
        "A bare guard route.",
        json!({"route": "guard"}),
    );
    for l in [&routed, &prose, &no_proposal] {
        l.save(home).unwrap();
    }
    age(home);
    let (text, _) = view_with(home, "b", true)
        .ask(home, OffsetDateTime::now_utc(), &SessionScope::person())
        .unwrap();
    let want = format!(
        "route: guard; the person can add it with `cyber guard add --lesson {}`",
        routed.id
    );
    assert!(text.contains(&want), "{text}");
    assert_eq!(text.matches("route: guard").count(), 1, "{text}");
}

#[test]
fn the_ask_ranks_a_remember_rule_first_and_kept_since_reports_keeper_and_origin() {
    let s = Setup::new();
    let home = s.home.path();
    let now = OffsetDateTime::now_utc();
    let busy = |title: &str, sessions: u64, extra: Value| {
        let mut extra = extra;
        extra["seen"] = json!({"sessions": sessions, "profiles": [], "first": "2026-11-10T10:00:00Z", "last": "2026-11-10T10:00:00Z"});
        lesson("pending", title, &format!("{title}."), extra)
    };
    let many = busy("Many", 9, json!({}));
    let few = busy("Few", 1, json!({"origin": "remember"}));
    let blank = busy("Blank", 5, json!({"origin": "  "}));
    let kept = |title: &str, hours: i64, by: Value, extra: Value| {
        let mut extra = extra;
        extra["kept"] = json!({
            "receipt": Ulid::generate().to_string(),
            "at": (now - time::Duration::hours(hours)).format(&time::format_description::well_known::Rfc3339).unwrap(),
            "edited": false,
            "by": by,
        });
        lesson("kept", title, &format!("{title}."), extra)
    };
    let recent = kept("Recent", 2, json!("agent"), json!({"origin": "remember"}));
    let older = kept("Older", 30, json!("person"), json!({}));
    let auto = kept("Auto", 3, json!("auto"), json!({}));
    for l in [&many, &few, &blank, &recent, &older, &auto] {
        l.save(home).unwrap();
    }
    age(home);
    let view = view_with(home, "b", true);
    assert_eq!(view, RulesView::build(&list(home).unwrap()));
    let (text, offered) = view.ask(home, now, &SessionScope::person()).unwrap();
    assert_eq!(offered, vec![few.id, many.id, blank.id], "{text}");
    let mut since = view.kept_since(now - time::Duration::hours(24));
    since.sort_by_key(|(keeper, _)| *keeper as u8);
    assert_eq!(
        since,
        vec![
            (Keeper::Agent, Some("remember".to_owned())),
            (Keeper::Auto, None),
        ]
    );
    assert_eq!(view.kept_since(now - time::Duration::hours(48)).len(), 3);
    assert!(view.kept_since(now).is_empty());
}
