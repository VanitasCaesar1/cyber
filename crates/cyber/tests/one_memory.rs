#![allow(clippy::disallowed_methods)]

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use cyber_core::config::Config;
use cyber_core::fleet::marks;
use cyber_core::lessons::{self, SessionScope};
use serde_json::{json, Value};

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

const API: &str = "github.com/acme/api";
const WEB: &str = "github.com/acme/web";

const PERSON: &str = "Never add emojis to commit messages.";
const ALPHA: &str = "Run the alpha linter first.";
const BETA: &str = "Beta deploys go through the pipeline.";
const ON_API: &str = "Run just check before committing.";
const ON_WEB: &str = "Use pnpm in this repository.";
const ALL: [&str; 5] = [PERSON, ALPHA, BETA, ON_API, ON_WEB];

const ASK_PERSON: &str = "Keep replies short.";
const ASK_API: &str = "Squash commits before merging.";
const ASK_WEB: &str = "Prefer small pull requests.";
const ASK_ALPHA: &str = "Name tests after behaviour.";
const ASK_BETA: &str = "Tag releases from main.";
const ASKS: [&str; 5] = [ASK_PERSON, ASK_API, ASK_WEB, ASK_ALPHA, ASK_BETA];

fn id(n: u32) -> String {
    format!("01JF{n:022}")
}

