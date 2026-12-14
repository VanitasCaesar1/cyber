#![allow(clippy::disallowed_methods)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use cyber_app::loadout_edit::Person;
use cyber_app::welcome::{Probe, ReadState, Slot, Step};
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
    echo '{"event":"count","files_done":3,"files_total":9,"sessions":3,"corrections":2,"reached":"2026-11-02T09:00:00Z"}'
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
      *) echo '{"event":"decided","waiting":0}'; echo '{"event":"end"}' ;;
    esac
    ;;
  "onboard draft")
    calls=$(cat "$dir/calls")
    if [ "$3" = "--estimate" ]; then
      echo "{\"event\":\"estimate\",\"calls\":$calls,\"command\":[\"claude\",\"-p\",\"--setting-sources\"],\"groups\":[{\"id\":0,\"quote\":\"use pnpm, not npm\",\"sessions\":3},{\"id\":1,\"quote\":\"keep the diff small\",\"sessions\":2}],\"model\":{\"found\":true,\"looked_for\":[\"claude\"]}}"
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
  "onboard preview") cat "$dir/preview.json"; echo '{"event":"end"}' ;;
  "onboard deliver")
    if [ "$3" = "--plan" ]; then cat "$dir/plan.json"; echo '{"event":"end"}'; else cat "$dir/delivered.json"; echo '{"event":"end"}'; fi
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
            v["engine"] = serde_json::json!({"version": "1.1.0", "contract": 2});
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
    let plan = serde_json::json!({
        "event": "plan",
        "agents": [
            {"agent": "claude-code", "default": true, "sessions": 6, "removes": [],
             "files": [{"change": "write", "file": "/sample/claude-a/settings.json", "profile": "default"}]},
            {"agent": "codex", "default": false, "sessions": 3, "removes": [],
             "files": [{"change": "replace", "file": "/sample/codex/hooks.json", "profile": null}]}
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
fn the_estimates_command_and_calls_fill_the_consent_note_and_draft_rules_sends_them() {
    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, AT_INDEX);
    assert!(
        !rt.state.welcome_primary(),
        "draft rules is off until the estimate is in"
    );
    assert!(!ran(&w, "onboard draft --calls 2"));
    wait_for(
        &mut rt,
        "the estimate",
        |s| matches!(&s.welcome, Slot::Open(w) if w.estimate.is_some() && w.reading.ended),
    );
    frame(&mut rt);
    let tree = names(&rt);
    assert!(tree.contains("about 2 calls"), "{tree}");
    assert!(tree.contains("claude -p"));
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

#[test]
fn a_refused_draft_shows_its_error_and_try_again_asks_for_the_estimate_again() {
    let w = world();
    let mut rt = runtime(&w);
    at_estimate(&w, &mut rt);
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
    at_estimate(&w, &mut rt);
    assert!(rt.state.welcome_primary());
    settle(&mut rt);
    wait_for(
        &mut rt,
        "the first draft",
        |s| matches!(&s.welcome, Slot::Open(w) if !w.drafting.drafts.is_empty()),
    );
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
    assert!(ran(&w, "onboard preview"));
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
    wait_for(&mut rt, "schedule", |s| step(s) == Some(Step::Schedule));
    assert!(
        ran(&w, "onboard deliver --agent claude-code --agent codex"),
        "{:?}",
        w.args()
    );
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
    assert!(names(&rt).contains("At 03:30, while this Mac is awake."));
    assert!(rt.state.welcome_primary());
    wait_for(&mut rt, "home", |s| !s.welcome_open());
    assert!(ran(&w, "onboard schedule --at 03:30"));

    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, AT_SCHEDULE);
    settle(&mut rt);
    if let Some(t) = rt.state.welcome_night() {
        t.text = "02:15".to_owned();
    }
    frame(&mut rt);
    assert!(rt.state.welcome_primary());
    wait_for(&mut rt, "home", |s| !s.welcome_open());
    assert!(ran(&w, "onboard schedule --at 02:15"));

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
    wait_for(&mut rt, "home", |s| !s.welcome_open());
    assert!(ran(&w, "onboard schedule --skip"));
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
    wait_for(&mut rt, "home", |s| !s.welcome_open());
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
            assert_eq!(
                name_of(&rt, "welcome/resume").as_deref(),
                Some("Quit any time. Cyber picks up here."),
                "{name}"
            );
        }
        assert_eq!(
            primary.map(|p| p[0] + p[2]),
            Some(size.0 - if size.0 >= 1100.0 { 48.0 } else { 32.0 })
        );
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
            assert_eq!(
                p[0] + p[2],
                size.0 - if size.0 >= 1100.0 { 48.0 } else { 32.0 }
            );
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
                Step::Hello | Step::Install | Step::Detect | Step::Draft | Step::Keep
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
fn no_step_shows_a_label_above_its_headline() {
    for size in SIZES {
        for (name, _, build) in SCENES {
            let rt = scene_at(build, size);
            let words = rect(&rt, "welcome/column").unwrap_or_else(|| panic!("{name}: no words"));
            let headline = rect(&rt, "welcome/headline").unwrap();
            let panel = rect(&rt, "welcome/evidence-panel").unwrap();
            let frame = rect(&rt, "welcome/frame").unwrap();
            assert_eq!(
                headline[1], words[1],
                "{name} {size:?}: something sits above"
            );
            assert_eq!(
                headline[1], panel[1],
                "{name} {size:?}: the top lines differ"
            );
            assert!(headline[1] > frame[1], "{name}");
            let tree = rt.accessibility_json();
            let words_node = node(&tree, "welcome/column").unwrap();
            let first = &words_node["children"][0]["children"][0];
            assert_eq!(first["key"], "welcome/headline", "{name}");
        }
    }
}

#[test]
fn the_words_and_the_evidence_follow_the_grid() {
    for (name, step, build) in SCENES {
        let rt = scene_at(build, (1280.0, 760.0));
        let words = rect(&rt, "welcome/column").unwrap();
        let panel = rect(&rt, "welcome/evidence-panel").unwrap();
        let column = (1280.0 - 96.0 - 11.0 * 24.0) / 12.0;
        let span = |n: f32| n * column + (n - 1.0) * 24.0;
        let leading = if step == Step::Hello {
            span(6.0)
        } else {
            span(5.0)
        };
        assert_eq!(words[0], 48.0, "{name}");
        assert!((words[2] - leading).abs() < 0.5, "{name}: {}", words[2]);
        assert!((panel[0] - (48.0 + leading + 24.0)).abs() < 0.5, "{name}");
        assert!(
            (panel[0] + panel[2] - (1280.0 - 48.0)).abs() < 0.5,
            "{name}"
        );

        let rt = scene_at(build, (880.0, 600.0));
        let words = rect(&rt, "welcome/column").unwrap();
        let panel = rect(&rt, "welcome/evidence-panel").unwrap();
        assert_eq!(words[0], 32.0, "{name}");
        if step != Step::Hello {
            assert_eq!(words[2], 300.0, "{name}");
        }
        assert!((panel[0] + panel[2] - (880.0 - 32.0)).abs() < 0.5, "{name}");
        assert!(panel[2] >= 396.0, "{name}: {}", panel[2]);
    }
}

#[test]
fn the_facts_rows_match_the_design() {
    let want: [(&str, &[(&str, &str)]); 8] = [
        ("hello", &[]),
        (
            "install",
            &[
                ("WRITES", "~/.local/bin/cyber"),
                ("UNDO", "Delete that file"),
            ],
        ),
        (
            "detect",
            &[
                ("READS", "Session folders"),
                ("WRITES", "A scratch index, deleted unless you press Read"),
                ("UNDO", "Untick"),
            ],
        ),
        (
            "index",
            &[
                ("READS", "Sessions of the agents you ticked"),
                ("WRITES", "The index"),
            ],
        ),
        (
            "draft",
            &[
                ("SENDS", "Redacted turns to the draft and review commands"),
                ("WRITES", "Drafts that wait for you"),
                ("UNDO", "Stop drafting"),
            ],
        ),
        (
            "keep",
            &[("WRITES", "The rules you keep"), ("UNDO", "Memory")],
        ),
        (
            "deliver",
            &[
                ("WRITES", "The files listed"),
                ("UNDO", "cyber hooks uninstall --agent NAME"),
            ],
        ),
        (
            "schedule",
            &[
                ("WRITES", "A launchd job"),
                ("NEEDS", "This Mac awake then"),
                ("UNDO", "Settings \u{203a} Schedule"),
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
    let newer = r#"{"event":"status","state":"not_started","resume_at":"install","set_up":false,"declined":[],"engine":{"version":"2.4.0","contract":3}}"#;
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
    wait_for(rt, "schedule", |s| step(s) == Some(Step::Schedule));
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
    wait_for(&mut rt, "schedule", |s| step(s) == Some(Step::Schedule));
    assert_eq!(
        count(&w, "onboard deliver --agent claude-code"),
        2,
        "after an undo the step can be done again"
    );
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
    assert!(names(&rt).contains("Run every night?"));
    assert!(!rt.state.welcome_remove_schedule());
    assert_eq!(count(&w, "schedule uninstall"), 1);
    assert!(
        rt.state.welcome_primary(),
        "after an undo the step can be done again"
    );
    wait_for(&mut rt, "home", |s| !s.welcome_open());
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
    let tree = names(&rt);
    assert!(!tree.contains("Claud"), "{tree}");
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
