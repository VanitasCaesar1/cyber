#![allow(clippy::disallowed_methods)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use cyber_app::loadout_edit::Person;
use cyber_app::welcome::{Probe, ReadState, Slot, Step};
use cyber_app::welcome_badge::{self, Engine};
use cyber_app::welcome_name::{FALLBACK, STILL, Typer};
use cyber_app::{State, view};
use cyber_core::hooks::AgentDirs;
use rune::{Env, Key, KeyEvent, Mods, Runtime};
use serde_json::Value;

const FAKE: &str = r#"#!/bin/sh
dir="$CYBER_HOME/fake"
echo "$@" >> "$dir/args.log"
case "$1 $2" in
  "--version "*) echo "cyber 1.0.0" ;;
  "onboard status") cat "$dir/status.json"; echo '{"event":"end"}' ;;
  "onboard detect") cat "$dir/detect.json"; echo '{"event":"end"}' ;;
  "onboard read")
    reps=',"repositories":2'
    [ -f "$dir/no-repositories" ] && reps=''
    printf '{"event":"count","files_done":3,"files_total":9,"sessions":3,"corrections":2,"by_agent":{"claude-code":2},"removed":{"provider":3,"email":1},"reached":"2026-11-02T09:00:00Z"%s}\n' "$reps"
    echo '{"event":"repeated","id":1,"quote":"use pnpm, not npm","count":3,"last":"2026-12-08T10:00:00Z","agents":["claude-code"]}'
    if read line; then
      echo "$line" >> "$dir/stdin.log"
      echo '{"event":"confirmed","excluded":0,"sessions":9,"corrections":4}'
      echo '{"event":"end","outcome":"committed","files_done":9,"sessions":9,"corrections":4,"excluded":0}'
    fi
    ;;
  "onboard skip") echo '{"event":"end"}' ;;
  "onboard keep")
    case "$3" in
      --list) cat "$dir/queue.json"; echo '{"event":"end"}' ;;
      --leave|--skip-drafting) echo '{"event":"end"}' ;;
      *)
        if [ -f "$dir/fail-$3" ]; then
          echo '{"event":"error","message":"the note is being written by another Cyber."}'
          exit 1
        fi
        echo '{"event":"decided","waiting":0}'; echo '{"event":"end"}' ;;
    esac
    ;;
  "onboard draft")
    calls=$(cat "$dir/calls")
    if [ "$3" = "--estimate" ]; then
      echo "{\"event\":\"estimate\",\"calls\":$calls,\"command\":[\"claude\",\"-p\",\"--setting-sources\"],\"commands\":{\"draft\":[\"claude\",\"-p\",\"--setting-sources\"],\"review\":[\"reviewer\",\"--strict\"]},\"groups\":[{\"id\":0,\"quote\":\"use pnpm, not npm\",\"sessions\":3,\"evidence\":{\"n\":1,\"evidence\":[{\"action\":\"agent: ran npm install\",\"quote\":\"no, use pnpm here\",\"profile\":\"work\",\"project\":null}],\"notes\":[{\"path\":\"~/CLAUDE.md\",\"headings\":[\"Tooling\"]}]}},{\"id\":1,\"quote\":\"keep the diff small\",\"sessions\":2,\"evidence\":{\"n\":2,\"evidence\":[{\"action\":\"agent: changed 14 files\",\"quote\":\"split this change\",\"profile\":\"work\",\"project\":null}],\"notes\":[]}}],\"model\":{\"found\":true,\"looked_for\":[\"claude\"]}}"
      echo '{"event":"end"}'
    elif [ "$4" != "$(cat "$dir/accepts")" ]; then
      echo "{\"event\":\"error\",\"message\":\"the estimate is $(cat "$dir/accepts") model calls, not $4\"}"
      exit 1
    else
      echo '{"event":"drafted","group":0,"title":"Use pnpm","rule":"Use pnpm, never npm.","scope":"machine"}'
      if [ -f "$dir/slow" ]; then
        if read line; then echo "$line" >> "$dir/stdin.log"; fi
        echo '{"event":"end","confirmed":0,"rejected":0,"no_rule":0,"waiting":1,"calls":1,"failed":false,"stopped":true}'
      else
        echo '{"event":"verdict","group":0,"lesson":"01A","confirmed":true,"reason":"twice"}'
        echo '{"event":"end","confirmed":1,"rejected":0,"no_rule":0,"waiting":0,"calls":2,"failed":false,"stopped":false}'
      fi
    fi
    ;;
  "onboard preview")
    if [ "$3" = "--rules" ]; then
      n=$(echo "$4" | tr ',' '\n' | wc -l | tr -d ' ')
      echo "{\"event\":\"preview\",\"budget\":2000,\"bytes\":$((n * 100)),\"rules\":[],\"text\":\"rules for $4\"}"
    else
      cat "$dir/preview.json"
    fi
    echo '{"event":"end"}' ;;
  "onboard deliver")
    if [ "$3" = "--plan" ]; then cat "$dir/plan.json"; echo '{"event":"end"}'
    elif [ "$3" = "--none" ]; then echo '{"event":"delivered","chosen":[],"declined":[],"removed":[],"replaced":[],"unchanged":[],"written":[]}'; echo '{"event":"end"}'
    else cat "$dir/delivered.json"; echo '{"event":"end"}'; fi
    ;;
  "onboard schedule") echo '{"event":"scheduled","at":null,"jobs":[]}'; echo '{"event":"end"}' ;;
  "config remove"|"config add"|"lessons undo"|"lessons restore"|"hooks uninstall"|"schedule uninstall") echo '{"event":"end"}' ;;
esac
"#;

struct World {
    _tmp: tempfile::TempDir,
    user: PathBuf,
    home: PathBuf,
}

impl World {
    fn fake(&self) -> PathBuf {
        self.home.join("fake")
    }

    fn status(&self, line: &str) {
        let mut v: Value = serde_json::from_str(line).unwrap();
        if v.get("engine").is_none() {
            v["engine"] = serde_json::json!({"version": "1.1.0", "contract": cyber_app::onboard::ONBOARD_CONTRACT});
        }
        fs::write(self.fake().join("status.json"), format!("{v}\n")).unwrap();
    }

    fn put(&self, name: &str, text: &str) {
        fs::write(self.fake().join(name), text).unwrap();
    }

    fn args(&self) -> Vec<String> {
        fs::read_to_string(self.fake().join("args.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn stdin(&self) -> Vec<String> {
        fs::read_to_string(self.fake().join("stdin.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

fn world() -> World {
    let tmp = tempfile::tempdir().unwrap();
    let user = tmp.path().join("user");
    let home = tmp.path().join("home");
    fs::create_dir_all(home.join("fake")).unwrap();
    let bin = user.join(".local/bin/cyber");
    fs::create_dir_all(bin.parent().unwrap()).unwrap();
    fs::write(&bin, FAKE).unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
    let detect = serde_json::json!({
        "event": "detect",
        "agents": [
            {
                "tool": "claude-code",
                "sessions": 6,
                "oldest": "2026-06-14T09:00:00Z",
                "newest": "2026-12-09T08:40:00Z",
                "dirs": [
                    {"path": "/sample/claude-a", "display": "~/claude-a", "profile": "default", "files": 4, "protected": false},
                    {"path": "/sample/claude-b", "display": "~/claude-b", "profile": "work", "files": 2, "protected": true}
                ]
            },
            {
                "tool": "codex",
                "sessions": 3,
                "oldest": "2026-08-02T09:00:00Z",
                "newest": "2026-12-08T17:10:00Z",
                "dirs": [
                    {"path": "/sample/codex", "display": "~/codex", "profile": "default", "files": 3, "protected": false}
                ]
            }
        ],
        "looked_in": []
    });
    fs::write(home.join("fake/detect.json"), format!("{detect}\n")).unwrap();
    fs::write(home.join("fake/calls"), "2").unwrap();
    fs::write(home.join("fake/accepts"), "2").unwrap();
    let queue = serde_json::json!({
        "event": "queue",
        "waiting": [
            {"id": "R1", "title": "Use pnpm", "rule": "Use pnpm, never npm.", "scope": "machine", "sessions": 3, "reviewer": "the same correction twice",
             "evidence": [{"quote": "use pnpm, not npm", "at": "2026-12-08T10:00:00Z", "profile": "default", "project": null, "session": "s1", "ordinal": 2, "action": "a"}]},
            {"id": "R2", "title": "Small diffs", "rule": "Keep the diff small.", "scope": "machine", "sessions": 2, "reviewer": null, "evidence": []},
            {"id": "R3", "title": "No mocks", "rule": "Do not mock the database.", "scope": "machine", "sessions": 2, "reviewer": null, "evidence": []}
        ]
    });
    fs::write(home.join("fake/queue.json"), format!("{queue}\n")).unwrap();
    fs::write(
        home.join("fake/preview.json"),
        "{\"event\":\"preview\",\"rules\":[],\"text\":\"\"}\n",
    )
    .unwrap();
    let entries = |events: &[&str]| -> String {
        let hooks: serde_json::Map<String, Value> = events
            .iter()
            .map(|e| {
                (
                    (*e).to_owned(),
                    serde_json::json!([{"hooks": [{"type": "command", "command": format!("/sample/cyber hook {e}")}]}]),
                )
            })
            .collect();
        serde_json::to_string_pretty(&serde_json::json!({ "hooks": hooks })).unwrap()
    };
    let plan = serde_json::json!({
        "event": "plan",
        "agents": [
            {"agent": "claude-code", "default": true, "sessions": 6, "removes": [],
             "files": [
                {"change": "write", "file": "/sample/claude-a/settings.json", "profile": "default",
                 "lines": entries(&["SessionStart", "UserPromptSubmit"]), "removes": null},
                {"change": "unchanged", "file": "/sample/claude-b/settings.json", "profile": "work",
                 "lines": null, "removes": null}
             ]},
            {"agent": "codex", "default": false, "sessions": 3, "removes": [],
             "files": [{"change": "replace", "file": "/sample/codex/hooks.json", "profile": null,
                        "lines": entries(&["SessionStart"]), "removes": entries(&["SessionEnd"])}]}
        ]
    });
    fs::write(home.join("fake/plan.json"), format!("{plan}\n")).unwrap();
    fs::write(
        home.join("fake/delivered.json"),
        "{\"event\":\"delivered\",\"chosen\":[\"claude-code\"],\"declined\":[],\"removed\":[],\"replaced\":[],\"unchanged\":[],\"written\":[\"/sample/claude-a/settings.json\"]}\n",
    )
    .unwrap();
    World {
        _tmp: tmp,
        user,
        home,
    }
}

fn runtime(w: &World) -> Runtime<State> {
    let state = State {
        home: w.home.clone(),
        dirs: AgentDirs {
            user_home: Some(w.user.clone()),
            claude_config_dir: None,
            codex_home: Some(w.user.join(".codex")),
        },
        person: Person::present(),
        ..State::default()
    };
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

fn frame(rt: &mut Runtime<State>) {
    rt.invalidate();
    rt.frame(1.0 / 60.0);
}

fn wait_for(rt: &mut Runtime<State>, what: &str, mut ok: impl FnMut(&mut State) -> bool) {
    let until = Instant::now() + Duration::from_secs(10);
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

fn key(rt: &mut Runtime<State>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    frame(rt);
}

fn names(rt: &Runtime<State>) -> String {
    rt.accessibility_json().to_string()
}

fn click(rt: &mut Runtime<State>, key: &str) {
    rt.click(key);
    frame(rt);
}

fn has_name(rt: &Runtime<State>, name: &str) -> bool {
    names(rt).contains(&format!("\"{name}\""))
}

fn open_at(w: &World, rt: &mut Runtime<State>, status: &str) {
    w.status(status);
    rt.state.ask_welcome(false);
    wait_for(rt, "the status answer", |s| !s.welcome_asking());
}

const NOT_STARTED: &str = r#"{"event":"status","state":"not_started","resume_at":"install","set_up":false,"declined":[]}"#;
const IN_PROGRESS: &str = r#"{"event":"status","state":"in_progress","step":"detect","resume_at":"detect","set_up":false,"declined":[]}"#;
const SKIPPED: &str =
    r#"{"event":"status","state":"skipped","resume_at":"install","set_up":false,"declined":[]}"#;
const DONE: &str =
    r#"{"event":"status","state":"done","resume_at":"schedule","set_up":true,"declined":[]}"#;
const SET_UP_BY_CLI: &str =
    r#"{"event":"status","state":"not_started","resume_at":"install","set_up":true,"declined":[]}"#;

#[test]
fn the_window_opens_on_welcome_when_setup_is_not_started_or_in_progress() {
    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, NOT_STARTED);
    assert_eq!(step(&rt.state), Some(Step::Hello));
    assert!(rt.find("welcome/top-bar").is_some());
    assert!(!names(&rt).contains("Sections"));

    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, IN_PROGRESS);
    assert_eq!(step(&rt.state), Some(Step::Detect));
}

#[test]
fn the_window_opens_on_home_when_setup_was_skipped_done_or_made_by_the_cli() {
    for status in [SKIPPED, DONE, SET_UP_BY_CLI] {
        let w = world();
        let mut rt = runtime(&w);
        open_at(&w, &mut rt, status);
        assert!(!rt.state.welcome_open(), "{status}");
        frame(&mut rt);
        assert!(!names(&rt).contains("Setup steps"), "{status}");
        assert_eq!(w.args().first().map(String::as_str), Some("onboard status"));
    }
}

#[test]
fn the_confirm_on_stdin_carries_only_the_ticked_folders() {
    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, NOT_STARTED);
    rt.state.welcome_primary();
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Install));
    wait_for(
        &mut rt,
        "the engine's version",
        |s| matches!(&s.welcome, Slot::Open(w) if w.engine.as_ref().is_some_and(|e| e.version.is_some())),
    );
    rt.state.welcome_primary();
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Detect));
    wait_for(&mut rt, "the read to start", |s| {
        matches!(&s.welcome, Slot::Open(w)
            if matches!(w.detect, Probe::Ready(_)) && matches!(w.read, ReadState::Running))
    });
    rt.state.welcome_toggle(1);
    frame(&mut rt);
    assert!(rt.state.welcome_primary());
    wait_for(&mut rt, "the confirm", |_| !w.stdin().is_empty());
    let sent: Value = serde_json::from_str(&w.stdin()[0]).unwrap();
    assert_eq!(
        sent,
        serde_json::json!({"confirm": ["/sample/claude-a", "/sample/codex"]})
    );
    assert_eq!(w.stdin().len(), 1);
}

#[test]
fn skip_setup_runs_skip_and_opens_home() {
    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, NOT_STARTED);
    assert!(rt.state.welcome_leave());
    frame(&mut rt);
    wait_for(&mut rt, "skip to run", |_| {
        w.args().iter().any(|a| a == "onboard skip")
    });
    assert!(!rt.state.welcome_open());
    frame(&mut rt);
    assert!(!names(&rt).contains("Setup steps"));
}

#[test]
fn skip_setup_before_an_engine_is_placed_runs_skip_with_the_bundled_one() {
    let w = world();
    let mut rt = runtime(&w);
    at_install_with_no_engine(&w, &mut rt);
    assert!(rt.state.welcome_leave());
    wait_for(&mut rt, "skip to run", |_| {
        w.args().iter().any(|a| a == "onboard skip")
    });
    assert!(!rt.state.welcome_open());
    assert!(installs(&w).is_empty());
    assert!(!w.user.join(".local/bin/cyber").exists());
}

#[test]
fn skip_setup_on_detect_abandons_the_running_read_first() {
    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, IN_PROGRESS);
    wait_for(
        &mut rt,
        "the read to start",
        |s| matches!(&s.welcome, Slot::Open(w) if matches!(w.read, ReadState::Running)),
    );
    assert!(rt.state.welcome_leave());
    wait_for(&mut rt, "skip to run", |_| {
        w.args().iter().any(|a| a == "onboard skip")
    });
    let sent: Vec<Value> = w
        .stdin()
        .iter()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(sent, vec![serde_json::json!({"abandon": true})]);
}

#[test]
fn a_second_press_during_the_step_motion_is_ignored() {
    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, NOT_STARTED);
    assert!(rt.state.welcome_primary());
    assert!(!rt.state.welcome_primary());
    key(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Install));
    assert!(count(&w, "onboard detect") <= 1, "{:?}", w.args());
}

#[test]
fn return_presses_the_primary_on_hello_but_not_on_index() {
    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, NOT_STARTED);
    key(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Install));

    let w = world();
    let mut rt = runtime(&w);
    let index = r#"{"event":"status","state":"in_progress","step":"index","resume_at":"index","set_up":false,"declined":[]}"#;
    open_at(&w, &mut rt, index);
    assert_eq!(step(&rt.state), Some(Step::Index));
    wait_for(
        &mut rt,
        "the read to end",
        |s| matches!(&s.welcome, Slot::Open(w) if w.reading.ended),
    );
    wait_for(
        &mut rt,
        "the estimate",
        |s| matches!(&s.welcome, Slot::Open(w) if w.estimate.is_some()),
    );
    key(&mut rt, Key::Enter);
    settle(&mut rt);
    assert!(rt.state.welcome_open());
    assert_eq!(step(&rt.state), Some(Step::Index));
}

const AT_INDEX: &str = r#"{"event":"status","state":"in_progress","step":"index","resume_at":"index","set_up":true,"declined":[]}"#;
const AT_KEEP: &str = r#"{"event":"status","state":"in_progress","step":"keep","resume_at":"keep","set_up":true,"declined":[]}"#;
const AT_DELIVER: &str = r#"{"event":"status","state":"in_progress","step":"deliver","resume_at":"deliver","set_up":true,"declined":[]}"#;
const AT_SCHEDULE: &str = r#"{"event":"status","state":"in_progress","step":"schedule","resume_at":"schedule","set_up":true,"declined":[]}"#;

fn ran(w: &World, line: &str) -> bool {
    w.args().iter().any(|a| a == line)
}

fn at_estimate(w: &World, rt: &mut Runtime<State>) {
    open_at(w, rt, AT_INDEX);
    wait_for(
        rt,
        "the estimate",
        |s| matches!(&s.welcome, Slot::Open(w) if w.estimate.is_some() && w.reading.ended),
    );
}

#[test]
fn read_shows_the_consent_nowhere_and_draft_opens_draft_without_sending() {
    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, AT_INDEX);
    assert!(
        !rt.state.welcome_primary(),
        "draft is off until the estimate is in"
    );
    wait_for(
        &mut rt,
        "the estimate",
        |s| matches!(&s.welcome, Slot::Open(w) if w.estimate.is_some() && w.reading.ended),
    );
    frame(&mut rt);
    let tree = names(&rt);
    assert!(!tree.contains("redaction is pattern matching"), "{tree}");
    assert!(!tree.contains("about 2 calls"), "{tree}");
    assert!(has_name(&rt, "Draft"), "{tree}");
    assert!(rt.state.welcome_primary());
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Draft));
    std::thread::sleep(Duration::from_millis(300));
    frame(&mut rt);
    assert!(!ran(&w, "onboard draft --calls 2"), "{:?}", w.args());
    assert!(
        !w.stdin().iter().any(|l| l.contains("stop")),
        "{:?}",
        w.stdin()
    );
    let tree = names(&rt);
    assert!(
        tree.contains("Drafts can be wrong, and redaction is pattern matching."),
        "{tree}"
    );
    assert!(tree.contains("about 2 calls"), "{tree}");
    assert!(tree.contains("claude -p"));
    assert!(has_name(&rt, "Start drafting"));
    assert!(has_name(&rt, "Skip drafting"));
}

#[test]
fn start_drafting_is_the_press_that_sends_and_its_leave_becomes_stop_drafting() {
    let w = world();
    let mut rt = runtime(&w);
    at_estimate(&w, &mut rt);
    assert!(rt.state.welcome_primary());
    settle(&mut rt);
    assert!(!ran(&w, "onboard draft --calls 2"));
    assert!(rt.state.welcome_primary());
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Draft));
    wait_for(
        &mut rt,
        "the drafting to end",
        |s| matches!(&s.welcome, Slot::Open(w) if w.drafting.end.is_some()),
    );
    assert!(ran(&w, "onboard draft --calls 2"));
    frame(&mut rt);
    let tree = names(&rt);
    assert!(
        tree.contains("Use pnpm") && tree.contains("Confirmed"),
        "{tree}"
    );
}

fn at_draft(w: &World, rt: &mut Runtime<State>) {
    at_estimate(w, rt);
    assert!(rt.state.welcome_primary());
    settle(rt);
    assert_eq!(step(&rt.state), Some(Step::Draft));
}

#[test]
fn draft_shows_the_first_groups_evidence_the_two_commands_and_the_rest_on_show_all() {
    let w = world();
    let mut rt = runtime(&w);
    at_draft(&w, &mut rt);
    frame(&mut rt);
    let tree = names(&rt);
    assert!(tree.contains("no, use pnpm here"), "{tree}");
    assert!(tree.contains("ran npm install"), "{tree}");
    assert!(tree.contains("~/CLAUDE.md"), "{tree}");
    assert!(!tree.contains("split this change"), "{tree}");
    assert!(tree.contains("claude -p --setting-sources"), "{tree}");
    assert!(tree.contains("reviewer --strict"), "{tree}");
    assert!(tree.contains("Show all 2 groups"), "{tree}");
    let before = w.stdin().len();
    click(&mut rt, "welcome/draft/show-all");
    let tree = names(&rt);
    assert!(tree.contains("split this change"), "{tree}");
    assert_eq!(w.stdin().len(), before);
    assert!(!ran(&w, "onboard draft --calls 2"));
}

#[test]
fn start_drafting_is_disabled_until_the_estimate_lands() {
    use cyber_app::onboard::Estimate;
    let w = world();
    let mut rt = runtime(&w);
    let mut draft = cyber_app::welcome::Welcome::at(Step::Draft);
    draft.draft_offered = true;
    rt.state.welcome = Slot::Open(Box::new(draft));
    frame(&mut rt);
    assert!(disabled(&rt, "Start drafting"));
    assert!(!rt.state.welcome_primary());
    assert!(!ran(&w, "onboard draft --calls 2"));
    let line = r#"{"event":"estimate","calls":2,"command":["claude","-p"],"commands":{"draft":["claude","-p"],"review":["claude","-p"]},"groups":[],"model":{"found":true,"looked_for":["claude"]}}"#;
    if let Slot::Open(w) = &mut rt.state.welcome {
        w.estimate = Estimate::parse(line);
    }
    frame(&mut rt);
    assert!(!disabled(&rt, "Start drafting"));
    assert!(rt.state.welcome_primary());
    settle(&mut rt);
    wait_for(&mut rt, "the draft to start", |_| {
        ran(&w, "onboard draft --calls 2")
    });
}

