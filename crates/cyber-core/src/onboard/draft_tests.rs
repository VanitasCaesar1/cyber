use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::json;
use time::OffsetDateTime;

use super::tests::Env;
use super::*;
use crate::config::{Config, Workspace};
use crate::lessons::{self, Scope, Status as LessonStatus};

const PNPM: &str = "no, use pnpm here, never npm";
const PUSH: &str = "don't push to main without asking first";
const KEY: &str = "AKIAFAKEFAKEFAKE0000";

const SCRIPT: &str = r###"d="$1"; p=$(cat)
case "$p" in
*"## Proposed rule"*)
  printf 'review\n' >> "$d/calls"
  printf '%s' "$p" >> "$d/prompts"
  if [ -e "$d/fail-review" ]; then echo "model offline" >&2; exit 3; fi
  case "$p" in
  *SLOW*) touch "$d/slow-started"; exec sleep 30;;
  *REJECT*) cat "$d/reject.json";;
  *) cat "$d/confirm.json";;
  esac;;
*)
  printf 'draft\n' >> "$d/calls"
  printf '%s' "$p" >> "$d/prompts"
  if [ -e "$d/fail-draft" ]; then echo "model offline" >&2; exit 3; fi
  cat "$d/draft.json";;
esac"###;

struct Fake {
    env: Env,
    stubs: PathBuf,
}

