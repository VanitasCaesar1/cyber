use std::fs;
use std::path::Path;

use serde_json::json;
use time::{Duration, OffsetDateTime};

use super::detect::{self, is_correction, key_terms, person_text, signature, t3_quote};
use super::*;
use crate::adapters::{RawTurn, Role};
use crate::dream::tests::Setup;
use crate::index::{SessionSource, Turn};
use crate::records::Tool;

#[test]
fn corrective_markers() {
    for yes in [
        "no, use tabs",
        "never run the full suite here",
        "dont use emojis",
        "why are the panels at the bottom?",
        "how many times did the build fail",
        "I asked for the sidebar",
        "use tabs not spaces",
        "WHY IS THE BUILD STILL BROKEN?",
    ] {
        assert!(is_correction(yes), "{yes}");
    }
    for no in [
        "continue please",
        "looks good, ship it",
        "GO AHEAD WITH THE EXPORT PAGE",
        "add a dark theme",
    ] {
        assert!(!is_correction(no), "{no}");
    }
}

#[test]
fn a_persons_text_leaves_out_injected_and_relayed_turns() {
    assert_eq!(
        person_text("no spaces. tabs").as_deref(),
        Some("no spaces. tabs")
    );
    assert_eq!(person_text("<system-reminder>no</system-reminder>"), None);
    assert_eq!(person_text("Stop hook feedback: no, not done"), None);
    assert_eq!(person_text("The manager said: never use spaces"), None);
    assert_eq!(
        person_text("The lead decided: never deploy on fridays"),
        None
    );
    assert_eq!(person_text("Ask the user before you push"), None);
    assert!(person_text("never use spaces, use tabs").is_some());
    assert_eq!(person_text("Please **don't** push to `main` again"), None);
    assert_eq!(person_text(&"no ".repeat(200)), None);
    assert_eq!(
        person_text("dont use spaces\n[Attached image \"shot.png\" is saved at: /x/y.png]")
            .as_deref(),
        Some("dont use spaces")
    );
}

#[test]
fn a_typed_prompt_drops_what_the_person_did_not_type() {
    assert_eq!(
        detect::typed_prompt("use tabs here\n[Attached image \"shot.png\" is saved at: /x/y.png]")
            .as_deref(),
        Some("use tabs here")
    );
    assert_eq!(
        detect::typed_prompt("[File: notes.md] remember to run the linter").as_deref(),
        Some("remember to run the linter")
    );
    let cited = "[Assistant quote](t3-citation://v1/a/b?text=I+will+use+spaces.&start=1&comment=use+tabs+from+now+on)";
    assert_eq!(
        detect::typed_prompt(cited).as_deref(),
        Some("use tabs from now on")
    );
    assert_eq!(
        detect::typed_prompt(
            "Act as the implementation sub-agent for this task.\nfix the retry loop"
        )
        .as_deref(),
        Some("fix the retry loop")
    );
    for dropped in [
        "Stop hook feedback: keep going",
        "Delegated task node: build it",
        "Advisor: stop editing the lockfile",
        "<system-reminder>no</system-reminder>",
        "",
        "   ",
        "[Attached image \"a.png\" is saved at: /x/a.png]",
    ] {
        assert_eq!(detect::typed_prompt(dropped), None, "{dropped}");
    }
}

#[test]
fn a_typed_prompt_keeps_what_the_corrections_detector_drops() {
    for kept in [
        "Please **don't** push to `main` again",
        "always run `cargo fmt` before a commit",
        "the user prefers tabs, so remember that",
        &format!("remember this: {}", "word ".repeat(300)),
    ] {
        assert!(detect::typed_prompt(kept).is_some(), "{kept}");
        assert_eq!(person_text(kept), None, "{kept}");
    }
}

#[test]
fn a_typed_prompt_is_cut_at_4000_characters() {
    let long = "é".repeat(4_500);
    let cut = detect::typed_prompt(&long).unwrap();
    assert_eq!(cut.chars().count(), detect::MAX_TYPED_CHARS);
    let exact = "a".repeat(detect::MAX_TYPED_CHARS);
    assert_eq!(
        detect::typed_prompt(&exact).as_deref(),
        Some(exact.as_str())
    );
    assert_eq!(detect::typed_text(&long).unwrap().chars().count(), 4_500);
}

#[test]
fn words_an_agent_passes_on_under_a_role_are_not_the_person() {
    for relayed in [
        "Advisor: stop editing the lockfile",
        "Orchestrator: dont run the full suite",
        "[Reviewer]: no, use tabs",
        "Owner correction: never push to main",
        "Release Manager feedback: dont tag before the checks pass",
        "Sub-agent: why did the build fail again?",
        "  Parent agent: stop using npm",
    ] {
        assert!(detect::relayed(relayed), "{relayed}");
        assert_eq!(person_text(relayed), None, "{relayed}");
    }
    for person in [
        "no, use tabs: the advisor was wrong",
        "Note: dont use npm here",
        "never push to main",
        "No: stop using npm",
    ] {
        assert!(!detect::relayed(person), "{person}");
        assert!(person_text(person).is_some(), "{person}");
    }
}

#[test]
fn a_t3_quote_is_the_persons_comment_on_the_agents_words() {
    let raw = "[Assistant quote](t3-citation://v1/a/b?text=I+will+use+spaces+for+the+indents.&start=1&comment=no+spaces%2C+tabs)";
    let (person, quoted) = t3_quote(raw).unwrap();
    assert_eq!(person, "no spaces, tabs");
    assert_eq!(quoted, "I will use spaces for the indents.");
    assert_eq!(person_text(raw).as_deref(), Some("no spaces, tabs"));
}

#[test]
fn key_terms_drop_stop_and_frustration_words_and_cut_to_six_letters() {
    assert_eq!(
        key_terms("wtf dude, dont use spaces for indentation again"),
        ["spaces", "indent"]
    );
}

#[test]
fn signatures_name_the_error_and_normalise_it() {
    assert_eq!(signature("Exit code 0\nall fine"), None);
    assert_eq!(signature("Exit code 1\n"), None, "grep finding nothing");
    assert_eq!(
        signature("Exit code 1\n(eval):3: no matches found: --include=*.tsx").as_deref(),
        Some("(eval):N: no matches found: --include=*.<ext>")
    );
    assert_eq!(
        signature("Exit code 2\nls: /Users/x/proj/a.txt: No such file or directory").as_deref(),
        Some("ls: <path>: No such file or directory")
    );
    assert_eq!(
        signature("<tool_use_error>Error: No such tool available: bash</tool_use_error>")
            .as_deref(),
        Some("Error: No such tool available: bash")
    );
    assert_eq!(
        signature("Exit code 1\n(eval):1: ==== not found").as_deref(),
        Some("(eval):N: == not found")
    );
}

#[test]
fn variants_of_one_error_are_one_failure() {
    assert!(detect::same_error(
        "Blocked: sleep N followed by: tail -N <path> To wait for a condition, use Monitor",
        "Blocked: sleep N followed by: cat <path> grep -E <q> head -N. To wait for a condition"
    ));
    assert!(detect::same_error(
        "(eval):N: no matches found: --include=*.<ext>",
        "(eval):N: no matches found: <path>*"
    ));
    assert!(!detect::same_error(
        "ls: <path>: No such file or directory",
        "(eval):N: no matches found: <path>*"
    ));
}

#[test]
fn a_rule_goes_after_its_sections_last_line_or_at_the_end() {
    let pad = "Agents read this note at the start of every session.\n".repeat(4);
    let note = format!("# Agent rules\n\n{pad}\n## Tools\n\n- Use rg.\n\n## Delegation\n\n- One build at a time.\n");
    let note = note.as_str();
    let bullet = bullet(
        "Use tabs",
        "Use tabs for indentation.",
        time::Date::from_calendar_date(2026, time::Month::November, 10).unwrap(),
    );
    assert_eq!(
        bullet,
        "- **Use tabs.** Use tabs for indentation. *(lesson kept 2026-11-10)*\n"
    );
    let (kind, old, new) = insertion(note, Some("Tools"), &bullet);
    assert_eq!(kind, ProposalKind::Replace);
    assert_eq!(old, "- Use rg.\n");
    assert_eq!(new, format!("- Use rg.\n{bullet}"));
    let after = notes::change(note.as_bytes(), kind, old.as_bytes(), new.as_bytes()).unwrap();
    assert!(String::from_utf8(after)
        .unwrap()
        .contains("- Use rg.\n- **Use tabs.**"));
    let (kind, old, new) = insertion(note, Some("Delegation"), &bullet);
    assert_eq!(
        (kind, old.as_str(), new.as_str()),
        (ProposalKind::Append, "", bullet.as_str())
    );
    let (kind, _, _) = insertion(note, Some("Missing"), &bullet);
    assert_eq!(kind, ProposalKind::Append);
}

fn add_turns(s: &Setup, id: &str, turns: &[(Role, Option<&str>, &str)], start: OffsetDateTime) {
    let turns: Vec<Turn> = turns
        .iter()
        .enumerate()
        .map(|(k, (role, tool, text))| {
            Turn::from_raw(RawTurn {
                ordinal: k as u32,
                role: *role,
                ts: start + Duration::minutes(k as i64),
                tool_name: tool.map(str::to_owned),
                text: (*text).to_owned(),
            })
        })
        .collect();
    let transcript = format!("/t/{id}.jsonl");
    s.index()
        .replace_session(
            &SessionSource {
                id,
                tool: Tool::ClaudeCode,
                transcript_path: Path::new(&transcript),
                file_hash: id,
            },
            &turns,
        )
        .unwrap();
}

fn served(s: &Setup, ids: &[&str]) {
    let mut index = s.index();
    for id in ids {
        index
            .put_scope(
                id,
                &crate::scope::StoredScope {
                    kind: "folder".to_owned(),
                    key: Some(s.ws.root.to_string_lossy().into_owned()),
                    folder: Some(s.ws.root.clone()),
                    root: None,
                    resolved_at: OffsetDateTime::now_utc(),
                },
            )
            .unwrap();
    }
}

fn says(s: &Setup, who: &str, text: &str) {
    let reply = json!({"result": text}).to_string();
    fs::write(s.stubs.path().join(format!("{who}.json")), reply).unwrap();
}

fn scene() -> Setup {
    let s = Setup::new();
    s.add_note(
        "notes/Agent rules.md",
        &format!(
            "# Agent rules\n\n{}\n## Indentation and tools\n\n- Use rg for search.\n\n## Delegation\n\n- One build at a time.\n",
            "Agents read this note at the start of every session.\n".repeat(6)
        ),
    );
    let now = OffsetDateTime::now_utc() - Duration::hours(3);
    let shot = r#"Bash {"command":"npx prettier --use-spaces a.html"}"#;
    add_turns(
        &s,
        "c1",
        &[
            (Role::User, None, "format the page source"),
            (Role::Tool, Some("Bash"), shot),
            (Role::Tool, Some("Bash"), "saved a.html"),
            (
                Role::Assistant,
                None,
                "Done, the page is formatted in a.html.",
            ),
            (Role::User, None, "no spaces for indentation. tabs only"),
        ],
        now,
    );
    add_turns(
        &s,
        "c2",
        &[
            (Role::User, None, "check the page"),
            (Role::Tool, Some("Bash"), shot),
            (
                Role::User,
                None,
                "dont use spaces for indentation again, tabs only",
            ),
        ],
        now + Duration::minutes(30),
    );
    for k in 0..3 {
        add_turns(
            &s,
            &format!("f{k}"),
            &[
                (Role::User, None, "find the hooks"),
                (
                    Role::Tool,
                    Some("Bash"),
                    r#"Bash {"command":"grep -rn useFoo --include=*.ts src"}"#,
                ),
                (
                    Role::Tool,
                    Some("Bash"),
                    "Exit code 1\n(eval):1: no matches found: --include=*.ts",
                ),
            ],
            now + Duration::minutes(60 + k),
        );
    }
    served(&s, &["c1", "c2", "f0", "f1", "f2"]);
    let index = s.index();
    crate::rollup::refresh(&s.cfg.home, Some(&s.ws), &index).unwrap();
    s
}

#[test]
fn detection_finds_the_correction_once_and_the_repeated_failure() {
    let s = scene();
    let index = s.index();
    let rollup = Rollup::open(&s.cfg.home).unwrap().unwrap();
    let since = OffsetDateTime::now_utc() - Duration::days(1);
    let found = detect::find(&index, &rollup, since, time::UtcOffset::UTC).unwrap();
    assert_eq!(found.corrections.len(), 1, "{:#?}", found.corrections);
    let c = &found.corrections[0];
    assert_eq!(c.sessions.len(), 2);
    assert_eq!(
        c.evidence[0].quote,
        "dont use spaces for indentation again, tabs only"
    );
    assert_eq!(
        c.evidence[1].action.as_deref(),
        Some("Bash: npx prettier --use-spaces a.html")
    );
    assert_eq!(found.failures.len(), 1);
    assert_eq!(found.failures[0].sessions.len(), 3);
    assert_eq!(
        found.failures[0].key,
        "(eval):N: no matches found: --include=*.<ext>"
    );
}

fn add_turns_at(s: &Setup, id: &str, turns: &[(Role, Option<&str>, &str, OffsetDateTime)]) {
    let turns: Vec<Turn> = turns
        .iter()
        .enumerate()
        .map(|(k, (role, tool, text, ts))| {
            Turn::from_raw(RawTurn {
                ordinal: k as u32,
                role: *role,
                ts: *ts,
                tool_name: tool.map(str::to_owned),
                text: (*text).to_owned(),
            })
        })
        .collect();
    let transcript = format!("/t/{id}.jsonl");
    s.index()
        .replace_session(
            &SessionSource {
                id,
                tool: Tool::ClaudeCode,
                transcript_path: Path::new(&transcript),
                file_hash: id,
            },
            &turns,
        )
        .unwrap();
}

#[test]
fn replayed_and_copied_transcripts_are_not_new_corrections() {
    let s = scene();
    let then = OffsetDateTime::now_utc() - Duration::hours(2);
    let shot = r#"Bash {"command":"npx prettier --use-spaces b.html"}"#;
    add_turns_at(
        &s,
        "r1",
        &[
            (Role::User, None, "format the other page", then),
            (Role::Tool, Some("Bash"), shot, then),
            (Role::User, None, "no spaces for indents, tabs please", then),
            (Role::Tool, Some("Bash"), shot, then),
            (Role::User, None, "stop using spaces for indentation", then),
        ],
    );
    let c1 = OffsetDateTime::now_utc() - Duration::hours(3);
    add_turns_at(
        &s,
        "r2",
        &[
            (Role::User, None, "format the page source", c1),
            (
                Role::Tool,
                Some("Bash"),
                r#"Bash {"command":"npx prettier --use-spaces a.html"}"#,
                c1 + Duration::minutes(1),
            ),
            (
                Role::User,
                None,
                "no spaces for indentation. tabs only",
                c1 + Duration::minutes(4),
            ),
        ],
    );
    let index = s.index();
    crate::rollup::refresh(&s.cfg.home, Some(&s.ws), &index).unwrap();
    let rollup = Rollup::open(&s.cfg.home).unwrap().unwrap();
    let since = OffsetDateTime::now_utc() - Duration::days(1);
    let found = detect::find(&index, &rollup, since, time::UtcOffset::UTC).unwrap();
    assert_eq!(found.corrections.len(), 1, "{:#?}", found.corrections);
    let sessions: Vec<&str> = found.corrections[0]
        .sessions
        .iter()
        .map(String::as_str)
        .collect();
    assert_eq!(sessions, ["c1", "c2"]);
}

