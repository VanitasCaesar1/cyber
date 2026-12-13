use std::fs;
use std::path::{Path, PathBuf};

use super::resolve::resolve_names;
use super::*;
use crate::hooks::RowAgent;
use crate::skills::{Counted, Override, ProfileCost, Skill, Source, Switch, Why};

fn put(home: &Path, kind: Kind, name: &str, text: &str) -> PathBuf {
    let path = path(home, kind, name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, text).unwrap();
    path
}

fn instinct(home: &Path, name: &str, skills: &[&str]) {
    let list: Vec<String> = skills.iter().map(|s| format!("\"{s}\"")).collect();
    put(
        home,
        Kind::Instinct,
        name,
        &format!(
            "protocol = \"CYBER_V1\"\ndescription = \"d\"\nskills = [{}]\n",
            list.join(", ")
        ),
    );
}

fn loadout(home: &Path, name: &str, instincts: &[&str]) {
    let list: Vec<String> = instincts.iter().map(|s| format!("\"{s}\"")).collect();
    put(
        home,
        Kind::Loadout,
        name,
        &format!(
            "protocol = \"CYBER_V1\"\ndescription = \"d\"\ninstincts = [{}]\n",
            list.join(", ")
        ),
    );
}

fn skill(folder: &str, source: Source, switch: Switch) -> Counted {
    Counted {
        bytes: folder.len() as u64 + 10,
        listed: switch != Switch::Off,
        skill: Skill {
            name: folder.to_owned(),
            folder: folder.to_owned(),
            description: Some("0123456789".to_owned()),
            source,
            path: PathBuf::from(format!("/skills/{folder}/SKILL.md")),
            comes_from: None,
            switch,
        },
    }
}

fn claude(skills: Vec<Counted>) -> ProfileCost {
    ProfileCost {
        agent: RowAgent::ClaudeCode,
        profile: "default".to_owned(),
        skills,
    }
}

fn personal(folder: &str) -> Counted {
    skill(folder, Source::Personal, Switch::On)
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

fn refused(result: Result<impl std::fmt::Debug, Error>, path: &Path, why: &str) {
    let line = result.unwrap_err().to_string();
    assert!(
        line.starts_with(&format!("{}: ", path.display())) && line.contains(why),
        "{line}"
    );
}

#[test]
fn the_always_instinct_joins_every_loadout() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    instinct(home, "design", &["feel"]);
    instinct(home, ALWAYS, &["unslop"]);
    loadout(home, "web", &["design"]);
    loadout(home, "bare", &[]);
    let profile = claude(vec![
        personal("feel"),
        personal("unslop"),
        personal("other"),
    ]);

    let web = resolve(home, "web", &profile).unwrap();
    assert_eq!(web.on, names(&["feel", "unslop"]));
    assert_eq!(web.hidden, names(&["other"]));

    let bare = resolve(home, "bare", &profile).unwrap();
    assert_eq!(bare.on, names(&["unslop"]));
    assert_eq!(bare.hidden, names(&["feel", "other"]));
}

#[test]
fn without_an_always_instinct_a_loadout_is_only_its_instincts() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    instinct(home, "design", &["feel"]);
    loadout(home, "web", &["design"]);
    let profile = claude(vec![personal("feel"), personal("unslop")]);
    let web = resolve(home, "web", &profile).unwrap();
    assert_eq!((web.on, web.hidden), (names(&["feel"]), names(&["unslop"])));
}

#[test]
fn a_broken_always_instinct_stops_every_loadout() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    loadout(home, "web", &[]);
    let always = put(home, Kind::Instinct, ALWAYS, "protocol = \"CYBER_V1\"\n");
    refused(
        resolve(home, "web", &claude(vec![])),
        &always,
        "missing field `skills`",
    );
}

