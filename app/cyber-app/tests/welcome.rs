#![allow(clippy::disallowed_methods)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use cyber_app::loadout_edit::Person;
use cyber_app::welcome::{Probe, ReadState, Slot, Step};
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
  "config remove") echo '{"event":"end"}' ;;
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
        fs::write(self.fake().join("status.json"), format!("{line}\n")).unwrap();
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
    assert!(names(&rt).contains("Setup steps"));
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
    assert!(
        !w.args().iter().any(|a| a == "onboard detect"),
        "{:?}",
        w.args()
    );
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

#[test]
fn escape_goes_back_one_step_and_not_from_hello_or_index() {
    let w = world();
    let mut rt = runtime(&w);
    open_at(&w, &mut rt, NOT_STARTED);
    key(&mut rt, Key::Escape);
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Hello));
    key(&mut rt, Key::Enter);
    settle(&mut rt);
    key(&mut rt, Key::Escape);
    settle(&mut rt);
    assert_eq!(step(&rt.state), Some(Step::Hello));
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
        Some(Step::Keep),
        "esc never goes back past draft"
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
    assert!(names(&rt).contains("Setup steps"));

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
        chosen: vec!["claude-code".to_owned()],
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