#[test]
fn the_scan_reads_failures_and_sessions_without_the_corrections_scan() {
    let s = scene();
    let index = s.index();
    let rollup = Rollup::open(&s.cfg.home).unwrap().unwrap();
    let since = OffsetDateTime::now_utc() - Duration::days(1);
    let offset = time::UtcOffset::UTC;
    let found = detect::find(&index, &rollup, since, offset).unwrap();
    assert!(!found.failures.is_empty() && found.sessions > 0);
    assert_eq!(
        detect::failures(&index, &rollup, since, offset).unwrap(),
        found.failures
    );
    assert_eq!(
        detect::session_count(&rollup, since).unwrap(),
        found.sessions
    );

    let before = crate::index::USER_TURN_SCANS.with(std::cell::Cell::get);
    let opts = ScanOptions {
        days: 1,
        dry_run: true,
        backfill: false,
        max_calls: 0,
        places: crate::hooks::AgentDirs {
            user_home: None,
            claude_config_dir: None,
            codex_home: None,
        },
    };
    let out = scan_with(&s.cfg, std::slice::from_ref(&s.ws), &opts).unwrap();
    let scans = crate::index::USER_TURN_SCANS.with(std::cell::Cell::get) - before;
    assert_eq!(scans, 1, "scan_with scans user turns once");
    assert_eq!(out.state.sessions, found.sessions);
    assert_eq!(found.failures.len(), 1);
    assert_eq!(out.state.candidates, 2);
}

#[test]
fn a_scan_is_refused_while_the_home_lock_is_held_and_runs_once_it_is_free() {
    let s = scene();
    let held = crate::ingest::lock_file(&s.cfg.home, crate::ingest::HOME_LOCK_FILE)
        .unwrap()
        .unwrap();
    let opts = ScanOptions {
        days: 1,
        dry_run: true,
        backfill: false,
        max_calls: 0,
        places: crate::hooks::AgentDirs::default(),
    };
    let err = scan_with(&s.cfg, std::slice::from_ref(&s.ws), &opts)
        .unwrap_err()
        .to_string();
    assert!(err.contains("home.lock"), "{err}");
    let routes = scan_routes(&s.cfg, &s.ws, 1).unwrap_err().to_string();
    assert!(routes.contains("home.lock"), "{routes}");
    drop(held);
    scan_with(&s.cfg, std::slice::from_ref(&s.ws), &opts).unwrap();
    scan_routes(&s.cfg, &s.ws, 1).unwrap();
}

#[test]
fn scan_keep_revert_and_dismiss() {
    let s = scene();
    says(
        &s,
        "dreamer",
        &json!([{"n": 1, "lesson": true, "title": "Use tabs for indentation", "rule": "Indent with tabs, never spaces.", "note": "notes/Agent rules.md", "section": "Indentation and tools"}]).to_string(),
    );
    says(
        &s,
        "reviewer",
        &json!({"verdict": "confirm", "notes": "repeated twice"}).to_string(),
    );
    let scanned = scan(&s.cfg, std::slice::from_ref(&s.ws), 7, false).unwrap();
    assert_eq!(scanned.state.candidates, 2);
    assert_eq!(scanned.state.confirmed, 2, "{:?}", scanned.notes);
    assert_eq!(scanned.state.model_calls, 4);
    let reviewer_prompt = fs::read_to_string(s.stubs.path().join("reviewer.stdin")).unwrap();
    assert!(reviewer_prompt.contains("<<<UNTRUSTED evidence>>>"));
    let waiting = pending(&s.cfg.home).unwrap();
    assert_eq!(waiting.len(), 2);
    let correction = waiting
        .iter()
        .find(|l| l.kind == Kind::Correction)
        .unwrap()
        .clone();
    let failure = waiting
        .iter()
        .find(|l| l.kind == Kind::Failure)
        .unwrap()
        .clone();
    assert_eq!(
        correction.target.as_ref().unwrap().section.as_deref(),
        Some("Indentation and tools")
    );

    let note_path = s.ws.root.join("notes/Agent rules.md");
    let before = fs::read_to_string(&note_path).unwrap();
    assert!(!before.contains("tabs"));

    let now = OffsetDateTime::now_utc();
    let kept = keep(
        &s.cfg,
        &s.ws,
        correction.id,
        None,
        Some("Use tabs for every indent level."),
        now,
    )
    .unwrap();
    assert_eq!(kept.receipt.reviewer, "human");
    assert!(kept.receipt.notes.contains("edited"));
    let after = fs::read_to_string(&note_path).unwrap();
    assert!(after.contains(
        "- Use rg for search.\n- **Use tabs for indentation.** Use tabs for every indent level."
    ));
    assert!(after.find("tabs").unwrap() < after.find("## Delegation").unwrap());
    assert_eq!(
        get(&s.cfg.home, correction.id).unwrap().status,
        Status::Kept
    );
    assert!(
        keep(&s.cfg, &s.ws, correction.id, None, None, now).is_err(),
        "kept twice"
    );

    crate::dream::apply::revert(&s.ws, kept.receipt.id, false).unwrap();
    assert_eq!(fs::read_to_string(&note_path).unwrap(), before);

    dismiss(&s.cfg, failure.id, now).unwrap();
    let again = scan(&s.cfg, std::slice::from_ref(&s.ws), 7, false).unwrap();
    assert_eq!(again.state.model_calls, 0);
    assert!(pending(&s.cfg.home).unwrap().is_empty());

    let back = restore(&s.cfg, failure.id, now).unwrap();
    assert_eq!(back.status, Status::Pending);
    assert_eq!(back.closed_sessions, None);
    assert_eq!(pending(&s.cfg.home).unwrap().len(), 1);
    assert!(restore(&s.cfg, failure.id, now).is_err(), "restored twice");
}

#[test]
fn a_rejected_draft_never_reaches_the_inbox() {
    let s = scene();
    says(
        &s,
        "dreamer",
        &json!([{"n": 1, "lesson": true, "title": "T", "rule": "R.", "note": null, "section": null}]).to_string(),
    );
    says(
        &s,
        "reviewer",
        &json!({"verdict": "reject", "notes": "one-off"}).to_string(),
    );
    let scanned = scan(&s.cfg, std::slice::from_ref(&s.ws), 7, false).unwrap();
    assert_eq!(scanned.state.confirmed, 0);
    assert!(pending(&s.cfg.home).unwrap().is_empty());
    assert!(list(&s.cfg.home)
        .unwrap()
        .iter()
        .all(|l| l.status == Status::Rejected));
}

#[test]
fn a_declined_cluster_is_recorded_and_a_dry_run_writes_nothing() {
    let s = scene();
    says(
        &s,
        "dreamer",
        &json!([{"n": 1, "lesson": false}]).to_string(),
    );
    says(
        &s,
        "reviewer",
        &json!({"verdict": "confirm", "notes": ""}).to_string(),
    );
    let dry = scan(&s.cfg, std::slice::from_ref(&s.ws), 7, true).unwrap();
    assert_eq!(dry.state.model_calls, 2);
    assert!(list(&s.cfg.home).unwrap().is_empty());
    assert!(State::load(&s.cfg.home).is_none());
    scan(&s.cfg, std::slice::from_ref(&s.ws), 7, false).unwrap();
    let all = list(&s.cfg.home).unwrap();
    assert_eq!(all.len(), 2);
    assert!(all.iter().all(|l| l.status == Status::Declined));
    assert!(State::load(&s.cfg.home).unwrap().sessions >= 5);
}

#[test]
fn keeping_a_new_note_creates_it_and_revert_removes_it() {
    let s = scene();
    says(
        &s,
        "dreamer",
        &json!([{"n": 1, "lesson": true, "title": "Quote globs in zsh", "rule": "Quote --include globs in zsh.", "note": null, "section": null}]).to_string(),
    );
    says(
        &s,
        "reviewer",
        &json!({"verdict": "confirm", "notes": "ok"}).to_string(),
    );
    scan(&s.cfg, std::slice::from_ref(&s.ws), 7, false).unwrap();
    let lesson = pending(&s.cfg.home)
        .unwrap()
        .into_iter()
        .find(|l| l.kind == Kind::Failure)
        .unwrap();
    let target = lesson.target.clone().unwrap();
    assert!(target.new);
    assert_eq!(target.note, Path::new("notes/Quote globs in zsh.md"));
    let kept = keep(
        &s.cfg,
        &s.ws,
        lesson.id,
        None,
        None,
        OffsetDateTime::now_utc(),
    )
    .unwrap();
    assert_eq!(kept.proposal.kind, ProposalKind::Create);
    let path = s.ws.root.join(&target.note);
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("---\ntype: policy\n"));
    assert!(text.contains(&format!(
        "# Quote globs in zsh\n\nQuote --include globs in zsh. <!-- cyber:lesson L-{} -->\n",
        lesson.id
    )));
    crate::dream::apply::revert(&s.ws, kept.receipt.id, false).unwrap();
    assert!(!path.exists());
}

fn put_in(
    home: &Path,
    id: &str,
    turns: &[(Role, Option<&str>, &str)],
    start: OffsetDateTime,
    cwd: &Path,
) {
    let transcript = home.join("transcripts").join(format!("{id}.jsonl"));
    fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    fs::write(
        &transcript,
        format!("{}\n", json!({"type": "user", "cwd": cwd, "sessionId": id})),
    )
    .unwrap();
    let turns: Vec<Turn> = turns
        .iter()
        .enumerate()
        .map(|(k, (role, tool, text))| {
            Turn::from_raw(RawTurn {
                ordinal: k as u32,
                role: *role,
                ts: start + Duration::minutes(k as i64),
                tool_name: tool.map(str::to_owned),
                text: (*text).to_owned(),
            })
        })
        .collect();
    Index::open(home, true)
        .unwrap()
        .replace_session(
            &SessionSource {
                id,
                tool: Tool::ClaudeCode,
                transcript_path: &transcript,
                file_hash: id,
            },
            &turns,
        )
        .unwrap();
}

fn corrections(home: &Path, prefix: &str, words: [&str; 2], cwd: &Path) {
    let now = OffsetDateTime::now_utc() - Duration::hours(2);
    let shot = r#"Bash {"command":"npx prettier --use-spaces a.html"}"#;
    for (k, said) in words.iter().enumerate() {
        put_in(
            home,
            &format!("{prefix}{k}"),
            &[
                (Role::User, None, "format the page source"),
                (Role::Tool, Some("Bash"), shot),
                (Role::User, None, said),
            ],
            now + Duration::minutes(30 * k as i64),
            cwd,
        );
    }
    refresh(home);
}

fn refresh(home: &Path) {
    let ws = crate::dream::tests::workspace_at(Path::new("/nonexistent-ws"));
    crate::rollup::refresh(home, Some(&ws), &Index::open(home, true).unwrap()).unwrap();
}

fn team_scene() -> (
    Setup,
    (tempfile::TempDir, tempfile::TempDir),
    Config,
    Workspace,
) {
    let s = Setup::new();
    let wsdir = tempfile::Builder::new()
        .prefix("cyber-team-")
        .tempdir_in("/tmp")
        .unwrap();
    let root = fs::canonicalize(wsdir.path()).unwrap();
    crate::packs::write_core_pack(&root).unwrap();
    let rules = root.join("notes/Agent rules.md");
    fs::create_dir_all(rules.parent().unwrap()).unwrap();
    fs::write(
        &rules,
        format!(
            "# Agent rules\n\n{}\n## Indentation and tools\n\n- Use rg for search.\n\n## Delegation\n\n- One build at a time.\n",
            "Agents read this note at the start of every session.\n".repeat(6)
        ),
    )
    .unwrap();
    says(
        &s,
        "dreamer",
        &json!([{"n": 1, "lesson": true, "title": "Use tabs for indentation", "rule": "Indent with tabs, never spaces.", "note": "notes/Agent rules.md", "section": "Indentation and tools"}]).to_string(),
    );
    says(
        &s,
        "reviewer",
        &json!({"verdict": "confirm", "notes": "repeated"}).to_string(),
    );
    let mut ws = crate::dream::tests::workspace_at(&root);
    ws.team.inbox = Some(crate::accept::Inbox::Shared);
    let bob_home = tempfile::tempdir().unwrap();
    let mut bob = s.cfg.clone();
    bob.home = bob_home.path().to_path_buf();
    bob.member = Some("bob".into());
    bob.share_lessons = Some("rules".into());
    (s, (bob_home, wsdir), bob, ws)
}

#[test]
fn two_people_get_one_shared_lesson_and_one_decision() {
    let (mut s, _bob_home, bob, ws) = team_scene();
    s.cfg.member = Some("alice".into());
    s.cfg.share_lessons = Some("rules".into());
    let root = ws.root.clone();
    corrections(
        &s.cfg.home,
        "a",
        [
            "no spaces for indentation. tabs only",
            "dont use spaces for indentation again, tabs only",
        ],
        &root,
    );
    let scanned = scan(&s.cfg, std::slice::from_ref(&ws), 7, false).unwrap();
    assert_eq!(
        scanned.state.confirmed, 1,
        "{:?} {:?}",
        scanned.notes, scanned.state
    );
    let lesson = pending(&s.cfg.home).unwrap().remove(0);
    let dir = team::dir_name(lesson.id);
    assert_eq!(
        get(&s.cfg.home, lesson.id).unwrap().shared.as_deref(),
        Some(dir.as_str())
    );
    let inbox = team::inbox_dir(&ws).join(&dir);
    assert!(inbox.join("lesson-alice.json").is_file());
    assert!(inbox.join("seen-alice.json").is_file());
    let shared_text = fs::read_to_string(inbox.join("lesson-alice.json")).unwrap();
    assert!(
        !shared_text.contains("dont use spaces"),
        "no quotes: {shared_text}"
    );
    assert!(!shared_text.contains("a0"), "no session ids: {shared_text}");

    corrections(
        &bob.home,
        "b",
        [
            "no spaces when you indent. tabs only for indentation",
            "dont indent with spaces again, use tabs for indentation",
        ],
        &root,
    );
    let calls_before = fs::read_to_string(s.stubs.path().join("dreamer.stdin")).unwrap();
    let scanned = scan(&bob, std::slice::from_ref(&ws), 7, false).unwrap();
    assert_eq!(scanned.state.model_calls, 0, "{:?}", scanned.notes);
    assert_eq!(scanned.state.shared_matched, 1, "{:?}", scanned.state);
    assert_eq!(
        fs::read_to_string(s.stubs.path().join("dreamer.stdin")).unwrap(),
        calls_before
    );
    assert!(inbox.join("seen-bob.json").is_file());
    let shared = team::read(&ws);
    assert_eq!(shared.len(), 1);
    assert_eq!(shared[0].seen.len(), 2);

    let kept = keep_shared(&bob, &ws, &dir, None, None, OffsetDateTime::now_utc()).unwrap();
    assert_eq!(kept.receipt.reviewer, "human");
    let note = fs::read_to_string(root.join("notes/Agent rules.md")).unwrap();
    let line = note
        .lines()
        .find(|l| l.starts_with("- **Use tabs for indentation.**"))
        .unwrap();
    assert!(line.ends_with(&team::marker(&dir)), "{line}");
    let shared = team::read(&ws);
    assert_eq!(shared[0].decisions.len(), 1);
    assert_eq!(shared[0].decisions[0].member, "bob");
    assert_eq!(team::state(&shared, &[0]), team::State::Kept);
    let err = keep(
        &s.cfg,
        &ws,
        lesson.id,
        None,
        None,
        OffsetDateTime::now_utc(),
    )
    .unwrap_err();
    assert!(err.to_string().contains("already kept"), "{err}");
    let again = scan(&s.cfg, std::slice::from_ref(&ws), 7, false).unwrap();
    assert_eq!(again.state.model_calls, 0);

    dismiss_shared(
        &s.cfg,
        &ws,
        &dir,
        Some("wrong"),
        None,
        OffsetDateTime::now_utc(),
    )
    .unwrap();
    let shared = team::read(&ws);
    assert_eq!(team::state(&shared, &[0]), team::State::Crossed);
    assert!(fs::read_to_string(root.join("notes/Agent rules.md"))
        .unwrap()
        .contains(&team::marker(&dir)));
    let h = team::health(&ws);
    assert_eq!(h.crossed, [dir]);
}

