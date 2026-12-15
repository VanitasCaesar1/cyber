use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use time::macros::datetime;
use time::OffsetDateTime;

use super::*;
use crate::accept::{Action, PersonConfirmed};
use crate::adapters::Role;
use crate::index::{Index, SessionSource, Turn};
use crate::records::Tool;
use crate::redact::redact;

const NOW: OffsetDateTime = datetime!(2026-12-15 09:30:00 UTC);
const MERGE_ID: &str = "merge-20261215T093000Z";

const PERSON_RULE: &str = "Never add emojis to commit messages.";
const PERSON_RULE_SPACED: &str = "never  add emojis to commit messages";
const GLOBS_RULE: &str = "Quote globs in zsh.";
const TABS_RULE: &str = "Use tabs for indentation.";
const UNIQUE_RULE: &str = "Name tests after behaviour.";
const REPO_RULE: &str = "Run just check before committing.";
const REPO_KEY: &str = "github.com/acme/api";
const NOTE_RULE: &str = "Notes are written in plain words.";
const BODY_MARKER: &str = "SESSION-BODY-MARKER-TEXT";

fn lesson_id(n: u32) -> String {
    format!("01JF{n:022}")
}

fn workspace_id(n: u32) -> String {
    format!("01JG{n:022}")
}

struct World {
    _keep: tempfile::TempDir,
    root: PathBuf,
    target: PathBuf,
    source: PathBuf,
    dirs: AgentDirs,
}

fn make_workspace(root: &Path, name: &str, n: u32) -> PathBuf {
    let dir = root.join(name);
    fs::create_dir_all(dir.join(".cyber")).unwrap();
    fs::write(
        dir.join(".cyber/cyber.toml"),
        format!("workspace_id = \"{}\"\n", workspace_id(n)),
    )
    .unwrap();
    fs::canonicalize(dir).unwrap()
}

fn write_home(home: &Path, config: &str) {
    fs::create_dir_all(home).unwrap();
    fs::write(home.join("config.toml"), config).unwrap();
}

impl World {
    fn new() -> World {
        let keep = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(keep.path()).unwrap();
        let user = root.join("user");
        fs::create_dir_all(&user).unwrap();
        let target_ws = make_workspace(&root, "target-ws", 1);
        let source_ws = make_workspace(&root, "source-ws", 2);
        let target = root.join("target");
        let source = root.join("source");
        write_home(
            &target,
            &format!("workspace = \"{}\"\n", target_ws.display()),
        );
        write_home(
            &source,
            &format!("workspace = \"{}\"\n", source_ws.display()),
        );
        World {
            _keep: keep,
            root,
            target,
            source,
            dirs: AgentDirs {
                user_home: Some(user),
                claude_config_dir: None,
                codex_home: None,
            },
        }
    }

    fn plan(&self) -> Plan {
        plan_with(&self.source, &self.target, &self.dirs).unwrap()
    }

    fn proof(&self, plan: &Plan) -> PersonConfirmed {
        PersonConfirmed::for_test(Action::HomeMerge {
            source: self.source.clone(),
            plan_sha256: plan.id(),
        })
    }

    fn merge(&self) -> Outcome {
        let plan = self.plan();
        merge_with(
            &self.source,
            &self.target,
            &self.dirs,
            &plan,
            &self.proof(&plan),
            NOW,
        )
        .unwrap()
    }

    fn try_merge(&self, plan: &Plan) -> Result<Outcome> {
        merge_with(
            &self.source,
            &self.target,
            &self.dirs,
            plan,
            &self.proof(plan),
            NOW,
        )
    }

    fn lesson(&self, home: &Path, n: u32) -> Lesson {
        Lesson::load(&lessons::dir(home).join(format!("{}.json", lesson_id(n)))).unwrap()
    }

    fn has_lesson(&self, home: &Path, n: u32) -> bool {
        lessons::dir(home)
            .join(format!("{}.json", lesson_id(n)))
            .exists()
    }
}

