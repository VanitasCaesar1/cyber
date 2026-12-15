use serde_json::{json, Value};
use time::macros::datetime;

use super::apply::{read_copy, CopySource, Mode};
use super::local_apply::{
    decide, early_refusal, read_bundle, read_rejected, run_at, Caller, Plan, Request,
};
use super::records::Envelope;
use super::Node;
use crate::org::common::{Time, Ulid};

const ORG: &str = "01J000000000000000000000A1";
const OTHER: &str = "01J000000000000000000000B2";

fn ulid(text: &str) -> Ulid {
    Ulid::try_from(text.to_owned()).unwrap()
}

fn rule(record: u32, seq: u64, version: u64, deleted: bool) -> Envelope {
    serde_json::from_value(json!({
        "protocol": "CYBER_V1",
        "id": format!("01J{record:023}"),
        "org_id": ORG,
        "kind": "fleet-rule",
        "seq": seq,
        "version": version,
        "base_version": if version > 1 { json!(version - 1) } else { Value::Null },
        "written_at": "2026-12-12T09:00:00.000Z",
        "cyber_version": "1.0.0",
        "min_cyber_version": "1.0.0",
        "author": {"kind": "person", "id": format!("01J{:023}", 1)},
        "deleted": deleted,
        "body": {
            "rule_id": format!("01J{record:023}"),
            "action": "block",
            "match": "git push --force",
            "reason": "Stopped fleet-wide.",
            "measured": {"calls": 12, "share": 0.5, "days": 30},
        },
    }))
    .unwrap()
}

fn node(attended: bool, org: &str) -> Node {
    Node {
        node_id: ulid("01J000000000000000000000N1"),
        attended,
        org_id: Some(ulid(org)),
        hub: None,
        keyset_fingerprint: None,
        joined_at: Time::try_from(datetime!(2026-12-12 09:00 UTC)).unwrap(),
    }
}

fn script() -> Caller {
    Caller {
        root: false,
        agent: None,
        terminal: false,
        person_refusal: None,
        interactive_history: false,
    }
}

fn person() -> Caller {
    Caller {
        terminal: true,
        ..script()
    }
}

fn refused(node: Option<&Node>, org: &str, request: Request, caller: &Caller) -> String {
    decide(node, &ulid(org), request, caller).unwrap_err()
}

fn ask(attended: Option<bool>, replace: bool) -> Request {
    Request { attended, replace }
}

#[test]
fn root_is_refused_in_every_case() {
    let root = Caller {
        root: true,
        ..person()
    };
    for node in [None, Some(node(false, ORG))] {
        let why = refused(node.as_ref(), ORG, ask(Some(false), false), &root);
        assert!(why.contains("never runs as root"), "{why}");
    }
    assert!(early_refusal(&root).is_err());
    assert!(early_refusal(&script()).is_ok());
}

#[test]
fn a_first_apply_needs_the_flag_and_a_script_must_be_on_a_fresh_machine() {
    let why = refused(None, ORG, ask(None, false), &script());
    assert!(
        why.contains("--unattended") && why.contains("--attended"),
        "{why}"
    );

    let plan = decide(None, &ulid(ORG), ask(Some(false), false), &script()).unwrap();
    assert_eq!(
        plan,
        Plan {
            mode: Mode::Keep,
            first: true,
            attended: false,
            org_id: ulid(ORG)
        }
    );

    let agent = Caller {
        agent: Some("CLAUDECODE is set, so Claude Code".into()),
        terminal: true,
        ..script()
    };
    assert!(refused(None, ORG, ask(Some(false), false), &agent).contains("not for an agent"));

    let history = Caller {
        interactive_history: true,
        ..script()
    };
    assert!(refused(None, ORG, ask(Some(true), false), &history).contains("needs a terminal"));
    let at_terminal = Caller {
        interactive_history: true,
        ..person()
    };
    assert!(decide(None, &ulid(ORG), ask(Some(true), false), &at_terminal).is_ok());
}