#[test]
fn none_means_no_loadout_even_with_an_always_instinct() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    instinct(home, ALWAYS, &["feel"]);
    let profile = claude(vec![personal("feel"), personal("other")]);
    assert_eq!(selected(home, NONE, &profile), Ok(None));
    let named = selected(home, "web", &profile).unwrap_err();
    assert_eq!(named.to_string(), "loadout \"web\" not found");
}

#[test]
fn a_skill_the_agent_does_not_have_is_missing_and_not_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    instinct(home, "design", &["feel", "codex-only"]);
    loadout(home, "web", &["design"]);
    let profile = claude(vec![personal("feel")]);
    let web = resolve(home, "web", &profile).unwrap();
    assert_eq!(web.on, names(&["feel"]));
    assert_eq!(web.missing, names(&["codex-only"]));
}

#[test]
fn each_row_of_the_hideable_table_lands_in_its_list() {
    let kept: std::collections::BTreeSet<String> = names(&[
        "kept", "kept-off", "plug", "proj", "words", "differs", "cx-kept",
    ])
    .into_iter()
    .collect();
    let plugin = Source::Plugin {
        plugin: "p@m".to_owned(),
    };
    let claude_skills = vec![
        skill("kept", Source::Personal, Switch::On),
        skill("kept-off", Source::Personal, Switch::Off),
        skill("gone", Source::Personal, Switch::On),
        skill(
            "plug",
            plugin.clone(),
            Switch::Plugin {
                command: "c".into(),
            },
        ),
        skill(
            "plug-out",
            plugin,
            Switch::Plugin {
                command: "c".into(),
            },
        ),
        skill("proj", Source::Project, Switch::Unavailable("x".into())),
        skill("words", Source::Personal, Switch::Words(Override::NameOnly)),
        skill(
            "differs",
            Source::Personal,
            Switch::NameDiffers {
                frontmatter: "else".into(),
            },
        ),
        skill("unread", Source::Personal, Switch::Unavailable("x".into())),
    ];
    let got = resolve_names(&kept, "web", &claude(claude_skills));
    assert_eq!(got.on, names(&["kept", "kept-off"]));
    assert_eq!(got.hidden, names(&["gone"]));
    assert_eq!(
        got.visible,
        vec![
            ("differs".to_owned(), Why::NameDiffers),
            ("plug".to_owned(), Why::Plugin),
            ("plug-out".to_owned(), Why::Plugin),
            ("proj".to_owned(), Why::Project),
            ("unread".to_owned(), Why::Settings),
            ("words".to_owned(), Why::Value),
        ]
    );
    assert!(got.missing.is_empty() || got.missing == names(&["cx-kept"]));
    assert_eq!(got.missing, names(&["cx-kept"]));

    let codex = ProfileCost {
        agent: RowAgent::Codex,
        profile: "codex".to_owned(),
        skills: vec![
            skill(
                "cx-kept",
                Source::CodexUser,
                Switch::Unavailable("x".into()),
            ),
            skill(
                "cx-gone",
                Source::CodexUser,
                Switch::Unavailable("x".into()),
            ),
            skill(
                "cx-proj",
                Source::CodexProject,
                Switch::Unavailable("x".into()),
            ),
            skill(
                "cx-sys",
                Source::CodexSystem,
                Switch::Unavailable("x".into()),
            ),
        ],
    };
    let got = resolve_names(&kept, "web", &codex);
    assert_eq!(got.on, names(&["cx-kept"]));
    assert_eq!(got.hidden, names(&["cx-gone"]));
    assert_eq!(
        got.visible,
        vec![
            ("cx-proj".to_owned(), Why::Project),
            ("cx-sys".to_owned(), Why::System),
        ]
    );
}