fn lesson(home: &Path, n: u32, status: &str, rule: &str, extra: Value) {
    let mut record = json!({
        "protocol": "CYBER_V1",
        "id": lesson_id(n),
        "kind": "correction",
        "key": format!("k{n}"),
        "terms": ["k"],
        "title": rule,
        "rule": rule,
        "target": null,
        "evidence": [],
        "seen": {
            "sessions": 3,
            "profiles": [],
            "first": "2026-11-01T00:00:00Z",
            "last": "2026-11-02T00:00:00Z",
        },
        "status": status,
        "created": "2026-11-01T00:00:00Z",
        "updated": "2026-11-02T00:00:00Z",
    });
    if status == "kept" {
        record["kept"] = json!({
            "receipt": lesson_id(900 + n),
            "at": "2026-11-02T00:00:00Z",
            "edited": false,
        });
    }
    for (key, value) in extra.as_object().unwrap() {
        record[key] = value.clone();
    }
    let dir = home.join("lessons");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join(format!("{}.json", lesson_id(n))),
        record.to_string(),
    )
    .unwrap();
}

fn person(home: &Path, n: u32, status: &str, rule: &str) {
    lesson(home, n, status, rule, json!({"scope": "machine"}));
}

fn kept_line(home: &Path, receipt: &str, action: &str, n: u32) {
    use std::io::Write as _;
    let dir = home.join("lessons");
    fs::create_dir_all(&dir).unwrap();
    let mut f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("kept.jsonl"))
        .unwrap();
    writeln!(
        f,
        "{}",
        json!({"receipt": receipt, "lesson": lesson_id(n), "action": action, "at": "2026-11-02T00:00:00Z"})
    )
    .unwrap();
}

fn sessions(home: &Path, list: &[(&str, &Path)]) {
    let mut index = Index::open(home, true).unwrap();
    for (id, path) in list {
        index
            .replace_session(
                &SessionSource {
                    id,
                    tool: Tool::ClaudeCode,
                    transcript_path: path,
                    file_hash: "0",
                },
                &[Turn {
                    ordinal: 0,
                    role: Role::User,
                    ts: OffsetDateTime::UNIX_EPOCH,
                    tool_name: None,
                    text: redact(&format!("{BODY_MARKER} in {id}")),
                }],
            )
            .unwrap();
    }
}

fn indexed(home: &Path) -> Vec<String> {
    let index = Index::open_read_only(home).unwrap();
    let mut ids: Vec<String> = index.session_hashes().unwrap().into_keys().collect();
    ids.sort();
    ids
}

fn snapshot(home: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.strip_prefix(base).unwrap().display().to_string();
            if name.starts_with("index.sqlite-") {
                continue;
            }
            if path.is_dir() {
                out.insert(format!("{name}/"), Vec::new());
                walk(base, &path, out);
            } else {
                out.insert(name, fs::read(&path).unwrap());
            }
        }
    }
    walk(home, home, &mut out);
    out
}

fn without_locks(mut files: BTreeMap<String, Vec<u8>>) -> BTreeMap<String, Vec<u8>> {
    files.remove("ingest.lock");
    files.remove("home.lock");
    files
}

fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt as _;
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

struct Rich {
    w: World,
    gone: PathBuf,
    kept: PathBuf,
}