struct World {
    _keep: tempfile::TempDir,
    user: PathBuf,
    home: PathBuf,
    alpha: PathBuf,
    beta: PathBuf,
    beta_id: String,
    api: PathBuf,
    api_worktree: PathBuf,
    web: PathBuf,
    elsewhere: PathBuf,
    next: std::cell::Cell<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Agent {
    Claude(&'static str),
    Codex,
}

fn run_in(home: &Path, user: &Path, cwd: &Path, args: &[&str], stdin: &str) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cyber"));
    cmd.env_clear()
        .args(args)
        .current_dir(cwd)
        .env("CYBER_HOME", home)
        .env("HOME", user)
        .env("CODEX_HOME", user.join(".codex"))
        .env("XDG_CONFIG_HOME", user.join(".config"))
        .env("PATH", "/usr/bin:/bin")
        .env("TZ", "UTC");
    for marker in MARKERS {
        cmd.env_remove(marker);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn git_repo(at: &Path, origin: &str) {
    fs::create_dir_all(at.join(".git")).unwrap();
    fs::write(
        at.join(".git/config"),
        format!(
            "[core]\n\tbare = false\n[remote \"origin\"]\n\turl = {origin}\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n"
        ),
    )
    .unwrap();
}

fn git_worktree(at: &Path, main: &Path, name: &str) {
    let git = main.join(".git/worktrees").join(name);
    fs::create_dir_all(&git).unwrap();
    fs::create_dir_all(at).unwrap();
    fs::write(at.join(".git"), format!("gitdir: {}\n", git.display())).unwrap();
    fs::write(
        git.join("gitdir"),
        format!("{}\n", at.join(".git").display()),
    )
    .unwrap();
    fs::write(
        git.join("commondir"),
        format!("{}\n", main.join(".git").display()),
    )
    .unwrap();
}

fn notes_workspace(user: &Path, root: &Path, name: &str) -> (PathBuf, String) {
    let workspace = root.join(name);
    fs::create_dir_all(&workspace).unwrap();
    let scratch = root.join(format!("{name}-scratch-home"));
    let out = run_in(
        &scratch,
        user,
        root,
        &[
            "init",
            "--workspace",
            workspace.to_str().unwrap(),
            "--notes-dir",
            "brain",
            "--entry-note",
            "brain/START HERE.md",
        ],
        "",
    );
    assert!(out.status.success(), "{}", text(&out.stderr));
    fs::write(
        workspace.join("brain/START HERE.md"),
        format!("# Start\n\nThe marker is {name}.\n"),
    )
    .unwrap();
    let toml = fs::read_to_string(workspace.join(".cyber/cyber.toml")).unwrap();
    let workspace_id = toml
        .lines()
        .find_map(|l| l.strip_prefix("workspace_id = \""))
        .unwrap()
        .trim_end_matches('"')
        .to_owned();
    (fs::canonicalize(workspace).unwrap(), workspace_id)
}

impl World {
    fn new() -> World {
        let keep = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let root = fs::canonicalize(keep.path()).unwrap();
        let user = root.join("user");
        for profile in [".claude", ".claude-work", ".claude-lab"] {
            fs::create_dir_all(user.join(profile).join("projects")).unwrap();
        }
        fs::create_dir_all(user.join(".codex")).unwrap();
        let (alpha, _) = notes_workspace(&user, &root, "alpha");
        let (beta, beta_id) = notes_workspace(&user, &root, "beta");
        let home = root.join("home");
        fs::create_dir_all(&home).unwrap();
        fs::write(
            home.join("config.toml"),
            format!(
                "workspace = \"{}\"\n\n[[workspaces]]\npath = \"{}\"\n",
                alpha.display(),
                beta.display()
            ),
        )
        .unwrap();
        fs::write(
            home.join("format.json"),
            "{\"format\": 2, \"engine\": \"1.1.0\"}\n",
        )
        .unwrap();
        let api = root.join("code/api");
        git_repo(&api, "git@GitHub.com:Acme/API.git");
        let api_worktree = root.join("worktrees/api-fix");
        git_worktree(&api_worktree, &api, "fix");
        fs::create_dir_all(api.join("src/deep")).unwrap();
        let web = root.join("code/web");
        git_repo(&web, "https://github.com/acme/web");
        let elsewhere = root.join("elsewhere");
        fs::create_dir_all(&elsewhere).unwrap();
        let w = World {
            _keep: keep,
            user,
            home,
            alpha,
            beta,
            beta_id,
            api,
            api_worktree,
            web,
            elsewhere,
            next: std::cell::Cell::new(0),
        };
        w.seed_rules();
        w
    }

    fn record(&self, n: u32, status: &str, rule: &str, sessions: u32, extra: Value) {
        let mut record = json!({
            "protocol": "CYBER_V1",
            "id": id(n),
            "kind": "correction",
            "key": format!("k{n}"),
            "terms": ["k"],
            "title": rule,
            "rule": rule,
            "target": null,
            "evidence": [],
            "seen": {
                "sessions": sessions,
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
                "receipt": "01JE0000000000000000000000",
                "at": "2026-11-02T00:00:00Z",
                "edited": false,
            });
        }
        for (key, value) in extra.as_object().unwrap() {
            record[key] = value.clone();
        }
        let dir = self.home.join("lessons");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(format!("{}.json", id(n))), record.to_string()).unwrap();
    }

    fn note_rule(&self, n: u32, status: &str, rule: &str, workspace: &Path, extra: Value) {
        let note = "brain/Agent rules.md";
        if status == "kept" {
            let path = workspace.join(note);
            let mut body = fs::read_to_string(&path).unwrap_or_else(|_| "# Agent rules\n\n".into());
            body.push_str(&format!("- {rule} <!-- cyber:lesson L-{} -->\n", id(n)));
            fs::write(path, body).unwrap();
        }
        let mut record = json!({
            "target": {"note": note, "section": null, "new": false},
            "scope": "workspace",
        });
        for (key, value) in extra.as_object().unwrap() {
            record[key] = value.clone();
        }
        self.record(n, status, rule, 5, record);
    }

    fn seed_rules(&self) {
        self.record(1, "kept", PERSON, 3, json!({"scope": "machine"}));
        self.note_rule(2, "kept", ALPHA, &self.alpha, json!({}));
        self.note_rule(
            3,
            "kept",
            BETA,
            &self.beta,
            json!({"workspace": self.beta_id}),
        );
        self.record(
            4,
            "kept",
            ON_API,
            1,
            json!({"scope": "repository", "repository": API}),
        );
        self.record(
            5,
            "kept",
            ON_WEB,
            1,
            json!({"scope": "repository", "repository": WEB}),
        );
    }

    fn seed_asks(&self) {
        self.record(11, "pending", ASK_PERSON, 4, json!({"scope": "machine"}));
        self.record(
            12,
            "pending",
            ASK_API,
            4,
            json!({"scope": "repository", "repository": API}),
        );
        self.record(
            13,
            "pending",
            ASK_WEB,
            4,
            json!({"scope": "repository", "repository": WEB}),
        );
        self.note_rule(14, "pending", ASK_ALPHA, &self.alpha, json!({}));
        self.note_rule(
            15,
            "pending",
            ASK_BETA,
            &self.beta,
            json!({"workspace": self.beta_id}),
        );
    }

    fn run(&self, cwd: &Path, args: &[&str], stdin: &str) -> Output {
        run_in(&self.home, &self.user, cwd, args, stdin)
    }

    fn session(&self) -> String {
        self.next.set(self.next.get() + 1);
        format!("s{}", self.next.get())
    }

    fn hook(&self, event: &str, agent: Agent, cwd: &Path, extra: Value) -> String {
        let session = self.session();
        let mut input = json!({"session_id": session, "cwd": cwd});
        let mut args = vec!["hook", event];
        match agent {
            Agent::Claude(profile) => {
                input["transcript_path"] = self
                    .user
                    .join(profile)
                    .join(format!("projects/p/{session}.jsonl"))
                    .display()
                    .to_string()
                    .into();
                input["hook_event_name"] = if event == "prompt" {
                    "UserPromptSubmit".into()
                } else {
                    "SessionStart".into()
                };
            }
            Agent::Codex => {
                let cli = self.user.join("cli.jsonl");
                fs::write(
                    &cli,
                    json!({"type": "session_meta", "payload": {"cwd": cwd, "source": "cli"}})
                        .to_string()
                        + "\n",
                )
                .unwrap();
                input["transcript_path"] = cli.display().to_string().into();
                args.extend(["--agent", "codex"]);
            }
        }
        for (key, value) in extra.as_object().unwrap() {
            input[key] = value.clone();
        }
        let out = self.run(cwd, &args, &input.to_string());
        assert!(out.status.success(), "{}", text(&out.stderr));
        let printed = text(&out.stdout);
        match serde_json::from_str::<Value>(printed.trim()) {
            Ok(v) => v
                .pointer("/hookSpecificOutput/additionalContext")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            Err(_) => printed,
        }
    }

    fn start(&self, agent: Agent, cwd: &Path) -> String {
        self.hook("session-start", agent, cwd, json!({"source": "startup"}))
    }

    fn ask(&self, agent: Agent, cwd: &Path) -> String {
        for entry in fs::read_dir(self.home.join("hook-state/claims"))
            .into_iter()
            .flatten()
            .flatten()
        {
            if entry.file_name().to_string_lossy().starts_with("summary-") {
                fs::remove_file(entry.path()).unwrap();
            }
        }
        let _ = fs::remove_file(self.home.join("lessons-asked.json"));
        let _ = fs::remove_file(self.home.join("state/summary.json"));
        self.hook("prompt", agent, cwd, json!({"prompt": "fix the retry"}))
    }
}

fn rules_in(block: &str) -> Vec<&'static str> {
    ALL.into_iter().filter(|r| block.contains(*r)).collect()
}

fn asks_in(block: &str) -> Vec<&'static str> {
    ASKS.into_iter().filter(|r| block.contains(*r)).collect()
}