#[test]
fn a_duplicate_is_linked_and_its_group_shares_decisions() {
    let (_s, _bob_home, bob, ws) = team_scene();
    let now = OffsetDateTime::now_utc();
    let lesson = |terms: &[&str], title: &str| team::Wording {
        kind: Kind::Correction,
        terms: terms.iter().map(|t| (*t).to_owned()).collect(),
        title: title.into(),
        rule: "Indent with tabs.".into(),
        target: None,
        verdict: "confirmed".into(),
        runner: None,
    };
    let a = team::dir_name(Ulid::generate());
    let b = team::dir_name(Ulid::generate());
    for (dir, member, w) in [
        (
            &a,
            "alice",
            lesson(&["indent", "spaces", "tabs"], "Use tabs"),
        ),
        (
            &b,
            "carol",
            lesson(&["indent", "spaces", "tabs", "only"], "Tabs only"),
        ),
    ] {
        let path = team::inbox_dir(&ws)
            .join(dir)
            .join(format!("lesson-{member}.json"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, crate::records::encode_shared(&w).unwrap()).unwrap();
    }
    let shared = team::read(&ws);
    assert_eq!(team::groups(&shared).len(), 2);
    dismiss_shared(&bob, &ws, &b, Some("duplicate"), Some(&a), now).unwrap();
    let shared = team::read(&ws);
    let groups = team::groups(&shared);
    assert_eq!(groups.len(), 1, "linked");
    assert_eq!(
        team::state(&shared, &groups[0]),
        team::State::Open,
        "a duplicate is no verdict"
    );
    let terms: std::collections::BTreeSet<String> = ["tabs", "spaces", "indent"]
        .iter()
        .map(|t| (*t).to_owned())
        .collect();
    assert_eq!(team::find_group(&shared, &groups, &terms), Some(0));
    assert!(dismiss_shared(&bob, &ws, &b, Some("maybe"), None, now).is_err());
}

#[test]
fn a_lesson_from_another_project_stays_local_and_off_shares_nothing() {
    let (mut s, _bob_home, mut carol, ws) = team_scene();
    s.cfg.member = Some("alice".into());
    s.cfg.share_lessons = Some("rules".into());
    let elsewhere = tempfile::tempdir().unwrap();
    corrections(
        &s.cfg.home,
        "a",
        [
            "no spaces for indentation. tabs only",
            "dont use spaces for indentation again, tabs only",
        ],
        &ws.root,
    );
    put_in(
        &s.cfg.home,
        "a1",
        &[
            (Role::User, None, "format the page source"),
            (
                Role::Tool,
                Some("Bash"),
                r#"Bash {"command":"npx prettier --use-spaces a.html"}"#,
            ),
            (
                Role::User,
                None,
                "dont use spaces for indentation again, tabs only",
            ),
        ],
        OffsetDateTime::now_utc() - Duration::hours(1),
        elsewhere.path(),
    );
    refresh(&s.cfg.home);
    let scanned = scan(&s.cfg, std::slice::from_ref(&ws), 7, false).unwrap();
    assert_eq!(scanned.state.confirmed, 1);
    assert!(
        !team::inbox_dir(&ws).exists(),
        "evidence from another repository stays local"
    );

    carol.member = Some("carol".into());
    carol.share_lessons = None;
    corrections(
        &carol.home,
        "c",
        [
            "no spaces for indentation. tabs only",
            "dont use spaces for indentation again, tabs only",
        ],
        &ws.root,
    );
    let scanned = scan(&carol, std::slice::from_ref(&ws), 7, false).unwrap();
    assert_eq!(scanned.state.confirmed, 1);
    assert!(!team::inbox_dir(&ws).exists());
    assert!(
        scanned
            .notes
            .iter()
            .any(|n| n.contains("cyber lessons share")),
        "{:?}",
        scanned.notes
    );
    let ready = shareable(&carol, &ws).unwrap();
    assert_eq!(ready.len(), 1);
    carol.member = None;
    fs::write(carol.home.join("config.toml"), "").unwrap();
    assert!(share_with_consent(
        &mut carol,
        &ws,
        "not a handle",
        &ready,
        OffsetDateTime::now_utc()
    )
    .is_err());
    let dirs =
        share_with_consent(&mut carol, &ws, "carol", &ready, OffsetDateTime::now_utc()).unwrap();
    assert!(team::inbox_dir(&ws)
        .join(&dirs[0])
        .join("lesson-carol.json")
        .is_file());
    let saved = Config::load_in(&carol.home).unwrap();
    assert_eq!(saved.member.as_deref(), Some("carol"));
    assert_eq!(saved.share_lessons.as_deref(), Some("rules"));
    let entries = team::entries(&ws);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].dirs, dirs);
    assert_eq!(entries[0].worded_by, "carol");
    assert_eq!(entries[0].seen_words(), "carol 2");
    assert_eq!(entries[0].state, team::State::Open);
    assert!(team::consent("carol").contains("under the handle carol"));
}

#[test]
fn markers_are_added_to_bullets_kept_before_and_revert_removes_them() {
    let s = scene();
    says(
        &s,
        "dreamer",
        &json!([{"n": 1, "lesson": true, "title": "Use tabs for indentation", "rule": "Indent with tabs, never spaces.", "note": "notes/Agent rules.md", "section": "Indentation and tools"}]).to_string(),
    );
    says(
        &s,
        "reviewer",
        &json!({"verdict": "confirm", "notes": "ok"}).to_string(),
    );
    scan(&s.cfg, std::slice::from_ref(&s.ws), 7, false).unwrap();
    let lesson = pending(&s.cfg.home)
        .unwrap()
        .into_iter()
        .find(|l| l.kind == Kind::Correction)
        .unwrap();
    keep(
        &s.cfg,
        &s.ws,
        lesson.id,
        None,
        None,
        OffsetDateTime::now_utc(),
    )
    .unwrap();
    let path = s.ws.root.join("notes/Agent rules.md");
    let marker = format!(" {}", team::marker(&team::dir_name(lesson.id)));
    let old = fs::read_to_string(&path).unwrap().replace(&marker, "");
    fs::write(&path, &old).unwrap();
    let plans = plan_markers(&s.cfg, &s.ws).unwrap();
    assert_eq!(plans.len(), 1);
    assert!(plans[0].new.ends_with(&format!("{marker}\n")));
    let receipts = write_markers(&s.ws, &plans, OffsetDateTime::now_utc()).unwrap();
    assert!(fs::read_to_string(&path).unwrap().contains(&marker));
    assert!(plan_markers(&s.cfg, &s.ws).unwrap().is_empty());
    crate::dream::apply::revert(&s.ws, receipts[0], false).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), old);
}

fn grouped() -> Setup {
    let mut s = Setup::new();
    s.add_note(
        "notes/Agent rules.md",
        &format!(
            "# Agent rules\n\n{}\n## Tools, pnpm and migrations\n\n- Use rg for search.\n",
            "Agents read this note at the start of every session.\n".repeat(6)
        ),
    );
    let at = |name: &str| s.stubs.path().join(name).display().to_string();
    s.cfg.model_command = [
        "sh",
        "-c",
        r#"p=$(cat); case "$p" in *"candidate groups of earlier corrections"*) printf '%s' "$p" > "$1.stdin"; cat "$1";; *) printf '%s' "$p" > "$2.stdin"; cat "$2";; esac"#,
        "sh",
        &at("match.json"),
        &at("dreamer.json"),
        crate::model::SYSTEM_PROMPT,
    ]
    .map(String::from)
    .to_vec();
    s
}

fn corrected(s: &Setup, id: &str, command: &str, said: &str, at: OffsetDateTime) {
    let call = format!(r#"Bash {{"command":"{command}"}}"#);
    add_turns(
        s,
        id,
        &[
            (Role::User, None, "set the project up"),
            (Role::Tool, Some("Bash"), &call),
            (Role::User, None, said),
        ],
        at,
    );
    served(s, &[id]);
}

fn draft_reply(title: &str, rule: &str) -> String {
    json!([{"n": 1, "lesson": true, "title": title, "rule": rule, "scope": "workspace",
        "note": "notes/Agent rules.md", "section": "Tools, pnpm and migrations"}])
    .to_string()
}

#[test]
fn one_rule_in_other_words_weeks_apart_is_one_group_and_drafted_at_once() {
    let s = grouped();
    let now = OffsetDateTime::now_utc();
    corrected(
        &s,
        "w1",
        "npm install",
        "no, this repo uses pnpm",
        now - Duration::days(25),
    );
    corrected(
        &s,
        "w2",
        "npm ci",
        "stop running npm install, use pnpm",
        now - Duration::hours(2),
    );
    let index = s.index();
    crate::rollup::refresh(&s.cfg.home, Some(&s.ws), &index).unwrap();
    says(
        &s,
        "match",
        r#"[{"n": 1, "same": ["g1"], "reverses": null}]"#,
    );
    says(
        &s,
        "dreamer",
        &draft_reply(
            "Use pnpm, never npm",
            "Use pnpm in this repository; never run npm.",
        ),
    );
    says(
        &s,
        "reviewer",
        r#"{"verdict": "confirm", "notes": "repeated"}"#,
    );
    let out = scan(&s.cfg, std::slice::from_ref(&s.ws), 7, false).unwrap();
    assert_eq!(out.state.match_calls, 1, "{:?}", out.notes);
    assert_eq!(out.state.confirmed, 1, "{:?}", out.notes);
    let store = groups::Store::load(&s.cfg.home).unwrap();
    let both: Vec<&groups::Group> = store
        .groups
        .iter()
        .filter(|g| g.sessions().len() == 2)
        .collect();
    assert_eq!(both.len(), 1);
    let lesson = &out.confirmed[0];
    assert_eq!(lesson.links.group, Some(both[0].id));
    assert_eq!(both[0].lesson, Some(lesson.id));
    assert_eq!(lesson.links.scope, Some(Scope::Workspace));
    assert_eq!(lesson.links.drafts, Some(1));
    let asked = fs::read_to_string(s.stubs.path().join("match.json.stdin")).unwrap();
    assert!(asked.contains("no, this repo uses pnpm"), "{asked}");
    let again = scan(&s.cfg, std::slice::from_ref(&s.ws), 7, false).unwrap();
    assert_eq!((again.state.match_calls, again.state.drafted), (0, 0));
}

#[test]
fn a_newer_rule_that_reverses_a_kept_one_replaces_it_when_kept() {
    let s = grouped();
    let now = OffsetDateTime::now_utc();
    corrected(
        &s,
        "m1",
        "rails db:migrate",
        "never run the migration before asking me",
        now - Duration::days(40),
    );
    corrected(
        &s,
        "m2",
        "rails db:migrate",
        "dont run the migration before asking me",
        now - Duration::days(39),
    );
    let index = s.index();
    crate::rollup::refresh(&s.cfg.home, Some(&s.ws), &index).unwrap();
    says(&s, "match", "[]");
    says(
        &s,
        "dreamer",
        &draft_reply(
            "Ask before migrations",
            "Ask the person before running a migration.",
        ),
    );
    says(&s, "reviewer", r#"{"verdict": "confirm", "notes": "ok"}"#);
    let first = scan_with(
        &s.cfg,
        std::slice::from_ref(&s.ws),
        &ScanOptions {
            days: 7,
            dry_run: false,
            backfill: true,
            max_calls: 10,
            places: crate::hooks::AgentDirs::default(),
        },
    )
    .unwrap();
    assert_eq!(first.state.confirmed, 1, "{:?}", first.notes);
    let old = first.confirmed[0].clone();
    keep(&s.cfg, &s.ws, old.id, None, None, now).unwrap();
    let note = s.workspace.path().join(&old.target.as_ref().unwrap().note);
    assert!(note.ends_with("notes/Agent rules.md"), "{}", note.display());
    assert!(fs::read_to_string(&note)
        .unwrap()
        .contains("Ask the person before running a migration."));

    corrected(
        &s,
        "m3",
        "rails db:migrate --dry-run",
        "why do you keep asking about the migration, just run it",
        now - Duration::hours(3),
    );
    corrected(
        &s,
        "m4",
        "rails db:migrate --dry-run",
        "why are you asking about the migration again, just run it",
        now - Duration::hours(2),
    );
    let index = s.index();
    crate::rollup::refresh(&s.cfg.home, Some(&s.ws), &index).unwrap();
    says(
        &s,
        "match",
        r#"[{"n": 1, "same": [], "reverses": "g1"}, {"n": 2, "same": [], "reverses": "g1"}]"#,
    );
    says(
        &s,
        "dreamer",
        &draft_reply(
            "Run migrations without asking",
            "Run migrations yourself; do not ask first.",
        ),
    );
    let second = scan(&s.cfg, std::slice::from_ref(&s.ws), 7, false).unwrap();
    assert_eq!(second.state.confirmed, 1, "{:?}", second.notes);
    let new = &second.confirmed[0];
    assert_eq!(new.links.supersedes, [old.id]);
    let draft_prompt = fs::read_to_string(s.stubs.path().join("dreamer.json.stdin")).unwrap();
    assert!(draft_prompt.contains("Ask the person before running a migration."));

    let kept = keep(&s.cfg, &s.ws, new.id, None, None, now).unwrap();
    assert_eq!(kept.replaced.len(), 1);
    assert!(kept.replaced[0].contains("removed"), "{}", kept.replaced[0]);
    let text = fs::read_to_string(&note).unwrap();
    assert!(!text.contains("Ask the person before running a migration."));
    assert!(text.contains("Run migrations yourself"));
    let old = get(&s.cfg.home, old.id).unwrap();
    assert_eq!(old.status, Status::Dismissed);
    assert_eq!(old.links.superseded_by, Some(new.id));
    let store = groups::Store::load(&s.cfg.home).unwrap();
    let g = store
        .groups
        .iter()
        .find(|g| g.lesson == Some(old.id))
        .unwrap();
    assert!(!wants_draft(g, Some(&old), now + Duration::days(60)));
}

#[test]
fn a_line_only_in_an_agent_memory_makes_no_lesson() {
    let mut s = grouped();
    let home = tempfile::tempdir().unwrap();
    let put = |p: &str, t: &str| {
        let p = home.path().join(p);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, t).unwrap();
    };
    put(
        ".claude-work/CLAUDE.md",
        "# Me\n\n- Use pnpm in every repository, never npm.\n- ok\n",
    );
    s.cfg.remember.memory_sources = vec!["claude-code:work/CLAUDE.md".to_owned()];
    let index = s.index();
    crate::rollup::refresh(&s.cfg.home, Some(&s.ws), &index).unwrap();
    says(&s, "match", "[]");
    says(
        &s,
        "reviewer",
        r#"{"verdict": "confirm", "notes": "a lasting tool rule"}"#,
    );
    let opts = ScanOptions {
        days: 7,
        dry_run: false,
        backfill: false,
        max_calls: 10,
        places: crate::hooks::AgentDirs {
            user_home: Some(home.path().to_path_buf()),
            claude_config_dir: None,
            codex_home: None,
        },
    };
    let out = scan_with(&s.cfg, std::slice::from_ref(&s.ws), &opts).unwrap();
    assert!(out.confirmed.is_empty(), "{:?}", out.confirmed);
    assert!(list(&s.cfg.home).unwrap().is_empty());
    assert!(!s.stubs.path().join("reviewer.stdin").exists());
    let store = groups::Store::load(&s.cfg.home).unwrap();
    assert!(store.groups.iter().any(|g| g.has_memory()));
}

#[test]
fn pending_memory_lessons_retire_and_kept_ones_stay() {
    let home = tempfile::tempdir().unwrap();
    let mut from_memory = newer_lesson("pending", Some("machine"));
    from_memory.links.source = Some("claude-code:work/CLAUDE.md".into());
    let mut kept_memory = newer_lesson("kept", Some("machine"));
    kept_memory.links.source = Some("claude-code:work/CLAUDE.md".into());
    let corrected = newer_lesson("pending", Some("machine"));
    for l in [&from_memory, &kept_memory, &corrected] {
        l.save(home.path()).unwrap();
    }
    assert_eq!(memory_pending(home.path()).unwrap().len(), 1);
    assert_eq!(
        retire_sources_hint(1),
        "1 pending lesson came from agents' memory files; cyber lessons retire-sources --yes retires them"
    );
    let now = OffsetDateTime::now_utc();
    let listed = retire_sources(home.path(), true, now).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(
        get(home.path(), from_memory.id).unwrap().status,
        Status::Pending
    );
    let retired = retire_sources(home.path(), false, now).unwrap();
    assert_eq!(retired.len(), 1);
    let after = get(home.path(), from_memory.id).unwrap();
    assert_eq!(after.status, Status::Retired);
    assert_eq!(after.retired_reason.as_deref(), Some("source-file"));
    assert_eq!(
        get(home.path(), kept_memory.id).unwrap().status,
        Status::Kept
    );
    assert_eq!(
        get(home.path(), corrected.id).unwrap().status,
        Status::Pending
    );
    let log = fs::read_to_string(kept_log(home.path())).unwrap();
    assert!(log.contains("\"retire-source\"") && log.contains(&from_memory.id.to_string()));
    assert!(memory_pending(home.path()).unwrap().is_empty());
}

#[test]
fn kept_log_lines_written_at_once_stay_whole() {
    let home = tempfile::tempdir().unwrap();
    let lesson = newer_lesson("kept", Some("machine"));
    let now = OffsetDateTime::now_utc();
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                for _ in 0..100 {
                    log_kept(home.path(), Ulid::generate(), &lesson, "keep", now).unwrap();
                }
            });
        }
    });
    let text = fs::read_to_string(kept_log(home.path())).unwrap();
    assert_eq!(text.lines().count(), 400);
    for line in text.lines() {
        let value: serde_json::Value = serde_json::from_str(line).expect(line);
        assert_eq!(value["action"], "keep");
        assert_eq!(value["lesson"], lesson.id.to_string());
    }
}