impl Fake {
    fn new() -> Fake {
        let mut env = Env::new();
        let stubs = env.cfg.home.join("stubs");
        fs::create_dir_all(&stubs).unwrap();
        env.cfg.model_command = [
            "sh",
            "-c",
            SCRIPT,
            "sh",
            &stubs.display().to_string(),
            crate::model::SYSTEM_PROMPT,
        ]
        .map(String::from)
        .to_vec();
        let fake = Fake { env, stubs };
        fake.says("confirm", r#"{"verdict": "confirm", "notes": "the evidence shows the same correction", "route_ok": true}"#);
        fake.says("reject", r#"{"verdict": "reject", "notes": "a change of mind, not a lasting rule", "route_ok": true}"#);
        fake
    }

    fn says(&self, who: &str, text: &str) {
        fs::write(
            self.stubs.join(format!("{who}.json")),
            json!({"result": text}).to_string(),
        )
        .unwrap();
    }

    fn drafts(&self, titles: &[&str]) {
        let items: Vec<_> = titles
            .iter()
            .enumerate()
            .map(|(k, title)| {
                json!({"n": k + 1, "lesson": true, "title": title,
                    "rule": format!("{title}: follow it in every project."), "scope": "machine",
                    "note": null, "section": null, "route": "prose", "proposal": null})
            })
            .collect();
        self.says("draft", &json!(items).to_string());
    }

    fn calls(&self) -> Vec<String> {
        fs::read_to_string(self.stubs.join("calls"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn count(&self, kind: &str) -> usize {
        self.calls().iter().filter(|c| *c == kind).count()
    }

    fn flag(&self, name: &str, on: bool) {
        let path = self.stubs.join(name);
        if on {
            fs::write(path, "").unwrap();
        } else {
            let _ = fs::remove_file(path);
        }
    }

    fn cfg(&self) -> &Config {
        &self.env.cfg
    }

    fn home(&self) -> &Path {
        &self.env.cfg.home
    }

    fn history(&self, said_pnpm: &str) {
        let env = &self.env;
        env.corrected("", "r1", 1, said_pnpm);
        env.corrected("", "r2", 2, PUSH);
        env.corrected("", "r3", 3, PNPM);
        env.corrected("-work", "r4", 4, PNPM);
        env.corrected("-work", "r6", 6, PUSH);
        env.corrected("", "r5", 5, "stop adding comments to the code please");
        self.commit();
    }

    fn commit(&self) {
        let listing = self.env.listing();
        let reader = Reader::start(self.cfg(), &listing).unwrap();
        let handle = reader.handle();
        let all = vec![self.env.profile(""), self.env.profile("-work")];
        let mut first = true;
        reader
            .run(&mut |e| {
                if first && matches!(e, Event::Count(_)) {
                    first = false;
                    handle.confirm(all.clone());
                }
            })
            .unwrap();
        state::reach(self.home(), Step::Index).unwrap();
    }

    fn plan(&self) -> Plan {
        Plan::prepare(self.cfg(), None).unwrap()
    }

    fn drafting(&self) -> Drafting {
        let plan = self.plan();
        let consent = Consent::to(plan.estimate());
        plan.start(consent).unwrap()
    }

    fn titles_for(&self, plan: &Plan) -> Vec<String> {
        plan.estimate()
            .groups
            .iter()
            .map(|g| {
                if g.quote.contains("pnpm") {
                    "Use pnpm".to_owned()
                } else {
                    "Ask before pushing".to_owned()
                }
            })
            .collect()
    }
}

fn run(drafting: &mut Drafting) -> (Vec<DraftEvent>, DraftEnd) {
    let mut events = Vec::new();
    let end = drafting.run(&mut |e| events.push(e.clone())).unwrap();
    (events, end)
}

fn kinds(events: &[DraftEvent]) -> Vec<&'static str> {
    events
        .iter()
        .map(|e| match e {
            DraftEvent::Drafted(_) => "drafted",
            DraftEvent::Verdict(_) => "verdict",
            DraftEvent::NoRule(_) => "no_rule",
            DraftEvent::Failed(_) => "failed",
            DraftEvent::End(_) => "end",
        })
        .collect()
}

fn ready() -> (Fake, Vec<String>) {
    let fake = Fake::new();
    fake.history(PNPM);
    let titles = fake.titles_for(&fake.plan());
    let refs: Vec<&str> = titles.iter().map(String::as_str).collect();
    fake.drafts(&refs);
    (fake, titles)
}

fn status_of(home: &Path, id: ulid::Ulid) -> LessonStatus {
    lessons::get(home, id).unwrap().status
}

fn snapshot(root: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .filter(|e| {
            let name = e.file_name().to_string_lossy();
            !name.ends_with("-wal") && !name.ends_with("-shm")
        })
        .map(|e| {
            let bytes = fs::read(e.path()).unwrap();
            (e.path().to_path_buf(), bytes)
        })
        .collect()
}

#[test]
fn the_preview_writes_nothing_and_estimates_what_prepare_does() {
    let fake = Fake::new();
    fake.history(PNPM);
    let marker = fake.home().join(crate::ingest::ROLLUP_PENDING);
    crate::ingest::mark_rollup_pending(&marker);
    assert!(marker.exists());
    fs::remove_file(fake.home().join("rollup.sqlite")).ok();
    let before = snapshot(fake.home());
    let preview = Plan::preview(fake.cfg(), None).unwrap();
    assert_eq!(snapshot(fake.home()), before);
    assert!(marker.exists());
    assert!(!fake.home().join("rollup.sqlite").exists());
    let prepared = Plan::prepare(fake.cfg(), None).unwrap();
    assert!(!marker.exists());
    assert_eq!(preview.estimate(), prepared.estimate());
    assert_eq!(preview.estimate().calls, 3);
    let again = snapshot(fake.home());
    let second = Plan::preview(fake.cfg(), None).unwrap();
    assert_eq!(snapshot(fake.home()), again);
    assert_eq!(second.estimate(), prepared.estimate());
}

#[test]
fn the_estimate_names_the_command_the_lessons_role_runs() {
    let fake = Fake::new();
    fake.history(PNPM);
    let mut cfg = fake.cfg().clone();
    cfg.model_command = crate::config::default_model_command();
    cfg.runners = toml::from_str(
        "[a]\npreset = \"command\"\nargv = [\"lessons-model\", \"{system_prompt}\"]\nreply = \"stdout\"\ndata_domain = \"local\"\n\
         [b]\npreset = \"command\"\nargv = [\"other-model\", \"{system_prompt}\"]\nreply = \"stdout\"\ndata_domain = \"local\"\n",
    )
    .unwrap();
    cfg.roles = toml::from_str("default = \"b\"\nlessons = \"a\"\n").unwrap();
    let plan = Plan::preview(&cfg, None).unwrap();
    assert_eq!(
        plan.estimate().commands.draft,
        ["lessons-model", "{system_prompt}"].map(String::from)
    );
    assert_eq!(
        crate::onboard::model_check(&cfg).looked_for[0],
        plan.estimate().commands.draft[0]
    );
}

#[test]
fn the_estimate_names_the_groups_and_the_calls_and_makes_no_call() {
    let fake = Fake::new();
    fake.history(PNPM);
    let plan = fake.plan();
    let estimate = plan.estimate();
    assert_eq!(estimate.groups.len(), 2);
    assert_eq!(estimate.calls, 3);
    assert_eq!(estimate.commands.draft, fake.cfg().model_command);
    assert_eq!(estimate.commands.review, fake.cfg().model_command);
    assert!(estimate.groups[0].quote.contains("pnpm"));
    assert_eq!(estimate.groups[0].sessions, 3);
    assert_eq!(estimate.groups[1].sessions, 2);
    assert!(fake.calls().is_empty());
    assert!(!fake.stubs.join("prompts").exists());
    assert_eq!(
        state::status(fake.home()).unwrap(),
        Status::InProgress(Step::Index)
    );
}

#[test]
fn a_history_with_nothing_repeated_has_no_groups_and_no_calls() {
    let fake = Fake::new();
    fake.env.corrected("", "o1", 1, PNPM);
    fake.env
        .corrected("", "o2", 2, "stop adding comments to the code please");
    fake.commit();
    let plan = fake.plan();
    assert!(plan.estimate().groups.is_empty());
    assert_eq!(plan.estimate().calls, 0);
    let mut drafting = plan
        .start(Consent::to(&fake.plan().estimate().clone()))
        .unwrap();
    let (events, end) = run(&mut drafting);
    assert_eq!(kinds(&events), ["end"]);
    assert_eq!(end.calls, 0);
    assert!(fake.calls().is_empty());
    assert_eq!(
        state::status(fake.home()).unwrap(),
        Status::InProgress(Step::Keep)
    );
}

#[test]
fn nothing_is_drafted_without_a_consent_that_matches_the_estimate() {
    let (fake, _) = ready();
    let plan = fake.plan();
    let mut other = plan.estimate().clone();
    other.commands.draft = vec!["another-model".to_owned()];
    let refused = plan.start(Consent::to(&other)).err().unwrap();
    assert!(refused.to_string().contains("different estimate"));
    let plan = fake.plan();
    let mut other = plan.estimate().clone();
    other.commands.review = vec!["another-model".to_owned()];
    let refused = plan.start(Consent::to(&other)).err().unwrap();
    assert!(refused.to_string().contains("different estimate"));
    let plan = fake.plan();
    let mut fewer = plan.estimate().clone();
    fewer.calls -= 1;
    assert!(plan.start(Consent::to(&fewer)).is_err());
    assert!(fake.calls().is_empty());
    assert_eq!(
        state::status(fake.home()).unwrap(),
        Status::InProgress(Step::Index)
    );
}

#[test]
fn each_draft_streams_with_the_reviewers_verdict_and_the_calls_match_the_estimate() {
    let (fake, titles) = ready();
    fake.drafts(&[&titles[0], "REJECT a change of mind"]);
    let plan = fake.plan();
    let calls = plan.estimate().calls;
    let mut drafting = plan.start(Consent::to(fake.plan().estimate())).unwrap();
    assert_eq!(
        state::status(fake.home()).unwrap(),
        Status::InProgress(Step::Draft)
    );
    let (events, end) = run(&mut drafting);
    assert_eq!(
        kinds(&events),
        ["drafted", "drafted", "verdict", "verdict", "end"]
    );
    assert_eq!(fake.calls(), ["draft", "review", "review"]);
    assert_eq!(end.calls, calls);
    let judged: Vec<&Judged> = events
        .iter()
        .filter_map(|e| match e {
            DraftEvent::Verdict(j) => Some(j),
            _ => None,
        })
        .collect();
    assert!(judged[0].confirmed);
    assert_eq!(judged[0].group, 0);
    assert!(judged[0].reason.contains("same correction"));
    assert!(!judged[1].confirmed);
    assert_eq!(judged[1].reason, "a change of mind, not a lasting rule");
    assert_eq!(
        status_of(fake.home(), judged[0].lesson),
        LessonStatus::Pending
    );
    assert_eq!(
        status_of(fake.home(), judged[1].lesson),
        LessonStatus::Rejected
    );
    assert_eq!(
        (end.confirmed, end.rejected, end.no_rule, end.waiting),
        (1, 1, 0, 0)
    );
    assert!(!end.failed && !end.stopped);
    assert_eq!(
        state::status(fake.home()).unwrap(),
        Status::InProgress(Step::Keep)
    );
    let waiting = queue(fake.home()).unwrap();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].id, judged[0].lesson);
    assert_eq!(waiting[0].scope, Some(Scope::Machine));
    assert!(!waiting[0].evidence.is_empty());
}

#[test]
fn a_group_the_drafter_finds_no_rule_in_is_reported_and_closed() {
    let (fake, titles) = ready();
    fake.says(
        "draft",
        &json!([
            {"n": 1, "lesson": true, "title": titles[0], "rule": "Use pnpm.", "scope": "machine"},
            {"n": 2, "lesson": false}
        ])
        .to_string(),
    );
    let mut drafting = fake.drafting();
    let (events, end) = run(&mut drafting);
    assert_eq!(kinds(&events), ["drafted", "no_rule", "verdict", "end"]);
    assert_eq!((end.confirmed, end.no_rule), (1, 1));
    let declined = lessons::list(fake.home())
        .unwrap()
        .into_iter()
        .filter(|l| l.status == LessonStatus::Declined)
        .count();
    assert_eq!(declined, 1);
    assert_eq!(fake.calls(), ["draft", "review"]);
}

#[test]
fn what_reaches_the_model_is_redacted() {
    let fake = Fake::new();
    fake.history(&format!("{PNPM}. my key is {KEY}"));
    let titles = fake.titles_for(&fake.plan());
    let refs: Vec<&str> = titles.iter().map(String::as_str).collect();
    fake.drafts(&refs);
    run(&mut fake.drafting());
    let prompts = fs::read_to_string(fake.stubs.join("prompts")).unwrap();
    assert!(prompts.contains("pnpm"));
    assert!(!prompts.contains(KEY));
}

#[test]
fn stopping_before_the_first_call_makes_no_call() {
    let (fake, _) = ready();
    let mut drafting = fake.drafting();
    drafting.stop_handle().stop();
    let (events, end) = run(&mut drafting);
    assert_eq!(kinds(&events), ["end"]);
    assert!(end.stopped);
    assert_eq!(end.waiting, 2);
    assert!(fake.calls().is_empty());
    assert_eq!(
        state::status(fake.home()).unwrap(),
        Status::InProgress(Step::Keep)
    );
}

#[test]
fn stopping_ends_the_call_in_flight_and_keeps_the_drafts_already_confirmed() {
    let (fake, titles) = ready();
    fake.drafts(&[&titles[0], "SLOW second draft"]);
    let mut drafting = fake.drafting();
    let stop = drafting.stop_handle();
    let slow = fake.stubs.join("slow-started");
    let watcher = std::thread::spawn(move || {
        let until = Instant::now() + Duration::from_secs(20);
        while !slow.exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        stop.stop();
    });
    let began = Instant::now();
    let (events, end) = run(&mut drafting);
    watcher.join().unwrap();
    assert!(
        began.elapsed() < Duration::from_secs(15),
        "the call was not ended"
    );
    assert!(end.stopped && !end.failed);
    assert_eq!(kinds(&events), ["drafted", "drafted", "verdict", "end"]);
    assert_eq!((end.confirmed, end.waiting), (1, 1));
    assert!(!events.iter().any(|e| matches!(e, DraftEvent::Failed(_))));
    let waiting = queue(fake.home()).unwrap();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].title, "Use pnpm");
    assert_eq!(
        state::status(fake.home()).unwrap(),
        Status::InProgress(Step::Keep)
    );
    assert!(lessons::list(fake.home())
        .unwrap()
        .iter()
        .all(|l| !l.title.contains("SLOW")));
}

