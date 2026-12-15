use std::collections::BTreeSet;
use std::fs;
use std::io::Write as _;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use cyber_core::index::Index;
use serde_json::{json, Value};
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};

const MARKERS: [&str; 12] = [
    "CLAUDECODE",
    "CLAUDE_CODE_ENTRYPOINT",
    "CODEX_SANDBOX",
    "CODEX_THREAD_ID",
    "OPENCODE",
    "OPENCODE_SESSION_ID",
    "AI_AGENT",
    "AGENT",
    "GEMINI_CLI",
    "CURSOR_AGENT",
    "COPILOT_CLI",
    "JUNIE_DATA",
];

const MODEL: &str = r###"#!/bin/sh
p=$(cat)
case "$p" in
*"## Proposed rule"*)
  printf '%s' '{"result":"{\"verdict\":\"confirm\",\"notes\":\"the same correction twice\",\"route_ok\":true}"}';;
*)
  printf '%s' '{"result":"[{\"n\":1,\"lesson\":true,\"title\":\"Use pnpm\",\"rule\":\"Use pnpm, never npm.\",\"scope\":\"machine\",\"note\":null,\"section\":null,\"route\":\"prose\",\"proposal\":null}]"}';;
esac
"###;

const LOGGING_MODEL: &str = r###"#!/bin/sh
p=$(cat)
case "$p" in
*"## Proposed rule"*)
  printf '%s' '{"result":"{\"verdict\":\"confirm\",\"notes\":\"the same correction twice\",\"route_ok\":true}"}';;
*)
  printf '%s' "$p" > "$HOME/.claude/draft-prompt.txt"
  printf '%s' '{"result":"[{\"n\":1,\"lesson\":true,\"title\":\"Use pnpm\",\"rule\":\"Use pnpm, never npm.\",\"scope\":\"machine\",\"note\":null,\"section\":null,\"route\":\"prose\",\"proposal\":null}]"}';;
esac
"###;

const LAUNCHCTL: &str = "#!/bin/sh\necho \"$@\" >> \"$HOME/launchctl.log\"\nexit 0\n";

const PNPM: &str = "no, use pnpm here, never npm";

struct Rig {
    _dir: tempfile::TempDir,
    base: PathBuf,
}

struct Run {
    code: Option<i32>,
    lines: Vec<Value>,
    stdout: String,
    stderr: String,
}

impl Run {
    fn last(&self) -> &Value {
        self.lines
            .last()
            .unwrap_or_else(|| panic!("no output: {}", self.stderr))
    }

    fn event(&self, name: &str) -> Option<&Value> {
        self.lines.iter().find(|l| l["event"] == name)
    }

    fn events(&self) -> Vec<&str> {
        self.lines
            .iter()
            .map(|l| l["event"].as_str().unwrap_or("?"))
            .collect()
    }
}

