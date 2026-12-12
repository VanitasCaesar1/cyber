use std::collections::BTreeMap;
use std::path::PathBuf;

use cyber_core::loadouts::first_party::parse_index;
use cyber_core::loadouts::install::{Health, Info};
use cyber_core::packs::origin::{Origin, OriginSource, ReviewRef};
use cyber_core::packs::review::PackReview;
use cyber_core::records::Verdict;
use time::OffsetDateTime;

use super::*;

fn at() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_794_000_000).unwrap()
}

fn origin(hash: &str) -> Origin {
    let record = PackReview {
        id: "01JCA5ZB3K9V7Q2M4N6P8R0T1W".into(),
        pack: "web".into(),
        version: "1.2.1".into(),
        source: "cyber:loadouts/web".into(),
        commit: None,
        repo_id: None,
        pack_hash: hash.into(),
        reviewer: "loadout-reviewer".into(),
        persona_hash: "a".repeat(64),
        invocation: "claude -p".into(),
        warnings: vec![],
        verdict: Verdict::Confirm,
        notes: "Fine.".into(),
        findings: vec![],
        at: at(),
    };
    Origin {
        name: "web".into(),
        version: "1.2.1".into(),
        source: OriginSource::Builtin {
            release: "1.2.1".into(),
        },
        commit: None,
        pack_hash: hash.into(),
        files: BTreeMap::new(),
        review: ReviewRef {
            id: record.id.clone(),
            verdict: Verdict::Confirm,
            at: at(),
            record,
        },
        registry_review: None,
        added: at(),
        updated: at(),
    }
}

fn index() -> cyber_core::loadouts::first_party::Index {
    let hash = "b".repeat(64);
    parse_index(&format!(
        "personas = []\n\
         [[loadout]]\nname = \"web\"\ndescription = \"Web front ends.\"\nhash = \"{hash}\"\nskills = 11\nbytes = 4210\nagents = [\"claude-code\"]\nreviewed = \"2027-01-20\"\n\
         [[loadout]]\nname = \"ios\"\ndescription = \"Native iOS work.\"\nhash = \"{hash}\"\nskills = 7\nbytes = 2100\nagents = [\"claude-code\"]\nreviewed = \"2027-01-21\"\n"
    ))
    .unwrap()
}

fn catalog(health: Health) -> Vec<CatalogEntry> {
    let index = index();
    vec![
        CatalogEntry {
            name: "web".into(),
            listing: index.listing("web").cloned(),
            installed: Some(Info {
                name: "web".into(),
                origin: Some(origin(&"b".repeat(64))),
                health,
            }),
        },
        CatalogEntry {
            name: "ios".into(),
            listing: index.listing("ios").cloned(),
            installed: None,
        },
    ]
}

fn personal() -> Listing {
    Listing {
        loadouts: vec![Listed {
            name: "mine".into(),
            path: PathBuf::from("/h/loadouts/mine.toml"),
            description: Some("Mine.".into()),
            members: vec!["design".into()],
            problem: None,
        }],
        instincts: Vec::new(),
    }
}

#[test]
fn the_json_marks_personal_installed_and_available_loadouts_in_index_order() {
    let home = PathBuf::from("/h");
    let got = list_json(&personal(), &catalog(Health::Current), &home);
    let loadouts = got["loadouts"].as_array().unwrap();
    let names: Vec<&str> = loadouts
        .iter()
        .map(|l| l["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["mine", "web", "ios"]);
    assert_eq!(
        loadouts[0],
        json!({"name": "mine", "path": "/h/loadouts/mine.toml", "problem": null, "installed": null})
    );
    assert_eq!(
        loadouts[1],
        json!({
            "name": "web",
            "path": "/h/installed/loadouts/web",
            "problem": null,
            "state": "installed",
            "installed": {"hash": "b".repeat(64), "version": "1.2.1"},
            "description": "Web front ends.",
            "skills": 11,
            "bytes": 4210,
            "agents": ["claude-code"],
            "reviewed": "2027-01-20",
        })
    );
    assert_eq!(
        loadouts[2],
        json!({
            "name": "ios",
            "path": null,
            "problem": null,
            "state": "available",
            "installed": null,
            "description": "Native iOS work.",
            "skills": 7,
            "bytes": 2100,
            "agents": ["claude-code"],
            "reviewed": "2027-01-21",
        })
    );
    let behind = list_json(&personal(), &catalog(Health::Behind), &home);
    assert_eq!(
        behind["loadouts"][1]["problem"],
        format!(
            "installed loadout web differs from cyber {}'s; cyber add web updates it",
            cyber_core::config::CYBER_VERSION
        )
    );
}

#[test]
fn the_text_lists_the_facts_for_each_first_party_loadout_in_order() {
    let home = PathBuf::from("/h");
    let text = list_text(&personal(), &catalog(Health::Current), &home);
    assert!(text.starts_with("Loadouts (1)\n"), "{text}");
    assert!(text.contains("\nFirst-party loadouts (2)\n"), "{text}");
    assert!(text.contains("  web   installed  Web front ends.\n    11 skills, 4210 bytes of names and descriptions, claude-code, reviewed 2027-01-20\n"), "{text}");
    assert!(text.contains("  ios   available  Native iOS work.\n    7 skills, 2100 bytes of names and descriptions, claude-code, reviewed 2027-01-21\n"), "{text}");
    assert!(
        text.find("  web ").unwrap() < text.find("  ios ").unwrap(),
        "{text}"
    );
    assert!(!text.contains("problem:"), "{text}");
    let withdrawn = catalog(Health::Withdrawn {
        version: "1.2.2".into(),
        reason: "a skill uploads query results".into(),
    });
    let text = list_text(&Listing::default(), &withdrawn, &home);
    assert!(text.contains("    problem: installed loadout web was withdrawn in cyber 1.2.2: a skill uploads query results; cyber loadout remove web\n"), "{text}");
}

#[test]
fn with_nothing_to_show_the_text_is_the_old_empty_message() {
    let home = PathBuf::from("/h");
    assert_eq!(
        list_text(&Listing::default(), &[], &home),
        "no loadouts or instincts yet. Write loadouts/<name>.toml and instincts/<name>.toml in /h\n"
    );
    assert_eq!(
        list_json(&Listing::default(), &[], &home),
        json!({"v": 1, "loadouts": [], "instincts": []})
    );
}
