#![allow(clippy::disallowed_methods)]

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use cyber_app::loadout_edit::Person;
use cyber_app::onboard::Waiting;
use cyber_app::run::ChildEnv;
use cyber_app::welcome::{Probe, ReadState, Slot, Step};
use cyber_app::{State, view};
use cyber_core::hooks::AgentDirs;
use rune::{Env, Runtime};
use serde_json::{Value, json};
use time::format_description::well_known::Rfc3339;
use time::{Duration as Span, OffsetDateTime};

const BIN_VAR: &str = "CYBER_E2E_BIN";
const WAIT: Duration = Duration::from_secs(90);

const AGENT_VARS: [&str; 12] = [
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

const UNSET_PREFIXES: [&str; 10] = [
    "CYBER_", "CLAUDE", "CODEX", "OPENCODE", "GEMINI", "CURSOR", "COPILOT", "JUNIE", "XDG_",
    "RUST_LOG",
];

const STAGING: &str = "no, previews use the staging database, never production";
const TOOLBAR: &str = "no, the export button goes in the toolbar, not the footer";

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn real_engine() -> Option<PathBuf> {
    match std::env::var_os(BIN_VAR) {
        None => {
            eprintln!(
                "welcome_e2e: skipped, {BIN_VAR} is not set (build the engine with `cargo build -p cyber` at the repository root, then set {BIN_VAR} to target/debug/cyber)"
            );
            None
        }
        Some(path) => {
            let path = PathBuf::from(path);
            assert!(
                path.is_file(),
                "{BIN_VAR} is not a file: {}",
                path.display()
            );
            Some(path)
        }
    }
}

fn executable(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn tree(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(next) = todo.pop() {
        let Ok(entries) = fs::read_dir(&next) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                todo.push(path);
            } else {
                out.insert(path.clone(), fs::read(&path).unwrap_or_default());
            }
        }
    }
    out
}

fn secrets() -> Vec<String> {
    let text = fs::read_to_string(fixtures().join("redaction/leaks.txt")).unwrap();
    let kinds = ["aws", "github", "provider", "jwt", "email"];
    let found: Vec<String> = text
        .lines()
        .filter_map(|l| l.split_once(' '))
        .filter(|(kind, _)| kinds.contains(kind))
        .map(|(_, token)| token.trim().to_owned())
        .collect();
    assert!(found.len() >= 8, "the leaks fixture changed: {found:?}");
    found
}

struct Scratch {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    user: PathBuf,
    home: PathBuf,
    claude: PathBuf,
    codex: PathBuf,
    bin: PathBuf,
    logs: PathBuf,
    bundle: PathBuf,
    planted: Vec<String>,
}

impl Scratch {
    fn new(engine: &Path) -> Scratch {
        let tmp = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(tmp.path()).unwrap();
        let s = Scratch {
            user: root.join("user"),
            home: root.join("cyber-home"),
            claude: root.join("user/.claude"),
            codex: root.join("user/.codex"),
            bin: root.join("bin"),
            logs: root.join("logs"),
            bundle: root.join("Cyber.app/Contents/Helpers/cyber"),
            planted: secrets(),
            root,
            _tmp: tmp,
        };
        for dir in [&s.user, &s.home, &s.claude, &s.codex, &s.bin, &s.logs] {
            fs::create_dir_all(dir).unwrap();
        }
        s.assert_contained();
        fs::create_dir_all(s.bundle.parent().unwrap()).unwrap();
        fs::copy(engine, &s.bundle).unwrap();
        fs::set_permissions(&s.bundle, fs::Permissions::from_mode(0o755)).unwrap();
        executable(
            &s.bin.join("launchctl"),
            &format!(
                "#!/bin/sh\necho \"$@\" >> '{}'\nexit 0\n",
                s.logs.join("launchctl.log").display()
            ),
        );
        executable(
            &s.bin.join("claude"),
            &format!(
                "#!/bin/sh\nprompt=$(cat)\n{{ printf 'ARGS: %s\\n' \"$*\"; printf '%s\\n' \"$prompt\"; printf '=====\\n'; }} >> '{log}'\ncase \"$prompt\" in\n  *'## Proposed rule'*) CYBER_STUB_REVIEW=1; export CYBER_STUB_REVIEW ;;\nesac\nCYBER_STUB_SCENARIO=lessons\nexport CYBER_STUB_SCENARIO\nprintf '%s' \"$prompt\" | sh '{model}'\n",
                log = s.logs.join("prompts.log").display(),
                model = fixtures().join("stub-model/model.sh").display()
            ),
        );
        s.history();
        s
    }