#[test]
fn a_failed_drafting_call_keeps_the_step_and_a_retry_drafts() {
    let (fake, _) = ready();
    fake.flag("fail-draft", true);
    let mut drafting = fake.drafting();
    let (events, end) = run(&mut drafting);
    assert_eq!(kinds(&events), ["failed", "end"]);
    let DraftEvent::Failed(failed) = &events[0] else {
        panic!("not a failure")
    };
    assert_eq!(failed.stage, Stage::Draft);
    assert_eq!(failed.group, None);
    assert!(failed.error.contains("model offline"), "{}", failed.error);
    assert!(end.failed && !end.stopped);
    assert_eq!(end.waiting, 2);
    assert!(lessons::list(fake.home()).unwrap().is_empty());
    assert_eq!(
        state::status(fake.home()).unwrap().resume_at(),
        Some(Step::Draft)
    );
    fake.flag("fail-draft", false);
    let (events, end) = run(&mut drafting);
    assert_eq!(
        kinds(&events),
        ["drafted", "drafted", "verdict", "verdict", "end"]
    );
    assert!(!end.failed);
    assert_eq!(end.confirmed, 2);
    assert_eq!(fake.count("draft"), 2);
    assert_eq!(
        state::status(fake.home()).unwrap(),
        Status::InProgress(Step::Keep)
    );
}