#[test]
fn a_codex_skill_codex_does_not_list_is_neither_on_nor_visible_and_costs_nothing() {
    let kept: BTreeSet<String> = names(&["cx-kept", "cx-quiet"]).into_iter().collect();
    let unlisted = |folder: &str, source: Source| {
        let mut counted = skill(folder, source, Switch::Unavailable("x".into()));
        counted.listed = false;
        counted
    };
    let codex = ProfileCost {
        agent: RowAgent::Codex,
        profile: "codex".to_owned(),
        skills: vec![
            skill(
                "cx-kept",
                Source::CodexUser,
                Switch::Unavailable("x".into()),
            ),
            unlisted("cx-quiet", Source::CodexUser),
            unlisted("cx-off", Source::CodexUser),
            unlisted("cx-sys-quiet", Source::CodexSystem),
            skill(
                "cx-sys",
                Source::CodexSystem,
                Switch::Unavailable("x".into()),
            ),
        ],
    };
    let got = resolve_names(&kept, "web", &codex);
    assert_eq!(got.on, names(&["cx-kept"]));
    assert_eq!(got.hidden, names(&["cx-off"]));
    assert_eq!(got.visible, vec![("cx-sys".to_owned(), Why::System)]);
    assert!(got.missing.is_empty());
    assert_eq!(got.bytes_before, got.bytes_after);
    assert_eq!(
        got.bytes_before,
        ("cx-kept".len() + "cx-sys".len() + 20) as u64
    );
}

fn codex_skill_at(folder: &str, path: &str, source: Source) -> Counted {
    let mut counted = skill(folder, source, Switch::Unavailable("x".into()));
    counted.skill.path = PathBuf::from(path);
    counted
}

#[test]
fn two_codex_skills_with_one_folder_name_are_both_hidden_and_plugin_skills_are_counted_apart() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    instinct(home, "none-kept", &["keep"]);
    loadout(home, "web", &["none-kept"]);
    let plugin = |name: &str| Source::CodexPlugin {
        plugin: name.to_owned(),
    };
    let profile = ProfileCost {
        agent: RowAgent::Codex,
        profile: "codex".to_owned(),
        skills: vec![
            codex_skill_at("keep", "/u/keep/SKILL.md", Source::CodexUser),
            codex_skill_at("pdf", "/u/pdf/SKILL.md", Source::CodexUser),
            codex_skill_at("pdf", "/u/synced/x/pdf/SKILL.md", Source::CodexUser),
            codex_skill_at("a:pdf", "/p/a/pdf/SKILL.md", plugin("a")),
            codex_skill_at("b:pdf", "/p/b/pdf/SKILL.md", plugin("b")),
        ],
    };
    let r = resolve(home, "web", &profile).unwrap();
    assert_eq!(r.on, names(&["keep"]));
    assert_eq!(r.hidden, names(&["pdf"]));
    assert_eq!(
        r.visible,
        vec![
            ("a:pdf".to_owned(), Why::Plugin),
            ("b:pdf".to_owned(), Why::Plugin)
        ]
    );
    assert_eq!(
        launch_args(&r, &profile).unwrap(),
        [
            "codex",
            "-c",
            "skills.config=[{path=\"/u/pdf/SKILL.md\",enabled=false},{path=\"/u/synced/x/pdf/SKILL.md\",enabled=false}]"
        ]
    );
}

#[test]
fn naming_a_skill_that_cannot_be_hidden_has_no_effect_on_the_lists_or_the_bytes() {
    let plugin = Source::Plugin {
        plugin: "p@m".to_owned(),
    };
    let skills = vec![
        personal("mine"),
        skill(
            "plug",
            plugin,
            Switch::Plugin {
                command: "c".into(),
            },
        ),
    ];
    let profile = claude(skills);
    let with = resolve_names(&["plug".to_owned()].into_iter().collect(), "a", &profile);
    let without = resolve_names(&Default::default(), "a", &profile);
    assert_eq!(with.on, without.on);
    assert_eq!(with.hidden, without.hidden);
    assert_eq!(with.hidden, names(&["mine"]));
    assert_eq!(with.bytes_before, 4 + 10 + 4 + 10);
    assert_eq!(with.bytes_after, 4 + 10);
    assert_eq!(with.hash, without.hash);
}