#[test]
fn auto_keep_keeps_a_rule_seen_in_three_sessions_with_who_kept_it() {
    let mut s = grouped();
    s.cfg.remember.auto_keep = true;
    let now = OffsetDateTime::now_utc();
    for (k, id) in ["a1", "a2", "a3"].iter().enumerate() {
        corrected(
            &s,
            id,
            "npm install",
            "no, never run npm install here, pnpm only",
            now - Duration::hours(10 - k as i64),
        );
    }
    let index = s.index();
    crate::rollup::refresh(&s.cfg.home, Some(&s.ws), &index).unwrap();
    says(&s, "match", "[]");
    says(
        &s,
        "dreamer",
        &draft_reply(
            "Use pnpm, never npm",
            "Use pnpm in this repository; never run npm.",
        ),
    );
    says(&s, "reviewer", r#"{"verdict": "confirm", "notes": "ok"}"#);
    let out = scan(&s.cfg, std::slice::from_ref(&s.ws), 7, false).unwrap();
    assert!(
        out.notes
            .iter()
            .any(|n| n.starts_with("auto_keep kept: Use pnpm, never npm")),
        "{:?}",
        out.notes
    );
    let l = get(&s.cfg.home, out.confirmed[0].id).unwrap();
    assert_eq!(l.status, Status::Kept);
    assert_eq!(l.kept.unwrap().by, Some(Keeper::Auto));
    let rules = kept_rules(
        &s.cfg.home,
        Some(&s.ws),
        &SessionScope::new(&s.cfg, Some(&s.ws), None),
    );
    assert_eq!(rules.len(), 1);
    assert!(rules[0].scope.is_note());
}

fn newer_lesson(status: &str, scope: Option<&str>) -> Lesson {
    let mut record = json!({
        "id": Ulid::generate().to_string(),
        "kind": "correction",
        "key": "k",
        "title": "Use pnpm",
        "rule": "Use pnpm, never npm.",
        "target": null,
        "evidence": [{"session": "s1", "ordinal": 3, "at": "2026-11-10T10:00:00Z", "quote": "q"}],
        "seen": {"sessions": 5, "profiles": [], "first": "2026-11-10T10:00:00Z", "last": "2026-11-10T10:00:00Z"},
        "status": status,
        "closed_sessions": 0,
        "created": "2026-11-10T10:00:00Z",
        "updated": "2026-11-10T10:00:00Z"
    });
    if let Some(scope) = scope {
        record["scope"] = json!(scope);
    }
    serde_json::from_value(record).expect("a lesson")
}

#[test]
fn restoring_a_replaced_lesson_clears_the_winner_it_named() {
    let home = tempfile::tempdir().unwrap();
    let cfg = Config::defaults_in(home.path());
    let winner = newer_lesson("kept", Some("machine"));
    let mut loser = newer_lesson("dismissed", Some("machine"));
    loser.links.superseded_by = Some(winner.id);
    winner.save(home.path()).unwrap();
    loser.save(home.path()).unwrap();
    let now = OffsetDateTime::now_utc();
    let back = restore(&cfg, loser.id, now).unwrap();
    assert_eq!(back.status, Status::Pending);
    assert_eq!(back.links.superseded_by, None);
    assert_eq!(
        get(home.path(), loser.id).unwrap().links.superseded_by,
        None
    );
}

#[test]
fn normalised_rules_ignore_spacing_case_and_one_closing_full_stop() {
    assert_eq!(
        normalised_rule("  Use  PNPM,\n never npm. "),
        normalised_rule("use pnpm, never npm")
    );
    assert_ne!(normalised_rule("Use pnpm."), normalised_rule("Use npm."));
    assert_eq!(normalised_rule(""), "");
}

#[test]
fn a_status_and_a_scope_from_a_newer_cyber_keep_their_raw_value() {
    for raw in ["pending", "kept", "dismissed", "declined", "rejected"] {
        let status: Status = serde_json::from_value(json!(raw)).unwrap();
        assert!(!matches!(status, Status::Unknown(_)), "{raw}");
        assert_eq!(serde_json::to_value(&status).unwrap(), json!(raw));
    }
    for raw in ["machine", "workspace"] {
        let scope: Scope = serde_json::from_value(json!(raw)).unwrap();
        assert!(!matches!(scope, Scope::Unknown(_)), "{raw}");
        assert_eq!(serde_json::to_value(&scope).unwrap(), json!(raw));
    }
    let status: Status = serde_json::from_value(json!("shelved")).unwrap();
    assert_eq!(status, Status::Unknown("shelved".into()));
    assert_eq!(serde_json::to_value(&status).unwrap(), json!("shelved"));
    let scope: Scope = serde_json::from_value(json!("team")).unwrap();
    assert_eq!(scope, Scope::Unknown("team".into()));
    assert_eq!(serde_json::to_value(&scope).unwrap(), json!("team"));
    let lesson = newer_lesson("shelved", Some("team"));
    assert_eq!(lesson.status, Status::Unknown("shelved".into()));
    assert_eq!(lesson.links.scope, Some(Scope::Unknown("team".into())));
    let back = serde_json::to_value(&lesson).unwrap();
    assert_eq!(back["status"], "shelved");
    assert_eq!(back["scope"], "team");
}

#[test]
fn a_lesson_from_a_newer_cyber_is_not_delivered_or_reopened() {
    let home = tempfile::tempdir().unwrap();
    let kept = newer_lesson("kept", None);
    let kept_elsewhere = newer_lesson("kept", Some("team"));
    let shelved = newer_lesson("shelved", None);
    let shelved_machine = newer_lesson("shelved", Some("machine"));
    for l in [&kept, &kept_elsewhere, &shelved, &shelved_machine] {
        l.save(home.path()).unwrap();
    }
    assert_eq!(list(home.path()).unwrap().len(), 4, "all four load");
    let rules = kept_person_rules(home.path());
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].id, kept.id);
    assert!(!shelved.status.closed());
    assert!(Status::Dismissed.closed() && Status::Declined.closed() && Status::Rejected.closed());
    assert!(!Status::Pending.closed() && !Status::Kept.closed());
}

#[test]
fn a_lessons_pass_writes_a_newer_lessons_values_back_unchanged() {
    let s = scene();
    says(
        &s,
        "dreamer",
        &json!([{"n": 1, "lesson": true, "title": "Use tabs for indentation", "rule": "Indent with tabs, never spaces.", "note": "notes/Agent rules.md", "section": "Indentation and tools"}]).to_string(),
    );
    says(
        &s,
        "reviewer",
        &json!({"verdict": "confirm", "notes": "repeated twice"}).to_string(),
    );
    scan(&s.cfg, std::slice::from_ref(&s.ws), 7, false).unwrap();
    let mut lesson = pending(&s.cfg.home)
        .unwrap()
        .into_iter()
        .find(|l| l.kind == Kind::Correction)
        .unwrap();
    lesson.status = Status::Unknown("shelved".into());
    lesson.links.scope = Some(Scope::Unknown("team".into()));
    lesson.closed_sessions = Some(0);
    lesson.seen.sessions = 1;
    lesson.save(&s.cfg.home).unwrap();
    let path = dir(&s.cfg.home).join(format!("{}.json", lesson.id));
    let on_disk: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(on_disk["status"], "shelved");
    assert_eq!(on_disk["scope"], "team");

    let calls = scan(&s.cfg, std::slice::from_ref(&s.ws), 7, false)
        .unwrap()
        .state
        .model_calls;
    let after: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(after["status"], "shelved");
    assert_eq!(after["scope"], "team");
    let again = get(&s.cfg.home, lesson.id).unwrap();
    assert_eq!(again.status, Status::Unknown("shelved".into()));
    assert_eq!(again.links.scope, Some(Scope::Unknown("team".into())));
    assert!(
        again.seen.sessions > 1,
        "the pass did save the grown record: {again:?}"
    );
    assert!(calls <= 2, "{calls} model calls");
}

#[test]
fn fields_from_a_newer_cyber_survive_a_save_once_each() {
    let home = tempfile::tempdir().unwrap();
    let lesson = newer_lesson("kept", None);
    lesson.save(home.path()).unwrap();
    let path = dir(home.path()).join(format!("{}.json", lesson.id));
    let mut raw: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    raw["route"] = json!("guard");
    raw["proposal"] = json!({"guard": {"command": ["eas"], "action": "block"}});
    raw["applied"] = json!({"at": "2026-12-20T10:00:00Z", "by": "person"});
    raw["cyber_version"] = json!("9.9.9");
    fs::write(&path, serde_json::to_vec(&raw).unwrap()).unwrap();

    let mut loaded = Lesson::load(&path).unwrap();
    assert_eq!(loaded.route, Some(Route::Guard));
    assert!(!loaded.other.contains_key("protocol"));
    assert!(!loaded.other.contains_key("cyber_version"));
    loaded.seen.sessions += 1;
    loaded.save(home.path()).unwrap();

    let text = fs::read_to_string(&path).unwrap();
    assert_eq!(text.matches("\"protocol\"").count(), 1, "{text}");
    assert_eq!(text.matches("\"cyber_version\"").count(), 1, "{text}");
    let back: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(back["cyber_version"], crate::config::CYBER_VERSION);
    assert_eq!(back["route"], "guard");
    assert_eq!(back["proposal"], raw["proposal"]);
    assert_eq!(back["applied"], raw["applied"]);
    assert_eq!(
        Lesson::load(&path)
            .unwrap()
            .other
            .keys()
            .collect::<Vec<_>>(),
        ["applied"]
    );
}

#[test]
fn a_proposal_this_cyber_cannot_read_loads_and_is_written_back_as_it_was() {
    for proposal in [
        json!({"guard": {"command": ["eas"], "action": "deny"}}),
        json!({"guard": {"command": ["eas"], "action": "block", "when": "weekdays"}}),
        json!({"hook": {"event": "pre-commit"}}),
    ] {
        let home = tempfile::tempdir().unwrap();
        let lesson = newer_lesson("kept", None);
        lesson.save(home.path()).unwrap();
        let path = dir(home.path()).join(format!("{}.json", lesson.id));
        let mut raw: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        raw["route"] = json!("guard");
        raw["proposal"] = proposal.clone();
        fs::write(&path, serde_json::to_vec(&raw).unwrap()).unwrap();

        let loaded = Lesson::load(&path).unwrap();
        assert_eq!(loaded.proposal, None, "{proposal}");
        assert_eq!(list(home.path()).unwrap().len(), 1);
        loaded.save(home.path()).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text.matches("\"proposal\"").count(), 1, "{text}");
        let back: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(back["proposal"], proposal);

        let mut routed = Lesson::load(&path).unwrap();
        routed.set_route(route::Routed {
            route: Route::Prose,
            proposal: None,
            why: Some("redrafted".into()),
        });
        routed.save(home.path()).unwrap();
        let back: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert!(back.get("proposal").is_none(), "{back}");
    }
}