    fn contained(&self, path: &Path) -> bool {
        path.starts_with(&self.root)
    }

    fn assert_contained(&self) {
        let real_home = std::env::var_os("HOME").map(PathBuf::from);
        assert!(
            self.root
                .starts_with(fs::canonicalize(std::env::temp_dir()).unwrap()),
            "{} is not under the temp dir",
            self.root.display()
        );
        if let Some(real) = real_home {
            assert!(
                !self.root.starts_with(&real) || real.starts_with(&self.root),
                "scratch {} is inside the real home {}",
                self.root.display(),
                real.display()
            );
            assert_ne!(self.user, real);
        }
        for path in [
            &self.user,
            &self.home,
            &self.claude,
            &self.codex,
            &self.bin,
            &self.logs,
            &self.bundle,
        ] {
            assert!(
                self.contained(path),
                "{} escapes the scratch dir",
                path.display()
            );
        }
        for (key, value) in self.child_env().set {
            if matches!(
                key.as_str(),
                "HOME" | "CLAUDE_CONFIG_DIR" | "CODEX_HOME" | "XDG_CONFIG_HOME" | "XDG_DATA_HOME"
            ) {
                assert!(self.contained(Path::new(&value)), "{key}={value} escapes");
            }
            if key == "PATH" {
                let first = value.split(':').next().unwrap();
                assert!(self.contained(Path::new(first)), "PATH={value} escapes");
            }
        }
    }

    fn child_env(&self) -> ChildEnv {
        let mut unset: Vec<String> = AGENT_VARS.iter().map(|v| (*v).to_owned()).collect();
        for (key, _) in std::env::vars_os() {
            let key = key.to_string_lossy().into_owned();
            if UNSET_PREFIXES.iter().any(|p| key.starts_with(p)) {
                unset.push(key);
            }
        }
        let path = |p: &Path| p.to_string_lossy().into_owned();
        ChildEnv {
            set: vec![
                ("HOME".to_owned(), path(&self.user)),
                ("CLAUDE_CONFIG_DIR".to_owned(), path(&self.claude)),
                ("CODEX_HOME".to_owned(), path(&self.codex)),
                (
                    "XDG_CONFIG_HOME".to_owned(),
                    path(&self.root.join("xdg/config")),
                ),
                (
                    "XDG_DATA_HOME".to_owned(),
                    path(&self.root.join("xdg/data")),
                ),
                (
                    "XDG_STATE_HOME".to_owned(),
                    path(&self.root.join("xdg/state")),
                ),
                (
                    "PATH".to_owned(),
                    format!("{}:/usr/bin:/bin", self.bin.display()),
                ),
            ],
            unset,
        }
    }

    fn session(&self, id: &str, age_days: i64, said: &str) {
        let dir = self.claude.join("projects/-work-tern");
        fs::create_dir_all(&dir).unwrap();
        let start = OffsetDateTime::now_utc() - Span::days(age_days);
        let turns = [
            (
                "user",
                "Please run the preview for the gallery page".to_owned(),
            ),
            (
                "assistant",
                format!(
                    "Running npm run preview -- --db production gallery. Credentials seen: {}",
                    self.planted.join(" ")
                ),
            ),
            ("user", said.to_owned()),
            ("assistant", "Understood, switching approach".to_owned()),
        ];
        let mut text = String::new();
        let mut last = start;
        for (n, (role, body)) in turns.iter().enumerate() {
            last = start + Span::seconds(n as i64 * 5);
            let content = if *role == "user" {
                json!(body)
            } else {
                json!([{"type": "text", "text": body}])
            };
            let line = json!({
                "type": role,
                "sessionId": id,
                "cwd": "/work/tern",
                "timestamp": last.format(&Rfc3339).unwrap(),
                "message": {"role": role, "content": content},
            });
            text.push_str(&format!("{line}\n"));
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

    fn history(&self) {
        self.session("e2e-1", 1, STAGING);
        self.session("e2e-2", 2, STAGING);
        self.session("e2e-3", 3, TOOLBAR);
        self.session("e2e-4", 4, TOOLBAR);
        let rollout = self
            .codex
            .join("sessions/2026/11/01/rollout-2026-11-01T11-00-00-synthetic.jsonl");
        fs::create_dir_all(rollout.parent().unwrap()).unwrap();
        fs::copy(fixtures().join("codex/rollout-synthetic.jsonl"), rollout).unwrap();
        for file in tree(&self.claude).keys() {
            let text = fs::read_to_string(file).unwrap();
            for token in &self.planted {
                assert!(text.contains(token.as_str()), "{token} not planted");
            }
        }
    }

    fn installed(&self) -> PathBuf {
        self.user.join(".local/bin/cyber")
    }

    fn cyber(&self, bin: &Path, args: &[&str]) -> (bool, String) {
        let env = self.child_env();
        let mut cmd = Command::new(bin);
        cmd.args(args).env_clear().env("CYBER_HOME", &self.home);
        for (key, value) in &env.set {
            cmd.env(key, value);
        }
        let out = cmd.output().unwrap();
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).into_owned()
                + &String::from_utf8_lossy(&out.stderr),
        )
    }