#[test]
fn bytes_after_leave_out_only_what_is_hidden_and_listed() {
    let profile = claude(vec![
        personal("aa"),
        personal("bb"),
        skill("off", Source::Personal, Switch::Off),
    ]);
    let got = resolve_names(&["aa".to_owned()].into_iter().collect(), "x", &profile);
    assert_eq!(got.hidden, names(&["bb", "off"]));
    assert_eq!(got.bytes_before, 12 + 12);
    assert_eq!(got.bytes_after, 12);
}

#[test]
fn an_instinct_and_a_loadout_may_share_a_name() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    instinct(home, "web", &["feel"]);
    put(
        home,
        Kind::Loadout,
        "web",
        "protocol = \"CYBER_V1\"\ninstincts = [\"web\", \"ops\"]\n",
    );
    instinct(home, "ops", &["deploy"]);
    let profile = claude(vec![personal("feel"), personal("deploy"), personal("x")]);
    let got = resolve(home, "web", &profile).unwrap();
    assert_eq!(got.on, names(&["deploy", "feel"]));
    assert_eq!(read_instinct(home, "web").unwrap().skills, names(&["feel"]));
    assert_eq!(
        read_loadout(home, "web").unwrap().instincts,
        names(&["web", "ops"])
    );
}

#[test]
fn a_loadout_named_none_is_refused_and_so_is_one_that_lists_always() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let none = put(
        home,
        Kind::Loadout,
        NONE,
        "protocol = \"CYBER_V1\"\ninstincts = []\n",
    );
    refused(read_loadout(home, NONE), &none, "\"none\" is reserved");
    let listing = put(
        home,
        Kind::Loadout,
        "web",
        "protocol = \"CYBER_V1\"\ninstincts = [\"always\"]\n",
    );
    refused(
        read_loadout(home, "web"),
        &listing,
        "\"always\" is reserved",
    );
    instinct(home, ALWAYS, &["feel"]);
    assert_eq!(always(home).unwrap().unwrap().skills, names(&["feel"]));
}

#[test]
fn a_file_that_does_not_parse_is_refused_with_a_line_naming_it() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let cases = [
        (
            "unknown",
            "protocol = \"CYBER_V1\"\nskills = []\nextra = 1\n",
            "unknown field `extra`",
        ),
        (
            "old",
            "protocol = \"CYBER_V0\"\nskills = []\n",
            "protocol \"CYBER_V0\" is not CYBER_V1",
        ),
        ("missing", "skills = []\n", "missing field `protocol`"),
        ("broken", "protocol = \n", "string values must be quoted"),
        (
            "typed",
            "protocol = \"CYBER_V1\"\nskills = \"feel\"\n",
            "invalid type",
        ),
    ];
    for (name, text, why) in cases {
        let file = put(home, Kind::Instinct, name, text);
        refused(read_instinct(home, name), &file, why);
    }
    let file = put(
        home,
        Kind::Loadout,
        "wrong",
        "protocol = \"CYBER_V1\"\ninstincts = []\nskills = []\n",
    );
    refused(read_loadout(home, "wrong"), &file, "unknown field `skills`");
    let file = put(
        home,
        Kind::Loadout,
        "badref",
        "protocol = \"CYBER_V1\"\ninstincts = [\"Not Valid\"]\n",
    );
    refused(read_loadout(home, "badref"), &file, "not an instinct name");
}

#[test]
fn a_bad_name_is_refused_before_any_file_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    for bad in ["Web", "1up", "a_b", "", "../x", &"a".repeat(33)] {
        let line = read_loadout(home, bad).unwrap_err().to_string();
        assert!(
            line.contains("is not a valid loadout name"),
            "{bad}: {line}"
        );
        assert!(line.contains("loadouts"), "{line}");
        let line = read_instinct(home, bad).unwrap_err().to_string();
        assert!(
            line.contains("is not a valid instinct name"),
            "{bad}: {line}"
        );
    }
    assert!(valid_name("web-2"));
}

