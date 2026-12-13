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

mod apply {
    use std::fs;
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use cyber_core::hooks::AgentDirs;
    use cyber_core::skills::Lookup;

    use super::super::*;

    fn put(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn skill(name: &str, listed: &str) -> String {
        format!("---\nname: {listed}\ndescription: About {name}\n---\n")
    }

    struct World {
        _dir: tempfile::TempDir,
        ctx: Ctx,
        folder: PathBuf,
    }

    fn world() -> World {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        let user = base.join("user");
        let home = base.join("cyber");
        let folder = base.join("project");
        fs::create_dir_all(&folder).unwrap();
        for name in ["design", "longer", "already", "words"] {
            put(
                &user.join(format!(".claude/skills/{name}/SKILL.md")),
                &skill(name, name),
            );
        }
        put(
            &user.join(".claude/skills/renamed/SKILL.md"),
            &skill("renamed", "something-else"),
        );
        put(
            &user.join(".claude/settings.json"),
            "{\n  \"skillOverrides\": {\n    \"already\": \"off\",\n    \"words\": \"name-only\"\n  }\n}\n",
        );
        put(
            &folder.join(".claude/skills/local/SKILL.md"),
            &skill("local", "local"),
        );
        put(
            &home.join("instincts/one.toml"),
            "protocol = \"CYBER_V1\"\nskills = [\"design\"]\n",
        );
        put(
            &home.join("loadouts/web.toml"),
            "protocol = \"CYBER_V1\"\ninstincts = [\"one\"]\n",
        );
        let claude = user.join(".local/bin/claude");
        put(&claude, "#!/bin/sh\necho \"2.1.340 (Claude Code)\"\n");
        fs::set_permissions(&claude, fs::Permissions::from_mode(0o755)).unwrap();
        let ctx = Ctx {
            home,
            dirs: AgentDirs {
                user_home: Some(user.clone()),
                claude_config_dir: None,
                codex_home: Some(user.join(".codex")),
            },
            lookup: Lookup {
                user_home: Some(user),
                fixed: Vec::new(),
                shell: None,
                timeout: Duration::from_millis(1500),
            },
        };
        World {
            _dir: dir,
            ctx,
            folder,
        }
    }

    #[test]
    fn the_list_is_the_hidden_skills_with_a_switch_and_the_rest_are_named_as_unswitchable() {
        let w = world();
        let p = prepare_apply(&w.ctx, &w.folder, "web", "default").unwrap();
        assert_eq!(p.plan.off, ["longer"]);
        assert_eq!(p.plan.already_off, ["already"]);
        assert_eq!(p.request.loadout, "web");
        assert_eq!(p.request.hash, p.resolved.hash);
        let cannot: Vec<(&str, Why)> = p.cannot.iter().map(|(n, w)| (n.as_str(), *w)).collect();
        assert_eq!(
            cannot,
            [("renamed", Why::NameDiffers), ("words", Why::Value)]
        );
        let text = apply_text(&p);
        assert!(
            text.starts_with(
                "Loadout web for Claude Code (default): 1 skills stay on, 1 to switch off\n\n"
            ),
            "{text}"
        );
        assert!(text.contains("Switch off (1):\n  longer\n"), "{text}");
        assert!(
            text.contains("Already off, left as they are (1):\n  already\n"),
            "{text}"
        );
        assert!(
            text.contains("Cyber can't switch these off, so they stay visible (2):\n  renamed  name differs\n  words  other value\n"),
            "{text}"
        );
        assert!(
            !text.contains("local"),
            "a project skill isn't the profile's: {text}"
        );
        assert!(text.contains("settings.json"), "{text}");
        assert!(
            p.plan.question.starts_with(
                "Switch off 1 skills in Claude Code (default) so that only loadout web stays on?"
            ),
            "{}",
            p.plan.question
        );
    }

    #[test]
    fn an_installed_loadout_is_refused_by_name() {
        let w = world();
        fs::create_dir_all(w.ctx.home.join("installed/loadouts/data")).unwrap();
        let err = prepare_apply(&w.ctx, &w.folder, "data", "default")
            .err()
            .unwrap();
        assert_eq!(
            err,
            "cyber: data is installed, and only cyber claude can add its skills"
        );
    }

    #[test]
    fn a_missing_loadout_profile_or_reserved_name_is_refused_with_its_reason() {
        let w = world();
        let err = prepare_apply(&w.ctx, &w.folder, "nowhere", "default")
            .err()
            .unwrap();
        assert!(err.contains("loadout \"nowhere\" not found"), "{err}");
        let err = prepare_apply(&w.ctx, &w.folder, "none", "default")
            .err()
            .unwrap();
        assert!(err.contains("reserved"), "{err}");
        let err = prepare_apply(&w.ctx, &w.folder, "web", "elsewhere")
            .err()
            .unwrap();
        assert!(
            err.contains("no Claude Code profile named elsewhere"),
            "{err}"
        );
        assert!(!w.ctx.home.join("skills-undo").exists());
    }

    #[test]
    fn a_loadout_that_hides_nothing_new_is_refused() {
        let w = world();
        put(
            &w.ctx.home.join("instincts/everything.toml"),
            "protocol = \"CYBER_V1\"\nskills = [\"design\", \"longer\"]\n",
        );
        put(
            &w.ctx.home.join("loadouts/all.toml"),
            "protocol = \"CYBER_V1\"\ninstincts = [\"everything\"]\n",
        );
        let err = prepare_apply(&w.ctx, &w.folder, "all", "default")
            .err()
            .unwrap();
        assert!(err.contains("switches no skill off"), "{err}");
    }

    #[test]
    fn applying_a_second_loadout_says_what_it_puts_back() {
        let w = world();
        let first = prepare_apply(&w.ctx, &w.folder, "web", "default").unwrap();
        let record = serde_json::json!({
            "v": 2,
            "at": "2026-12-13T09:30:00Z",
            "agent": "claude-code",
            "profile": "default",
            "loadout": "ios",
            "hash": "a".repeat(64),
            "skills": [{"skill": "design", "before": null, "after": "off"}],
            "added_parent": false,
        });
        put(
            &skills::record_path(&w.ctx.home, "default"),
            &record.to_string(),
        );
        put(
            &w.ctx.dirs.user_home.clone().unwrap().join(".claude/settings.json"),
            "{\n  \"skillOverrides\": {\n    \"already\": \"off\",\n    \"words\": \"name-only\",\n    \"design\": \"off\"\n  }\n}\n",
        );
        let second = prepare_apply(&w.ctx, &w.folder, "web", "default").unwrap();
        assert_eq!(second.plan.replaces.as_deref(), Some("ios"));
        assert_eq!(second.plan.restored, ["design"]);
        let text = apply_text(&second);
        assert!(text.contains("Loadout ios is applied now."), "{text}");
        assert!(text.contains("Put back (1):\n  design\n"), "{text}");
        assert_eq!(first.plan.off, second.plan.off);
    }
}