#[test]
fn a_failed_review_keeps_the_drafts_and_the_confirmed_and_a_retry_only_reviews_the_rest() {
    let (fake, titles) = ready();
    fake.drafts(&[&titles[0], "REJECT nothing lasting"]);
    let mut drafting = fake.drafting();
    let mut events = Vec::new();
    let flag = fake.stubs.join("fail-review");
    let mut tripped = false;
    let end = drafting
        .run(&mut |e| {
            events.push(e.clone());
            if matches!(e, DraftEvent::Verdict(_)) && !tripped {
                tripped = true;
                fs::write(&flag, "").unwrap();
            }
        })
        .unwrap();
    assert_eq!(
        kinds(&events),
        ["drafted", "drafted", "verdict", "failed", "end"]
    );
    let DraftEvent::Failed(failed) = &events[3] else {
        panic!("not a failure")
    };
    assert_eq!((failed.stage, failed.group), (Stage::Review, Some(1)));
    assert!(failed.error.contains("model offline"));
    assert!(end.failed);
    assert_eq!((end.confirmed, end.waiting), (1, 1));
    assert_eq!(queue(fake.home()).unwrap().len(), 1);
    assert_eq!(
        state::status(fake.home()).unwrap(),
        Status::InProgress(Step::Draft)
    );
    fake.flag("fail-review", false);
    let (events, end) = run(&mut drafting);
    assert_eq!(kinds(&events), ["verdict", "end"]);
    assert!(!end.failed);
    assert_eq!((end.confirmed, end.rejected, end.waiting), (1, 1, 0));
    assert_eq!(fake.count("draft"), 1);
    assert_eq!(fake.count("review"), 3);
    assert_eq!(
        state::status(fake.home()).unwrap(),
        Status::InProgress(Step::Keep)
    );
}

