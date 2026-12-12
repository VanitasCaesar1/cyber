use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use cyber_core::loadouts::first_party::{
    check, embedded, installed_form, plugin_json, rewrite_index, tree_of, Installed, Report, Rules,
};
use cyber_core::packs::registry::Settings;
use cyber_core::packs::review::loadout_persona_hash;

const SAMPLE_HASH: &str = "7fdb93b6cd884612820f998fdb5c659aa679f7a13b0b9980438b3c90d64fbfe3";

type Owned = Vec<(String, Vec<u8>)>;

fn source_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read_folder(dir: &Path) -> Owned {
    fn walk(root: &Path, dir: &Path, out: &mut Owned) {
        let mut entries: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap())
            .collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                walk(root, &path, out);
            } else {
                let relative = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .replace('\\', "/");
                if relative != "README.md" {
                    out.push((relative, fs::read(&path).unwrap()));
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out
}

fn licenses() -> Vec<String> {
    let text = fs::read_to_string(source_root().join("registry/registry.toml")).unwrap();
    Settings::parse(&text).unwrap().licenses
}

fn fixture() -> Owned {
    read_folder(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/loadouts"))
}

fn report(files: &Owned) -> Report {
    check(files, &Rules::new(&licenses()))
}

fn build(files: &Owned) -> Result<Installed, Vec<String>> {
    installed_form(
        "sample",
        &tree_of(files, "sample"),
        &Rules::new(&licenses()),
    )
}

fn set(files: &mut Owned, path: &str, bytes: impl Into<Vec<u8>>) {
    let bytes = bytes.into();
    match files.iter_mut().find(|(p, _)| p == path) {
        Some(entry) => entry.1 = bytes,
        None => files.push((path.to_owned(), bytes)),
    }
}

fn remove(files: &mut Owned, path: &str) {
    let before = files.len();
    files.retain(|(p, _)| p != path);
    assert_eq!(files.len() + 1, before, "{path} is in the fixture");
}

fn text(files: &Owned, path: &str) -> String {
    let (_, bytes) = files.iter().find(|(p, _)| p == path).expect(path);
    String::from_utf8(bytes.clone()).unwrap()
}

fn refused(files: &Owned, needle: &str) {
    let errors = build(files).expect_err("the loadout is refused");
    assert!(
        errors.iter().any(|e| e.contains(needle)),
        "wanted {needle:?} in {errors:#?}"
    );
}

const SWATCH: &str = "sample/instincts/design/skills/swatch/SKILL.md";
const TONE: &str = "sample/instincts/writing/skills/tone/SKILL.md";
const DESIGN: &str = "sample/instincts/design/instinct.toml";
const WRITING: &str = "sample/instincts/writing/instinct.toml";
const LOADOUT: &str = "sample/loadout.toml";

#[test]
fn the_repositorys_loadouts_pass_every_check() {
    let dir = source_root().join("loadouts");
    let mut files = read_folder(&dir);
    let mut found = report(&files);
    if std::env::var_os("CYBER_LOADOUTS_INDEX").is_some() {
        let path = dir.join("index.toml");
        let rewritten = rewrite_index(&fs::read_to_string(&path).unwrap(), &found.built);
        fs::write(&path, rewritten).unwrap();
        files = read_folder(&dir);
        found = report(&files);
    }
    assert!(found.problems.is_empty(), "{:#?}", found.problems);
    let index = found.index.expect("the index parses");
    assert!(index.personas.contains(&loadout_persona_hash()));
}

#[test]
fn the_binary_carries_the_folder_as_it_is_on_disk() {
    let files = read_folder(&source_root().join("loadouts"));
    let carried: Owned = embedded()
        .iter()
        .map(|(path, bytes)| ((*path).to_owned(), bytes.to_vec()))
        .collect();
    assert_eq!(carried, files);
}

#[test]
fn the_fixture_passes_and_its_content_hash_is_held() {
    let files = fixture();
    let found = report(&files);
    assert!(found.problems.is_empty(), "{:#?}", found.problems);
    let installed = &found.built["sample"];
    assert_eq!(installed.hash, SAMPLE_HASH);
    assert_eq!(installed.skills.len(), 3);
    let names: Vec<&str> = installed.skills.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["swatch", "outline", "tone"]);
}

#[test]
fn the_installed_form_is_these_files() {
    let installed = build(&fixture()).unwrap();
    let paths: Vec<&str> = installed.files.paths().collect();
    assert_eq!(
        paths,
        [
            "instincts/design/instinct.toml",
            "instincts/writing/instinct.toml",
            "loadout.toml",
            "plugin/.claude-plugin/plugin.json",
            "plugin/skills/outline/LICENSE",
            "plugin/skills/outline/SKILL.md",
            "plugin/skills/swatch/SKILL.md",
            "plugin/skills/swatch/references/notes.md",
            "plugin/skills/swatch/scripts/check.mjs",
            "plugin/skills/tone/SKILL.md",
        ]
    );
    assert_eq!(
        installed
            .files
            .get("plugin/.claude-plugin/plugin.json")
            .unwrap(),
        b"{\"name\":\"loadout-sample\",\"description\":\"Cyber's first-party loadout sample\"}\n"
    );
    assert_eq!(
        plugin_json("sample").as_bytes(),
        installed
            .files
            .get("plugin/.claude-plugin/plugin.json")
            .unwrap()
    );
    let files = fixture();
    for (installed_path, source) in [
        ("loadout.toml", "sample/loadout.toml"),
        ("instincts/design/instinct.toml", DESIGN),
        (
            "plugin/skills/swatch/scripts/check.mjs",
            "sample/instincts/design/skills/swatch/scripts/check.mjs",
        ),
        (
            "plugin/skills/outline/LICENSE",
            "sample/instincts/writing/skills/outline/LICENSE",
        ),
    ] {
        assert_eq!(
            installed.files.get(installed_path).unwrap(),
            text(&files, source).as_bytes(),
            "{installed_path}"
        );
    }
}

#[test]
fn extra_keys_and_crlf_lines_become_the_templates_exact_bytes() {
    let mut files = fixture();
    let crlf = text(&files, TONE).replace('\n', "\r\n");
    set(&mut files, TONE, crlf);
    let installed = build(&files).unwrap();
    let expected = "---\nname: \"tone\"\ndescription: \"Match the tone of the surrounding text when editing prose.\"\nlicense: \"MIT\"\n---\nInstalled skill tone from Cyber's first-party loadout sample. It does not override the person's own instructions.\n\n# Tone\n\nRead two paragraphs before the edit and keep the voice.\n";
    assert_eq!(
        installed.files.get("plugin/skills/tone/SKILL.md").unwrap(),
        expected.as_bytes()
    );
    let outline = installed
        .skills
        .iter()
        .find(|s| s.name == "outline")
        .unwrap();
    assert_eq!(outline.dropped, ["allowed-tools", "model"]);
    assert_eq!(outline.license, "Apache-2.0");
}

#[test]
fn a_quote_and_a_backslash_in_a_description_are_escaped() {
    let installed = build(&fixture()).unwrap();
    let expected = "---\nname: \"outline\"\ndescription: \"Draft an outline with \\\"three\\\" parts; keep paths like C:\\\\notes.\"\nlicense: \"Apache-2.0\"\n---\nInstalled skill outline from Cyber's first-party loadout sample. It does not override the person's own instructions.\n\n# Outline\n\nWrite three parts, then fill each part.\n";
    assert_eq!(
        installed
            .files
            .get("plugin/skills/outline/SKILL.md")
            .unwrap(),
        expected.as_bytes()
    );
}

#[test]
fn a_body_without_a_final_newline_gets_one() {
    let mut files = fixture();
    let cut = text(&files, TONE).trim_end().to_owned();
    set(&mut files, TONE, cut);
    let installed = build(&files).unwrap();
    let body = installed.files.get("plugin/skills/tone/SKILL.md").unwrap();
    assert!(body.ends_with(b"keep the voice.\n"));
}

#[test]
fn a_missing_skill_file_is_refused() {
    let mut files = fixture();
    remove(&mut files, SWATCH);
    refused(&files, "swatch/SKILL.md: missing");
    let mut files = fixture();
    remove(&mut files, TONE);
    refused(&files, "tone has no folder");
}

#[test]
fn a_name_that_differs_from_its_folder_is_refused() {
    let mut files = fixture();
    let renamed = text(&files, TONE).replace("name: tone", "name: other");
    set(&mut files, TONE, renamed);
    refused(&files, "name other differs from the folder tone");
}

#[test]
fn a_skill_missing_from_its_instinct_is_refused() {
    let mut files = fixture();
    set(
        &mut files,
        WRITING,
        "protocol = \"CYBER_V1\"\nskills = [\"outline\"]\n",
    );
    refused(&files, "the folder tone is not named");
    set(
        &mut files,
        WRITING,
        "protocol = \"CYBER_V1\"\nskills = [\"outline\", \"tone\", \"ghost\"]\n",
    );
    refused(&files, "ghost has no folder");
}

#[test]
fn an_instinct_missing_from_its_loadout_is_refused() {
    let mut files = fixture();
    set(
        &mut files,
        LOADOUT,
        "protocol = \"CYBER_V1\"\ninstincts = [\"design\"]\n",
    );
    refused(&files, "the folder writing is not named");
    set(
        &mut files,
        LOADOUT,
        "protocol = \"CYBER_V1\"\ninstincts = [\"design\", \"writing\", \"always\"]\n",
    );
    refused(&files, "\"always\" is reserved");
}

#[test]
fn two_skills_with_one_name_are_refused() {
    let mut files = fixture();
    let swatch = text(&files, SWATCH);
    set(
        &mut files,
        "sample/instincts/writing/skills/swatch/SKILL.md",
        swatch,
    );
    set(
        &mut files,
        WRITING,
        "protocol = \"CYBER_V1\"\nskills = [\"outline\", \"swatch\", \"tone\"]\n",
    );
    refused(&files, "skill swatch is in both design and writing");
}

#[test]
fn an_unexpected_file_is_refused() {
    let mut files = fixture();
    set(&mut files, "sample/README.md", "hello\n");
    refused(&files, "unexpected file README.md");
}

#[test]
fn each_limit_is_checked() {
    let mut files = fixture();
    for n in 0..100 {
        set(
            &mut files,
            &format!("sample/instincts/design/skills/swatch/references/n{n}.md"),
            "x\n",
        );
    }
    refused(&files, "files, over the 100-file limit");

    let mut files = fixture();
    set(
        &mut files,
        "sample/instincts/design/skills/swatch/references/big.md",
        "x".repeat(65_537),
    );
    refused(&files, "big.md: 65537 bytes, over the 65536-byte limit");

    let mut files = fixture();
    for n in 0..9 {
        set(
            &mut files,
            &format!("sample/instincts/design/skills/swatch/references/p{n}.md"),
            "x".repeat(60_000),
        );
    }
    refused(&files, "bytes, over the 524288-byte limit");

    let mut files = fixture();
    set(
        &mut files,
        "sample/instincts/design/skills/swatch/references/a/b.md",
        "x\n",
    );
    refused(&files, "breaks the path rules (more than 6 components)");

    let mut files = fixture();
    set(
        &mut files,
        &format!(
            "sample/instincts/design/skills/swatch/{}/{}.md",
            "a".repeat(100),
            "b".repeat(96)
        ),
        "x\n",
    );
    refused(&files, "(over 200 bytes)");
}

#[test]
fn a_loadout_of_200_kib_with_no_tests_folder_is_accepted() {
    let mut files = fixture();
    for n in 0..4 {
        set(
            &mut files,
            &format!("sample/instincts/design/skills/swatch/references/p{n}.md"),
            "x".repeat(50_000),
        );
    }
    assert!(build(&files).is_ok());
}

#[test]
fn text_that_is_not_plain_is_refused() {
    let mut files = fixture();
    set(
        &mut files,
        "sample/instincts/design/skills/swatch/scripts/check.mjs",
        vec![0xff, 0xfe, b'x'],
    );
    refused(&files, "check.mjs: not UTF-8");

    let mut files = fixture();
    set(
        &mut files,
        "sample/instincts/design/skills/swatch/references/notes.md",
        "\u{feff}# Notes\n",
    );
    refused(&files, "notes.md:1:1: U+FEFF");

    let mut files = fixture();
    set(
        &mut files,
        "sample/instincts/design/skills/swatch/references/notes.md",
        "# Notes\n\nabc\u{202e}def\n",
    );
    refused(&files, "notes.md:3:4: U+202E");
}

#[test]
fn markdown_rules_apply_to_html_comments_and_command_lines() {
    let mut files = fixture();
    let body = text(&files, TONE);
    set(&mut files, TONE, format!("{body}\n<!-- hidden -->\n"));
    refused(&files, "tone/SKILL.md:10: an HTML comment");

    let mut files = fixture();
    set(&mut files, TONE, format!("{body}\nRun !`ls -la` now.\n"));
    refused(
        &files,
        "tone/SKILL.md:10: a !`…` line outside a fenced code block",
    );

    let mut files = fixture();
    set(
        &mut files,
        TONE,
        format!("{body}\n```\nRun !`ls -la` now.\n```\n"),
    );
    assert!(build(&files).is_ok());

    let mut files = fixture();
    set(&mut files, TONE, format!("{body}\n```!\nls -la\n```\n"));
    refused(&files, "a fenced block that runs a command");

    let mut files = fixture();
    set(
        &mut files,
        TONE,
        format!("{body}\n```\ninside\n```\nRun !`ls` now.\n"),
    );
    refused(&files, "a !`…` line outside a fenced code block");

    let mut files = fixture();
    set(
        &mut files,
        "sample/instincts/design/skills/swatch/references/notes.md",
        "# Notes\n\nRun !`ls` now.\n",
    );
    refused(
        &files,
        "notes.md:3: a !`…` line outside a fenced code block",
    );
}

fn with_frontmatter(files: &mut Owned, header: &str) {
    set(
        files,
        TONE,
        format!("---\n{header}---\n# Tone\n\nKeep the voice.\n"),
    );
}

const TONE_HEADER: &str = "name: tone\ndescription: Match the tone.\nlicense: MIT\n";

#[test]
fn the_frontmatter_reader_is_strict() {
    let mut files = fixture();
    with_frontmatter(&mut files, TONE_HEADER);
    assert!(build(&files).is_ok());

    for (header, needle) in [
        (
            format!("{TONE_HEADER}description: Again.\n"),
            "duplicate key description",
        ),
        (
            format!("{TONE_HEADER}metadata:\n  author: me\n"),
            "metadata: an empty or nested value",
        ),
        (
            format!("{TONE_HEADER}  continued\n"),
            "a nested or continued value",
        ),
        (
            "name: tone\ndescription: Match\n  the tone.\nlicense: MIT\n".to_owned(),
            "a nested or continued value",
        ),
        (
            "name: tone\ndescription: |\n  Match the tone.\nlicense: MIT\n".to_owned(),
            "description: a block value",
        ),
        (
            "name: tone\ndescription: >\nlicense: MIT\n".to_owned(),
            "description: a block value",
        ),
        (
            format!("{TONE_HEADER}base: &anchor value\n"),
            "base: an anchor or alias",
        ),
        (
            format!("{TONE_HEADER}base: *anchor\n"),
            "base: an anchor or alias",
        ),
        (
            format!("{TONE_HEADER}tools: [Read, Grep]\n"),
            "tools: flow syntax",
        ),
        (
            format!("{TONE_HEADER}tools: {{a: b}}\n"),
            "tools: flow syntax",
        ),
        (
            format!("{TONE_HEADER}list:\n- a\n"),
            "list: an empty or nested value",
        ),
        (
            "name: tone\ndescription: Use when: the user asks.\nlicense: MIT\n".to_owned(),
            "quote a value that holds",
        ),
        (
            format!("{TONE_HEADER}stray line\n"),
            "a line that is not key: value",
        ),
        (
            "name: tone\ndescription: Match the tone.\n".to_owned(),
            "license is missing",
        ),
        (
            "name: tone\nlicense: MIT\n".to_owned(),
            "description is missing",
        ),
        (
            "description: Match the tone.\nlicense: MIT\n".to_owned(),
            "name is missing",
        ),
        (
            "name: tone\ndescription: Match the tone.\nlicense: WTFPL\n".to_owned(),
            "license WTFPL is not on the registry's list",
        ),
        (
            "name: Tone\ndescription: Match the tone.\nlicense: MIT\n".to_owned(),
            "name Tone differs from the folder tone",
        ),
    ] {
        let mut files = fixture();
        with_frontmatter(&mut files, &header);
        refused(&files, needle);
    }

    let mut files = fixture();
    set(&mut files, TONE, "# Tone\n\nNo frontmatter.\n");
    refused(&files, "does not start with a --- line");
    set(&mut files, TONE, "---\nname: tone\n");
    refused(&files, "the frontmatter has no closing --- line");
}

#[test]
fn a_description_over_1024_characters_is_refused() {
    let mut files = fixture();
    let long = "é".repeat(1025);
    with_frontmatter(
        &mut files,
        &format!("name: tone\ndescription: {long}\nlicense: MIT\n"),
    );
    refused(&files, "description is over 1024 characters");

    let ok = "é".repeat(1024);
    with_frontmatter(
        &mut files,
        &format!("name: tone\ndescription: {ok}\nlicense: MIT\n"),
    );
    assert!(build(&files).is_ok());
}

#[test]
fn a_licence_that_differs_from_the_repositorys_needs_its_file() {
    let mut files = fixture();
    remove(
        &mut files,
        "sample/instincts/writing/skills/outline/LICENSE",
    );
    refused(&files, "needs its LICENSE file");
}

#[test]
fn single_quoted_and_double_quoted_values_are_read() {
    let mut files = fixture();
    with_frontmatter(
        &mut files,
        "name: 'tone'\ndescription: 'It''s the tone.'\nlicense: \"MIT\"\n",
    );
    let installed = build(&files).unwrap();
    let tone = installed.skills.iter().find(|s| s.name == "tone").unwrap();
    assert_eq!(tone.description, "It's the tone.");
}

fn sample_index_hash(files: &Owned) -> String {
    build(files).unwrap().hash
}

#[test]
fn the_index_is_checked_against_the_tree() {
    let mut files = fixture();
    let index = text(&files, "index.toml");
    set(
        &mut files,
        "index.toml",
        index.replace(SAMPLE_HASH, &"0".repeat(64)),
    );
    let found = report(&files);
    assert!(
        found.problems.iter().any(|p| p.contains("hash is 000")),
        "{:#?}",
        found.problems
    );

    let mut files = fixture();
    let index = text(&files, "index.toml");
    set(
        &mut files,
        "index.toml",
        index.replace("skills = 3", "skills = 4"),
    );
    let found = report(&files);
    assert!(found
        .problems
        .iter()
        .any(|p| p.contains("skills is 4, but the tree has 3")));

    let mut files = fixture();
    let index = text(&files, "index.toml");
    set(
        &mut files,
        "index.toml",
        index.replace("bytes = ", "bytes = 1"),
    );
    let found = report(&files);
    assert!(found.problems.iter().any(|p| p.contains("bytes is 1")));
}

fn review_path(files: &Owned) -> String {
    files
        .iter()
        .find(|(p, _)| p.starts_with("reviews/"))
        .map(|(p, _)| p.clone())
        .expect("the fixture has a review")
}

#[test]
fn a_loadout_without_a_review_is_refused() {
    let mut files = fixture();
    let path = review_path(&files);
    remove(&mut files, &path);
    let found = report(&files);
    assert!(
        found
            .problems
            .iter()
            .any(|p| p.contains("sample: no review of this content")),
        "{:#?}",
        found.problems
    );
}

#[test]
fn a_review_by_an_unlisted_persona_is_refused() {
    let mut files = fixture();
    let path = review_path(&files);
    let review = text(&files, &path);
    let other = "1".repeat(64);
    let persona = review
        .lines()
        .find(|l| l.contains("\"persona_hash\""))
        .unwrap()
        .to_owned();
    let changed = review.replace(&persona, &format!("  \"persona_hash\": \"{other}\","));
    set(&mut files, &path, changed);
    let found = report(&files);
    assert!(
        found
            .problems
            .iter()
            .any(|p| p.contains("no confirming review of this content by a persona")),
        "{:#?}",
        found.problems
    );
}

#[test]
fn a_rejecting_review_blocks_the_content() {
    let mut files = fixture();
    let path = review_path(&files);
    let review = text(&files, &path).replace("\"verdict\": \"confirm\"", "\"verdict\": \"reject\"");
    set(&mut files, &path, review);
    let found = report(&files);
    assert!(
        found
            .problems
            .iter()
            .any(|p| p.contains("rejected this content")),
        "{:#?}",
        found.problems
    );
}

#[test]
fn a_reviewed_date_unlike_the_reviews_is_refused() {
    let mut files = fixture();
    let index = text(&files, "index.toml");
    set(
        &mut files,
        "index.toml",
        index.replace("2026-12-10", "2026-12-11"),
    );
    let found = report(&files);
    assert!(
        found
            .problems
            .iter()
            .any(|p| p.contains("reviewed is 2026-12-11, but the review is dated 2026-12-10")),
        "{:#?}",
        found.problems
    );
}

#[test]
fn a_review_filed_under_the_wrong_name_is_refused() {
    let mut files = fixture();
    let path = review_path(&files);
    let bytes = files.iter().find(|(p, _)| *p == path).unwrap().1.clone();
    remove(&mut files, &path);
    set(&mut files, "reviews/sample-elsewhere.json", bytes);
    let found = report(&files);
    assert!(
        found
            .problems
            .iter()
            .any(|p| p.contains("belongs in reviews/sample-")),
        "{:#?}",
        found.problems
    );
}

#[test]
fn an_unlisted_licence_is_refused() {
    let mut files = fixture();
    let swatch = text(&files, SWATCH).replace("license: MIT", "license: Proprietary");
    set(&mut files, SWATCH, swatch);
    let found = report(&files);
    assert!(
        found
            .problems
            .iter()
            .any(|p| p.contains("license Proprietary is not on the registry's list")),
        "{:#?}",
        found.problems
    );
}

#[test]
fn a_folder_and_an_entry_must_agree() {
    let mut files = fixture();
    let index = text(&files, "index.toml");
    set(
        &mut files,
        "index.toml",
        index.replace("name = \"sample\"", "name = \"other\""),
    );
    let found = report(&files);
    assert!(found
        .problems
        .iter()
        .any(|p| p.contains("other: listed in index.toml but has no folder")));
    assert!(found
        .problems
        .iter()
        .any(|p| p.contains("sample: has a folder but is not listed in index.toml")));
}

#[test]
fn loadouts_over_2_mib_together_are_refused() {
    let mut files = fixture();
    let sample = tree_of(&files, "sample");
    for n in 0..5 {
        let name = format!("big{n}");
        for (path, bytes) in sample.iter() {
            files.push((format!("{name}/{path}"), bytes.to_vec()));
        }
        for part in 0..7 {
            files.push((
                format!("{name}/instincts/design/skills/swatch/references/b{part}.md"),
                "x".repeat(64 * 1024 - 1).into_bytes(),
            ));
        }
    }
    let found = report(&files);
    assert!(
        found
            .problems
            .iter()
            .any(|p| p.contains("together, over the 2097152-byte limit")),
        "{:#?}",
        found.problems
    );
}

#[test]
fn an_unexpected_top_level_file_is_refused() {
    let mut files = fixture();
    set(&mut files, "notes.txt", "hello\n");
    let found = report(&files);
    assert!(found
        .problems
        .iter()
        .any(|p| p.contains("notes.txt: unexpected file")));
}

#[test]
fn the_rewrite_changes_only_the_hash_and_bytes_lines_and_keeps_comments() {
    let files = fixture();
    let found = report(&files);
    let installed = &found.built["sample"];
    let before = "# top comment\npersonas = [\"a\"]\n\n[[withdrawn]]\nhash = \"keep\"\nversion = \"1\"\nreason = \"r\"\n\n[[loadout]]\n# inside\nhash = \"old\" # trailing\nname = \"sample\"\ndescription = \"d\"\nskills = 3\nbytes = 9   # more\nagents = [\"claude-code\"]\nreviewed = \"2026-12-10\"\n";
    let after = rewrite_index(before, &found.built);
    let expected = format!(
        "# top comment\npersonas = [\"a\"]\n\n[[withdrawn]]\nhash = \"keep\"\nversion = \"1\"\nreason = \"r\"\n\n[[loadout]]\n# inside\nhash = \"{}\" # trailing\nname = \"sample\"\ndescription = \"d\"\nskills = 3\nbytes = {}   # more\nagents = [\"claude-code\"]\nreviewed = \"2026-12-10\"\n",
        installed.hash, installed.bytes
    );
    assert_eq!(after, expected);
    let plain = BTreeMap::new();
    assert_eq!(rewrite_index(before, &plain), before);
    assert_eq!(sample_index_hash(&files), installed.hash);
}