#[test]
fn each_start_block_holds_exactly_the_rules_its_scope_gives() {
    let w = World::new();
    let claude = Agent::Claude(".claude");
    let work = Agent::Claude(".claude-work");
    let lab = Agent::Claude(".claude-lab");

    let cases: Vec<(&str, Agent, PathBuf, Vec<&str>)> = vec![
        (
            "api, default profile",
            claude,
            w.api.clone(),
            vec![PERSON, ON_API],
        ),
        (
            "api subfolder, second profile",
            work,
            w.api.join("src/deep"),
            vec![PERSON, ON_API],
        ),
        (
            "api worktree, third profile",
            lab,
            w.api_worktree.clone(),
            vec![PERSON, ON_API],
        ),
        (
            "api worktree, codex",
            Agent::Codex,
            w.api_worktree.clone(),
            vec![PERSON, ON_API],
        ),
        (
            "web, second profile",
            work,
            w.web.clone(),
            vec![PERSON, ON_WEB],
        ),
        (
            "web, codex",
            Agent::Codex,
            w.web.clone(),
            vec![PERSON, ON_WEB],
        ),
        ("alpha", claude, w.alpha.clone(), vec![PERSON, ALPHA]),
        (
            "alpha, codex",
            Agent::Codex,
            w.alpha.join("brain"),
            vec![PERSON, ALPHA],
        ),
        ("beta", lab, w.beta.clone(), vec![PERSON, BETA]),
        (
            "beta, codex",
            Agent::Codex,
            w.beta.clone(),
            vec![PERSON, BETA],
        ),
        (
            "a folder with no repository",
            claude,
            w.elsewhere.clone(),
            vec![PERSON],
        ),
        (
            "a folder with no repository, codex",
            Agent::Codex,
            w.elsewhere.clone(),
            vec![PERSON],
        ),
    ];
    for (name, agent, cwd, want) in cases {
        let block = w.start(agent, &cwd);
        assert_eq!(rules_in(&block), want, "{name}: {block}");
    }
}