#[test]
fn return_presses_nothing_on_draft() {
    let w = world();
    let mut rt = runtime(&w);
    at_draft(&w, &mut rt);
    frame(&mut rt);
    let before = w.stdin().len();
    assert!(rt.find("welcome/primary/return").is_none());
    key(&mut rt, Key::Enter);
    settle(&mut rt);
    std::thread::sleep(Duration::from_millis(200));
    frame(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Draft));
    assert!(!ran(&w, "onboard draft --calls 2"), "{:?}", w.args());
    assert_eq!(w.stdin().len(), before);
}

#[test]
fn skip_drafting_on_draft_before_the_press_records_the_skip_and_sends_nothing() {
    let w = world();
    let mut rt = runtime(&w);
    at_draft(&w, &mut rt);
    assert!(rt.state.welcome_leave());
    wait_for(&mut rt, "hooks", |s| step(s) == Some(Step::Deliver));
    assert!(ran(&w, "onboard keep --skip-drafting"), "{:?}", w.args());
    assert!(!ran(&w, "onboard draft --calls 2"));
}

#[test]
fn read_shows_the_removed_line_from_the_event_and_hides_it_when_nothing_was_removed() {
    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, AT_INDEX);
    wait_for(
        &mut rt,
        "the count",
        |s| matches!(&s.welcome, Slot::Open(w) if !w.reading.removed.is_empty()),
    );
    frame(&mut rt);
    assert!(
        has_name(&rt, "Removed before indexing: 3 API keys, 1 email."),
        "{}",
        names(&rt)
    );
    if let Slot::Open(w) = &mut rt.state.welcome {
        w.reading.removed.clear();
    }
    frame(&mut rt);
    assert!(!names(&rt).contains("Removed before indexing"));
}

#[test]
fn read_shows_repositories_as_the_third_tile_when_the_engine_counts_them() {
    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, AT_INDEX);
    wait_for(
        &mut rt,
        "the count",
        |s| matches!(&s.welcome, Slot::Open(w) if w.reading.repositories.is_some()),
    );
    frame(&mut rt);
    assert_eq!(
        name_of(&rt, "welcome/tile/repositories").as_deref(),
        Some("2 repositories")
    );
    assert!(rt.find("welcome/tile/agents").is_none(), "{}", names(&rt));
}

#[test]
fn read_keeps_the_agents_tile_when_the_engine_sends_no_repositories() {
    let w = world();
    w.put("no-repositories", "");
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, AT_INDEX);
    wait_for(
        &mut rt,
        "the count",
        |s| matches!(&s.welcome, Slot::Open(w) if w.reading.files_total == 9),
    );
    frame(&mut rt);
    assert_eq!(
        name_of(&rt, "welcome/tile/agents").as_deref(),
        Some("1 agent")
    );
    assert!(rt.find("welcome/tile/repositories").is_none());
}

#[test]
fn a_refused_draft_shows_its_error_and_try_again_asks_for_the_estimate_again() {
    let w = world();
    let mut rt = runtime(&w);
    at_draft(&w, &mut rt);
    w.put("accepts", "3");
    assert!(rt.state.welcome_primary());
    settle(&mut rt);
    wait_for(
        &mut rt,
        "the refusal",
        |s| matches!(&s.welcome, Slot::Open(w) if w.drafting.failed.is_some()),
    );
    frame(&mut rt);
    let tree = names(&rt);
    assert!(
        tree.contains("the estimate is 3 model calls, not 2"),
        "{tree}"
    );
    assert!(rt.find("welcome/draft/retry").is_some());
    assert!(
        !rt.state.welcome_primary(),
        "review drafts waits for a good run"
    );
    w.put("calls", "3");
    assert!(rt.state.welcome_try_again());
    wait_for(
        &mut rt,
        "the second draft",
        |s| matches!(&s.welcome, Slot::Open(w) if w.drafting.end.is_some()),
    );
    assert!(ran(&w, "onboard draft --calls 3"), "{:?}", w.args());
}

#[test]
fn stop_drafting_sends_stop_and_goes_to_keep() {
    let w = world();
    w.put("slow", "");
    let mut rt = runtime(&w);
    at_draft(&w, &mut rt);
    assert!(rt.state.welcome_primary());
    settle(&mut rt);
    frame(&mut rt);
    wait_for(
        &mut rt,
        "the first draft",
        |s| matches!(&s.welcome, Slot::Open(w) if !w.drafting.drafts.is_empty()),
    );
    frame(&mut rt);
    assert!(has_name(&rt, "Stop drafting"), "{}", names(&rt));
    assert!(!has_name(&rt, "Skip drafting"));
    assert!(rt.state.welcome_leave());
    wait_for(&mut rt, "keep", |s| step(s) == Some(Step::Keep));
    settle(&mut rt);
    assert_eq!(
        w.stdin().last().map(String::as_str),
        Some(r#"{"stop":true}"#)
    );
    wait_for(
        &mut rt,
        "the queue",
        |s| matches!(&s.welcome, Slot::Open(w) if w.keep.waiting.is_some()),
    );
    assert!(ran(&w, "onboard keep --list"));
    wait_for(&mut rt, "the block size", |_| {
        ran(&w, "onboard preview --rules R1")
    });
}

fn at_keep(w: &World, rt: &mut Runtime<State>) {
    open_at(w, rt, AT_KEEP);
    wait_for(
        rt,
        "the queue",
        |s| matches!(&s.welcome, Slot::Open(w) if w.keep.waiting.is_some()),
    );
    frame(rt);
}

fn decided(rt: &mut Runtime<State>, n: usize) {
    wait_for(rt, "the decision", |s| {
        matches!(&s.welcome, Slot::Open(w) if w.keep.deciding.is_none()
            && w.keep.kept + w.keep.dismissed == n)
    });
}

#[test]
fn keep_shows_one_draft_with_its_place_and_keep_edit_and_dismiss_run_their_commands() {
    let w = world();
    let mut rt = runtime(&w);
    at_keep(&w, &mut rt);
    let tree = names(&rt);
    assert!(
        tree.contains("Rule 1 of 3") && tree.contains("Use pnpm, never npm."),
        "{tree}"
    );
    assert!(
        rt.find("welcome/keep/R1/evidence").is_some(),
        "its evidence shows"
    );
    assert!(rt.state.welcome_decide(cyber_app::welcome::How::Keep));
    frame(&mut rt);
    assert!(
        names(&rt).contains("- Use pnpm, never npm."),
        "the start block grows in the same frame"
    );
    decided(&mut rt, 1);
    assert!(ran(&w, "onboard keep R1 --keep"));
    frame(&mut rt);
    assert!(names(&rt).contains("Rule 2 of 3"));

    assert!(rt.state.welcome_edit());
    frame(&mut rt);
    assert!(rt.find("welcome/edit/title").is_some());
    if let Some(t) = rt.state.welcome_edit_title() {
        t.text = "Tiny diffs".to_owned();
    }
    if let Some(r) = rt.state.welcome_edit_rule() {
        r.text = "Keep every diff tiny.".to_owned();
    }
    assert!(rt.state.welcome_decide(cyber_app::welcome::How::Edit));
    decided(&mut rt, 2);
    assert!(
        ran(
            &w,
            "onboard keep R2 --edit Tiny diffs Keep every diff tiny."
        ),
        "{:?}",
        w.args()
    );

    assert!(rt.state.welcome_decide(cyber_app::welcome::How::Dismiss));
    decided(&mut rt, 3);
    assert!(ran(&w, "onboard keep R3 --dismiss"));
    frame(&mut rt);
    let tree = names(&rt);
    assert!(tree.contains("All decided"), "{tree}");
    assert!(tree.contains("2 kept, 1 dismissed"));
}

#[test]
fn escape_closes_the_edit_sheet_before_anything_else_and_return_does_not_press_under_it() {
    let w = world();
    let mut rt = runtime(&w);
    at_keep(&w, &mut rt);
    assert!(rt.state.welcome_edit());
    frame(&mut rt);
    key(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Keep));
    key(&mut rt, Key::Escape);
    frame(&mut rt);
    assert!(rt.find("welcome/edit/title").is_none());
    assert_eq!(step(&rt.state), Some(Step::Keep));
    key(&mut rt, Key::Escape);
    settle(&mut rt);
    assert_eq!(
        step(&rt.state),
        Some(Step::Draft),
        "with the sheet closed, esc goes back"
    );
}

#[test]
fn review_hooks_leaves_undecided_drafts_pending_and_opens_deliver() {
    let w = world();
    let mut rt = runtime(&w);
    at_keep(&w, &mut rt);
    key(&mut rt, Key::Enter);
    wait_for(&mut rt, "deliver", |s| step(s) == Some(Step::Deliver));
    assert!(ran(&w, "onboard keep --leave"));
    assert!(!ran(&w, "onboard keep --skip-drafting"));
    assert!(!ran(&w, "onboard keep R1 --dismiss"));
    wait_for(
        &mut rt,
        "the plan",
        |s| matches!(&s.welcome, Slot::Open(w) if matches!(w.plan, cyber_app::welcome::PlanState::Ready(_))),
    );
    assert!(ran(&w, "onboard deliver --plan"));
}

fn at_deliver(w: &World, rt: &mut Runtime<State>) {
    open_at(w, rt, AT_DELIVER);
    wait_for(
        rt,
        "the plan",
        |s| matches!(&s.welcome, Slot::Open(w) if matches!(w.plan, cyber_app::welcome::PlanState::Ready(_))),
    );
    settle(rt);
    frame(rt);
}

#[test]
fn deliver_ticks_the_default_agent_and_install_hooks_names_it() {
    let w = world();
    let mut rt = runtime(&w);
    at_deliver(&w, &mut rt);
    let ticks = match &rt.state.welcome {
        Slot::Open(w) => w.agent_ticks.clone(),
        _ => unreachable!(),
    };
    assert_eq!(ticks, [true, false]);
    let tree = names(&rt);
    assert!(tree.contains("/sample/claude-a/settings.json"), "{tree}");
    assert!(rt.state.welcome_toggle_agent(1));
    assert!(rt.state.welcome_toggle_agent(0));
    assert!(rt.state.welcome_toggle_agent(0));
    assert!(rt.state.welcome_primary());
    wait_for(
        &mut rt,
        "the hooks installed",
        |s| matches!(&s.welcome, Slot::Open(w) if w.delivered.is_some() && !w.delivering),
    );
    assert!(
        ran(&w, "onboard deliver --agent claude-code --agent codex"),
        "{:?}",
        w.args()
    );
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Deliver));
    assert!(names(&rt).contains("Hooks installed."));
    let installs = "onboard deliver --agent claude-code --agent codex";
    assert_eq!(count(&w, installs), 1);
    assert!(rt.state.welcome_primary());
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Schedule));
    assert_eq!(count(&w, installs), 1);
}

#[test]
fn skip_hooks_installs_none_and_removals_are_shown_before_going_on() {
    let w = world();
    let mut rt = runtime(&w);
    at_deliver(&w, &mut rt);
    assert!(rt.state.welcome_leave());
    wait_for(&mut rt, "schedule", |s| step(s) == Some(Step::Schedule));
    assert!(ran(&w, "onboard deliver --none"));

    let w = world();
    w.put(
        "delivered.json",
        "{\"event\":\"delivered\",\"chosen\":[\"claude-code\"],\"declined\":[],\"removed\":[\"/sample/left-out/settings.json\"],\"replaced\":[],\"unchanged\":[],\"written\":[\"/sample/claude-a/settings.json\"]}\n",
    );
    let mut rt = runtime(&w);
    at_deliver(&w, &mut rt);
    assert!(rt.state.welcome_primary());
    wait_for(
        &mut rt,
        "the result",
        |s| matches!(&s.welcome, Slot::Open(w) if w.delivered.is_some() && !w.delivering),
    );
    settle(&mut rt);
    frame(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Deliver));
    assert!(names(&rt).contains("/sample/left-out/settings.json"));
    assert!(rt.state.welcome_primary());
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Schedule));
}

#[test]
fn return_presses_nothing_on_deliver_or_schedule() {
    let w = world();
    let mut rt = runtime(&w);
    at_deliver(&w, &mut rt);
    key(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Deliver));
    assert!(
        !w.args()
            .iter()
            .any(|a| a.starts_with("onboard deliver --agent"))
    );

    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, AT_SCHEDULE);
    settle(&mut rt);
    key(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Schedule));
    assert!(!w.args().iter().any(|a| a.starts_with("onboard schedule")));
}

#[test]
fn run_nightly_schedules_at_the_time_and_skip_schedule_skips_and_both_open_home() {
    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, AT_SCHEDULE);
    settle(&mut rt);
    frame(&mut rt);
    assert!(names(&rt).contains(
        "Each night Cyber reads the day’s sessions and drafts what’s new. They wait in Needs you."
    ));
    assert!(rt.state.welcome_primary());
    wait_for(&mut rt, "you're set", |s| step(s) == Some(Step::Done));
    settle(&mut rt);
    assert!(rt.state.welcome_open(), "the summary comes before home");
    assert!(ran(&w, "onboard schedule --at 03:30"));
    assert!(rt.state.welcome_primary());
    assert!(!rt.state.welcome_open());

    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, AT_SCHEDULE);
    settle(&mut rt);
    if let Some(t) = rt.state.welcome_night() {
        t.text = "02:15".to_owned();
    }
    frame(&mut rt);
    assert!(rt.state.welcome_primary());
    wait_for(&mut rt, "you're set", |s| step(s) == Some(Step::Done));
    settle(&mut rt);
    assert!(ran(&w, "onboard schedule --at 02:15"));
    assert!(rt.state.welcome_primary());
    assert!(!rt.state.welcome_open());

    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, AT_SCHEDULE);
    settle(&mut rt);
    if let Some(t) = rt.state.welcome_night() {
        t.text = "25:99".to_owned();
    }
    frame(&mut rt);
    assert!(
        !rt.state.welcome_primary(),
        "a time that is not a time is refused"
    );
    assert!(rt.state.welcome_leave());
    wait_for(&mut rt, "you're set", |s| step(s) == Some(Step::Done));
    settle(&mut rt);
    assert!(ran(&w, "onboard schedule --skip"));
    assert!(rt.state.welcome_primary());
    assert!(!rt.state.welcome_open());
    assert!(
        !w.args()
            .iter()
            .any(|a| a.starts_with("onboard schedule --at"))
    );
}

#[test]
fn run_welcome_again_opens_hello_and_include_removes_the_folder_through_the_cli() {
    let w = world();
    let mut rt = runtime(&w);
    rt.state.welcome_again();
    frame(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Hello));
    assert!(rt.find("welcome/top-bar").is_some());

    let w = world();
    let mut rt = runtime(&w);
    assert!(
        rt.state
            .include_folder(&["~/.claude-work/projects".to_owned()])
    );
    wait_for(&mut rt, "the removal", |_| {
        w.args().iter().any(|a| a.starts_with("config remove"))
    });
    assert!(ran(
        &w,
        "config remove exclude_roots ~/.claude-work/projects --yes"
    ));
}

#[test]
fn hello_shows_an_example_of_what_cyber_finds_and_never_a_loading_skeleton() {
    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, NOT_STARTED);
    settle(&mut rt);
    frame(&mut rt);
    let tree = names(&rt);
    assert!(tree.contains("An example of what Cyber finds"), "{tree}");
    assert!(rt.find("welcome/hello/example").is_some());
}

#[test]
fn skip_drafting_at_index_records_the_skip_and_opens_deliver() {
    let w = world();
    let mut rt = runtime(&w);
    at_estimate(&w, &mut rt);
    settle(&mut rt);
    assert!(rt.state.welcome_leave());
    wait_for(&mut rt, "deliver", |s| step(s) == Some(Step::Deliver));
    assert!(ran(&w, "onboard keep --skip-drafting"), "{:?}", w.args());
    assert!(!ran(&w, "onboard keep --leave"));
}

#[test]
fn skip_drafting_with_nothing_to_draft_is_a_plain_leave() {
    let w = world();
    w.put("calls", "0");
    let mut rt = runtime(&w);
    at_estimate(&w, &mut rt);
    settle(&mut rt);
    assert!(rt.state.welcome_leave());
    wait_for(&mut rt, "deliver", |s| step(s) == Some(Step::Deliver));
    assert!(ran(&w, "onboard keep --leave"), "{:?}", w.args());
    assert!(!ran(&w, "onboard keep --skip-drafting"));
}

fn skipped_home(w: &World, model: &str) {
    fs::write(
        w.home.join("config.toml"),
        format!("transcript_roots = []\nmodel_command = [\"{model}\"]\n"),
    )
    .unwrap();
    fs::write(
        w.home.join("onboard-state.json"),
        "{\"step\":\"schedule\",\"skipped\":false,\"done\":true,\"drafting_skipped\":true}\n",
    )
    .unwrap();
}

fn home_needs(rt: &mut Runtime<State>) {
    rt.state.section = cyber_app::shell::Section::Home;
    rt.state.load_now();
    rt.state.home_view.tab = Some(cyber_app::home::Tab::NeedsYou);
    frame(rt);
}

#[test]
fn the_draft_rules_need_reopens_welcome_at_index_and_reads_the_estimate() {
    let w = world();
    skipped_home(&w, "sh");
    let mut rt = runtime(&w);
    home_needs(&mut rt);
    assert!(has_name(&rt, "Draft rules"), "{}", names(&rt));
    click(&mut rt, "need/draft-rules/act");
    wait_for(&mut rt, "welcome at index", |s| {
        step(s) == Some(Step::Index)
    });
    wait_for(
        &mut rt,
        "the estimate",
        |s| matches!(&s.welcome, Slot::Open(w) if w.estimate.is_some() && w.reading.ended),
    );
    assert!(ran(&w, "onboard draft --estimate"), "{:?}", w.args());
    assert!(rt.state.welcome_primary());
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Draft));
}

#[test]
fn the_draft_rules_need_does_nothing_while_welcome_is_already_open() {
    let w = world();
    skipped_home(&w, "sh");
    let mut rt = runtime(&w);
    home_needs(&mut rt);
    rt.state.draft_rules_again();
    wait_for(&mut rt, "welcome at index", |s| {
        step(s) == Some(Step::Index)
    });
    wait_for(
        &mut rt,
        "the estimate",
        |s| matches!(&s.welcome, Slot::Open(w) if w.estimate.is_some() && w.reading.ended),
    );
    let before = w.args().len();
    rt.state.draft_rules_again();
    frame(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Index));
    assert_eq!(w.args().len(), before);
}

const AT_DRAFT: &str = r#"{"event":"status","state":"in_progress","step":"draft","resume_at":"draft","set_up":true,"declined":[]}"#;

fn cmd_key(rt: &mut Runtime<State>, key: Key) -> bool {
    let ev = KeyEvent {
        key,
        mods: Mods {
            cmd: true,
            ..Mods::default()
        },
    };
    rt.state.welcome_key(&ev)
}

#[test]
fn index_shows_why_a_resume_failed_and_look_again_tries_it_again() {
    let w = world();
    w.put(
        "detect.json",
        "{\"event\":\"error\",\"message\":\"unrecognized subcommand 'onboard'\"}\n",
    );
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, AT_INDEX);
    wait_for(
        &mut rt,
        "the failure",
        |s| matches!(&s.welcome, Slot::Open(w) if matches!(w.detect, Probe::Failed(_))),
    );
    frame(&mut rt);
    let tree = names(&rt);
    assert!(tree.contains("unrecognized subcommand 'onboard'"), "{tree}");
    assert!(!tree.contains("Starting to read."), "{tree}");
    assert!(rt.find("welcome/look-again").is_some());
    assert!(!rt.state.welcome_primary());

    let fresh = world();
    let detect = fs::read_to_string(fresh.fake().join("detect.json")).unwrap();
    w.put("detect.json", &detect);
    assert!(rt.state.welcome_look_again());
    wait_for(
        &mut rt,
        "the estimate",
        |s| matches!(&s.welcome, Slot::Open(w) if w.estimate.is_some() && w.reading.ended),
    );
}

#[test]
fn index_shows_no_agents_found_when_the_resume_finds_none() {
    let w = world();
    w.put(
        "detect.json",
        "{\"event\":\"detect\",\"agents\":[],\"looked_in\":[\"~/.claude\",\"~/.codex\"]}\n",
    );
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, AT_INDEX);
    wait_for(
        &mut rt,
        "the empty answer",
        |s| matches!(&s.welcome, Slot::Open(w) if w.nothing_found()),
    );
    frame(&mut rt);
    let tree = names(&rt);
    assert!(tree.contains("No agents found"), "{tree}");
    assert!(!tree.contains("Starting to read."), "{tree}");
    assert!(rt.find("welcome/look-again").is_some());
    assert!(!ran(&w, "onboard read"));
}

#[test]
fn skip_drafting_waits_for_the_estimate() {
    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, AT_INDEX);
    assert!(!rt.state.welcome_leave());
    assert!(!ran(&w, "onboard keep --leave"));
    assert!(!ran(&w, "onboard keep --skip-drafting"));
    wait_for(
        &mut rt,
        "the estimate",
        |s| matches!(&s.welcome, Slot::Open(w) if w.estimate.is_some() && w.reading.ended),
    );
    assert!(rt.state.welcome_leave());
    wait_for(&mut rt, "deliver", |s| step(s) == Some(Step::Deliver));
    assert!(ran(&w, "onboard keep --skip-drafting"), "{:?}", w.args());
    assert!(!ran(&w, "onboard keep --leave"));
}

#[test]
fn skip_schedule_runs_once_however_often_it_is_pressed() {
    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, AT_SCHEDULE);
    settle(&mut rt);
    assert!(rt.state.welcome_leave());
    assert!(!rt.state.welcome_leave());
    assert!(!rt.state.welcome_primary());
    wait_for(&mut rt, "you're set", |s| step(s) == Some(Step::Done));
    settle(&mut rt);
    assert!(rt.state.welcome_primary());
    assert!(!rt.state.welcome_open());
    let skips = w
        .args()
        .iter()
        .filter(|a| a.starts_with("onboard schedule"))
        .count();
    assert_eq!(skips, 1, "{:?}", w.args());
}