#[test]
fn a_missing_loadout_or_instinct_is_named_in_the_line() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    loadout(home, "web", &["frontend"]);
    assert_eq!(
        resolve(home, "web", &claude(vec![]))
            .unwrap_err()
            .to_string(),
        "instinct \"frontend\" not found"
    );
    assert_eq!(
        resolve(home, "ops", &claude(vec![]))
            .unwrap_err()
            .to_string(),
        "loadout \"ops\" not found"
    );
}

#[test]
fn the_hash_of_a_fixture_list_is_a_known_digest() {
    assert_eq!(
        hash(
            RowAgent::ClaudeCode,
            "default",
            &names(&["design", "feel"]),
            &names(&["alpha", "zed"])
        ),
        "5450b973270adff6236581a12009c70d08670fc50e95cfa121313bc6de9f574d"
    );
    assert_eq!(
        hash(
            RowAgent::Codex,
            "codex",
            &names(&["feel"]),
            &names(&["zed"])
        ),
        "7013c0c1256fba767efb29aab07d9382cc74951a852d6fea08bc5844d4c44122"
    );
    assert_eq!(
        hash(RowAgent::ClaudeCode, "work", &[], &[]),
        "cdf159e54fb7cddb7ec8009d57dceb81c4c477a787591309414ec5c2e847b277"
    );
}

#[test]
fn the_hash_changes_exactly_when_the_list_does() {
    let base = hash(
        RowAgent::ClaudeCode,
        "default",
        &names(&["design", "feel"]),
        &names(&["alpha"]),
    );
    let same_reordered = hash(
        RowAgent::ClaudeCode,
        "default",
        &names(&["feel", "design"]),
        &names(&["alpha"]),
    );
    assert_eq!(base, same_reordered);
    let changed = [
        hash(
            RowAgent::Codex,
            "default",
            &names(&["design", "feel"]),
            &names(&["alpha"]),
        ),
        hash(
            RowAgent::ClaudeCode,
            "work",
            &names(&["design", "feel"]),
            &names(&["alpha"]),
        ),
        hash(
            RowAgent::ClaudeCode,
            "default",
            &names(&["design"]),
            &names(&["alpha"]),
        ),
        hash(
            RowAgent::ClaudeCode,
            "default",
            &names(&["design", "feel"]),
            &names(&["alpha", "beta"]),
        ),
        hash(
            RowAgent::ClaudeCode,
            "default",
            &names(&["design", "feel", "alpha"]),
            &[],
        ),
        hash(
            RowAgent::ClaudeCode,
            "default",
            &names(&["design"]),
            &names(&["feel", "alpha"]),
        ),
    ];
    for (i, h) in changed.iter().enumerate() {
        assert_ne!(*h, base, "variant {i}");
        assert_eq!(h.len(), 64);
    }
    let mut all = changed.to_vec();
    all.push(base);
    all.sort();
    all.dedup();
    assert_eq!(all.len(), 7);
}

#[test]
fn the_hash_ignores_the_loadout_and_the_instincts_that_made_the_list() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    instinct(home, "one", &["feel"]);
    instinct(home, "two", &["feel", "deploy"]);
    loadout(home, "a", &["one"]);
    loadout(home, "b", &["two"]);
    loadout(home, "c", &["one", "two"]);
    let profile = claude(vec![personal("feel"), personal("deploy")]);
    let a = resolve(home, "a", &profile).unwrap();
    let b = resolve(home, "b", &profile).unwrap();
    let c = resolve(home, "c", &profile).unwrap();
    assert_ne!(a.hash, b.hash);
    assert_eq!(b.hash, c.hash);
}