fn rich() -> Rich {
    let w = World::new();
    let (src, tgt) = (&w.source, &w.target);
    person(tgt, 1, "kept", PERSON_RULE);
    person(src, 2, "kept", PERSON_RULE_SPACED);
    person(tgt, 3, "pending", GLOBS_RULE);
    person(src, 4, "kept", GLOBS_RULE);
    person(tgt, 5, "declined", TABS_RULE);
    person(src, 6, "dismissed", TABS_RULE);
    person(src, 7, "pending", UNIQUE_RULE);
    lesson(
        src,
        8,
        "kept",
        REPO_RULE,
        json!({"scope": "repository", "repository": REPO_KEY}),
    );
    lesson(
        src,
        9,
        "kept",
        NOTE_RULE,
        json!({
            "scope": "workspace",
            "target": {"note": "brain/Agent rules.md", "section": null, "new": false},
            "group": lesson_id(777),
        }),
    );
    person(src, 12, "pending", "A rule both homes already have.");
    person(tgt, 12, "pending", "A rule both homes already have.");
    kept_line(src, &lesson_id(904), "keep", 4);
    kept_line(src, &lesson_id(902), "keep", 2);
    kept_line(src, &lesson_id(909), "keep", 9);
    kept_line(tgt, &lesson_id(902), "keep", 2);
    let guard_rule = |name: &str| {
        format!("[[rule]]\nname = \"{name}\"\ncommand = \"git push --force\"\nreason = \"no\"\n")
    };
    fs::create_dir_all(src.join("guard")).unwrap();
    fs::create_dir_all(tgt.join("guard")).unwrap();
    fs::write(
        src.join("guard/machine.toml"),
        format!(
            "{}\n{}",
            guard_rule(&format!("no force [L-{}]", lesson_id(4))),
            guard_rule("shared")
        ),
    )
    .unwrap();
    fs::write(tgt.join("guard/machine.toml"), guard_rule("shared")).unwrap();
    for (home, name, text) in [
        (src, "alpha", "cyber chip: alpha\n\nA.\n"),
        (src, "gamma", "cyber chip: gamma\n\nSource text.\n"),
        (tgt, "gamma", "cyber chip: gamma\n\nTarget text.\n"),
    ] {
        fs::create_dir_all(home.join("chips")).unwrap();
        fs::write(home.join("chips").join(format!("{name}.md")), text).unwrap();
    }
    fs::create_dir_all(src.join("instincts")).unwrap();
    fs::write(
        src.join("instincts/lint.toml"),
        "protocol = \"CYBER_V1\"\nskills = [\"lint-skill\"]\n",
    )
    .unwrap();
    fs::create_dir_all(src.join("loadouts")).unwrap();
    fs::write(
        src.join("loadouts/web.toml"),
        "protocol = \"CYBER_V1\"\ninstincts = [\"lint\"]\n",
    )
    .unwrap();
    let gone = w.root.join("transcripts/gone.jsonl");
    let kept = w.root.join("transcripts/kept.jsonl");
    fs::create_dir_all(kept.parent().unwrap()).unwrap();
    fs::write(&kept, "{\"synthetic\": true}\n").unwrap();
    let excluded = w.root.join("excluded/x.jsonl");
    let present = w.root.join("transcripts/present.jsonl");
    sessions(
        src,
        &[
            ("s-gone", gone.as_path()),
            ("s-kept", kept.as_path()),
            ("s-excluded", excluded.as_path()),
            ("s-present", present.as_path()),
        ],
    );
    sessions(tgt, &[("s-present", present.as_path())]);
    let mut config = fs::read_to_string(tgt.join("config.toml")).unwrap();
    config.push_str(&format!(
        "exclude_roots = [\"{}\"]\n",
        w.root.join("excluded").display()
    ));
    fs::write(tgt.join("config.toml"), config).unwrap();
    let mut config = fs::read_to_string(src.join("config.toml")).unwrap();
    config.push_str(&format!(
        "transcript_roots = [\"{}\"]\n",
        w.root.join("transcripts").display()
    ));
    fs::write(src.join("config.toml"), config).unwrap();
    Rich { w, gone, kept }
}