#[test]
fn install_without_an_engine_does_not_say_cyber_is_installed() {
    let w = world();
    let mut rt = runtime(&w);
    rt.state.welcome = Slot::Open(Box::new(cyber_app::welcome::Welcome::at(Step::Install)));
    frame(&mut rt);
    let tree = names(&rt);
    assert!(tree.contains("Cyber isn't installed."), "{tree}");
    assert!(!tree.contains("Cyber is installed."), "{tree}");
}

#[test]
fn a_delivery_with_no_removals_does_not_claim_removals() {
    let w = world();
    let mut rt = runtime(&w);
    let mut open = cyber_app::welcome::Welcome::at(Step::Deliver);
    open.plan = cyber_app::welcome::PlanState::Ready(Vec::new());
    open.delivered = Some(cyber_app::onboard::Delivered {
        agents: vec!["claude-code".to_owned()],
        chosen: vec!["Claude Code".to_owned()],
        written: vec!["/sample/claude-a/settings.json".to_owned()],
        removed: Vec::new(),
    });
    rt.state.welcome = Slot::Open(Box::new(open));
    frame(&mut rt);
    let tree = names(&rt);
    assert!(tree.contains("Hooks installed."), "{tree}");
    assert!(!tree.contains("took its hooks out"), "{tree}");
    assert!(tree.contains("Cyber wrote 1 file."), "{tree}");
}

#[test]
fn keep_resumed_with_no_drafts_does_not_say_what_it_cannot_know() {
    let w = world();
    w.put("queue.json", "{\"event\":\"queue\",\"waiting\":[]}\n");
    let mut rt = runtime(&w);
    at_keep(&w, &mut rt);
    let tree = names(&rt);
    assert!(tree.contains("No drafts to keep."), "{tree}");
    assert!(
        tree.contains("Only drafts that pass review reach this step."),
        "{tree}"
    );
    assert!(!tree.contains("Every draft was rejected"), "{tree}");
}

#[test]
fn resuming_at_draft_opens_index_so_drafting_can_run_again() {
    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, AT_DRAFT);
    assert_eq!(step(&rt.state), Some(Step::Index));
    wait_for(
        &mut rt,
        "the estimate",
        |s| matches!(&s.welcome, Slot::Open(w) if w.estimate.is_some() && w.reading.ended),
    );
    assert!(rt.state.welcome_primary());
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Draft));
    assert!(!ran(&w, "onboard keep --list"));
}

#[test]
fn command_keys_and_idle_escape_are_left_to_the_app() {
    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, NOT_STARTED);
    assert!(!cmd_key(&mut rt, Key::Text("q".to_owned())));
    assert!(!cmd_key(&mut rt, Key::Text(",".to_owned())));
    assert!(!cmd_key(&mut rt, Key::Enter));
    assert_eq!(step(&rt.state), Some(Step::Hello));
    let esc = KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    };
    assert!(!rt.state.welcome_key(&esc));
    key(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Install));
    assert!(rt.state.welcome_key(&esc));
}

#[test]
fn detect_offers_no_restore_command() {
    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, IN_PROGRESS);
    wait_for(
        &mut rt,
        "the agents",
        |s| matches!(&s.welcome, Slot::Open(w) if matches!(w.detect, Probe::Ready(_))),
    );
    frame(&mut rt);
    let tree = names(&rt);
    assert!(!tree.contains("Restore a backup"), "{tree}");
    assert!(!tree.contains("cyber restore"), "{tree}");
}

fn disabled(rt: &Runtime<State>, name: &str) -> bool {
    fn walk(v: &Value, name: &str) -> bool {
        match v {
            Value::Object(o) => {
                (o.get("name").and_then(Value::as_str) == Some(name)
                    && o.get("states")
                        .and_then(Value::as_array)
                        .is_some_and(|s| s.iter().any(|x| x == "disabled")))
                    || o.values().any(|x| walk(x, name))
            }
            Value::Array(a) => a.iter().any(|x| walk(x, name)),
            _ => false,
        }
    }
    walk(&rt.accessibility_json(), name)
}

fn as_agent(rt: &mut Runtime<State>) {
    rt.state.person = Person {
        agent: Some(("CLAUDECODE", "Claude Code")),
        headless: false,
    };
}

fn nothing_sent(w: &World) -> bool {
    !w.args().iter().any(|a| a.starts_with("onboard"))
}

#[test]
fn return_under_an_agent_sends_nothing_on_detect_draft_and_keep() {
    let w = world();
    let mut rt = runtime(&w);
    as_agent(&mut rt);
    let mut detect = cyber_app::welcome::Welcome::at(Step::Detect);
    detect.detect = Probe::Ready(
        cyber_app::onboard::Detected::parse(
            &fs::read_to_string(w.fake().join("detect.json")).unwrap(),
        )
        .unwrap(),
    );
    detect.ticks = vec![true, true, true];
    detect.read = ReadState::Running;
    detect.read_run = Some(1);
    rt.state.welcome = Slot::Open(Box::new(detect));
    frame(&mut rt);
    key(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Detect));
    assert!(w.stdin().is_empty());

    let mut draft = cyber_app::welcome::Welcome::at(Step::Draft);
    draft.drafting.end = Some(cyber_app::onboard::DraftEnd {
        confirmed: 1,
        rejected: 0,
        no_rule: 0,
        waiting: 0,
        calls: 2,
        failed: false,
        stopped: false,
    });
    rt.state.welcome = Slot::Open(Box::new(draft));
    frame(&mut rt);
    key(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Draft));

    let mut keep = cyber_app::welcome::Welcome::at(Step::Keep);
    keep.keep.waiting = Some(Vec::new());
    rt.state.welcome = Slot::Open(Box::new(keep));
    frame(&mut rt);
    key(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Keep));
    assert!(!rt.state.welcome_leave());
    assert!(!rt.state.welcome_decide(cyber_app::welcome::How::Dismiss));
    assert!(nothing_sent(&w), "{:?}", w.args());
}

#[test]
fn an_agent_cannot_resume_a_read_into_a_confirm_or_skip_a_step() {
    let w = world();
    let mut rt = runtime(&w);
    as_agent(&mut rt);
    open_at(&w, &mut rt, AT_INDEX);
    wait_for(
        &mut rt,
        "the agents",
        |s| matches!(&s.welcome, Slot::Open(w) if matches!(w.detect, Probe::Ready(_)) && w.read_run.is_some()),
    );
    assert!(!rt.state.welcome_leave());
    frame(&mut rt);
    assert!(w.stdin().is_empty(), "{:?}", w.stdin());
    assert!(!ran(&w, "onboard skip"));
}

#[test]
fn the_agent_band_shows_in_welcome_and_hello_still_goes_on() {
    let w = world();
    let mut rt = runtime(&w);
    as_agent(&mut rt);
    open_at(&w, &mut rt, NOT_STARTED);
    frame(&mut rt);
    let tree = names(&rt);
    assert!(
        tree.contains("Opened by Claude Code, so changes are off."),
        "{tree}"
    );
    assert!(rt.find("chrome/agent-notice").is_some());
    key(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Install));
    wait_for(
        &mut rt,
        "the engine's version",
        |s| matches!(&s.welcome, Slot::Open(w) if w.engine.as_ref().is_some_and(|e| e.version.is_some())),
    );
    key(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Detect));
}

#[test]
fn only_welcomes_writing_buttons_are_off_under_an_agent() {
    let w = world();
    let mut rt = runtime(&w);
    as_agent(&mut rt);
    open_at(&w, &mut rt, NOT_STARTED);
    frame(&mut rt);
    assert!(
        !disabled(&rt, "Set up Cyber"),
        "Set up Cyber writes nothing"
    );
    assert!(disabled(&rt, "Skip setup"), "Skip setup records the skip");
}

type Scene = fn(&mut State);

const SCENES: [(&str, Step, Scene); 8] = [
    ("hello", Step::Hello, cyber_app::scenes::welcome_hello),
    ("install", Step::Install, cyber_app::scenes::welcome_install),
    ("detect", Step::Detect, cyber_app::scenes::welcome_detect),
    ("index", Step::Index, cyber_app::scenes::welcome_counting),
    ("draft", Step::Draft, cyber_app::scenes::welcome_draft),
    ("keep", Step::Keep, cyber_app::scenes::welcome_keep),
    ("deliver", Step::Deliver, cyber_app::scenes::welcome_deliver),
    (
        "schedule",
        Step::Schedule,
        cyber_app::scenes::welcome_schedule,
    ),
];

const DONE_SCENES: [(&str, Step, Scene); 4] = [
    (
        "detect-done",
        Step::Detect,
        cyber_app::scenes::welcome_detect_done,
    ),
    (
        "keep-done",
        Step::Keep,
        cyber_app::scenes::welcome_keep_done,
    ),
    (
        "deliver-done",
        Step::Deliver,
        cyber_app::scenes::welcome_deliver_done,
    ),
    (
        "schedule-done",
        Step::Schedule,
        cyber_app::scenes::welcome_schedule_done,
    ),
];

const SIZES: [(f32, f32); 2] = [(1280.0, 760.0), (880.0, 600.0)];

fn column_inner(width: f32) -> f32 {
    let margin = if width >= 1000.0 { 48.0 } else { 32.0 };
    (width - 2.0 * margin).clamp(0.0, 928.0)
}

fn column_right(width: f32) -> f32 {
    (width + column_inner(width)) / 2.0
}

fn scene_at(build: Scene, size: (f32, f32)) -> Runtime<State> {
    let mut state = State {
        home: "/nonexistent-cyber-home".into(),
        dirs: AgentDirs::default(),
        ..State::default()
    };
    build(&mut state);
    let mut rt = Runtime::new(
        state,
        view,
        size,
        Env {
            system_dark: true,
            scale: 1.0,
        },
    );
    rt.frame(0.0);
    frame(&mut rt);
    rt
}

fn rect(rt: &Runtime<State>, key: &str) -> Option<[f32; 4]> {
    rt.presented(key).map(|(r, _)| r)
}

fn node(tree: &Value, key: &str) -> Option<Value> {
    if tree["key"].as_str() == Some(key) {
        return Some(tree.clone());
    }
    tree["children"]
        .as_array()?
        .iter()
        .find_map(|c| node(c, key))
}

fn name_of(rt: &Runtime<State>, key: &str) -> Option<String> {
    node(&rt.accessibility_json(), key)?["name"]
        .as_str()
        .map(str::to_owned)
}

#[test]
fn the_footer_and_its_buttons_sit_at_the_same_frame_on_every_step() {
    for size in SIZES {
        let mut primary: Option<[f32; 4]> = None;
        let mut leave: Option<[f32; 4]> = None;
        for (name, _, build) in SCENES {
            let rt = scene_at(build, size);
            let foot = rect(&rt, "welcome/foot").unwrap_or_else(|| panic!("{name}: no footer"));
            assert_eq!(foot, [0.0, size.1 - 72.0, size.0, 72.0], "{name} {size:?}");
            let p = rect(&rt, "welcome/primary").unwrap_or_else(|| panic!("{name}: no primary"));
            assert_eq!(*primary.get_or_insert(p), p, "{name} {size:?}");
            assert!(
                p[1] >= foot[1] && p[1] + p[3] <= foot[1] + foot[3],
                "{name}"
            );
            if let Some(l) = rect(&rt, "welcome/leave") {
                assert_eq!(*leave.get_or_insert(l), l, "{name} {size:?}");
                assert!(l[0] + l[2] < p[0], "{name}: leave sits before the primary");
            } else {
                assert!(matches!(name, "keep"), "{name} has no leave button");
            }
            let resume = rect(&rt, "welcome/resume").unwrap_or_else(|| panic!("{name}: no line"));
            assert!(resume[0] + resume[2] <= p[0], "{name} {size:?}");
            let line = if name == "keep" {
                "← → to move · ⌫ dismiss · E edit"
            } else {
                "Quit any time. Cyber picks up here."
            };
            assert_eq!(
                name_of(&rt, "welcome/resume").as_deref(),
                Some(line),
                "{name}"
            );
        }
        assert_eq!(primary.map(|p| p[0] + p[2]), Some(column_right(size.0)));
    }
}

#[test]
fn back_sits_in_the_footer_on_every_step_after_hello() {
    for (name, step, build) in SCENES {
        let rt = scene_at(build, SIZES[0]);
        let has = rt.find("welcome/back").is_some();
        assert_eq!(has, step != Step::Hello, "{name}");
        assert_eq!(has, step.back().is_some(), "{name}");
        assert!(rt.find("welcome/back/esc").is_none() || has, "{name}");
    }
    for (name, step, build) in DONE_SCENES {
        for size in SIZES {
            let rt = scene_at(build, size);
            assert!(rt.find("welcome/back").is_some(), "{name} {size:?}");
            let foot = rect(&rt, "welcome/foot").unwrap();
            assert_eq!(foot, [0.0, size.1 - 72.0, size.0, 72.0], "{name} {size:?}");
            let p = rect(&rt, "welcome/primary").unwrap();
            assert_eq!(p[0] + p[2], column_right(size.0));
            assert_eq!(
                name_of(&rt, "welcome/resume").as_deref(),
                Some("Quit any time. Cyber picks up here."),
                "{name}"
            );
            assert_eq!(rt.find("welcome/back").is_some(), step != Step::Hello);
        }
    }
    assert_eq!(Step::Hello.back(), None);
    let chain = [
        (Step::Install, Step::Hello),
        (Step::Detect, Step::Install),
        (Step::Index, Step::Detect),
        (Step::Draft, Step::Index),
        (Step::Keep, Step::Draft),
        (Step::Deliver, Step::Keep),
        (Step::Schedule, Step::Deliver),
    ];
    for (from, to) in chain {
        assert_eq!(from.back(), Some(to));
    }
    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, NOT_STARTED);
    key(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Install));
    click(&mut rt, "welcome/back");
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Hello));
}

#[test]
fn the_primary_shows_the_return_keycap_exactly_where_return_presses_it() {
    for size in SIZES {
        for (name, step, build) in SCENES {
            let rt = scene_at(build, size);
            let cap = rt.find("welcome/primary/return").is_some();
            assert_eq!(cap, step.return_presses(), "{name} {size:?}");
            if cap {
                let p = rect(&rt, "welcome/primary").unwrap();
                let c = rect(&rt, "welcome/primary/return").unwrap();
                assert!(
                    c[0] >= p[0] && c[0] + c[2] <= p[0] + p[2],
                    "{name}: the keycap sits inside the button"
                );
            }
        }
    }
    for (name, step, _) in SCENES {
        assert_eq!(
            matches!(
                step,
                Step::Hello | Step::Install | Step::Detect | Step::Keep
            ),
            step.return_presses(),
            "{name}"
        );
    }
}

#[test]
fn the_top_bar_carries_the_mark_the_word_and_the_version_on_every_step() {
    for (name, _, build) in SCENES {
        let rt = scene_at(build, SIZES[0]);
        let brand = rect(&rt, "welcome/brand").unwrap_or_else(|| panic!("{name}: no brand"));
        let top = rect(&rt, "welcome/top-bar").unwrap();
        assert!(
            brand[1] >= top[1] && brand[1] + brand[3] <= top[1] + top[3],
            "{name}"
        );
        assert!(rt.find("welcome/version").is_some(), "{name}: no version");
        let small = scene_at(build, SIZES[1]);
        assert!(small.find("welcome/brand").is_some(), "{name}");
        assert!(small.find("welcome/version").is_none(), "{name}");
        let bar = rect(&rt, "welcome/version").unwrap();
        if let Some(steps) = rect(&rt, "welcome/capsule") {
            assert!(
                bar[0] + bar[2] <= steps[0],
                "{name}: the badge clears the steps"
            );
        }
    }
}

#[test]
fn the_headline_is_one_group_of_two_lines_when_the_step_has_a_second() {
    let rt = scene_at(cyber_app::scenes::welcome_ranked, SIZES[0]);
    assert_eq!(
        name_of(&rt, "welcome/headline").as_deref(),
        Some("Your repeated corrections.")
    );
    assert_eq!(
        name_of(&rt, "welcome/headline/then").as_deref(),
        Some("143 corrections in 30 days.")
    );
    let rt = scene_at(cyber_app::scenes::welcome_keep, SIZES[0]);
    assert_eq!(
        name_of(&rt, "welcome/headline").as_deref(),
        Some("Keep these rules?")
    );
    assert_eq!(
        name_of(&rt, "welcome/headline/then").as_deref(),
        Some("You decide each one.")
    );
}

const NAMES: [&str; 7] = [
    "Install", "Agents", "Read", "Draft", "Keep", "Hooks", "Nightly",
];

#[test]
fn every_step_after_hello_shows_the_step_bar_with_the_seven_names() {
    for size in SIZES {
        for (name, step, build) in SCENES {
            let rt = scene_at(build, size);
            if step == Step::Hello {
                assert!(rt.find("welcome/capsule").is_none(), "{name} {size:?}");
                continue;
            }
            let tree = rt.accessibility_json();
            let bar = node(&tree, "welcome/capsule").unwrap_or_else(|| panic!("{name}: no bar"));
            assert_eq!(bar["name"], "Setup steps", "{name}");
            let items: Vec<String> = bar["children"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| c["name"].as_str().unwrap().to_owned())
                .collect();
            assert_eq!(items.len(), 7, "{name}: {items:?}");
            let at = step.capsule().unwrap();
            for (i, want) in NAMES.iter().enumerate() {
                let want = if i < at {
                    format!("{want}, done")
                } else {
                    (*want).to_owned()
                };
                assert_eq!(items[i], want, "{name} {size:?}");
            }
            let current = bar["children"][at]["states"].to_string();
            assert!(current.contains("selected"), "{name}: {current}");
            let top = rect(&rt, "welcome/top-bar").unwrap();
            let bar = rect(&rt, "welcome/capsule").unwrap();
            assert!(
                bar[1] >= top[1] && bar[1] + bar[3] <= top[1] + top[3],
                "{name}"
            );
        }
    }
}

#[test]
fn only_hello_shows_a_label_above_its_headline() {
    for size in SIZES {
        for (name, step, build) in SCENES {
            let rt = scene_at(build, size);
            let words = rect(&rt, "welcome/column").unwrap_or_else(|| panic!("{name}: no words"));
            let headline = rect(&rt, "welcome/headline").unwrap();
            let panel = rect(&rt, "welcome/evidence-panel").unwrap();
            let frame = rect(&rt, "welcome/frame").unwrap();
            let eyebrow = rect(&rt, "welcome/eyebrow");
            if step == Step::Hello {
                let e = eyebrow.unwrap_or_else(|| panic!("{name}: no eyebrow"));
                assert_eq!(
                    e[1], words[1],
                    "{name} {size:?}: the eyebrow opens the column"
                );
                assert!(e[1] + e[3] <= headline[1], "{name} {size:?}");
                assert_eq!(
                    name_of(&rt, "welcome/eyebrow").as_deref(),
                    Some("SETUP · ABOUT THREE MINUTES")
                );
            } else {
                assert!(eyebrow.is_none(), "{name} {size:?}: only Hello has a label");
                assert_eq!(
                    headline[1], words[1],
                    "{name} {size:?}: something sits above"
                );
            }
            assert_eq!(
                headline[1], panel[1],
                "{name} {size:?}: the top lines differ"
            );
            assert!(headline[1] > frame[1], "{name}");
            if step != Step::Hello {
                let tree = rt.accessibility_json();
                let words_node = node(&tree, "welcome/column").unwrap();
                let first = &words_node["children"][0]["children"][0];
                assert_eq!(first["key"], "welcome/headline", "{name}");
            }
        }
    }
}

#[test]
fn the_words_and_the_evidence_follow_the_grid() {
    for (name, step, build) in SCENES {
        for size in SIZES {
            let rt = scene_at(build, size);
            let words = rect(&rt, "welcome/column").unwrap();
            let panel = rect(&rt, "welcome/evidence-panel").unwrap();
            let inner = column_inner(size.0);
            let k = inner / 928.0;
            let side = (size.0 - inner) / 2.0;
            let leading = if step == Step::Hello { 500.0 } else { 372.0 } * k;
            assert!((words[0] - side).abs() < 0.5, "{name} {size:?}");
            assert!(
                (words[2] - leading).abs() < 0.5,
                "{name} {size:?}: {}",
                words[2]
            );
            assert!(
                (panel[0] - (side + leading + 24.0)).abs() < 1.5,
                "{name} {size:?}"
            );
            assert!(
                (panel[0] + panel[2] - column_right(size.0)).abs() < 0.5,
                "{name} {size:?}"
            );
            assert!(panel[2] >= 340.0, "{name} {size:?}: {}", panel[2]);
        }
    }
}

#[test]
fn the_facts_rows_match_the_design() {
    let want: [(&str, &[(&str, &str)]); 8] = [
        ("hello", &[]),
        (
            "install",
            &[
                ("Writes", "~/.local/bin/cyber"),
                ("Undo", "Delete that file"),
            ],
        ),
        (
            "detect",
            &[
                ("Reads", "Session folders"),
                ("Writes", "A scratch index, deleted unless you press Read"),
                ("Undo", "Untick"),
            ],
        ),
        (
            "index",
            &[
                ("Sessions", "864"),
                ("Agents", "3"),
                ("Leaves this Mac", "Nothing"),
            ],
        ),
        (
            "draft",
            &[
                ("Model", "claude -p"),
                ("Calls", "About 4"),
                ("Checked by", "A second call"),
            ],
        ),
        ("keep", &[]),
        (
            "deliver",
            &[
                ("Writes", "The files listed"),
                ("Undo", "cyber hooks uninstall --agent NAME"),
            ],
        ),
        (
            "schedule",
            &[
                ("Writes", "A launchd job"),
                ("Needs", "This Mac awake"),
                ("Change later", "Settings \u{203a} Schedule"),
            ],
        ),
    ];
    for size in SIZES {
        for ((name, _, build), (same, rows)) in SCENES.into_iter().zip(want) {
            assert_eq!(name, same);
            let rt = scene_at(build, size);
            let tree = rt.accessibility_json();
            let table = node(&tree, "welcome/facts");
            if rows.is_empty() {
                assert!(table.is_none(), "{name}");
                continue;
            }
            let table = table.unwrap_or_else(|| panic!("{name}: no facts"));
            let got: Vec<String> = table["children"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|c| c["name"].as_str().map(str::to_owned))
                .collect();
            let expected: Vec<String> = rows.iter().map(|(l, v)| format!("{l}, {v}")).collect();
            assert_eq!(got, expected, "{name} {size:?}");
            assert!(got.len() <= 3, "{name}");
        }
    }
}