    fn onboard(&self, args: &[&str]) -> Vec<Value> {
        let mut all = vec!["onboard"];
        all.extend_from_slice(args);
        let (ok, text) = self.cyber(&self.installed(), &all);
        assert!(ok, "cyber {all:?} failed: {text}");
        text.lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect()
    }

    fn event(&self, args: &[&str], name: &str) -> Value {
        self.onboard(args)
            .into_iter()
            .find(|l| l["event"] == name)
            .unwrap_or_else(|| panic!("no {name} event from {args:?}"))
    }

    fn prompts(&self) -> String {
        fs::read_to_string(self.logs.join("prompts.log")).unwrap_or_default()
    }

    fn launchctl(&self) -> String {
        fs::read_to_string(self.logs.join("launchctl.log")).unwrap_or_default()
    }

    fn runtime(&self) -> Runtime<State> {
        self.assert_contained();
        let mut state = State {
            home: self.home.clone(),
            dirs: AgentDirs {
                user_home: Some(self.user.clone()),
                claude_config_dir: Some(self.claude.clone()),
                codex_home: Some(self.codex.clone()),
            },
            person: Person::present(),
            ..State::default()
        };
        state.bundle = Some(self.bundle.clone());
        state.feed.set_env(self.child_env());
        let mut rt = Runtime::new(
            state,
            view,
            (1100.0, 720.0),
            Env {
                system_dark: true,
                scale: 1.0,
            },
        );
        let spec = cyber_app::spec();
        rt.on_key = spec.on_key;
        rt.poll = spec.poll;
        rt.frame(0.0);
        rt
    }
}

fn frame(rt: &mut Runtime<State>) {
    rt.invalidate();
    rt.frame(1.0 / 60.0);
}