fn defaults(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

fn chosen(flag: Option<&str>, list: &[&str], profile: &str, folder: &str) -> Option<(String, Via)> {
    choose(
        flag,
        &defaults(list),
        Some(Path::new("/Users/me")),
        profile,
        Path::new(folder),
    )
    .map(|c| (c.name, c.via))
}

fn got(name: &str, via: Via) -> Option<(String, Via)> {
    Some((name.to_owned(), via))
}

#[test]
fn the_flag_beats_every_default_and_none_means_no_loadout() {
    let list = ["profile:work=web", "project:/u/code=ios"];
    assert_eq!(
        chosen(Some("ops"), &list, "work", "/u/code"),
        got("ops", Via::Flag)
    );
    assert_eq!(chosen(Some("none"), &list, "work", "/u/code"), None);
    assert_eq!(chosen(None, &[], "work", "/u/code"), None);
}

#[test]
fn the_longest_project_beats_a_shorter_one_and_a_profile() {
    let list = [
        "profile:work=profile-loadout",
        "project:/u/code=outer",
        "project:~/code/site=inner",
        "project:/Users/me/code=home",
    ];
    let at = |folder: &str| chosen(None, &list, "work", folder);
    assert_eq!(at("/Users/me/code/site/src"), got("inner", Via::Project));
    assert_eq!(at("/Users/me/code/other"), got("home", Via::Project));
    assert_eq!(at("/u/code/site"), got("outer", Via::Project));
    assert_eq!(at("/u/codex"), got("profile-loadout", Via::Profile));
    assert_eq!(chosen(None, &list, "other", "/elsewhere"), None);
}

#[test]
fn a_codex_default_is_the_profile_named_codex() {
    let list = ["profile:codex=ops", "profile:default=web"];
    assert_eq!(chosen(None, &list, "codex", "/x"), got("ops", Via::Profile));
    assert_eq!(
        chosen(None, &list, "default", "/x"),
        got("web", Via::Profile)
    );
    assert_eq!(chosen(None, &list, "work", "/x"), None);
}

#[test]
fn an_entry_that_does_not_parse_is_skipped_and_a_name_is_lower_cased() {
    let list = [
        "project:relative=web",
        "profile:work",
        "profile:work=Not A Name",
        "profile:work=Web",
    ];
    assert_eq!(chosen(None, &list, "work", "/x"), got("web", Via::Profile));
    assert_eq!(Via::Flag.as_str(), "flag");
    assert_eq!(Via::Project.as_str(), "project");
    assert_eq!(Via::Profile.as_str(), "profile");
}

#[test]
fn listing_reads_each_file_once_and_marks_what_cannot_be_read() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    assert!(list(home).is_empty());
    instinct(home, "one", &["feel"]);
    loadout(home, "a", &["one"]);
    loadout(home, "b", &["gone"]);
    put(
        home,
        Kind::Loadout,
        "none",
        "protocol = \"CYBER_V1\"\ninstincts = []\n",
    );
    fs::create_dir_all(home.join("loadouts/folder.toml")).unwrap();
    fs::write(home.join("loadouts/.hidden.toml"), "x").unwrap();
    let found = list(home);
    let names: Vec<&str> = found.loadouts.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["a", "b", "none"]);
    assert_eq!(found.loadouts[0].members, ["one"]);
    assert_eq!(found.loadouts[0].problem, None);
    assert_eq!(
        found.loadouts[1].problem.as_deref(),
        Some("instinct \"gone\" not found")
    );
    assert!(found.loadouts[2].problem.is_some());
    assert_eq!(found.instincts[0].members, ["feel"]);
    assert_eq!(found.problems().len(), 2);
}