#[test]
fn the_read_scenes_show_agents_until_the_engine_counts_repositories() {
    let rt = scene_at(cyber_app::scenes::welcome_counting, SIZES[0]);
    assert_eq!(
        name_of(&rt, "welcome/tile/agents").as_deref(),
        Some("3 agents")
    );
    assert!(rt.find("welcome/tile/repositories").is_none());
    let rt = scene_at(cyber_app::scenes::welcome_counting_repositories, SIZES[0]);
    assert_eq!(
        name_of(&rt, "welcome/tile/repositories").as_deref(),
        Some("11 repositories")
    );
    assert!(rt.find("welcome/tile/agents").is_none());
}

const LIVE: &str = "welcome/hooks/live";

fn hooked(rt: &mut Runtime<State>, agents: &[&str]) {
    if let Slot::Open(w) = &mut rt.state.welcome {
        let d = w.delivered.as_mut().unwrap();
        d.agents = agents.iter().map(|a| (*a).to_owned()).collect();
        d.chosen = agents
            .iter()
            .map(|a| cyber_app::data::agent_name(a))
            .collect();
    }
    frame(rt);
}

fn seen_entry(at: &str, rules: u64) -> cyber_app::onboard::Seen {
    cyber_app::onboard::Seen {
        agent: "claude-code".to_owned(),
        profile: Some("default".to_owned()),
        at: time::OffsetDateTime::parse(at, &time::format_description::well_known::Rfc3339)
            .unwrap(),
        rules,
    }
}

#[test]
fn the_hooks_row_waits_for_a_session_and_names_the_agents_hooked() {
    let mut rt = scene_at(cyber_app::scenes::welcome_deliver_done, SIZES[0]);
    assert_eq!(
        name_of(&rt, LIVE).as_deref(),
        Some("Open a new Claude Code session to see it work.")
    );
    hooked(&mut rt, &["claude-code", "codex"]);
    assert_eq!(
        name_of(&rt, LIVE).as_deref(),
        Some("Open a new Claude Code or Codex session to see it work.")
    );
    hooked(&mut rt, &["claude-code", "codex", "cursor"]);
    assert_eq!(
        name_of(&rt, LIVE).as_deref(),
        Some("Open a new session in one of your agents to see it work.")
    );
    hooked(&mut rt, &["codex"]);
    assert_eq!(
        name_of(&rt, LIVE).as_deref(),
        Some("Open a new Codex session to see it work.")
    );
}

#[test]
fn the_hooks_row_says_a_session_started_only_from_what_was_seen() {
    let mut rt = scene_at(cyber_app::scenes::welcome_deliver_done, SIZES[0]);
    let now = time::OffsetDateTime::now_utc();
    let at = |ago: time::Duration| {
        (now - ago)
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap()
    };
    for (seen, rules, said) in [
        (
            at(time::Duration::seconds(5)),
            2,
            "A new session started with your 2 rules. just now",
        ),
        (
            at(time::Duration::seconds(5)),
            1,
            "A new session started with your 1 rule. just now",
        ),
        (
            at(time::Duration::minutes(7)),
            3,
            "A new session started with your 3 rules. 7 minutes ago",
        ),
        (
            at(time::Duration::hours(1)),
            3,
            "A new session started with your 3 rules. 1 hour ago",
        ),
    ] {
        if let Slot::Open(w) = &mut rt.state.welcome {
            w.seen = vec![seen_entry(&seen, rules)];
        }
        frame(&mut rt);
        assert_eq!(name_of(&rt, LIVE).as_deref(), Some(said));
    }
    if let Slot::Open(w) = &mut rt.state.welcome {
        w.seen = vec![
            seen_entry("2026-12-10T09:00:00Z", 5),
            seen_entry(&at(time::Duration::seconds(1)), 2),
        ];
    }
    frame(&mut rt);
    assert_eq!(
        name_of(&rt, LIVE).as_deref(),
        Some("A new session started with your 2 rules. just now")
    );
}

#[test]
fn there_is_no_hooks_row_before_hooks_are_written() {
    let rt = scene_at(cyber_app::scenes::welcome_deliver, SIZES[0]);
    assert!(rt.find(LIVE).is_none());
    let mut rt = scene_at(cyber_app::scenes::welcome_deliver_done, SIZES[0]);
    assert!(rt.find(LIVE).is_some());
    if let Slot::Open(w) = &mut rt.state.welcome {
        let d = w.delivered.as_mut().unwrap();
        d.agents.clear();
        d.chosen.clear();
    }
    frame(&mut rt);
    assert!(rt.find(LIVE).is_none());
}

fn watching(w: &World, every_ms: u64) -> Runtime<State> {
    let mut rt = runtime(w);
    cyber_app::scenes::welcome_deliver_done(&mut rt.state);
    rt.state.dirs.user_home = Some(w.user.clone());
    if let Slot::Open(open) = &mut rt.state.welcome {
        open.seen_every = Duration::from_millis(every_ms);
    }
    frame(&mut rt);
    rt
}

fn status_asks(w: &World) -> usize {
    w.args().iter().filter(|a| *a == "onboard status").count()
}

fn pump(rt: &mut Runtime<State>, ms: u64) {
    let until = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < until {
        frame(rt);
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn the_hooks_row_asks_status_again_until_a_session_is_seen_and_then_stops() {
    let w = world();
    w.status(DONE);
    let mut rt = watching(&w, 40);
    wait_for(&mut rt, "two status asks", |_| status_asks(&w) >= 2);
    assert_eq!(
        name_of(&rt, LIVE).as_deref(),
        Some("Open a new Claude Code session to see it work.")
    );
    w.status(
        r#"{"event":"status","state":"done","resume_at":"schedule","set_up":true,"declined":[],"hooks_seen":[{"agent":"claude-code","profile":"default","at":"2026-12-14T10:00:00Z","rules":2}]}"#,
    );
    wait_for(
        &mut rt,
        "the session",
        |s| matches!(&s.welcome, Slot::Open(open) if !open.seen.is_empty()),
    );
    let said = name_of(&rt, LIVE).unwrap();
    assert!(
        said.starts_with("A new session started with your 2 rules."),
        "{said}"
    );
    settle_asks(&mut rt);
    let asked = status_asks(&w);
    pump(&mut rt, 400);
    assert_eq!(status_asks(&w), asked, "{:?}", w.args());
}

fn settle_asks(rt: &mut Runtime<State>) {
    wait_for(
        rt,
        "the last ask to land",
        |s| matches!(&s.welcome, Slot::Open(open) if open.seen_run.is_none()),
    );
}

#[test]
fn the_hooks_row_stops_asking_when_the_step_is_left() {
    let w = world();
    w.status(DONE);
    let mut rt = watching(&w, 40);
    wait_for(&mut rt, "two status asks", |_| status_asks(&w) >= 2);
    assert!(rt.state.welcome_primary());
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Schedule));
    settle_asks(&mut rt);
    let asked = status_asks(&w);
    pump(&mut rt, 400);
    assert_eq!(status_asks(&w), asked, "{:?}", w.args());
}

#[test]
fn asking_for_a_seen_session_reads_only_and_never_blocks_the_step() {
    let w = world();
    w.status(DONE);
    let mut rt = watching(&w, 40);
    wait_for(&mut rt, "a status ask", |_| status_asks(&w) >= 1);
    assert!(
        w.args()
            .iter()
            .all(|a| a == "onboard status" || a.starts_with("--version")),
        "{:?}",
        w.args()
    );
    assert!(rt.state.welcome_shown().unwrap().ready());
}

#[test]
fn a_disabled_primary_keeps_the_step_sentence_that_says_why() {
    let rt = scene_at(cyber_app::scenes::welcome_counting, SIZES[0]);
    let primary = node(&rt.accessibility_json(), "welcome/primary").unwrap();
    assert!(primary["states"].to_string().contains("disabled"));
    let sentence = name_of(&rt, "welcome/sentence").unwrap();
    assert!(
        sentence.starts_with("Read ") || sentence == "Starting to read.",
        "{sentence}"
    );
    let rt = scene_at(cyber_app::scenes::welcome_ranked, SIZES[0]);
    let sentence = name_of(&rt, "welcome/sentence").unwrap();
    assert!(
        sentence.starts_with("You corrected your agents"),
        "{sentence}"
    );
}

fn reach(node: &Value, out: &mut Vec<(String, [f32; 4])>) {
    if let (Some(key), Some(b)) = (node["key"].as_str(), node["bounds"].as_array()) {
        let v: Vec<f32> = b.iter().map(|n| n.as_f64().unwrap_or(0.0) as f32).collect();
        out.push((key.to_owned(), [v[0], v[1], v[2], v[3]]));
    }
    for c in node["children"].as_array().into_iter().flatten() {
        reach(c, out);
    }
}

#[test]
fn nothing_in_the_words_passes_its_column_or_the_footer() {
    for size in SIZES {
        for (name, _, build) in SCENES {
            let rt = scene_at(build, size);
            let tree = rt.accessibility_json();
            let column = rect(&rt, "welcome/column").unwrap();
            let foot = rect(&rt, "welcome/foot").unwrap();
            let mut seen = Vec::new();
            reach(&node(&tree, "welcome/column").unwrap(), &mut seen);
            assert!(seen.len() > 3, "{name}");
            for (key, b) in seen {
                assert!(
                    b[0] >= column[0] - 0.5,
                    "{name} {size:?}: {key} starts left of the column"
                );
                assert!(
                    b[0] + b[2] <= column[0] + column[2] + 0.5,
                    "{name} {size:?}: {key} ends right of the column"
                );
                assert!(
                    b[1] + b[3] <= foot[1],
                    "{name} {size:?}: {key} runs into the footer"
                );
            }
        }
    }
}

const NO_ONBOARD: &str = r#"#!/bin/sh
echo "$@" >> "$CYBER_HOME/fake/args.log"
case "$1" in
  --version) echo "cyber 1.0.1" ;;
  *) echo "error: unrecognized subcommand '$1'" >&2; exit 2 ;;
esac
"#;

const FAILS_WITH_AN_ERROR: &str = r#"#!/bin/sh
echo "$@" >> "$CYBER_HOME/fake/args.log"
case "$1" in
  --version) echo "cyber 1.1.0" ;;
  *)
    printf '{"event":"error","message":"the setup record is unreadable\\nIt was written by another Cyber.\\nTried onboard-state.json"}\n'
    exit 1
    ;;
esac
"#;

const FAILS_WITH_USAGE_AND_AN_ERROR: &str = r#"#!/bin/sh
echo "$@" >> "$CYBER_HOME/fake/args.log"
case "$1" in
  --version) echo "cyber 1.1.0" ;;
  *) echo '{"event":"error","message":"a flag it does not know"}'; exit 2 ;;
esac
"#;

fn swap(w: &World, script: &str) {
    let bin = w.user.join(".local/bin/cyber");
    fs::write(&bin, script).unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
}

fn check_of(s: &State) -> Option<cyber_app::welcome::Check> {
    match &s.welcome {
        Slot::Open(w) => Some(w.check.clone()),
        _ => None,
    }
}

fn engine_version(s: &State) -> Option<String> {
    match &s.welcome {
        Slot::Open(w) => w.engine.as_ref().and_then(|e| e.version.clone()),
        _ => None,
    }
}

fn landed_on_install(w: &World, rt: &mut Runtime<State>, status: &str) {
    w.status(status);
    rt.state.ask_welcome(false);
    wait_for(rt, "the status answer", |s| !s.welcome_asking());
    wait_for(rt, "the engine's version", |s| engine_version(s).is_some());
    settle(rt);
}

#[test]
fn an_engine_with_no_onboard_lands_on_install_saying_it_needs_an_update() {
    use cyber_app::welcome::Check;
    let w = world();
    swap(&w, NO_ONBOARD);
    let mut rt = runtime(&w);
    landed_on_install(&w, &mut rt, NOT_STARTED);
    assert_eq!(step(&rt.state), Some(Step::Install));
    assert_eq!(check_of(&rt.state), Some(Check::TooOld));
    for name in [
        "Cyber needs an update.",
        "Update engine",
        "Check again",
        "Skip setup",
    ] {
        assert!(has_name(&rt, name), "{name}: {}", names(&rt));
    }
    assert!(!has_name(&rt, "Find agents"));
    assert!(rt.find("welcome/engine/update-line").is_some());
    assert_eq!(engine_version(&rt.state).as_deref(), Some("cyber 1.0.1"));
    assert_eq!(
        w.args(),
        ["onboard status", "--version"],
        "nothing but the two questions was asked"
    );
}

#[test]
fn a_status_line_without_an_engine_is_contract_one_and_says_the_same() {
    use cyber_app::welcome::Check;
    let w = world();
    let mut rt = runtime(&w);
    w.put("status.json", &format!("{NOT_STARTED}\n"));
    rt.state.ask_welcome(false);
    wait_for(&mut rt, "the status answer", |s| !s.welcome_asking());
    wait_for(&mut rt, "the engine's version", |s| {
        engine_version(s).is_some()
    });
    assert_eq!(step(&rt.state), Some(Step::Install));
    assert_eq!(check_of(&rt.state), Some(Check::TooOld));
    assert!(has_name(&rt, "Cyber needs an update."), "{}", names(&rt));
}

#[test]
fn an_engine_below_the_contract_says_so_and_keeps_the_version_it_named() {
    use cyber_app::welcome::Check;
    let w = world();
    let mut rt = runtime(&w);
    let old = r#"{"event":"status","state":"not_started","resume_at":"install","set_up":false,"declined":[],"engine":{"version":"1.0.9","contract":1}}"#;
    landed_on_install(&w, &mut rt, old);
    assert_eq!(step(&rt.state), Some(Step::Install));
    assert_eq!(check_of(&rt.state), Some(Check::TooOld));
    assert_eq!(engine_version(&rt.state).as_deref(), Some("1.0.9"));
    assert!(has_name(&rt, "Cyber needs an update."));
}

#[test]
fn an_engine_above_the_contract_goes_on_as_normal() {
    use cyber_app::welcome::Check;
    let w = world();
    let mut rt = runtime(&w);
    let newer = r#"{"event":"status","state":"not_started","resume_at":"install","set_up":false,"declined":[],"engine":{"version":"2.4.0","contract":99}}"#;
    open_at(&w, &mut rt, newer);
    assert_eq!(step(&rt.state), Some(Step::Hello));
    assert_eq!(check_of(&rt.state), Some(Check::Fine));
    rt.state.welcome_primary();
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Install));
    assert!(has_name(&rt, "Cyber is installed."), "{}", names(&rt));
    assert!(!has_name(&rt, "Cyber needs an update."));
    assert!(has_name(&rt, "Find agents"));
}

#[test]
fn a_status_that_fails_with_an_error_says_cyber_didnt_start_and_try_again_runs_it_again() {
    use cyber_app::welcome::Check;
    let w = world();
    swap(&w, FAILS_WITH_AN_ERROR);
    let mut rt = runtime(&w);
    w.status(NOT_STARTED);
    rt.state.ask_welcome(false);
    wait_for(&mut rt, "the status answer", |s| !s.welcome_asking());
    assert_eq!(step(&rt.state), Some(Step::Install));
    assert!(matches!(check_of(&rt.state), Some(Check::Broken(_))));
    for name in ["Cyber didn't start.", "Try again", "Skip setup"] {
        assert!(has_name(&rt, name), "{name}: {}", names(&rt));
    }
    assert!(
        has_name(&rt, "the setup record is unreadable"),
        "{}",
        names(&rt)
    );
    assert!(!has_name(&rt, "Cyber needs an update."));
    assert!(rt.find("welcome/engine/said").is_none());
    click(&mut rt, "welcome/details/open");
    assert!(rt.find("welcome/engine/said").is_some());

    swap(&w, FAKE);
    w.status(IN_PROGRESS);
    let before = w.args().iter().filter(|a| *a == "onboard status").count();
    assert!(rt.state.welcome_primary());
    wait_for(&mut rt, "welcome to go on", |s| {
        step(s) == Some(Step::Detect)
    });
    assert_eq!(check_of(&rt.state), Some(Check::Fine));
    assert_eq!(
        w.args().iter().filter(|a| *a == "onboard status").count(),
        before + 1
    );
}

#[test]
fn a_usage_exit_that_carries_an_error_line_is_broken_not_too_old() {
    use cyber_app::welcome::Check;
    let w = world();
    swap(&w, FAILS_WITH_USAGE_AND_AN_ERROR);
    let mut rt = runtime(&w);
    w.status(NOT_STARTED);
    rt.state.ask_welcome(false);
    wait_for(&mut rt, "the status answer", |s| !s.welcome_asking());
    assert_eq!(
        check_of(&rt.state),
        Some(Check::Broken("a flag it does not know".to_owned()))
    );
}

#[test]
fn check_again_after_the_engine_is_swapped_continues_at_the_step_status_names() {
    use cyber_app::welcome::Check;
    let w = world();
    swap(&w, NO_ONBOARD);
    let mut rt = runtime(&w);
    landed_on_install(&w, &mut rt, NOT_STARTED);
    assert_eq!(check_of(&rt.state), Some(Check::TooOld));

    assert!(rt.state.welcome_check_again());
    wait_for(&mut rt, "the second answer", |s| {
        check_of(s) == Some(Check::TooOld) && !s.welcome_shown().is_some_and(|w| w.checking)
    });
    assert_eq!(step(&rt.state), Some(Step::Install), "still too old");

    swap(&w, FAKE);
    w.status(AT_KEEP);
    click(&mut rt, "welcome/engine/check");
    wait_for(&mut rt, "welcome to go to Keep", |s| {
        step(s) == Some(Step::Keep)
    });
    assert_eq!(check_of(&rt.state), Some(Check::Fine));
    assert!(!has_name(&rt, "Cyber needs an update."));
}

#[test]
fn a_finished_home_with_an_old_engine_opens_home_with_the_needs_line_and_its_action_opens_the_update()
 {
    use cyber_app::welcome::Check;
    let w = world();
    skipped_home(&w, "sh");
    swap(&w, NO_ONBOARD);
    let mut rt = runtime(&w);
    rt.state.ask_welcome(false);
    wait_for(&mut rt, "the status answer", |s| !s.welcome_asking());
    assert!(
        !rt.state.welcome_open(),
        "a finished home never opens Welcome"
    );
    assert_eq!(rt.state.engine_old, Some(None));
    home_needs(&mut rt);
    for name in ["Cyber needs an update", "Update engine"] {
        assert!(has_name(&rt, name), "{name}: {}", names(&rt));
    }
    assert!(rt.state.overview().is_some_and(|o| o.needs_you()));

    click(&mut rt, "need/engine-old/act");
    assert_eq!(step(&rt.state), Some(Step::Install));
    assert_eq!(check_of(&rt.state), Some(Check::TooOld));
    assert!(has_name(&rt, "Cyber needs an update."), "{}", names(&rt));

    swap(&w, FAKE);
    w.status(DONE);
    click(&mut rt, "welcome/engine/check");
    wait_for(&mut rt, "welcome to close", |s| !s.welcome_open());
    assert_eq!(rt.state.engine_old, None);
    assert!(rt.state.overview().is_none_or(|o| o.engine_old().is_none()));
}

#[test]
fn a_finished_home_whose_engine_broke_opens_home_and_asks_for_nothing_more() {
    let w = world();
    skipped_home(&w, "sh");
    swap(&w, FAILS_WITH_AN_ERROR);
    let mut rt = runtime(&w);
    rt.state.ask_welcome(false);
    wait_for(&mut rt, "the status answer", |s| !s.welcome_asking());
    assert!(!rt.state.welcome_open());
    assert_eq!(rt.state.engine_old, None);
    assert_eq!(w.args().first().map(String::as_str), Some("onboard status"));
}

#[test]
fn skip_setup_on_the_update_screen_leaves_without_asking_an_engine_that_cannot_skip() {
    let w = world();
    swap(&w, NO_ONBOARD);
    let mut rt = runtime(&w);
    landed_on_install(&w, &mut rt, NOT_STARTED);
    as_agent(&mut rt);
    assert!(
        !disabled(&rt, "Skip setup"),
        "it writes nothing, so the agent band does not turn it off"
    );
    assert!(rt.state.welcome_leave());
    frame(&mut rt);
    assert!(!rt.state.welcome_open());
    assert!(
        !w.args().iter().any(|a| a == "onboard skip"),
        "{:?}",
        w.args()
    );
    assert_eq!(rt.state.engine_old, Some(Some("1.0.1".to_owned())));
}

#[test]
fn pressing_update_engine_copies_the_install_line_and_runs_nothing_else() {
    let w = world();
    swap(&w, NO_ONBOARD);
    let mut rt = runtime(&w);
    landed_on_install(&w, &mut rt, NOT_STARTED);
    let line = match &rt.state.welcome {
        Slot::Open(open) => open.update_line(),
        _ => unreachable!(),
    };
    assert!(line.ends_with("/install.sh | sh"), "{line}");
    assert!(rt.state.welcome_primary());
    frame(&mut rt);
    match &rt.state.welcome {
        Slot::Open(open) => assert!(open.copied),
        _ => unreachable!(),
    }
    assert!(
        !w.args()
            .iter()
            .any(|a| a.starts_with("onboard") && a != "onboard status"),
        "{:?}",
        w.args()
    );
}

#[test]
fn an_agent_can_still_try_again_because_checking_writes_nothing() {
    let w = world();
    swap(&w, FAILS_WITH_AN_ERROR);
    let mut rt = runtime(&w);
    as_agent(&mut rt);
    w.status(NOT_STARTED);
    rt.state.ask_welcome(false);
    wait_for(&mut rt, "the status answer", |s| !s.welcome_asking());
    assert!(!disabled(&rt, "Try again"));
    swap(&w, FAKE);
    assert!(rt.state.welcome_primary());
    wait_for(&mut rt, "welcome to go on", |s| {
        step(s) == Some(Step::Hello)
    });
}