fn wait_for(rt: &mut Runtime<State>, what: &str, mut ok: impl FnMut(&mut State) -> bool) {
    let until = Instant::now() + WAIT;
    loop {
        frame(rt);
        if ok(&mut rt.state) {
            return;
        }
        assert!(Instant::now() < until, "{what} never happened");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn settle(rt: &mut Runtime<State>) {
    wait_for(rt, "the step to finish moving", |s| {
        s.welcome_shown().is_none_or(|w| w.ready())
    });
}

fn step(s: &State) -> Option<Step> {
    match &s.welcome {
        Slot::Open(w) => Some(w.step),
        _ => None,
    }
}

fn at(rt: &mut Runtime<State>, which: Step) {
    wait_for(rt, &format!("{which:?}"), |s| step(s) == Some(which));
    settle(rt);
}

fn press(rt: &mut Runtime<State>, key: &str) {
    assert!(rt.find(key).is_some(), "no button {key}");
    rt.click(key);
    frame(rt);
}

fn names(rt: &Runtime<State>) -> String {
    rt.accessibility_json().to_string()
}

fn launch(s: &Scratch) -> Runtime<State> {
    let mut rt = s.runtime();
    rt.state.ask_welcome(false);
    wait_for(&mut rt, "the status answer", |st| !st.welcome_asking());
    rt
}

fn to_install(s: &Scratch) -> Runtime<State> {
    let mut rt = launch(s);
    assert_eq!(step(&rt.state), Some(Step::Hello), "{}", names(&rt));
    press(&mut rt, "welcome/primary");
    at(&mut rt, Step::Install);
    wait_for(
        &mut rt,
        "the bundled engine's version",
        |st| matches!(&st.welcome, Slot::Open(w) if w.bundled_version.is_some()),
    );
    rt
}

fn install(s: &Scratch, rt: &mut Runtime<State>) {
    assert!(names(rt).contains("Add to terminal"), "{}", names(rt));
    assert!(!s.installed().exists());
    press(rt, "welcome/primary");
    at(rt, Step::Detect);
    assert!(s.installed().is_file(), "Add to terminal placed no engine");
}

fn to_read(s: &Scratch) -> Runtime<State> {
    let mut rt = to_install(s);
    install(s, &mut rt);
    wait_for(&mut rt, "the agents", |st| {
        matches!(&st.welcome, Slot::Open(w)
            if matches!(w.detect, Probe::Ready(_)) && matches!(w.read, ReadState::Running))
    });
    press(&mut rt, "welcome/primary");
    at(&mut rt, Step::Index);
    wait_for(
        &mut rt,
        "the read and its estimate",
        |st| matches!(&st.welcome, Slot::Open(w) if w.reading.ended && w.estimate.is_some()),
    );
    rt
}

fn to_keep(s: &Scratch) -> Runtime<State> {
    let mut rt = to_read(s);
    press(&mut rt, "welcome/primary");
    at(&mut rt, Step::Draft);
    assert!(s.prompts().is_empty(), "Draft sent before Start drafting");
    assert!(names(&rt).contains("Start drafting"), "{}", names(&rt));
    let shown: Vec<String> = match &rt.state.welcome {
        Slot::Open(w) => w
            .estimate
            .iter()
            .flat_map(|e| e.groups.iter())
            .flat_map(|g| g.sent.turns.iter().map(|t| t.quote.clone()))
            .collect(),
        _ => Vec::new(),
    };
    assert!(!shown.is_empty(), "the estimate carried no evidence");
    press(&mut rt, "welcome/primary");
    wait_for(
        &mut rt,
        "the drafting to end",
        |st| matches!(&st.welcome, Slot::Open(w) if w.drafting.end.is_some() || w.drafting.failed.is_some()),
    );
    if let Slot::Open(w) = &rt.state.welcome {
        assert!(
            w.drafting.failed.is_none(),
            "drafting failed: {:?}\nprompts:\n{}",
            w.drafting.failed,
            s.prompts()
        );
    }
    let sent = s.prompts();
    for quote in &shown {
        assert!(
            sent.contains(quote.as_str()),
            "{quote:?} was shown, not sent:\n{sent}"
        );
    }
    press(&mut rt, "welcome/primary");
    at(&mut rt, Step::Keep);
    wait_for(
        &mut rt,
        "the drafts",
        |st| matches!(&st.welcome, Slot::Open(w) if w.keep.waiting.is_some()),
    );
    rt
}

fn waiting(rt: &Runtime<State>) -> Vec<Waiting> {
    rt.state
        .welcome_shown()
        .and_then(|w| w.keep.waiting.clone())
        .unwrap_or_default()
}

fn decide(rt: &mut Runtime<State>, how: cyber_app::welcome::How) {
    let before = waiting(rt).len();
    assert!(rt.state.welcome_decide(how), "{how:?} was refused");
    wait_for(rt, "the decision", |st| {
        st.welcome_shown().is_some_and(|w| {
            w.keep.deciding.is_none() && w.keep.waiting.as_ref().map(Vec::len) == Some(before - 1)
        })
    });
}

fn decide_all(rt: &mut Runtime<State>) -> (Waiting, Vec<Waiting>) {
    use cyber_app::welcome::How;
    let all = waiting(rt);
    assert!(
        all.len() >= 2,
        "need two drafts to keep one and dismiss one: {all:?}"
    );
    decide(rt, How::Keep);
    while !waiting(rt).is_empty() {
        decide(rt, How::Dismiss);
    }
    (all[0].clone(), all[1..].to_vec())
}

fn to_hooks(s: &Scratch) -> (Runtime<State>, Waiting, Vec<Waiting>) {
    let mut rt = to_keep(s);
    let (kept, dismissed) = decide_all(&mut rt);
    press(&mut rt, "welcome/primary");
    at(&mut rt, Step::Deliver);
    wait_for(
        &mut rt,
        "the hook plan",
        |st| matches!(&st.welcome, Slot::Open(w) if matches!(w.plan, cyber_app::welcome::PlanState::Ready(_))),
    );
    (rt, kept, dismissed)
}

#[test]
fn the_whole_welcome_walk_against_the_real_engine_writes_only_inside_the_scratch_home() {
    let Some(engine) = real_engine() else {
        return;
    };
    let s = Scratch::new(&engine);
    let codex_before = tree(&s.codex);

    let (mut rt, kept, dismissed) = to_hooks(&s);

    assert!(s.installed().is_file());
    let (ok, version) = s.cyber(&s.installed(), &["--version"]);
    assert!(ok && version.starts_with("cyber "), "{version}");
    assert_eq!(
        fs::read_to_string(s.home.join("bin-path")).unwrap().trim(),
        s.installed().to_string_lossy()
    );
    let record: Value =
        serde_json::from_str(&fs::read_to_string(s.home.join("install.json")).unwrap()).unwrap();
    assert!(
        record
            .to_string()
            .contains(&*s.installed().to_string_lossy()),
        "{record}"
    );

    let plan = match &rt.state.welcome {
        Slot::Open(w) => w.plan.clone(),
        _ => unreachable!(),
    };
    let cyber_app::welcome::PlanState::Ready(agents) = plan else {
        unreachable!()
    };
    let ticked: Vec<(&str, bool)> = match &rt.state.welcome {
        Slot::Open(w) => agents
            .iter()
            .zip(&w.agent_ticks)
            .map(|(a, t)| (a.agent.as_str(), *t))
            .collect(),
        _ => unreachable!(),
    };
    assert!(ticked.contains(&("claude-code", true)), "{ticked:?}");
    assert!(
        ticked.iter().any(|(a, t)| *a == "codex" && !t),
        "{ticked:?}"
    );
    assert!(
        !s.claude.join("settings.json").exists(),
        "hooks were written before Install hooks was pressed"
    );
    let claude_file = agents
        .iter()
        .find(|a| a.agent == "claude-code")
        .and_then(|a| {
            a.files
                .iter()
                .find(|f| Path::new(&f.path) == s.claude.join("settings.json"))
        })
        .expect("the plan lists Claude Code's settings file")
        .clone();
    let planned: Value = serde_json::from_str(
        claude_file
            .lines
            .as_deref()
            .expect("a new file carries its entries"),
    )
    .unwrap();
    assert!(
        claude_file.added() >= 1 && claude_file.taken() == 0,
        "{claude_file:?}"
    );
    let claude_row = agents
        .iter()
        .position(|a| a.agent == "claude-code")
        .unwrap();
    let flat = match &rt.state.welcome {
        Slot::Open(w) => w
            .hook_rows()
            .iter()
            .position(|r| matches!(r, cyber_app::welcome::HookRow::File(a, 0) if *a == claude_row))
            .expect("a row for Claude Code's file"),
        _ => unreachable!(),
    };
    press(&mut rt, &format!("welcome/hooks/{flat}/entries"));
    let entries_key = format!("welcome/hooks/{flat}/adds");
    assert!(rt.find(&entries_key).is_some(), "{}", names(&rt));

    press(&mut rt, "welcome/primary");
    wait_for(
        &mut rt,
        "the hooks installed",
        |st| matches!(&st.welcome, Slot::Open(w) if w.delivered.is_some() && !w.delivering),
    );
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Deliver));
    assert!(names(&rt).contains("Hooks installed."), "{}", names(&rt));
    assert!(
        names(&rt).contains("Open a new Claude Code session to see it work."),
        "{}",
        names(&rt)
    );
    press(&mut rt, "welcome/primary");
    at(&mut rt, Step::Schedule);
    assert!(s.launchctl().is_empty(), "{}", s.launchctl());
    press(&mut rt, "welcome/primary");
    at(&mut rt, Step::Done);
    assert!(rt.state.welcome_open(), "the summary comes before Home");
    assert!(names(&rt).contains("Open Cyber"), "{}", names(&rt));
    press(&mut rt, "welcome/primary");
    wait_for(&mut rt, "Welcome to close", |st| !st.welcome_open());
    frame(&mut rt);

    let status = s.event(&["status"], "status");
    assert_eq!(status["state"], "done", "{status}");
    assert_eq!(status["set_up"], true, "{status}");
    let state_file: Value =
        serde_json::from_str(&fs::read_to_string(s.home.join("onboard-state.json")).unwrap())
            .unwrap();
    assert_eq!(state_file["done"], true, "{state_file}");
    assert_eq!(state_file["skipped"], false, "{state_file}");
    assert_eq!(state_file["declined"], json!(["codex"]), "{state_file}");

    let settings = fs::read_to_string(s.claude.join("settings.json")).unwrap();
    let parsed: Value = serde_json::from_str(&settings).unwrap();
    assert!(parsed["hooks"].is_object(), "{settings}");
    assert_eq!(
        planned["hooks"], parsed["hooks"],
        "the entries shown are what was written"
    );
    assert!(
        settings.contains(&*s.installed().to_string_lossy()),
        "the hooks name the bundle or another path, not the placed copy:\n{settings}"
    );
    assert_eq!(
        tree(&s.codex),
        codex_before,
        "Codex's folder changed though Codex was not ticked"
    );
    assert!(!s.codex.join("hooks.json").exists());

    let log = s.launchctl();
    assert!(log.contains("bootstrap") || log.contains("load"), "{log}");
    let plist = s.user.join("Library/LaunchAgents/dev.cyber.ingest.plist");
    assert!(plist.is_file(), "no launchd job in the scratch home");
    assert!(
        fs::read_to_string(&plist)
            .unwrap()
            .contains(&*s.installed().to_string_lossy()),
        "the schedule names a binary other than the placed copy"
    );

    let preview = s.event(&["preview"], "preview");
    let block = preview.to_string();
    assert!(block.contains(&kept.rule), "{kept:?} missing from {block}");
    for rule in &dismissed {
        assert!(
            !block.contains(&rule.rule),
            "{:?} is in the start block though it was dismissed: {block}",
            rule.title
        );
    }
    let queue = s.event(&["keep", "--list"], "queue");
    assert_eq!(queue["waiting"], json!([]), "{queue}");

    let (_, doctor) = s.cyber(&s.installed(), &["doctor"]);
    let line = |name: &str| {
        doctor
            .lines()
            .find(|l| l.starts_with(name))
            .unwrap_or_else(|| panic!("no {name} line in doctor:\n{doctor}"))
            .to_owned()
    };
    assert!(line("install").contains("| ok |"), "{doctor}");
    assert!(line("bin-path").contains("| ok |"), "{doctor}");
    assert!(line("hooks").contains("| ok |"), "{doctor}");
    assert!(!line("hooks").contains("no cyber hooks"), "{doctor}");

    let prompts = s.prompts();
    assert!(!prompts.is_empty(), "the stub model was never called");
    assert!(prompts.contains("staging database"), "{prompts}");
    assert!(prompts.contains("export button"), "{prompts}");
    assert!(prompts.contains("npm run preview"), "{prompts}");
    assert!(
        prompts.contains("[redacted:"),
        "nothing was redacted: {prompts}"
    );
    for token in &s.planted {
        assert!(
            !prompts.contains(token.as_str()),
            "{token} reached the model"
        );
    }

    assert!(
        s.contained(&s.installed()) && s.contained(&plist),
        "wrote outside the scratch home"
    );
    let home = names(&rt);
    assert!(!home.contains("welcome/"), "Welcome is still on screen");
    assert!(home.contains("Next nightly run at 03:30"), "{home}");
    assert!(home.contains("Hooks: 1 of 2 agents found"), "{home}");
}

