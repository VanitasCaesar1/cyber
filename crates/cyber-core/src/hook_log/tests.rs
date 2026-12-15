use super::*;

use std::sync::{Arc, Barrier};

fn at(text: &str) -> OffsetDateTime {
    OffsetDateTime::parse(text, &time::format_description::well_known::Rfc3339).unwrap()
}

fn sys(t: OffsetDateTime) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(u64::try_from(t.unix_timestamp()).unwrap())
}

const ALL: &[Event] = &[
    Event::Start,
    Event::RulesOnly,
    Event::Prompt,
    Event::Topic,
    Event::SessionEnd,
];

fn run(at_: &str, session: &str, event: Event) -> HookRun {
    HookRun::new(at(at_), "claude-code", session, event)
}

fn set_age(path: &Path, now: SystemTime, age: Duration) {
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(now - age)
        .unwrap();
}

#[test]
fn a_line_per_outcome_reads_back_as_written() {
    let home = tempfile::tempdir().unwrap();
    let outcomes = [
        (Outcome::Delivered, None),
        (Outcome::Empty, None),
        (Outcome::Skipped, Some(Why::Claimed)),
        (Outcome::Error, Some(Why::Timeout)),
        (Outcome::EngineTooOld, None),
        (
            Outcome::Unknown("held".into()),
            Some(Why::Unknown("newer".into())),
        ),
    ];
    let mut written = Vec::new();
    for (n, (outcome, why)) in outcomes.into_iter().enumerate() {
        let mut r = run("2026-11-03T10:00:00.250Z", &format!("s{n}"), Event::Start);
        r.outcome = outcome;
        r.why = why;
        r.profile = Some("default".into());
        r.source = Some("startup".into());
        r.scope = Some(LoggedScope {
            kind: ScopeKind::Repository,
        });
        r.rules = vec![ulid::Ulid::nil().to_string()];
        r.bytes = 120;
        r.ms = 7;
        append(home.path(), &r, true);
        written.push(r);
    }
    let read_back = read(home.path(), at("2026-11-01T00:00:00Z"), ALL);
    assert_eq!(read_back, written);
    let text = fs::read_to_string(home.path().join("logs/hooks-2026-11.jsonl")).unwrap();
    let first = text.lines().next().unwrap();
    assert!(
        first.contains(r#""at":"2026-11-03T10:00:00.250Z""#),
        "{first}"
    );
    assert!(
        first.contains(r#""scope":{"kind":"repository"}"#),
        "{first}"
    );
    assert!(!first.contains("cut"), "{first}");
    assert!(text.contains(r#""outcome":"held""#), "{text}");
}

#[test]
fn read_skips_earlier_months_and_events_not_asked_for() {
    let home = tempfile::tempdir().unwrap();
    append(
        home.path(),
        &run("2026-09-30T23:59:59Z", "old", Event::Start),
        true,
    );
    append(
        home.path(),
        &run("2026-10-01T00:00:00Z", "a", Event::Start),
        true,
    );
    append(
        home.path(),
        &run("2026-10-02T00:00:00Z", "b", Event::Prompt),
        true,
    );
    append(
        home.path(),
        &run("2026-11-02T00:00:00Z", "c", Event::RulesOnly),
        true,
    );
    append(
        home.path(),
        &run("2026-11-02T00:00:00Z", "d", Event::Unknown("team".into())),
        true,
    );
    fs::write(home.path().join("logs/hooks-2026-13.jsonl"), "x\n").unwrap();
    let mut f = OpenOptions::new()
        .append(true)
        .open(home.path().join("logs/hooks-2026-11.jsonl"))
        .unwrap();
    f.write_all(b"{\"event\":\"start\"}\nnot json\n").unwrap();

    let got: Vec<String> = read(
        home.path(),
        at("2026-10-15T00:00:00Z"),
        &[Event::Start, Event::RulesOnly],
    )
    .into_iter()
    .map(|r| r.session)
    .collect();
    assert_eq!(got, ["a", "c"]);
    let got: Vec<String> = read(home.path(), at("2026-01-01T00:00:00Z"), ALL)
        .into_iter()
        .map(|r| r.session)
        .collect();
    assert_eq!(got, ["old", "a", "b", "c"]);
}

#[test]
fn read_takes_the_old_injections_log_after_the_months() {
    let home = tempfile::tempdir().unwrap();
    append(
        home.path(),
        &run("2026-11-02T00:00:00Z", "new", Event::Start),
        true,
    );
    fs::write(
        legacy_path(home.path()),
        concat!(
            r#"{"at":"2026-10-01T09:00:00Z","session":"p1","agent":"plugin","event":"start","rules":["01ARZ3NDEKTSV4RRFFQ69G5FAV"],"notes":[],"bytes":10}"#,
            "\n",
            r#"{"at":"2026-10-01T09:05:00Z","session":"c1","agent":"codex","event":"topic","rules":[],"notes":["notes/A.md"],"bytes":20}"#,
            "\n",
            r#"{"at":"2026-10-01T09:06:00Z","session":"c1","agent":"codex","event":"prompt","rules":[],"notes":["notes/B.md"],"bytes":20}"#,
            "\n",
        ),
    )
    .unwrap();
    let got = read(
        home.path(),
        at("2026-11-01T00:00:00Z"),
        &[Event::Start, Event::Topic],
    );
    assert_eq!(got.len(), 3);
    assert_eq!(got[0].session, "new");
    assert_eq!(got[1].session, "p1");
    assert_eq!(got[1].agent, "claude-code");
    assert_eq!(got[1].outcome, Outcome::Delivered);
    assert_eq!(got[1].rules, ["01ARZ3NDEKTSV4RRFFQ69G5FAV"]);
    assert_eq!(got[2].agent, "codex");
    assert_eq!(got[2].event, Event::Topic);
    assert_eq!(got[2].notes, [PathBuf::from("notes/A.md")]);
}

#[test]
fn the_topic_log_test_reads_through_the_hook_log() {
    let home = tempfile::tempdir().unwrap();
    let mut r = HookRun::new(
        OffsetDateTime::UNIX_EPOCH,
        "claude-code",
        "s1",
        Event::Start,
    );
    r.rules = vec![ulid::Ulid::nil().to_string()];
    r.bytes = 10;
    append(home.path(), &r, true);
    append(home.path(), &r, true);
    assert_eq!(
        read(home.path(), OffsetDateTime::UNIX_EPOCH, &[Event::Start]),
        vec![r.clone(), r]
    );
    assert!(home.path().join("logs/hooks-1970-01.jsonl").is_file());
}

#[test]
fn a_line_over_4_kib_is_cut_and_marked() {
    let home = tempfile::tempdir().unwrap();
    let mut r = run("2026-11-02T00:00:00Z", "s", Event::Topic);
    r.rules = (0..200).map(|_| ulid::Ulid::nil().to_string()).collect();
    r.notes = (0..200)
        .map(|n| PathBuf::from(format!("notes/{n:04}.md")))
        .collect();
    append(home.path(), &r, true);
    let text = fs::read_to_string(month_path(home.path(), r.at)).unwrap();
    assert!(text.len() <= MAX_LINE, "{}", text.len());
    assert_eq!(text.lines().count(), 1);
    let back: HookRun = serde_json::from_str(text.trim_end()).unwrap();
    assert!(back.cut);
    assert!(back.rules.len() < 200 && back.notes.len() < 200);
    assert!(!back.rules.is_empty() || !back.notes.is_empty());
}

#[test]
fn append_with_create_logs_false_creates_nothing() {
    let home = tempfile::tempdir().unwrap();
    let r = run("2026-11-02T00:00:00Z", "s", Event::Start);
    append(home.path(), &r, false);
    assert!(!logs_dir(home.path()).exists());
    fs::create_dir(logs_dir(home.path())).unwrap();
    append(home.path(), &r, false);
    assert_eq!(read(home.path(), r.at, ALL), vec![r]);
}

#[cfg(unix)]
#[test]
fn a_lost_append_returns_quietly() {
    use std::os::unix::fs::PermissionsExt as _;
    let home = tempfile::tempdir().unwrap();
    let logs = logs_dir(home.path());
    fs::create_dir(&logs).unwrap();
    fs::set_permissions(&logs, fs::Permissions::from_mode(0o500)).unwrap();
    let r = run("2026-11-02T00:00:00Z", "s", Event::Start);
    append(home.path(), &r, true);
    fs::set_permissions(&logs, fs::Permissions::from_mode(0o700)).unwrap();
    let _ = read(home.path(), r.at, ALL);
}

#[test]
fn a_start_claim_holds_for_the_window_and_per_source() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let start = |src| ClaimOf::Start(source_token(src));
    assert_eq!(
        claim(h, "s1", start(Some("startup")), t0).unwrap(),
        Claim::New
    );
    assert_eq!(
        claim(h, "s1", start(Some("startup")), t0 + Duration::from_secs(2)).unwrap(),
        Claim::Taken
    );
    assert_eq!(
        claim(h, "s1", start(Some("resume")), t0 + Duration::from_secs(3)).unwrap(),
        Claim::New
    );
    assert_eq!(
        claim(
            h,
            "s1",
            start(Some("startup")),
            t0 + Duration::from_secs(11)
        )
        .unwrap(),
        Claim::New
    );
    assert_eq!(claim(h, "s2", start(Some("../x")), t0).unwrap(), Claim::New);
    assert_eq!(claim(h, "s2", start(None), t0).unwrap(), Claim::Taken);
    assert!(claims_dir(h).join("s2.start-other").is_file());
    assert_eq!(
        claim(h, "s3", start(Some("startup")), t0).unwrap(),
        Claim::New
    );
}

#[test]
fn a_prompt_claim_is_per_text_and_hides_the_text() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    assert_eq!(
        claim(h, "s", ClaimOf::Prompt("yes"), t0).unwrap(),
        Claim::New
    );
    assert_eq!(
        claim(h, "s", ClaimOf::Prompt("yes"), t0 + Duration::from_secs(1)).unwrap(),
        Claim::Taken
    );
    assert_eq!(
        claim(h, "s", ClaimOf::Prompt("no"), t0).unwrap(),
        Claim::New
    );
    let names: Vec<String> = fs::read_dir(claims_dir(h))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert!(names.contains(&KEY_FILE.to_owned()));
    let plain = hex(&sha256(b"yes"));
    for n in names.iter().filter(|n| n.contains(".prompt-")) {
        let hash = n.rsplit('-').next().unwrap();
        assert_eq!(hash.len(), 16, "{n}");
        assert!(
            !plain.starts_with(hash),
            "{n} is the plain hash of its text"
        );
    }
    assert_eq!(fs::read(claims_dir(h).join(KEY_FILE)).unwrap().len(), 32);
}

#[test]
fn claim_once_takes_a_name_once_with_no_window_and_the_sweep_removes_it() {
    let home = tempfile::tempdir().unwrap();
    let now = sys(at("2026-12-14T09:00:00Z"));
    assert_eq!(
        claim_once(home.path(), "summary-2026-12-14", now).unwrap(),
        Claim::New
    );
    let later = now + Duration::from_secs(3600);
    assert_eq!(
        claim_once(home.path(), "summary-2026-12-14", later).unwrap(),
        Claim::Taken
    );
    assert_eq!(
        claim_once(home.path(), "summary-2026-12-15", later).unwrap(),
        Claim::New
    );
    let path = claims_dir(home.path()).join("summary-2026-12-14");
    assert_eq!(fs::read_to_string(&path).unwrap(), unix_ms(now).to_string());
    let day_on = now + CLAIM_KEEP + Duration::from_secs(60);
    set_age(&path, day_on, CLAIM_KEEP + Duration::from_secs(30));
    sweep(home.path(), day_on);
    assert!(!path.exists());
    assert_eq!(
        claim_once(home.path(), "summary-2026-12-14", day_on).unwrap(),
        Claim::New
    );
}

#[test]
fn a_session_id_with_a_path_stays_under_claims() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    let now = SystemTime::now();
    claim(h, "../../escape", ClaimOf::Start("startup"), now).unwrap();
    claim(h, "a/b", ClaimOf::Prompt("hi"), now).unwrap();
    for e in fs::read_dir(claims_dir(h)).unwrap() {
        let name = e.unwrap().file_name().into_string().unwrap();
        assert!(!name.contains('/') && !name.starts_with('.'), "{name}");
    }
    assert!(!h.join("escape.start-startup").exists());
    assert_eq!(fs::read_dir(claims_dir(h)).unwrap().count(), 3);
}

fn race(home: &Path, now: SystemTime) -> usize {
    let gate = Arc::new(Barrier::new(8));
    let threads: Vec<_> = (0..8)
        .map(|_| {
            let gate = Arc::clone(&gate);
            let home = home.to_owned();
            std::thread::spawn(move || {
                gate.wait();
                claim(&home, "s", ClaimOf::Start("startup"), now).unwrap()
            })
        })
        .collect();
    threads
        .into_iter()
        .map(|t| t.join().unwrap())
        .filter(|c| *c == Claim::New)
        .count()
}

#[test]
fn racing_copies_take_one_claim_fresh_or_stale() {
    let home = tempfile::tempdir().unwrap();
    let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    assert_eq!(race(home.path(), t0), 1, "a fresh claim");
    assert_eq!(
        race(home.path(), t0 + Duration::from_secs(60)),
        1,
        "a claim older than the window"
    );
}

#[test]
fn sweep_keeps_105_weeks_of_log_and_a_day_of_claims() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    let now_at = at("2026-12-08T12:00:00Z");
    let now = sys(now_at);
    let week = Duration::from_secs(7 * 86_400);
    let old_end = now_at - time::Duration::weeks(106);
    let kept_end = now_at - time::Duration::weeks(104);
    let month_before = |end: OffsetDateTime| end - time::Duration::days(40);
    let old = run("2026-01-01T00:00:00Z", "old", Event::Start);
    let mut old_month = old.clone();
    old_month.at = month_before(old_end);
    let mut kept_month = old.clone();
    kept_month.at = kept_end - time::Duration::days(1);
    append(h, &old_month, true);
    append(h, &kept_month, true);
    let old_path = month_path(h, old_month.at);
    let kept_path = month_path(h, kept_month.at);
    assert_ne!(old_path, kept_path);
    set_age(
        &old_path,
        now,
        week * 106 + Duration::from_secs(86_400 * 40),
    );
    set_age(&kept_path, now, week * 104);
    fs::write(legacy_path(h), "").unwrap();
    set_age(&legacy_path(h), now, week * 106);

    let t_old = now - Duration::from_secs(2 * 86_400);
    claim(h, "a", ClaimOf::Start("startup"), t_old).unwrap();
    claim(h, "b", ClaimOf::Prompt("hi"), now).unwrap();
    let a = claims_dir(h).join("a.start-startup");
    set_age(&a, now, Duration::from_secs(2 * 86_400));
    set_age(
        &claims_dir(h).join(KEY_FILE),
        now,
        Duration::from_secs(30 * 86_400),
    );
    claim(h, "c", ClaimOf::Start("resume"), now).unwrap();
    let c = claims_dir(h).join("c.start-resume");
    set_age(&c, now, Duration::from_secs(2 * 86_400));

    crate::context::topic::Topic::default()
        .save(h, "t")
        .unwrap();
    let state = crate::context::topic::dir(h).join("t.json");
    set_age(&state, now, Duration::from_secs(15 * 86_400));

    sweep(h, now);
    assert!(!old_path.exists(), "a month that ended 106 weeks ago");
    assert!(kept_path.exists(), "a month that ended 104 weeks ago");
    assert!(!legacy_path(h).exists());
    assert!(!a.exists(), "a two-day-old claim");
    assert!(c.exists(), "a claim renewed since its file's time");
    assert!(claims_dir(h).join(KEY_FILE).exists());
    assert_eq!(fs::read_dir(claims_dir(h)).unwrap().count(), 3);
    assert!(!state.exists(), "old topic state");
    assert!(claims_dir(h).is_dir());
}