const BUNDLE_INSTALL: &str = r#"#!/bin/sh
dir="$CYBER_HOME/fake"
if [ "$1 $2 $3" = "onboard install --to" ]; then
  if [ -e "$4/cyber" ]; then replaced=true; else replaced=false; fi
  echo "install $4 replaced=$replaced" >> "$dir/install.log"
  mkdir -p "$4"
  cp "$0" "$4/cyber.new"
  chmod 755 "$4/cyber.new"
  mv "$4/cyber.new" "$4/cyber"
  echo "$4/cyber" > "$CYBER_HOME/bin-path"
  printf '{"event":"installed","path":"%s/cyber","version":"1.1.0","replaced":%s}\n' "$4" "$replaced"
  echo '{"event":"end"}'
  exit 0
fi
"#;

fn bundle_script() -> String {
    format!("{BUNDLE_INSTALL}{}", FAKE.trim_start_matches("#!/bin/sh\n"))
}

fn with_bundle(w: &World, rt: &mut Runtime<State>) -> PathBuf {
    let path = w._tmp.path().join("Cyber.app/Contents/Helpers/cyber");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, bundle_script()).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    rt.state.bundle = Some(path.clone());
    path
}

fn no_engine(w: &World) {
    fs::remove_file(w.user.join(".local/bin/cyber")).unwrap();
}

fn installs(w: &World) -> Vec<String> {
    fs::read_to_string(w.fake().join("install.log"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

fn at_install_with_no_engine(w: &World, rt: &mut Runtime<State>) {
    no_engine(w);
    with_bundle(w, rt);
    w.status(NOT_STARTED);
    rt.state.ask_welcome(false);
    wait_for(rt, "the status answer", |s| !s.welcome_asking());
    assert_eq!(step(&rt.state), Some(Step::Hello));
    assert!(rt.state.welcome_primary());
    settle(rt);
    assert_eq!(step(&rt.state), Some(Step::Install));
    wait_for(
        rt,
        "the bundled engine's version",
        |s| matches!(&s.welcome, Slot::Open(o) if o.bundled_version.is_some()),
    );
}

#[test]
fn add_to_terminal_with_no_engine_runs_the_bundled_install_and_goes_on_to_agents() {
    let w = world();
    let mut rt = runtime(&w);
    at_install_with_no_engine(&w, &mut rt);
    for name in [
        "Add Cyber to your terminal.",
        "Add to terminal",
        "Skip setup",
    ] {
        assert!(has_name(&rt, name), "{name}: {}", names(&rt));
    }
    for key in [
        "welcome/engine/path",
        "welcome/engine/version",
        "welcome/engine/path-line",
        "welcome/facts",
    ] {
        assert!(rt.find(key).is_some(), "{key}");
    }
    assert!(installs(&w).is_empty());
    assert!(rt.state.welcome_primary());
    wait_for(&mut rt, "Agents", |s| step(s) == Some(Step::Detect));
    let dir = w.user.join(".local/bin");
    assert_eq!(
        installs(&w),
        [format!("install {} replaced=false", dir.display())]
    );
    assert_eq!(
        fs::read_to_string(dir.join("cyber")).unwrap(),
        bundle_script()
    );
    assert_eq!(
        fs::read_to_string(w.home.join("bin-path")).unwrap().trim(),
        dir.join("cyber").to_string_lossy()
    );
    wait_for(
        &mut rt,
        "the agents",
        |s| matches!(&s.welcome, Slot::Open(o) if matches!(o.detect, Probe::Ready(_))),
    );
    assert!(ran(&w, "onboard detect"), "{:?}", w.args());
}

#[test]
fn update_engine_replaces_an_older_copy_with_the_bundled_one_and_welcome_goes_on() {
    use cyber_app::welcome::Check;
    let w = world();
    swap(&w, NO_ONBOARD);
    let mut rt = runtime(&w);
    with_bundle(&w, &mut rt);
    landed_on_install(&w, &mut rt, NOT_STARTED);
    assert_eq!(check_of(&rt.state), Some(Check::TooOld));
    assert!(has_name(&rt, "Cyber needs an update."), "{}", names(&rt));
    assert!(
        name_of(&rt, "welcome/sentence")
            .unwrap()
            .contains("Update engine replaces it"),
    );
    assert!(installs(&w).is_empty());
    assert!(rt.state.welcome_primary());
    wait_for(&mut rt, "Welcome to go on", |s| {
        step(s) == Some(Step::Hello)
    });
    let dir = w.user.join(".local/bin");
    assert_eq!(
        installs(&w),
        [format!("install {} replaced=true", dir.display())]
    );
    assert_eq!(
        fs::read_to_string(dir.join("cyber")).unwrap(),
        bundle_script()
    );
    assert_eq!(check_of(&rt.state), Some(Check::Fine));
    assert!(!has_name(&rt, "Cyber needs an update."));
}

#[test]
fn an_older_homebrew_engine_gets_the_brew_line_and_no_install_even_with_a_bundle() {
    use cyber_app::welcome::{Check, Engine, Welcome};
    let w = world();
    let mut rt = runtime(&w);
    let bundle = with_bundle(&w, &mut rt);
    let mut brewed = Welcome::at(Step::Install);
    brewed.engine = Some(Engine {
        path: PathBuf::from("/opt/homebrew/bin/cyber"),
        version: Some("cyber 1.0.1".to_owned()),
    });
    brewed.check = Check::TooOld;
    brewed.bundle = Some(bundle);
    brewed.target = Some(w.user.join(".local/bin/cyber"));
    assert!(brewed.brewed());
    assert!(!brewed.installs());
    assert!(brewed.update_line().contains("brew upgrade cyber"));
    rt.state.welcome = Slot::Open(Box::new(brewed));
    frame(&mut rt);
    assert!(has_name(&rt, "Cyber needs an update."), "{}", names(&rt));
    assert!(
        name_of(&rt, "welcome/sentence")
            .unwrap()
            .contains("Homebrew"),
    );
    assert!(rt.find("welcome/facts").is_none());
    assert!(rt.state.welcome_primary());
    frame(&mut rt);
    match &rt.state.welcome {
        Slot::Open(open) => assert!(open.copied),
        _ => unreachable!(),
    }
    assert!(installs(&w).is_empty());
    assert!(nothing_sent(&w), "{:?}", w.args());
}

#[test]
fn under_an_agent_marker_install_refuses_and_starts_no_install() {
    let w = world();
    let mut rt = runtime(&w);
    as_agent(&mut rt);
    at_install_with_no_engine(&w, &mut rt);
    frame(&mut rt);
    assert!(disabled(&rt, "Add to terminal"), "{}", names(&rt));
    assert!(!rt.state.welcome_primary());
    key(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Install));
    assert!(installs(&w).is_empty());
    assert!(!w.user.join(".local/bin/cyber").exists());
}

#[test]
fn an_agent_marker_does_not_hold_back_an_engine_that_needs_no_install() {
    let w = world();
    let mut rt = runtime(&w);
    as_agent(&mut rt);
    with_bundle(&w, &mut rt);
    open_at(&w, &mut rt, NOT_STARTED);
    assert!(rt.state.welcome_primary());
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Install));
    assert!(!disabled(&rt, "Find agents"));
    assert!(rt.state.welcome_primary());
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Detect));
    assert!(installs(&w).is_empty());
}

#[test]
fn an_engine_of_the_same_contract_is_used_as_it_is_and_nothing_is_installed() {
    let w = world();
    let mut rt = runtime(&w);
    with_bundle(&w, &mut rt);
    open_at(&w, &mut rt, NOT_STARTED);
    assert!(rt.state.welcome_primary());
    settle(&mut rt);
    assert!(has_name(&rt, "Cyber is installed."), "{}", names(&rt));
    assert!(has_name(&rt, "Find agents"));
    assert!(rt.find("welcome/facts").is_none());
    assert!(rt.state.welcome_primary());
    wait_for(&mut rt, "Agents", |s| step(s) == Some(Step::Detect));
    assert!(installs(&w).is_empty());
}

#[test]
fn an_app_run_from_downloads_asks_to_be_moved_and_its_primary_waits() {
    let w = world();
    let mut rt = runtime(&w);
    rt.state.app_exe = Some(PathBuf::from(
        "/private/var/folders/ab/T/AppTranslocation/0F1A/d/Cyber.app/Contents/MacOS/cyber-app",
    ));
    at_install_with_no_engine(&w, &mut rt);
    frame(&mut rt);
    assert!(
        has_name(&rt, "Move Cyber to Applications."),
        "{}",
        names(&rt)
    );
    assert!(disabled(&rt, "Add to terminal"), "{}", names(&rt));
    assert!(!rt.state.welcome_primary());
    key(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Install));
    assert!(installs(&w).is_empty());
}

#[test]
fn home_update_engine_runs_the_bundled_install_and_closes_when_the_engine_is_current() {
    let w = world();
    skipped_home(&w, "sh");
    swap(&w, NO_ONBOARD);
    let mut rt = runtime(&w);
    with_bundle(&w, &mut rt);
    rt.state.ask_welcome(false);
    wait_for(&mut rt, "the status answer", |s| !s.welcome_asking());
    assert_eq!(rt.state.engine_old, Some(None));
    home_needs(&mut rt);
    w.status(DONE);
    click(&mut rt, "need/engine-old/act");
    wait_for(&mut rt, "welcome to close", |s| !s.welcome_open());
    let dir = w.user.join(".local/bin");
    assert_eq!(
        installs(&w),
        [format!("install {} replaced=true", dir.display())]
    );
    assert_eq!(rt.state.engine_old, None);
}

#[test]
fn a_failed_install_keeps_welcome_where_it_is_and_press_again_tries_again() {
    let w = world();
    let mut rt = runtime(&w);
    at_install_with_no_engine(&w, &mut rt);
    let bundle = rt.state.bundle.clone().unwrap();
    fs::write(
        &bundle,
        "#!/bin/sh\ncase \"$1\" in\n  --version) echo 'cyber 1.1.0' ;;\n  *) echo '{\"event\":\"error\",\"message\":\"a cyber it did not place is in the way\"}'; exit 1 ;;\nesac\n",
    )
    .unwrap();
    assert!(rt.state.welcome_primary());
    wait_for(
        &mut rt,
        "the install to end",
        |s| matches!(&s.welcome, Slot::Open(o) if o.installing.is_none()),
    );
    assert_eq!(step(&rt.state), Some(Step::Install));
    assert!(!disabled(&rt, "Add to terminal"));
    assert!(!w.user.join(".local/bin/cyber").exists());
    assert!(rt.state.welcome_primary());
}

#[test]
fn the_brew_and_downloads_scenes_say_what_to_do() {
    for size in SIZES {
        let rt = scene_at(cyber_app::scenes::welcome_install_brew, size);
        let tree = names(&rt);
        assert!(tree.contains("Cyber needs an update."), "{tree}");
        assert!(tree.contains("Update engine"), "{tree}");
        assert!(tree.contains("brew upgrade cyber"), "{tree}");
        assert!(
            name_of(&rt, "welcome/sentence")
                .unwrap()
                .contains("Homebrew")
        );
        let rt = scene_at(cyber_app::scenes::welcome_install_translocated, size);
        let tree = names(&rt);
        assert!(tree.contains("Move Cyber to Applications."), "{tree}");
        assert!(disabled(&rt, "Add to terminal"), "{tree}");
    }
}

fn count(w: &World, line: &str) -> usize {
    w.args().iter().filter(|a| *a == line).count()
}

fn walk(w: &World, rt: &mut Runtime<State>, to: Step) {
    open_at(w, rt, NOT_STARTED);
    let go = |rt: &mut Runtime<State>, at: Step| {
        assert_eq!(step(&rt.state), Some(at));
        assert!(rt.state.welcome_primary(), "{at:?}");
        settle(rt);
    };
    if to == Step::Hello {
        return;
    }
    go(rt, Step::Hello);
    if to == Step::Install {
        return;
    }
    go(rt, Step::Install);
    wait_for(
        rt,
        "the agents and the read",
        |s| matches!(&s.welcome, Slot::Open(w) if matches!(w.detect, Probe::Ready(_)) && w.read == ReadState::Running),
    );
    if to == Step::Detect {
        return;
    }
    go(rt, Step::Detect);
    wait_for(
        rt,
        "the estimate",
        |s| matches!(&s.welcome, Slot::Open(w) if w.estimate.is_some() && w.reading.ended),
    );
    if to == Step::Index {
        return;
    }
    go(rt, Step::Index);
    assert_eq!(count(w, "onboard draft --calls 2"), 0);
    go(rt, Step::Draft);
    wait_for(
        rt,
        "the drafts",
        |s| matches!(&s.welcome, Slot::Open(w) if w.drafting.ended()),
    );
    if to == Step::Draft {
        return;
    }
    go(rt, Step::Draft);
    wait_for(
        rt,
        "the queue",
        |s| matches!(&s.welcome, Slot::Open(w) if w.keep.waiting.is_some()),
    );
    assert!(rt.state.welcome_decide(cyber_app::welcome::How::Keep));
    decided(rt, 1);
    assert!(rt.state.welcome_decide(cyber_app::welcome::How::Dismiss));
    decided(rt, 2);
    assert!(rt.state.welcome_decide(cyber_app::welcome::How::Keep));
    decided(rt, 3);
    if to == Step::Keep {
        return;
    }
    go(rt, Step::Keep);
    wait_for(
        rt,
        "the plan",
        |s| matches!(&s.welcome, Slot::Open(w) if matches!(w.plan, cyber_app::welcome::PlanState::Ready(_))),
    );
    settle(rt);
    if to == Step::Deliver {
        return;
    }
    go(rt, Step::Deliver);
    wait_for(
        rt,
        "the hooks installed",
        |s| matches!(&s.welcome, Slot::Open(w) if w.delivered.is_some() && !w.delivering),
    );
    settle(rt);
    go(rt, Step::Deliver);
    settle(rt);
}

#[test]
fn escape_goes_back_from_every_step_after_hello_and_going_back_runs_nothing() {
    let w = world();
    let mut rt = runtime(&w);
    walk(&w, &mut rt, Step::Schedule);
    assert_eq!(step(&rt.state), Some(Step::Schedule));
    let before = w.args();
    let backwards = [
        Step::Deliver,
        Step::Keep,
        Step::Draft,
        Step::Index,
        Step::Detect,
        Step::Install,
        Step::Hello,
    ];
    for to in backwards {
        key(&mut rt, Key::Escape);
        settle(&mut rt);
        assert_eq!(step(&rt.state), Some(to));
        assert_eq!(w.args(), before, "going back to {to:?} ran something");
    }
    key(&mut rt, Key::Escape);
    settle(&mut rt);
    assert_eq!(
        step(&rt.state),
        Some(Step::Hello),
        "Hello has nowhere to go"
    );
    assert_eq!(w.args(), before);
}

#[test]
fn escape_from_hooks_opens_keeps_done_state_and_each_press_runs_its_command_and_nothing_else() {
    let w = world();
    let mut rt = runtime(&w);
    walk(&w, &mut rt, Step::Deliver);
    key(&mut rt, Key::Escape);
    settle(&mut rt);
    frame(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Keep));
    let before = w.args();
    let done = matches!(&rt.state.welcome, Slot::Open(w) if w.keep_done());
    assert!(done, "Keep opens in its done state");
    let tree = names(&rt);
    assert!(tree.contains("Rules decided."), "{tree}");
    for id in ["R1", "R2", "R3"] {
        assert!(rt.find(&format!("welcome/decided/{id}")).is_some(), "{id}");
    }
    assert_eq!(
        name_of(&rt, "welcome/decided/R1/undo").as_deref(),
        Some("Undo")
    );
    assert_eq!(
        name_of(&rt, "welcome/decided/R2/undo").as_deref(),
        Some("Restore")
    );
    assert_eq!(w.args(), before, "showing the done state ran nothing");

    click(&mut rt, "welcome/decided/R1/undo");
    wait_for(&mut rt, "the rule to be waiting again", |_| {
        ran(&w, "lessons restore R1")
    });
    assert!(ran(&w, "lessons undo R1"));
    let args = w.args();
    let undo = args.iter().position(|a| a == "lessons undo R1").unwrap();
    let restore = args.iter().position(|a| a == "lessons restore R1").unwrap();
    assert!(
        undo < restore,
        "the rule is taken back before it is restored"
    );
    wait_for(&mut rt, "the queue again", |s| {
        matches!(&s.welcome, Slot::Open(w) if w.undoing.is_none()
            && w.keep.waiting.is_some()
            && !w.keep.decided.iter().any(|d| d.id == "R1"))
    });
    assert_eq!(count(&w, "lessons undo R2"), 0);

    click(&mut rt, "welcome/decided/R2/undo");
    wait_for(&mut rt, "the dismissed rule to be restored", |_| {
        ran(&w, "lessons restore R2")
    });
    wait_for(&mut rt, "the queue again", |s| {
        matches!(&s.welcome, Slot::Open(w) if w.undoing.is_none()
            && w.keep.waiting.is_some()
            && !w.keep.decided.iter().any(|d| d.id == "R2"))
    });
    assert_eq!(
        count(&w, "lessons undo R2"),
        0,
        "a dismissed rule is only restored"
    );
    assert_eq!(count(&w, "lessons restore R1"), 1);

    assert!(rt.state.welcome_decide(cyber_app::welcome::How::Keep));
    wait_for(
        &mut rt,
        "the new decision",
        |s| matches!(&s.welcome, Slot::Open(w) if w.keep.deciding.is_none()),
    );
    assert_eq!(
        count(&w, "onboard keep R1 --keep"),
        2,
        "after an undo the step can be done again"
    );
}

#[test]
fn escape_from_hooks_back_to_keep_then_forward_does_not_install_hooks_again() {
    let w = world();
    let mut rt = runtime(&w);
    walk(&w, &mut rt, Step::Schedule);
    key(&mut rt, Key::Escape);
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Deliver));
    let before = w.args();
    assert!(rt.state.welcome_primary());
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Schedule));
    assert_eq!(w.args(), before, "forward from a done step runs nothing");
}

#[test]
fn hooks_opens_done_with_each_agent_and_remove_hooks_runs_its_uninstall() {
    let w = world();
    let mut rt = runtime(&w);
    walk(&w, &mut rt, Step::Schedule);
    key(&mut rt, Key::Escape);
    settle(&mut rt);
    frame(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Deliver));
    let before = w.args();
    assert!(names(&rt).contains("Hooks installed."));
    assert_eq!(
        name_of(&rt, "welcome/hooked/claude-code/remove").as_deref(),
        Some("Remove hooks")
    );
    assert!(
        rt.find("welcome/hooked/codex/remove").is_none(),
        "codex was not hooked"
    );
    assert_eq!(count(&w, "hooks uninstall --agent claude-code"), 0);

    click(&mut rt, "welcome/hooked/claude-code/remove");
    wait_for(&mut rt, "the hooks to come out", |_| {
        ran(&w, "hooks uninstall --agent claude-code")
    });
    wait_for(&mut rt, "the plan again", |s| {
        matches!(&s.welcome, Slot::Open(w) if w.undoing.is_none()
            && w.delivered.is_none()
            && matches!(w.plan, cyber_app::welcome::PlanState::Ready(_)))
    });
    assert_eq!(
        count(&w, "onboard deliver --plan"),
        count_before(&before, "onboard deliver --plan") + 1,
        "the step looks again after the undo"
    );
    assert!(rt.state.welcome_primary());
    wait_for(
        &mut rt,
        "the hooks installed again",
        |s| matches!(&s.welcome, Slot::Open(w) if w.delivered.is_some() && !w.delivering),
    );
    assert_eq!(
        count(&w, "onboard deliver --agent claude-code"),
        2,
        "after an undo the step can be done again"
    );
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Deliver));
    assert!(rt.state.welcome_primary());
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Schedule));
}

fn count_before(args: &[String], line: &str) -> usize {
    args.iter().filter(|a| *a == line).count()
}

#[test]
fn agents_opens_done_and_leave_out_runs_config_add_once_per_folder() {
    let w = world();
    let mut rt = runtime(&w);
    walk(&w, &mut rt, Step::Index);
    key(&mut rt, Key::Escape);
    settle(&mut rt);
    frame(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Detect));
    let before = w.args();
    assert!(matches!(&rt.state.welcome, Slot::Open(w) if w.agents_done()));
    let tree = names(&rt);
    assert!(tree.contains("Read 2 agents."), "{tree}");
    assert!(tree.contains("Its 4 sessions stay in the index"), "{tree}");
    assert_eq!(
        name_of(&rt, "welcome/read/0/leave-out").as_deref(),
        Some("Leave out from now on")
    );
    assert!(
        rt.find("welcome/row/0").is_none(),
        "no tick boxes in the done state"
    );
    assert_eq!(w.args(), before);

    click(&mut rt, "welcome/read/0/leave-out");
    wait_for(
        &mut rt,
        "the folder to be left out",
        |s| matches!(&s.welcome, Slot::Open(w) if w.left_out == ["/sample/claude-a"]),
    );
    assert_eq!(
        count(&w, "config add exclude_roots /sample/claude-a --yes"),
        1
    );
    assert!(names(&rt).contains("Left out from now on. Its 4 sessions stay in the index"));
    assert!(!rt.state.welcome_leave_out("/sample/claude-a"));
    assert!(!rt.state.welcome_leave_out("/sample/not-read"));
    assert_eq!(
        count(&w, "config add exclude_roots /sample/claude-a --yes"),
        1
    );
    assert!(rt.state.welcome_leave_out("/sample/codex"));
    wait_for(
        &mut rt,
        "the second folder",
        |s| matches!(&s.welcome, Slot::Open(w) if w.left_out.len() == 2),
    );
    assert_eq!(count(&w, "config add exclude_roots /sample/codex --yes"), 1);
    assert_eq!(count(&w, "onboard read"), 1, "nothing was read again");
}

#[test]
fn going_forward_from_agents_and_read_done_states_runs_no_second_read_or_draft() {
    let w = world();
    let mut rt = runtime(&w);
    walk(&w, &mut rt, Step::Draft);
    let drafts = count(&w, "onboard draft --calls 2");
    assert_eq!(drafts, 1);
    for to in [Step::Index, Step::Detect] {
        key(&mut rt, Key::Escape);
        settle(&mut rt);
        assert_eq!(step(&rt.state), Some(to));
    }
    assert!(rt.state.welcome_primary());
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Index));
    assert!(rt.state.welcome_primary());
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Draft));
    assert_eq!(
        count(&w, "onboard draft --calls 2"),
        1,
        "the drafts were not asked for again"
    );
    assert_eq!(count(&w, "onboard read"), 1);
    assert_eq!(
        count(&w, "onboard detect"),
        2,
        "Hello's listing and Agents' own, and none for going back and forward"
    );
}