#[test]
fn the_launch_arguments_name_each_hidden_skill_and_escape_a_codex_path() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    instinct(home, "none-kept", &[]);
    loadout(home, "empty", &["none-kept"]);
    let claude_profile = claude(vec![personal("feel"), personal("deploy")]);
    let r = resolve(home, "empty", &claude_profile).unwrap();
    assert_eq!(
        launch_args(&r, &claude_profile).unwrap(),
        [
            "claude",
            "--settings",
            "{\"skillOverrides\":{\"deploy\":\"off\",\"feel\":\"off\"}}"
        ]
    );

    let mut odd = skill("odd", Source::CodexUser, Switch::Unavailable("none".into()));
    odd.skill.path = PathBuf::from("/h/q\"u\\ote/odd/SKILL.md");
    let codex_profile = ProfileCost {
        agent: RowAgent::Codex,
        profile: "codex".to_owned(),
        skills: vec![odd.clone()],
    };
    let r = resolve(home, "empty", &codex_profile).unwrap();
    assert_eq!(
        launch_args(&r, &codex_profile).unwrap(),
        [
            "codex",
            "-c",
            "skills.config=[{path=\"/h/q\\\"u\\\\ote/odd/SKILL.md\",enabled=false}]"
        ]
    );

    odd.skill.path = PathBuf::from("/h/new\nline/SKILL.md");
    let bad = ProfileCost {
        skills: vec![odd],
        ..codex_profile
    };
    let r = resolve(home, "empty", &bad).unwrap();
    assert_eq!(
        launch_args(&r, &bad).unwrap_err(),
        "a skill path Codex can't take"
    );

    let none_hidden = ProfileCost {
        skills: Vec::new(),
        ..bad
    };
    let r = resolve(home, "empty", &none_hidden).unwrap();
    assert_eq!(launch_args(&r, &none_hidden).unwrap(), ["codex"]);
}

#[cfg(unix)]
fn writable(dir: &Path) {
    use std::os::unix::fs::PermissionsExt as _;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o755)).unwrap();
    fs::set_permissions(dir.join("origin.json"), fs::Permissions::from_mode(0o644)).unwrap();
}

#[cfg(not(unix))]
fn writable(_dir: &Path) {}

fn installed_sample(home: &Path) -> String {
    crate::loadouts::install::tests::install_fixture(home);
    crate::loadouts::install::read_origin(&crate::loadouts::install::loadout_dir(home, "sample"))
        .unwrap()
        .pack_hash
}

#[test]
fn an_installed_loadout_resolves_to_its_own_skills_and_the_persons_always_instinct() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let content = installed_sample(home);
    instinct(home, ALWAYS, &["kept"]);
    let profile = claude(vec![
        personal("kept"),
        personal("swatch"),
        personal("other"),
    ]);

    let got = resolve(home, "sample", &profile).unwrap();
    assert_eq!(got.installed, names(&["outline", "swatch", "tone"]));
    assert_eq!(got.on, names(&["kept"]));
    assert_eq!(got.hidden, names(&["other", "swatch"]));
    assert_eq!(
        got.plugin_dir,
        Some(home.join("installed/loadouts/sample/plugin"))
    );
    assert_eq!(
        got.hash,
        hash_installed(
            RowAgent::ClaudeCode,
            "default",
            &got.on,
            &got.hidden,
            Some(("sample", &content))
        )
    );
    assert_ne!(
        got.hash,
        hash(RowAgent::ClaudeCode, "default", &got.on, &got.hidden)
    );
}

#[test]
fn the_loadout_hash_has_one_installed_line_after_the_hidden_lines() {
    let on = names(&["a"]);
    let hidden = names(&["b"]);
    let expected = crate::hash(
        b"agent\tclaude-code\nprofile\tdefault\non\ta\nhidden\tb\ninstalled\tweb\tcafe\n",
    );
    assert_eq!(
        hash_installed(
            RowAgent::ClaudeCode,
            "default",
            &on,
            &hidden,
            Some(("web", "cafe"))
        ),
        expected
    );
    let plain = crate::hash(b"agent\tclaude-code\nprofile\tdefault\non\ta\nhidden\tb\n");
    assert_eq!(hash(RowAgent::ClaudeCode, "default", &on, &hidden), plain);
    assert_eq!(
        hash_installed(RowAgent::ClaudeCode, "default", &on, &hidden, None),
        plain
    );
}