#[test]
fn every_source_record_is_merged_settled_or_listed_and_a_second_run_changes_nothing() {
    let Rich { w, gone, kept } = rich();
    let source_before = snapshot(&w.source);
    let outcome = w.merge();
    assert_eq!(outcome.manifest.id, MERGE_ID);
    assert_eq!(outcome.manifest.state, "applied");
    assert!(
        outcome.manifest.skipped.is_empty(),
        "{:?}",
        outcome.manifest
    );

    for n in [2, 4, 6, 7, 8, 9] {
        assert!(w.has_lesson(&w.target, n), "lesson {n} is in the target");
    }
    let same_class = w.lesson(&w.target, 2);
    assert_eq!(same_class.status, Status::Dismissed);
    assert_eq!(
        same_class.links.superseded_by.map(|u| u.to_string()),
        Some(lesson_id(1))
    );
    assert_eq!(w.lesson(&w.target, 1).status, Status::Kept);
    let wins = w.lesson(&w.target, 4);
    assert_eq!(wins.status, Status::Kept);
    assert!(wins.links.superseded_by.is_none());
    let beaten = w.lesson(&w.target, 3);
    assert_eq!(beaten.status, Status::Dismissed);
    assert_eq!(
        beaten.links.superseded_by.map(|u| u.to_string()),
        Some(lesson_id(4))
    );
    assert_eq!(w.lesson(&w.target, 6).status, Status::Dismissed);
    assert_eq!(w.lesson(&w.target, 5).status, Status::Declined);
    assert_eq!(w.lesson(&w.target, 7).status, Status::Pending);
    let repo = w.lesson(&w.target, 8);
    assert_eq!(
        repo.rule_scope(),
        Some(RuleScope::Repository(REPO_KEY.into()))
    );
    let note = w.lesson(&w.target, 9);
    let source_ws = fs::canonicalize(w.root.join("source-ws")).unwrap();
    assert_eq!(
        note.links.workspace.as_deref(),
        Some(crate::accept::key_at(&source_ws).as_str())
    );
    assert!(note.links.group.is_none(), "a copied lesson has no group");

    let kept_log = fs::read_to_string(lessons::kept_log(&w.target)).unwrap();
    assert_eq!(kept_log.lines().count(), 3, "{kept_log}");
    assert!(kept_log.contains(&lesson_id(904)) && kept_log.contains(&lesson_id(909)));

    let guard = fs::read_to_string(crate::guard::machine_path(&w.target)).unwrap();
    assert!(
        guard.contains(&format!("no force [L-{}]", lesson_id(4))),
        "{guard}"
    );
    assert_eq!(guard.matches("name = \"shared\"").count(), 1);

    assert!(w.target.join("chips/alpha.md").exists());
    assert_eq!(
        fs::read_to_string(w.target.join("chips/gamma.md")).unwrap(),
        "cyber chip: gamma\n\nTarget text.\n"
    );
    assert!(w.target.join("instincts/lint.toml").exists());
    assert!(w.target.join("loadouts/web.toml").exists());

    let ids = indexed(&w.target);
    assert_eq!(ids, ["s-gone", "s-kept", "s-present"]);
    let listed = &outcome.manifest.plan.not_merged;
    assert!(
        listed
            .iter()
            .any(|n| n.item == "session s-excluded" && n.reason.contains("exclude_roots")),
        "{listed:?}"
    );
    let index = Index::open_read_only(&w.target).unwrap();
    assert!(index.source("s-gone").unwrap().is_some());
    assert_eq!(
        outcome
            .manifest
            .sessions
            .iter()
            .map(|s| (s.id.as_str(), s.transcript.as_str()))
            .collect::<Vec<_>>(),
        [
            ("s-gone", gone.to_str().unwrap()),
            ("s-kept", kept.to_str().unwrap())
        ]
    );
    let file_stats_rows = rusqlite::Connection::open(w.target.join("index.sqlite"))
        .unwrap()
        .query_row("SELECT count(*) FROM file_stats", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap();
    assert_eq!(file_stats_rows, 0, "no file_stats row is copied");

    let config = fs::read_to_string(w.target.join("config.toml")).unwrap();
    assert!(config.contains("[[workspaces]]"), "{config}");
    assert!(config.contains("source-ws"), "{config}");
    assert!(config.contains("transcripts"), "{config}");
    assert_eq!(config::home_format(&w.target).format, config::HOME_FORMAT);
    assert!(w.target.join("format.json").exists());

    assert_eq!(
        source_before,
        snapshot(&w.source),
        "the source is never written"
    );
    assert!(outcome.log_error.is_none());
    let logged = crate::person_log::read(&w.target);
    assert!(
        logged.iter().any(|l| matches!(
            &l.entry,
            crate::person_log::Entry::HomeMerge { id, counts, .. }
                if id == MERGE_ID && counts.lessons == 6 && counts.sessions == 2
        )),
        "{logged:?}"
    );

    let target_before = snapshot(&w.target);
    let second = w.plan();
    assert!(second.is_empty(), "{}", second.json());
    let said = w.try_merge(&second).unwrap_err().to_string();
    assert!(said.contains("nothing to merge"), "{said}");
    assert_eq!(target_before, snapshot(&w.target));
}

#[test]
fn the_dry_runs_json_equals_what_the_merge_writes_item_for_item() {
    let Rich { w, .. } = rich();
    let dry = w.plan();
    let outcome = w.try_merge(&dry).unwrap();
    let mut before = serde_json::to_value(&dry).unwrap();
    let mut written = serde_json::to_value(&outcome.manifest.plan).unwrap();
    for value in [&mut before, &mut written] {
        value["space"]["free"] = Value::Null;
    }
    assert_eq!(before, written);
    let on_disk: Manifest =
        serde_json::from_slice(&fs::read(outcome.dir.join(apply::MANIFEST)).unwrap()).unwrap();
    let mut from_disk = serde_json::to_value(&on_disk.plan).unwrap();
    from_disk["space"]["free"] = Value::Null;
    assert_eq!(before, from_disk);
    assert_eq!(
        serde_json::to_value(&on_disk).unwrap(),
        serde_json::to_value(&outcome.manifest).unwrap()
    );
}

#[test]
fn the_manifest_keeps_a_copy_of_each_replaced_file_and_lists_what_it_created_privately() {
    let Rich { w, .. } = rich();
    let guard_before = fs::read(crate::guard::machine_path(&w.target)).unwrap();
    let config_before = fs::read(w.target.join("config.toml")).unwrap();
    let loser_before =
        fs::read(lessons::dir(&w.target).join(format!("{}.json", lesson_id(3)))).unwrap();
    let outcome = w.merge();
    let copies = outcome.dir.join("files");
    assert_eq!(
        fs::read(copies.join("guard/machine.toml")).unwrap(),
        guard_before
    );
    assert_eq!(fs::read(copies.join("config.toml")).unwrap(), config_before);
    assert_eq!(
        fs::read(copies.join(format!("lessons/{}.json", lesson_id(3)))).unwrap(),
        loser_before
    );
    let m = &outcome.manifest;
    let replaced: Vec<&str> = m.replaced.iter().map(|r| r.path.as_str()).collect();
    assert!(replaced.contains(&"config.toml") && replaced.contains(&"guard/machine.toml"));
    let loser = m
        .replaced
        .iter()
        .find(|r| r.path == format!("lessons/{}.json", lesson_id(3)))
        .unwrap();
    assert_eq!(loser.lesson_before.as_ref().unwrap().status, "pending");
    assert_eq!(loser.lesson_after.as_ref().unwrap().status, "dismissed");
    assert_eq!(
        loser.before_sha256.as_deref(),
        Some(apply::sha(&loser_before).as_str())
    );
    let created: Vec<&str> = m.created.iter().map(|r| r.path.as_str()).collect();
    for expected in [
        "format.json",
        "chips/alpha.md",
        "instincts/lint.toml",
        "loadouts/web.toml",
    ] {
        assert!(created.contains(&expected), "{expected} in {created:?}");
    }
    assert!(created.contains(&format!("lessons/{}.json", lesson_id(7)).as_str()));
    assert_eq!(m.kept_log_appended.len(), 2);
    assert!(!outcome.dir.join("stage").exists());
    assert_eq!(mode(&outcome.dir.join("manifest.json")), 0o600);
    assert_eq!(mode(&outcome.dir), 0o700);
    assert_eq!(mode(&copies.join("guard/machine.toml")), 0o600);
    assert_eq!(mode(&w.target.join("home-merge")), 0o700);
}

#[test]
fn a_kept_log_line_another_process_appends_during_the_merge_survives() {
    let Rich { w, .. } = rich();
    let plan = w.plan();
    kept_line(&w.target, &lesson_id(950), "keep", 1);
    let log = lessons::kept_log(&w.target);
    let writer = {
        let log = log.clone();
        std::thread::spawn(move || {
            use std::io::Write as _;
            for n in 0..200 {
                let mut f = fs::OpenOptions::new().append(true).open(&log).unwrap();
                writeln!(
                    f,
                    "{}",
                    json!({"receipt": lesson_id(2000 + n), "lesson": lesson_id(1), "action": "keep", "at": "2026-12-15T09:30:00Z"})
                )
                .unwrap();
            }
        })
    };
    w.try_merge(&plan).unwrap();
    writer.join().unwrap();
    let text = fs::read_to_string(&log).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 1 + 1 + 200 + 2, "{text}");
    assert!(lines
        .iter()
        .all(|l| serde_json::from_str::<Value>(l).is_ok()));
    for n in 0..200 {
        assert!(text.contains(&lesson_id(2000 + n)), "line {n} lost");
    }
    assert!(text.contains(&lesson_id(950)));
    assert!(text.contains(&lesson_id(904)) && text.contains(&lesson_id(909)));
}