fn with_plist(w: &World) {
    let plist = w.user.join("Library/LaunchAgents/dev.cyber.dream.plist");
    fs::create_dir_all(plist.parent().unwrap()).unwrap();
    fs::write(plist, "<plist/>").unwrap();
}

#[test]
fn nightly_shows_the_time_set_and_remove_schedule_runs_the_uninstall() {
    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, AT_SCHEDULE);
    settle(&mut rt);
    assert!(!rt.state.welcome_remove_schedule(), "nothing is scheduled");
    assert!(rt.find("welcome/scheduled/remove").is_none());
    assert_eq!(count(&w, "schedule uninstall"), 0);

    let w = world();
    with_plist(&w);
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, AT_SCHEDULE);
    settle(&mut rt);
    frame(&mut rt);
    let tree = names(&rt);
    assert!(tree.contains("Nightly run is on."), "{tree}");
    assert!(
        tree.contains("Every night at 03:30, while this Mac is awake."),
        "{tree}"
    );
    assert_eq!(
        count(&w, "schedule uninstall"),
        0,
        "showing it runs nothing"
    );
    click(&mut rt, "welcome/scheduled/remove");
    wait_for(
        &mut rt,
        "the schedule to come out",
        |s| matches!(&s.welcome, Slot::Open(w) if w.undoing.is_none() && w.scheduled.is_none()),
    );
    assert_eq!(count(&w, "schedule uninstall"), 1);
    frame(&mut rt);
    assert!(names(&rt).contains("Learn while you sleep."));
    assert!(!rt.state.welcome_remove_schedule());
    assert_eq!(count(&w, "schedule uninstall"), 1);
    assert!(
        rt.state.welcome_primary(),
        "after an undo the step can be done again"
    );
    wait_for(&mut rt, "you're set", |s| step(s) == Some(Step::Done));
    settle(&mut rt);
    assert!(
        w.args()
            .iter()
            .any(|a| a.starts_with("onboard schedule --at 03:30"))
    );
}

#[test]
fn under_an_agent_marker_every_undo_is_refused_and_nothing_is_spawned() {
    let w = world();
    with_plist(&w);
    let mut rt = runtime(&w);
    let user_home = rt.state.dirs.user_home.clone();

    cyber_app::scenes::welcome_detect_done(&mut rt.state);
    as_agent(&mut rt);
    frame(&mut rt);
    assert!(disabled(&rt, "Leave out from now on"));
    assert!(!rt.state.welcome_leave_out("/Users/sample/.claude/projects"));

    cyber_app::scenes::welcome_keep_done(&mut rt.state);
    as_agent(&mut rt);
    frame(&mut rt);
    assert!(disabled(&rt, "Undo") && disabled(&rt, "Restore"));
    assert!(!rt.state.welcome_undo_rule("R1"));
    assert!(!rt.state.welcome_undo_rule("R2"));

    cyber_app::scenes::welcome_deliver_done(&mut rt.state);
    as_agent(&mut rt);
    frame(&mut rt);
    assert!(disabled(&rt, "Remove hooks"));
    assert!(!rt.state.welcome_remove_hooks("claude-code"));

    cyber_app::scenes::welcome_schedule_done(&mut rt.state);
    as_agent(&mut rt);
    frame(&mut rt);
    assert!(disabled(&rt, "Remove schedule"));
    assert!(!rt.state.welcome_remove_schedule());

    assert!(
        w.args().is_empty(),
        "no command was spawned: {:?}",
        w.args()
    );

    rt.state.person = Person::present();
    rt.state.dirs.user_home = user_home;
    cyber_app::scenes::welcome_keep_done(&mut rt.state);
    assert!(
        rt.state.welcome_undo_rule("R1"),
        "the same press runs when nobody is watching"
    );
    wait_for(&mut rt, "the undo", |_| ran(&w, "lessons undo R1"));
}

#[test]
fn a_press_with_no_matching_done_state_runs_nothing() {
    let w = world();
    let mut rt = runtime(&w);
    at_keep(&w, &mut rt);
    assert!(
        !rt.state.welcome_undo_rule("R1"),
        "Keep is not in its done state"
    );
    assert!(!rt.state.welcome_remove_hooks("claude-code"));
    assert!(!rt.state.welcome_remove_schedule());
    assert!(!rt.state.welcome_leave_out("/sample/claude-a"));
    assert!(
        !w.args().iter().any(|a| a.starts_with("lessons")
            || a.starts_with("hooks")
            || a.starts_with("schedule")
            || a.starts_with("config add")),
        "{:?}",
        w.args()
    );
}

#[test]
fn a_window_resumed_late_goes_back_through_steps_it_finished_earlier_without_asking_the_engine() {
    let w = world();
    let mut rt = runtime(&w);
    at_keep(&w, &mut rt);
    let before = w.args();
    for (to, earlier) in [
        (Step::Draft, true),
        (Step::Index, true),
        (Step::Detect, true),
    ] {
        key(&mut rt, Key::Escape);
        settle(&mut rt);
        frame(&mut rt);
        assert_eq!(step(&rt.state), Some(to));
        let got = matches!(&rt.state.welcome, Slot::Open(w) if w.earlier());
        assert_eq!(got, earlier, "{to:?}");
        assert!(names(&rt).contains("Done earlier"));
    }
    assert_eq!(w.args(), before);
    for to in [Step::Index, Step::Draft, Step::Keep] {
        assert!(rt.state.welcome_primary());
        settle(&mut rt);
        assert_eq!(step(&rt.state), Some(to));
    }
    assert_eq!(count(&w, "onboard read"), 0);
    assert_eq!(count(&w, "onboard draft --calls 2"), 0);
}

fn detect_of(agents: &[(&str, u64)]) -> String {
    let agents: Vec<Value> = agents
        .iter()
        .map(|(tool, sessions)| serde_json::json!({"tool": tool, "sessions": sessions, "dirs": []}))
        .collect();
    format!(
        "{}\n",
        serde_json::json!({"event": "detect", "agents": agents, "looked_in": []})
    )
}

fn hello_listed(rt: &mut Runtime<State>) {
    wait_for(
        rt,
        "Hello's listing to end",
        |s| matches!(&s.welcome, Slot::Open(w) if w.hello_run.is_none()),
    );
}

fn the_name(rt: &mut Runtime<State>, index: usize, secs: f32) {
    rt.state.window_key = false;
    if let Slot::Open(w) = &mut rt.state.welcome {
        w.name = w.name.clone().seek(index, secs);
    }
    frame(rt);
}

fn hello_name(rt: &Runtime<State>) -> Typer {
    match &rt.state.welcome {
        Slot::Open(w) => w.name.clone(),
        _ => panic!("welcome is not open"),
    }
}

fn names_of(t: &Typer) -> Vec<&str> {
    t.names().iter().map(String::as_str).collect()
}

#[test]
fn hello_starts_with_claude_code_codex_and_cursor_until_the_listing_answers() {
    let w = Typer::default();
    assert_eq!(names_of(&w), FALLBACK);
    assert_eq!(cyber_app::welcome::Welcome::at(Step::Hello).name, w);
}

#[test]
fn hello_names_the_agents_detect_found_most_sessions_first_and_at_most_three() {
    let w = world();
    w.put(
        "detect.json",
        &detect_of(&[
            ("codex", 3),
            ("gemini", 1),
            ("cursor", 9),
            ("claude-code", 6),
        ]),
    );
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, NOT_STARTED);
    hello_listed(&mut rt);
    assert_eq!(
        names_of(&hello_name(&rt)),
        FALLBACK,
        "swaps at a name's end"
    );
    the_name(&mut rt, 0, 0.0);
    if let Slot::Open(o) = &mut rt.state.welcome {
        o.name.advance(2.6);
    }
    let t = hello_name(&rt);
    assert_eq!(names_of(&t), ["Cursor", "Claude Code", "Codex"]);
    assert_eq!(t.name(), "Cursor");
    assert!(w.args().contains(&"onboard detect".to_owned()));
}

#[test]
fn hello_keeps_the_fallback_names_when_detect_finds_none_or_fails() {
    for line in [
        detect_of(&[]),
        "{\"event\":\"error\",\"message\":\"no\"}\n".to_owned(),
    ] {
        let w = world();
        w.put("detect.json", &line);
        let mut rt = runtime(&w);
        open_at(&w, &mut rt, NOT_STARTED);
        hello_listed(&mut rt);
        the_name(&mut rt, 0, 0.0);
        if let Slot::Open(o) = &mut rt.state.welcome {
            o.name.advance(30.0);
        }
        assert_eq!(names_of(&hello_name(&rt)), FALLBACK);
        assert_eq!(step(&rt.state), Some(Step::Hello));
        assert!(
            rt.state
                .welcome_shown()
                .is_some_and(|w| w.error_of.is_none())
        );
    }
}

#[test]
fn hellos_listing_writes_nothing_starts_no_read_and_runs_under_an_agent_too() {
    let w = world();
    let mut rt = runtime(&w);
    as_agent(&mut rt);
    open_at(&w, &mut rt, NOT_STARTED);
    hello_listed(&mut rt);
    let args = w.args();
    assert!(args.contains(&"onboard detect".to_owned()), "{args:?}");
    assert!(
        !args.iter().any(|a| a.starts_with("onboard")
            && !matches!(a.as_str(), "onboard status" | "onboard detect")),
        "{args:?}"
    );
    let shown = rt.state.welcome_shown().unwrap();
    assert!(matches!(shown.detect, Probe::Idle));
    assert_eq!(shown.read, ReadState::Idle);
    assert_eq!(step(&rt.state), Some(Step::Hello));
}

#[test]
fn hello_asks_the_bundled_engine_when_none_is_installed() {
    let w = world();
    let mut rt = runtime(&w);
    let dir = w.user.join("Applications/Cyber.app/Contents/Helpers");
    fs::create_dir_all(&dir).unwrap();
    let bundled = dir.join("cyber");
    fs::write(&bundled, FAKE).unwrap();
    fs::set_permissions(&bundled, fs::Permissions::from_mode(0o755)).unwrap();
    fs::remove_file(w.user.join(".local/bin/cyber")).unwrap();
    rt.state.bundle = Some(bundled);
    w.status(NOT_STARTED);
    rt.state.ask_welcome(false);
    wait_for(&mut rt, "the status answer", |s| !s.welcome_asking());
    hello_listed(&mut rt);
    assert!(
        w.args().contains(&"onboard detect".to_owned()),
        "{:?}",
        w.args()
    );
}

#[test]
fn the_name_types_mid_name_and_nothing_else_in_hello_moves_or_changes() {
    for size in SIZES {
        let mut rt = scene_at(cyber_app::scenes::welcome_hello, size);
        let keys = [
            "welcome/headline",
            "welcome/headline/then",
            "welcome/headline/name",
            "welcome/sentence",
            "welcome/primary",
            "welcome/leave",
            "welcome/evidence-panel",
            "welcome/hello/example",
            "welcome/foot",
        ];
        let first: Vec<_> = keys.iter().map(|k| rect(&rt, k)).collect();
        assert!(first.iter().all(Option::is_some), "{first:?}");
        let tree = names(&rt);
        for (index, secs) in [(0, 0.0), (0, 0.4), (0, 1.0), (0, 2.3), (1, 0.2), (2, 0.5)] {
            the_name(&mut rt, index, secs);
            assert_eq!(
                keys.iter().map(|k| rect(&rt, k)).collect::<Vec<_>>(),
                first,
                "{index} {secs}"
            );
            assert_eq!(names(&rt), tree, "{index} {secs}");
        }
    }
}

#[test]
fn the_accessible_line_is_the_still_one_while_typing_and_with_reduce_motion() {
    let mut rt = scene_at(cyber_app::scenes::welcome_hello, SIZES[0]);
    assert_eq!(
        name_of(&rt, "welcome/headline/then").as_deref(),
        Some(STILL)
    );
    assert_eq!(
        name_of(&rt, "welcome/headline").as_deref(),
        Some("Correct an agent once.")
    );
    let headline = node(&rt.accessibility_json(), "welcome/headline")
        .unwrap()
        .to_string();
    assert!(!headline.contains("Claud"), "{headline}");
    rt.set_system_reduced_motion(true);
    frame(&mut rt);
    assert_eq!(
        name_of(&rt, "welcome/headline/then").as_deref(),
        Some(STILL)
    );
}

#[test]
fn reduce_motion_shows_the_still_line_with_no_caret_and_schedules_no_frames() {
    let w = world();
    let mut rt = runtime(&w);
    rt.set_system_reduced_motion(true);
    open_at(&w, &mut rt, NOT_STARTED);
    hello_listed(&mut rt);
    frame(&mut rt);
    frame(&mut rt);
    assert_eq!(
        name_of(&rt, "welcome/headline/then").as_deref(),
        Some(STILL)
    );
    assert!(rt.find("welcome/headline/caret").is_none());
    assert!(rt.find("welcome/headline/name").is_none());
    assert_eq!(rt.state.welcome_wait(true), None);
    let before = hello_name(&rt);
    std::thread::sleep(Duration::from_millis(150));
    frame(&mut rt);
    assert_eq!(hello_name(&rt), before, "the name never advanced");
}

#[test]
fn the_name_cycles_with_a_caret_and_pauses_while_the_window_is_not_key() {
    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, NOT_STARTED);
    hello_listed(&mut rt);
    the_name(&mut rt, 0, 0.0);
    assert!(rt.find("welcome/headline/caret").is_some());
    assert_eq!(rt.state.welcome_wait(false), None, "no wake while paused");
    std::thread::sleep(Duration::from_millis(250));
    frame(&mut rt);
    assert_eq!(hello_name(&rt).shown(), "", "no letter while not key");
    rt.state.window_key = true;
    assert!(rt.state.welcome_wait(false).is_some());
    frame(&mut rt);
    assert_eq!(
        hello_name(&rt).shown(),
        "",
        "the time spent not key is not counted"
    );
    std::thread::sleep(Duration::from_millis(250));
    frame(&mut rt);
    assert!(!hello_name(&rt).shown().is_empty());
}

#[test]
fn a_press_on_hello_goes_on_while_the_name_is_typing() {
    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, NOT_STARTED);
    hello_listed(&mut rt);
    the_name(&mut rt, 0, 0.4);
    key(&mut rt, Key::Enter);
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Install));
    assert!(rt.find("welcome/headline/caret").is_none());

    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, NOT_STARTED);
    the_name(&mut rt, 1, 1.0);
    click(&mut rt, "welcome/primary");
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Install));
}

fn size_is(rt: &mut Runtime<State>, kept: u64, with: u64) {
    wait_for(rt, "the block size", |s| {
        matches!(&s.welcome, Slot::Open(w)
            if w.keep.size.kept == Some(kept)
                && w.keep.size.with_current == Some(with)
                && w.keep.size.budget == Some(2000))
    });
    frame(rt);
}

fn waiting_ids(rt: &Runtime<State>) -> Vec<String> {
    match &rt.state.welcome {
        Slot::Open(w) => w
            .keep
            .waiting
            .iter()
            .flatten()
            .map(|r| r.id.clone())
            .collect(),
        _ => Vec::new(),
    }
}

fn rest_phase(rt: &Runtime<State>) -> Option<cyber_app::welcome::Rest> {
    match &rt.state.welcome {
        Slot::Open(w) => w.keep.rest.as_ref().map(|r| r.phase.clone()),
        _ => None,
    }
}

fn position(args: &[String], line: &str) -> Option<usize> {
    args.iter().position(|a| a == line)
}

#[test]
fn keep_lists_the_queue_as_chips_with_the_one_on_screen_marked() {
    let w = world();
    let mut rt = runtime(&w);
    at_keep(&w, &mut rt);
    for id in ["R1", "R2", "R3"] {
        assert!(
            rt.find(&format!("welcome/keep/queue/{id}")).is_some(),
            "{id}"
        );
    }
    assert!(has_name(&rt, "Use pnpm, on screen"));
    assert!(has_name(&rt, "Small diffs"));
    assert!(has_name(&rt, "No mocks"));
    assert!(names(&rt).contains("Waiting: Use pnpm, Small diffs, and No mocks"));
    assert!(rt.state.welcome_decide(cyber_app::welcome::How::Dismiss));
    decided(&mut rt, 1);
    frame(&mut rt);
    assert!(rt.find("welcome/keep/queue/R1").is_none());
    assert!(has_name(&rt, "Small diffs, on screen"));
}

#[test]
fn the_block_size_shows_against_the_cap_and_follows_each_keep_dismiss_and_undo() {
    let w = world();
    let mut rt = runtime(&w);
    at_keep(&w, &mut rt);
    size_is(&mut rt, 0, 100);
    let tree = names(&rt);
    assert!(
        tree.contains("Start block size, 0 of 2\u{202f}000 bytes"),
        "{tree}"
    );
    assert!(tree.contains("With this rule 100 bytes."), "{tree}");
    assert!(ran(&w, "onboard preview --rules R1"));

    assert!(rt.state.welcome_decide(cyber_app::welcome::How::Keep));
    decided(&mut rt, 1);
    size_is(&mut rt, 100, 200);
    let tree = names(&rt);
    assert!(
        tree.contains("Start block size, 100 of 2\u{202f}000 bytes"),
        "{tree}"
    );
    assert!(tree.contains("With this rule 200 bytes."), "{tree}");
    assert_eq!(count(&w, "onboard preview --rules R1"), 2);
    assert!(ran(&w, "onboard preview --rules R1,R2"));
    assert!(names(&rt).contains("rules for R1"));

    assert!(rt.state.welcome_decide(cyber_app::welcome::How::Dismiss));
    decided(&mut rt, 2);
    size_is(&mut rt, 100, 200);
    assert!(ran(&w, "onboard preview --rules R1,R3"));

    assert!(rt.state.welcome_decide(cyber_app::welcome::How::Keep));
    decided(&mut rt, 3);
    wait_for(
        &mut rt,
        "the last block",
        |s| matches!(&s.welcome, Slot::Open(w) if w.keep.size.kept == Some(200)),
    );
    assert!(ran(&w, "onboard preview --rules R1,R3"));
    frame(&mut rt);
    assert!(names(&rt).contains("Start block size, 200 of 2\u{202f}000 bytes"));
    assert!(!names(&rt).contains("With this rule"));
}

#[test]
fn the_size_only_reads_what_the_engine_said_and_a_failed_preview_hides_it() {
    let w = world();
    let mut rt = runtime(&w);
    at_keep(&w, &mut rt);
    size_is(&mut rt, 0, 100);
    w.put(
        "preview.json",
        "{\"event\":\"preview\",\"rules\":[],\"text\":\"\"}\n",
    );
    let bin = w.user.join(".local/bin/cyber");
    let script = fs::read_to_string(&bin).unwrap().replace(
        "echo \"{\\\"event\\\":\\\"preview\\\",\\\"budget\\\":2000",
        "exit 3; echo \"{\\\"event\\\":\\\"preview\\\",\\\"budget\\\":2000",
    );
    assert!(script.contains("exit 3; echo"));
    fs::write(&bin, script).unwrap();
    assert!(rt.state.welcome_decide(cyber_app::welcome::How::Keep));
    decided(&mut rt, 1);
    wait_for(
        &mut rt,
        "the size to go",
        |s| matches!(&s.welcome, Slot::Open(w) if w.keep.size.kept.is_none()),
    );
    frame(&mut rt);
    assert!(!names(&rt).contains("Start block size"));
}

#[test]
fn keep_the_other_n_lists_every_title_and_keeps_through_keep_in_turn() {
    let w = world();
    let mut rt = runtime(&w);
    at_keep(&w, &mut rt);
    assert!(has_name(&rt, "Keep all 3"), "{}", names(&rt));
    assert!(rt.state.welcome_keep_rest());
    frame(&mut rt);
    let tree = names(&rt);
    assert!(
        tree.contains("Keep 3 rules: Use pnpm, Small diffs, No mocks"),
        "{tree}"
    );
    assert!(has_name(&rt, "Keep 3"));
    assert!(has_name(&rt, "Cancel"));
    assert!(
        rt.find("welcome/keep/rest").is_none(),
        "the action gives way to the line"
    );
    assert!(disabled(&rt, "Review hooks"));
    assert!(!w.args().iter().any(|a| a.starts_with("onboard keep R")));
    assert!(rt.state.welcome_keep_rest_go());
    wait_for(
        &mut rt,
        "all three",
        |s| matches!(&s.welcome, Slot::Open(w) if w.keep.kept == 3 && w.keep.rest.is_none() && w.keep.deciding.is_none()),
    );
    let args = w.args();
    let at = |id: &str| position(&args, &format!("onboard keep {id} --keep")).unwrap();
    assert!(at("R1") < at("R2") && at("R2") < at("R3"), "{args:?}");
    for id in ["R1", "R2", "R3"] {
        assert_eq!(count(&w, &format!("onboard keep {id} --keep")), 1);
    }
    assert!(!args.iter().any(|a| a.contains("--dismiss")));
    assert!(waiting_ids(&rt).is_empty());
    size_is_kept(&mut rt, 300);
    frame(&mut rt);
    assert!(names(&rt).contains("Start block size, 300 of 2\u{202f}000 bytes"));
    assert!(ran(&w, "onboard preview --rules R1,R2,R3"));
}

fn size_is_kept(rt: &mut Runtime<State>, kept: u64) {
    wait_for(
        rt,
        "the block size",
        |s| matches!(&s.welcome, Slot::Open(w) if w.keep.size.kept == Some(kept)),
    );
}

#[test]
fn cancel_and_escape_close_the_keep_line_and_run_nothing() {
    let w = world();
    let mut rt = runtime(&w);
    at_keep(&w, &mut rt);
    assert!(rt.state.welcome_keep_rest());
    frame(&mut rt);
    click(&mut rt, "welcome/keep/rest/cancel");
    assert_eq!(rest_phase(&rt), None);
    assert!(rt.find("welcome/keep/rest-line").is_none());
    assert!(rt.find("welcome/keep/rest").is_some());

    assert!(rt.state.welcome_keep_rest());
    frame(&mut rt);
    key(&mut rt, Key::Enter);
    settle(&mut rt);
    assert!(
        rest_phase(&rt).is_some(),
        "return presses nothing under the line"
    );
    assert_eq!(step(&rt.state), Some(Step::Keep));
    key(&mut rt, Key::Escape);
    settle(&mut rt);
    assert_eq!(rest_phase(&rt), None);
    assert_eq!(
        step(&rt.state),
        Some(Step::Keep),
        "esc closes the line before it goes back"
    );
    assert!(!w.args().iter().any(|a| a.starts_with("onboard keep R")));
    assert!(!ran(&w, "onboard keep --leave"));
}