#[test]
fn skip_setup_at_install_lands_on_home_and_records_the_skip() {
    let Some(engine) = real_engine() else {
        return;
    };
    let s = Scratch::new(&engine);
    let mut rt = to_install(&s);
    press(&mut rt, "welcome/leave");
    wait_for(&mut rt, "Welcome to close", |st| !st.welcome_open());
    frame(&mut rt);
    assert!(!names(&rt).contains("Add to terminal"));

    let record = s.home.join("onboard-state.json");
    let read =
        || -> Option<Value> { serde_json::from_str(&fs::read_to_string(&record).ok()?).ok() };
    wait_for(&mut rt, "the skip to be recorded", |_| {
        read().is_some_and(|v| v["skipped"] == true)
    });
    let state = read().expect("the skip record");
    assert_eq!(state["skipped"], true, "{state}");
    assert_eq!(state["done"], false, "{state}");
    let (_, said) = s.cyber(&s.bundle, &["onboard", "status"]);
    assert!(said.contains("\"state\":\"skipped\""), "{said}");
    assert!(!s.installed().exists(), "Skip setup placed an engine");
    assert!(!s.claude.join("settings.json").exists());
    assert!(s.launchctl().is_empty());
    assert!(s.prompts().is_empty());
}

#[test]
fn a_quit_mid_flow_resumes_where_onboard_status_says() {
    let Some(engine) = real_engine() else {
        return;
    };
    let s = Scratch::new(&engine);
    let rt = to_keep(&s);
    let first = waiting(&rt);
    assert!(first.len() >= 2, "{first:?}");
    drop(rt);

    let status = s.event(&["status"], "status");
    assert_eq!(status["resume_at"], "keep", "{status}");
    let mut rt = launch(&s);
    assert_eq!(step(&rt.state), Some(Step::Keep), "{}", names(&rt));
    wait_for(
        &mut rt,
        "the drafts",
        |st| matches!(&st.welcome, Slot::Open(w) if w.keep.waiting.is_some()),
    );
    let mut ids: Vec<String> = waiting(&rt).into_iter().map(|w| w.id).collect();
    let mut was: Vec<String> = first.into_iter().map(|w| w.id).collect();
    ids.sort();
    was.sort();
    assert_eq!(ids, was);

    decide_all(&mut rt);
    press(&mut rt, "welcome/primary");
    at(&mut rt, Step::Deliver);
    drop(rt);

    let status = s.event(&["status"], "status");
    assert_eq!(status["resume_at"], "deliver", "{status}");
    let mut rt = launch(&s);
    assert_eq!(step(&rt.state), Some(Step::Deliver), "{}", names(&rt));
    wait_for(
        &mut rt,
        "the hook plan",
        |st| matches!(&st.welcome, Slot::Open(w) if matches!(w.plan, cyber_app::welcome::PlanState::Ready(_))),
    );
    assert!(!s.claude.join("settings.json").exists());
}