#[test]
fn a_reply_that_is_not_json_is_a_failure_that_names_it() {
    let (fake, _) = ready();
    fake.says("draft", "sorry, I cannot help with that");
    let mut drafting = fake.drafting();
    let (events, end) = run(&mut drafting);
    assert!(end.failed);
    let DraftEvent::Failed(failed) = &events[0] else {
        panic!("not a failure")
    };
    assert!(failed.error.contains("not usable"), "{}", failed.error);
}

#[test]
fn keep_edit_and_dismiss_go_through_the_lesson_write_path_one_at_a_time() {
    let (fake, _) = ready();
    run(&mut fake.drafting());
    let now = OffsetDateTime::now_utc();
    let waiting = queue(fake.home()).unwrap();
    assert_eq!(waiting.len(), 2);

    let first = waiting[0].id;
    let kept = decide(fake.cfg(), None, first, Decision::Keep, now).unwrap();
    assert!(kept.kept && !kept.edited);
    assert!(kept.note.is_none());
    assert_eq!(kept.waiting, 1);
    let lesson = lessons::get(fake.home(), first).unwrap();
    assert_eq!(lesson.status, LessonStatus::Kept);
    assert_eq!(lesson.kept.as_ref().unwrap().receipt, kept.receipt.unwrap());
    let log = fs::read_to_string(lessons::kept_log(fake.home())).unwrap();
    assert!(log.contains(&first.to_string()));
    assert_eq!(
        state::status(fake.home()).unwrap(),
        Status::InProgress(Step::Keep)
    );

    let second = waiting[1].id;
    let edited = decide(
        fake.cfg(),
        None,
        second,
        Decision::Edit {
            title: "Ask before pushing".to_owned(),
            rule: "Never push to main without asking me first.".to_owned(),
        },
        now,
    )
    .unwrap();
    assert!(edited.kept && edited.edited);
    let lesson = lessons::get(fake.home(), second).unwrap();
    assert_eq!(lesson.rule, "Never push to main without asking me first.");
    assert!(lesson.kept.unwrap().edited);
    assert_eq!(edited.waiting, 0);
    assert_eq!(
        state::status(fake.home()).unwrap(),
        Status::InProgress(Step::Deliver)
    );
    assert!(lessons::kept_person_rules(fake.home())
        .iter()
        .any(|r| r.text.contains("Never push to main")));
}

#[test]
fn a_dismissed_draft_is_recorded_and_not_offered_again() {
    let (fake, _) = ready();
    run(&mut fake.drafting());
    let now = OffsetDateTime::now_utc();
    let waiting = queue(fake.home()).unwrap();
    let dismissed = waiting[0].id;
    let decided = decide(fake.cfg(), None, dismissed, Decision::Dismiss, now).unwrap();
    assert!(!decided.kept);
    assert_eq!(decided.waiting, 1);
    assert_eq!(status_of(fake.home(), dismissed), LessonStatus::Dismissed);
    assert!(queue(fake.home())
        .unwrap()
        .iter()
        .all(|w| w.id != dismissed));
    assert!(decide(fake.cfg(), None, dismissed, Decision::Keep, now).is_err());
    let again = fake.plan();
    assert!(again.estimate().groups.is_empty());
    assert_eq!(again.estimate().calls, 0);
}

#[test]
fn drafts_left_unreviewed_stay_pending_and_resume_lands_on_keep() {
    let (fake, _) = ready();
    run(&mut fake.drafting());
    assert_eq!(
        state::status(fake.home()).unwrap().resume_at(),
        Some(Step::Keep)
    );
    let waiting = queue(fake.home()).unwrap();
    assert_eq!(waiting.len(), 2);
    decide(
        fake.cfg(),
        None,
        waiting[0].id,
        Decision::Dismiss,
        OffsetDateTime::now_utc(),
    )
    .unwrap();
    leave(fake.home()).unwrap();
    assert_eq!(
        state::status(fake.home()).unwrap().resume_at(),
        Some(Step::Deliver)
    );
    let left = queue(fake.home()).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].id, waiting[1].id);
    assert_eq!(lessons::pending(fake.home()).unwrap().len(), 1);
}