#[test]
fn a_kept_log_with_no_final_newline_still_gets_whole_lines() {
    let w = World::new();
    person(&w.source, 4, "kept", GLOBS_RULE);
    kept_line(&w.source, &lesson_id(904), "keep", 4);
    let log = lessons::kept_log(&w.target);
    fs::create_dir_all(log.parent().unwrap()).unwrap();
    fs::write(
        &log,
        "{\"receipt\":\"r\",\"lesson\":\"l\",\"action\":\"keep\"}",
    )
    .unwrap();
    w.merge();
    let text = fs::read_to_string(&log).unwrap();
    assert_eq!(text.lines().count(), 2, "{text}");
    assert!(text
        .lines()
        .all(|l| serde_json::from_str::<Value>(l).is_ok()));
}

#[test]
fn a_plan_that_changed_since_it_was_confirmed_is_refused_and_writes_nothing() {
    let Rich { w, .. } = rich();
    let plan = w.plan();
    person(&w.source, 30, "pending", "A rule added after the dry run.");
    let before = (snapshot(&w.source), without_locks(snapshot(&w.target)));
    let said = w.try_merge(&plan).unwrap_err().to_string();
    assert!(said.contains("changed after the plan was made"), "{said}");
    assert!(said.contains("lessons_copied"), "{said}");
    assert_eq!(
        before,
        (snapshot(&w.source), without_locks(snapshot(&w.target)))
    );
    assert!(!w.target.join("home-merge").exists());
}