#[test]
fn a_later_apply_keeps_the_pin_tightens_it_and_needs_replace_to_loosen_or_move() {
    let unattended = node(false, ORG);
    let attended = node(true, ORG);
    let keep = decide(Some(&unattended), &ulid(ORG), ask(None, false), &script()).unwrap();
    assert!(!keep.first && !keep.attended && keep.mode == Mode::Keep);
    let agent = Caller {
        agent: Some("an agent".into()),
        ..script()
    };
    assert!(decide(
        Some(&unattended),
        &ulid(ORG),
        ask(Some(false), false),
        &agent
    )
    .is_ok());

    let tighten = decide(
        Some(&attended),
        &ulid(ORG),
        ask(Some(false), false),
        &script(),
    )
    .unwrap();
    assert!(!tighten.attended && tighten.mode == Mode::Keep);

    let why = refused(Some(&unattended), ORG, ask(Some(true), false), &script());
    assert!(why.contains("--replace"), "{why}");
    let why = refused(Some(&unattended), OTHER, ask(None, false), &script());
    assert!(why.contains(ORG) && why.contains(OTHER), "{why}");

    let terminal_less = Caller {
        person_refusal: Some("needs a terminal".into()),
        ..script()
    };
    assert_eq!(
        refused(
            Some(&unattended),
            ORG,
            ask(Some(true), true),
            &terminal_less
        ),
        "needs a terminal"
    );
    let plan = decide(
        Some(&unattended),
        &ulid(OTHER),
        ask(Some(true), true),
        &person(),
    )
    .unwrap();
    assert!(plan.attended && plan.mode == Mode::Replace && plan.org_id == ulid(OTHER));
}

#[test]
fn a_first_run_pins_the_node_after_the_copy_and_records_what_was_kept_out() {
    let home = tempfile::tempdir().unwrap();
    let now = datetime!(2026-12-12 10:00 UTC);
    let plan = decide(None, &ulid(ORG), ask(Some(false), false), &script()).unwrap();
    let first = run_at(home.path(), &plan, None, vec![rule(1, 1, 1, false)], now).unwrap();
    assert!(first.first && first.rejected.is_empty());
    let held = Node::read(home.path()).unwrap().unwrap();
    assert_eq!(held, first.node);
    assert!(!held.attended && held.org_id == Some(ulid(ORG)));
    assert!(read_copy(home.path(), CopySource::Local).unwrap().is_some());
    assert!(read_rejected(home.path()).unwrap().is_empty());

    let plan = decide(Some(&held), &ulid(ORG), ask(None, false), &script()).unwrap();
    let kept = run_at(
        home.path(),
        &plan,
        Some(&held),
        vec![rule(1, 2, 2, true)],
        now,
    )
    .unwrap();
    assert_eq!(kept.rejected.len(), 1);
    assert_eq!(kept.rejected[0].reason, "unsigned_loosening");
    assert_eq!(read_rejected(home.path()).unwrap(), kept.rejected);
    assert_eq!(Node::read(home.path()).unwrap().unwrap(), held);

    let plan = decide(Some(&held), &ulid(ORG), ask(Some(true), true), &person()).unwrap();
    let taken = run_at(
        home.path(),
        &plan,
        Some(&held),
        vec![rule(1, 2, 2, true)],
        now,
    )
    .unwrap();
    assert!(taken.rejected.is_empty());
    assert!(Node::read(home.path()).unwrap().unwrap().attended);
    assert!(read_rejected(home.path()).unwrap().is_empty());
}

#[test]
fn a_bundle_file_names_its_bad_line_and_an_empty_one_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let good = serde_json::to_string(&rule(1, 1, 1, false)).unwrap();
    let path = dir.path().join("b.jsonl");
    std::fs::write(&path, format!("{good}\n\n{good}\n")).unwrap();
    assert_eq!(read_bundle(&path).unwrap().len(), 2);
    std::fs::write(&path, format!("{good}\n{{\"seq\": 2}}\n")).unwrap();
    assert!(read_bundle(&path)
        .unwrap_err()
        .to_string()
        .contains("line 2"));
    std::fs::write(&path, "\n").unwrap();
    assert!(read_bundle(&path)
        .unwrap_err()
        .to_string()
        .contains("no records"));
}

#[test]
fn attended_is_refused_for_a_mapped_uid_only() {
    use super::local_apply::{attended_refusal, mapped_user};
    use super::managed::{MappedUser, NodeMap};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("managed.toml");
    assert_eq!(attended_refusal(&path, 4242, Some(true)), None);
    let mut map = NodeMap::new(2000);
    map.users.insert(
        4242,
        MappedUser {
            name: "agent".into(),
            home: "/home/agent/.cyber".into(),
            unattended: true,
        },
    );
    std::fs::write(&path, map.render()).unwrap();
    let why = attended_refusal(&path, 4242, Some(true)).unwrap();
    assert!(why.contains("agent"), "{why}");
    assert!(why.contains("sudo cyber fleet hooks uninstall --user agent"));
    assert_eq!(attended_refusal(&path, 4242, Some(false)), None);
    assert_eq!(attended_refusal(&path, 4242, None), None);
    assert_eq!(attended_refusal(&path, 4243, Some(true)), None);
    assert_eq!(mapped_user(&path, 4242).unwrap().name, "agent");
    assert_eq!(mapped_user(&path, 1), None);
}