#[test]
fn a_second_pass_does_not_draft_what_is_already_pending_or_closed() {
    let (fake, _) = ready();
    run(&mut fake.drafting());
    let calls = fake.calls().len();
    let plan = fake.plan();
    assert!(plan.estimate().groups.is_empty());
    let mut drafting = plan.start(Consent::to(fake.plan().estimate())).unwrap();
    let (events, _) = run(&mut drafting);
    assert_eq!(kinds(&events), ["end"]);
    assert_eq!(fake.calls().len(), calls);
}

#[test]
fn events_serialise_with_a_tag_for_the_faces() {
    let drafted = serde_json::to_value(DraftEvent::Drafted(Drafted {
        group: 0,
        title: "Use pnpm".to_owned(),
        rule: "Use pnpm.".to_owned(),
        scope: Some(Scope::Machine),
    }))
    .unwrap();
    assert_eq!(
        drafted,
        json!({"event": "drafted", "group": 0, "title": "Use pnpm", "rule": "Use pnpm.", "scope": "machine"})
    );
    let failed = serde_json::to_value(DraftEvent::Failed(Failed {
        stage: Stage::Review,
        group: Some(1),
        error: "offline".to_owned(),
    }))
    .unwrap();
    assert_eq!(
        failed,
        json!({"event": "failed", "stage": "review", "group": 1, "error": "offline"})
    );
    let end = serde_json::to_value(DraftEvent::End(DraftEnd {
        confirmed: 1,
        rejected: 0,
        no_rule: 0,
        waiting: 0,
        calls: 2,
        failed: false,
        stopped: true,
    }))
    .unwrap();
    assert_eq!(end["event"], "end");
    assert_eq!(end["stopped"], true);
}

fn workspace(fake: &Fake) -> (tempfile::TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    crate::packs::write_core_pack(dir.path()).unwrap();
    let ws = crate::dream::tests::workspace_at(dir.path());
    let notes = dir.path().join("notes");
    fs::create_dir_all(&notes).unwrap();
    fs::write(
        notes.join("Agent rules.md"),
        format!(
            "# Agent rules\n\n{}\n## Tools, pnpm, npm and push\n\n- Use rg for search.\n",
            "Agents read this note at the start of every session.\n".repeat(6)
        ),
    )
    .unwrap();
    let _ = fake;
    (dir, ws)
}

#[test]
fn with_a_notes_folder_a_workspace_rule_is_kept_into_a_note_with_a_receipt() {
    let fake = Fake::new();
    fake.history(PNPM);
    let (dir, ws) = workspace(&fake);
    serve_by(&fake, &ws);
    let plan = Plan::prepare(fake.cfg(), Some(&ws)).unwrap();
    let titles = fake.titles_for(&plan);
    let items: Vec<_> = titles
        .iter()
        .enumerate()
        .map(|(k, t)| {
            json!({"n": k + 1, "lesson": true, "title": t, "rule": format!("{t} always."),
                "scope": "workspace", "note": "notes/Agent rules.md", "section": "Tools, pnpm, npm and push",
                "route": "prose", "proposal": null})
        })
        .collect();
    fake.says("draft", &json!(items).to_string());
    let mut drafting = plan.start(Consent::to(fake.plan().estimate())).unwrap();
    let (_, end) = run(&mut drafting);
    assert_eq!(end.confirmed, 2);
    let waiting = queue(fake.home()).unwrap();
    assert_eq!(waiting[0].scope, Some(Scope::Workspace));
    let prompts = fs::read_to_string(fake.stubs.join("prompts")).unwrap();
    assert!(prompts.contains("Agent rules.md"));
    let kept = decide(
        fake.cfg(),
        Some(&ws),
        waiting[0].id,
        Decision::Keep,
        OffsetDateTime::now_utc(),
    )
    .unwrap();
    assert!(kept.receipt.is_some());
    let note = kept.note.expect("a note was written");
    let text = fs::read_to_string(dir.path().join(&note)).unwrap();
    assert!(text.contains(&waiting[0].rule), "{text}");
    assert!(dir.path().join(".cyber").exists());
}

fn serve_by(fake: &Fake, ws: &Workspace) {
    let conn = rusqlite::Connection::open(fake.home().join(crate::index::FILE_NAME)).unwrap();
    conn.execute(
        "INSERT OR REPLACE INTO session_scopes(session_id, kind, key, folder, root, resolved_at) \
         SELECT id, 'folder', ?1, ?1, NULL, '2026-01-01T00:00:00Z' FROM sessions",
        [ws.root.to_string_lossy().as_ref()],
    )
    .unwrap();
}

