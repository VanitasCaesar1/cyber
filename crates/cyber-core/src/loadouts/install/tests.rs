use std::io::Cursor;
use std::sync::{Arc, Barrier};

use super::*;
use crate::loadouts::first_party::{check, rewrite_index, Withdrawn};
use crate::util::serial;

const STUB: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/stub-model/model.sh"
);

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/loadouts");

pub(crate) type Owned = Vec<(String, Vec<u8>)>;

fn read_folder(dir: &Path) -> Owned {
    fn walk(root: &Path, dir: &Path, out: &mut Owned) {
        let mut entries: Vec<_> = fs::read_dir(dir).unwrap().map(|e| e.unwrap()).collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                walk(root, &path, out);
            } else {
                let relative = path.strip_prefix(root).unwrap().to_str().unwrap();
                out.push((relative.to_owned(), fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out
}

fn rules() -> Rules<'static> {
    Rules::new(licenses())
}

pub(crate) fn borrowed(files: &Owned) -> Vec<(&str, &[u8])> {
    files
        .iter()
        .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
        .collect()
}

fn set(files: &mut Owned, path: &str, bytes: impl Into<Vec<u8>>) {
    let bytes = bytes.into();
    match files.iter_mut().find(|(p, _)| p == path) {
        Some(entry) => entry.1 = bytes,
        None => files.push((path.to_owned(), bytes)),
    }
}

fn text(files: &Owned, path: &str) -> String {
    let (_, bytes) = files.iter().find(|(p, _)| p == path).expect(path);
    String::from_utf8(bytes.clone()).unwrap()
}

pub(crate) fn fixture() -> Owned {
    read_folder(Path::new(FIXTURE))
}

fn consistent(mut files: Owned) -> Owned {
    let old = check(&fixture(), &rules()).built["sample"].hash.clone();
    let found = check(&files, &rules());
    let built = &found.built;
    let new = built["sample"].hash.clone();
    let index = rewrite_index(&text(&files, "index.toml"), built);
    set(&mut files, "index.toml", index);
    let review_path = format!("reviews/sample-{old}.json");
    let review = text(&files, &review_path).replace(&old, &new);
    files.retain(|(p, _)| *p != review_path);
    files.push((format!("reviews/sample-{new}.json"), review.into_bytes()));
    files
}

fn edited(path: &str, from: &str, to: &str) -> Owned {
    let mut files = fixture();
    let body = text(&files, path).replace(from, to);
    set(&mut files, path, body);
    consistent(files)
}

const TONE: &str = "sample/instincts/writing/skills/tone/SKILL.md";

fn config(home: &Path, verdict: &str) -> Config {
    let mut cfg = Config::defaults_in(home);
    cfg.reviewer_command_override = Some(
        [
            "env",
            "CYBER_STUB_REVIEW=1",
            &format!("CYBER_STUB_VERDICT={verdict}"),
            STUB,
        ]
        .map(str::to_owned)
        .to_vec(),
    );
    cfg
}

fn ready(home: &Path, files: &Owned) -> Plan {
    match prepare(home, "sample", &borrowed(files), &rules()).unwrap() {
        Prepared::Ready(plan) => *plan,
        other => panic!("{other:?}"),
    }
}

fn refused(home: &Path, files: &Owned, name: &str) -> Vec<String> {
    match prepare(home, name, &borrowed(files), &rules()).unwrap() {
        Prepared::Refused(lines) => lines,
        other => panic!("{other:?}"),
    }
}

fn proof(action: Action) -> std::result::Result<PersonConfirmed, String> {
    Ok(PersonConfirmed::for_test(action))
}

fn go(
    home: &Path,
    files: &Owned,
    verdict: &str,
    input: &str,
    precheck: Option<&str>,
) -> (Outcome, String) {
    let cfg = config(home, verdict);
    let borrowed = borrowed(files);
    let rules = rules();
    let run_with = Run {
        cfg: &cfg,
        files: &borrowed,
        rules: &rules,
        precheck: precheck.map(str::to_owned),
    };
    let mut out = Vec::new();
    let outcome = run(
        &run_with,
        "sample",
        &mut Cursor::new(input.as_bytes().to_vec()),
        &mut out,
        &proof,
    )
    .unwrap();
    (outcome, String::from_utf8(out).unwrap())
}

pub(crate) fn install_fixture(home: &Path) -> Outcome {
    go(home, &fixture(), "confirm", "sample\n", None).0
}

fn nothing_written(home: &Path) {
    assert!(!home.join("installed").exists(), "installed/ was written");
    assert!(!home.join("logs").exists(), "a log was written");
}

#[test]
fn a_name_the_build_does_not_list_is_refused_with_the_list() {
    let home = tempfile::tempdir().unwrap();
    let lines = refused(home.path(), &fixture(), "web");
    assert_eq!(
        lines,
        ["no first-party loadout named web; first-party loadouts: sample"]
    );
    let empty: Owned = vec![("index.toml".to_owned(), b"personas = []\n".to_vec())];
    let lines = refused(home.path(), &empty, "web");
    assert_eq!(
        lines,
        ["no first-party loadout named web; this build lists no first-party loadouts"]
    );
    let lines = refused(home.path(), &fixture(), "../x");
    assert!(
        lines[0].starts_with("no first-party loadout named ../x"),
        "{lines:?}"
    );
    nothing_written(home.path());
}

#[test]
fn a_loadout_whose_hash_or_review_does_not_match_is_refused() {
    let home = tempfile::tempdir().unwrap();
    let sentence = "sample in this build has no review of its content; nothing written";
    let mut changed = fixture();
    let body = text(&changed, TONE).replace("keep the voice", "keep the voice and the tone");
    set(&mut changed, TONE, body);
    assert_eq!(refused(home.path(), &changed, "sample"), [sentence]);

    let mut wrong_hash = fixture();
    let index = text(&wrong_hash, "index.toml").replace("7fdb93b6", "00000000");
    set(&mut wrong_hash, "index.toml", index);
    assert_eq!(refused(home.path(), &wrong_hash, "sample"), [sentence]);

    let mut no_review = fixture();
    no_review.retain(|(p, _)| !p.starts_with("reviews/"));
    assert_eq!(refused(home.path(), &no_review, "sample"), [sentence]);

    let mut stranger = fixture();
    let index = text(&stranger, "index.toml").replace("39e8efd2", "11111111");
    set(&mut stranger, "index.toml", index);
    assert_eq!(refused(home.path(), &stranger, "sample"), [sentence]);

    let mut rejected = fixture();
    let path = rejected
        .iter()
        .find(|(p, _)| p.starts_with("reviews/"))
        .unwrap()
        .0
        .clone();
    let body = text(&rejected, &path).replace("\"confirm\"", "\"reject\"");
    set(&mut rejected, &path, body);
    assert_eq!(refused(home.path(), &rejected, "sample"), [sentence]);

    let mut broken = fixture();
    set(
        &mut broken,
        "sample/instincts/writing/instinct.toml",
        "not toml [",
    );
    let lines = refused(home.path(), &broken, "sample");
    assert_eq!(lines[0], sentence);
    assert!(
        lines.len() > 1 && lines[1].starts_with("error "),
        "{lines:?}"
    );
    nothing_written(home.path());
}

#[test]
fn a_personal_loadout_of_the_same_name_is_refused() {
    let home = tempfile::tempdir().unwrap();
    fs::create_dir_all(home.path().join("loadouts")).unwrap();
    fs::write(
        home.path().join("loadouts/sample.toml"),
        "protocol = \"CYBER_V1\"\ninstincts = []\n",
    )
    .unwrap();
    let lines = refused(home.path(), &fixture(), "sample");
    assert_eq!(
        lines,
        ["you have a loadout named sample; rename loadouts/sample.toml in your cyber home to install this one"]
    );
    nothing_written(home.path());
}

#[test]
fn an_install_writes_the_form_a_receipt_and_the_modes_and_logs_it() {
    let _guard = serial();
    let home = tempfile::tempdir().unwrap();
    let (outcome, shown) = go(home.path(), &fixture(), "confirm", "sample\n", None);
    let dir = loadout_dir(home.path(), "sample");
    assert_eq!(outcome, Outcome::Installed(dir.clone()), "{shown}");
    assert!(shown.contains("reviewing sample: "), "{shown}");
    assert!(shown.contains(" KiB, through custom-review\n"), "{shown}");
    assert!(
        shown.ends_with("wrote installed/loadouts/sample/\n"),
        "{shown}"
    );

    let origin = read_origin(&dir).unwrap();
    let installed = &check(&fixture(), &rules()).built["sample"];
    assert_eq!(origin.name, "sample");
    assert_eq!(origin.version, CYBER_VERSION);
    assert_eq!(
        origin.source,
        OriginSource::Builtin {
            release: CYBER_VERSION.to_owned()
        }
    );
    assert_eq!(origin.commit, None);
    assert_eq!(origin.pack_hash, installed.hash);
    assert_eq!(origin.files.len(), installed.files.len());
    for (path, bytes) in installed.files.iter() {
        assert_eq!(fs::read(dir.join(path)).unwrap(), bytes, "{path}");
        assert_eq!(origin.files[path], crate::packs::install::file_hash(bytes));
    }
    assert_eq!(origin.review.verdict, Verdict::Confirm);
    assert_eq!(origin.review.record.pack, "sample");
    assert_eq!(origin.review.record.source, "cyber:loadouts/sample");
    assert_eq!(origin.review.record.pack_hash, installed.hash);
    assert_eq!(
        origin.review.record.persona_hash,
        crate::packs::review::loadout_persona_hash()
    );
    let listed = origin.registry_review.unwrap();
    assert_eq!(listed.id, "01JCA5ZB3K9V7Q2M4N6P8R0T1W");
    assert_eq!(listed.verdict, Verdict::Confirm);
    assert_eq!(origin.added, origin.updated);
    assert_eq!(receipt_hash(&origin.files), origin.pack_hash);
    assert_eq!(verify(&dir, &read_origin(&dir).unwrap()), Ok(()));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for entry in walkdir::WalkDir::new(&dir) {
            let entry = entry.unwrap();
            let mode = entry.metadata().unwrap().permissions().mode() & 0o777;
            let want = if entry.file_type().is_dir() {
                0o555
            } else {
                0o444
            };
            assert_eq!(mode, want, "{}", entry.path().display());
        }
    }
    let log = person_log::read(home.path());
    assert_eq!(log.len(), 1);
    assert_eq!(
        log[0].entry,
        Entry::LoadoutInstall {
            name: "sample".into(),
            before: None,
            after: installed.hash.clone()
        }
    );
    assert_eq!(log[0].via, person_log::Via::Cli);
    assert!(!installed_root(home.path()).join(LOCK_FILE).exists());
}

#[test]
fn a_second_run_with_nothing_new_says_it_is_up_to_date() {
    let _guard = serial();
    let home = tempfile::tempdir().unwrap();
    install_fixture(home.path());
    let (outcome, shown) = go(home.path(), &fixture(), "confirm", "", None);
    assert_eq!(outcome, Outcome::UpToDate);
    assert!(shown.contains("sample is up to date"), "{shown}");
    assert_eq!(person_log::read(home.path()).len(), 1);
}

#[test]
fn a_rejecting_local_review_writes_nothing() {
    let _guard = serial();
    let home = tempfile::tempdir().unwrap();
    let (outcome, shown) = go(home.path(), &fixture(), "reject", "sample\n", None);
    assert_eq!(outcome, Outcome::Refused);
    assert!(shown.contains("review "), "{shown}");
    assert!(shown.contains("reject"), "{shown}");
    assert!(
        shown.contains("refused: the review did not confirm; nothing written"),
        "{shown}"
    );
    assert!(!shown.contains("Type a file"), "{shown}");
    nothing_written(home.path());
}

#[test]
fn end_of_input_a_wrong_answer_and_no_terminal_write_nothing() {
    let _guard = serial();
    let home = tempfile::tempdir().unwrap();
    let (outcome, shown) = go(home.path(), &fixture(), "confirm", "", None);
    assert_eq!(outcome, Outcome::Refused);
    assert!(
        shown.contains("not installed (end of input); nothing written"),
        "{shown}"
    );
    nothing_written(home.path());

    let (outcome, shown) = go(
        home.path(),
        &fixture(),
        "confirm",
        "yes\nSAMPLE\n  sample\n999\n",
        None,
    );
    assert_eq!(outcome, Outcome::Refused);
    assert_eq!(
        shown
            .matches("That is not a file's number (1 to 10) or the loadout's name.")
            .count(),
        4,
        "{shown}"
    );
    nothing_written(home.path());

    let why = "cyber add asks a question and needs a terminal on stdin and stdout; run it yourself in a terminal.";
    let (outcome, shown) = go(home.path(), &fixture(), "confirm", "sample\n", Some(why));
    assert_eq!(outcome, Outcome::Refused);
    assert_eq!(shown, format!("{why}\n"));
    nothing_written(home.path());

    let cfg = config(home.path(), "confirm");
    let owned = fixture();
    let borrowed = borrowed(&owned);
    let rules = rules();
    let run_with = Run {
        cfg: &cfg,
        files: &borrowed,
        rules: &rules,
        precheck: None,
    };
    let mut out = Vec::new();
    let refuse = |_: Action| Err("cyber add is for the person, not an agent".to_owned());
    let outcome = run(
        &run_with,
        "sample",
        &mut Cursor::new(b"sample\n".to_vec()),
        &mut out,
        &refuse,
    )
    .unwrap();
    assert_eq!(outcome, Outcome::Refused);
    let shown = String::from_utf8(out).unwrap();
    assert!(
        shown.contains("cyber add is for the person, not an agent; nothing written"),
        "{shown}"
    );
    nothing_written(home.path());
}

#[test]
fn no_runner_stops_the_install_with_the_pack_message() {
    let home = tempfile::tempdir().unwrap();
    let mut cfg = Config::defaults_in(home.path());
    cfg.reviewer_command_override = Some(vec!["/nonexistent/cyber-runner".to_owned()]);
    let files = fixture();
    let borrowed = borrowed(&files);
    let rules = rules();
    let run_with = Run {
        cfg: &cfg,
        files: &borrowed,
        rules: &rules,
        precheck: None,
    };
    let mut out = Vec::new();
    let error = run(
        &run_with,
        "sample",
        &mut Cursor::new(b"sample\n".to_vec()),
        &mut out,
        &proof,
    )
    .unwrap_err();
    assert!(
        error.to_string().contains("the review could not run: "),
        "{error}"
    );
    nothing_written(home.path());
}

#[test]
fn the_screen_shows_every_part_the_design_lists() {
    let _guard = serial();
    let mut files = fixture();
    let body = text(&files, TONE).replace(
        "Read two paragraphs",
        "See https://example.com/style, and read two paragraphs",
    );
    set(&mut files, TONE, body);
    let files = consistent(files);
    let home = tempfile::tempdir().unwrap();
    let (outcome, shown) = go(home.path(), &files, "confirm", "7\nsample\n", None);
    assert!(matches!(outcome, Outcome::Installed(_)), "{shown}");
    assert!(
        shown.contains(&format!(
            "loadout sample, first-party, from cyber {CYBER_VERSION}"
        )),
        "{shown}"
    );
    assert!(shown.contains("files (10,"), "{shown}");
    assert!(shown.contains("   3  loadout.toml  "), "{shown}");
    assert!(shown.contains("plugin/skills/tone/SKILL.md"), "{shown}");
    assert!(
        shown.contains(
            "swatch (instinct design)\n    Pick and compare colour swatches for a small palette."
        ),
        "{shown}"
    );
    assert!(
        shown.contains(
            "outline (instinct writing)\n    Draft an outline with \"three\" parts; keep paths like C:\\notes."
        ),
        "{shown}"
    );
    assert!(
        shown.contains("frontmatter keys dropped:\n  outline: allowed-tools, model\n"),
        "{shown}"
    );
    assert!(
        shown.contains("flagged lines (1):\n  plugin/skills/tone/SKILL.md:10: a URL\n"),
        "{shown}"
    );
    assert!(
        shown.contains("files that are not Markdown or plain text, in full:"),
        "{shown}"
    );
    assert!(shown.contains("--- plugin/skills/swatch/scripts/check.mjs ---\nconst [a, b] = process.argv.slice(2);\n"), "{shown}");
    assert!(
        shown.contains("--- instincts/design/instinct.toml ---\n"),
        "{shown}"
    );
    assert!(
        shown.contains("--- plugin/.claude-plugin/plugin.json ---\n"),
        "{shown}"
    );
    assert!(
        !shown.contains("--- plugin/skills/tone/SKILL.md ---"),
        "typed 7 was the only request: {shown}"
    );
    assert!(shown.contains("review 01"), "{shown}");
    assert!(
        shown.contains("Type a file's number to read it, or type sample to install it: "),
        "{shown}"
    );
    assert!(
        shown.contains("--- plugin/skills/swatch/SKILL.md ---\n---\nname: \"swatch\"\n"),
        "{shown}"
    );
}

#[test]
fn a_number_shows_that_file_in_full() {
    let plan = ready(tempfile::tempdir().unwrap().path(), &fixture());
    let shown = screen(&plan, &stub_review(&plan));
    let index = shown
        .numbered
        .iter()
        .position(|p| p == "plugin/skills/tone/SKILL.md")
        .unwrap();
    let mut out = Vec::new();
    let answer = approve(
        &plan,
        &shown,
        &mut Cursor::new(format!("{}\nsample\n", index + 1).into_bytes()),
        &mut out,
    )
    .unwrap();
    assert_eq!(answer, Answer::Approved);
    let out = String::from_utf8(out).unwrap();
    assert!(
        out.contains("--- plugin/skills/tone/SKILL.md ---\n---\nname: \"tone\"\n"),
        "{out}"
    );
    assert!(out.contains("Read two paragraphs before the edit and keep the voice.\n--- end of plugin/skills/tone/SKILL.md ---\n"), "{out}");
}

fn stub_review(plan: &Plan) -> PackReview {
    let mut record = plan.listed_review.clone();
    record.notes = "stub".to_owned();
    record
}

#[test]
fn names_paths_and_descriptions_cannot_start_a_line_or_move_the_cursor() {
    let home = tempfile::tempdir().unwrap();
    let mut plan = ready(home.path(), &fixture());
    plan.name = "sa\nmple\u{1b}[2J".to_owned();
    plan.listing.description = "one\nfake line\u{202e}".to_owned();
    plan.installed.skills[0].description = "desc\nfake description\u{1b}[31m".to_owned();
    plan.installed.skills[0].dropped = vec!["key\nfake".to_owned()];
    plan.findings.push(Finding {
        path: "a\nfake/path".to_owned(),
        line: 3,
        what: "what\nfake".to_owned(),
    });
    plan.installed.files.insert(
        "plugin/odd\nname.mjs".to_owned(),
        b"body\x1b[2J\nline\r\n".to_vec(),
    );
    let mut review = stub_review(&plan);
    review.notes = "notes\nfake review".to_owned();
    review.findings = vec!["finding\nfake".to_owned()];
    let shown = screen(&plan, &review);
    assert!(!shown.text.contains('\u{1b}'), "{}", shown.text);
    assert!(!shown.text.contains('\u{202e}'), "{}", shown.text);
    assert!(!shown.text.contains('\r'), "{}", shown.text);
    for line in shown.text.lines() {
        assert!(!line.starts_with("fake"), "{line}");
        assert!(!line.starts_with("mple"), "{line}");
    }
    assert!(shown.text.contains("\\u{1b}[2J"), "{}", shown.text);
    assert!(
        shown.text.contains("body\\u{1b}[2J\nline\\u{d}\n"),
        "{}",
        shown.text
    );
}

#[test]
fn an_install_works_without_any_workspace_and_leaves_the_rest_of_the_home_alone() {
    let _guard = serial();
    let home = tempfile::tempdir().unwrap();
    assert!(matches!(
        install_fixture(home.path()),
        Outcome::Installed(_)
    ));
    let mut top: Vec<String> = fs::read_dir(home.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    top.sort();
    assert!(top.contains(&"installed".to_owned()), "{top:?}");
    for other in ["loadouts", "instincts", "packs", "skills", ".cyber"] {
        assert!(!top.contains(&other.to_owned()), "{top:?}");
    }
}

#[test]
fn an_update_shows_the_diff_and_swaps_the_folder() {
    let _guard = serial();
    let home = tempfile::tempdir().unwrap();
    install_fixture(home.path());
    let dir = loadout_dir(home.path(), "sample");
    let first = read_origin(&dir).unwrap();

    let newer = edited(TONE, "keep the voice", "keep the voice and the rhythm");
    let plan = ready(home.path(), &newer);
    let previous = plan.previous.as_ref().unwrap();
    assert_eq!(previous.hash.as_deref(), Some(first.pack_hash.as_str()));
    let diff = previous.diff.as_deref().unwrap();
    assert!(
        diff.contains("-Read two paragraphs before the edit and keep the voice."),
        "{diff}"
    );
    assert!(
        diff.contains("+Read two paragraphs before the edit and keep the voice and the rhythm."),
        "{diff}"
    );
    let message = crate::packs::review::loadout_message(&review_request(&plan));
    assert!(
        message.contains("keep the voice and the rhythm"),
        "{message}"
    );

    let (outcome, shown) = go(home.path(), &newer, "confirm", "sample\n", None);
    assert_eq!(outcome, Outcome::Updated(dir.clone()), "{shown}");
    assert!(
        shown.contains("changes from the installed copy:"),
        "{shown}"
    );
    assert!(
        shown.contains("+Read two paragraphs before the edit and keep the voice and the rhythm."),
        "{shown}"
    );
    assert!(
        shown.ends_with("updated installed/loadouts/sample/\n"),
        "{shown}"
    );
    let second = read_origin(&dir).unwrap();
    assert_ne!(second.pack_hash, first.pack_hash);
    assert_eq!(second.added, first.added);
    assert!(second.updated >= first.updated);
    assert_eq!(verify(&dir, &second), Ok(()));
    assert!(fs::read_to_string(dir.join("plugin/skills/tone/SKILL.md"))
        .unwrap()
        .contains("and the rhythm"));
    let hidden: Vec<String> = fs::read_dir(loadouts_dir(home.path()))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(hidden, ["sample"]);
    let log = person_log::read(home.path());
    assert_eq!(
        log[1].entry,
        Entry::LoadoutInstall {
            name: "sample".into(),
            before: Some(first.pack_hash),
            after: second.pack_hash
        }
    );
}

#[test]
fn a_changed_install_is_reinstalled_by_the_same_command() {
    let _guard = serial();
    let home = tempfile::tempdir().unwrap();
    install_fixture(home.path());
    let dir = loadout_dir(home.path(), "sample");
    let file = dir.join("plugin/skills/tone/SKILL.md");
    unlock_tree(&dir).unwrap();
    fs::write(&file, "tampered\n").unwrap();
    fs::write(dir.join("plugin/.mcp.json"), "{}\n").unwrap();
    let index = built_in_index(&borrowed(&fixture())).unwrap();
    let info = inspect(home.path(), "sample", &index);
    assert!(matches!(info.health, Health::Broken(_)), "{info:?}");

    let plan = ready(home.path(), &fixture());
    let diff = plan.previous.as_ref().unwrap().diff.clone().unwrap();
    assert!(diff.contains("tampered"), "{diff}");
    let (outcome, _) = go(home.path(), &fixture(), "confirm", "sample\n", None);
    assert!(matches!(outcome, Outcome::Updated(_)));
    assert_eq!(
        inspect(home.path(), "sample", &index).health,
        Health::Current
    );
    assert!(!dir.join("plugin/.mcp.json").exists());
}

#[test]
fn health_tells_current_behind_withdrawn_and_unlisted() {
    let _guard = serial();
    let home = tempfile::tempdir().unwrap();
    install_fixture(home.path());
    let files = fixture();
    let index = built_in_index(&borrowed(&files)).unwrap();
    assert_eq!(
        inspect(home.path(), "sample", &index).health,
        Health::Current
    );
    assert_eq!(Health::Current.line("sample"), None);

    let newer = edited(TONE, "keep the voice", "keep the voice and the rhythm");
    let newer_index = built_in_index(&borrowed(&newer)).unwrap();
    let behind = inspect(home.path(), "sample", &newer_index);
    assert_eq!(behind.health, Health::Behind);
    assert_eq!(
        behind.health.line("sample").unwrap(),
        format!("installed loadout sample differs from cyber {CYBER_VERSION}'s; cyber add sample updates it")
    );

    let installed_hash = index.listing("sample").unwrap().hash.clone();
    let mut withdrawn = newer_index.clone();
    withdrawn.withdrawn.push(Withdrawn {
        hash: installed_hash,
        version: "1.2.2".into(),
        reason: "a skill uploads query results".into(),
    });
    let found = inspect(home.path(), "sample", &withdrawn);
    assert_eq!(
        found.health.line("sample").unwrap(),
        "installed loadout sample was withdrawn in cyber 1.2.2: a skill uploads query results; cyber loadout remove sample"
    );

    let mut unlisted = index.clone();
    unlisted.loadouts.clear();
    assert_eq!(
        inspect(home.path(), "sample", &unlisted).health,
        Health::NotListed
    );
}

#[test]
fn verify_refuses_every_kind_of_difference() {
    let _guard = serial();
    let home = tempfile::tempdir().unwrap();
    install_fixture(home.path());
    let dir = loadout_dir(home.path(), "sample");
    let origin = read_origin(&dir).unwrap();
    unlock_tree(&dir).unwrap();
    let fail = |needle: &str| {
        let why = verify(&dir, &origin).unwrap_err();
        assert!(why.contains(needle), "{why}");
    };
    let tone = dir.join("plugin/skills/tone/SKILL.md");
    let original = fs::read(&tone).unwrap();
    fs::write(&tone, b"x").unwrap();
    fail("plugin/skills/tone/SKILL.md differs");
    fs::write(&tone, &original).unwrap();
    assert_eq!(verify(&dir, &origin), Ok(()));
    let license = dir.join("plugin/skills/outline/LICENSE");
    let kept = fs::read(&license).unwrap();
    fs::remove_file(&license).unwrap();
    fail("plugin/skills/outline/LICENSE is missing");
    fs::write(&license, kept).unwrap();
    fs::remove_file(&tone).unwrap();
    fail("plugin/skills/tone is an empty folder");
    fs::write(&tone, &original).unwrap();
    fs::write(dir.join(".mcp.json"), "{}").unwrap();
    fail(".mcp.json is not in the receipt");
    fs::remove_file(dir.join(".mcp.json")).unwrap();
    fs::create_dir(dir.join("plugin/hooks")).unwrap();
    fail("plugin/hooks is an empty folder");
    fs::remove_dir(dir.join("plugin/hooks")).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("/etc/hosts", dir.join("plugin/link")).unwrap();
        fail("plugin/link is a link");
        fs::remove_file(dir.join("plugin/link")).unwrap();
    }
    fs::remove_file(dir.join("origin.json")).unwrap();
    fail("origin.json is missing");
}

#[test]
fn an_interrupted_install_is_recovered_by_the_next_run() {
    let _guard = serial();
    let home = tempfile::tempdir().unwrap();
    install_fixture(home.path());
    let loadouts = loadouts_dir(home.path());
    let dir = loadouts.join("sample");
    let ulid = Ulid::generate();

    let old = loadouts.join(format!(".old-sample-{ulid}"));
    fs::rename(&dir, &old).unwrap();
    let half = loadouts.join(format!(".update-sample-{}", Ulid::generate()));
    fs::create_dir_all(half.join("plugin")).unwrap();
    fs::write(half.join("plugin/a"), "x").unwrap();
    lock_tree(&half).unwrap();
    let begun = loadouts.join(format!(".add-other-{}", Ulid::generate()));
    fs::create_dir(&begun).unwrap();

    let lines = recover(home.path()).unwrap();
    assert_eq!(lines, ["restored sample from an interrupted update"]);
    assert!(dir.is_dir());
    assert!(!old.exists() && !half.exists() && !begun.exists());
    let origin = read_origin(&dir).unwrap();
    assert_eq!(verify(&dir, &origin), Ok(()));

    let again = loadouts.join(format!(".update-sample-{}", Ulid::generate()));
    fs::create_dir_all(again.join("plugin")).unwrap();
    lock_tree(&again).unwrap();
    let (outcome, shown) = go(home.path(), &fixture(), "confirm", "", None);
    assert_eq!(outcome, Outcome::UpToDate, "{shown}");
    assert!(!again.exists());
}

#[test]
fn two_installs_at_once_do_not_interleave() {
    let _guard = serial();
    let home = tempfile::tempdir().unwrap();
    let plan = Arc::new(ready(home.path(), &fixture()));
    let barrier = Arc::new(Barrier::new(2));
    let handles: Vec<_> = (0..2)
        .map(|_| {
            let (plan, barrier) = (plan.clone(), barrier.clone());
            let home = home.path().to_path_buf();
            thread::spawn(move || {
                let record = {
                    let mut record = plan.listed_review.clone();
                    record.verdict = Verdict::Confirm;
                    record
                };
                let proof = PersonConfirmed::for_test(Action::LoadoutInstall {
                    name: plan.name.clone(),
                    hash: plan.installed.hash.clone(),
                });
                barrier.wait();
                write(&home, &plan, &record, proof)
            })
        })
        .collect();
    let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert_eq!(
        results.iter().filter(|r| r.is_ok()).count(),
        1,
        "{results:?}"
    );
    let error = results.iter().find_map(|r| r.as_ref().err()).unwrap();
    assert!(
        error.to_string().contains("appeared during the review"),
        "{error}"
    );
    let dir = loadout_dir(home.path(), "sample");
    assert_eq!(verify(&dir, &read_origin(&dir).unwrap()), Ok(()));
    assert_eq!(person_log::read(home.path()).len(), 1);
    assert!(!installed_root(home.path()).join(LOCK_FILE).exists());
}

#[test]
fn a_held_lock_refuses_and_a_stale_one_is_taken_over() {
    let home = tempfile::tempdir().unwrap();
    let plan = ready(home.path(), &fixture());
    fs::create_dir_all(installed_root(home.path())).unwrap();
    let lock_file = installed_root(home.path()).join(LOCK_FILE);
    fs::write(&lock_file, "1\n").unwrap();
    let proof = || {
        PersonConfirmed::for_test(Action::LoadoutInstall {
            name: plan.name.clone(),
            hash: plan.installed.hash.clone(),
        })
    };
    let record = plan.listed_review.clone();
    let error = write(home.path(), &plan, &record, proof()).unwrap_err();
    assert!(
        error.to_string().contains("holds installed/.lock"),
        "{error}"
    );
    assert!(!loadouts_dir(home.path()).join("sample").exists());

    let old = SystemTime::now() - Duration::from_secs(600);
    fs::File::options()
        .write(true)
        .open(&lock_file)
        .unwrap()
        .set_modified(old)
        .unwrap();
    write(home.path(), &plan, &record, proof()).unwrap();
    assert!(loadouts_dir(home.path()).join("sample").is_dir());
}

#[test]
fn a_proof_for_another_action_or_a_rejection_writes_nothing() {
    let home = tempfile::tempdir().unwrap();
    let plan = ready(home.path(), &fixture());
    let record = plan.listed_review.clone();
    let other = PersonConfirmed::for_test(Action::LoadoutInstall {
        name: "other".into(),
        hash: plan.installed.hash.clone(),
    });
    assert!(write(home.path(), &plan, &record, other).is_err());
    let removal = PersonConfirmed::for_test(Action::LoadoutRemove {
        name: "sample".into(),
    });
    assert!(write(home.path(), &plan, &record, removal).is_err());
    let mut rejected = record.clone();
    rejected.verdict = Verdict::Reject;
    let proof = PersonConfirmed::for_test(Action::LoadoutInstall {
        name: plan.name.clone(),
        hash: plan.installed.hash.clone(),
    });
    assert!(write(home.path(), &plan, &rejected, proof).is_err());
    nothing_written(home.path());
}

#[test]
fn remove_deletes_the_read_only_folder_and_logs_it() {
    let _guard = serial();
    let home = tempfile::tempdir().unwrap();
    let missing = remove(
        home.path(),
        "sample",
        PersonConfirmed::for_test(Action::LoadoutRemove {
            name: "sample".into(),
        }),
    )
    .unwrap_err();
    assert!(
        missing
            .to_string()
            .contains("no installed loadout named sample"),
        "{missing}"
    );
    nothing_written(home.path());

    install_fixture(home.path());
    let dir = loadout_dir(home.path(), "sample");
    let hash = read_origin(&dir).unwrap().pack_hash;
    let wrong = PersonConfirmed::for_test(Action::LoadoutRemove {
        name: "other".into(),
    });
    assert!(remove(home.path(), "sample", wrong).is_err());
    assert!(dir.is_dir());
    let proof = PersonConfirmed::for_test(Action::LoadoutRemove {
        name: "sample".into(),
    });
    let removed = remove(home.path(), "sample", proof).unwrap();
    assert_eq!(removed.dir, dir);
    assert!(!dir.exists());
    let log = person_log::read(home.path());
    assert_eq!(
        log[1].entry,
        Entry::LoadoutRemove {
            name: "sample".into(),
            before: hash
        }
    );
    assert!(!installed_root(home.path()).join(LOCK_FILE).exists());
    let traversal = PersonConfirmed::for_test(Action::LoadoutRemove {
        name: "../x".into(),
    });
    assert!(remove(home.path(), "../x", traversal).is_err());
}

#[test]
fn the_catalog_lists_the_index_in_order_then_installed_strays() {
    let _guard = serial();
    let home = tempfile::tempdir().unwrap();
    install_fixture(home.path());
    let mut files = fixture();
    let extra = "\n[[loadout]]\nname = \"aaa\"\ndescription = \"First in the file, not the alphabet.\"\nhash = \"7fdb93b6cd884612820f998fdb5c659aa679f7a13b0b9980438b3c90d64fbfe3\"\nskills = 1\nbytes = 1\nagents = [\"claude-code\"]\nreviewed = \"2026-12-10\"\n";
    let index = format!("{}{extra}", text(&files, "index.toml"));
    set(&mut files, "index.toml", index);
    let index = built_in_index(&borrowed(&files)).unwrap();
    let stray = loadouts_dir(home.path()).join("stray");
    fs::create_dir_all(&stray).unwrap();
    fs::create_dir(loadouts_dir(home.path()).join(".add-sample-x")).unwrap();
    let found = catalog(home.path(), &index);
    let order: Vec<(&str, bool, bool)> = found
        .iter()
        .map(|e| (e.name.as_str(), e.listing.is_some(), e.installed.is_some()))
        .collect();
    assert_eq!(
        order,
        [
            ("sample", true, true),
            ("aaa", true, false),
            ("stray", false, true)
        ]
    );
    assert!(matches!(
        found[2].installed.as_ref().unwrap().health,
        Health::Broken(_)
    ));
    assert_eq!(names(home.path()), ["sample", "stray"]);
}

#[test]
fn the_embedded_licence_list_is_the_registrys() {
    assert!(licenses().iter().any(|l| l == "MIT"));
    assert!(licenses().iter().any(|l| l == "Apache-2.0"));
}

#[test]
fn the_real_build_refuses_a_name_it_does_not_list() {
    let home = tempfile::tempdir().unwrap();
    let embedded = crate::loadouts::first_party::embedded();
    let lines = match prepare(home.path(), "no-such-loadout", embedded, &rules()).unwrap() {
        Prepared::Refused(lines) => lines,
        other => panic!("{other:?}"),
    };
    assert!(
        lines[0].starts_with("no first-party loadout named no-such-loadout; "),
        "{lines:?}"
    );
    nothing_written(home.path());
}