#[test]
fn an_update_of_an_installed_loadout_changes_its_hash() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    installed_sample(home);
    let profile = claude(vec![personal("kept")]);
    let before = resolve(home, "sample", &profile).unwrap().hash;
    let dir = home.join("installed/loadouts/sample");
    let mut origin = crate::loadouts::install::read_origin(&dir).unwrap();
    origin.pack_hash = "e".repeat(64);
    writable(&dir);
    origin.save(&dir).unwrap();
    let after = resolve(home, "sample", &profile).unwrap().hash;
    assert_ne!(before, after);
}

#[test]
fn a_personal_and_an_installed_loadout_with_one_name_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    installed_sample(home);
    instinct(home, "design", &["kept"]);
    loadout(home, "sample", &["design"]);
    let profile = claude(vec![personal("kept")]);
    assert_eq!(source(home, "sample"), LoadoutSource::Both);
    let line = resolve(home, "sample", &profile).unwrap_err().to_string();
    assert_eq!(
        line,
        "two loadouts named sample: yours and an installed one"
    );
}

#[test]
fn the_source_is_personal_installed_or_both() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    assert_eq!(source(home, "sample"), LoadoutSource::Personal);
    assert_eq!(source(home, "none"), LoadoutSource::Personal);
    assert_eq!(source(home, "../x"), LoadoutSource::Personal);
    installed_sample(home);
    assert_eq!(source(home, "sample"), LoadoutSource::Installed);
    assert_eq!(source(home, "other"), LoadoutSource::Personal);
}

#[test]
fn an_installed_loadout_without_a_readable_receipt_does_not_resolve() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    installed_sample(home);
    let origin = home.join("installed/loadouts/sample/origin.json");
    writable(&home.join("installed/loadouts/sample"));
    fs::write(&origin, "{").unwrap();
    let line = resolve(home, "sample", &claude(Vec::new()))
        .unwrap_err()
        .to_string();
    assert!(line.contains("origin.json"), "{line}");
}

#[test]
fn a_listed_name_is_an_installed_skill_only_with_a_valid_loadout_prefix() {
    assert_eq!(installed_skill("loadout-web:feel"), Some(("web", "feel")));
    assert_eq!(installed_skill("loadout-a-b:x:y"), Some(("a-b", "x:y")));
    for not in [
        "cyber:feel",
        "feel",
        "loadout-web",
        "loadout-web:",
        "loadout-:feel",
        "loadout-Web:feel",
        "loadout-9:feel",
        "plugin:loadout-web:feel",
    ] {
        assert_eq!(installed_skill(not), None, "{not}");
    }
}

#[test]
fn launch_args_pass_the_plugin_folder_to_claude_and_refuse_codex() {
    let mut r = resolve_names(&Default::default(), "sample", &claude(Vec::new()));
    r.plugin_dir = Some(PathBuf::from("/h/installed/loadouts/sample/plugin"));
    assert_eq!(
        launch_args(&r, &claude(Vec::new())).unwrap(),
        [
            "claude",
            "--plugin-dir",
            "/h/installed/loadouts/sample/plugin"
        ]
    );
    r.hidden = names(&["gone"]);
    let args = launch_args(&r, &claude(Vec::new())).unwrap();
    assert_eq!(
        args[..3],
        [
            "claude",
            "--plugin-dir",
            "/h/installed/loadouts/sample/plugin"
        ]
    );
    assert_eq!(args[3], "--settings");
    r.plugin_dir = Some(PathBuf::from("/h/line\nbreak"));
    assert!(launch_args(&r, &claude(Vec::new()))
        .unwrap_err()
        .contains("can't take"));
    let mut codex = resolve_names(
        &Default::default(),
        "sample",
        &ProfileCost {
            agent: RowAgent::Codex,
            profile: "codex".to_owned(),
            skills: Vec::new(),
        },
    );
    codex.plugin_dir = Some(PathBuf::from("/h/plugin"));
    assert_eq!(
        launch_args(&codex, &claude(Vec::new())).unwrap_err(),
        "installed loadouts are claude code only"
    );
}