fn draft_prompt_items(prompt: &str) -> Vec<serde_json::Value> {
    let start =
        prompt.find("<<<UNTRUSTED lessons>>>\n").unwrap() + "<<<UNTRUSTED lessons>>>\n".len();
    let end = prompt.find("<<<END lessons>>>").unwrap();
    prompt[start..end]
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

#[test]
fn each_groups_evidence_is_what_the_draft_call_sends() {
    let fake = Fake::new();
    fake.history(PNPM);
    let (_dir, ws) = workspace(&fake);
    serve_by(&fake, &ws);
    let plan = Plan::prepare(fake.cfg(), Some(&ws)).unwrap();
    let estimate = plan.estimate().clone();
    assert_eq!(estimate.groups.len(), 2);
    let titles = fake.titles_for(&plan);
    let refs: Vec<&str> = titles.iter().map(String::as_str).collect();
    fake.drafts(&refs);
    assert!(fake.calls().is_empty());
    let mut drafting = plan.start(Consent::to(&estimate)).unwrap();
    run(&mut drafting);
    let prompts = fs::read_to_string(fake.stubs.join("prompts")).unwrap();
    let sent = draft_prompt_items(&prompts);
    assert_eq!(sent.len(), estimate.groups.len());
    for (group, item) in estimate.groups.iter().zip(&sent) {
        assert_eq!(&group.evidence, item);
        assert_eq!(group.evidence["n"], group.id + 1);
    }
    let first = &estimate.groups[0].evidence;
    assert!(first["evidence"][0]["quote"]
        .as_str()
        .unwrap()
        .contains("pnpm"));
    assert!(first["evidence"][0]["action"].is_string());
    assert!(first["evidence"][0].get("profile").is_some());
    assert!(first["evidence"][0].get("project").is_some());
    assert_eq!(first["notes"][0]["path"], "notes/Agent rules.md");
    assert_eq!(
        first["notes"][0]["headings"][1],
        "Tools, pnpm, npm and push"
    );
}

#[test]
fn an_item_names_the_rule_a_draft_would_replace_and_is_the_line_the_prompt_holds() {
    let now = OffsetDateTime::now_utc();
    let cluster = crate::lessons::detect::Cluster {
        kind: lessons::Kind::Correction,
        key: "k".to_owned(),
        terms: Default::default(),
        count: 1,
        evidence: vec![lessons::Evidence {
            session: "s1".to_owned(),
            ordinal: 1,
            profile: Some("work".to_owned()),
            project: Some("tern".to_owned()),
            at: now,
            quote: PNPM.to_owned(),
            action: Some("ran npm install".to_owned()),
        }],
        sessions: ["s1".to_owned()].into(),
        profiles: ["work".to_owned()].into(),
        first: now,
        last: now,
        most_in_a_day: 1,
        reverses: Some("Use npm for installs.".to_owned()),
    };
    let item = lessons::draft::item(1, &cluster, &[]);
    assert_eq!(item["reverses"], "Use npm for installs.");
    assert_eq!(item["evidence"][0]["action"], "ran npm install");
    assert_eq!(item["evidence"][0]["profile"], "work");
    assert_eq!(item["evidence"][0]["project"], "tern");
    let prompt = lessons::draft::prompt(&[(&cluster, Vec::new())]);
    assert_eq!(draft_prompt_items(&prompt), [item]);
}

#[test]
fn a_review_override_shows_in_the_review_command_and_not_the_draft_command() {
    let fake = Fake::new();
    fake.history(PNPM);
    let mut cfg = fake.cfg().clone();
    cfg.reviewer_command_override = Some(
        ["reviewer-model", "{system_prompt}"]
            .map(String::from)
            .to_vec(),
    );
    let estimate = Plan::preview(&cfg, None).unwrap().estimate().clone();
    assert_eq!(estimate.commands.draft, cfg.model_command);
    assert_eq!(
        estimate.commands.review,
        ["reviewer-model", "{system_prompt}"].map(String::from)
    );
    let value = serde_json::to_value(&estimate).unwrap();
    assert_eq!(value["commands"]["review"][0], "reviewer-model");
    assert_eq!(value["commands"]["draft"][0], "sh");
}

#[test]
fn a_run_whose_commands_changed_since_the_estimate_is_refused() {
    let fake = Fake::new();
    fake.history(PNPM);
    let consent = Consent::to(fake.plan().estimate());
    let mut cfg = fake.cfg().clone();
    cfg.reviewer_command_override = Some(vec!["other-reviewer".to_owned()]);
    let refused = Plan::prepare(&cfg, None)
        .unwrap()
        .start(consent)
        .err()
        .unwrap();
    assert!(refused.to_string().contains("different estimate"));
    let consent = Consent::to(fake.plan().estimate());
    let mut cfg = fake.cfg().clone();
    cfg.model_command = vec!["other-drafter".to_owned()];
    let refused = Plan::prepare(&cfg, None)
        .unwrap()
        .start(consent)
        .err()
        .unwrap();
    assert!(refused.to_string().contains("different estimate"));
    assert!(fake.calls().is_empty());
    assert_eq!(
        state::status(fake.home()).unwrap(),
        Status::InProgress(Step::Index)
    );
}

#[test]
fn no_planted_secret_is_in_the_estimate() {
    let fake = Fake::new();
    fake.history(&format!("{PNPM}. my key is {KEY}"));
    let estimate = fake.plan().estimate().clone();
    let text = serde_json::to_string(&estimate).unwrap();
    assert!(text.contains("pnpm"));
    assert!(!text.contains(KEY), "{text}");
}

#[test]
fn a_set_stop_flag_refuses_to_start_a_model_call() {
    let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let home = tempfile::tempdir().unwrap();
    let inside = crate::model::with_stop(&flag, || {
        crate::model::run_role(
            &Config::defaults_in(home.path()),
            crate::runners::Role::Lessons,
            "s",
            "u",
        )
        .unwrap_err()
        .to_string()
    });
    assert!(inside.contains(crate::model::STOPPED), "{inside}");
}

fn mark_in_memory(fake: &Fake, lesson: ulid::Ulid, source: &str, file: &str, line: u32) {
    let group = lessons::get(fake.home(), lesson)
        .unwrap()
        .links
        .group
        .unwrap();
    let mut store = lessons::groups::Store::load(fake.home()).unwrap();
    let found = lessons::memory::Line {
        file: file.to_owned(),
        line,
        text: "Use pnpm in every repository, never npm.".to_owned(),
    };
    store
        .get_mut(group)
        .unwrap()
        .members
        .push(lessons::groups::Member::from_memory(
            source,
            &found,
            OffsetDateTime::now_utc(),
        ));
    store.save(fake.home()).unwrap();
}

fn remember(fake: &Fake, on: &[&str]) {
    let list: Vec<String> = on.iter().map(|s| format!("\"{s}\"")).collect();
    fs::write(
        fake.home().join("config.toml"),
        format!("memory_sources = [{}]\n", list.join(", ")),
    )
    .unwrap();
}

#[test]
fn already_in_is_empty_until_the_person_turns_the_memory_source_on() {
    let (fake, _) = ready();
    run(&mut fake.drafting());
    let first = queue(fake.home()).unwrap()[0].id;
    mark_in_memory(
        &fake,
        first,
        "claude-code:default/CLAUDE.md",
        "CLAUDE.md",
        7,
    );
    assert!(queue(fake.home()).unwrap()[0].already_in.is_empty());

    remember(&fake, &[]);
    assert!(queue(fake.home()).unwrap()[0].already_in.is_empty());

    remember(&fake, &["claude-code:default/CLAUDE.md"]);
    let waiting = queue(fake.home()).unwrap();
    assert_eq!(
        waiting[0].already_in,
        vec![AlreadyIn {
            file: "CLAUDE.md".to_owned(),
            line: 7
        }]
    );
    assert!(waiting[1].already_in.is_empty());
}

#[test]
fn already_in_names_user_instruction_files_once_and_never_feedback_memory_or_a_project_file() {
    let (fake, _) = ready();
    run(&mut fake.drafting());
    let first = queue(fake.home()).unwrap()[0].id;
    mark_in_memory(
        &fake,
        first,
        "claude-code:default/CLAUDE.md",
        "CLAUDE.md",
        7,
    );
    mark_in_memory(
        &fake,
        first,
        "claude-code:default/CLAUDE.md",
        "CLAUDE.md",
        7,
    );
    mark_in_memory(&fake, first, "codex:AGENTS.md", "AGENTS.md", 3);
    mark_in_memory(
        &fake,
        first,
        "claude-code:default/memory",
        "-work/memory/feedback_pnpm.md",
        4,
    );
    mark_in_memory(
        &fake,
        first,
        "project:/work/example/CLAUDE.md",
        "CLAUDE.md",
        2,
    );
    remember(
        &fake,
        &[
            "claude-code:default/CLAUDE.md",
            "codex:AGENTS.md",
            "claude-code:default/memory",
            "project:/work/example/CLAUDE.md",
        ],
    );
    let found = &queue(fake.home()).unwrap()[0].already_in;
    let names: Vec<(&str, u32)> = found.iter().map(|f| (f.file.as_str(), f.line)).collect();
    assert_eq!(names, [("CLAUDE.md", 7), ("AGENTS.md", 3)]);
}