#[test]
fn a_confirmation_for_another_source_or_plan_is_refused() {
    let Rich { w, .. } = rich();
    let plan = w.plan();
    let wrong_plan = PersonConfirmed::for_test(Action::HomeMerge {
        source: w.source.clone(),
        plan_sha256: "0".repeat(64),
    });
    let wrong_source = PersonConfirmed::for_test(Action::HomeMerge {
        source: w.root.join("elsewhere"),
        plan_sha256: plan.id(),
    });
    let undo = PersonConfirmed::for_test(Action::HomeMergeUndo {
        merge_id: MERGE_ID.into(),
    });
    for proof in [wrong_plan, wrong_source, undo] {
        let said = merge_with(&w.source, &w.target, &w.dirs, &plan, &proof, NOW)
            .unwrap_err()
            .to_string();
        assert!(said.contains("not for this merge"), "{said}");
    }
    assert!(!w.target.join("home-merge").exists());
}

#[test]
fn a_held_home_lock_or_ingest_lock_refuses_the_merge_before_it_writes() {
    let Rich { w, .. } = rich();
    let plan = w.plan();
    for name in ["home.lock", "ingest.lock"] {
        let held = crate::ingest::lock_file(&w.target, name).unwrap().unwrap();
        let before = without_locks(snapshot(&w.target));
        let said = w.try_merge(&plan).unwrap_err().to_string();
        assert!(said.contains(name), "{said}");
        drop(held);
        assert_eq!(before, without_locks(snapshot(&w.target)));
    }
    assert!(!w.target.join("home-merge").exists());
}

#[test]
fn the_merge_holds_the_home_lock_while_it_writes_and_frees_it_after() {
    let Rich { w, .. } = rich();
    w.merge();
    for name in ["home.lock", "ingest.lock"] {
        assert!(
            crate::ingest::lock_file(&w.target, name).unwrap().is_some(),
            "{name} is free after the merge"
        );
    }
}