#[test]
fn a_line_without_chips_is_written_as_it_was_and_the_chip_fields_round_trip() {
    let plain = run("2026-12-09T10:00:00.000Z", "s1", Event::Prompt);
    let text = String::from_utf8(line(&plain).unwrap()).unwrap();
    assert_eq!(
        text,
        concat!(
            r#"{"v":1,"at":"2026-12-09T10:00:00.000Z","agent":"claude-code","profile":null,"#,
            r#""session":"s1","id_source":"input","event":"prompt","source":null,"scope":null,"#,
            r#""outcome":"delivered","why":null,"rules":[],"notes":[],"bytes":0,"ms":0}"#,
            "\n"
        )
    );
    for via in [
        ChipVia::Named,
        ChipVia::Default,
        ChipVia::HeldOut,
        ChipVia::Restored,
        ChipVia::Refused,
        ChipVia::OverCap,
        ChipVia::Unreadable,
        ChipVia::NoSuchChip,
    ] {
        let mut r = run("2026-12-09T10:00:00.000Z", "s1", Event::Prompt);
        r.chip = Some("craft".into());
        r.chip_via = Some(via.clone());
        let text = String::from_utf8(line(&r).unwrap()).unwrap();
        assert!(text.contains(&format!(r#""chip":"craft","chip_via":"{}""#, via.as_str())));
        let back: HookRun = serde_json::from_str(text.trim_end()).unwrap();
        assert_eq!(back, r);
    }
    for arm in [LoggedArm::Chip, LoggedArm::Holdout] {
        let mut r = run("2026-12-09T10:00:00.000Z", "s1", Event::Prompt);
        r.chip = Some("craft".into());
        r.chip_via = Some(ChipVia::HeldOut);
        r.arm = Some(arm.clone());
        let text = String::from_utf8(line(&r).unwrap()).unwrap();
        assert!(text.contains(&format!(
            r#""chip":"craft","chip_via":"held-out","arm":"{}"}}"#,
            arm.as_str()
        )));
        let back: HookRun = serde_json::from_str(text.trim_end()).unwrap();
        assert_eq!(back, r);
    }
    let newer = text.replace(r#""ms":0}"#, r#""ms":0,"chip_via":"quarantined"}"#);
    let back: HookRun = serde_json::from_str(newer.trim_end()).unwrap();
    assert_eq!(back.chip, None);
    assert_eq!(back.chip_via, Some(ChipVia::Unknown("quarantined".into())));
    assert_eq!(serde_json::to_string(&back).unwrap(), newer.trim_end());
}

#[test]
fn held_ids_are_logged_left_out_when_empty_and_cut_with_the_rules() {
    let home = tempfile::tempdir().unwrap();
    let mut r = run("2026-11-02T00:00:00Z", "s", Event::Start);
    append(home.path(), &r, true);
    let text = fs::read_to_string(month_path(home.path(), r.at)).unwrap();
    assert!(!text.contains("held"), "{text}");

    r.held = vec![ulid::Ulid::nil().to_string()];
    let other = tempfile::tempdir().unwrap();
    append(other.path(), &r, true);
    let text = fs::read_to_string(month_path(other.path(), r.at)).unwrap();
    assert!(
        text.contains("\"held\":[\"00000000000000000000000000\"]"),
        "{text}"
    );
    let back: HookRun = serde_json::from_str(text.trim_end()).unwrap();
    assert_eq!(back, r);

    let third = tempfile::tempdir().unwrap();
    r.held = (0..300).map(|_| ulid::Ulid::nil().to_string()).collect();
    append(third.path(), &r, true);
    let text = fs::read_to_string(month_path(third.path(), r.at)).unwrap();
    assert!(text.len() <= MAX_LINE, "{}", text.len());
    let back: HookRun = serde_json::from_str(text.trim_end()).unwrap();
    assert!(back.cut && !back.held.is_empty() && back.held.len() < 300);
}

#[test]
fn the_loadout_fields_serialise_round_trip_and_are_skipped_when_empty() {
    let home = tempfile::tempdir().unwrap();
    let plain = run("2026-11-03T10:00:00.000Z", "plain", Event::Start);
    let text = String::from_utf8(line(&plain).unwrap()).unwrap();
    for key in ["loadout", "loadout_hash", "loadout_via"] {
        assert!(!text.contains(key), "{text}");
    }
    let mut named = run("2026-11-03T10:00:01.000Z", "named", Event::Start);
    named.loadout = Some("web".into());
    named.loadout_hash = Some("ab".repeat(32));
    named.loadout_via = Some(LoggedLoadoutVia::Project);
    let text = String::from_utf8(line(&named).unwrap()).unwrap();
    assert!(text.contains(r#""loadout":"web""#), "{text}");
    assert!(text.contains(r#""loadout_via":"project""#), "{text}");
    append(home.path(), &plain, true);
    append(home.path(), &named, true);
    let read = read(home.path(), at("2026-11-01T00:00:00Z"), &[Event::Start]);
    assert_eq!(read.len(), 2);
    assert_eq!(read[0], plain);
    assert_eq!(read[1], named);
    for via in ["flag", "project", "profile", "apply"] {
        assert_eq!(LoggedLoadoutVia::from(via).as_str(), via);
    }
    assert_eq!(
        LoggedLoadoutVia::from("newer"),
        LoggedLoadoutVia::Unknown("newer".into())
    );
}

#[test]
fn a_line_written_before_the_loadout_fields_still_reads() {
    let old = r#"{"v":1,"at":"2026-11-03T10:00:00.000Z","agent":"claude-code","session":"s","id_source":"input","event":"start","outcome":"delivered"}"#;
    let run: HookRun = serde_json::from_str(old).unwrap();
    assert_eq!(run.loadout, None);
    assert_eq!(run.loadout_hash, None);
    assert_eq!(run.loadout_via, None);
}

#[test]
fn a_session_end_run_three_times_takes_one_end_claim() {
    let home = tempfile::tempdir().unwrap();
    let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let ends: Vec<Claim> = (0..3)
        .map(|n| claim(home.path(), "s1", ClaimOf::End, t0 + Duration::from_secs(n)).unwrap())
        .collect();
    assert_eq!(ends, [Claim::New, Claim::Taken, Claim::Taken]);
    assert_eq!(
        claim(home.path(), "s2", ClaimOf::End, t0).unwrap(),
        Claim::New
    );
}

#[test]
fn the_delivery_is_recorded_and_read_for_automated_sessions() {
    let home = tempfile::tempdir().unwrap();
    let mut managed = run("2026-12-01T10:00:00.000Z", "auto", Event::Start);
    managed.via = Some(Delivery::Managed);
    let mut user = run("2026-12-01T09:00:00.000Z", "person", Event::Start);
    user.via = Some(Delivery::User);
    let mut skipped = run("2026-12-01T11:00:00.000Z", "auto", Event::Start);
    skipped.via = Some(Delivery::User);
    skipped.outcome = Outcome::Skipped;
    let plain = run("2026-12-01T12:00:00.000Z", "auto", Event::Start);
    for r in [&managed, &user, &skipped, &plain] {
        append(home.path(), r, true);
    }
    let text = fs::read_to_string(month_path(home.path(), managed.at)).unwrap();
    assert!(text.contains("\"via\":\"managed\""), "{text}");
    assert!(text.contains("\"via\":\"user\""), "{text}");
    assert_eq!(text.matches("\"via\"").count(), 3);
    let since = at("2026-11-01T00:00:00Z");
    let automated = |s: &str| s == "auto";
    assert_eq!(
        delivery(home.path(), since, "claude-code", automated),
        Some(Delivery::Managed)
    );
    assert_eq!(
        delivery(home.path(), since, "claude-code", |s| s == "person"),
        Some(Delivery::User)
    );
    assert_eq!(delivery(home.path(), since, "codex", automated), None);
    assert_eq!(
        delivery(
            home.path(),
            at("2026-12-02T00:00:00Z"),
            "claude-code",
            automated
        ),
        None
    );
}