#[test]
fn a_failure_in_the_middle_stops_names_what_was_kept_and_try_again_goes_on_from_there() {
    let w = world();
    w.put("fail-R2", "");
    let mut rt = runtime(&w);
    at_keep(&w, &mut rt);
    assert!(rt.state.welcome_keep_rest());
    assert!(rt.state.welcome_keep_rest_go());
    wait_for(&mut rt, "the stop", |s| {
        matches!(&s.welcome, Slot::Open(w)
            if matches!(w.keep.rest.as_ref().map(|r| &r.phase), Some(cyber_app::welcome::Rest::Stopped(_)))
                && w.keep.deciding.is_none())
    });
    frame(&mut rt);
    let args = w.args();
    assert!(ran(&w, "onboard keep R1 --keep"));
    assert!(ran(&w, "onboard keep R2 --keep"));
    assert!(!ran(&w, "onboard keep R3 --keep"), "{args:?}");
    assert_eq!(waiting_ids(&rt), ["R2", "R3"]);
    let tree = names(&rt);
    assert!(
        tree.contains("Kept Use pnpm. Stopped at Small diffs: the note is being written by another Cyber. Still waiting: No mocks."),
        "{tree}"
    );
    assert!(has_name(&rt, "Try again"));
    assert!(!has_name(&rt, "Keep 2"));
    assert!(disabled(&rt, "Review hooks"));

    fs::remove_file(w.fake().join("fail-R2")).unwrap();
    click(&mut rt, "welcome/keep/rest/retry");
    wait_for(
        &mut rt,
        "the rest",
        |s| matches!(&s.welcome, Slot::Open(w) if w.keep.kept == 3 && w.keep.rest.is_none() && w.keep.deciding.is_none()),
    );
    assert_eq!(count(&w, "onboard keep R1 --keep"), 1);
    assert_eq!(count(&w, "onboard keep R2 --keep"), 2);
    assert_eq!(count(&w, "onboard keep R3 --keep"), 1);
    assert!(waiting_ids(&rt).is_empty());
}

#[test]
fn a_failed_first_keep_says_nothing_was_kept_and_cancel_leaves_the_rest_waiting() {
    let w = world();
    w.put("fail-R1", "");
    let mut rt = runtime(&w);
    at_keep(&w, &mut rt);
    assert!(rt.state.welcome_keep_rest());
    assert!(rt.state.welcome_keep_rest_go());
    wait_for(&mut rt, "the stop", |s| {
        matches!(&s.welcome, Slot::Open(w)
            if matches!(w.keep.rest.as_ref().map(|r| &r.phase), Some(cyber_app::welcome::Rest::Stopped(_)))
                && w.keep.deciding.is_none())
    });
    frame(&mut rt);
    assert!(
        names(&rt).contains("Nothing was kept. Stopped at Use pnpm: the note is being written by another Cyber. Still waiting: Small diffs, No mocks."),
        "{}",
        names(&rt)
    );
    assert!(rt.state.welcome_keep_rest_cancel());
    assert_eq!(waiting_ids(&rt), ["R1", "R2", "R3"]);
    assert_eq!(count(&w, "onboard keep R1 --keep"), 1);
    assert!(!ran(&w, "onboard keep R2 --keep"));
}

fn keep_with_already_in(already_in: serde_json::Value) -> (World, Runtime<State>) {
    let w = world();
    let queue = serde_json::json!({
        "event": "queue",
        "waiting": [
            {"id": "R1", "title": "Use pnpm", "rule": "Use pnpm, never npm.", "scope": "machine", "sessions": 3, "reviewer": "the same correction twice", "already_in": already_in, "evidence": []},
            {"id": "R2", "title": "Small diffs", "rule": "Keep the diff small.", "scope": "machine", "sessions": 2, "reviewer": null, "already_in": [], "evidence": []}
        ]
    });
    w.put("queue.json", &format!("{queue}\n"));
    let mut rt = runtime(&w);
    at_keep(&w, &mut rt);
    (w, rt)
}

#[test]
fn a_draft_that_is_in_no_instruction_file_shows_no_mark() {
    let (_w, rt) = keep_with_already_in(serde_json::json!([]));
    assert!(rt.find("welcome/keep/R1/already-in").is_none());
    assert!(!names(&rt).contains("Already in your"), "{}", names(&rt));
    let w = world();
    let mut rt = runtime(&w);
    at_keep(&w, &mut rt);
    assert!(rt.find("welcome/keep/R1/already-in").is_none());
    assert!(!names(&rt).contains("Already in your"));
}

#[test]
fn a_draft_that_is_in_one_instruction_file_says_which() {
    let (w, mut rt) = keep_with_already_in(serde_json::json!([{"file": "CLAUDE.md", "line": 12}]));
    assert!(rt.find("welcome/keep/R1/already-in").is_some());
    assert!(
        names(&rt).contains("Already in your CLAUDE.md."),
        "{}",
        names(&rt)
    );
    assert!(rt.state.welcome_decide(cyber_app::welcome::How::Keep));
    decided(&mut rt, 1);
    assert!(ran(&w, "onboard keep R1 --keep"));
    frame(&mut rt);
    assert!(rt.find("welcome/keep/R2/already-in").is_none());
    assert!(!names(&rt).contains("Already in your"));
}

#[test]
fn a_draft_in_two_instruction_files_names_both_once() {
    let (_w, rt) = keep_with_already_in(serde_json::json!([
        {"file": "CLAUDE.md", "line": 12},
        {"file": "CLAUDE.md", "line": 30},
        {"file": "AGENTS.md", "line": 4}
    ]));
    assert!(
        names(&rt).contains("Already in your CLAUDE.md and AGENTS.md."),
        "{}",
        names(&rt)
    );
}

#[test]
fn keep_the_other_n_shows_only_with_two_waiting_and_not_while_a_rule_is_being_edited() {
    let w = world();
    let one = serde_json::json!({
        "event": "queue",
        "waiting": [{"id": "R1", "title": "Use pnpm", "rule": "Use pnpm, never npm.", "scope": "machine", "sessions": 3, "reviewer": null, "evidence": []}]
    });
    w.put("queue.json", &format!("{one}\n"));
    let mut rt = runtime(&w);
    at_keep(&w, &mut rt);
    assert!(rt.find("welcome/keep/rest").is_none());
    assert!(!rt.state.welcome_keep_rest());

    let w = world();
    let mut rt = runtime(&w);
    at_keep(&w, &mut rt);
    assert!(rt.state.welcome_edit());
    assert!(!rt.state.welcome_keep_rest());
    assert!(rt.state.welcome_close_edit());
    assert!(rt.state.welcome_keep_rest());
    assert!(
        !rt.state.welcome_edit(),
        "the card is held while the line is up"
    );
    assert!(!rt.state.welcome_decide(cyber_app::welcome::How::Keep));
    assert!(!rt.state.welcome_primary());
}

#[test]
fn under_an_agent_keep_the_other_n_is_refused_and_the_size_still_reads() {
    let w = world();
    let mut rt = runtime(&w);
    as_agent(&mut rt);
    at_keep(&w, &mut rt);
    frame(&mut rt);
    assert!(disabled(&rt, "Keep all 3"));
    assert!(!rt.state.welcome_keep_rest());
    assert!(!rt.state.welcome_keep_rest_go());
    click(&mut rt, "welcome/keep/rest");
    assert_eq!(rest_phase(&rt), None);
    size_is(&mut rt, 0, 100);
    assert!(
        !w.args().iter().any(|a| a.starts_with("onboard keep R")),
        "{:?}",
        w.args()
    );
    assert!(ran(&w, "onboard preview --rules R1"));
}

#[test]
fn hooks_shows_each_files_entries_and_none_for_an_unchanged_file() {
    let w = world();
    let mut rt = runtime(&w);
    at_deliver(&w, &mut rt);
    assert!(rt.find("welcome/hooks/0/adds").is_none());
    click(&mut rt, "welcome/hooks/0/entries");
    click(&mut rt, "welcome/hooks/2/entries");
    assert!(rt.find("welcome/hooks/0/adds").is_some());
    assert!(rt.find("welcome/hooks/0/takes").is_none());
    assert!(
        rt.find("welcome/hooks/1/entries").is_none()
            && rt.find("welcome/hooks/1/adds").is_none()
            && rt.find("welcome/hooks/1/takes").is_none(),
        "an unchanged file lists no entries"
    );
    assert!(rt.find("welcome/hooks/2/adds").is_some());
    assert!(rt.find("welcome/hooks/2/takes").is_some());
    let tree = names(&rt);
    assert!(tree.contains("Adds or replaces:"), "{tree}");
    assert!(
        tree.contains("/sample/cyber hook UserPromptSubmit"),
        "{tree}"
    );
    assert!(tree.contains("/sample/cyber hook SessionEnd"), "{tree}");
    assert!(tree.contains("Takes out:"), "{tree}");
}

#[test]
fn hooks_has_one_row_per_profile_named_for_its_agent_and_profile() {
    let w = world();
    let mut rt = runtime(&w);
    at_deliver(&w, &mut rt);
    assert!(
        rt.find("welcome/hooks/2").is_some() && rt.find("welcome/hooks/3").is_none(),
        "two Claude Code profiles and Codex"
    );
    assert_eq!(
        name_of(&rt, "welcome/hooks/0").as_deref(),
        Some("Claude Code, 6 sessions")
    );
    assert_eq!(
        name_of(&rt, "welcome/hooks/1").as_deref(),
        Some("Claude Code, work, 6 sessions")
    );
    assert_eq!(
        name_of(&rt, "welcome/hooks/2").as_deref(),
        Some("Codex, 3 sessions")
    );
    let tree = names(&rt);
    assert!(tree.contains("Claude Code, work"), "{tree}");
}

#[test]
fn hooks_entries_open_one_row_at_a_time_and_close_again() {
    let w = world();
    let mut rt = runtime(&w);
    at_deliver(&w, &mut rt);
    click(&mut rt, "welcome/hooks/2/entries");
    assert!(rt.find("welcome/hooks/2/files").is_some());
    assert!(rt.find("welcome/hooks/0/files").is_none());
    assert_eq!(
        name_of(&rt, "welcome/hooks/2/entries").as_deref(),
        Some("Hide entries")
    );
    click(&mut rt, "welcome/hooks/2/entries");
    assert!(rt.find("welcome/hooks/2/files").is_none());
}

#[test]
fn hooks_counts_the_entries_of_the_ticked_agents_from_the_plan() {
    let w = world();
    let mut rt = runtime(&w);
    at_deliver(&w, &mut rt);
    assert_eq!(
        name_of(&rt, "welcome/headline/then").as_deref(),
        Some("Two entries change.")
    );
    assert!(rt.state.welcome_toggle_agent(1));
    frame(&mut rt);
    assert_eq!(
        name_of(&rt, "welcome/headline/then").as_deref(),
        Some("Four entries change.")
    );
    assert!(rt.state.welcome_toggle_agent(0));
    frame(&mut rt);
    assert_eq!(
        name_of(&rt, "welcome/headline/then").as_deref(),
        Some("Two entries change.")
    );
    assert!(rt.state.welcome_toggle_agent(1));
    frame(&mut rt);
    assert_eq!(name_of(&rt, "welcome/headline/then"), None);
}

#[test]
fn hooks_with_every_file_unchanged_says_nothing_changes() {
    let w = world();
    let plan = serde_json::json!({
        "event": "plan",
        "agents": [{"agent": "claude-code", "default": true, "sessions": 6, "removes": [],
            "files": [{"change": "unchanged", "file": "/sample/claude-a/settings.json", "profile": "default", "lines": null, "removes": null}]}]
    });
    w.put("plan.json", &format!("{plan}\n"));
    let mut rt = runtime(&w);
    at_deliver(&w, &mut rt);
    assert_eq!(
        name_of(&rt, "welcome/headline/then").as_deref(),
        Some("Nothing changes.")
    );
    assert!(rt.find("welcome/hooks/0/adds").is_none());
}

#[test]
fn an_engine_at_contract_six_is_too_old_for_the_app() {
    use cyber_app::welcome::Check;
    let w = world();
    let mut rt = runtime(&w);
    let six = r#"{"event":"status","state":"not_started","resume_at":"install","set_up":false,"declined":[],"engine":{"version":"1.1.0","contract":6}}"#;
    landed_on_install(&w, &mut rt, six);
    assert_eq!(check_of(&rt.state), Some(Check::TooOld));
    assert!(has_name(&rt, "Cyber needs an update."));

    let w = world();
    let mut rt = runtime(&w);
    let current = format!(
        r#"{{"event":"status","state":"not_started","resume_at":"install","set_up":false,"declined":[],"engine":{{"version":"1.1.0","contract":{}}}}}"#,
        cyber_app::onboard::ONBOARD_CONTRACT
    );
    assert_eq!(cyber_app::onboard::ONBOARD_CONTRACT, 9);
    open_at(&w, &mut rt, &current);
    assert_eq!(check_of(&rt.state), Some(Check::Fine));
}

#[test]
fn keeps_line_sits_just_over_the_fixed_footer_and_nothing_in_it_overflows() {
    let line: [(&str, Scene); 2] = [
        ("keep-rest", cyber_app::scenes::welcome_keep_rest),
        ("keep-stopped", cyber_app::scenes::welcome_keep_stopped),
    ];
    for size in SIZES {
        for (name, build) in line {
            let rt = scene_at(build, size);
            let foot = rect(&rt, "welcome/foot").unwrap();
            assert_eq!(foot, [0.0, size.1 - 72.0, size.0, 72.0], "{name} {size:?}");
            let over = rect(&rt, "welcome/keep/rest-line").unwrap();
            assert_eq!(over[0], 0.0, "{name} {size:?}");
            assert_eq!(over[2], size.0, "{name} {size:?}");
            assert!(
                (over[1] + over[3] - foot[1]).abs() < 0.5,
                "{name} {size:?}: the line ends where the footer starts"
            );
            let frame = rect(&rt, "welcome/frame").unwrap();
            assert!(frame[1] + frame[3] <= over[1] + 0.5, "{name} {size:?}");
            let tree = rt.accessibility_json();
            let mut seen = Vec::new();
            reach(&node(&tree, "welcome/keep/rest-line").unwrap(), &mut seen);
            for (key, b) in seen {
                assert!(
                    b[0] >= over[0] && b[0] + b[2] <= over[0] + over[2] + 0.5,
                    "{name} {size:?}: {key} leaves the line"
                );
                assert!(
                    b[1] >= over[1] - 0.5 && b[1] + b[3] <= over[1] + over[3] + 0.5,
                    "{name} {size:?}: {key} leaves the line's height"
                );
            }
            let primary = rect(&rt, "welcome/primary").unwrap();
            assert!(primary[1] >= foot[1], "{name} {size:?}");
        }
    }
}

#[test]
fn keeps_scenes_show_the_queue_chips_in_the_evidence_panel_and_the_block_size_in_the_words_column()
{
    for size in SIZES {
        for build in [
            cyber_app::scenes::welcome_keep as Scene,
            cyber_app::scenes::welcome_keep_rest,
            cyber_app::scenes::welcome_keep_stopped,
        ] {
            let rt = scene_at(build, size);
            let panel = rect(&rt, "welcome/evidence-panel").unwrap();
            let words = rect(&rt, "welcome/column").unwrap();
            let tree = rt.accessibility_json();
            for (key, frame) in [
                ("welcome/keep/queue", panel),
                ("welcome/block/meter", words),
            ] {
                let b = rect(&rt, key).unwrap_or_else(|| panic!("{key} at {size:?}"));
                assert!(
                    b[0] >= frame[0] && b[0] + b[2] <= frame[0] + frame[2] + 0.5,
                    "{key} at {size:?} stays in its column"
                );
            }
            assert!(names_of_tree(&tree).contains("of 2\u{202f}000 bytes"));
        }
    }
}

fn names_of_tree(tree: &Value) -> String {
    tree.to_string()
}

#[test]
fn hooks_entries_wrap_inside_the_evidence_panel_at_the_least_size() {
    for size in SIZES {
        let mut rt = scene_at(cyber_app::scenes::welcome_deliver, size);
        assert!(rt.state.welcome_toggle_entries(0));
        assert!(rt.state.welcome_toggle_entries(1));
        frame(&mut rt);
        let panel = rect(&rt, "welcome/evidence-panel").unwrap();
        let tree = rt.accessibility_json();
        let mut seen = Vec::new();
        reach(&node(&tree, "welcome/hooks").unwrap(), &mut seen);
        let entries: Vec<_> = seen
            .iter()
            .filter(|(k, _)| k.ends_with("/adds") || k.ends_with("/takes"))
            .collect();
        assert_eq!(entries.len(), 3, "{size:?}: {entries:?}");
        for (key, b) in entries {
            assert!(
                b[0] >= panel[0] && b[0] + b[2] <= panel[0] + panel[2] + 0.5,
                "{key} at {size:?} stays in the panel"
            );
        }
        assert_eq!(
            name_of(&rt, "welcome/headline/then").as_deref(),
            Some("Seven entries change.")
        );
    }
}

#[test]
fn a_long_queue_shows_four_chips_and_the_count_of_the_rest_inside_the_panel() {
    let w = world();
    let long = "A rule whose title goes on and on past any chip's width";
    let drafts: Vec<Value> = (1..=6)
        .map(|n| {
            serde_json::json!({"id": format!("R{n}"), "title": format!("{long} {n}"), "rule": "Do it.", "scope": "machine", "sessions": 2, "reviewer": null, "evidence": []})
        })
        .collect();
    w.put(
        "queue.json",
        &format!(
            "{}\n",
            serde_json::json!({"event": "queue", "waiting": drafts})
        ),
    );
    let mut rt = runtime(&w);
    at_keep(&w, &mut rt);
    let panel = rect(&rt, "welcome/evidence-panel").unwrap();
    let queue = rect(&rt, "welcome/keep/queue").unwrap();
    assert!(
        queue[0] + queue[2] <= panel[0] + panel[2] + 0.5,
        "{queue:?} {panel:?}"
    );
    for n in 1..=4 {
        assert!(
            rt.find(&format!("welcome/keep/queue/R{n}")).is_some(),
            "R{n}"
        );
    }
    assert!(rt.find("welcome/keep/queue/R5").is_none());
    assert_eq!(
        name_of(&rt, "welcome/keep/queue/more").as_deref(),
        Some("+2")
    );
    assert!(has_name(&rt, "Keep all 6"));
}

fn keep_ids(w: &World) -> Vec<String> {
    w.args()
        .iter()
        .filter(|a| a.starts_with("onboard keep R"))
        .cloned()
        .collect()
}

#[test]
fn keep_arrows_move_between_waiting_drafts_and_write_nothing() {
    let w = world();
    let mut rt = runtime(&w);
    at_keep(&w, &mut rt);
    assert!(names(&rt).contains("Rule 1 of 3"));
    assert!(
        disabled(&rt, "Previous draft"),
        "there is none before the first"
    );
    assert!(!disabled(&rt, "Next draft"));
    click(&mut rt, "welcome/keep/next");
    assert!(names(&rt).contains("Rule 2 of 3"));
    assert!(
        names(&rt).contains("Small diffs"),
        "the second draft shows its own title"
    );
    click(&mut rt, "welcome/keep/next");
    assert!(names(&rt).contains("Rule 3 of 3"));
    assert!(disabled(&rt, "Next draft"), "there is none after the last");
    assert!(!rt.state.welcome_move(1), "the last is the end");
    click(&mut rt, "welcome/keep/prev");
    assert!(names(&rt).contains("Rule 2 of 3"));
    assert!(rt.state.welcome_move(-1));
    assert!(!rt.state.welcome_move(-1), "the first is the start");
    frame(&mut rt);
    assert!(names(&rt).contains("Rule 1 of 3"));
    assert!(
        keep_ids(&w).is_empty(),
        "moving writes nothing: {:?}",
        w.args()
    );
}

#[test]
fn keep_arrow_keys_move_and_the_hint_names_every_key() {
    let w = world();
    let mut rt = runtime(&w);
    at_keep(&w, &mut rt);
    assert_eq!(
        name_of(&rt, "welcome/resume").as_deref(),
        Some("← → to move · ⌫ dismiss · E edit")
    );
    key(&mut rt, Key::Right);
    assert!(names(&rt).contains("Rule 2 of 3"));
    key(&mut rt, Key::Right);
    key(&mut rt, Key::Right);
    assert!(names(&rt).contains("Rule 3 of 3"));
    key(&mut rt, Key::Left);
    assert!(names(&rt).contains("Rule 2 of 3"));
    assert!(keep_ids(&w).is_empty(), "{:?}", w.args());
}

#[test]
fn keep_acts_on_the_draft_that_is_shown_not_the_first() {
    let w = world();
    let mut rt = runtime(&w);
    at_keep(&w, &mut rt);
    key(&mut rt, Key::Right);
    assert!(rt.state.welcome_decide(cyber_app::welcome::How::Keep));
    decided(&mut rt, 1);
    assert!(ran(&w, "onboard keep R2 --keep"), "{:?}", w.args());
    assert!(!ran(&w, "onboard keep R1 --keep"));
    frame(&mut rt);
    assert!(
        rt.find("welcome/keep/queue/R1").is_some(),
        "the first draft still waits"
    );
    assert!(rt.find("welcome/keep/queue/R2").is_none());
}

#[test]
fn backspace_dismisses_the_shown_draft_and_e_edits_it() {
    let w = world();
    let mut rt = runtime(&w);
    at_keep(&w, &mut rt);
    key(&mut rt, Key::Right);
    key(&mut rt, Key::Backspace);
    decided(&mut rt, 1);
    assert!(ran(&w, "onboard keep R2 --dismiss"), "{:?}", w.args());
    assert!(!ran(&w, "onboard keep R1 --dismiss"));
    frame(&mut rt);

    key(&mut rt, Key::Text("e".to_owned()));
    assert!(rt.find("welcome/edit/title").is_some(), "e opens the edit");
    assert!(
        keep_ids(&w).len() == 1,
        "opening it writes nothing: {:?}",
        w.args()
    );
    key(&mut rt, Key::Backspace);
    assert!(
        rt.find("welcome/edit/title").is_some(),
        "backspace in the sheet edits text, it does not dismiss"
    );
    assert_eq!(keep_ids(&w).len(), 1, "{:?}", w.args());
}