#[test]
fn a_target_with_chips_off_lists_the_sources_chips_and_does_not_turn_them_on() {
    let w = World::new();
    fs::create_dir_all(w.source.join("chips")).unwrap();
    fs::write(w.source.join("chips/alpha.md"), "cyber chip: alpha\n\nA.\n").unwrap();
    person(&w.source, 1, "pending", UNIQUE_RULE);
    let plan = w.plan();
    let chip = plan.chips.iter().find(|c| c.name == "alpha").unwrap();
    assert_eq!(chip.action, "listed");
    assert!(chip.reason.contains("turned off"), "{chip:?}");
    w.merge();
    assert!(!w.target.join("chips").exists());
}

#[test]
fn a_target_with_no_workspace_takes_the_sources_as_its_key_and_stays_format_one() {
    let w = World::new();
    fs::write(w.target.join("config.toml"), "dream_at = \"04:30\"\n").unwrap();
    lesson(
        &w.source,
        9,
        "kept",
        NOTE_RULE,
        json!({
            "scope": "workspace",
            "target": {"note": "brain/Agent rules.md", "section": null, "new": false},
        }),
    );
    w.merge();
    let config = fs::read_to_string(w.target.join("config.toml")).unwrap();
    assert!(config.starts_with("workspace = "), "{config}");
    assert!(!config.contains("[[workspaces]]"), "{config}");
    assert!(!w.target.join("format.json").exists());
    assert!(w.lesson(&w.target, 9).links.workspace.is_none());
}

#[test]
fn a_target_lesson_that_changed_after_staging_is_left_alone_and_listed() {
    let Rich { w, .. } = rich();
    let plan = w.plan();
    let homes = check(&w.source, &w.target, true).unwrap();
    let (staged, _) = apply::stage_lessons(&homes, &plan, NOW).unwrap();
    let path = lessons::dir(&w.target).join(format!("{}.json", lesson_id(3)));
    let mut changed = Lesson::load(&path).unwrap();
    changed.status = Status::Kept;
    changed.save(&w.target).unwrap();
    let mut skipped = Vec::new();
    for pending in &staged {
        apply::apply_lesson(&w.target, pending, &mut skipped).unwrap();
    }
    assert_eq!(skipped.len(), 1, "{skipped:?}");
    assert_eq!(skipped[0].item, format!("lessons/{}.json", lesson_id(3)));
    assert_eq!(Lesson::load(&path).unwrap().status, Status::Kept);
    assert!(w.has_lesson(&w.target, 7));
}

#[test]
fn an_unreadable_target_guard_file_refuses_before_anything_is_written() {
    let Rich { w, .. } = rich();
    fs::write(crate::guard::machine_path(&w.target), "[[rule\n").unwrap();
    let said = plan_with(&w.source, &w.target, &w.dirs)
        .unwrap_err()
        .to_string();
    assert!(said.contains("guard/machine.toml"), "{said}");
}

#[test]
fn the_summary_names_the_rules_that_widen_the_conflicts_and_the_plan_id() {
    let Rich { w, .. } = rich();
    let plan = w.plan();
    let text = plan.summary();
    assert!(text.contains(&plan.short_id()), "{text}");
    assert!(text.contains("will now reach every session"), "{text}");
    assert!(text.contains(&format!("cyber undo {}", lesson_id(2))) || plan.conflicts.is_empty());
    assert!(!text.contains(BODY_MARKER));
}

#[test]
fn differences_name_what_changed_since_an_earlier_plan() {
    let Rich { w, .. } = rich();
    let earlier = w.plan();
    assert!(w.plan().differences_from(&earlier).is_empty());
    person(&w.source, 31, "pending", "A rule added later.");
    let now = w.plan();
    let diff = now.differences_from(&earlier).join("\n");
    assert!(
        diff.contains("lessons_copied: 1 new since the dry run"),
        "{diff}"
    );
    assert!(diff.contains(&lesson_id(31)), "{diff}");
    assert_ne!(now.id(), earlier.id());
}

#[test]
fn the_plan_id_ignores_free_space_and_the_source_schedules() {
    let Rich { w, .. } = rich();
    let mut a = w.plan();
    let b = w.plan();
    a.space.free = Some(1);
    a.still_pointing.clear();
    a.notes.push("x".into());
    assert_eq!(a.id(), b.id());
    assert!(a.writes_the_same_as(&b));
}

mod undo_tests;
