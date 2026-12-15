use serde_json::{json, Value};
use ulid::Ulid;

use super::*;
use crate::config::Entry;
use crate::dream::tests::Setup;
use crate::lessons::{self, Status};

fn lesson(status: &str, rule: &str, sessions: u64, extra: Value) -> Lesson {
    let mut record = json!({
        "id": Ulid::generate().to_string(),
        "kind": "correction",
        "key": "k",
        "title": rule,
        "rule": rule,
        "target": null,
        "evidence": [],
        "seen": {"sessions": sessions, "profiles": [], "first": "2026-11-10T10:00:00Z", "last": "2026-11-10T10:00:00Z"},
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

fn note() -> Value {
    json!({"note": "notes/Agent rules.md", "section": null, "new": false})
}

const API: &str = "github.com/acme/api";
const WEB: &str = "github.com/acme/web";

#[test]
fn the_scope_decision_reads_each_shape_once() {
    let decide = |extra: Value| lesson("kept", "A rule.", 2, extra).rule_scope();
    assert_eq!(decide(json!({})), Some(RuleScope::Person));
    assert_eq!(decide(json!({"scope": "machine"})), Some(RuleScope::Person));
    assert_eq!(
        decide(json!({"scope": "machine", "target": note()})),
        Some(RuleScope::Person),
        "a machine rule with a note it could also go into is still a person rule"
    );
    assert_eq!(
        decide(json!({"target": note()})),
        Some(RuleScope::Note(None))
    );
    assert_eq!(
        decide(json!({"scope": "workspace", "target": note()})),
        Some(RuleScope::Note(None))
    );
    assert_eq!(
        decide(json!({"scope": "workspace", "target": note(), "workspace": "W1"})),
        Some(RuleScope::Note(Some("W1".into())))
    );
    assert_eq!(
        decide(json!({"scope": "repository", "repository": API})),
        Some(RuleScope::Repository(API.into()))
    );
    assert_eq!(
        decide(json!({"scope": "repository", "repository": API, "target": note()})),
        Some(RuleScope::Repository(API.into())),
        "a repository rule is never a note rule"
    );
    assert_eq!(decide(json!({"scope": "repository"})), None);
    assert_eq!(
        decide(json!({"scope": "repository", "repository": "  "})),
        None
    );
    assert_eq!(decide(json!({"scope": "team"})), None);
    assert_eq!(decide(json!({"repository": API})), Some(RuleScope::Person));
}

#[test]
fn a_session_reaches_only_its_own_scopes() {
    let s = Setup::new();
    let id = crate::accept::key(Some(&s.ws));
    let served = SessionScope::new(&s.cfg, Some(&s.ws), Some(API.into()));
    assert!(served.reaches(&RuleScope::Person));
    assert!(served.reaches(&RuleScope::Repository(API.into())));
    assert!(!served.reaches(&RuleScope::Repository(WEB.into())));
    assert!(!served.reaches(&RuleScope::Repository("github.com/other/api".into())));
    assert!(served.reaches(&RuleScope::Note(None)));
    assert!(served.reaches(&RuleScope::Note(Some(id))));
    assert!(!served.reaches(&RuleScope::Note(Some("OTHER".into()))));

    let unserved = SessionScope::new(&s.cfg, None, Some(API.into()));
    assert!(unserved.reaches(&RuleScope::Repository(API.into())));
    assert!(!unserved.reaches(&RuleScope::Note(None)));
    assert!(!unserved.reaches(&RuleScope::Note(Some("OTHER".into()))));

    let person = SessionScope::person();
    assert!(person.reaches(&RuleScope::Person));
    assert!(!person.reaches(&RuleScope::Repository(API.into())));
    assert_eq!(person.repository(), None);
}

#[test]
fn only_the_workspace_key_entry_owns_notes_with_no_workspace_field() {
    let s = Setup::new();
    let mut cfg = s.cfg.clone();
    cfg.workspaces = vec![
        Entry {
            path: "/elsewhere/notes".into(),
            from_key: true,
        },
        Entry {
            path: s.ws.root.clone(),
            from_key: false,
        },
    ];
    let reach = SessionScope::new(&cfg, Some(&s.ws), None);
    assert!(
        !reach.reaches(&RuleScope::Note(None)),
        "a table workspace does not own the old note rules"
    );
    assert!(reach.reaches(&RuleScope::Note(Some(crate::accept::key(Some(&s.ws))))));

    cfg.workspaces.clear();
    cfg.workspace = None;
    assert!(!SessionScope::new(&cfg, Some(&s.ws), None).reaches(&RuleScope::Note(None)));
}

#[test]
fn a_notes_workspace_is_the_key_entry_or_the_one_with_that_id() {
    let s = Setup::new();
    std::fs::create_dir_all(s.ws.root.join(".cyber")).unwrap();
    std::fs::write(
        s.ws.root.join(".cyber/cyber.toml"),
        "notes_dir = \"notes\"\nentry_note = \"notes/Agent rules.md\"\nworkspace_id = \"W1\"\n",
    )
    .unwrap();
    let mut cfg = s.cfg.clone();
    cfg.workspaces = vec![Entry {
        path: s.ws.root.clone(),
        from_key: true,
    }];
    let loaded = Workspace::load_entry(&cfg, &cfg.workspaces[0]).unwrap();
    let id = crate::accept::key(Some(&loaded));
    let found = workspace_of(&cfg, &RuleScope::Note(None)).expect("the key's workspace");
    assert_eq!(found.root, s.ws.root);
    assert_eq!(
        workspace_of(&cfg, &RuleScope::Note(Some(id)))
            .map(|w| w.root)
            .as_deref(),
        Some(s.ws.root.as_path())
    );
    assert!(workspace_of(&cfg, &RuleScope::Note(Some("OTHER".into()))).is_none());
    assert!(workspace_of(&cfg, &RuleScope::Person).is_none());
    assert!(workspace_of(&cfg, &RuleScope::Repository(API.into())).is_none());
}

#[test]
fn a_repository_lesson_writes_the_home_format_first_and_a_person_lesson_does_not() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    lesson("pending", "A person rule.", 2, json!({"scope": "machine"}))
        .save(home)
        .unwrap();
    lesson("pending", "A note rule.", 2, json!({"target": note()}))
        .save(home)
        .unwrap();
    assert!(!home.join("format.json").exists());

    lesson(
        "pending",
        "A repository rule.",
        2,
        json!({"scope": "repository", "repository": API}),
    )
    .save(home)
    .unwrap();
    let format: Value =
        serde_json::from_str(&std::fs::read_to_string(home.join("format.json")).unwrap()).unwrap();
    assert_eq!(format["format"], 2);

    let other = tempfile::tempdir().unwrap();
    lesson(
        "pending",
        "A rule for a second workspace.",
        2,
        json!({"scope": "workspace", "target": note(), "workspace": "W2"}),
    )
    .save(other.path())
    .unwrap();
    assert!(other.path().join("format.json").exists());
}

#[test]
fn an_old_lesson_reads_and_writes_back_with_no_new_field() {
    for extra in [
        json!({}),
        json!({"scope": "machine"}),
        json!({"scope": "workspace", "target": note()}),
    ] {
        let old = lesson("kept", "An old rule.", 2, extra);
        let written = serde_json::to_value(&old).unwrap();
        assert!(written.get("repository").is_none(), "{written}");
        assert!(written.get("workspace").is_none(), "{written}");
        let back: Lesson = serde_json::from_value(written.clone()).unwrap();
        assert_eq!(back, old);
        assert_eq!(serde_json::to_value(&back).unwrap(), written);
    }
}

#[test]
fn a_repository_lesson_round_trips_with_its_scope_and_key() {
    let l = lesson(
        "pending",
        "Run just check.",
        2,
        json!({"scope": "repository", "repository": API}),
    );
    let written = serde_json::to_value(&l).unwrap();
    assert_eq!(written["scope"], "repository");
    assert_eq!(written["repository"], API);
    assert!(written.get("workspace").is_none());
    assert_eq!(serde_json::from_value::<Lesson>(written).unwrap(), l);
    let kept = lesson(
        "kept",
        "Run just check.",
        2,
        json!({"scope": "repository", "repository": API}),
    );
    let home = tempfile::tempdir().unwrap();
    kept.save(home.path()).unwrap();
    let rule = lessons::waiting_or_kept_rule(home.path(), kept.id).unwrap();
    assert_eq!(rule.scope, RuleScope::Repository(API.into()));
}

#[test]
fn keeping_a_repository_lesson_keeps_its_scope_and_refuses_a_note() {
    let s = Setup::new();
    let pending = lesson(
        "pending",
        "Run just check.",
        2,
        json!({"scope": "repository", "repository": API}),
    );
    pending.save(&s.cfg.home).unwrap();
    let now = time::OffsetDateTime::now_utc();
    let err = lessons::keep_rule(&s.cfg, Some(&s.ws), pending.id, None, None, true, now)
        .unwrap_err()
        .to_string();
    assert!(err.contains("repository rule"), "{err}");
    assert_eq!(
        lessons::get(&s.cfg.home, pending.id).unwrap().status,
        Status::Pending
    );

    let kept = lessons::keep_rule(&s.cfg, Some(&s.ws), pending.id, None, None, false, now).unwrap();
    assert!(kept.note.is_none());
    assert_eq!(kept.lesson.links.scope, Some(Scope::Repository));
    assert_eq!(kept.lesson.links.repository.as_deref(), Some(API));
    let log = std::fs::read_to_string(lessons::kept_log(&s.cfg.home)).unwrap();
    assert!(log.contains(&pending.id.to_string()), "{log}");
    assert!(!crate::fleet::marks::is_primary(&s.cfg.home));
    assert!(lessons::kept_person_rules(&s.cfg.home).is_empty());
    let undone = lessons::undo(&s.cfg, None, pending.id, now).unwrap();
    assert!(undone.contains("taken back"), "{undone}");
}

#[test]
fn repository_rules_come_first_and_each_session_gets_only_its_own() {
    let s = Setup::new();
    let busy = lesson("kept", "Person rule.", 9, json!({"scope": "machine"}));
    let api = lesson(
        "kept",
        "Api rule.",
        1,
        json!({"scope": "repository", "repository": API}),
    );
    let web = lesson(
        "kept",
        "Web rule.",
        5,
        json!({"scope": "repository", "repository": WEB}),
    );
    for l in [&busy, &api, &web] {
        l.save(&s.cfg.home).unwrap();
    }
    let view = lessons::RulesView::build(&lessons::list(&s.cfg.home).unwrap());
    let texts = |repository: Option<&str>| -> Vec<String> {
        let reach = SessionScope::new(&s.cfg, None, repository.map(str::to_owned));
        view.rules(None, &reach)
            .into_iter()
            .map(|r| r.text)
            .collect()
    };
    assert_eq!(texts(Some(API)), ["Api rule.", "Person rule."]);
    assert_eq!(texts(Some(WEB)), ["Web rule.", "Person rule."]);
    assert_eq!(texts(None), ["Person rule."]);
    assert_eq!(texts(Some("github.com/other/api")), ["Person rule."]);
}

#[test]
fn the_ask_offers_only_the_sessions_own_scopes_and_names_a_repository_draft() {
    let s = Setup::new();
    let drafts = [
        lesson("pending", "For everyone.", 3, json!({"scope": "machine"})),
        lesson(
            "pending",
            "For the api.",
            3,
            json!({"scope": "repository", "repository": API}),
        ),
        lesson(
            "pending",
            "For the web.",
            3,
            json!({"scope": "repository", "repository": WEB}),
        ),
        lesson(
            "pending",
            "For the notes.",
            3,
            json!({"scope": "workspace", "target": note()}),
        ),
        lesson(
            "pending",
            "For a second workspace.",
            3,
            json!({"scope": "workspace", "target": note(), "workspace": "W2"}),
        ),
        lesson("pending", "For nobody.", 3, json!({"scope": "team"})),
    ];
    for d in &drafts {
        d.save(&s.cfg.home).unwrap();
    }
    let view = lessons::RulesView::build(&lessons::list(&s.cfg.home).unwrap());
    let now = time::OffsetDateTime::now_utc();
    let asked = |reach: &SessionScope| -> String {
        view.ask(&s.cfg.home, now, reach)
            .map(|(text, _)| text)
            .unwrap_or_default()
    };
    let api = asked(&SessionScope::new(&s.cfg, None, Some(API.into())));
    assert!(
        api.contains("For everyone.") && api.contains("For the api."),
        "{api}"
    );
    assert!(
        !api.contains("For the web.") && !api.contains("For the notes."),
        "{api}"
    );
    assert!(
        api.contains(&format!(
            "(seen in 3 sessions; reaches only sessions in {API})"
        )),
        "{api}"
    );
    assert!(
        !api.contains("For nobody.") && !api.contains("second workspace"),
        "{api}"
    );

    let served = asked(&SessionScope::new(&s.cfg, Some(&s.ws), None));
    assert!(
        served.contains("For the notes.") && served.contains("For everyone."),
        "{served}"
    );
    assert!(
        !served.contains("For the api.") && !served.contains("second workspace"),
        "{served}"
    );

    let bare = asked(&SessionScope::person());
    assert!(bare.contains("For everyone."), "{bare}");
    assert!(!bare.contains("For the"), "{bare}");
}
