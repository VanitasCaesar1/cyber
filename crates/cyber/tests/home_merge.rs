#![allow(clippy::disallowed_methods)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use cyber_core::adapters::Role;
use cyber_core::index::{Index, SessionSource, Turn};
use cyber_core::records::Tool;
use cyber_core::redact::redact;
use serde_json::{json, Value};
use time::OffsetDateTime;

const CYBER: &str = env!("CARGO_BIN_EXE_cyber");

const PERSON_RULE: &str = "Never add emojis to commit messages.";
const PERSON_RULE_SPACED: &str = "never  add emojis to commit messages";
const GLOBS_RULE: &str = "Quote globs in zsh.";
const TABS_RULE: &str = "Use tabs for indentation.";
const UNIQUE_RULE: &str = "Name tests after behaviour.";
const WIDE_RULE: &str = "Prefer small pull requests.";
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
    user: PathBuf,
    target: PathBuf,
    source: PathBuf,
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
        let keep = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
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
            user,
            target,
            source,
        }
    }

    fn source_ws(&self) -> PathBuf {
        self.root.join("source-ws")
    }

    fn run_in(&self, home: &Path, args: &[&str]) -> Output {
        Command::new(CYBER)
            .env_clear()
            .env("HOME", &self.user)
            .env("CYBER_HOME", home)
            .env("PATH", "/usr/bin:/bin")
            .env("TZ", "UTC")
            .args(args)
            .current_dir(&self.root)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn merge_args(&self, extra: &[&str]) -> Output {
        let source = self.source.to_str().unwrap().to_owned();
        let mut args = vec!["home", "merge", source.as_str()];
        args.extend_from_slice(extra);
        self.run_in(&self.target, &args)
    }

    fn plan(&self) -> Value {
        let out = self.merge_args(&["--dry-run", "--json"]);
        assert!(
            out.status.success(),
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }

    fn text(&self) -> String {
        let out = self.merge_args(&["--dry-run"]);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }

    fn refusal(&self, args: &[&str]) -> String {
        let out = self.merge_args(args);
        assert!(!out.status.success(), "expected a refusal");
        String::from_utf8_lossy(&out.stderr).into_owned()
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

fn note_target() -> Value {
    json!({"note": "brain/Agent rules.md", "section": null, "new": false})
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

fn ids(list: &Value, field: &str) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|v| v[field].as_str().unwrap().to_owned())
        .collect()
}

fn copied(plan: &Value, n: u32) -> &Value {
    plan["lessons_copied"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["id"] == lesson_id(n))
        .unwrap_or_else(|| panic!("lesson {n} is not copied: {plan}"))
}

fn not_copied(plan: &Value, n: u32) -> bool {
    plan["lessons_copied"]
        .as_array()
        .unwrap()
        .iter()
        .all(|l| l["id"] != lesson_id(n))
}

fn duplicate_of(plan: &Value, loser: u32) -> &Value {
    plan["duplicates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["loser"] == lesson_id(loser))
        .unwrap_or_else(|| panic!("no duplicate with loser {loser}: {plan}"))
}

#[test]
fn a_dry_run_writes_neither_home_and_is_the_same_twice() {
    let w = World::new();
    person(&w.source, 1, "kept", PERSON_RULE);
    person(&w.target, 2, "kept", PERSON_RULE);
    let gone = w.root.join("gone.jsonl");
    sessions(&w.source, &[("s-only-source", gone.as_path())]);
    let before = (snapshot(&w.source), snapshot(&w.target));
    let mut first = w.plan();
    let text = w.text();
    let mut second = w.plan();
    first["space"]["free"] = Value::Null;
    second["space"]["free"] = Value::Null;
    assert_eq!(first, second);
    assert_eq!(before, (snapshot(&w.source), snapshot(&w.target)));
    assert!(text.contains("Nothing is written"), "{text}");
    assert!(!text.contains(BODY_MARKER), "{text}");
    assert!(!w.target.join("format.json").exists());
    assert!(!w.target.join("home-merge").exists());
}

#[test]
fn the_merge_asks_for_a_terminal_and_writes_nothing_without_one() {
    let w = World::new();
    person(&w.source, 1, "kept", PERSON_RULE);
    let before = (snapshot(&w.source), snapshot(&w.target));
    let said = w.refusal(&[]);
    assert!(said.contains("needs a terminal"), "{said}");
    let said = w.refusal(&["--yes"]);
    assert!(said.contains("needs a terminal"), "{said}");
    assert_eq!(before, (snapshot(&w.source), snapshot(&w.target)));
    assert!(!w.target.join("home-merge").exists());
    let json_only = w.merge_args(&["--json"]);
    assert!(!json_only.status.success());
}

#[test]
fn an_agents_merge_is_refused_whatever_the_terminal() {
    let w = World::new();
    person(&w.source, 1, "kept", PERSON_RULE);
    let before = (snapshot(&w.source), snapshot(&w.target));
    let source = w.source.to_str().unwrap().to_owned();
    let out = Command::new(CYBER)
        .env_clear()
        .env("HOME", &w.user)
        .env("CYBER_HOME", &w.target)
        .env("PATH", "/usr/bin:/bin")
        .env("CLAUDECODE", "1")
        .args(["home", "merge", &source, "--yes"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!out.status.success());
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(said.contains("not an agent"), "{said}");
    assert_eq!(before, (snapshot(&w.source), snapshot(&w.target)));
}

#[test]
fn an_undo_needs_a_terminal_and_an_agent_cannot_run_it() {
    let w = World::new();
    person(&w.source, 1, "kept", PERSON_RULE);
    let before = snapshot(&w.target);
    for args in [
        &["home", "merge", "--undo"][..],
        &["home", "merge", "--undo", "--yes"][..],
    ] {
        let out = w.run_in(&w.target, args);
        assert!(!out.status.success());
        let said = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(said.contains("needs a terminal"), "{said}");
    }
    let out = w.run_in(&w.target, &["home", "merge", "--force"]);
    assert!(!out.status.success());
    let out = Command::new(CYBER)
        .env_clear()
        .env("HOME", &w.user)
        .env("CYBER_HOME", &w.target)
        .env("PATH", "/usr/bin:/bin")
        .env("CLAUDECODE", "1")
        .args(["home", "merge", "--undo", "--yes"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!out.status.success());
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(said.contains("not an agent"), "{said}");
    assert_eq!(before, snapshot(&w.target));
}

#[test]
fn duplicates_of_the_same_scope_settle_by_status_and_those_of_other_scopes_stay() {
    let w = World::new();
    person(&w.target, 1, "kept", PERSON_RULE);
    person(&w.source, 2, "kept", PERSON_RULE_SPACED);
    person(&w.target, 3, "pending", GLOBS_RULE);
    person(&w.source, 4, "kept", GLOBS_RULE);
    person(&w.target, 5, "declined", TABS_RULE);
    person(&w.source, 6, "dismissed", TABS_RULE);
    person(&w.target, 7, "pending", UNIQUE_RULE);
    person(&w.source, 8, "pending", UNIQUE_RULE);
    lesson(
        &w.source,
        9,
        "kept",
        PERSON_RULE,
        json!({"scope": "repository", "repository": REPO_KEY}),
    );
    person(&w.source, 10, "pending", "A rule only the source has.");
    let plan = w.plan();

    let same_class = duplicate_of(&plan, 2);
    assert_eq!(same_class["winner"], lesson_id(1));
    assert_eq!(same_class["winner_home"], "target");
    assert_eq!(same_class["loser_home"], "source");
    assert_eq!(copied(&plan, 2)["status"], "dismissed");

    let source_wins = duplicate_of(&plan, 3);
    assert_eq!(source_wins["winner"], lesson_id(4));
    assert_eq!(source_wins["winner_home"], "source");
    assert_eq!(copied(&plan, 4)["status"], "kept");

    let decided_wins = duplicate_of(&plan, 8);
    assert_eq!(decided_wins["winner"], lesson_id(7));
    assert_eq!(copied(&plan, 8)["status"], "dismissed");

    let both_decided = duplicate_of(&plan, 6);
    assert_eq!(both_decided["winner"], lesson_id(5));

    assert!(
        plan["duplicates"]
            .as_array()
            .unwrap()
            .iter()
            .all(|d| d["loser"] != lesson_id(9) && d["winner"] != lesson_id(9)),
        "a repository rule with a person rule's text is no duplicate: {plan}"
    );
    assert_eq!(copied(&plan, 9)["scope"], format!("repository:{REPO_KEY}"));
    assert_eq!(copied(&plan, 10)["status"], "pending");
    assert_eq!(plan["duplicates"].as_array().unwrap().len(), 4);
}

#[test]
fn a_declined_draft_with_no_rule_matches_on_kind_and_key() {
    let w = World::new();
    let key = json!({"key": "same-key", "rule": ""});
    lesson(&w.target, 1, "declined", "", key.clone());
    lesson(&w.source, 2, "declined", "", key.clone());
    lesson(
        &w.source,
        3,
        "declined",
        "",
        json!({"key": "another-key", "rule": ""}),
    );
    let plan = w.plan();
    assert_eq!(duplicate_of(&plan, 2)["winner"], lesson_id(1));
    assert_eq!(copied(&plan, 2)["status"], "dismissed");
    assert_eq!(copied(&plan, 3)["status"], "declined");
    assert!(plan["conflicts"].as_array().unwrap().is_empty());
}

#[test]
fn a_kept_rule_wins_a_conflict_from_either_side_and_names_its_reversal() {
    let w = World::new();
    person(&w.target, 1, "declined", PERSON_RULE);
    person(&w.source, 2, "kept", PERSON_RULE);
    person(&w.target, 3, "kept", GLOBS_RULE);
    person(&w.source, 4, "rejected", GLOBS_RULE);
    let plan = w.plan();
    let conflicts = plan["conflicts"].as_array().unwrap();
    assert_eq!(conflicts.len(), 2, "{plan}");
    let first = conflicts
        .iter()
        .find(|c| c["kept"] == lesson_id(2))
        .unwrap();
    assert_eq!(first["other"], lesson_id(1));
    assert_eq!(first["status"], "declined");
    assert_eq!(first["command"], format!("cyber undo {}", lesson_id(2)));
    let second = conflicts
        .iter()
        .find(|c| c["kept"] == lesson_id(3))
        .unwrap();
    assert_eq!(second["other"], lesson_id(4));
    assert_eq!(second["status"], "rejected");
    assert_eq!(duplicate_of(&plan, 1)["winner"], lesson_id(2));
    assert_eq!(copied(&plan, 4)["status"], "dismissed");
    let text = w.text();
    assert!(
        text.contains(&format!("cyber undo {}", lesson_id(2))),
        "{text}"
    );
}

#[test]
fn a_lesson_the_target_already_has_is_skipped() {
    let w = World::new();
    person(&w.source, 1, "kept", PERSON_RULE);
    person(&w.target, 1, "kept", PERSON_RULE);
    let plan = w.plan();
    assert!(not_copied(&plan, 1));
    assert!(plan["duplicates"].as_array().unwrap().is_empty());
    assert!(plan["widened"].as_array().unwrap().is_empty());
}

#[test]
fn note_rules_take_the_source_workspace_and_stay_apart_from_the_targets() {
    let w = World::new();
    lesson(
        &w.target,
        1,
        "kept",
        NOTE_RULE,
        json!({"target": note_target(), "scope": "workspace"}),
    );
    lesson(
        &w.source,
        2,
        "kept",
        NOTE_RULE,
        json!({"target": note_target(), "scope": "workspace"}),
    );
    let other = workspace_id(77);
    lesson(
        &w.source,
        3,
        "pending",
        "A note rule that already names its workspace.",
        json!({"target": note_target(), "scope": "workspace", "workspace": other}),
    );
    let plan = w.plan();
    let note = copied(&plan, 2);
    assert_eq!(note["scope"], "note");
    assert_eq!(note["status"], "kept");
    assert_eq!(note["workspace"], workspace_id(2));
    assert!(plan["duplicates"].as_array().unwrap().is_empty(), "{plan}");
    assert!(copied(&plan, 3).get("workspace").is_none());
    assert!(plan["widened"].as_array().unwrap().is_empty());
}

#[test]
fn a_target_with_no_workspace_takes_the_sources_as_its_key_and_leaves_the_field_out() {
    let w = World::new();
    write_home(&w.target, "ingest_interval_minutes = 15\n");
    lesson(
        &w.source,
        1,
        "kept",
        NOTE_RULE,
        json!({"target": note_target(), "scope": "workspace"}),
    );
    let plan = w.plan();
    assert!(copied(&plan, 1).get("workspace").is_none(), "{plan}");
    let add = plan["settings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["action"] == "add" && s["value"] == w.source_ws().display().to_string())
        .unwrap();
    assert_eq!(add["key"], "workspace");
    assert!(add.get("note").is_none());
}

#[test]
fn kept_person_rules_and_their_guard_rules_are_listed_as_reaching_every_session() {
    let w = World::new();
    person(&w.source, 1, "kept", WIDE_RULE);
    person(&w.source, 2, "pending", "Not kept yet.");
    lesson(
        &w.source,
        3,
        "kept",
        "A repository rule.",
        json!({"scope": "repository", "repository": REPO_KEY}),
    );
    person(&w.target, 4, "kept", PERSON_RULE);
    person(&w.source, 5, "kept", PERSON_RULE);
    fs::create_dir_all(w.source.join("guard")).unwrap();
    fs::write(
        w.source.join("guard/machine.toml"),
        format!(
            "[[rule]]\nname = \"no force push [L-{}]\"\nrule = \"git push --force\"\n\n[[rule]]\nname = \"hand written\"\nrule = \"rm -rf\"\n",
            lesson_id(1)
        ),
    )
    .unwrap();
    let plan = w.plan();
    let widened = plan["widened"].as_array().unwrap();
    let rules: Vec<&Value> = widened.iter().filter(|x| x["kind"] == "rule").collect();
    assert_eq!(rules.len(), 1, "{plan}");
    assert_eq!(rules[0]["lesson"], lesson_id(1));
    assert_eq!(rules[0]["rule"], WIDE_RULE);
    assert_eq!(rules[0]["command"], format!("cyber undo {}", lesson_id(1)));
    let guards: Vec<&Value> = widened.iter().filter(|x| x["kind"] == "guard").collect();
    assert_eq!(guards.len(), 1);
    assert_eq!(guards[0]["lesson"], lesson_id(1));
    assert_eq!(
        ids(
            &plan["guard_rules"]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| json!({"n": n}))
                .collect::<Value>(),
            "n"
        ),
        [
            format!("no force push [L-{}]", lesson_id(1)),
            "hand written".to_owned()
        ]
    );
    let text = w.text();
    assert!(text.contains("will now reach every session"), "{text}");
    assert!(text.contains(WIDE_RULE) && text.contains(&format!("cyber undo {}", lesson_id(1))));
}

#[test]
fn the_kept_log_gains_only_the_lines_the_target_lacks() {
    let w = World::new();
    kept_line(&w.target, "r-one", "keep", 1);
    kept_line(&w.source, "r-one", "keep", 1);
    kept_line(&w.source, "r-one", "undo", 1);
    kept_line(&w.source, "r-two", "keep", 2);
    kept_line(&w.source, "r-two", "keep", 2);
    let plan = w.plan();
    let lines = plan["kept_log_lines"].as_array().unwrap();
    assert_eq!(lines.len(), 2, "{plan}");
    assert_eq!(lines[0]["receipt"], "r-one");
    assert_eq!(lines[0]["action"], "undo");
    assert_eq!(lines[1]["receipt"], "r-two");
}

#[test]
fn guard_rules_the_target_has_by_name_are_not_appended() {
    let w = World::new();
    fs::create_dir_all(w.source.join("guard")).unwrap();
    fs::create_dir_all(w.target.join("guard")).unwrap();
    fs::write(
        w.source.join("guard/machine.toml"),
        "[[rule]]\nname = \"shared\"\nrule = \"a\"\n\n[[rule]]\nname = \"only here\"\nrule = \"b\"\n",
    )
    .unwrap();
    fs::write(
        w.target.join("guard/machine.toml"),
        "[[rule]]\nname = \"shared\"\nrule = \"a\"\n",
    )
    .unwrap();
    fs::write(w.source.join("guard/calls.log"), "x").unwrap();
    let plan = w.plan();
    assert_eq!(plan["guard_rules"], json!(["only here"]));
    let listed = ids(&plan["not_merged"], "item");
    assert!(listed.iter().any(|i| i.starts_with("guard/")), "{listed:?}");
}

#[test]
fn chips_loadouts_and_instincts_copy_by_name_and_list_what_clashes() {
    let w = World::new();
    for (home, name, text) in [
        (&w.source, "alpha", "cyber chip: alpha\n\nA.\n"),
        (&w.source, "beta", "cyber chip: beta\n\nSame.\n"),
        (&w.target, "beta", "cyber chip: beta\n\nSame.\n"),
        (&w.source, "gamma", "cyber chip: gamma\n\nSource text.\n"),
        (&w.target, "gamma", "cyber chip: gamma\n\nTarget text.\n"),
    ] {
        fs::create_dir_all(home.join("chips")).unwrap();
        fs::write(home.join("chips").join(format!("{name}.md")), text).unwrap();
    }
    let instinct = |home: &Path, name: &str, skill: &str| {
        fs::create_dir_all(home.join("instincts")).unwrap();
        fs::write(
            home.join("instincts").join(format!("{name}.toml")),
            format!("protocol = \"CYBER_V1\"\nskills = [\"{skill}\"]\n"),
        )
        .unwrap();
    };
    let loadout = |home: &Path, name: &str, instincts: &[&str]| {
        fs::create_dir_all(home.join("loadouts")).unwrap();
        let list = instincts
            .iter()
            .map(|i| format!("\"{i}\""))
            .collect::<Vec<_>>()
            .join(", ");
        fs::write(
            home.join("loadouts").join(format!("{name}.toml")),
            format!("protocol = \"CYBER_V1\"\ninstincts = [{list}]\n"),
        )
        .unwrap();
    };
    instinct(&w.source, "lint", "lint-skill");
    loadout(&w.source, "web", &["lint"]);
    instinct(&w.source, "fmt", "fmt-from-source");
    instinct(&w.target, "fmt", "fmt-from-target");
    loadout(&w.source, "clash", &["fmt"]);
    loadout(&w.source, "taken", &["lint"]);
    instinct(&w.target, "taken", "x");
    instinct(&w.source, "shared-name", "s");
    loadout(&w.target, "shared-name", &[]);
    let plan = w.plan();
    let action = |list: &str, name: &str| -> (String, String) {
        let item = plan[list]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["name"] == name)
            .unwrap_or_else(|| panic!("{list} {name}: {plan}"));
        (
            item["action"].as_str().unwrap().to_owned(),
            item["reason"].as_str().unwrap().to_owned(),
        )
    };
    assert_eq!(action("chips", "alpha").0, "copied");
    assert_eq!(action("chips", "beta").0, "listed");
    let gamma = action("chips", "gamma");
    assert_eq!(gamma.0, "listed");
    assert!(gamma.1.contains("other content"), "{gamma:?}");
    assert_eq!(action("instincts", "lint").0, "copied");
    assert_eq!(action("loadouts", "web").0, "copied");
    assert_eq!(action("instincts", "fmt").0, "listed");
    let clash = action("loadouts", "clash");
    assert_eq!(clash.0, "listed");
    assert!(clash.1.contains("fmt"), "{clash:?}");
    let taken = action("loadouts", "taken");
    assert_eq!(taken.0, "listed");
    assert!(taken.1.contains("share one namespace"), "{taken:?}");
    assert_eq!(action("instincts", "shared-name").0, "listed");
}

#[test]
fn a_second_workspace_joins_the_list_and_a_shared_workspace_is_covered() {
    let w = World::new();
    let extra = make_workspace(&w.root, "extra-ws", 3);
    fs::write(
        w.source.join("config.toml"),
        format!(
            "workspace = \"{}\"\n\n[[workspaces]]\npath = \"{}\"\n\n[[workspaces]]\npath = \"{}\"\n",
            w.source_ws().display(),
            extra.display(),
            w.root.join("target-ws").display(),
        ),
    )
    .unwrap();
    fs::write(
        w.source.join("format.json"),
        "{\"format\": 2, \"engine\": \"1.1.0\"}\n",
    )
    .unwrap();
    let plan = w.plan();
    let settings = plan["settings"].as_array().unwrap();
    let adds: Vec<&Value> = settings.iter().filter(|s| s["action"] == "add").collect();
    assert_eq!(adds.len(), 2, "{plan}");
    assert_eq!(adds[0]["key"], "workspaces");
    assert_eq!(adds[0]["value"], w.source_ws().display().to_string());
    assert!(adds[0]["note"].as_str().unwrap().contains("format 2"));
    assert!(adds[1].get("note").is_none());
    assert!(settings.iter().any(|s| s["action"] == "covered"
        && s["key"] == "workspace"
        && s["value"] == w.root.join("target-ws").display().to_string()));
    assert!(!w.target.join("format.json").exists());
}

#[test]
fn settings_that_differ_are_listed_and_the_target_keeps_its_own() {
    let w = World::new();
    fs::write(
        w.source.join("config.toml"),
        format!(
            "workspace = \"{}\"\ningest_interval_minutes = 99\ntranscript_roots = [\"/src/extra\"]\nexclude_roots = [\"/src/skip\"]\nmemory_sources = [\"alpha\", \"both\"]\nmemory_sources_off = [\"beta\"]\n",
            w.source_ws().display()
        ),
    )
    .unwrap();
    fs::write(
        w.target.join("config.toml"),
        format!(
            "workspace = \"{}\"\ningest_interval_minutes = 15\nmemory_sources = [\"both\"]\nmemory_sources_off = [\"alpha\"]\nmemory_sources_beta_unused = 1\n",
            w.root.join("target-ws").display()
        ),
    )
    .unwrap();
    let plan = w.plan();
    let find = |key: &str, value: &str| -> Value {
        plan["settings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["key"] == key && s["value"] == value)
            .unwrap_or_else(|| panic!("{key} {value}: {plan}"))
            .clone()
    };
    assert_eq!(find("transcript_roots", "/src/extra")["action"], "add");
    assert_eq!(find("exclude_roots", "/src/skip")["action"], "listed");
    assert_eq!(find("memory_sources", "alpha")["action"], "differs");
    assert_eq!(find("memory_sources", "both")["action"], "covered");
    assert_eq!(find("memory_sources_off", "beta")["action"], "add");
    let interval = find("ingest_interval_minutes", "99");
    assert_eq!(interval["action"], "differs");
    assert_eq!(interval["target"], "15");
}

#[test]
fn sessions_are_copied_unless_present_excluded_or_the_same_transcript_under_another_id() {
    let w = World::new();
    let kept_file = w.root.join("kept.jsonl");
    fs::write(&kept_file, "{}").unwrap();
    let gone = w.root.join("gone.jsonl");
    let present = w.root.join("present.jsonl");
    let same_file = w.root.join("same-file.jsonl");
    let skipped_dir = w.root.join("skipped");
    fs::create_dir_all(&skipped_dir).unwrap();
    let excluded = skipped_dir.join("e.jsonl");
    fs::write(
        w.target.join("config.toml"),
        format!(
            "workspace = \"{}\"\nexclude_roots = [\"{}\"]\n",
            w.root.join("target-ws").display(),
            skipped_dir.display()
        ),
    )
    .unwrap();
    sessions(
        &w.source,
        &[
            ("s-exists", kept_file.as_path()),
            ("s-gone", gone.as_path()),
            ("s-present", present.as_path()),
            ("s-same-file", same_file.as_path()),
            ("s-excluded", excluded.as_path()),
        ],
    );
    sessions(
        &w.target,
        &[
            ("s-present", present.as_path()),
            ("t-own-id", same_file.as_path()),
        ],
    );
    let plan = w.plan();
    let copied = ids(&plan["sessions_copied"], "id");
    assert_eq!(copied, ["s-exists", "s-gone"], "{plan}");
    let transcripts = ids(&plan["sessions_copied"], "transcript");
    assert_eq!(transcripts[1], gone.display().to_string());
    let not_merged: Vec<String> = plan["not_merged"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| {
            format!(
                "{}: {}",
                n["item"].as_str().unwrap(),
                n["reason"].as_str().unwrap()
            )
        })
        .collect();
    assert!(
        not_merged
            .iter()
            .any(|n| n.starts_with("session s-excluded") && n.contains("exclude_roots")),
        "{not_merged:?}"
    );
    assert!(
        not_merged
            .iter()
            .any(|n| n.starts_with("session s-same-file") && n.contains("t-own-id")),
        "{not_merged:?}"
    );
    assert!(not_merged.iter().all(|n| !n.contains("s-present")));
    assert!(plan["space"]["needed"].as_u64().unwrap() > 0);
    let text = w.text();
    assert!(
        text.contains("2 to copy (1 whose transcript is gone)"),
        "{text}"
    );
}

#[test]
fn what_is_never_merged_is_listed_with_its_reason() {
    let w = World::new();
    fs::create_dir_all(w.source.join("accepted")).unwrap();
    fs::write(w.source.join("accepted/ws-one.toml"), "x").unwrap();
    for name in [
        "groups.json",
        "lessons-asked.json",
        "install.json",
        "mystery.bin",
    ] {
        fs::write(w.source.join(name), "x").unwrap();
    }
    fs::create_dir_all(w.source.join("hook-state")).unwrap();
    let plan = w.plan();
    let listed: BTreeMap<String, String> = plan["not_merged"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| {
            (
                n["item"].as_str().unwrap().to_owned(),
                n["reason"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert!(
        listed["accepted/ws-one.toml"].contains("cyber accept"),
        "{listed:?}"
    );
    assert!(listed.contains_key("groups.json"));
    assert!(listed.contains_key("lessons-asked.json"));
    assert!(listed.contains_key("install.json"));
    assert!(listed.contains_key("hook-state"));
    assert!(listed["mystery.bin"].contains("unknown"));
    assert!(!listed.contains_key("config.toml"));
}

fn pinned_copy(world: &World, home: &Path, workspace: &Path) {
    fs::create_dir_all(workspace.join(".claude")).unwrap();
    let hook = |sub: &str| json!({"hooks": [{"type": "command", "command": format!("CYBER_HOME={} {CYBER} hook {sub}", home.display())}]});
    fs::write(
        workspace.join(".claude/settings.local.json"),
        json!({"hooks": {
            "SessionStart": [hook("session-start")],
            "UserPromptSubmit": [hook("prompt")],
            "SessionEnd": [hook("session-end")],
        }})
        .to_string(),
    )
    .unwrap();
    let _ = world;
}

#[test]
fn a_hook_copy_pinned_to_the_source_is_listed_with_its_file_and_command() {
    let w = World::new();
    pinned_copy(&w, &w.source, &w.source_ws());
    let other = w.root.join("other-home");
    write_home(&other, "x = 1\n");
    let target_ws = w.root.join("target-ws");
    pinned_copy(&w, &other, &target_ws);
    let before = (snapshot(&w.source), snapshot(&w.target));
    let plan = w.plan();
    let copies: Vec<&Value> = plan["still_pointing"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["kind"] == "hook-copy")
        .collect();
    assert_eq!(copies.len(), 3, "{plan}");
    for c in &copies {
        assert_eq!(
            c["file"],
            w.source_ws()
                .join(".claude/settings.local.json")
                .display()
                .to_string()
        );
        assert!(c["command"].as_str().unwrap().contains("CYBER_HOME="));
        assert!(c["at"].as_str().unwrap().parse::<u32>().unwrap() > 0, "{c}");
    }
    assert_eq!(plan["hook_scan_partial"], false);
    assert_eq!(before, (snapshot(&w.source), snapshot(&w.target)));
    let text = w.text();
    assert!(
        text.contains("hook-copy") && text.contains("settings.local.json"),
        "{text}"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn launchd_jobs_that_run_the_source_are_listed_with_the_command_that_stops_them() {
    let w = World::new();
    let agents = w.user.join("Library/LaunchAgents");
    fs::create_dir_all(&agents).unwrap();
    let plist = |label: &str, home: &Path| {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>\n<key>Label</key><string>{label}</string>\n<key>ProgramArguments</key><array><string>/bin/cyber</string><string>ingest</string></array>\n<key>EnvironmentVariables</key><dict><key>CYBER_HOME</key><string>{}</string></dict>\n</dict></plist>\n",
            home.display()
        )
    };
    fs::write(
        agents.join("dev.cyber.ingest.plist"),
        plist("dev.cyber.ingest", &w.source),
    )
    .unwrap();
    fs::write(
        agents.join("dev.cyber.other.plist"),
        plist("dev.cyber.other", &w.target),
    )
    .unwrap();
    let plan = w.plan();
    let jobs: Vec<&Value> = plan["still_pointing"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["kind"] == "launchd")
        .collect();
    assert_eq!(jobs.len(), 1, "{plan}");
    assert_eq!(jobs[0]["at"], "dev.cyber.ingest");
    assert!(jobs[0]["command"]
        .as_str()
        .unwrap()
        .starts_with("launchctl bootout gui/"));
    assert!(jobs[0]["command"]
        .as_str()
        .unwrap()
        .ends_with("/dev.cyber.ingest"));
    let last = plan["still_pointing"].as_array().unwrap().last().unwrap();
    assert_eq!(last["kind"], "check");
    assert!(last["command"]
        .as_str()
        .unwrap()
        .ends_with("cyber schedule install"));
}

#[cfg(not(target_os = "macos"))]
#[test]
fn the_cron_and_systemd_lines_are_listed_to_check() {
    let w = World::new();
    let plan = w.plan();
    let commands = ids(&plan["still_pointing"], "command");
    assert!(
        commands.contains(&"crontab -l | grep cyber".to_owned()),
        "{commands:?}"
    );
    assert!(commands
        .iter()
        .any(|c| c.starts_with("systemctl --user list-timers")));
}

#[test]
fn the_same_home_and_nested_homes_are_refused() {
    let w = World::new();
    let same = w.run_in(
        &w.target,
        &["home", "merge", w.target.to_str().unwrap(), "--dry-run"],
    );
    assert!(!same.status.success());
    assert!(String::from_utf8_lossy(&same.stderr).contains("target home itself"));
    let inside = w.target.join("nested");
    write_home(&inside, "x = 1\n");
    let out = w.run_in(
        &w.target,
        &["home", "merge", inside.to_str().unwrap(), "--dry-run"],
    );
    assert!(String::from_utf8_lossy(&out.stderr).contains("inside one another"));
    let outer = w.run_in(
        &inside,
        &["home", "merge", w.target.to_str().unwrap(), "--dry-run"],
    );
    assert!(String::from_utf8_lossy(&outer.stderr).contains("inside one another"));
}

#[test]
fn a_folder_with_no_config_is_not_a_home() {
    let w = World::new();
    fs::remove_file(w.source.join("config.toml")).unwrap();
    let said = w.refusal(&["--dry-run"]);
    assert!(said.contains("not a home"), "{said}");
    let missing = w.run_in(
        &w.target,
        &[
            "home",
            "merge",
            w.root.join("nowhere").to_str().unwrap(),
            "--dry-run",
        ],
    );
    assert!(String::from_utf8_lossy(&missing.stderr).contains("cannot read"));
}

#[test]
fn a_workspace_id_shared_by_two_paths_is_refused_naming_both() {
    let w = World::new();
    let clone = w.root.join("clone-ws");
    fs::create_dir_all(clone.join(".cyber")).unwrap();
    fs::copy(
        w.root.join("target-ws/.cyber/cyber.toml"),
        clone.join(".cyber/cyber.toml"),
    )
    .unwrap();
    fs::write(
        w.source.join("config.toml"),
        format!("workspace = \"{}\"\n", clone.display()),
    )
    .unwrap();
    let said = w.refusal(&["--dry-run"]);
    assert!(said.contains("share workspace_id"), "{said}");
    assert!(
        said.contains("target-ws") && said.contains("clone-ws"),
        "{said}"
    );
    let before = snapshot(&w.target);
    let _ = w.merge_args(&["--dry-run"]);
    assert_eq!(before, snapshot(&w.target));
}

#[test]
fn the_same_workspace_in_both_homes_is_not_a_clash() {
    let w = World::new();
    fs::write(
        w.source.join("config.toml"),
        format!("workspace = \"{}\"\n", w.root.join("target-ws").display()),
    )
    .unwrap();
    let plan = w.plan();
    assert!(plan["settings"]
        .as_array()
        .unwrap()
        .iter()
        .all(|s| s["action"] != "add"));
}

#[test]
fn a_source_home_format_newer_than_this_engine_is_refused() {
    let w = World::new();
    fs::write(w.source.join("format.json"), "{\"format\": 99}\n").unwrap();
    let said = w.refusal(&["--dry-run"]);
    assert!(said.contains("home format 99"), "{said}");
}

#[test]
fn an_older_index_schema_is_refused_with_the_step_to_take() {
    let w = World::new();
    let gone = w.root.join("gone.jsonl");
    sessions(&w.source, &[("s1", gone.as_path())]);
    let file = w.source.join("index.sqlite");
    let mut bytes = fs::read(&file).unwrap();
    bytes[60..64].copy_from_slice(&1u32.to_be_bytes());
    fs::write(&file, bytes).unwrap();
    let before = snapshot(&w.source);
    let said = w.refusal(&["--dry-run"]);
    assert!(
        said.contains("cyber ingest") && said.contains("CYBER_HOME="),
        "{said}"
    );
    assert_eq!(before, snapshot(&w.source));
}

#[test]
fn a_held_ingest_lock_on_the_target_is_refused() {
    let w = World::new();
    let lock = fs::File::create(w.target.join("ingest.lock")).unwrap();
    lock.try_lock().unwrap();
    let said = w.refusal(&["--dry-run"]);
    assert!(
        said.contains("ingest.lock") && said.contains("running"),
        "{said}"
    );
    lock.unlock().unwrap();
    assert!(w.merge_args(&["--dry-run"]).status.success());
}

#[test]
fn an_unreadable_lesson_in_the_source_is_listed_not_dropped() {
    let w = World::new();
    fs::create_dir_all(w.source.join("lessons")).unwrap();
    fs::write(w.source.join("lessons/broken.json"), "{not json").unwrap();
    let plan = w.plan();
    let items = ids(&plan["not_merged"], "item");
    assert!(
        items.contains(&"lessons/broken.json".to_owned()),
        "{items:?}"
    );
}

#[test]
fn the_plan_json_has_every_field_of_the_design() {
    let w = World::new();
    let plan = w.plan();
    for field in [
        "source",
        "target",
        "lessons_copied",
        "duplicates",
        "conflicts",
        "widened",
        "kept_log_lines",
        "guard_rules",
        "chips",
        "loadouts",
        "instincts",
        "settings",
        "sessions_copied",
        "not_merged",
        "still_pointing",
        "space",
    ] {
        assert!(plan.get(field).is_some(), "{field}: {plan}");
    }
    assert_eq!(plan["source"], w.source.display().to_string());
    assert_eq!(plan["target"], w.target.display().to_string());
    assert!(plan["space"]["needed"].as_u64().is_some());
}

fn on_terminal(w: &World, home: &Path, args: &[&str], typed: &str) -> (bool, String) {
    use std::os::fd::{AsRawFd as _, FromRawFd as _, OwnedFd};
    let (mut master, mut slave) = (0, 0);
    // SAFETY: openpty writes two descriptors into the integers it is given.
    let rc = unsafe {
        libc::openpty(
            &mut master,
            &mut slave,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    assert_eq!(rc, 0, "openpty failed");
    // SAFETY: openpty returned these descriptors and nothing else owns them.
    let (master, slave) = unsafe { (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave)) };
    // SAFETY: the buffer outlives the call and the descriptor is open.
    let written = unsafe { libc::write(master.as_raw_fd(), typed.as_ptr().cast(), typed.len()) };
    assert_eq!(written, typed.len() as isize);
    let mut child = {
        let mut cmd = Command::new(CYBER);
        cmd.env_clear()
            .env("HOME", &w.user)
            .env("CYBER_HOME", home)
            .env("PATH", "/usr/bin:/bin")
            .env("TZ", "UTC")
            .args(args)
            .current_dir(&w.root)
            .stdin(Stdio::from(slave.try_clone().unwrap()))
            .stdout(Stdio::from(slave.try_clone().unwrap()))
            .stderr(Stdio::from(slave.try_clone().unwrap()));
        cmd.spawn().unwrap()
    };
    drop(slave);
    let mut said = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        // SAFETY: the buffer is valid for its length and the descriptor is open.
        let n = unsafe { libc::read(master.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) };
        if n <= 0 {
            break;
        }
        said.extend_from_slice(&buf[..n as usize]);
    }
    let status = child.wait().unwrap();
    (
        status.success(),
        String::from_utf8_lossy(&said).replace('\r', ""),
    )
}

fn notes_workspace(w: &World, name: &str) -> PathBuf {
    let workspace = w.root.join(name);
    fs::create_dir_all(&workspace).unwrap();
    let scratch = w.root.join(format!("{name}-scratch-home"));
    let out = w.run_in(
        &scratch,
        &[
            "init",
            "--workspace",
            workspace.to_str().unwrap(),
            "--notes-dir",
            "brain",
            "--entry-note",
            "brain/START HERE.md",
        ],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    fs::write(
        workspace.join("brain/START HERE.md"),
        format!("# Start\n\nThe marker is {name}.\n"),
    )
    .unwrap();
    fs::canonicalize(workspace).unwrap()
}

static NEXT_SESSION: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

fn codex_start(w: &World, home: &Path, cwd: &Path) -> String {
    use std::io::Write as _;
    let codex = w.user.join(".codex");
    fs::create_dir_all(&codex).unwrap();
    fs::create_dir_all(w.user.join(".claude/projects")).unwrap();
    let cli = w.user.join("cli.jsonl");
    fs::write(
        &cli,
        json!({"type": "session_meta", "payload": {"cwd": cwd, "source": "cli"}}).to_string()
            + "\n",
    )
    .unwrap();
    let input = json!({
        "session_id": format!("s{}", NEXT_SESSION.fetch_add(1, std::sync::atomic::Ordering::Relaxed)),
        "cwd": cwd,
        "transcript_path": cli,
        "source": "startup",
    });
    let mut child = Command::new(CYBER)
        .env_clear()
        .env("HOME", &w.user)
        .env("CYBER_HOME", home)
        .env("CODEX_HOME", &codex)
        .env("XDG_CONFIG_HOME", w.user.join(".config"))
        .env("PATH", "/usr/bin:/bin")
        .env("TZ", "UTC")
        .args(["hook", "session-start", "--agent", "codex"])
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let printed = String::from_utf8_lossy(&out.stdout).into_owned();
    match serde_json::from_str::<Value>(printed.trim()) {
        Ok(v) => v
            .pointer("/hookSpecificOutput/additionalContext")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        Err(_) => printed,
    }
}

struct Projects {
    w: World,
    source_ws: PathBuf,
    web: PathBuf,
}

fn projects() -> Projects {
    let w = World::new();
    let target_ws = notes_workspace(&w, "alpha");
    let source_ws = notes_workspace(&w, "beta");
    write_home(
        &w.target,
        &format!("workspace = \"{}\"\n", target_ws.display()),
    );
    write_home(
        &w.source,
        &format!("workspace = \"{}\"\n", source_ws.display()),
    );
    person(&w.source, 1, "kept", PERSON_RULE);
    lesson(
        &w.source,
        2,
        "kept",
        NOTE_RULE,
        json!({"scope": "workspace", "target": note_target()}),
    );
    let note = source_ws.join("brain/Agent rules.md");
    fs::write(
        &note,
        format!(
            "# Agent rules\n\n- {NOTE_RULE} <!-- cyber:lesson L-{} -->\n",
            lesson_id(2)
        ),
    )
    .unwrap();
    let web = source_ws.join("acme/web");
    fs::create_dir_all(web.join(".git")).unwrap();
    fs::write(
        web.join(".git/config"),
        "[remote \"origin\"]\n\turl = https://github.com/acme/web\n",
    )
    .unwrap();
    Projects { w, source_ws, web }
}

#[test]
fn a_session_in_the_sources_repository_gets_its_rules_from_the_merged_home() {
    let Projects { w, source_ws, web } = projects();
    let before = codex_start(&w, &w.target, &web);
    assert!(
        !before.contains(NOTE_RULE) && !before.contains(PERSON_RULE),
        "{before}"
    );
    let (ok, said) = on_terminal(
        &w,
        &w.target,
        &["home", "merge", w.source.to_str().unwrap()],
        "y\n",
    );
    assert!(ok, "{said}");
    assert!(said.contains("Merged "), "{said}");
    assert!(said.contains("cyber home merge --undo"), "{said}");
    assert!(
        said.contains("Rules that now reach every session"),
        "{said}"
    );
    let after = codex_start(&w, &w.target, &web);
    assert!(after.contains(NOTE_RULE), "{after}");
    assert!(after.contains(PERSON_RULE), "{after}");
    let config = fs::read_to_string(w.target.join("config.toml")).unwrap();
    assert!(config.contains("[[workspaces]]"), "{config}");
    assert!(config.contains(source_ws.to_str().unwrap()), "{config}");
    let elsewhere = w.root.join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    let outside = codex_start(&w, &w.target, &elsewhere);
    assert!(
        outside.contains(PERSON_RULE) && !outside.contains(NOTE_RULE),
        "{outside}"
    );
}

#[test]
fn the_merge_prints_the_difference_from_an_earlier_dry_run_and_asks_before_writing() {
    let Projects { w, .. } = projects();
    let dry = w.merge_args(&["--dry-run", "--json"]);
    assert!(dry.status.success());
    let saved = w.root.join("dry-run.json");
    fs::write(&saved, &dry.stdout).unwrap();
    let source = w.source.to_str().unwrap();
    let against = saved.to_str().unwrap();
    let before = snapshot(&w.target);
    let (ok, said) = on_terminal(
        &w,
        &w.target,
        &["home", "merge", source, "--against", against],
        "n\n",
    );
    assert!(!ok, "{said}");
    assert!(said.contains("The same as that dry run."), "{said}");
    assert!(said.contains("Copy this home"), "{said}");
    assert!(said.contains("Merge now?"), "{said}");
    assert_eq!(before, snapshot(&w.target), "a no writes nothing");
    person(&w.source, 3, "pending", UNIQUE_RULE);
    let (ok, said) = on_terminal(
        &w,
        &w.target,
        &["home", "merge", source, "--against", against, "--yes"],
        "",
    );
    assert!(ok, "{said}");
    assert!(said.contains("Changed since that dry run"), "{said}");
    assert!(said.contains(&lesson_id(3)), "{said}");
    assert!(w
        .target
        .join("lessons")
        .join(format!("{}.json", lesson_id(3)))
        .exists());
}

#[test]
fn a_second_merge_has_nothing_to_do_and_says_so() {
    let Projects { w, .. } = projects();
    let source = w.source.to_str().unwrap();
    let (ok, said) = on_terminal(&w, &w.target, &["home", "merge", source, "--yes"], "");
    assert!(ok, "{said}");
    let before = snapshot(&w.target);
    let (ok, said) = on_terminal(&w, &w.target, &["home", "merge", source, "--yes"], "");
    assert!(ok, "{said}");
    assert!(said.contains("Nothing to merge"), "{said}");
    assert_eq!(before, snapshot(&w.target));
}

#[test]
fn a_lessons_scan_is_refused_while_the_home_lock_is_held() {
    let Projects { w, .. } = projects();
    fs::create_dir_all(&w.target).unwrap();
    let held = fs::File::create(w.target.join("home.lock")).unwrap();
    held.try_lock().unwrap();
    let out = w.run_in(&w.target, &["lessons", "scan", "--dry-run"]);
    assert!(!out.status.success());
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(said.contains("home.lock"), "{said}");
    drop(held);
}

fn without_merge_files(mut files: BTreeMap<String, Vec<u8>>) -> BTreeMap<String, Vec<u8>> {
    files.retain(|name, _| {
        !name.starts_with("home-merge")
            && !name.starts_with("logs")
            && !name.starts_with("cache")
            && !matches!(
                name.as_str(),
                "ingest.lock" | "home.lock" | "format.json" | "rollup.pending"
            )
    });
    files
}

fn keep_in_place(home: &Path, n: u32) {
    let path = home.join("lessons").join(format!("{}.json", lesson_id(n)));
    let mut record: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    record["status"] = json!("kept");
    record["kept"] = json!({
        "receipt": lesson_id(900 + n),
        "at": "2026-12-15T00:00:00Z",
        "edited": false,
    });
    fs::write(&path, record.to_string()).unwrap();
}

#[test]
fn an_undo_after_a_decision_changed_is_refused_and_force_puts_the_target_back() {
    let Projects { w, .. } = projects();
    person(&w.source, 3, "pending", UNIQUE_RULE);
    let source = w.source.to_str().unwrap();
    let before = without_merge_files(snapshot(&w.target));
    let source_before = snapshot(&w.source);
    let (ok, said) = on_terminal(&w, &w.target, &["home", "merge", source, "--yes"], "");
    assert!(ok, "{said}");
    assert!(w.target.join("format.json").exists());
    keep_in_place(&w.target, 3);
    let frozen = snapshot(&w.target);

    let (ok, said) = on_terminal(&w, &w.target, &["home", "merge", "--undo"], "y\n");
    assert!(!ok, "{said}");
    assert!(said.contains("Changed since the merge"), "{said}");
    assert!(
        said.contains(&format!("lessons/{}.json", lesson_id(3))),
        "{said}"
    );
    assert!(said.contains("--force"), "{said}");
    assert!(!said.contains("Undo now?"), "{said}");
    assert_eq!(frozen, snapshot(&w.target), "a refusal writes nothing");

    let (ok, said) = on_terminal(
        &w,
        &w.target,
        &["home", "merge", "--undo", "--force"],
        "n\n",
    );
    assert!(!ok, "{said}");
    assert!(said.contains("deleted"), "{said}");
    assert!(said.contains("Undo now?"), "{said}");
    assert_eq!(frozen, snapshot(&w.target), "a no writes nothing");

    let (ok, said) = on_terminal(
        &w,
        &w.target,
        &["home", "merge", "--undo", "--force"],
        "y\n",
    );
    assert!(ok, "{said}");
    assert!(said.contains("Undid merge-"), "{said}");
    assert!(!w
        .target
        .join("lessons")
        .join(format!("{}.json", lesson_id(3)))
        .exists());
    assert_eq!(before, without_merge_files(snapshot(&w.target)));
    assert!(w.target.join("format.json").exists(), "format.json stays");
    assert_eq!(source_before, snapshot(&w.source));

    let (ok, said) = on_terminal(&w, &w.target, &["home", "merge", "--undo", "--yes"], "");
    assert!(!ok, "{said}");
    assert!(said.contains("no merge to undo"), "{said}");
}

#[test]
fn an_undo_with_nothing_changed_asks_once_and_the_merge_can_be_run_again() {
    let Projects { w, web, .. } = projects();
    let source = w.source.to_str().unwrap();
    let before = without_merge_files(snapshot(&w.target));
    let (ok, said) = on_terminal(&w, &w.target, &["home", "merge", source, "--yes"], "");
    assert!(ok, "{said}");
    let merged = codex_start(&w, &w.target, &web);
    assert!(merged.contains(NOTE_RULE), "{merged}");
    let (ok, said) = on_terminal(&w, &w.target, &["home", "merge", "--undo"], "y\n");
    assert!(ok, "{said}");
    assert!(said.contains("Undo now?"), "{said}");
    assert!(said.contains("Put back"), "{said}");
    assert!(said.contains("Keep format.json"), "{said}");
    let undone = codex_start(&w, &w.target, &web);
    assert!(
        !undone.contains(NOTE_RULE) && !undone.contains(PERSON_RULE),
        "{undone}"
    );
    let after = without_merge_files(snapshot(&w.target));
    let changed: Vec<&String> = after
        .keys()
        .chain(before.keys())
        .filter(|k| {
            !k.starts_with("hook-state")
                && !k.starts_with("rules")
                && before.get(*k) != after.get(*k)
        })
        .collect();
    assert!(changed.is_empty(), "{changed:?}");
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let (ok, said) = on_terminal(&w, &w.target, &["home", "merge", source, "--yes"], "");
    assert!(ok, "{said}");
    assert!(said.contains("Merged "), "{said}");
}