#[test]
fn keep_keys_do_nothing_with_a_modifier_or_on_another_step() {
    let w = world();
    let mut rt = runtime(&w);
    at_keep(&w, &mut rt);
    let held = KeyEvent {
        key: Key::Backspace,
        mods: Mods {
            alt: true,
            ..Mods::default()
        },
    };
    assert!(!rt.state.welcome_key(&held));
    let held = KeyEvent {
        key: Key::Right,
        mods: Mods {
            shift: true,
            ..Mods::default()
        },
    };
    assert!(!rt.state.welcome_key(&held));
    assert!(keep_ids(&w).is_empty());

    let w = world();
    let mut rt = runtime(&w);
    at_deliver(&w, &mut rt);
    let before = w.args().len();
    key(&mut rt, Key::Backspace);
    key(&mut rt, Key::Text("e".to_owned()));
    key(&mut rt, Key::Right);
    assert_eq!(w.args().len(), before, "{:?}", w.args());
}

#[test]
fn the_keep_primary_has_no_return_keycap_to_claim_on_dismiss() {
    let w = world();
    let mut rt = runtime(&w);
    at_keep(&w, &mut rt);
    frame(&mut rt);
    assert!(rt.find("welcome/keep/R1/keep/return").is_none());
}

#[test]
fn hello_tabs_switch_by_click_and_by_arrow_key_and_show_the_rule() {
    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, NOT_STARTED);
    settle(&mut rt);
    frame(&mut rt);
    let before = w.args();
    assert!(rt.find("welcome/hello/quote/0").is_some());
    assert!(
        rt.find("welcome/hello/rule/rule").is_some(),
        "the quotes tab ends with the rule they make"
    );
    assert!(rt.find("welcome/hello/rule/from").is_some());
    assert!(rt.find("welcome/hello/rule/check").is_some());
    let quote = rect(&rt, "welcome/hello/quote/2").unwrap();
    let rule = rect(&rt, "welcome/hello/rule/rule").unwrap();
    assert!(
        rule[1] >= quote[1] + quote[3],
        "the rule sits under the quotes"
    );
    assert_eq!(
        name_of(&rt, "welcome/hello/tab/said").as_deref(),
        Some("What you said")
    );
    click(&mut rt, "welcome/hello/tab/rule");
    assert!(rt.find("welcome/hello/rule/rule").is_some());
    assert!(rt.find("welcome/hello/quote/0").is_none());
    key(&mut rt, Key::Left);
    assert!(rt.find("welcome/hello/quote/0").is_some());
    key(&mut rt, Key::Right);
    assert!(rt.find("welcome/hello/rule/rule").is_some());
    key(&mut rt, Key::Right);
    assert!(rt.find("welcome/hello/rule/rule").is_some(), "right stays");
    assert_eq!(step(&rt.state), Some(Step::Hello), "tabs go nowhere");
    assert_eq!(w.args(), before, "and write nothing");
}

#[test]
fn hello_names_what_it_works_with_and_states_the_honest_claim() {
    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, NOT_STARTED);
    settle(&mut rt);
    frame(&mut rt);
    for agent in ["claude-code", "codex", "cursor", "opencode"] {
        assert!(
            rt.find(&format!("welcome/works-with/{agent}")).is_some(),
            "{agent}"
        );
    }
    let tree = names(&rt);
    assert!(tree.contains("what you keep correcting"), "{tree}");
    assert!(
        tree.contains("Nothing leaves this Mac until you press Start drafting."),
        "{tree}"
    );
}

#[test]
fn draft_tabs_show_only_whats_sent_before_a_press_and_both_after() {
    let w = world();
    let mut rt = runtime(&w);
    at_estimate(&w, &mut rt);
    settle(&mut rt);
    frame(&mut rt);
    assert!(
        rt.find("welcome/draft/tab/sent").is_none()
            && rt.find("welcome/draft/tab/drafting").is_none(),
        "before a press there is one view, not tabs"
    );

    let mut rt = scene_at(cyber_app::scenes::welcome_draft, SIZES[0]);
    assert!(rt.find("welcome/draft/tab/drafting").is_some());
    assert!(rt.find("welcome/draft/tab/sent").is_some());
    assert!(!rt.state.welcome_show_all(), "show all is a sent view");
    click(&mut rt, "welcome/draft/tab/sent");
    assert!(rt.state.welcome_show_all());
    click(&mut rt, "welcome/draft/tab/drafting");
    key(&mut rt, Key::Left);
    key(&mut rt, Key::Right);
    assert!(rt.find("welcome/draft/tab/drafting").is_some());
}

#[test]
fn the_draft_header_counts_the_call_while_it_runs_and_the_calls_once_sent() {
    let rt = scene_at(cyber_app::scenes::welcome_draft, SIZES[0]);
    let aside = name_of(&rt, "welcome/evidence-aside").unwrap_or_default();
    assert!(
        aside.starts_with("Call ") && aside.contains(" of "),
        "{aside}"
    );
    let rt = scene_at(cyber_app::scenes::welcome_draft_sent, SIZES[0]);
    let aside = name_of(&rt, "welcome/evidence-aside").unwrap_or_default();
    assert!(
        aside.ends_with("calls") || aside.ends_with("call"),
        "{aside}"
    );
}

#[test]
fn draft_says_what_is_sent_in_the_prototypes_words() {
    let rt = scene_at(cyber_app::scenes::welcome_draft_start, SIZES[0]);
    let tree = names(&rt);
    assert!(tree.contains("Draft with a model."), "{tree}");
    assert!(
        tree.contains(
            "Cyber sends only the turns around each correction, with keys and personal data taken out."
        ),
        "{tree}"
    );
    assert!(tree.contains("See what’s sent first."), "{tree}");
}

#[test]
fn night_steps_by_fifteen_minutes_with_the_arrows_and_wraps_the_day() {
    use cyber_app::welcome::night_stepped;
    assert_eq!(night_stepped("03:30", 15), "03:45");
    assert_eq!(night_stepped("03:45", 15), "04:00");
    assert_eq!(night_stepped("03:30", -15), "03:15");
    assert_eq!(night_stepped("23:50", 15), "00:05");
    assert_eq!(night_stepped("00:05", -15), "23:50");
    assert_eq!(night_stepped("nonsense", 15), "03:45");

    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, AT_SCHEDULE);
    settle(&mut rt);
    frame(&mut rt);
    assert!(
        rt.find("welcome/night/zone").is_some(),
        "the time zone shows"
    );
    click(&mut rt, "welcome/night/up");
    assert_eq!(
        rt.state.welcome_night().map(|t| t.text.clone()),
        Some("03:45".to_owned())
    );
    click(&mut rt, "welcome/night/down");
    click(&mut rt, "welcome/night/down");
    assert_eq!(
        rt.state.welcome_night().map(|t| t.text.clone()),
        Some("03:15".to_owned())
    );
    assert!(
        w.args().iter().all(|a| !a.starts_with("onboard schedule")),
        "stepping schedules nothing"
    );
    assert!(rt.state.welcome_primary());
    wait_for(&mut rt, "you're set", |s| step(s) == Some(Step::Done));
    assert!(ran(&w, "onboard schedule --at 03:15"), "{:?}", w.args());
}

#[test]
fn nightly_says_what_the_prototype_says() {
    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, AT_SCHEDULE);
    settle(&mut rt);
    frame(&mut rt);
    let tree = names(&rt);
    assert!(tree.contains("Learn while you sleep."), "{tree}");
    assert!(!tree.contains("Undo a rule from Memory."), "{tree}");
}

#[test]
fn done_shows_what_was_kept_hooked_and_the_nightly_time_and_opens_home_on_return() {
    let w = world();
    let mut rt = runtime(&w);
    cyber_app::scenes::welcome_done(&mut rt.state);
    frame(&mut rt);
    settle(&mut rt);
    let tree = names(&rt);
    assert!(tree.contains("You’re set."), "{tree}");
    assert!(tree.contains("Open Cyber"), "{tree}");
    assert!(rt.find("welcome/back").is_none(), "nothing to go back to");
    assert!(rt.find("welcome/leave").is_none());
    assert!(tree.contains("03:30"), "the nightly time shows: {tree}");
    key(&mut rt, Key::Enter);
    assert!(!rt.state.welcome_open(), "Return opens Cyber");
}

#[test]
fn done_after_a_skipped_schedule_says_off_and_toasts_that_it_is_off() {
    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, AT_SCHEDULE);
    settle(&mut rt);
    assert!(rt.state.welcome_leave());
    wait_for(&mut rt, "you're set", |s| step(s) == Some(Step::Done));
    settle(&mut rt);
    frame(&mut rt);
    assert!(names(&rt).contains("Off"), "{}", names(&rt));
    click(&mut rt, "welcome/primary");
    assert!(!rt.state.welcome_open());
    frame(&mut rt);
    assert!(
        names(&rt).contains("The nightly run is off"),
        "{}",
        names(&rt)
    );
}

#[test]
fn done_has_no_back_and_escape_stays_on_it() {
    let mut rt = scene_at(cyber_app::scenes::welcome_done, SIZES[0]);
    assert!(!rt.state.welcome_back());
    key(&mut rt, Key::Escape);
    assert_eq!(step(&rt.state), Some(Step::Done));
    assert_eq!(Step::Done.back(), None);
    assert!(!Step::Done.writes());
}

#[test]
fn the_new_scenes_hold_their_frame_at_both_sizes() {
    let extra: [(&str, Scene); 4] = [
        ("hello-rule", cyber_app::scenes::welcome_hello_rule),
        ("draft-sent", cyber_app::scenes::welcome_draft_sent),
        ("keep-second", cyber_app::scenes::welcome_keep_second),
        ("done", cyber_app::scenes::welcome_done),
    ];
    for size in SIZES {
        for (name, build) in extra {
            let rt = scene_at(build, size);
            let tree = rt.accessibility_json();
            let column = rect(&rt, "welcome/column").unwrap();
            let foot = rect(&rt, "welcome/foot").unwrap();
            assert_eq!(foot, [0.0, size.1 - 72.0, size.0, 72.0], "{name} {size:?}");
            let mut seen = Vec::new();
            reach(&node(&tree, "welcome/column").unwrap(), &mut seen);
            for (key, b) in seen {
                assert!(
                    b[0] + b[2] <= column[0] + column[2] + 0.5,
                    "{name} {size:?}: {key} ends right of the column"
                );
                assert!(
                    b[1] + b[3] <= foot[1],
                    "{name} {size:?}: {key} runs into the footer"
                );
            }
            let panel = rect(&rt, "welcome/evidence-panel").unwrap();
            assert!(
                panel[0] + panel[2] <= column_right(size.0) + 0.5,
                "{name} {size:?}"
            );
            assert!(
                panel[1] + panel[3] <= foot[1] + 0.5,
                "{name} {size:?}: the panel reaches the footer"
            );
        }
    }
}

#[test]
fn agent_marks_are_drawn_for_the_four_known_agents_and_a_letter_mark_for_the_rest() {
    let rt = scene_at(cyber_app::scenes::welcome_detect, SIZES[0]);
    let tree = names(&rt);
    assert!(
        tree.contains("Claude Code") && tree.contains("Codex"),
        "{tree}"
    );
    assert!(cyber_app::ui::icons::agent_svg("claude-code").is_some());
    assert!(cyber_app::ui::icons::agent_svg("codex").is_some());
    assert!(cyber_app::ui::icons::agent_svg("cursor").is_some());
    assert!(cyber_app::ui::icons::agent_svg("opencode").is_some());
    assert!(cyber_app::ui::icons::agent_svg("gemini").is_none());
}

fn states_of(rt: &Runtime<State>, key: &str) -> Vec<String> {
    node(&rt.accessibility_json(), key)
        .and_then(|n| n["states"].as_array().cloned())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect()
}

#[test]
fn agents_headline_counts_the_rows_the_grid_shows_and_a_left_out_row_is_unticked() {
    let rt = scene_at(cyber_app::scenes::welcome_detect, SIZES[0]);
    assert_eq!(
        name_of(&rt, "welcome/headline").as_deref(),
        Some("Found 4 agents.")
    );
    for i in 0..4 {
        assert!(rt.find(&format!("welcome/row/{i}")).is_some(), "row {i}");
    }
    assert!(rt.find("welcome/row/4").is_none());
    assert!(states_of(&rt, "welcome/row/0").contains(&"checked".to_owned()));
    assert!(!states_of(&rt, "welcome/row/3").contains(&"checked".to_owned()));
}

#[test]
fn hooks_collapsed_rows_are_close_to_the_mocks_height_and_the_entries_line_is_small() {
    for size in SIZES {
        let rt = scene_at(cyber_app::scenes::welcome_deliver, size);
        let row = rect(&rt, "welcome/hooks/0/row").unwrap();
        assert!(row[3] <= 62.0, "{size:?}: a collapsed row is {}", row[3]);
        let link = rect(&rt, "welcome/hooks/0/entries").unwrap();
        assert!(link[3] <= 24.0, "{size:?}: the entries line is {}", link[3]);
        let first = rect(&rt, "welcome/hooks/0").unwrap();
        assert!(first[3] <= 48.0, "{size:?}: the agent line is {}", first[3]);
    }
}

#[test]
fn keep_all_is_the_footers_secondary_button_beside_the_primary() {
    for size in SIZES {
        let rt = scene_at(cyber_app::scenes::welcome_keep_second, size);
        let all = rect(&rt, "welcome/keep/rest").unwrap();
        let foot = rect(&rt, "welcome/foot").unwrap();
        let primary = rect(&rt, "welcome/primary").unwrap();
        assert!(
            all[1] >= foot[1] && all[1] + all[3] <= foot[1] + foot[3],
            "{size:?}: Keep all sits in the footer"
        );
        assert!(all[0] + all[2] < primary[0], "{size:?}: before the primary");
        assert_eq!(
            name_of(&rt, "welcome/keep/rest").as_deref(),
            Some("Keep all 3"),
            "N counts the drafts still waiting, the one on screen too"
        );
        assert!(rt.find("welcome/leave").is_none());
        let panel = rect(&rt, "welcome/evidence-panel").unwrap();
        assert!(
            all[1] > panel[1] + panel[3] || all[0] < panel[0] || all[1] >= foot[1],
            "{size:?}: it left the panel"
        );
    }
}

#[test]
fn nightly_follows_the_mock_with_skip_nightly_and_no_uninstall_block() {
    let rt = scene_at(cyber_app::scenes::welcome_schedule, SIZES[0]);
    assert_eq!(
        name_of(&rt, "welcome/leave").as_deref(),
        Some("Skip nightly")
    );
    assert!(rt.find("welcome/details").is_none());
    assert!(rt.find("welcome/details/open").is_none());
    assert!(rt.find("welcome/uninstall/hooks").is_none());
    assert!(rt.find("welcome/uninstall/schedule").is_none());
    let tree = names(&rt);
    assert!(!tree.contains("Calls"), "{tree}");
}

#[test]
fn done_has_the_set_up_line_the_docs_button_and_the_settings_caption() {
    let mut rt = scene_at(cyber_app::scenes::welcome_done, SIZES[0]);
    let eyebrow = rect(&rt, "welcome/eyebrow").unwrap();
    let headline = rect(&rt, "welcome/headline").unwrap();
    assert!(eyebrow[1] + eyebrow[3] <= headline[1]);
    assert_eq!(name_of(&rt, "welcome/eyebrow").as_deref(), Some("Set up"));
    assert_eq!(
        name_of(&rt, "welcome/docs").as_deref(),
        Some("Read the docs")
    );
    let docs = rect(&rt, "welcome/docs").unwrap();
    let primary = rect(&rt, "welcome/primary").unwrap();
    assert!(docs[0] + docs[2] < primary[0]);
    assert!(names(&rt).contains("Agents, hooks and the nightly time."));
    assert!(cyber_app::welcome::DOCS_URL.starts_with("https://"));
    assert!(cyber_app::welcome::DOCS_URL.ends_with("/docs/quick-start.html"));
    assert!(rt.state.welcome_read_docs());
    let mut rt2 = scene_at(cyber_app::scenes::welcome_keep_second, SIZES[0]);
    assert!(!rt2.state.welcome_read_docs(), "only on the last step");
    click(&mut rt, "welcome/docs");
    assert!(rt.state.welcome_open(), "the docs open beside Welcome");
}

fn badge_of(rt: &Runtime<State>) -> Engine {
    Engine::of(rt.state.welcome_shown())
}

fn badge_name(rt: &Runtime<State>) -> String {
    name_of(rt, "welcome/version").unwrap_or_default()
}

#[test]
fn the_badge_names_the_app_and_the_engine_it_found() {
    let rt = scene_at(cyber_app::scenes::welcome_hello, SIZES[0]);
    assert_eq!(badge_of(&rt), Engine::Version("1.0.0".to_owned()));
    assert_eq!(badge_of(&rt).value(), "1.0.0");
    assert_eq!(badge_of(&rt).tone(), None);
    assert_eq!(
        badge_name(&rt),
        format!("Cyber app {}, engine 1.0.0", welcome_badge::APP)
    );
    for key in [
        "welcome/version/app",
        "welcome/version/app/value",
        "welcome/version/engine",
        "welcome/version/engine/value",
    ] {
        assert!(rt.find(key).is_some(), "{key}");
    }
}

#[test]
fn the_badge_holds_its_width_while_the_engine_version_is_read() {
    let checking = scene_at(cyber_app::scenes::welcome_engine_checking, SIZES[0]);
    assert_eq!(badge_of(&checking), Engine::Checking);
    assert_eq!(
        badge_name(&checking),
        format!("Cyber app {}, engine being checked", welcome_badge::APP)
    );
    let found = scene_at(cyber_app::scenes::welcome_hello, SIZES[0]);
    let (a, b) = (
        rect(&checking, "welcome/version").unwrap(),
        rect(&found, "welcome/version").unwrap(),
    );
    assert!((a[2] - b[2]).abs() < 0.5, "{} against {}", a[2], b[2]);
    assert!((a[0] - b[0]).abs() < 0.5);
}

#[test]
fn the_badge_says_so_when_there_is_no_engine_and_does_not_borrow_the_bundled_one() {
    let rt = scene_at(cyber_app::scenes::welcome_install, SIZES[0]);
    assert_eq!(badge_of(&rt), Engine::Missing);
    assert_eq!(badge_of(&rt).value(), "NOT INSTALLED");
    assert_eq!(badge_of(&rt).tone(), None);
    assert_eq!(
        badge_name(&rt),
        format!("Cyber app {}, engine not installed", welcome_badge::APP)
    );
    let bundled = rt
        .state
        .welcome_shown()
        .and_then(|w| w.bundled_version.clone());
    assert_eq!(bundled.as_deref(), Some("cyber 1.1.0"));
    assert!(!badge_of(&rt).value().contains("1.1.0"));
}

#[test]
fn the_badge_shows_an_engine_that_is_too_old_in_the_warning_tone() {
    for (build, version) in [
        (
            cyber_app::scenes::welcome_engine_old as fn(&mut State),
            "0.9.2",
        ),
        (cyber_app::scenes::welcome_install_brew, "1.0.1"),
    ] {
        let rt = scene_at(build, SIZES[0]);
        let engine = badge_of(&rt);
        assert_eq!(engine, Engine::Old(Some(version.to_owned())));
        assert_eq!(engine.value(), version);
        assert_eq!(engine.tone(), Some(cyber_app::data::Tone::Warn));
        assert_eq!(
            badge_name(&rt),
            format!(
                "Cyber app {}, engine {version}, older than this app can use",
                welcome_badge::APP
            )
        );
    }
    assert_eq!(Engine::Old(None).value(), "OLD");
    assert_eq!(
        Engine::Old(None).spoken(),
        "engine older than this app can use"
    );
}

#[test]
fn the_badge_does_not_wait_forever_for_an_engine_that_never_answered_its_version() {
    let rt = scene_at(cyber_app::scenes::welcome_engine_broken, SIZES[0]);
    assert_eq!(badge_of(&rt), Engine::Unknown);
    assert_eq!(badge_of(&rt).value(), "UNKNOWN");
    assert_eq!(
        badge_name(&rt),
        format!("Cyber app {}, engine version unknown", welcome_badge::APP)
    );
}

#[test]
fn the_badge_is_a_checking_chip_while_the_first_answer_is_awaited() {
    assert_eq!(Engine::of(None), Engine::Checking);
}

#[test]
fn the_badge_reads_the_new_engine_after_add_to_terminal() {
    let w = world();
    let mut rt = runtime(&w);
    at_install_with_no_engine(&w, &mut rt);
    assert_eq!(badge_of(&rt), Engine::Missing);
    assert!(rt.state.welcome_primary());
    wait_for(&mut rt, "Agents", |s| step(s) == Some(Step::Detect));
    wait_for(&mut rt, "the new engine's version", |s| {
        Engine::of(s.welcome_shown()) == Engine::Version("1.0.0".to_owned())
    });
    assert_eq!(
        badge_name(&rt),
        format!("Cyber app {}, engine 1.0.0", welcome_badge::APP)
    );
}

#[test]
fn the_badge_goes_from_the_old_engine_to_the_updated_one() {
    use cyber_app::welcome::Check;
    let w = world();
    swap(&w, NO_ONBOARD);
    let mut rt = runtime(&w);
    with_bundle(&w, &mut rt);
    landed_on_install(&w, &mut rt, NOT_STARTED);
    assert_eq!(check_of(&rt.state), Some(Check::TooOld));
    assert_eq!(badge_of(&rt), Engine::Old(Some("1.0.1".to_owned())));
    assert_eq!(badge_of(&rt).tone(), Some(cyber_app::data::Tone::Warn));
    assert!(rt.state.welcome_primary());
    wait_for(&mut rt, "Welcome to go on", |s| {
        step(s) == Some(Step::Hello)
    });
    wait_for(&mut rt, "the updated engine's version", |s| {
        Engine::of(s.welcome_shown()) == Engine::Version("1.0.0".to_owned())
    });
    assert_eq!(badge_of(&rt).tone(), None);
}