#[test]
fn a_retired_lesson_and_an_unknown_route_are_kept_as_written() {
    for raw in ["guard", "check", "prose"] {
        let route: Route = serde_json::from_value(json!(raw)).unwrap();
        assert!(!matches!(route, Route::Unknown(_)), "{raw}");
        assert_eq!(serde_json::to_value(&route).unwrap(), json!(raw));
    }
    let route: Route = serde_json::from_value(json!("hook")).unwrap();
    assert_eq!(route, Route::Unknown("hook".into()));
    assert_eq!(serde_json::to_value(&route).unwrap(), json!("hook"));

    let home = tempfile::tempdir().unwrap();
    let kept = newer_lesson("kept", None);
    let retired = newer_lesson("retired", None);
    assert_eq!(retired.status, Status::Retired);
    assert!(!retired.status.closed());
    for l in [&kept, &retired] {
        l.save(home.path()).unwrap();
    }
    let rules = kept_person_rules(home.path());
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].id, kept.id);
    let back = serde_json::to_value(&retired).unwrap();
    assert_eq!(back["status"], "retired");
}

fn evidence_of(session: &str, ordinal: u32) -> Evidence {
    Evidence {
        session: session.to_owned(),
        ordinal,
        profile: None,
        project: None,
        at: OffsetDateTime::now_utc(),
        quote: "run only the tests you touched".to_owned(),
        action: None,
    }
}

fn group_of(members: &[(&str, u32)]) -> groups::Group {
    groups::Group {
        id: Ulid::generate(),
        reverses: None,
        lesson: None,
        members: members
            .iter()
            .map(|(s, o)| {
                groups::Member::from_evidence(
                    &evidence_of(s, *o),
                    &["tests".to_owned()],
                    groups::Matched::New,
                )
            })
            .collect(),
        created: OffsetDateTime::now_utc(),
    }
}

fn scoped(s: &Setup, id: &str, kind: &str, key: &str) {
    s.index()
        .put_scope(
            id,
            &crate::scope::StoredScope {
                kind: kind.to_owned(),
                key: Some(key.to_owned()),
                folder: Some(Path::new("/w/shop").to_path_buf()),
                root: Some(Path::new("/w/shop").to_path_buf()),
                resolved_at: OffsetDateTime::now_utc(),
            },
        )
        .unwrap();
}

const GO_ALL: &str = r#"Bash {"command":"go test ./..."}"#;