#[test]
fn keep_reads_the_real_block_size_and_the_other_n_keeps_the_rest_in_turn() {
    let Some(engine) = real_engine() else {
        return;
    };
    let s = Scratch::new(&engine);
    let mut rt = to_keep(&s);
    let all = waiting(&rt);
    assert!(all.len() >= 2, "{all:?}");
    wait_for(&mut rt, "the block size", |st| {
        st.welcome_shown()
            .is_some_and(|w| w.keep.size.budget.is_some() && w.keep.size.with_current.is_some())
    });
    let budget = rt.state.welcome_shown().unwrap().keep.size.budget.unwrap();
    let cap = s.event(&["preview", "--rules", &all[0].id], "preview");
    assert_eq!(cap["budget"], budget);
    assert_eq!(
        rt.state.welcome_shown().unwrap().keep.size.with_current,
        cap["bytes"].as_u64()
    );

    frame(&mut rt);
    press(&mut rt, "welcome/keep/rest");
    assert!(
        rt.find("welcome/keep/rest-line").is_some(),
        "{}",
        names(&rt)
    );
    press(&mut rt, "welcome/keep/rest/go");
    wait_for(&mut rt, "every draft kept", |st| {
        st.welcome_shown().is_some_and(|w| {
            w.keep.rest.is_none()
                && w.keep.deciding.is_none()
                && w.keep.waiting.as_ref().is_some_and(Vec::is_empty)
        })
    });
    assert_eq!(rt.state.welcome_shown().unwrap().keep.kept, all.len());
    let ids: Vec<String> = all.iter().map(|w| w.id.clone()).collect();
    let block = s.event(&["preview", "--rules", &ids.join(",")], "preview");
    wait_for(&mut rt, "the size after the last keep", |st| {
        st.welcome_shown()
            .is_some_and(|w| w.keep.size.kept == block["bytes"].as_u64())
    });
    assert!(block["bytes"].as_u64().unwrap() > 0, "{block}");
    let queue = s.event(&["keep", "--list"], "queue");
    assert_eq!(queue["waiting"], json!([]), "{queue}");
}