fn executable(path: &Path, text: &str) {
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

impl Rig {
    fn new() -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let base = fs::canonicalize(dir.path()).unwrap();
        fs::create_dir_all(base.join("bin")).unwrap();
        executable(&base.join("bin/claude"), MODEL);
        executable(&base.join("bin/launchctl"), LAUNCHCTL);
        let rig = Rig { _dir: dir, base };
        rig.session(".claude", "r1", 1, PNPM);
        rig.session(".claude", "r2", 2, PNPM);
        rig.session(
            ".claude-work",
            "w1",
            3,
            "stop adding comments to the code please",
        );
        rig
    }

    fn home(&self) -> PathBuf {
        self.base.join("home")
    }

    fn cyber_home(&self) -> PathBuf {
        self.base.join("cyber")
    }

    fn profile(&self, name: &str) -> PathBuf {
        self.home().join(name).join("projects")
    }

    fn session(&self, profile: &str, id: &str, age_days: i64, said: &str) {
        self.session_in(profile, id, age_days, said, "/work/example");
    }

    fn session_in(&self, profile: &str, id: &str, age_days: i64, said: &str, cwd: &str) {
        let dir = self.profile(profile).join("-work-example");
        fs::create_dir_all(&dir).unwrap();
        let start = OffsetDateTime::now_utc() - Duration::days(age_days);
        let turns = [
            (
                "user",
                "Please set up the project dependencies for this repository",
            ),
            ("assistant", "Installing everything with npm install now"),
            ("user", said),
            ("assistant", "Understood, switching approach"),
        ];
        let mut text = String::new();
        let mut last = start;
        for (n, (role, body)) in turns.iter().enumerate() {
            last = start + Duration::seconds(n as i64 * 5);
            let content = if *role == "user" {
                json!(body)
            } else {
                json!([{"type": "text", "text": body}])
            };
            let line = json!({
                "type": role,
                "sessionId": id,
                "cwd": cwd,
                "timestamp": last.format(&Rfc3339).unwrap(),
                "message": {"role": role, "content": content},
            });
            text.push_str(&line.to_string());
            text.push('\n');
        }
        let path = dir.join(format!("{id}.jsonl"));
        fs::write(&path, text).unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(last.into())
            .unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_cyber"));
        let path = format!("{}:/usr/bin:/bin", self.base.join("bin").display());
        cmd.args(args)
            .current_dir(&self.base)
            .env("HOME", self.home())
            .env("CYBER_HOME", self.cyber_home())
            .env("CODEX_HOME", self.base.join("codex"))
            .env("XDG_CONFIG_HOME", self.base.join("xdg/config"))
            .env("XDG_DATA_HOME", self.base.join("xdg/data"))
            .env("PATH", path)
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("RUST_LOG");
        for marker in MARKERS {
            cmd.env_remove(marker);
        }
        cmd
    }

    fn run(&self, args: &[&str], stdin: &str) -> Run {
        let mut child = self
            .command(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = child.stdin.take().unwrap();
        let _ = input.write_all(stdin.as_bytes());
        drop(input);
        let out = child.wait_with_output().unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        let lines = stdout
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect();
        Run {
            code: out.status.code(),
            lines,
            stdout,
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    }

    fn json(&self, args: &[&str]) -> Run {
        let run = self.run(args, "");
        for line in run.stdout.lines() {
            assert!(
                serde_json::from_str::<Value>(line).is_ok(),
                "{args:?} printed a line that is not JSON: {line}"
            );
        }
        run
    }

    fn folders(&self) -> Vec<String> {
        let detect = self.json(&["onboard", "detect"]);
        detect.event("detect").unwrap()["agents"][0]["dirs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["path"].as_str().unwrap().to_owned())
            .collect()
    }

    fn read_all(&self) -> Run {
        let all = json!({ "confirm": self.folders() }).to_string();
        let run = self.run(&["onboard", "read"], &format!("{all}\n"));
        assert_eq!(run.code, Some(0), "{}", run.stdout);
        run
    }

    fn sessions(&self) -> BTreeSet<String> {
        match Index::open_read_only(&self.cyber_home()) {
            Ok(index) => index.session_hashes().unwrap().into_keys().collect(),
            Err(_) => BTreeSet::new(),
        }
    }

    fn drafted(&self) -> String {
        self.read_all();
        let run = self.json(&["onboard", "draft", "--calls", "2"]);
        assert_eq!(run.code, Some(0), "{}", run.stdout);
        let queue = self.json(&["onboard", "keep", "--list"]);
        queue.event("queue").unwrap()["waiting"][0]["id"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    fn state(&self) -> Value {
        self.json(&["onboard", "status"])
            .event("status")
            .unwrap()
            .clone()
    }

    fn state_file(&self) -> Value {
        let text = std::fs::read_to_string(self.cyber_home().join("onboard-state.json")).unwrap();
        serde_json::from_str(&text).unwrap()
    }

    fn refused_usage(&self, args: &[&str]) {
        let run = self.run(args, "");
        assert_eq!(run.code, Some(2), "{args:?}: {}", run.stdout);
        assert_eq!(run.events(), ["error"], "{args:?}: {}", run.stdout);
        assert!(
            !run.last()["message"].as_str().unwrap().is_empty(),
            "{args:?}"
        );
        assert!(!run.stderr.is_empty(), "{args:?}");
    }

    fn seed_secrets(&self) -> Vec<String> {
        let aws = ["AKIA", "ABCDEFGHIJKLMNOP"].concat();
        let github = ["ghp_", &"a1B2c3D4e5".repeat(4)].concat();
        let email = "fake.person@example.org";
        self.session(
            ".claude",
            "s1",
            4,
            &format!("no, use pnpm here. My key is {aws} and write to {email}"),
        );
        self.session(
            ".claude-work",
            "s2",
            5,
            &format!("no, never npm. Token {github} and cc {email} and {email}"),
        );
        vec![aws, github, email.to_owned()]
    }

    fn checkout(&self, name: &str, remote: Option<&str>) -> String {
        let dir = self.base.join("checkouts").join(name);
        fs::create_dir_all(dir.join("src")).unwrap();
        if let Some(url) = remote {
            fs::create_dir_all(dir.join(".git")).unwrap();
            fs::write(
                dir.join(".git/config"),
                format!("[remote \"origin\"]\n\turl = {url}\n"),
            )
            .unwrap();
        } else if name != "notes" {
            fs::create_dir_all(dir.join(".git")).unwrap();
        }
        dir.to_string_lossy().into_owned()
    }

    fn seed_repositories(&self) {
        let remote = "https://github.com/zebra-corp/ledger-core.git";
        let api = self.checkout("ledger-core", Some(remote));
        let clone = self.checkout("ledger-core-second", Some(remote));
        let site = self.checkout("quokka-site", None);
        let notes = self.checkout("notes", None);
        self.session_in(".claude", "p1", 4, PNPM, &api);
        self.session_in(".claude", "p2", 5, PNPM, &format!("{api}/src"));
        self.session_in(".claude-work", "p3", 6, PNPM, &clone);
        self.session_in(".claude-work", "p4", 7, PNPM, &site);
        self.session_in(".claude", "p5", 8, PNPM, &notes);
    }

    fn counts(run: &Run) -> Vec<&Value> {
        run.lines.iter().filter(|l| l["event"] == "count").collect()
    }

    fn repositories(&self, run: &Run) -> Value {
        Rig::counts(run).last().unwrap()["repositories"].clone()
    }

    fn removed(&self, run: &Run) -> Value {
        run.lines
            .iter()
            .rev()
            .find(|l| l["event"] == "count")
            .unwrap()["removed"]
            .clone()
    }

    fn keep_rules(&self, count: usize) {
        let dir = self.cyber_home().join("lessons");
        fs::create_dir_all(&dir).unwrap();
        for n in 0..count {
            let id = format!("01JF00000000000000000000{:02}", 60 + n);
            let rule = format!("Rule number {n}: use pnpm, never npm.");
            let record = json!({
                "protocol": "CYBER_V1",
                "id": id,
                "kind": "correction",
                "key": id,
                "terms": ["rule"],
                "title": rule,
                "rule": rule,
                "evidence": [],
                "seen": {"sessions": 3, "profiles": [], "first": "2026-11-01T00:00:00Z",
                    "last": "2026-11-05T00:00:00Z"},
                "status": "kept",
                "created": "2026-11-01T00:00:00Z",
                "updated": "2026-11-02T00:00:00Z",
                "scope": "machine",
            });
            fs::write(dir.join(format!("{id}.json")), record.to_string()).unwrap();
        }
    }

    fn start_a_session(&self, profile: &str) {
        let settings = fs::read_to_string(self.home().join(profile).join("settings.json")).unwrap();
        let settings: Value = serde_json::from_str(&settings).unwrap();
        let command = settings["hooks"]["SessionStart"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap()
            .to_owned();
        let args: Vec<&str> = command
            .split_once(" hook ")
            .map(|(_, rest)| rest.split_whitespace().collect())
            .unwrap();
        self.start_with(profile, &args);
    }

    fn start_with(&self, profile: &str, args: &[&str]) {
        let transcript = self.profile(profile).join("-work-example/r1.jsonl");
        let input = json!({
            "session_id": format!("live-{profile}"),
            "transcript_path": transcript,
            "cwd": self.base,
            "hook_event_name": "SessionStart",
            "source": "startup",
        });
        let mut full = vec!["hook"];
        full.extend(args);
        let run = self.run(&full, &input.to_string());
        assert_eq!(run.code, Some(0), "{}", run.stderr);
        assert!(run.stdout.contains("Rule number 0"), "{}", run.stdout);
    }

    fn settings(&self, profile: &str) -> bool {
        self.home().join(profile).join("settings.json").exists()
    }
}

#[test]
fn status_and_detect_print_json_and_write_nothing() {
    let rig = Rig::new();
    let status = rig.json(&["onboard", "status"]);
    assert_eq!(status.code, Some(0));
    assert_eq!(status.events(), ["status", "end"]);
    let line = status.event("status").unwrap();
    assert_eq!(line["state"], "not_started");
    assert_eq!(line["resume_at"], "install");
    assert_eq!(line["set_up"], false);
    assert_eq!(line["declined"], json!([]));
    assert_eq!(line["engine"]["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(line["engine"]["contract"], 9);
    assert_eq!(line["hooks_seen"], json!([]));

    let detect = rig.json(&["onboard", "detect"]);
    assert_eq!(detect.code, Some(0));
    assert_eq!(detect.events(), ["detect", "end"]);
    let line = detect.event("detect").unwrap();
    assert_eq!(line["sessions"], 3);
    assert_eq!(line["agents"][0]["tool"], "claude-code");
    assert_eq!(line["agents"][0]["dirs"].as_array().unwrap().len(), 2);
    assert!(line["oldest"].is_string() && line["newest"].is_string());
    assert!(line["index"]
        .as_str()
        .unwrap()
        .ends_with("cyber/index.sqlite"));
    assert_eq!(detect.last()["event"], "end");
    assert!(!rig.cyber_home().exists());
    assert!(!rig.home().join("launchctl.log").exists());
}

#[test]
fn a_confirm_on_stdin_leaves_out_the_unticked_folder() {
    let rig = Rig::new();
    let folders = rig.folders();
    let kept = rig.profile(".claude").display().to_string();
    let left = rig.profile(".claude-work").display().to_string();
    assert!(folders.contains(&kept) && folders.contains(&left));

    let run = rig.run(
        &["onboard", "read"],
        &format!("{}\n", json!({ "confirm": [kept] })),
    );
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert!(run.event("count").is_some(), "{:?}", run.events());
    let confirmed = run.event("confirmed").unwrap();
    assert_eq!(confirmed["excluded"], json!([left]));
    assert!(run.event("thirty_days").is_some());
    let end = run.last();
    assert_eq!(end["event"], "end");
    assert_eq!(end["outcome"], "committed");
    assert_eq!(end["excluded"], json!([left]));
    assert_eq!(
        rig.sessions(),
        BTreeSet::from(["r1".to_owned(), "r2".to_owned()])
    );
    let config = fs::read_to_string(rig.cyber_home().join("config.toml")).unwrap();
    assert!(config.contains(&left), "{config}");
    assert!(!rig.cyber_home().join("onboard-scratch").exists());
    let state = rig.state();
    assert_eq!(state["state"], "in_progress");
    assert_eq!(state["step"], "index");
    let detect = rig.json(&["onboard", "detect"]);
    assert_eq!(detect.event("detect").unwrap()["sessions"], 2);
}

#[test]
fn an_abandon_leaves_no_scratch_index_or_config() {
    let rig = Rig::new();
    let run = rig.run(&["onboard", "read"], "{\"abandon\": true}\n");
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert_eq!(run.last()["event"], "end");
    assert_eq!(run.last()["outcome"], "abandoned");
    assert!(run.event("confirmed").is_none());
    let home = rig.cyber_home();
    assert!(!home.join("onboard-scratch").exists());
    assert!(!home.join("index.sqlite").exists());
    assert!(!home.join("config.toml").exists());
    let state = rig.state();
    assert_eq!(state["state"], "skipped");
    assert_eq!(state["step"], "detect");
}

#[test]
fn closing_stdin_without_a_choice_abandons_the_read() {
    let rig = Rig::new();
    let run = rig.run(&["onboard", "read"], "");
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert_eq!(run.last()["outcome"], "abandoned");
    assert!(!rig.cyber_home().join("onboard-scratch").exists());
    assert!(!rig.cyber_home().join("index.sqlite").exists());
}

#[test]
fn read_with_no_history_is_an_error_naming_the_folders_it_looked_in() {
    let rig = Rig::new();
    fs::remove_dir_all(rig.home().join(".claude")).unwrap();
    fs::remove_dir_all(rig.home().join(".claude-work")).unwrap();
    let detect = rig.json(&["onboard", "detect"]);
    assert_eq!(detect.event("detect").unwrap()["agents"], json!([]));
    assert!(!detect.event("detect").unwrap()["looked_in"]
        .as_array()
        .unwrap()
        .is_empty());
    let run = rig.json(&["onboard", "read"]);
    assert_eq!(run.code, Some(1));
    assert_eq!(run.events(), ["error"]);
    assert!(run.last()["message"]
        .as_str()
        .unwrap()
        .contains("no agent history found"));
    assert!(!rig.cyber_home().exists());
}

#[test]
fn a_stdin_line_that_is_not_a_choice_is_ignored_and_said_so() {
    let rig = Rig::new();
    let mut stdin = String::from("not json\n");
    stdin.push_str(&json!({ "confirm": ["/nowhere"] }).to_string());
    stdin.push('\n');
    stdin.push_str(&json!({ "confirm": rig.folders() }).to_string());
    stdin.push('\n');
    let run = rig.run(&["onboard", "read"], &stdin);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    let ignored: Vec<&Value> = run
        .lines
        .iter()
        .filter(|l| l["event"] == "ignored")
        .collect();
    assert_eq!(ignored.len(), 2, "{:?}", run.events());
    assert!(ignored[1]["reason"].as_str().unwrap().contains("/nowhere"));
    assert_eq!(run.last()["outcome"], "committed");
    assert_eq!(rig.sessions().len(), 3);
}

fn files_under(root: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    fn walk(dir: &Path, out: &mut std::collections::BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                walk(&path, out);
            } else if !name.ends_with("-wal") && !name.ends_with("-shm") {
                out.insert(path.clone(), fs::read(&path).unwrap());
            }
        }
    }
    let mut out = std::collections::BTreeMap::new();
    walk(root, &mut out);
    out
}

#[test]
fn draft_estimate_leaves_the_home_exactly_as_it_was() {
    let rig = Rig::new();
    rig.read_all();
    fs::write(rig.cyber_home().join("rollup.pending"), "").unwrap();
    let before = files_under(&rig.cyber_home());
    let estimate = rig.json(&["onboard", "draft", "--estimate"]);
    assert_eq!(estimate.code, Some(0));
    assert_eq!(files_under(&rig.cyber_home()), before);
}

#[test]
fn draft_estimate_names_the_runner_the_lessons_role_runs() {
    let rig = Rig::new();
    rig.read_all();
    let config = rig.cyber_home().join("config.toml");
    let mut text = fs::read_to_string(&config).unwrap();
    text.push_str(
        "\n[runners.only]\npreset = \"command\"\nargv = [\"claude\", \"--print\", \"{system_prompt}\"]\nreply = \"stdout\"\ndata_domain = \"local\"\n",
    );
    fs::write(&config, &text).unwrap();
    let estimate = rig.json(&["onboard", "draft", "--estimate"]);
    assert_eq!(estimate.code, Some(0), "{}", estimate.stdout);
    let line = estimate.event("estimate").unwrap();
    assert_eq!(
        line["command"],
        json!(["claude", "--print", "{system_prompt}"])
    );
    assert_eq!(line["model"]["looked_for"], json!(["claude"]));
}

#[test]
fn each_groups_evidence_is_what_the_model_receives_in_its_draft_call() {
    let rig = Rig::new();
    rig.read_all();
    executable(&rig.base.join("bin/claude"), LOGGING_MODEL);
    let estimate = rig.json(&["onboard", "draft", "--estimate"]);
    assert_eq!(estimate.code, Some(0), "{}", estimate.stdout);
    let groups = estimate.event("estimate").unwrap()["groups"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(groups.len(), 1);
    let run = rig.json(&["onboard", "draft", "--calls", "2"]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    let prompt = fs::read_to_string(rig.home().join(".claude/draft-prompt.txt")).unwrap();
    let start =
        prompt.find("<<<UNTRUSTED lessons>>>\n").unwrap() + "<<<UNTRUSTED lessons>>>\n".len();
    let end = prompt.find("<<<END lessons>>>").unwrap();
    let sent: Vec<Value> = prompt[start..end]
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(sent.len(), groups.len());
    for (group, item) in groups.iter().zip(&sent) {
        assert_eq!(&group["evidence"], item);
    }
    let first = &groups[0]["evidence"]["evidence"][0];
    assert!(first["quote"].as_str().unwrap().contains("pnpm"));
    assert_eq!(
        first["action"],
        "agent: Installing everything with npm install now"
    );
    assert_eq!(first["project"], "example");
}

#[test]
fn a_reviewer_override_shows_in_the_estimates_review_command() {
    let rig = Rig::new();
    rig.read_all();
    let config = rig.cyber_home().join("config.toml");
    let text = fs::read_to_string(&config).unwrap();
    fs::write(
        &config,
        format!("reviewer_command_override = [\"other-reviewer\", \"--print\"]\n{text}"),
    )
    .unwrap();
    let estimate = rig.json(&["onboard", "draft", "--estimate"]);
    assert_eq!(estimate.code, Some(0), "{}", estimate.stdout);
    let line = estimate.event("estimate").unwrap();
    assert_eq!(
        line["commands"]["review"],
        json!(["other-reviewer", "--print"])
    );
    assert_eq!(line["commands"]["draft"][0], "claude");
    assert_eq!(line["command"], line["commands"]["draft"]);
}

#[test]
fn a_planted_secret_is_not_in_the_estimate() {
    let rig = Rig::new();
    rig.session(
        ".claude",
        "r9",
        1,
        &format!("{PNPM}, my key is AKIAFAKEFAKEFAKE0000"),
    );
    rig.read_all();
    let estimate = rig.json(&["onboard", "draft", "--estimate"]);
    assert_eq!(estimate.code, Some(0), "{}", estimate.stdout);
    assert!(estimate.stdout.contains("pnpm"));
    assert!(
        !estimate.stdout.contains("AKIAFAKEFAKEFAKE0000"),
        "{}",
        estimate.stdout
    );
}

#[test]
fn draft_refuses_a_wrong_calls_and_streams_with_the_fake_model() {
    let rig = Rig::new();
    rig.read_all();

    let estimate = rig.json(&["onboard", "draft", "--estimate"]);
    assert_eq!(estimate.code, Some(0));
    assert_eq!(estimate.events(), ["estimate", "end"]);
    let line = estimate.event("estimate").unwrap();
    assert_eq!(line["calls"], 2);
    assert_eq!(line["groups"].as_array().unwrap().len(), 1);
    assert_eq!(line["groups"][0]["sessions"], 2);
    assert_eq!(line["model"]["found"], true);
    assert_eq!(line["command"][0], "claude");
    assert_eq!(line["commands"]["draft"], line["command"]);
    assert_eq!(line["commands"]["review"][0], "claude");

    for wrong in ["1", "3", "0"] {
        let refused = rig.json(&["onboard", "draft", "--calls", wrong]);
        assert_eq!(refused.code, Some(1), "{wrong}");
        assert_eq!(refused.events(), ["error"], "{wrong}");
        assert!(
            refused.last()["message"]
                .as_str()
                .unwrap()
                .contains("the estimate is 2 model calls"),
            "{}",
            refused.stdout
        );
    }
    assert_eq!(rig.state()["step"], "index");
    assert!(rig
        .json(&["onboard", "keep", "--list"])
        .event("queue")
        .unwrap()["waiting"]
        .as_array()
        .unwrap()
        .is_empty());

    let run = rig.json(&["onboard", "draft", "--calls", "2"]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert_eq!(run.events(), ["drafted", "verdict", "end"]);
    let drafted = run.event("drafted").unwrap();
    assert_eq!(drafted["title"], "Use pnpm");
    assert_eq!(drafted["rule"], "Use pnpm, never npm.");
    let verdict = run.event("verdict").unwrap();
    assert_eq!(verdict["confirmed"], true);
    assert_eq!(verdict["reason"], "the same correction twice");
    let end = run.last();
    assert_eq!(end["confirmed"], 1);
    assert_eq!(end["rejected"], 0);
    assert_eq!(end["calls"], 2);
    assert_eq!(end["failed"], false);
    assert_eq!(end["stopped"], false);
    assert_eq!(rig.state()["step"], "keep");
}

#[test]
fn a_failing_model_ends_the_draft_with_an_end_line_and_a_non_zero_exit() {
    let rig = Rig::new();
    rig.read_all();
    executable(
        &rig.base.join("bin/claude"),
        "#!/bin/sh\ncat > /dev/null\necho model offline >&2\nexit 3\n",
    );
    let run = rig.json(&["onboard", "draft", "--calls", "2"]);
    assert_eq!(run.code, Some(1), "{}", run.stdout);
    assert_eq!(run.events(), ["failed", "end"]);
    assert_eq!(run.last()["failed"], true);
    assert_eq!(rig.state()["step"], "draft");
}

#[test]
fn a_missing_model_is_reported_in_the_estimate_and_refuses_the_draft() {
    let rig = Rig::new();
    rig.read_all();
    fs::remove_file(rig.base.join("bin/claude")).unwrap();
    let estimate = rig.json(&["onboard", "draft", "--estimate"]);
    let model = &estimate.event("estimate").unwrap()["model"];
    assert_eq!(model["found"], false);
    assert_eq!(model["looked_for"], json!(["claude"]));
    let run = rig.json(&["onboard", "draft", "--calls", "2"]);
    assert_eq!(run.code, Some(1));
    assert!(run.last()["message"]
        .as_str()
        .unwrap()
        .contains("no model CLI found"));
}

#[test]
fn keep_edit_records_the_person_s_words_and_moves_on_to_deliver() {
    let rig = Rig::new();
    let id = rig.drafted();
    let queue = rig.json(&["onboard", "keep", "--list"]);
    let waiting = &queue.event("queue").unwrap()["waiting"];
    assert_eq!(waiting.as_array().unwrap().len(), 1);
    assert_eq!(waiting[0]["title"], "Use pnpm");
    assert_eq!(waiting[0]["sessions"], 2);
    assert!(!waiting[0]["evidence"].as_array().unwrap().is_empty());
    assert_eq!(queue.last()["waiting"], 1);

    let run = rig.json(&[
        "onboard",
        "keep",
        &id,
        "--edit",
        "Use pnpm always",
        "Always use pnpm.",
    ]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert_eq!(run.events(), ["decided", "end"]);
    let decided = run.event("decided").unwrap();
    assert_eq!(decided["kept"], true);
    assert_eq!(decided["edited"], true);
    assert_eq!(decided["waiting"], 0);
    assert_eq!(rig.state()["step"], "deliver");

    let preview = rig.json(&["onboard", "preview"]);
    assert_eq!(preview.code, Some(0));
    assert_eq!(preview.events(), ["preview", "end"]);
    let text = preview.event("preview").unwrap()["text"].as_str().unwrap();
    assert!(text.contains("Always use pnpm."), "{text}");
    assert_eq!(preview.last()["rules"], 1);
}

impl Rig {
    fn remember_in(&self, lesson: &str, source: &str, file: &str, line: u32, on: bool) {
        let record = |path: PathBuf| -> Value {
            serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
        };
        let group = record(self.cyber_home().join(format!("lessons/{lesson}.json")))["group"]
            .as_str()
            .unwrap()
            .to_owned();
        let path = self.cyber_home().join("groups.json");
        let mut store = record(path.clone());
        let found = store["groups"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|g| g["id"] == group.as_str())
            .unwrap();
        found["members"].as_array_mut().unwrap().push(json!({
            "at": "2026-11-01T00:00:00Z",
            "quote": "Use pnpm in every repository, never npm.",
            "source": "memory",
            "memory": {"source": source, "file": file, "line": line},
            "matched": "new",
        }));
        fs::write(path, store.to_string()).unwrap();
        if on {
            let config = self.cyber_home().join("config.toml");
            let text = fs::read_to_string(&config).unwrap();
            fs::write(config, format!("memory_sources = [\"{source}\"]\n{text}")).unwrap();
        }
    }
}

#[test]
fn keep_list_marks_nothing_already_in_with_memory_sources_off() {
    let rig = Rig::new();
    let id = rig.drafted();
    let queue = rig.json(&["onboard", "keep", "--list"]);
    assert_eq!(
        queue.event("queue").unwrap()["waiting"][0]["already_in"],
        json!([])
    );

    rig.remember_in(&id, "claude-code:default/CLAUDE.md", "CLAUDE.md", 7, false);
    let queue = rig.json(&["onboard", "keep", "--list"]);
    assert_eq!(
        queue.event("queue").unwrap()["waiting"][0]["already_in"],
        json!([])
    );
}

#[test]
fn keep_list_names_the_user_level_file_a_draft_is_already_in() {
    let rig = Rig::new();
    let id = rig.drafted();
    rig.remember_in(&id, "claude-code:default/CLAUDE.md", "CLAUDE.md", 7, true);
    let queue = rig.json(&["onboard", "keep", "--list"]);
    assert_eq!(queue.code, Some(0), "{}", queue.stdout);
    assert_eq!(
        queue.event("queue").unwrap()["waiting"][0]["already_in"],
        json!([{"file": "CLAUDE.md", "line": 7}])
    );
    assert_eq!(queue.last()["waiting"], 1);
}

#[test]
fn keep_list_never_names_a_project_file() {
    let rig = Rig::new();
    let id = rig.drafted();
    let project = rig.base.join("work/example");
    fs::create_dir_all(&project).unwrap();
    fs::write(
        project.join("CLAUDE.md"),
        "- Use pnpm in every repository, never npm.\n",
    )
    .unwrap();
    let source = format!("project:{}/CLAUDE.md", project.display());
    rig.remember_in(&id, &source, "CLAUDE.md", 1, true);
    let queue = rig.json(&["onboard", "keep", "--list"]);
    assert_eq!(queue.code, Some(0), "{}", queue.stdout);
    assert_eq!(
        queue.event("queue").unwrap()["waiting"][0]["already_in"],
        json!([])
    );
}

#[test]
fn keep_dismiss_and_keep_decide_one_rule_each() {
    let rig = Rig::new();
    let id = rig.drafted();
    let run = rig.json(&["onboard", "keep", &id, "--dismiss"]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert_eq!(run.event("decided").unwrap()["kept"], false);
    assert_eq!(run.last()["waiting"], 0);
    assert_eq!(rig.state()["step"], "deliver");
    let preview = rig.json(&["onboard", "preview"]);
    assert_eq!(preview.last()["rules"], 0);

    let rig = Rig::new();
    let id = rig.drafted();
    let run = rig.json(&["onboard", "keep", &id, "--keep"]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    let decided = run.event("decided").unwrap();
    assert_eq!(decided["kept"], true);
    assert_eq!(decided["edited"], false);
}

#[test]
fn keep_leave_goes_on_with_the_rules_still_waiting() {
    let rig = Rig::new();
    rig.drafted();
    let run = rig.json(&["onboard", "keep", "--leave"]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert_eq!(run.events(), ["end"]);
    assert_eq!(run.last()["waiting"], 1);
    assert_eq!(rig.state()["step"], "deliver");
    let queue = rig.json(&["onboard", "keep", "--list"]);
    assert_eq!(queue.last()["waiting"], 1);
}

#[test]
fn keep_skip_drafting_goes_on_and_records_that_drafting_was_skipped() {
    let rig = Rig::new();
    let run = rig.json(&["onboard", "keep", "--skip-drafting"]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert_eq!(run.events(), ["end"]);
    assert_eq!(rig.state()["step"], "deliver");
    assert_eq!(rig.state_file()["drafting_skipped"], true);
    let leave = rig.json(&["onboard", "keep", "--leave"]);
    assert_eq!(leave.code, Some(0), "{}", leave.stdout);
    assert_eq!(rig.state_file()["drafting_skipped"], true);
    rig.refused_usage(&["onboard", "keep", "--leave", "--skip-drafting"]);
}

#[test]
fn keep_with_a_bad_id_or_no_action_is_an_error() {
    let rig = Rig::new();
    let run = rig.json(&["onboard", "keep", "nope", "--keep"]);
    assert_eq!(run.code, Some(1));
    assert_eq!(run.events(), ["error"]);
    assert!(run.last()["message"]
        .as_str()
        .unwrap()
        .contains("not a rule id"));
    let run = rig.json(&["onboard", "keep", "01JF0000000000000000000099", "--keep"]);
    assert_eq!(run.code, Some(1));
    assert_eq!(run.events(), ["error"]);
    rig.refused_usage(&["onboard", "keep", "01JF0000000000000000000099"]);
    rig.refused_usage(&[
        "onboard",
        "keep",
        "--list",
        "--keep",
        "01JF0000000000000000000099",
    ]);
}

#[test]
fn deliver_plan_writes_nothing_and_none_records_every_agent_as_declined() {
    let rig = Rig::new();
    rig.read_all();
    let plan = rig.json(&["onboard", "deliver", "--plan"]);
    assert_eq!(plan.code, Some(0), "{}", plan.stdout);
    assert_eq!(plan.events(), ["plan", "end"]);
    let agents = plan.event("plan").unwrap()["agents"].as_array().unwrap();
    assert_eq!(agents.len(), 1);
    assert_eq!(agents[0]["agent"], "claude-code");
    assert_eq!(agents[0]["default"], true);
    assert_eq!(agents[0]["files"].as_array().unwrap().len(), 2);
    assert!(!rig.settings(".claude") && !rig.settings(".claude-work"));

    let none = rig.json(&["onboard", "deliver", "--none"]);
    assert_eq!(none.code, Some(0), "{}", none.stdout);
    assert_eq!(none.events(), ["delivered", "end"]);
    let delivered = none.event("delivered").unwrap();
    assert_eq!(delivered["chosen"], json!([]));
    assert_eq!(delivered["declined"], json!(["claude-code"]));
    assert!(!rig.settings(".claude") && !rig.settings(".claude-work"));
    let state = rig.state();
    assert_eq!(state["declined"], json!(["claude-code"]));
    assert_eq!(state["step"], "schedule");
}

#[test]
fn deliver_agent_installs_the_hooks_in_the_profiles_detect_kept_only() {
    let rig = Rig::new();
    let kept = rig.profile(".claude").display().to_string();
    let run = rig.run(
        &["onboard", "read"],
        &format!("{}\n", json!({ "confirm": [kept] })),
    );
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    let run = rig.json(&["onboard", "deliver", "--agent", "claude-code"]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    let delivered = run.event("delivered").unwrap();
    assert_eq!(delivered["chosen"], json!(["claude-code"]));
    assert_eq!(delivered["declined"], json!([]));
    assert!(rig.settings(".claude"));
    assert!(!rig.settings(".claude-work"));
    assert_eq!(rig.state()["step"], "schedule");
}

fn hook_entries(text: &str) -> Value {
    serde_json::from_str::<Value>(text).unwrap()["hooks"].clone()
}

#[test]
fn deliver_plan_lines_equal_what_deliver_writes_and_removes_lists_what_it_takes_out() {
    let rig = Rig::new();
    let user_level =
        json!({"type": "command", "command": "/old/cyber hook session-start --rules-only"});
    let work = rig.home().join(".claude-work/settings.json");
    fs::create_dir_all(work.parent().unwrap()).unwrap();
    fs::write(
        &work,
        json!({"hooks": {"SessionStart": [{"hooks": [user_level.clone()]}]}}).to_string(),
    )
    .unwrap();
    rig.read_all();
    let before = fs::read(&work).unwrap();
    let plan = rig.json(&["onboard", "deliver", "--plan"]);
    assert_eq!(plan.code, Some(0), "{}", plan.stdout);
    assert_eq!(fs::read(&work).unwrap(), before);
    assert!(!rig.settings(".claude"));
    let files = plan.event("plan").unwrap()["agents"][0]["files"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(files.len(), 2);
    let run = rig.json(&["onboard", "deliver", "--agent", "claude-code"]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    for file in &files {
        let path = PathBuf::from(file["file"].as_str().unwrap());
        let written: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(
            hook_entries(file["lines"].as_str().unwrap()),
            written["hooks"],
            "{}",
            path.display()
        );
        if path == work {
            assert_eq!(file["change"], "replace");
            assert_eq!(
                hook_entries(file["removes"].as_str().unwrap()),
                json!({"SessionStart": [user_level]})
            );
            assert!(!fs::read_to_string(&path).unwrap().contains("--rules-only"));
        } else {
            assert_eq!(file["change"], "write");
            assert_eq!(file["removes"], Value::Null);
        }
    }
}

#[test]
fn a_session_started_after_the_hooks_went_in_is_seen_with_its_rule_count() {
    let rig = Rig::new();
    rig.read_all();
    rig.keep_rules(2);
    let kept = rig.profile(".claude").display().to_string();
    let _ = kept;
    let run = rig.json(&["onboard", "deliver", "--agent", "claude-code"]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert_eq!(rig.state()["hooks_seen"], json!([]));
    let hooked = rig.state_file()["hooked"].as_array().unwrap().clone();
    assert_eq!(hooked.len(), 2);
    assert!(hooked.iter().all(|h| h["agent"] == "claude-code"));

    rig.start_a_session(".claude");
    let seen = rig.state()["hooks_seen"].as_array().unwrap().clone();
    assert_eq!(seen.len(), 1, "{seen:?}");
    let entry = &seen[0];
    assert_eq!(entry["agent"], "claude-code");
    assert_eq!(entry["rules"], 2);
    let installed = hooked
        .iter()
        .find(|h| h["profile"] == entry["profile"])
        .unwrap_or_else(|| panic!("{entry} is not a profile that was hooked: {hooked:?}"));
    let when = |v: &Value| OffsetDateTime::parse(v.as_str().unwrap(), &Rfc3339).unwrap();
    assert!(when(&entry["at"]) >= when(&installed["at"]));
    assert!(when(&entry["at"]) <= OffsetDateTime::now_utc());

    rig.start_a_session(".claude-work");
    let both = rig.state()["hooks_seen"].as_array().unwrap().clone();
    assert_eq!(both.len(), 2);
    assert!(both.iter().all(|e| e["rules"] == 2));
}

#[test]
fn a_session_from_before_the_hooks_went_in_is_not_counted_and_asking_writes_nothing() {
    let rig = Rig::new();
    rig.read_all();
    rig.keep_rules(2);
    rig.start_with(".claude", &["session-start"]);
    let run = rig.json(&["onboard", "deliver", "--agent", "claude-code"]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    let before = files_under(&rig.cyber_home());
    let status = rig.state();
    assert_eq!(status["hooks_seen"], json!([]));
    assert_eq!(files_under(&rig.cyber_home()), before);
}

#[test]
fn the_terminal_says_a_session_started_only_when_one_did_and_never_waits_for_one() {
    let rig = Rig::new();
    let quiet = rig.run(&["--yes"], "");
    assert_eq!(quiet.code, Some(0), "{}{}", quiet.stdout, quiet.stderr);
    assert!(
        !quiet.stdout.contains("A new session started"),
        "{}",
        quiet.stdout
    );

    let rig = Rig::new();
    rig.read_all();
    rig.keep_rules(2);
    let run = rig.json(&["onboard", "keep", "--skip-drafting"]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    let run = rig.json(&["onboard", "deliver", "--agent", "claude-code"]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    rig.start_a_session(".claude");
    let run = rig.json(&["onboard", "keep", "--skip-drafting"]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    let again = rig.run(&["--yes"], "");
    assert_eq!(again.code, Some(0), "{}{}", again.stdout, again.stderr);
    assert!(
        again
            .stdout
            .contains("  A new session started with your 2 rules.\n"),
        "{}",
        again.stdout
    );
}

#[test]
fn deliver_refuses_an_agent_with_no_kept_sessions_and_an_unknown_name() {
    let rig = Rig::new();
    rig.read_all();
    let run = rig.json(&["onboard", "deliver", "--agent", "codex"]);
    assert_eq!(run.code, Some(1));
    assert_eq!(run.events(), ["error"]);
    assert!(run.last()["message"].as_str().unwrap().contains("codex"));
    assert!(!rig.settings(".claude"));
    rig.refused_usage(&["onboard", "deliver", "--agent", "emacs"]);
    rig.refused_usage(&["onboard", "deliver"]);
}

#[test]
fn schedule_skip_finishes_without_installing_anything() {
    let rig = Rig::new();
    rig.read_all();
    let run = rig.json(&["onboard", "schedule", "--skip"]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert_eq!(run.events(), ["scheduled", "end"]);
    assert_eq!(run.event("scheduled").unwrap()["at"], Value::Null);
    assert_eq!(rig.state()["state"], "done");
    assert!(!rig.home().join("launchctl.log").exists());
    assert!(!rig.home().join("Library").exists());
}

#[test]
fn schedule_at_saves_the_time_and_installs_the_jobs_through_launchctl() {
    let rig = Rig::new();
    rig.read_all();
    let run = rig.json(&["onboard", "schedule", "--at", "04:15"]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    let scheduled = run.event("scheduled").unwrap();
    assert_eq!(scheduled["at"], "04:15");
    let config = fs::read_to_string(rig.cyber_home().join("config.toml")).unwrap();
    assert!(config.contains("dream_at = \"04:15\""), "{config}");
    assert_eq!(rig.state()["state"], "done");
    if cfg!(target_os = "macos") {
        let jobs = scheduled["jobs"].as_array().unwrap();
        assert_eq!(jobs.len(), 2, "{scheduled}");
        for label in ["ingest", "dream"] {
            let plist = rig
                .home()
                .join(format!("Library/LaunchAgents/dev.cyber.{label}.plist"));
            assert!(plist.is_file(), "{label}");
        }
        let log = fs::read_to_string(rig.home().join("launchctl.log")).unwrap();
        assert!(log.contains("bootstrap"), "{log}");
    } else {
        assert_eq!(scheduled["jobs"], json!([]));
    }
}

#[test]
fn schedule_refuses_a_time_that_is_not_hh_mm_and_needs_one_choice() {
    let rig = Rig::new();
    rig.read_all();
    for bad in ["25:00", "3:30", "noon"] {
        let run = rig.json(&["onboard", "schedule", "--at", bad]);
        assert_eq!(run.code, Some(1), "{bad}");
        assert_eq!(run.events(), ["error"], "{bad}");
        assert!(run.last()["message"].as_str().unwrap().contains("HH:MM"));
    }
    assert_ne!(rig.state()["state"], "done");
    rig.refused_usage(&["onboard", "schedule"]);
    rig.refused_usage(&["onboard", "schedule", "--at", "04:15", "--skip"]);
}

#[test]
fn skip_records_the_step_and_a_finished_home_refuses_it() {
    let rig = Rig::new();
    let run = rig.json(&["onboard", "skip"]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert_eq!(run.events(), ["skipped", "end"]);
    assert_eq!(run.event("skipped").unwrap()["step"], "install");
    let state = rig.state();
    assert_eq!(state["state"], "skipped");
    assert_eq!(state["resume_at"], "install");
    assert!(!rig.cyber_home().join("index.sqlite").exists());
    assert!(!rig.cyber_home().join("config.toml").exists());

    rig.read_all();
    assert_eq!(rig.json(&["onboard", "schedule", "--skip"]).code, Some(0));
    let run = rig.json(&["onboard", "skip"]);
    assert_eq!(run.code, Some(1));
    assert_eq!(run.events(), ["error"]);
    assert_eq!(rig.state()["state"], "done");
}

#[test]
fn a_usage_error_in_the_onboard_tree_prints_an_error_line_before_exiting_2() {
    let rig = Rig::new();
    rig.refused_usage(&["onboard", "status", "--nope"]);
    rig.refused_usage(&["onboard", "nope"]);
    rig.refused_usage(&["onboard", "draft"]);
    let other = rig.run(&["recall", "--nope"], "");
    assert_eq!(other.code, Some(2));
    assert!(other.stdout.is_empty(), "{}", other.stdout);
    let help = rig.run(&["onboard", "--help"], "");
    assert_eq!(help.code, Some(0));
    assert!(help.lines.is_empty(), "{}", help.stdout);
}

#[test]
fn deliver_refuses_an_agent_onboard_does_not_deliver_to_and_names_the_ones_it_does() {
    let rig = Rig::new();
    rig.read_all();
    for agent in ["opencode", "dsh", "muse", "command-code"] {
        let run = rig.run(&["onboard", "deliver", "--agent", agent], "");
        assert_eq!(run.code, Some(2), "{agent}: {}", run.stdout);
        assert_eq!(run.events(), ["error"], "{agent}");
        let message = run.last()["message"].as_str().unwrap();
        assert!(!message.contains("no sessions Detect kept"), "{message}");
        for offered in ["claude-code", "codex", "cursor", "gemini"] {
            assert!(message.contains(offered), "{agent}: {message}");
        }
    }
    assert!(!rig.settings(".claude"));
}

#[test]
fn a_read_draft_and_keep_on_a_finished_home_leave_it_finished() {
    let rig = Rig::new();
    rig.read_all();
    assert_eq!(rig.json(&["onboard", "schedule", "--skip"]).code, Some(0));
    let done = |rig: &Rig| {
        let state = rig.state();
        assert_eq!(state["state"], "done", "{state}");
        assert_eq!(state["resume_at"], Value::Null, "{state}");
    };
    done(&rig);
    rig.read_all();
    done(&rig);
    let run = rig.json(&["onboard", "draft", "--calls", "2"]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    done(&rig);
    let run = rig.json(&["onboard", "keep", "--skip-drafting"]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    done(&rig);
    let run = rig.json(&["onboard", "keep", "--leave"]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    done(&rig);
    let run = rig.json(&["onboard", "deliver", "--none"]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    done(&rig);
}

#[test]
fn skip_with_a_read_holding_the_lock_is_an_error_and_records_nothing() {
    let rig = Rig::new();
    rig.read_all();
    let scratch = rig.cyber_home().join("onboard-scratch/part-left");
    fs::create_dir_all(&scratch).unwrap();
    let held = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(rig.cyber_home().join("ingest.lock"))
        .unwrap();
    held.try_lock().unwrap();
    let run = rig.json(&["onboard", "skip"]);
    assert_eq!(run.code, Some(1), "{}", run.stdout);
    assert_eq!(run.events(), ["error"]);
    assert!(run.last()["message"]
        .as_str()
        .unwrap()
        .contains("a read is still running"));
    assert!(scratch.exists());
    assert_eq!(rig.state()["state"], "in_progress");
    drop(held);
    let run = rig.json(&["onboard", "skip"]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert!(!scratch.exists());
    assert_eq!(rig.state()["state"], "skipped");
}

#[test]
fn an_error_is_one_json_error_line_and_a_non_zero_exit() {
    let rig = Rig::new();
    let run = rig.json(&["onboard", "draft", "--estimate"]);
    assert_eq!(run.code, Some(1));
    assert_eq!(run.events(), ["error"]);
    assert!(!run.last()["message"].as_str().unwrap().is_empty());
    assert!(run.stderr.is_empty(), "{}", run.stderr);
    fs::create_dir_all(rig.cyber_home()).unwrap();
    fs::write(rig.cyber_home().join("onboard-state.json"), "not json").unwrap();
    let run = rig.json(&["onboard", "status"]);
    assert_eq!(run.code, Some(1));
    assert_eq!(run.events(), ["error"]);
}

#[test]
fn every_onboard_command_ends_with_an_end_or_error_line() {
    let rig = Rig::new();
    for args in [
        &["onboard", "status"][..],
        &["onboard", "detect"],
        &["onboard", "keep", "--list"],
        &["onboard", "draft", "--estimate"],
        &["onboard", "deliver", "--plan"],
        &["onboard", "preview"],
    ] {
        let run = rig.json(args);
        let last = run.last()["event"].as_str().unwrap();
        assert!(["end", "error"].contains(&last), "{args:?}: {}", run.stdout);
        assert_eq!(run.code, Some(i32::from(last == "error")), "{args:?}");
    }
}

#[test]
fn cyber_with_no_terminal_and_no_yes_lists_what_it_found_and_writes_nothing() {
    let rig = Rig::new();
    let run = rig.run(&[], "");
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    assert!(
        run.stdout.contains("cyber is not set up yet"),
        "{}",
        run.stdout
    );
    assert!(
        run.stdout.contains("Claude Code  3 sessions"),
        "{}",
        run.stdout
    );
    assert!(run.stdout.contains("cyber --yes"), "{}", run.stdout);
    assert!(!rig.cyber_home().exists());
}

#[test]
fn cyber_with_no_history_says_where_it_looked() {
    let rig = Rig::new();
    fs::remove_dir_all(rig.home().join(".claude")).unwrap();
    fs::remove_dir_all(rig.home().join(".claude-work")).unwrap();
    let run = rig.run(&[], "");
    assert_eq!(run.code, Some(0));
    assert!(
        run.stdout.contains("No agent history found"),
        "{}",
        run.stdout
    );
    assert!(run.stdout.contains("--add-root"), "{}", run.stdout);
    assert!(!rig.cyber_home().exists());
}

#[test]
fn cyber_yes_reaches_the_end_on_a_synthetic_home_without_drafting() {
    let rig = Rig::new();
    let run = rig.run(&["--yes"], "");
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    for step in [
        "1. Install",
        "2. Detect",
        "3. Index",
        "4. Draft",
        "5. Keep",
        "6. Deliver",
        "7. Schedule",
    ] {
        assert!(run.stdout.contains(step), "{step}: {}", run.stdout);
    }
    assert!(run.stdout.contains("Skipping the draft"), "{}", run.stdout);
    assert!(run.stdout.contains("Ready."), "{}", run.stdout);
    assert_eq!(rig.state()["state"], "done");
    assert_eq!(rig.sessions().len(), 3);
    assert!(rig.settings(".claude") && rig.settings(".claude-work"));
    assert!(
        run.stdout.contains("      entries cyber writes:\n"),
        "{}",
        run.stdout
    );
    assert!(run.stdout.contains("hook session-start"), "{}", run.stdout);
    let config = fs::read_to_string(rig.cyber_home().join("config.toml")).unwrap();
    assert!(config.contains("dream_at = \"03:30\""), "{config}");
    if cfg!(target_os = "macos") {
        assert!(rig
            .home()
            .join("Library/LaunchAgents/dev.cyber.ingest.plist")
            .is_file());
    }
    let digest = rig.run(&[], "");
    assert_eq!(digest.code, Some(0), "{}", digest.stderr);
    assert!(
        digest.stdout.contains("Busiest sessions"),
        "{}",
        digest.stdout
    );
    assert!(!digest.stdout.contains("first run"), "{}", digest.stdout);
}

#[test]
fn cyber_yes_draft_drafts_with_the_fake_model_and_leaves_the_rule_to_the_person() {
    let rig = Rig::new();
    let run = rig.run(&["--yes", "--draft"], "");
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    assert!(run.stdout.contains("Reviewer: confirmed"), "{}", run.stdout);
    assert!(
        run.stdout.contains("1 rule waits for you"),
        "{}",
        run.stdout
    );
    assert_eq!(rig.state()["state"], "done");
    let queue = rig.json(&["onboard", "keep", "--list"]);
    assert_eq!(queue.last()["waiting"], 1);
}

#[test]
fn read_counts_what_redaction_removed_and_never_shows_it() {
    let rig = Rig::new();
    let secrets = rig.seed_secrets();
    let run = rig.read_all();
    let counts: Vec<&Value> = run.lines.iter().filter(|l| l["event"] == "count").collect();
    assert!(!counts.is_empty());
    for line in &counts {
        assert!(line["removed"].is_object(), "{line}");
    }
    let removed = rig.removed(&run);
    assert_eq!(removed["aws"], 1, "{removed}");
    assert_eq!(removed["github"], 1, "{removed}");
    assert_eq!(removed["email"], 3, "{removed}");
    let index = Index::open_read_only(&rig.cyber_home()).unwrap();
    let table: Value = serde_json::to_value(index.removed_by_kind().unwrap()).unwrap();
    assert_eq!(removed, table);
    for secret in &secrets {
        assert!(!run.stdout.contains(secret.as_str()), "{}", run.stdout);
        assert!(!run.stderr.contains(secret.as_str()), "{}", run.stderr);
    }
    assert!(!run.stdout.contains("example.org"), "{}", run.stdout);
    assert!(!run.stdout.contains("ghp_"), "{}", run.stdout);
}

#[test]
fn a_resumed_read_reports_the_same_counts() {
    let rig = Rig::new();
    rig.seed_secrets();
    let first = rig.read_all();
    let before = rig.removed(&first);
    assert!(before["email"].as_u64().unwrap() > 0, "{before}");
    let again = rig.read_all();
    assert_eq!(rig.removed(&again), before);
}

#[test]
fn a_read_with_nothing_to_remove_reports_an_empty_object() {
    let rig = Rig::new();
    let run = rig.read_all();
    assert_eq!(rig.removed(&run), json!({}));
}

#[test]
fn the_terminal_prints_one_line_of_counts_after_the_read() {
    let rig = Rig::new();
    let secrets = rig.seed_secrets();
    let run = rig.run(&["--yes"], "");
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    assert!(
        run.stdout
            .contains("Removed before indexing: 3 emails, 1 AWS key, 1 GitHub token."),
        "{}",
        run.stdout
    );
    for secret in &secrets {
        assert!(!run.stdout.contains(secret.as_str()), "{}", run.stdout);
    }
    let plain = Rig::new();
    let quiet = plain.run(&["--yes"], "");
    assert!(
        !quiet.stdout.contains("Removed before indexing"),
        "{}",
        quiet.stdout
    );
}

#[test]
fn read_counts_distinct_repositories_and_never_names_one() {
    let rig = Rig::new();
    rig.seed_repositories();
    let run = rig.read_all();
    let counts = Rig::counts(&run);
    assert!(!counts.is_empty());
    for line in &counts {
        assert!(line["repositories"].is_u64(), "{line}");
    }
    assert_eq!(rig.repositories(&run), json!(2), "{}", run.stdout);
    let seen: Vec<u64> = counts
        .iter()
        .map(|l| l["repositories"].as_u64().unwrap())
        .collect();
    assert!(seen.windows(2).all(|w| w[0] <= w[1]), "{seen:?}");
    for name in ["zebra", "ledger-core", "quokka", "checkouts"] {
        assert!(!run.stdout.contains(name), "{name} in {}", run.stdout);
        assert!(!run.stderr.contains(name), "{name} in {}", run.stderr);
    }
}

#[test]
fn sessions_outside_any_repository_add_none() {
    let rig = Rig::new();
    let run = rig.read_all();
    assert_eq!(rig.repositories(&run), json!(0), "{}", run.stdout);
    let notes = Rig::new();
    let folder = notes.checkout("notes", None);
    notes.session_in(".claude", "n1", 4, PNPM, &folder);
    let run = notes.read_all();
    assert_eq!(notes.repositories(&run), json!(0), "{}", run.stdout);
}

#[test]
fn a_resumed_read_reports_the_same_repositories() {
    let rig = Rig::new();
    rig.seed_repositories();
    let first = rig.read_all();
    let before = rig.repositories(&first);
    assert_eq!(before, json!(2));
    let again = rig.read_all();
    assert_eq!(rig.repositories(&again), before);
    let index = Index::open_read_only(&rig.cyber_home()).unwrap();
    assert_eq!(index.repositories().unwrap().len(), 2);
}

#[test]
fn the_terminal_says_how_many_repositories_it_read() {
    let rig = Rig::new();
    rig.seed_repositories();
    let run = rig.run(&["--yes"], "");
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    assert!(
        run.stdout.contains(" across 2 repositories and found "),
        "{}",
        run.stdout
    );
    let read = run
        .stdout
        .split("3. Index")
        .nth(1)
        .and_then(|rest| rest.split("4. Draft").next())
        .expect("the Index section");
    for name in ["zebra", "ledger-core", "quokka"] {
        assert!(!read.contains(name), "{read}");
    }
    let plain = Rig::new();
    let quiet = plain.run(&["--yes"], "");
    assert!(!quiet.stdout.contains(" across "), "{}", quiet.stdout);
}

#[test]
fn cyber_draft_without_yes_is_refused_by_the_parser() {
    let rig = Rig::new();
    let run = rig.run(&["--draft"], "");
    assert_eq!(run.code, Some(2));
    assert!(!rig.cyber_home().exists());
    let run = rig.run(&["--yes", "status"], "");
    assert_eq!(run.code, Some(2));
}

#[test]
fn cyber_resumes_at_the_saved_step() {
    let rig = Rig::new();
    rig.read_all();
    assert_eq!(rig.state()["step"], "index");
    let run = rig.run(&["--yes"], "");
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    assert!(!run.stdout.contains("2. Detect"), "{}", run.stdout);
    assert!(run.stdout.contains("Finishing the read"), "{}", run.stdout);
    assert!(run.stdout.contains("4. Draft"), "{}", run.stdout);
    assert!(run.stdout.contains("Ready."), "{}", run.stdout);
    assert_eq!(rig.state()["state"], "done");
}

#[test]
fn a_skipped_home_is_resumed_by_yes_and_not_treated_as_set_up() {
    let rig = Rig::new();
    assert_eq!(rig.json(&["onboard", "skip"]).code, Some(0));
    let plain = rig.run(&[], "");
    assert!(plain.stdout.contains("not set up yet"), "{}", plain.stdout);
    let run = rig.run(&["--yes"], "");
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    assert!(
        run.stdout.contains("You left setup at the install step"),
        "{}",
        run.stdout
    );
    assert_eq!(rig.state()["state"], "done");
}

#[test]
fn a_home_set_up_by_cyber_start_keeps_showing_the_digest() {
    let rig = Rig::new();
    let start = rig.run(&["start", "--yes"], "");
    assert_eq!(start.code, Some(0), "{}{}", start.stdout, start.stderr);
    let run = rig.run(&[], "");
    assert_eq!(run.code, Some(0), "{}", run.stderr);
    assert!(run.stdout.contains("Busiest sessions"), "{}", run.stdout);
    assert!(!run.stdout.contains("first run"), "{}", run.stdout);
}

#[test]
fn the_help_lists_the_onboard_commands_and_the_yes_flag() {
    let rig = Rig::new();
    let help = rig.run(&["--help"], "");
    assert!(help.stdout.contains("onboard"), "{}", help.stdout);
    assert!(help.stdout.contains("--yes"), "{}", help.stdout);
    let help = rig.run(&["onboard", "--help"], "");
    for sub in [
        "status", "detect", "read", "draft", "keep", "deliver", "schedule", "preview", "install",
        "skip",
    ] {
        assert!(help.stdout.contains(sub), "{sub}: {}", help.stdout);
    }
}

fn engine_dir(rig: &Rig) -> PathBuf {
    rig.base.join("engine")
}

fn installed_to(rig: &Rig, dir: &Path) -> Run {
    let to = dir.to_string_lossy().into_owned();
    rig.json(&["onboard", "install", "--to", &to])
}

#[test]
fn install_places_a_new_copy_that_runs_and_is_recorded() {
    let rig = Rig::new();
    let dir = engine_dir(&rig);
    let run = installed_to(&rig, &dir);
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    assert_eq!(run.events(), ["installed", "end"]);
    let copy = dir.join("cyber");
    let installed = run.event("installed").unwrap();
    assert_eq!(installed["path"], copy.to_string_lossy().as_ref());
    assert_eq!(installed["replaced"], false);
    assert_eq!(installed["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        fs::metadata(&copy).unwrap().permissions().mode() & 0o777,
        0o755
    );
    assert_eq!(
        fs::read(&copy).unwrap(),
        fs::read(env!("CARGO_BIN_EXE_cyber")).unwrap()
    );
    let version = Command::new(&copy).arg("--version").output().unwrap();
    assert!(version.status.success());
    assert!(String::from_utf8_lossy(&version.stdout).starts_with("cyber "));
    assert_eq!(
        fs::read_to_string(rig.cyber_home().join("bin-path")).unwrap(),
        format!("{}\n", copy.display())
    );
    let record: Value =
        serde_json::from_str(&fs::read_to_string(rig.cyber_home().join("install.json")).unwrap())
            .unwrap();
    assert_eq!(record["binary"], copy.to_string_lossy().as_ref());
    let sum = record["sha256"].as_str().unwrap();
    assert!(sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(
        fs::metadata(rig.cyber_home().join("install.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    rig.read_all();
    let doctor = rig.run(&["doctor"], "");
    let row = |name: &str| {
        doctor
            .stdout
            .lines()
            .find(|l| l.starts_with(&format!("{name} |")))
            .unwrap_or_else(|| panic!("no {name} row: {}", doctor.stdout))
    };
    assert!(row("install").contains("| ok |"), "{}", doctor.stdout);
    assert!(row("bin-path").contains("| ok |"), "{}", doctor.stdout);
}

#[test]
fn install_run_twice_keeps_the_copy_and_says_it_replaced_nothing() {
    let rig = Rig::new();
    let dir = engine_dir(&rig);
    installed_to(&rig, &dir);
    let copy = dir.join("cyber");
    let before = fs::metadata(&copy).unwrap();
    let again = installed_to(&rig, &dir);
    assert_eq!(again.code, Some(0), "{}{}", again.stdout, again.stderr);
    assert_eq!(again.event("installed").unwrap()["replaced"], false);
    let after = fs::metadata(&copy).unwrap();
    assert_eq!(
        std::os::unix::fs::MetadataExt::ino(&before),
        std::os::unix::fs::MetadataExt::ino(&after)
    );
    assert!(rig.cyber_home().join("install.json").exists());
}

#[test]
fn install_refuses_a_folder_holding_a_cyber_it_did_not_place() {
    let rig = Rig::new();
    let dir = engine_dir(&rig);
    fs::create_dir_all(&dir).unwrap();
    executable(&dir.join("cyber"), "#!/bin/sh\necho theirs\n");
    let run = installed_to(&rig, &dir);
    assert_eq!(run.code, Some(1), "{}", run.stdout);
    assert_eq!(run.events(), ["error"]);
    assert!(run.last()["message"]
        .as_str()
        .unwrap()
        .contains("not a copy cyber placed"));
    assert_eq!(
        fs::read_to_string(dir.join("cyber")).unwrap(),
        "#!/bin/sh\necho theirs\n"
    );
    assert!(!rig.cyber_home().join("install.json").exists());
    assert!(!rig.cyber_home().join("bin-path").exists());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
}

#[test]
fn install_refuses_a_homebrew_folder_and_writes_nothing() {
    let rig = Rig::new();
    let cellar = rig.base.join("Cellar/cyber/1.0.0/bin");
    let run = installed_to(&rig, &cellar);
    assert_eq!(run.code, Some(1), "{}", run.stdout);
    assert_eq!(run.events(), ["error"]);
    assert!(run.last()["message"].as_str().unwrap().contains("Homebrew"));
    assert!(!rig.base.join("Cellar").exists());
    assert!(!rig.cyber_home().join("install.json").exists());
    assert!(!rig.cyber_home().join("bin-path").exists());
}

#[test]
fn install_refuses_under_an_agent_marker_and_writes_nothing() {
    let rig = Rig::new();
    let dir = engine_dir(&rig);
    for marker in ["CLAUDECODE", "CODEX_THREAD_ID", "AI_AGENT"] {
        let out = rig
            .command(&["onboard", "install", "--to", &dir.to_string_lossy()])
            .env(marker, "1")
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1), "{marker}");
        let text = String::from_utf8_lossy(&out.stdout);
        let line: Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
        assert_eq!(line["event"], "error", "{marker}");
        assert!(
            line["message"].as_str().unwrap().contains(marker),
            "{marker}: {text}"
        );
    }
    assert!(!dir.exists());
    assert!(!rig.cyber_home().join("install.json").exists());
    assert!(!rig.cyber_home().join("bin-path").exists());
}

#[test]
fn install_needs_a_folder() {
    let rig = Rig::new();
    let run = rig.run(&["onboard", "install"], "");
    assert_eq!(run.code, Some(2), "{}", run.stdout);
    assert_eq!(run.events(), ["error"]);
}