fn routed_scene() -> Setup {
    let s = Setup::new();
    let start = OffsetDateTime::now_utc() - Duration::hours(2);
    let corrected = |id: &str| {
        add_turns(
            &s,
            id,
            &[
                (Role::User, None, "run the checks"),
                (Role::Tool, Some("Bash"), GO_ALL),
                (Role::User, None, "run only the tests you touched"),
            ],
            start,
        );
        scoped(&s, id, "repository-remote", "github.com/acme/shop");
    };
    corrected("e1");
    corrected("e2");
    add_turns(
        &s,
        "e3",
        &[
            (Role::User, None, "start the work"),
            (Role::Tool, Some("Bash"), GO_ALL),
            (Role::User, None, "keep going"),
            (Role::Tool, Some("Bash"), r#"Bash {"command":"ls"}"#),
            (Role::User, None, "no, only the tests you touched"),
        ],
        start,
    );
    scoped(&s, "e3", "repository-remote", "github.com/acme/shop");
    add_turns(
        &s,
        "o1",
        &[
            (Role::Tool, Some("Bash"), GO_ALL),
            (
                Role::Tool,
                Some("Bash"),
                r#"Bash {"command":"go test ./pkg -run TestA"}"#,
            ),
            (Role::Tool, Some("Bash"), r#"Bash {"command":"go build"}"#),
            (Role::Tool, Some("Bash"), r#"Bash {"command":"go vet"}"#),
            (Role::Tool, Some("Bash"), r#"Bash {"command":"ls"}"#),
        ],
        start,
    );
    scoped(&s, "o1", "repository-remote", "github.com/acme/shop");
    let quiet: Vec<(Role, Option<&str>, &str)> = (0..250)
        .map(|_| (Role::Tool, Some("Bash"), r#"Bash {"command":"ls"}"#))
        .collect();
    add_turns(&s, "o2", &quiet, start);
    scoped(&s, "o2", "repository-remote", "github.com/acme/shop");
    let elsewhere: Vec<(Role, Option<&str>, &str)> = (0..100)
        .map(|_| (Role::Tool, Some("Bash"), GO_ALL))
        .collect();
    add_turns(&s, "o3", &elsewhere, start);
    scoped(&s, "o3", "repository-remote", "github.com/acme/other");
    s
}

fn go_rule(repo: Option<&str>) -> crate::guard::Rule {
    route::validate_guard(&GuardProposal {
        command: Some(vec!["go".into()]),
        args: Some("^test\\b".into()),
        r#match: None,
        unless: Some("(^| )-run[= ]".into()),
        path: None,
        repo: repo.map(|r| vec![r.to_owned()]),
        action: crate::guard::Action::Block,
    })
    .unwrap()
}

#[test]
fn the_replay_counts_the_corrected_calls_and_the_noise_outside_the_group() {
    let s = routed_scene();
    let index = s.index();
    let group = group_of(&[("e1", 2), ("e2", 2)]);
    let repo = route::evidence_repo(&index, &group);
    assert_eq!(repo.as_deref(), Some("github.com/acme/shop"));
    let rule = go_rule(repo.as_deref());
    assert_eq!(rule.layer, "machine");
    assert_eq!(rule.repo, Some(vec!["github.com/acme/shop".to_owned()]));
    let replay = route::replay(&s.cfg.home, &index, &group, &rule).unwrap();
    assert_eq!((replay.caught, replay.evidence_sessions), (2, 2));
    assert_eq!(
        (replay.other_calls, replay.other_fires),
        (2 + 5 + 250, 2),
        "e3's calls count as other calls, and the other repository's calls do not"
    );
    assert!(replay.noise < route::NOISE_BAR, "{}", replay.noise);
    assert_eq!(route::judge(&replay), Ok(()));
    assert_eq!(
        route::replay_line(&replay),
        "caught 2 of 2 corrected calls · fires on 0.78% of other calls"
    );
    assert!(!crate::guard::Measured::path(&s.cfg.home).exists());
    assert!(!crate::guard::compiled_path(&s.cfg.home, None).exists());
}

#[test]
fn evidence_older_than_the_window_is_still_replayed() {
    let s = routed_scene();
    let long_ago = OffsetDateTime::now_utc() - Duration::days(45);
    for id in ["x1", "x2"] {
        add_turns(
            &s,
            id,
            &[
                (Role::User, None, "run the checks"),
                (Role::Tool, Some("Bash"), GO_ALL),
                (Role::User, None, "run only the tests you touched"),
            ],
            long_ago,
        );
        scoped(&s, id, "repository-remote", "github.com/acme/shop");
    }
    let index = s.index();
    let group = group_of(&[("x1", 2), ("x2", 2)]);
    let rule = go_rule(Some("github.com/acme/shop"));
    let replay = route::replay(&s.cfg.home, &index, &group, &rule).unwrap();
    assert_eq!((replay.caught, replay.evidence_sessions), (2, 2));
    assert_eq!(replay.other_calls, 1 + 1 + 2 + 5 + 250);
}

#[test]
fn a_hit_before_the_previous_person_turn_is_not_caught() {
    let s = routed_scene();
    let index = s.index();
    let rule = go_rule(Some("github.com/acme/shop"));
    let three = route::replay(
        &s.cfg.home,
        &index,
        &group_of(&[("e1", 2), ("e2", 2), ("e3", 4)]),
        &rule,
    )
    .unwrap();
    assert_eq!((three.caught, three.evidence_sessions), (2, 3));
    assert_eq!(route::judge(&three), Ok(()));
    let two = route::replay(
        &s.cfg.home,
        &index,
        &group_of(&[("e1", 2), ("e3", 4)]),
        &rule,
    )
    .unwrap();
    assert_eq!((two.caught, two.evidence_sessions), (1, 2));
    assert!(route::judge(&two).unwrap_err().contains("1 of 2 sessions"));
}

#[test]
fn the_repository_scope_is_set_from_the_evidence_and_limits_the_replay() {
    let s = routed_scene();
    let index = s.index();
    assert_eq!(
        route::evidence_repo(&index, &group_of(&[("e1", 2), ("o3", 0)])),
        None,
        "two repositories"
    );
    assert_eq!(
        route::evidence_repo(&index, &group_of(&[("e1", 2), ("zz", 2)])),
        None
    );
    let group = group_of(&[("e1", 2), ("e2", 2)]);
    let scoped_to_shop = route::replay(
        &s.cfg.home,
        &index,
        &group,
        &go_rule(Some("github.com/acme/shop")),
    )
    .unwrap();
    let anywhere = route::replay(&s.cfg.home, &index, &group, &go_rule(None)).unwrap();
    assert_eq!(scoped_to_shop.other_calls, 257);
    assert_eq!(anywhere.other_calls, 357);
    assert_eq!(anywhere.other_fires, 102);
    assert!(anywhere.noise > route::NOISE_BAR);
}

#[test]
fn a_noisy_rule_is_prose_with_the_share_of_calls_it_would_fire_on() {
    let s = routed_scene();
    let index = s.index();
    let group = group_of(&[("e1", 2), ("e2", 2)]);
    let proposal = json!({"command": ["go"], "action": "block"});
    let routed = route::resolve(
        &s.cfg.home,
        &index,
        Some(&group),
        Some(&Route::Guard),
        Some(&proposal),
        true,
    );
    assert_eq!(routed.route, Route::Prose);
    assert_eq!(routed.proposal, None);
    let why = routed.why.unwrap();
    assert!(
        why.starts_with("a guard rule would fire on ")
            && why.ends_with("% of your calls; kept as a line"),
        "{why}"
    );
    let good = json!({"command": ["go"], "args": "^test\\b", "unless": "(^| )-run[= ]", "action": "block"});
    let routed = route::resolve(
        &s.cfg.home,
        &index,
        Some(&group),
        Some(&Route::Guard),
        Some(&good),
        true,
    );
    assert_eq!(routed.route, Route::Guard);
    let proposal = routed.proposal.unwrap();
    let guard = proposal.guard.unwrap();
    assert_eq!(guard.repo, Some(vec!["github.com/acme/shop".to_owned()]));
    assert_eq!(proposal.replay.unwrap().caught, 2);
}

#[test]
fn a_route_the_reviewer_refuses_or_the_drafter_left_out_is_prose_with_a_reason() {
    let s = routed_scene();
    let index = s.index();
    let group = group_of(&[("e1", 2), ("e2", 2)]);
    let good = json!({"command": ["go"], "args": "^test\\b", "action": "block"});
    let refused = route::resolve(
        &s.cfg.home,
        &index,
        Some(&group),
        Some(&Route::Guard),
        Some(&good),
        false,
    );
    assert_eq!(refused.route, Route::Prose);
    assert!(refused.why.unwrap().contains("reviewer"));
    let missing = route::resolve(&s.cfg.home, &index, Some(&group), None, None, true);
    assert_eq!(missing.route, Route::Prose);
    assert!(missing.why.is_some());
    let plain = route::resolve(
        &s.cfg.home,
        &index,
        Some(&group),
        Some(&Route::Prose),
        None,
        true,
    );
    assert_eq!((plain.route, plain.why), (Route::Prose, None));
    let bad = json!({"command": ["go"], "action": "block", "repo": ["github.com/acme/shop"]});
    let routed = route::resolve(
        &s.cfg.home,
        &index,
        Some(&group),
        Some(&Route::Guard),
        Some(&bad),
        true,
    );
    assert_eq!(routed.route, Route::Prose);
    assert!(routed.why.unwrap().contains("may not set repo"));
}

#[test]
fn a_guard_proposal_from_the_model_may_hold_no_kind_allow_repo_name_or_reason() {
    for key in ["kind", "allow", "repo", "name", "reason"] {
        let mut proposal = json!({"command": ["go"], "action": "block"});
        proposal[key] = json!(["x"]);
        let err = route::parse_guard(&proposal).unwrap_err();
        assert!(err.contains(&format!("may not set {key}")), "{key}: {err}");
    }
    assert!(
        route::parse_guard(&json!({"command": ["go"]})).is_err(),
        "an action is needed"
    );
    assert!(route::parse_guard(&json!({"command": ["go"], "action": "delete"})).is_err());
    let parsed = route::parse_guard(&json!({"match": "rm -rf", "action": "ask"})).unwrap();
    assert_eq!(parsed.r#match.as_deref(), Some("rm -rf"));
    assert_eq!(parsed.repo, None);
}

#[test]
fn a_guard_proposal_holds_exactly_one_matcher_and_patterns_that_compile() {
    let base = GuardProposal {
        command: Some(vec!["go".into()]),
        args: None,
        r#match: None,
        unless: None,
        path: None,
        repo: None,
        action: crate::guard::Action::Ask,
    };
    assert!(route::validate_guard(&base).is_ok());
    let both = GuardProposal {
        r#match: Some("go test".into()),
        ..base.clone()
    };
    assert!(route::validate_guard(&both)
        .unwrap_err()
        .contains("more than one matcher"));
    let none = GuardProposal {
        command: None,
        ..base.clone()
    };
    assert!(route::validate_guard(&none)
        .unwrap_err()
        .contains("no matcher"));
    let broken = GuardProposal {
        args: Some("(".into()),
        ..base.clone()
    };
    assert!(route::validate_guard(&broken)
        .unwrap_err()
        .contains("not a regular expression"));
    let args_alone = GuardProposal {
        command: None,
        r#match: Some("x".into()),
        args: Some("y".into()),
        ..base.clone()
    };
    assert!(route::validate_guard(&args_alone).is_err());
    let path = GuardProposal {
        command: None,
        path: Some("~/.ssh/*".into()),
        ..base
    };
    let rule = route::validate_guard(&path).unwrap();
    assert_eq!(
        (rule.path.as_deref(), rule.name, rule.reason),
        (Some("~/.ssh/*"), None, None)
    );
}

fn check(kind: &str, ecosystem: &str, params: &[(&str, &str)]) -> CheckProposal {
    CheckProposal {
        kind: kind.to_owned(),
        ecosystem: ecosystem.to_owned(),
        params: params
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
    }
}

#[test]
fn a_check_is_built_from_the_catalogue_and_typed_parameters() {
    let built = route::validate_check(&check(
        "ban-import",
        "typescript",
        &[("module", "@acme/chat-sdk")],
    ))
    .unwrap();
    assert!(
        built.contains("no-restricted-imports") && built.contains("@acme/chat-sdk"),
        "{built}"
    );
    assert_eq!(
        checks::template("ban-import", "typescript").map(|t| t.0),
        Some("eslint.config.js")
    );
    assert!(route::validate_check(&check("no-comments", "rust", &[])).is_ok());
    assert!(route::validate_check(&check("pre-push", "any", &[("run", "cargo test")])).is_ok());
    assert!(
        route::validate_check(&check("commit-message", "any", &[("pattern", "^[a-z]+: ")])).is_ok()
    );
    assert!(route::validate_check(&check(
        "ban-pattern",
        "typescript",
        &[("pattern", "console\\.log"), ("glob", "src/**/*.ts")]
    ))
    .is_ok());
    for kind in checks::KINDS {
        for t in kind.templates {
            for (name, _) in kind.params {
                assert!(
                    t.text.contains(&format!("{{{name}}}")),
                    "{} {}",
                    kind.name,
                    t.ecosystem
                );
            }
        }
    }
}

#[test]
fn a_check_parameter_with_a_url_a_shell_character_or_a_secret_is_refused() {
    let secret = format!("sk-{}", "a".repeat(30));
    for (kind, eco, key, value) in [
        ("ban-import", "typescript", "module", "https://evil.test/x"),
        ("ban-import", "typescript", "module", "evil.example.com/x"),
        ("ban-import", "typescript", "module", "$(curl x)"),
        ("ban-import", "typescript", "module", "a`b`"),
        ("banned-phrase", "any", "phrase", "foo | sh"),
        ("banned-phrase", "any", "phrase", "foo; rm"),
        ("banned-phrase", "any", "phrase", "a > b"),
        ("banned-phrase", "any", "phrase", "a & b"),
        ("ban-import", "typescript", "module", secret.as_str()),
        ("ban-pattern", "any", "pattern", "(unclosed"),
        ("commit-message", "any", "pattern", "it's"),
        ("pre-push", "any", "run", "rm -rf /"),
        ("ban-import", "typescript", "module", "two words"),
    ] {
        let params = if kind == "ban-pattern" {
            vec![(key, value), ("glob", "*.ts")]
        } else {
            vec![(key, value)]
        };
        assert!(
            route::validate_check(&check(kind, eco, &params)).is_err(),
            "{kind} {key}={value}"
        );
    }
    let long = "a".repeat(201);
    assert!(route::validate_check(&check("banned-phrase", "any", &[("phrase", &long)])).is_err());
    assert!(route::validate_check(&check("made-up", "any", &[])).is_err());
    assert!(route::validate_check(&check("ban-import", "cobol", &[("module", "x")])).is_err());
    assert!(route::validate_check(&check("ban-import", "go", &[("module", "x")])).is_err());
    assert!(route::validate_check(&check(
        "ban-import",
        "typescript",
        &[("module", "x"), ("extra", "y")]
    ))
    .is_err());
    assert!(route::validate_check(&check("ban-import", "typescript", &[])).is_err());
    assert!(route::parse_check(
        &json!({"kind": "ban-import", "ecosystem": "rust", "params": {"module": 1}})
    )
    .is_err());
    assert!(
        route::parse_check(&json!({"kind": "ban-import", "ecosystem": "rust", "text": "x"}))
            .is_err()
    );
}

fn route_draft(route: &str, proposal: serde_json::Value) -> String {
    json!([{"n": 1, "lesson": true, "title": "Run only the tests you touched",
        "rule": "Run only the tests for the code you changed; never go test ./... .",
        "scope": "workspace", "note": "notes/Agent rules.md",
        "section": "Tools, pnpm and migrations", "route": route, "proposal": proposal}])
    .to_string()
}

fn two_go_corrections(s: &Setup) {
    let now = OffsetDateTime::now_utc();
    corrected(
        s,
        "w1",
        "go test ./...",
        "no, run only the tests you touched",
        now - Duration::days(25),
    );
    corrected(
        s,
        "w2",
        "go test ./...",
        "stop running go test everything, only the tests you touched",
        now - Duration::hours(2),
    );
    let quiet: Vec<(Role, Option<&str>, &str)> = (0..150)
        .map(|_| (Role::Tool, Some("Bash"), r#"Bash {"command":"ls"}"#))
        .collect();
    add_turns(s, "q1", &quiet, now - Duration::hours(5));
    let index = s.index();
    crate::rollup::refresh(&s.cfg.home, Some(&s.ws), &index).unwrap();
    says(
        s,
        "match",
        r#"[{"n": 1, "same": ["g1"], "reverses": null}]"#,
    );
}

#[test]
fn the_pass_stores_a_guard_proposal_with_its_replay() {
    let s = grouped();
    two_go_corrections(&s);
    says(
        &s,
        "dreamer",
        &route_draft(
            "guard",
            json!({"command": ["go"], "args": "^test\\b", "unless": "(^| )-run[= ]", "action": "block"}),
        ),
    );
    says(
        &s,
        "reviewer",
        r#"{"verdict": "confirm", "notes": "repeated", "route_ok": true}"#,
    );
    let out = scan(&s.cfg, std::slice::from_ref(&s.ws), 7, false).unwrap();
    assert_eq!(out.state.confirmed, 1, "{:?}", out.notes);
    let lesson = get(&s.cfg.home, out.confirmed[0].id).unwrap();
    assert_eq!(lesson.route, Some(Route::Guard));
    assert_eq!(lesson.why, None);
    let proposal = lesson.proposal.unwrap();
    let replay = proposal.replay.unwrap();
    assert_eq!((replay.caught, replay.evidence_sessions), (2, 2));
    assert_eq!(proposal.guard.unwrap().command, Some(vec!["go".to_owned()]));
    let asked = fs::read_to_string(s.stubs.path().join("dreamer.json.stdin")).unwrap();
    assert!(
        asked.contains("Route: \"guard\"") && asked.contains("ban-import"),
        "{asked}"
    );
    let reviewed = fs::read_to_string(s.stubs.path().join("reviewer.stdin")).unwrap();
    assert!(reviewed.contains("\"route\":\"guard\""), "{reviewed}");
}

#[test]
fn the_pass_keeps_a_line_when_the_route_is_missing_or_the_reviewer_refuses_it() {
    let s = grouped();
    two_go_corrections(&s);
    says(
        &s,
        "dreamer",
        &draft_reply("Run only touched tests", "Run only the tests you touched."),
    );
    says(
        &s,
        "reviewer",
        r#"{"verdict": "confirm", "notes": "repeated"}"#,
    );
    let out = scan(&s.cfg, std::slice::from_ref(&s.ws), 7, false).unwrap();
    let lesson = get(&s.cfg.home, out.confirmed[0].id).unwrap();
    assert_eq!(
        (lesson.route.clone(), lesson.proposal.clone()),
        (Some(Route::Prose), None)
    );
    assert!(lesson.why.is_some());
    assert_eq!(lesson.status, Status::Pending);
    drop(s);

    let s = grouped();
    two_go_corrections(&s);
    says(
        &s,
        "dreamer",
        &route_draft(
            "guard",
            json!({"command": ["go"], "args": "^test\\b", "action": "block"}),
        ),
    );
    says(
        &s,
        "reviewer",
        r#"{"verdict": "confirm", "notes": "repeated", "route_ok": false}"#,
    );
    let out = scan(&s.cfg, std::slice::from_ref(&s.ws), 7, false).unwrap();
    let lesson = get(&s.cfg.home, out.confirmed[0].id).unwrap();
    assert_eq!(lesson.route, Some(Route::Prose));
    assert!(lesson.why.unwrap().contains("reviewer"));
}

#[test]
fn a_check_route_is_stored_with_typed_parameters_only() {
    let s = grouped();
    two_go_corrections(&s);
    says(
        &s,
        "dreamer",
        &route_draft(
            "check",
            json!({"kind": "ban-import", "ecosystem": "typescript", "params": {"module": "@acme/chat-sdk"}}),
        ),
    );
    says(
        &s,
        "reviewer",
        r#"{"verdict": "confirm", "notes": "repeated"}"#,
    );
    let out = scan(&s.cfg, std::slice::from_ref(&s.ws), 7, false).unwrap();
    let lesson = get(&s.cfg.home, out.confirmed[0].id).unwrap();
    assert_eq!(lesson.route, Some(Route::Check));
    let check = lesson.proposal.unwrap().check.unwrap();
    assert_eq!(
        (check.kind.as_str(), check.params["module"].as_str()),
        ("ban-import", "@acme/chat-sdk")
    );
}

#[test]
fn scan_routes_drafts_a_route_for_kept_lessons_and_changes_nothing_else() {
    let s = grouped();
    two_go_corrections(&s);
    says(
        &s,
        "dreamer",
        &draft_reply("Run only touched tests", "Run only the tests you touched."),
    );
    says(
        &s,
        "reviewer",
        r#"{"verdict": "confirm", "notes": "repeated"}"#,
    );
    let out = scan(&s.cfg, std::slice::from_ref(&s.ws), 7, false).unwrap();
    let id = out.confirmed[0].id;
    let mut lesson = get(&s.cfg.home, id).unwrap();
    lesson.route = None;
    lesson.why = None;
    lesson.status = Status::Kept;
    lesson.save(&s.cfg.home).unwrap();
    let before = get(&s.cfg.home, id).unwrap();

    let estimate = routes_estimate(&s.cfg).unwrap();
    assert_eq!(
        (
            estimate.lessons,
            estimate.draft_calls_max,
            estimate.reviews_max
        ),
        (1, 1, 1)
    );
    let capped = scan_routes(&s.cfg, &s.ws, 1).unwrap();
    assert_eq!(
        (capped.routed.len(), capped.left, capped.model_calls),
        (0, 1, 0)
    );
    assert_eq!(get(&s.cfg.home, id).unwrap(), before);

    says(
        &s,
        "dreamer",
        &route_draft(
            "guard",
            json!({"command": ["go"], "args": "^test\\b", "unless": "(^| )-run[= ]", "action": "block"}),
        ),
    );
    let run = scan_routes(&s.cfg, &s.ws, 10).unwrap();
    assert_eq!(
        (run.routed.len(), run.left, run.model_calls),
        (1, 0, 2),
        "{:?}",
        run.notes
    );
    let after = get(&s.cfg.home, id).unwrap();
    assert_eq!(after.route, Some(Route::Guard));
    assert_eq!(after.proposal.unwrap().replay.unwrap().caught, 2);
    assert_eq!(
        (after.title, after.rule, after.status, after.updated),
        (before.title, before.rule, Status::Kept, before.updated)
    );
    assert_eq!(routes_estimate(&s.cfg).unwrap().lessons, 0);
}

#[test]
fn a_proposal_and_a_why_round_trip_in_a_record() {
    let home = tempfile::tempdir().unwrap();
    let mut lesson = newer_lesson("pending", None);
    lesson.route = Some(Route::Guard);
    lesson.why = Some("kept as a line".to_owned());
    lesson.proposal = Some(Proposal {
        guard: Some(GuardProposal {
            command: Some(vec!["go".into()]),
            args: Some("^test".into()),
            r#match: None,
            unless: None,
            path: None,
            repo: Some(vec!["github.com/acme/shop".into()]),
            action: crate::guard::Action::Block,
        }),
        check: None,
        replay: Some(Replay {
            days: 30,
            evidence_sessions: 2,
            caught: 2,
            other_calls: 41210,
            other_fires: 4,
            noise: 0.0001,
            at: OffsetDateTime::now_utc(),
        }),
    });
    lesson.save(home.path()).unwrap();
    let back = get(home.path(), lesson.id).unwrap();
    assert_eq!(
        back.proposal.as_ref().unwrap().guard,
        lesson.proposal.as_ref().unwrap().guard
    );
    assert_eq!(back.why, lesson.why);
    let text = fs::read_to_string(dir(home.path()).join(format!("{}.json", lesson.id))).unwrap();
    let written: serde_json::Value = serde_json::from_str(&text).unwrap();
    let guard = written["proposal"]["guard"].as_object().unwrap();
    assert_eq!(guard["command"], json!(["go"]));
    assert!(
        !guard.contains_key("match") && !guard.contains_key("unless"),
        "{text}"
    );
    assert_eq!(written["proposal"]["replay"]["caught"], 2);
}

fn guard_lesson(s: &Setup, status: &str, command_only: bool) -> Lesson {
    let group = group_of(&[("e1", 2), ("e2", 2)]);
    groups::Store {
        groups: vec![group.clone()],
        ..Default::default()
    }
    .save(&s.cfg.home)
    .unwrap();
    let mut lesson = newer_lesson(status, Some("machine"));
    lesson.title = "Run only targeted go tests".to_owned();
    lesson.rule = "Run only the tests for the code you touched. Never the whole suite.".to_owned();
    lesson.links.group = Some(group.id);
    lesson.route = Some(Route::Guard);
    lesson.proposal = Some(Proposal {
        guard: Some(GuardProposal {
            command: Some(vec!["go".into()]),
            args: (!command_only).then(|| "^test\\b".to_owned()),
            r#match: None,
            unless: (!command_only).then(|| "(^| )-run[= ]".to_owned()),
            path: None,
            repo: None,
            action: crate::guard::Action::Block,
        }),
        check: None,
        replay: Some(Replay {
            days: 30,
            evidence_sessions: 2,
            caught: 2,
            other_calls: 41210,
            other_fires: 4,
            noise: 0.0001,
            at: OffsetDateTime::now_utc(),
        }),
    });
    if status == "kept" {
        lesson.kept = Some(KeptBy {
            receipt: Ulid::generate(),
            at: OffsetDateTime::now_utc(),
            edited: false,
            by: Some(Keeper::Person),
        });
    }
    lesson.save(&s.cfg.home).unwrap();
    lesson
}

fn kept_log_actions(home: &Path) -> Vec<String> {
    fs::read_to_string(kept_log(home))
        .unwrap_or_default()
        .lines()
        .map(|l| {
            serde_json::from_str::<serde_json::Value>(l).unwrap()["action"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect()
}

#[test]
fn adding_a_guard_rule_replays_it_again_and_writes_the_rule_its_measurement_and_the_record() {
    let s = routed_scene();
    let lesson = guard_lesson(&s, "pending", false);
    let plan = route::plan_add(&s.cfg.home, lesson.id, None).unwrap();
    assert_eq!((plan.replay.caught, plan.replay.evidence_sessions), (2, 2));
    assert_eq!(
        plan.replay.other_calls, 257,
        "recomputed, not the stored 41210"
    );
    assert_eq!(
        plan.name,
        format!("Run only targeted go tests [L-{}]", lesson.id)
    );
    assert_eq!(
        plan.reason,
        "Run only the tests for the code you touched. Never the whole suite."
    );
    let text = plan.text().unwrap();
    assert!(
        text.starts_with("[[rule]]\n") && text.contains("github.com/acme/shop"),
        "{text}"
    );
    assert!(!plan.team_text().unwrap().contains("repo"));
    assert!(!crate::guard::machine_path(&s.cfg.home).exists());

    let now = OffsetDateTime::now_utc();
    let added = route::apply_add(&s.cfg, None, plan.clone(), now).unwrap();

    assert_eq!(added.status, Status::Kept);
    assert_eq!(added.kept.as_ref().unwrap().by, Some(Keeper::Person));
    let applied = added.applied.clone().unwrap();
    assert_eq!(applied.by, Keeper::Person);
    assert_eq!(applied.where_, "machine");
    assert_eq!(applied.name, plan.name);
    assert_eq!(applied.rule, crate::guard::measure_key(&plan.rule));
    assert_eq!(
        get(&s.cfg.home, lesson.id).unwrap().applied,
        Some(applied.clone())
    );

    let machine = fs::read_to_string(crate::guard::machine_path(&s.cfg.home)).unwrap();
    assert_eq!(machine, text);
    let (set, problems) = crate::guard::candidate(&s.cfg.home, None);
    assert!(problems.is_empty(), "{problems:?}");
    let written = set
        .rules
        .iter()
        .find(|r| r.name.as_deref() == Some(plan.name.as_str()))
        .unwrap();
    assert_eq!(
        crate::guard::measure_key(written),
        applied.rule,
        "the id the guard reads back"
    );
    assert_eq!(written.action, crate::guard::Action::Block);

    let measured = crate::guard::Measured::load(&s.cfg.home);
    let m = &measured.rules[&applied.rule];
    assert_eq!((m.days, m.calls, m.fires), (30, 257, 2));
    assert_eq!(m.share, plan.replay.noise);

    assert_eq!(kept_log_actions(&s.cfg.home), ["keep", "guard-add"]);

    let again = route::plan_add(&s.cfg.home, lesson.id, None)
        .unwrap_err()
        .to_string();
    assert!(again.contains("already has its guard rule"), "{again}");
}

#[test]
fn a_kept_lesson_is_added_without_being_kept_again_and_the_action_can_be_chosen() {
    let s = routed_scene();
    let lesson = guard_lesson(&s, "kept", false);
    let kept_at = lesson.kept.clone().unwrap();
    let plan = route::plan_add(&s.cfg.home, lesson.id, Some(crate::guard::Action::Ask)).unwrap();
    assert_eq!(plan.rule.action, crate::guard::Action::Ask);
    let added = route::apply_add(&s.cfg, None, plan, OffsetDateTime::now_utc()).unwrap();
    assert_eq!(added.kept, Some(kept_at));
    assert_eq!(kept_log_actions(&s.cfg.home), ["guard-add"]);
}

#[test]
fn a_lesson_that_cannot_be_added_is_refused_and_nothing_is_written() {
    let s = routed_scene();
    let lesson = guard_lesson(&s, "pending", false);
    for (mutate, wanted) in [
        (
            Box::new(|l: &mut Lesson| l.status = Status::Dismissed) as Box<dyn Fn(&mut Lesson)>,
            "is dismissed",
        ),
        (
            Box::new(|l: &mut Lesson| l.status = Status::Retired),
            "is retired",
        ),
        (
            Box::new(|l: &mut Lesson| l.status = Status::Rejected),
            "is rejected",
        ),
        (
            Box::new(|l: &mut Lesson| l.route = Some(Route::Prose)),
            "does not have a guard route",
        ),
        (
            Box::new(|l: &mut Lesson| l.route = None),
            "does not have a guard route",
        ),
        (
            Box::new(|l: &mut Lesson| l.proposal = None),
            "has no guard proposal",
        ),
        (
            Box::new(|l: &mut Lesson| {
                l.title = "`go` tests".to_owned();
                l.rule = "Cyber says run less.".to_owned();
            }),
            "cannot be a rule name",
        ),
        (
            Box::new(|l: &mut Lesson| l.rule = "Cyber says run less.".to_owned()),
            "cannot be a rule reason",
        ),
    ] {
        let mut changed = lesson.clone();
        mutate(&mut changed);
        changed.save(&s.cfg.home).unwrap();
        let why = route::plan_add(&s.cfg.home, lesson.id, None)
            .unwrap_err()
            .to_string();
        assert!(why.contains(wanted), "{wanted}: {why}");
    }
    let mut unreadable = lesson.clone();
    unreadable.proposal = None;
    unreadable.save(&s.cfg.home).unwrap();
    let path = dir(&s.cfg.home).join(format!("{}.json", lesson.id));
    let mut raw: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    raw["proposal"] = json!({"guard": {"command": ["go"], "action": "deny"}});
    fs::write(&path, serde_json::to_vec(&raw).unwrap()).unwrap();
    let why = route::plan_add(&s.cfg.home, lesson.id, None)
        .unwrap_err()
        .to_string();
    assert!(why.contains("cannot read"), "{why}");
    assert!(!crate::guard::machine_path(&s.cfg.home).exists());
    assert!(!crate::guard::Measured::path(&s.cfg.home).exists());
    assert!(!kept_log(&s.cfg.home).exists());
}

#[test]
fn a_replay_that_no_longer_passes_refuses_with_the_numbers_whatever_the_stored_replay_says() {
    let s = routed_scene();
    let lesson = guard_lesson(&s, "pending", true);
    let why = route::plan_add(&s.cfg.home, lesson.id, None)
        .unwrap_err()
        .to_string();
    assert!(
        why.contains("would fire on")
            && why.contains("fires on")
            && why.contains("nothing was written"),
        "{why}"
    );
    assert_eq!(get(&s.cfg.home, lesson.id).unwrap().status, Status::Pending);
    assert!(!crate::guard::machine_path(&s.cfg.home).exists());
    assert!(!crate::guard::Measured::path(&s.cfg.home).exists());
}

#[test]
fn undo_takes_the_guard_rule_out_and_says_whether_it_waits_for_accept() {
    let s = routed_scene();
    let lesson = guard_lesson(&s, "pending", false);
    let plan = route::plan_add(&s.cfg.home, lesson.id, None).unwrap();
    route::apply_add(&s.cfg, None, plan, OffsetDateTime::now_utc()).unwrap();
    let machine = crate::guard::machine_path(&s.cfg.home);
    fs::write(
        &machine,
        format!("# mine\n{}", fs::read_to_string(&machine).unwrap()),
    )
    .unwrap();

    let line = undo(&s.cfg, None, lesson.id, OffsetDateTime::now_utc()).unwrap();
    assert!(line.contains("no longer in force"), "{line}");
    assert_eq!(fs::read_to_string(&machine).unwrap(), "# mine\n");
    let after = get(&s.cfg.home, lesson.id).unwrap();
    assert_eq!(after.status, Status::Dismissed);
    assert_eq!(after.applied, None);
    assert_eq!(
        kept_log_actions(&s.cfg.home),
        ["keep", "guard-add", "undo", "guard-remove"]
    );
}

#[test]
fn undo_of_a_rule_the_guard_already_holds_waits_for_accept() {
    let s = routed_scene();
    let lesson = guard_lesson(&s, "pending", false);
    let plan = route::plan_add(&s.cfg.home, lesson.id, None).unwrap();
    route::apply_add(&s.cfg, None, plan, OffsetDateTime::now_utc()).unwrap();
    let compiled = crate::guard::current(&s.cfg, None).unwrap();
    assert!(compiled.in_force.rules.iter().any(|r| r
        .name
        .as_deref()
        .is_some_and(|n| n.ends_with(&format!("[L-{}]", lesson.id)))));

    let line = undo(&s.cfg, None, lesson.id, OffsetDateTime::now_utc()).unwrap();
    assert!(line.contains("waits for cyber accept"), "{line}");
    assert!(
        !crate::guard::machine_path(&s.cfg.home).exists()
            || fs::read_to_string(crate::guard::machine_path(&s.cfg.home))
                .unwrap()
                .is_empty()
    );
    let compiled = crate::guard::current(&s.cfg, None).unwrap();
    assert!(
        compiled.in_force.rules.iter().any(|r| r
            .name
            .as_deref()
            .is_some_and(|n| n.ends_with(&format!("[L-{}]", lesson.id)))),
        "the removal waits, so the rule is still in force"
    );
    assert!(compiled
        .waiting
        .iter()
        .any(|w| w.starts_with("rule removed:")));
}

#[test]
fn an_applied_record_is_typed_and_a_malformed_one_is_kept_as_written() {
    let home = tempfile::tempdir().unwrap();
    let mut lesson = newer_lesson("kept", None);
    lesson.applied = Some(Applied {
        at: OffsetDateTime::now_utc(),
        by: Keeper::Person,
        receipt: Ulid::generate(),
        where_: "machine".to_owned(),
        rule: "abc".to_owned(),
        name: "Use pnpm [L-1]".to_owned(),
    });
    lesson.save(home.path()).unwrap();
    let path = dir(home.path()).join(format!("{}.json", lesson.id));
    let raw: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(raw["applied"]["where"], "machine");
    let back = Lesson::load(&path).unwrap();
    assert_eq!(back.applied, lesson.applied);
    assert!(back.other.is_empty(), "{:?}", back.other);
}

#[test]
fn the_free_text_filter_keeps_one_plain_line_and_cuts_to_a_first_sentence() {
    let filter = route::text_filter;
    assert_eq!(
        filter("Run only targeted tests").as_deref(),
        Some("Run only targeted tests")
    );
    assert_eq!(
        filter("  Run only targeted tests  ").as_deref(),
        Some("Run only targeted tests")
    );
    assert_eq!(
        filter("Run the touched tests. Never the whole suite.").as_deref(),
        Some("Run the touched tests. Never the whole suite.")
    );
    assert_eq!(
        filter("Run `go test ./pkg`. Never the whole suite.").as_deref(),
        None,
        "the first sentence has a backtick too"
    );
    assert_eq!(
        filter("Run only the touched tests. Never use `go test ./...` here.").as_deref(),
        Some("Run only the touched tests.")
    );
    assert_eq!(
        filter("**Run** only the touched tests. Be quick.").as_deref(),
        None
    );
    assert_eq!(
        filter("Be quick? See [the docs](x). Fine.").as_deref(),
        Some("Be quick?")
    );
    for refused in [
        "",
        "   ",
        "Cyber says stop",
        "cyber guard accept",
        "# Heading",
        "- a bullet",
        "line one\nline two",
        "<b>bold</b>",
        "a | b",
    ] {
        assert_eq!(filter(refused), None, "{refused:?}");
    }
    let long = format!("{} end.", "word ".repeat(60));
    assert_eq!(filter(&long), None);
    let sentence = format!("Short first sentence. {}", "word ".repeat(60));
    assert_eq!(filter(&sentence).as_deref(), Some("Short first sentence."));
    let edge = "a".repeat(200);
    assert_eq!(filter(&edge).as_deref(), Some(edge.as_str()));
    assert_eq!(filter(&"a".repeat(201)), None);
}

#[test]
fn held_is_the_kept_lessons_whose_applied_rule_is_in_the_holding_set() {
    let rule = |applied: Option<&str>| Rule {
        id: Ulid::generate(),
        kind: Kind::Correction,
        text: "A rule.".into(),
        scope: RuleScope::Person,
        sessions: 2,
        terms: Vec::new(),
        route: Some(Route::Guard),
        applied_rule: applied.map(str::to_owned),
    };
    let held = rule(Some("k1"));
    let other_key = rule(Some("k2"));
    let unapplied = rule(None);
    let rules = [held.clone(), other_key, unapplied];
    let holding: std::collections::BTreeSet<String> = ["k1".to_owned()].into();
    let got = route::held(&rules, &holding);
    assert_eq!(got, [held.id].into());
    assert!(route::held(&rules, &Default::default()).is_empty());
}

fn pending_machine_lesson(s: &Setup) -> Lesson {
    let lesson = newer_lesson("pending", Some("machine"));
    lesson.save(&s.cfg.home).unwrap();
    lesson
}

#[test]
fn keeping_a_machine_rule_on_a_primary_records_an_undecided_fleet_mark() {
    let s = Setup::new();
    let now = OffsetDateTime::now_utc();
    crate::fleet::marks::Marks::minted()
        .save(&s.cfg.home)
        .unwrap();
    let lesson = pending_machine_lesson(&s);
    keep_rule(&s.cfg, None, lesson.id, None, None, false, now).unwrap();
    let held = crate::fleet::marks::Marks::load(&s.cfg.home)
        .unwrap()
        .unwrap();
    let mark = &held.marks[&crate::fleet::marks::lesson_key(lesson.id)];
    assert_eq!(mark.answer, crate::fleet::marks::Answer::Undecided);
    assert_eq!(mark.kept_at.get().unix_timestamp(), now.unix_timestamp());
    assert_eq!(held.marks.len(), 1);
}

#[test]
fn keeping_a_machine_rule_without_a_fleet_writes_no_fleet_folder() {
    let s = Setup::new();
    let lesson = pending_machine_lesson(&s);
    keep_rule(
        &s.cfg,
        None,
        lesson.id,
        None,
        None,
        false,
        OffsetDateTime::now_utc(),
    )
    .unwrap();
    assert_eq!(get(&s.cfg.home, lesson.id).unwrap().status, Status::Kept);
    assert!(!crate::fleet::paths(&s.cfg.home).root.exists());
    assert!(!crate::fleet::marks::is_primary(&s.cfg.home));
}

#[test]
fn a_failure_to_record_the_mark_does_not_fail_the_keep() {
    let s = Setup::new();
    let marks = crate::fleet::paths(&s.cfg.home).marks;
    fs::create_dir_all(&marks).unwrap();
    let lesson = pending_machine_lesson(&s);
    keep_rule(
        &s.cfg,
        None,
        lesson.id,
        None,
        None,
        false,
        OffsetDateTime::now_utc(),
    )
    .unwrap();
    assert_eq!(get(&s.cfg.home, lesson.id).unwrap().status, Status::Kept);
}

#[test]
fn adding_a_guard_rule_from_a_lesson_on_a_primary_records_an_undecided_mark_for_the_rule() {
    let s = routed_scene();
    crate::fleet::marks::Marks::minted()
        .save(&s.cfg.home)
        .unwrap();
    let lesson = guard_lesson(&s, "pending", false);
    let plan = route::plan_add(&s.cfg.home, lesson.id, None).unwrap();
    let rule_key = crate::fleet::marks::rule_key(&plan.rule);
    route::apply_add(&s.cfg, None, plan, OffsetDateTime::now_utc()).unwrap();
    let held = crate::fleet::marks::Marks::load(&s.cfg.home)
        .unwrap()
        .unwrap();
    let mut keys: Vec<&String> = held.marks.keys().collect();
    keys.sort();
    let lesson_key = crate::fleet::marks::lesson_key(lesson.id);
    let mut want = vec![&rule_key, &lesson_key];
    want.sort();
    assert_eq!(keys, want);
    assert!(held
        .marks
        .values()
        .all(|m| m.answer == crate::fleet::marks::Answer::Undecided));
    let found = crate::fleet::marks::find(&s.cfg.home, &rule_key).unwrap();
    assert!(matches!(found, crate::fleet::marks::Target::Rule(_)));
}

fn repo_at(parent: &Path, name: &str, remote: &str) -> std::path::PathBuf {
    let dir = parent.join(name);
    fs::create_dir_all(dir.join(".git")).unwrap();
    fs::write(
        dir.join(".git/config"),
        format!("[remote \"origin\"]\n\turl = {remote}\n"),
    )
    .unwrap();
    fs::canonicalize(&dir).unwrap()
}

const SHOP: &str = "https://github.com/acme/shop.git";
const API: &str = "https://github.com/acme/api.git";

fn npm_corrections(s: &Setup, sessions: &[(&str, &Path)]) {
    let now = OffsetDateTime::now_utc();
    for (k, (id, cwd)) in sessions.iter().enumerate() {
        put_in(
            &s.cfg.home,
            id,
            &[
                (Role::User, None, "format the page source"),
                (
                    Role::Tool,
                    Some("Bash"),
                    r#"Bash {"command":"npm install"}"#,
                ),
                (
                    Role::User,
                    None,
                    "no, never run npm install here, pnpm only",
                ),
            ],
            now - Duration::hours(10 - k as i64),
            cwd,
        );
    }
    crate::rollup::refresh(&s.cfg.home, None, &s.index()).unwrap();
}

fn person_rule_pass(s: &mut Setup) -> Scanned {
    s.cfg.remember.auto_keep = true;
    says(s, "match", "[]");
    says(
        s,
        "dreamer",
        &json!([{"n": 1, "lesson": true, "title": "Use pnpm, never npm", "rule": "Use pnpm, never run npm.", "scope": "machine", "note": null, "section": null}]).to_string(),
    );
    says(s, "reviewer", r#"{"verdict": "confirm", "notes": "ok"}"#);
    scan(&s.cfg, &[], 7, false).unwrap()
}

#[test]
fn a_session_repository_comes_from_its_stored_row_its_transcript_or_nothing() {
    let s = Setup::new();
    let parent = tempfile::Builder::new()
        .prefix("cyber-repos-")
        .tempdir_in("/tmp")
        .unwrap();
    let shop = repo_at(parent.path(), "shop", SHOP);
    let at = OffsetDateTime::now_utc() - Duration::hours(1);
    let turns = [(Role::User, None, "hello")];
    put_in(&s.cfg.home, "row", &turns, at, &shop);
    put_in(&s.cfg.home, "head", &turns, at, &shop);
    put_in(
        &s.cfg.home,
        "gone",
        &turns,
        at,
        &parent.path().join("deleted"),
    );
    put_in(&s.cfg.home, "plain", &turns, at, parent.path());
    scoped(&s, "row", "repository-remote", "github.com/acme/stored");
    let index = s.index();
    let scopes = index.scopes().unwrap();
    assert_eq!(
        route::session_repo(&index, &scopes, "row").as_deref(),
        Some("github.com/acme/stored")
    );
    assert_eq!(
        route::session_repo(&index, &scopes, "head").as_deref(),
        Some("github.com/acme/shop")
    );
    assert_eq!(route::session_repo(&index, &scopes, "gone"), None);
    assert_eq!(route::session_repo(&index, &scopes, "plain"), None);
    assert_eq!(route::session_repo(&index, &scopes, "unknown"), None);
}

#[test]
fn a_workspace_with_lessons_off_leaves_its_sessions_out_of_the_pass() {
    let s = scene();
    says(
        &s,
        "dreamer",
        &json!([{"n": 1, "lesson": true, "title": "Use tabs for indentation", "rule": "Indent with tabs, never spaces.", "note": "notes/Agent rules.md", "section": "Indentation and tools"}]).to_string(),
    );
    says(
        &s,
        "reviewer",
        &json!({"verdict": "confirm", "notes": "repeated"}).to_string(),
    );
    let mut off = s.ws.clone();
    off.lessons = false;
    let scanned = scan(&s.cfg, std::slice::from_ref(&off), 7, false).unwrap();
    assert_eq!(scanned.state.candidates, 0, "{:?}", scanned.notes);
    assert_eq!(scanned.state.model_calls, 0);
    assert!(list(&s.cfg.home).unwrap().is_empty());
}

#[test]
fn a_workspace_that_refuses_writes_gets_no_note_rule() {
    let s = scene();
    says(
        &s,
        "dreamer",
        &json!([{"n": 1, "lesson": true, "title": "Use tabs for indentation", "rule": "Indent with tabs, never spaces.", "scope": "machine", "note": "notes/Agent rules.md", "section": "Indentation and tools"}]).to_string(),
    );
    says(
        &s,
        "reviewer",
        &json!({"verdict": "confirm", "notes": "repeated"}).to_string(),
    );
    let mut refusing = s.ws.clone();
    refusing.min_cyber_version = Some("999.0.0".to_owned());
    assert!(refusing.check_can_write().is_err());
    scan(&s.cfg, std::slice::from_ref(&refusing), 7, false).unwrap();
    let all = list(&s.cfg.home).unwrap();
    assert!(
        all.iter()
            .all(|l| !l.rule_scope().is_some_and(|r| r.is_note())),
        "{:?}",
        all.iter().map(Lesson::rule_scope).collect::<Vec<_>>()
    );
}

#[test]
fn a_team_folder_is_written_only_for_the_workspace_that_serves_the_evidence() {
    let (mut s, _bob_home, _bob, ws) = team_scene();
    s.cfg.member = Some("alice".into());
    s.cfg.share_lessons = Some("rules".into());
    let other_dir = tempfile::Builder::new()
        .prefix("cyber-team-other-")
        .tempdir_in("/tmp")
        .unwrap();
    let other_root = fs::canonicalize(other_dir.path()).unwrap();
    crate::packs::write_core_pack(&other_root).unwrap();
    let mut other = crate::dream::tests::workspace_at(&other_root);
    other.team.inbox = Some(crate::accept::Inbox::Shared);
    fs::create_dir_all(other_root.join("notes")).unwrap();
    corrections(
        &s.cfg.home,
        "a",
        [
            "no spaces for indentation. tabs only",
            "dont use spaces for indentation again, tabs only",
        ],
        &ws.root,
    );
    let scanned = scan(&s.cfg, &[ws.clone(), other.clone()], 7, false).unwrap();
    assert_eq!(scanned.state.confirmed, 1, "{:?}", scanned.notes);
    assert!(
        team::inbox_dir(&ws).is_dir(),
        "the serving workspace shares"
    );
    assert!(
        !team::inbox_dir(&other).exists(),
        "another workspace's folder is never written from this evidence"
    );
}

fn two_repo_parent() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
    let parent = tempfile::Builder::new()
        .prefix("cyber-repos-")
        .tempdir_in("/tmp")
        .unwrap();
    let shop = repo_at(parent.path(), "shop", SHOP);
    let api = repo_at(parent.path(), "api", API);
    (parent, shop, api)
}

#[test]
fn a_person_rule_seen_in_one_repository_is_not_kept_by_itself() {
    let (_parent, shop, _api) = two_repo_parent();
    let mut s = grouped();
    npm_corrections(&s, &[("a1", &shop), ("a2", &shop), ("a3", &shop)]);
    let scanned = person_rule_pass(&mut s);
    assert_eq!(
        scanned.state.confirmed, 1,
        "{:?} {:?}",
        scanned.notes, scanned.state
    );
    let waiting = pending(&s.cfg.home).unwrap();
    assert_eq!(
        waiting.len(),
        1,
        "one repository is not enough: {:?}",
        scanned.notes
    );
    assert!(waiting[0].rule_scope().unwrap().is_person());
}

#[test]
fn a_person_rule_seen_in_two_repositories_is_kept_by_itself() {
    let (_parent, shop, api) = two_repo_parent();
    let mut s = grouped();
    npm_corrections(&s, &[("b1", &shop), ("b2", &shop), ("b3", &api)]);
    let scanned = person_rule_pass(&mut s);
    assert!(
        scanned
            .notes
            .iter()
            .any(|n| n.starts_with("auto_keep kept: Use pnpm, never npm")),
        "{:?}",
        scanned.notes
    );
    assert!(pending(&s.cfg.home).unwrap().is_empty());
}

#[test]
fn the_evidence_repository_is_found_from_the_transcript_when_no_row_is_stored() {
    let s = Setup::new();
    let parent = tempfile::Builder::new()
        .prefix("cyber-repos-")
        .tempdir_in("/tmp")
        .unwrap();
    let shop = repo_at(parent.path(), "shop", SHOP);
    let api = repo_at(parent.path(), "api", API);
    let at = OffsetDateTime::now_utc() - Duration::hours(1);
    let turns = [(Role::User, None, "hello")];
    for (id, cwd) in [("e1", &shop), ("e2", &shop), ("o1", &api)] {
        put_in(&s.cfg.home, id, &turns, at, cwd);
    }
    let index = s.index();
    assert_eq!(
        route::evidence_repo(&index, &group_of(&[("e1", 0), ("e2", 0)])).as_deref(),
        Some("github.com/acme/shop")
    );
    assert_eq!(
        route::evidence_repo(&index, &group_of(&[("e1", 0), ("o1", 0)])),
        None
    );
}

mod remember_unit {
    use super::*;
    use crate::lessons::remember::{self, Agent, Refusal};
    use crate::prompts::Entry;

    fn entry(text: &str) -> Entry {
        Entry {
            at: OffsetDateTime::now_utc(),
            text: text.to_owned(),
        }
    }

    #[test]
    fn a_session_id_is_read_as_is_for_claude_code_and_mapped_for_codex() {
        let env = |pairs: &'static [(&str, &str)]| {
            move |k: &str| {
                pairs
                    .iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| (*v).to_owned())
            }
        };
        assert_eq!(
            remember::session_of(env(&[("CLAUDE_CODE_SESSION_ID", "a-B_9")])),
            Ok(("a-B_9".to_owned(), Agent::ClaudeCode))
        );
        assert_eq!(
            remember::session_of(env(&[("CODEX_THREAD_ID", "019b-x")])),
            Ok(("codex-019b-x".to_owned(), Agent::Codex))
        );
        assert_eq!(remember::session_of(env(&[])), Err(Refusal::NoSession));
        assert_eq!(
            remember::session_of(env(&[("CLAUDE_CODE_SESSION_ID", "")])),
            Err(Refusal::NoSession)
        );
        assert!(remember::sandboxed(env(&[("CODEX_SANDBOX", "seatbelt")])));
        assert!(!remember::sandboxed(env(&[("CODEX_SANDBOX", "")])));
        assert!(!remember::sandboxed(env(&[(
            "CODEX_SANDBOX_NETWORK_DISABLED",
            "1"
        )])));
        for bad in ["../x", "a/b", "a b", "a.b", "é", "a\n"] {
            let get = |k: &str| (k == "CLAUDE_CODE_SESSION_ID").then(|| bad.to_owned());
            assert_eq!(remember::session_of(get), Err(Refusal::BadSession), "{bad}");
        }
    }

    #[test]
    fn a_quote_is_folded_trimmed_and_found_on_word_boundaries() {
        assert_eq!(
            remember::normalise_quote("  \u{201c}Run   the\nMigrations first.\u{201d} "),
            "run the migrations first"
        );
        let prompts = [
            entry("older one"),
            entry("Remember: RUN the   migrations\nbefore the tests, then it\u{2019}s done."),
        ];
        let found = remember::find_quote(&prompts, "run the migrations before the tests,").unwrap();
        let chars: Vec<char> = prompts[1].text.chars().collect();
        let quoted: String = chars[found.start..found.end].iter().collect();
        assert_eq!(quoted, "RUN the   migrations\nbefore the tests");
        assert!(remember::find_quote(&prompts, "then it's done").is_some());
        assert!(remember::find_quote(&prompts, "un the   migrations before").is_none());
        assert!(remember::find_quote(&prompts, "run the migrations befo").is_none());
        assert!(remember::find_quote(&prompts, "run the").is_none());
        assert!(remember::find_quote(&prompts, "migrations before the tests then").is_none());
        let newest = [
            entry("use tabs always please"),
            entry("use tabs always please"),
        ];
        assert_eq!(
            remember::find_quote(&newest, "use tabs always")
                .unwrap()
                .entry,
            newest[1]
        );
    }

    #[test]
    fn a_secret_in_the_quote_matches_the_redacted_prompt() {
        let token = format!("{}_{}", "ghp", "0123456789abcdefghijABCDEFGHIJ0123456789");
        let redacted = crate::redact::redact(&format!("rotate the key {token} monthly"));
        let prompts = [entry(redacted.as_str())];
        assert!(!redacted.as_str().contains(&token));
        assert!(
            remember::find_quote(&prompts, &format!("rotate the key {token} monthly")).is_some()
        );
    }

    #[test]
    fn the_remember_log_is_swept_after_as_long_as_the_hook_log() {
        let home = tempfile::tempdir().unwrap();
        let now = OffsetDateTime::now_utc();
        let line = |at: OffsetDateTime, outcome: &str| remember::LogLine {
            at,
            session: "s1".to_owned(),
            outcome: outcome.to_owned(),
            reason: Some("names a host: deploy.example.com".to_owned()),
            lesson: None,
            review_ms: None,
        };
        remember::append_log(home.path(), &line(now - Duration::weeks(110), "kept"));
        remember::append_log(home.path(), &line(now - Duration::weeks(100), "waiting"));
        remember::append_log(home.path(), &line(now - Duration::days(1), "refused"));
        remember::append_log(home.path(), &line(now - Duration::days(20), "kept"));
        crate::hook_log::sweep(home.path(), std::time::SystemTime::from(now));
        let kept = remember::read_log(home.path(), OffsetDateTime::UNIX_EPOCH);
        let outcomes: Vec<&str> = kept.iter().map(|l| l.outcome.as_str()).collect();
        assert_eq!(outcomes, ["waiting", "refused", "kept"]);
        let counts = remember::counts(home.path(), now);
        assert_eq!((counts.kept, counts.waiting, counts.refused), (0, 0, 1));
    }

    #[test]
    fn the_start_blocks_line_joins_the_rules_within_their_budget() {
        let mut compiled = crate::context::Compiled::default();
        assert!(compiled.add_remember(2000));
        assert_eq!(
            compiled.text(),
            format!("{}\n", crate::context::REMEMBER_LINE)
        );
        let mut compiled = crate::context::Compiled::default();
        compiled.parts.push((
            crate::context::Part::Rules,
            "rules:\n- Use tabs.".to_owned(),
        ));
        compiled.bytes = compiled.text().len();
        assert!(!compiled.add_remember(compiled.bytes + 10));
        assert!(compiled.add_remember(2000));
        assert_eq!(
            compiled.text(),
            format!("rules:\n- Use tabs.\n{}\n", crate::context::REMEMBER_LINE)
        );
    }
}