#[test]
fn a_repository_rule_needs_no_workspace_and_writes_nothing_in_the_folder() {
    let w = World::new();
    let before = fs::read_dir(&w.api_worktree).unwrap().count();
    let block = w.start(Agent::Codex, &w.api_worktree);
    assert!(block.contains(ON_API), "{block}");
    assert_eq!(fs::read_dir(&w.api_worktree).unwrap().count(), before);
    assert!(!w.api_worktree.join(".cyber").exists());
    assert!(!w.api.join(".cyber").exists());
}

#[test]
fn an_ask_in_one_repository_never_shows_another_scopes_draft() {
    let w = World::new();
    w.seed_asks();
    let claude = Agent::Claude(".claude");
    let cases: Vec<(&str, Agent, PathBuf, Vec<&str>)> = vec![
        ("api", claude, w.api.clone(), vec![ASK_PERSON, ASK_API]),
        (
            "api worktree, codex",
            Agent::Codex,
            w.api_worktree.clone(),
            vec![ASK_PERSON, ASK_API],
        ),
        ("web", claude, w.web.clone(), vec![ASK_PERSON, ASK_WEB]),
        (
            "alpha",
            claude,
            w.alpha.clone(),
            vec![ASK_PERSON, ASK_ALPHA],
        ),
        (
            "beta",
            Agent::Codex,
            w.beta.clone(),
            vec![ASK_PERSON, ASK_BETA],
        ),
        (
            "no repository",
            claude,
            w.elsewhere.clone(),
            vec![ASK_PERSON],
        ),
    ];
    for (name, agent, cwd, want) in cases {
        let block = w.ask(agent, &cwd);
        assert_eq!(asks_in(&block), want, "{name}: {block}");
    }
}

#[test]
fn the_ask_names_where_a_repository_draft_reaches() {
    let w = World::new();
    w.seed_asks();
    let block = w.ask(Agent::Claude(".claude"), &w.api);
    assert!(
        block.contains(&format!(
            "{ASK_API}   (seen in 4 sessions; reaches only sessions in {API})"
        )),
        "{block}"
    );
    assert!(
        block.contains(&format!("{ASK_PERSON}   (seen in 4 sessions)")),
        "{block}"
    );
}

#[test]
fn a_repository_rule_is_never_a_person_rule_in_any_reader() {
    let w = World::new();
    let cfg = Config::load_in(&w.home).unwrap();
    let repo_rule = id(4);

    let person: Vec<String> = lessons::kept_person_rules(&w.home)
        .into_iter()
        .map(|r| r.text)
        .collect();
    assert_eq!(person, [PERSON]);

    assert!(marks::kept_lesson(&w.home, &repo_rule).is_none());
    assert!(marks::kept_lesson(&w.home, &id(1)).is_some());
    assert!(marks::resolve(&w.home, &repo_rule).is_err());

    let view = lessons::rules_view(&w.home, false);
    let here = SessionScope::new(&cfg, None, Some(API.to_owned()));
    let reached: Vec<String> = view
        .rules(None, &here)
        .into_iter()
        .map(|r| r.text)
        .collect();
    assert_eq!(reached, [ON_API, PERSON], "the repository rule comes first");
    let shown = cyber_core::onboard::preview_of(&cfg, None, &view.rules(None, &here)).unwrap();
    assert!(shown.text.contains(PERSON) && !shown.text.contains(ON_API));
    assert_eq!(shown.rules, [id(1).parse().unwrap()]);

    let in_api = w.run(
        &w.api,
        &["context", "--workspace", w.alpha.to_str().unwrap()],
        "",
    );
    assert!(in_api.status.success(), "{}", text(&in_api.stderr));
    let block = text(&in_api.stdout);
    assert_eq!(rules_in(&block), [PERSON, ALPHA, ON_API]);
    let beside = w.run(
        &w.elsewhere,
        &["context", "--workspace", w.alpha.to_str().unwrap()],
        "",
    );
    assert!(beside.status.success(), "{}", text(&beside.stderr));
    assert_eq!(rules_in(&text(&beside.stdout)), [PERSON, ALPHA]);

    let in_web = w.run(
        &w.web,
        &[
            "brief",
            "--task",
            "run just check",
            "--workspace",
            w.beta.to_str().unwrap(),
        ],
        "",
    );
    assert!(in_web.status.success(), "{}", text(&in_web.stderr));
    let brief = text(&in_web.stdout);
    assert!(!brief.contains(ON_API) && !brief.contains(ALPHA), "{brief}");
    let in_api = w.run(
        &w.api,
        &[
            "brief",
            "--task",
            "run just check",
            "--workspace",
            w.beta.to_str().unwrap(),
        ],
        "",
    );
    assert!(in_api.status.success(), "{}", text(&in_api.stderr));
    assert!(
        text(&in_api.stdout).contains(ON_API),
        "{}",
        text(&in_api.stdout)
    );
}

#[test]
fn keeping_a_repository_lesson_makes_a_repository_rule_and_never_a_note_or_a_fleet_offer() {
    let w = World::new();
    w.seed_asks();
    let out = w.run(&w.elsewhere, &["lessons", "keep", &id(12)], "");
    assert!(out.status.success(), "{}", text(&out.stderr));
    let shown = text(&out.stdout);
    assert!(
        shown.contains(&format!(
            "kept as a repository rule: every agent session in {API} gets it"
        )),
        "{shown}"
    );
    assert!(!shown.contains("fleet"), "{shown}");
    let kept: Value = serde_json::from_str(
        &fs::read_to_string(w.home.join(format!("lessons/{}.json", id(12)))).unwrap(),
    )
    .unwrap();
    assert_eq!(kept["status"], "kept");
    assert_eq!(kept["scope"], "repository");
    assert_eq!(kept["repository"], API);
    assert!(kept["target"].is_null());
    assert!(fs::read_to_string(w.home.join("lessons/kept.jsonl"))
        .unwrap()
        .contains(&id(12)));
    assert!(w.start(Agent::Codex, &w.api).contains(ASK_API));
    assert!(!w.start(Agent::Codex, &w.web).contains(ASK_API));

    let note = w.run(&w.elsewhere, &["lessons", "keep", &id(13), "--note"], "");
    assert!(!note.status.success());
    assert!(
        text(&note.stderr).contains("repository rule"),
        "{}",
        text(&note.stderr)
    );

    let out = w.run(&w.elsewhere, &["lessons", "undo", &id(12)], "");
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(!w.start(Agent::Codex, &w.api).contains(ASK_API));
}

#[test]
fn repository_rules_come_first_in_the_budget_and_the_rest_keeps_its_order() {
    let w = World::new();
    w.record(
        21,
        "kept",
        "Always sign off every commit you make.",
        9,
        json!({"scope": "machine"}),
    );
    w.record(
        22,
        "kept",
        "Prefer rebasing over merging branches.",
        8,
        json!({"scope": "machine"}),
    );
    let heading = cyber_core::context::RULES_HEADING.len();
    let line = |t: &str| 3 + t.len();
    let more = "\n(+1 more: cyber lessons --all)".len();
    let budget = heading + line(ON_API) + line("Always sign off every commit you make.") + more;
    let config = fs::read_to_string(w.home.join("config.toml")).unwrap();
    fs::write(
        w.home.join("config.toml"),
        format!("rules_budget_bytes = {budget}\n{config}"),
    )
    .unwrap();

    let block = w.start(Agent::Codex, &w.api_worktree);
    let at = |t: &str| block.find(t).unwrap_or(usize::MAX);
    assert!(block.contains(ON_API), "{block}");
    assert!(at(ON_API) < at("Always sign off"), "{block}");
    assert!(block.contains("Always sign off"), "{block}");
    assert!(!block.contains("Prefer rebasing"), "{block}");
    assert!(!block.contains(PERSON), "{block}");
    assert!(block.contains("(+2 more: cyber lessons --all)"), "{block}");

    let elsewhere = w.start(Agent::Codex, &w.elsewhere);
    assert!(!elsewhere.contains(ON_API), "{elsewhere}");
    assert!(elsewhere.contains("Always sign off"), "{elsewhere}");
}
