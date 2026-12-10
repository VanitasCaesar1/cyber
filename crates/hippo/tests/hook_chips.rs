//! Chips through the hooks (`docs/designs/chips.md`, PR 4): the chip step
//! of a prompt, the restore at a compaction or resume, what each leaves in
//! the hook log and the session's state, and that a home with no chips
//! folder is untouched. Everything runs the `hippo` binary on a synthetic
//! home and workspace.
#![allow(clippy::disallowed_methods)] // tests build temporary homes

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{json, Value};

const HIPPO: &str = env!("CARGO_BIN_EXE_hippo");
const CRAFT: &str = "# Craft\n\nRun the linter before every commit.\n";
const MARKER: &str = "xyzzy-marker-7731";

struct World {
    _dir: tempfile::TempDir,
    user: PathBuf,
    home: PathBuf,
    ws: PathBuf,
    /// Extra environment for every `hippo` run (`CYBER_CHIP`).
    env: std::cell::RefCell<Vec<(String, String)>>,
}

impl World {
    /// A user's home, a hippo home and an initialised workspace.
    fn new() -> World {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let user = dir.path().canonicalize().unwrap().join("u");
        let ws = user.join("ws");
        fs::create_dir_all(ws.join("notes")).unwrap();
        fs::create_dir_all(user.join(".claude/projects")).unwrap();
        fs::write(
            ws.join("notes/START HERE.md"),
            "# Start here\n\nRead the protocol first.\n",
        )
        .unwrap();
        let w = World {
            home: user.join(".hippo"),
            user,
            ws,
            env: Default::default(),
            _dir: dir,
        };
        let ws = w.ws.display().to_string();
        let out = w.run(
            &[
                "init",
                "--workspace",
                &ws,
                "--notes-dir",
                "notes",
                "--entry-note",
                "notes/START HERE.md",
            ],
            "",
        );
        assert!(out.0, "{}", out.1);
        w
    }

    /// `hippo args`, with `stdin`: whether it succeeded, and its output.
    fn run(&self, args: &[&str], stdin: &str) -> (bool, String) {
        use std::io::Write;
        let mut child = Command::new(HIPPO)
            .env_clear()
            .env("HOME", &self.user)
            .env("HIPPO_HOME", &self.home)
            .env("PATH", "/usr/bin:/bin")
            .env("TZ", "UTC")
            .envs(self.env.borrow().iter().cloned())
            .args(args)
            .current_dir(&self.user)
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
        let out = child.wait_with_output().unwrap();
        assert!(
            out.stderr.is_empty(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        (out.status.success(), String::from_utf8(out.stdout).unwrap())
    }

    fn config(&self, extra: &str) {
        let path = self.home.join("config.toml");
        let text = fs::read_to_string(&path).unwrap();
        fs::write(path, format!("{extra}\n{text}")).unwrap();
    }

    /// `chip_defaults` from here on, replacing any earlier line.
    fn defaults(&self, list: &str) {
        let path = self.home.join("config.toml");
        let text = fs::read_to_string(&path).unwrap();
        let rest: Vec<&str> = text
            .lines()
            .filter(|l| !l.starts_with("chip_defaults"))
            .collect();
        fs::write(
            path,
            format!("chip_defaults = {list}\n{}\n", rest.join("\n")),
        )
        .unwrap();
    }

    fn chip(&self, name: &str, text: impl AsRef<[u8]>) {
        let dir = self.home.join("chips");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(format!("{name}.md")), text).unwrap();
    }

    /// `CYBER_CHIP` (or another variable) in the agent's environment from
    /// here on.
    fn set_env(&self, key: &str, value: &str) {
        self.env
            .borrow_mut()
            .push((key.to_owned(), value.to_owned()));
    }

    fn chips_folder(&self) {
        fs::create_dir_all(self.home.join("chips")).unwrap();
    }

    /// A Claude Code hook in the workspace (or, for `at`, a folder).
    fn claude(&self, hook: &str, mut input: Value, at: Option<&Path>) -> String {
        input["cwd"] = at.unwrap_or(&self.ws).display().to_string().into();
        let (ok, out) = self.run(&["hook", hook], &input.to_string());
        assert!(ok, "{out}");
        out
    }

    fn start(&self, session: &str, source: &str) -> String {
        self.claude(
            "session-start",
            json!({"session_id": session, "hook_event_name": "SessionStart", "source": source}),
            None,
        )
    }

    fn prompt(&self, session: &str, prompt: &str) -> String {
        self.claude(
            "prompt",
            json!({"session_id": session, "hook_event_name": "UserPromptSubmit", "prompt": prompt}),
            None,
        )
    }

    fn prompt_elsewhere(&self, session: &str, prompt: &str) -> String {
        self.claude(
            "prompt",
            json!({"session_id": session, "hook_event_name": "UserPromptSubmit", "prompt": prompt}),
            Some(&self.user),
        )
    }

    /// Codex's hook, `cwd` in the workspace.
    fn codex(&self, hook: &str, mut input: Value) -> String {
        input["cwd"] = self.ws.display().to_string().into();
        let (ok, out) = self.run(&["hook", hook, "--agent", "codex"], &input.to_string());
        assert!(ok, "{out}");
        out
    }

    /// OpenCode's plugin calling a hook, `cwd` in the workspace.
    fn opencode(&self, hook: &str, session: &str, extra: Value) -> String {
        let mut input = json!({"session_id": session});
        input["cwd"] = self.ws.display().to_string().into();
        for (k, v) in extra.as_object().unwrap() {
            input[k] = v.clone();
        }
        let (ok, out) = self.run(&["hook", hook, "--agent", "opencode"], &input.to_string());
        assert!(ok, "{out}");
        out
    }

    fn opencode_prompt(&self, session: &str, prompt: &str) -> String {
        self.opencode("prompt", session, json!({ "prompt": prompt }))
    }

    fn lines(&self) -> Vec<Value> {
        let Ok(entries) = fs::read_dir(self.home.join("logs")) else {
            return Vec::new();
        };
        let mut files: Vec<PathBuf> = entries.map(|e| e.unwrap().path()).collect();
        files.sort();
        files
            .iter()
            .flat_map(|f| {
                fs::read_to_string(f)
                    .unwrap()
                    .lines()
                    .map(|l| serde_json::from_str(l).unwrap())
                    .collect::<Vec<Value>>()
            })
            .collect()
    }

    fn last(&self) -> Value {
        self.lines().pop().expect("a hook-log line")
    }

    fn state_file(&self, session: &str) -> PathBuf {
        self.home.join(format!("hook-state/chips/{session}.json"))
    }

    fn state(&self, session: &str) -> Option<Value> {
        fs::read_to_string(self.state_file(session))
            .ok()
            .map(|t| serde_json::from_str(&t).unwrap())
    }

    fn claims(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.home.join("hook-state/claims"))
            .map(|d| {
                d.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }
}

/// Claude Code's JSON for a prompt or a start: the model's context and the
/// person's message.
fn context(out: &str) -> (String, Option<String>) {
    let v: Value = serde_json::from_str(out).unwrap_or_else(|e| panic!("{e}: {out:?}"));
    let hook = &v["hookSpecificOutput"];
    (
        hook["additionalContext"].as_str().unwrap().to_owned(),
        v["systemMessage"].as_str().map(str::to_owned),
    )
}

fn delivered(name: &str, text: &str) -> String {
    format!("hippo chip: {name}\n\n{text}")
}

// ---------------------------------------------------------------------------
// The chip step of a prompt

#[test]
fn a_named_chip_is_printed_logged_and_remembered_in_a_served_workspace() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.start("s1", "startup");
    let out = w.prompt("s1", "chip: craft\nmake the screen");
    let (text, notice) = context(&out);
    assert!(text.starts_with(&delivered("craft", CRAFT)), "{text}");
    assert_eq!(notice, None);
    assert!(out.contains("\"hookEventName\":\"UserPromptSubmit\""));
    let line = w.last();
    assert_eq!(
        (
            &line["event"],
            &line["outcome"],
            &line["chip"],
            &line["chip_via"]
        ),
        (
            &json!("prompt"),
            &json!("delivered"),
            &json!("craft"),
            &json!("named")
        )
    );
    assert_eq!(line["bytes"], text.len());
    let state = w.state("s1").unwrap();
    assert_eq!(state["chip"], "craft");
    assert!(state["at"].is_string());
    // Today's steps still ran: the prompt is the task.
    let record: Value =
        serde_json::from_str(&fs::read_to_string(w.ws.join(".hippo/sessions/s1.json")).unwrap())
            .unwrap();
    assert_eq!(record["task_seen"], true);
}

#[test]
fn outside_a_served_workspace_the_chip_is_the_whole_output() {
    let w = World::new();
    w.chip("craft", CRAFT);
    let out = w.prompt_elsewhere("e1", "  chip: CRAFT  \nmake the screen");
    let (text, _) = context(&out);
    assert_eq!(text, delivered("craft", CRAFT));
    let line = w.last();
    assert_eq!(line["chip"], "craft");
    assert_eq!(line["chip_via"], "named");
    assert_eq!(w.state("e1").unwrap()["chip"], "craft");
    // No chip line: nothing, as today.
    assert_eq!(w.prompt_elsewhere("e2", "make the screen"), "");
}

#[test]
fn every_miss_gives_its_line_to_the_model_and_the_person_and_leaves_no_state() {
    let w = World::new();
    w.chip("craft", "x".repeat(9_001));
    w.chip("blank", "  \n");
    w.chip("ops", "# Ops\n\nUse the VPN.\n");
    let cases = [
        (
            "over",
            "chip: craft",
            "hippo: chip craft is 9 001 bytes, over the 9 000-byte cap; not loaded. Shorten $HIPPO_HOME/chips/craft.md.",
            Some("craft"),
            "over-cap",
        ),
        (
            "empty",
            "chip: blank",
            "hippo: chip blank is empty; not loaded. Write the chip into $HIPPO_HOME/chips/blank.md.",
            Some("blank"),
            "unreadable",
        ),
        (
            "none",
            "chip: crafts",
            "hippo: no chip named crafts. Chips: ops (hippo chip list).",
            None,
            "no-such-chip",
        ),
    ];
    for (session, prompt, line, chip, via) in cases {
        let out = w.prompt_elsewhere(session, &format!("{prompt}\nmake it"));
        let (text, notice) = context(&out);
        assert_eq!(text, line);
        assert_eq!(notice.as_deref(), Some(line));
        let l = w.last();
        assert_eq!(l["outcome"], "delivered");
        assert_eq!(l["chip_via"], via);
        assert_eq!(l["chip"], chip.map_or(Value::Null, Value::from), "{l}");
        assert_eq!(w.state(session), None);
    }
    // A name that is no chip is never logged.
    let logged = fs::read_to_string(
        fs::read_dir(w.home.join("logs"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path(),
    )
    .unwrap();
    assert!(!logged.contains("crafts"), "{logged}");
    // A chip that was never delivered leaves no state, so naming it later
    // delivers it.
    w.chip("craft", CRAFT);
    let out = w.prompt_elsewhere("over", "chip: craft\nnow it fits");
    assert!(context(&out).0.starts_with("hippo chip: craft"));
    assert_eq!(w.state("over").unwrap()["chip"], "craft");
}

#[test]
fn a_session_keeps_its_first_chip_and_a_second_naming_is_refused_or_ignored() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.chip("ops", "# Ops\n");
    w.prompt_elsewhere("k1", "chip: craft\nfirst");
    // The same chip, or no chip line: today's output only (here, nothing).
    for prompt in ["chip: craft\nagain", "no chip line here"] {
        assert_eq!(w.prompt_elsewhere("k1", prompt), "");
        let l = w.last();
        assert_eq!(l["chip"], Value::Null, "{l}");
        assert_eq!(l["chip_via"], Value::Null);
    }
    let (text, notice) = context(&w.prompt_elsewhere("k1", "chip: ops\nswitch"));
    let line =
        "hippo: this session already has chip craft. Start a new session with \"chip: ops\".";
    assert_eq!((text.as_str(), notice.as_deref()), (line, Some(line)));
    let l = w.last();
    assert_eq!(
        (&l["chip"], &l["chip_via"]),
        (&json!("craft"), &json!("refused"))
    );
    assert_eq!(w.state("k1").unwrap()["chip"], "craft");
}

#[test]
fn only_the_first_non_empty_line_names_a_chip() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.chips_folder();
    for prompt in [
        "make it\nchip: craft",
        "---\nchip: craft\n---",
        "chip: craft please",
        "chip: ../craft",
    ] {
        assert_eq!(w.prompt_elsewhere("p1", prompt), "", "{prompt}");
    }
    assert_eq!(w.claims(), Vec::<String>::new(), "no chip line, no claim");
    for line in w.lines() {
        assert!(
            line.get("chip").is_none() && line.get("chip_via").is_none(),
            "{line}"
        );
    }
}

#[test]
fn a_notes_budget_gives_way_to_the_chip_and_the_chip_is_never_cut() {
    let w = World::new();
    fs::write(
        w.ws.join("notes/Retry policy.md"),
        "# Retry policy\n\nRetries back off.\n",
    )
    .unwrap();
    // A small budget, so the notes' share is easy to use up.
    let (ok, _) = w.run(&["config", "set", "budget_bytes", "1000", "--yes"], "");
    assert!(ok);
    w.start("n0", "startup");
    let plain = w.prompt("n0", "the retry policy, please");
    assert!(plain.contains("Retry policy"), "{plain}");

    // A chip that takes the whole budget: the notes give way, and the chip
    // comes whole.
    let big = format!("# Big\n\n{}\n", "z".repeat(940));
    w.chip("big", &big);
    w.start("n1", "startup");
    let (text, _) = context(&w.prompt("n1", "chip: big\nthe retry policy, please"));
    assert_eq!(text, delivered("big", &big));
    assert_eq!(w.last()["notes"], json!([]));

    // A small chip leaves room: the notes follow it after a blank line.
    w.chip("small", "# Small\n\nBe brief.\n");
    w.start("n2", "startup");
    let (text, _) = context(&w.prompt("n2", "chip: small\nthe retry policy, please"));
    assert!(
        text.starts_with(&format!(
            "{}\n",
            delivered("small", "# Small\n\nBe brief.\n")
        )),
        "{text}"
    );
    assert!(
        text.contains("relevant:\n- Retry policy: Retries back off."),
        "{text}"
    );
    assert_eq!(w.last()["notes"], json!(["notes/Retry policy.md"]));
}

#[test]
fn a_step_that_fails_after_the_chip_still_gives_the_chip_with_its_reason() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.start("f1", "startup");
    // Break the workspace's own config: today's steps fail with `config`.
    fs::write(w.ws.join(".hippo/hippo.toml"), "not = [valid").unwrap();
    let out = w.prompt("f1", "chip: craft\nmake it");
    assert_eq!(context(&out).0, delivered("craft", CRAFT));
    let l = w.last();
    assert_eq!(
        (&l["outcome"], &l["why"], &l["chip"], &l["chip_via"]),
        (
            &json!("delivered"),
            &json!("config"),
            &json!("craft"),
            &json!("named")
        )
    );
    assert_eq!(w.state("f1").unwrap()["chip"], "craft");
}

#[test]
fn two_copies_of_the_hook_on_one_prompt_deliver_once() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.start("d1", "startup");
    let first = w.prompt("d1", "chip: craft\nmake it");
    let second = w.prompt("d1", "chip: craft\nmake it");
    assert!(first.contains("hippo chip: craft"));
    assert_eq!(second, "");
    let l = w.last();
    assert_eq!(
        (&l["outcome"], &l["why"]),
        (&json!("skipped"), &json!("claimed"))
    );
    // Outside a workspace too.
    assert!(w
        .prompt_elsewhere("d2", "chip: craft\nx")
        .contains("hippo chip"));
    assert_eq!(w.prompt_elsewhere("d2", "chip: craft\nx"), "");
}

#[test]
fn a_sub_agent_and_an_excluded_profile_get_nothing() {
    let w = World::new();
    w.chip("craft", CRAFT);
    let out = w.claude(
        "prompt",
        json!({"session_id": "a1", "agent_id": "sub", "prompt": "chip: craft\nx"}),
        None,
    );
    assert_eq!(out, "");
    assert_eq!(w.state("a1"), None);

    w.config(&format!(
        "exclude_roots = [\"{}\"]",
        w.user.join(".claude/projects").display()
    ));
    let transcript = w.user.join(".claude/projects/-p/x.jsonl");
    let out = w.claude(
        "prompt",
        json!({"session_id": "a2", "transcript_path": transcript, "prompt": "chip: craft\nx"}),
        None,
    );
    assert_eq!(out, "");
    assert_eq!(w.state("a2"), None);
    let l = w.last();
    assert_eq!(
        (&l["outcome"], &l["why"]),
        (&json!("skipped"), &json!("excluded"))
    );
    assert_eq!(l["chip"], Value::Null);
}

#[test]
fn codex_gets_the_chip_as_additional_context_without_a_system_message() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.codex(
        "session-start",
        json!({"session_id": "c1", "hook_event_name": "SessionStart", "source": "startup"}),
    );
    let out = w.codex(
        "prompt",
        json!({"session_id": "c1", "prompt": "chip: craft\nmake it"}),
    );
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["hookSpecificOutput"]["hookEventName"], "UserPromptSubmit");
    // The chip, then today's output (the linter counts).
    assert_eq!(
        v["hookSpecificOutput"]["additionalContext"],
        format!(
            "{}\nlinter: overdue=0 dangling=0\n",
            delivered("craft", CRAFT)
        )
    );
    assert!(v.get("systemMessage").is_none());
    let l = w.last();
    assert_eq!(
        (&l["agent"], &l["session"], &l["chip_via"]),
        (&json!("codex"), &json!("codex-c1"), &json!("named"))
    );
    assert!(w.state("codex-c1").is_some());
    // A miss on Codex is additional context only.
    let out = w.codex(
        "prompt",
        json!({"session_id": "c2", "prompt": "chip: nope"}),
    );
    let v: Value = serde_json::from_str(&out).unwrap();
    assert!(v.get("systemMessage").is_none());
    assert!(v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap()
        .starts_with("hippo: no chip named nope"));
}

#[test]
fn the_log_never_holds_prompt_text_and_a_typed_name_only_when_it_is_a_chip() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.prompt_elsewhere("m1", &format!("chip: craft\n{MARKER}"));
    w.prompt_elsewhere("m2", &format!("chip: typo-{MARKER}\n{MARKER}"));
    w.prompt_elsewhere("m3", &format!("chip: typo-name\n{MARKER}"));
    for entry in fs::read_dir(w.home.join("logs")).unwrap() {
        let text = fs::read_to_string(entry.unwrap().path()).unwrap();
        assert!(!text.contains(MARKER), "{text}");
        assert!(!text.contains("typo-name"), "{text}");
        assert!(!text.contains(CRAFT.trim()), "{text}");
    }
    assert_eq!(w.lines().len(), 3);
}

// ---------------------------------------------------------------------------
// Restore at a compaction or resume

#[test]
fn a_compaction_or_resume_adds_the_chip_the_session_had_after_the_start_block() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.start("r1", "startup");
    w.prompt("r1", "chip: craft\nmake it");
    for source in ["compact", "resume"] {
        let out = w.start("r1", source);
        let (text, notice) = context(&out);
        assert!(text.starts_with("# Start here"), "{text}");
        assert!(text.ends_with(&delivered("craft", CRAFT)), "{text}");
        assert!(text.contains("\n\nhippo chip: craft"), "blank line before");
        assert_eq!(notice, None);
        assert!(out.contains("\"hookEventName\":\"SessionStart\""));
        let l = w.last();
        assert_eq!(
            (&l["event"], &l["source"], &l["chip"], &l["chip_via"]),
            (
                &json!("start"),
                &json!(source),
                &json!("craft"),
                &json!("restored")
            )
        );
        assert_eq!(w.state("r1").unwrap()["chip"], "craft");
    }
    // A clear starts a new conversation: no chip, and plain output.
    let out = w.start("r1", "clear");
    assert!(out.starts_with("# Start here"), "{out}");
    assert!(!out.contains("hippo chip"), "{out}");
    assert_eq!(w.last()["chip_via"], Value::Null);
    // A session with no chip, compacting: plain output.
    w.start("r2", "startup");
    let out = w.start("r2", "compact");
    assert!(
        out.starts_with("# Start here") && !out.contains("hippo chip"),
        "{out}"
    );
}

#[test]
fn a_restore_names_a_chip_that_went_missing_grew_or_broke_and_keeps_the_state() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.start("g1", "startup");
    w.prompt("g1", "chip: craft\nmake it");
    let cases = [
        (
            Box::new(|p: &Path| fs::remove_file(p)) as Box<dyn Fn(&Path) -> std::io::Result<()>>,
            "hippo: no chip named craft. Chips: none (hippo chip list).",
            Value::Null,
            "no-such-chip",
        ),
        (
            Box::new(|p: &Path| fs::write(p, "x".repeat(9_001))),
            "hippo: chip craft is 9 001 bytes, over the 9 000-byte cap; not loaded. Shorten $HIPPO_HOME/chips/craft.md.",
            json!("craft"),
            "over-cap",
        ),
        (
            Box::new(|p: &Path| fs::write(p, [0xff, 0xfe])),
            "hippo: chip craft is not UTF-8 text; not loaded. Save $HIPPO_HOME/chips/craft.md as UTF-8 text.",
            json!("craft"),
            "unreadable",
        ),
    ];
    for (n, (change, line, chip, via)) in cases.into_iter().enumerate() {
        change(&w.home.join("chips/craft.md")).unwrap();
        // Each start's claim holds for ten seconds, so each case is a new
        // session that has the first one's state.
        let session = format!("g{}", n + 10);
        fs::copy(w.state_file("g1"), w.state_file(&session)).unwrap();
        w.start(&session, "startup");
        let source = if n % 2 == 0 { "compact" } else { "resume" };
        let (text, notice) = context(&w.start(&session, source));
        assert!(text.starts_with("# Start here"), "{text}");
        assert!(text.ends_with(line), "{text}");
        assert_eq!(notice.as_deref(), Some(line));
        let l = w.last();
        assert_eq!((&l["chip"], &l["chip_via"]), (&chip, &json!(via)));
        assert_eq!(w.state(&session).unwrap()["chip"], "craft", "kept");
    }
}

#[test]
fn a_restore_whose_start_block_fails_gives_the_chip_alone() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.start("o1", "startup");
    w.prompt("o1", "chip: craft\nmake it");
    let (ok, _) = w.run(&["config", "set", "budget_bytes", "10", "--yes"], "");
    assert!(ok);
    let out = w.start("o1", "compact");
    assert_eq!(context(&out).0, delivered("craft", CRAFT));
    let l = w.last();
    assert_eq!(
        (&l["outcome"], &l["why"], &l["chip"], &l["chip_via"]),
        (
            &json!("delivered"),
            &json!("budget"),
            &json!("craft"),
            &json!("restored")
        )
    );
    // Without a chip the same start prints nothing, as before.
    w.start("o2", "startup");
    assert_eq!(w.last()["why"], "budget");
}

#[test]
fn a_restore_outside_a_workspace_follows_the_machine_rules_and_codex_restores_on_resume() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.prompt_elsewhere("x1", "chip: craft\nhello");
    let out = w.claude(
        "session-start",
        json!({"session_id": "x1", "source": "compact"}),
        Some(&w.user),
    );
    assert_eq!(context(&out).0, delivered("craft", CRAFT));

    w.codex(
        "session-start",
        json!({"session_id": "c1", "source": "startup"}),
    );
    w.codex(
        "prompt",
        json!({"session_id": "c1", "prompt": "chip: craft"}),
    );
    // A Codex fork is a new session id: no chip. A resume restores.
    let fork = w.codex(
        "session-start",
        json!({"session_id": "c2", "source": "startup"}),
    );
    assert!(!fork.contains("hippo chip"), "{fork}");
    let out = w.codex(
        "session-start",
        json!({"session_id": "c1", "source": "resume"}),
    );
    let v: Value = serde_json::from_str(&out).unwrap();
    let text = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(text.ends_with(&delivered("craft", CRAFT)), "{text}");
    assert_eq!(w.last()["chip_via"], "restored");
    // A compaction is not a Codex restore.
    let out = w.codex(
        "session-start",
        json!({"session_id": "c1", "source": "compact"}),
    );
    assert!(!out.contains("hippo chip"), "{out}");
    // A sub-agent's start restores nothing.
    let out = w.codex(
        "session-start",
        json!({"session_id": "c1", "source": "resume", "agent_id": "sub"}),
    );
    assert!(!out.contains("hippo chip"), "{out}");
}

/// A start block without its `session:` line, which holds the session's id
/// and start time.
fn without_session_line(text: &str) -> String {
    text.lines()
        .filter(|l| !l.starts_with("session:"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_chip_with_a_full_start_block_leaves_the_block_whole_and_follows_it() {
    let w = World::new();
    w.chip("craft", CRAFT);
    let long = format!(
        "# Start here\n\n{}\n",
        "Read the protocol first. ".repeat(200)
    );
    fs::write(w.ws.join("notes/START HERE.md"), &long).unwrap();
    w.start("b1", "startup");
    w.prompt("b1", "chip: craft\nmake it");
    w.start("b2", "startup");
    let plain = without_session_line(&w.start("b2", "compact"));
    let (text, _) = context(&w.start("b1", "compact"));
    let with = without_session_line(&text);
    assert!(plain.len() > 5_000, "{}", plain.len());
    assert!(with.starts_with(&plain), "the block is whole");
    assert!(with.ends_with(delivered("craft", CRAFT).trim_end()));
    assert_eq!(w.last()["bytes"], text.len());
}

// ---------------------------------------------------------------------------
// Off, and untouched

/// Every hook command, run against a home with no chips folder, a home with
/// an empty one, and one with chips and no chip line: the same output, the
/// same claims, no chip state and no `chip` key in any log line.
#[test]
fn without_the_chips_folder_every_hook_is_what_it_was() {
    fn script(w: &World) -> Vec<String> {
        let mut out = Vec::new();
        out.push(w.start("u1", "startup"));
        out.push(w.start("u1", "compact"));
        out.push(w.prompt("u1", "the retry policy, please"));
        out.push(w.prompt("u1", "something else entirely"));
        out.push(w.prompt("u1", "chip: craft\nlooks like a chip line"));
        out.push(w.prompt_elsewhere("u2", "make the screen"));
        out.push(w.prompt_elsewhere("u2", "chip: craft"));
        out.push(w.codex(
            "session-start",
            json!({"session_id": "u3", "source": "resume"}),
        ));
        out.push(w.codex("prompt", json!({"session_id": "u3", "prompt": "hello"})));
        out.push(w.codex(
            "prompt",
            json!({"session_id": "u3", "prompt": "chip: craft"}),
        ));
        out.push(w.claude("session-end", json!({"session_id": "u1"}), None));
        out
    }
    let setup = |w: &World| {
        fs::write(
            w.ws.join("notes/Retry policy.md"),
            "# Retry policy\n\nRetries back off.\n",
        )
        .unwrap();
    };

    let off = World::new();
    setup(&off);
    let outputs = script(&off);
    // Today's output, exactly: plain text, never JSON, for Claude Code.
    assert!(outputs[0].starts_with("# Start here"));
    assert!(outputs[1].starts_with("# Start here"), "{}", outputs[1]);
    assert!(outputs[2].starts_with("relevant:"));
    assert_eq!(
        outputs[4], "",
        "a chip line with chips off is just a prompt"
    );
    assert_eq!(outputs[5], "");
    assert_eq!(outputs[6], "");
    assert!(!off.home.join("hook-state/chips").exists());
    for line in off.lines() {
        let obj = line.as_object().unwrap();
        assert!(
            !obj.contains_key("chip") && !obj.contains_key("chip_via"),
            "{line}"
        );
    }
    let claims = off.claims();
    assert!(!claims.is_empty());
    // A prompt outside a served workspace takes no claim.
    assert!(claims.iter().all(|c| !c.starts_with("u2")), "{claims:?}");

    // An empty folder, and chips with no chip line, change nothing.
    let on = World::new();
    setup(&on);
    on.chips_folder();
    let again = script_without_chip_lines(&on);
    let baseline = script_without_chip_lines(&{
        let w = World::new();
        setup(&w);
        w
    });
    assert_eq!(again, baseline);
    assert!(!on.home.join("hook-state/chips").exists());
    assert_eq!(on.claims().len(), {
        let w = World::new();
        setup(&w);
        script_without_chip_lines(&w);
        w.claims().len()
    });
    for line in on.lines() {
        assert!(line.get("chip").is_none() && line.get("chip_via").is_none());
    }
}

fn script_without_chip_lines(w: &World) -> Vec<String> {
    vec![
        w.start("v1", "startup"),
        w.prompt("v1", "the retry policy, please"),
        w.prompt("v1", "something else entirely"),
        w.prompt_elsewhere("v2", "make the screen"),
        w.codex("prompt", json!({"session_id": "v3", "prompt": "hello"})),
        w.start("v1", "compact"),
    ]
    .into_iter()
    .map(|o| {
        // Session start lines carry the session's start time.
        o.lines()
            .filter(|l| !l.starts_with("session:"))
            .collect::<Vec<_>>()
            .join("\n")
    })
    .collect()
}

// ---------------------------------------------------------------------------
// The default chip (chips.md, "The default chip")

/// A Claude Code prompt from a session in `profile` (its transcript under
/// that profile's `projects` folder), with its `cwd` at `at`.
fn prompt_in(w: &World, profile: &str, at: &Path, session: &str, prompt: &str) -> String {
    let transcript = w
        .user
        .join(format!("{profile}/projects/-p/{session}.jsonl"));
    w.claude(
        "prompt",
        json!({
            "session_id": session,
            "transcript_path": transcript,
            "hook_event_name": "UserPromptSubmit",
            "prompt": prompt,
        }),
        Some(at),
    )
}

fn chip_named(out: &str) -> Option<String> {
    context(out)
        .0
        .strip_prefix("hippo chip: ")
        .map(|rest| rest.lines().next().unwrap_or("").to_owned())
}

#[test]
fn a_profile_default_is_delivered_at_the_first_prompt_and_only_then() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.defaults(r#"["profile:default=craft"]"#);
    w.start("p1", "startup");
    let out = w.prompt("p1", "make the screen");
    let (text, notice) = context(&out);
    assert!(text.starts_with(&delivered("craft", CRAFT)), "{text}");
    assert_eq!(notice, None);
    assert!(out.contains("\"hookEventName\":\"UserPromptSubmit\""));
    let l = w.last();
    assert_eq!(
        (&l["outcome"], &l["chip"], &l["chip_via"]),
        (&json!("delivered"), &json!("craft"), &json!("default"))
    );
    let state = w.state("p1").unwrap();
    assert_eq!(
        (&state["chip"], &state["via"], &state["from"]),
        (&json!("craft"), &json!("default"), &json!("profile"))
    );
    // Today's steps ran after the chip: the prompt is the task.
    let record: Value =
        serde_json::from_str(&fs::read_to_string(w.ws.join(".hippo/sessions/p1.json")).unwrap())
            .unwrap();
    assert_eq!(record["task_seen"], true);
    // A later prompt finds the state and gets nothing more.
    let again = w.prompt("p1", "and another thing");
    assert!(!again.contains("hippo chip"), "{again}");
    assert_eq!(w.last()["chip_via"], Value::Null);
    assert_eq!(w.state("p1").unwrap(), state);
    // Outside a served workspace the chip is the whole output.
    let out = w.prompt_elsewhere("p2", "hello");
    assert_eq!(context(&out).0, delivered("craft", CRAFT));
}

#[test]
fn a_profile_entry_names_the_profile_as_the_hook_log_does() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.chip("ops", "# Ops\n\nUse the VPN.\n");
    w.defaults(r#"["profile:work=craft", "profile:codex=ops"]"#);
    // `~/.claude-work` is `work`.
    let out = prompt_in(&w, ".claude-work", &w.user, "w1", "hello");
    assert_eq!(chip_named(&out).as_deref(), Some("craft"));
    assert_eq!(w.last()["profile"], "work");
    // `~/.claude` is `default`, which has no entry.
    let out = prompt_in(&w, ".claude", &w.user, "w2", "hello");
    assert_eq!(out, "");
    // Codex is `codex`: additional context only.
    let out = w.codex("prompt", json!({"session_id": "x1", "prompt": "hello"}));
    let v: Value = serde_json::from_str(&out).unwrap();
    assert!(v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap()
        .starts_with("hippo chip: ops"));
    assert!(v.get("systemMessage").is_none());
    let l = w.last();
    assert_eq!(
        (&l["agent"], &l["chip"], &l["chip_via"]),
        (&json!("codex"), &json!("ops"), &json!("default"))
    );
    assert_eq!(w.state("codex-x1").unwrap()["from"], "profile");
}

#[test]
fn the_environment_beats_a_project_and_a_project_beats_a_profile() {
    let w = World::new();
    for name in ["envchip", "inner", "outer", "profilechip"] {
        w.chip(name, format!("# {name}\n\nbody\n"));
    }
    let ws = w.ws.display();
    w.defaults(&format!(
        r#"["profile:default=profilechip", "project:{ws}=outer", "project:{ws}/notes=inner"]"#
    ));
    let notes = w.ws.join("notes");
    let deep = notes.join("deeper");
    // The longest folder that holds the session's folder.
    let out = prompt_in(&w, ".claude", &deep, "a1", "hello");
    assert_eq!(chip_named(&out).as_deref(), Some("inner"));
    assert_eq!(w.state("a1").unwrap()["from"], "project");
    let out = prompt_in(&w, ".claude", &w.ws, "a2", "hello");
    assert_eq!(chip_named(&out).as_deref(), Some("outer"));
    // Outside every project: the profile's entry.
    let out = prompt_in(&w, ".claude", &w.user, "a3", "hello");
    assert_eq!(chip_named(&out).as_deref(), Some("profilechip"));
    assert_eq!(w.state("a3").unwrap()["from"], "profile");
    // CYBER_CHIP beats both.
    w.set_env("CYBER_CHIP", "envchip");
    let out = prompt_in(&w, ".claude", &deep, "a4", "hello");
    assert_eq!(chip_named(&out).as_deref(), Some("envchip"));
    let state = w.state("a4").unwrap();
    assert_eq!(
        (&state["via"], &state["from"]),
        (&json!("default"), &json!("env"))
    );
}

#[test]
fn cyber_chip_alone_is_a_default_for_everything_a_launcher_starts() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.set_env("CYBER_CHIP", "craft");
    let out = w.prompt("e1", "hello");
    assert_eq!(chip_named(&out).as_deref(), Some("craft"));
    let l = w.last();
    assert_eq!(
        (&l["chip"], &l["chip_via"]),
        (&json!("craft"), &json!("default"))
    );
    assert_eq!(w.state("e1").unwrap()["from"], "env");
    let out = w.codex("prompt", json!({"session_id": "e2", "prompt": "hello"}));
    assert!(out.contains("hippo chip: craft"), "{out}");
    // HIPPO_CHIP was never shipped: nothing reads it.
    let w2 = World::new();
    w2.chip("craft", CRAFT);
    w2.set_env("HIPPO_CHIP", "craft");
    assert_eq!(w2.prompt("e3", "hello"), "");
    assert_eq!(w2.state("e3"), None);
    // A blank value is no default.
    let w3 = World::new();
    w3.chip("craft", CRAFT);
    w3.set_env("CYBER_CHIP", " ");
    assert_eq!(w3.prompt("e4", "hello"), "");
    assert_eq!(w3.state("e4"), None);
}

#[test]
fn a_chip_line_in_the_first_prompt_beats_every_default() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.chip("ops", "# Ops\n\nUse the VPN.\n");
    w.defaults(r#"["profile:default=ops"]"#);
    w.set_env("CYBER_CHIP", "ops");
    let out = w.prompt("n1", "chip: craft\nmake it");
    assert_eq!(chip_named(&out).as_deref(), Some("craft"));
    let l = w.last();
    assert_eq!(
        (&l["chip"], &l["chip_via"]),
        (&json!("craft"), &json!("named"))
    );
    let state = w.state("n1").unwrap();
    assert_eq!(
        (&state["chip"], &state["via"], state.get("from")),
        (&json!("craft"), &json!("named"), None)
    );
    // The default never arrives afterwards, and a different chip is refused.
    assert!(!w.prompt("n1", "go on").contains("hippo chip"));
    let out = w.prompt("n1", "chip: ops\nswitch");
    assert!(context(&out)
        .0
        .starts_with("hippo: this session already has chip craft"));
}

#[test]
fn a_named_miss_in_the_first_prompt_settles_the_state_so_no_default_follows() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.defaults(r#"["profile:default=craft"]"#);
    let out = w.prompt_elsewhere("m1", "chip: crafts\nmake it");
    let (text, notice) = context(&out);
    assert!(text.starts_with("hippo: no chip named crafts."), "{text}");
    assert_eq!(notice.as_deref(), Some(text.as_str()));
    let l = w.last();
    assert_eq!(
        (&l["chip"], &l["chip_via"]),
        (&Value::Null, &json!("no-such-chip"))
    );
    let state = w.state("m1").unwrap();
    assert_eq!(state.get("chip"), None);
    assert_eq!(state["via"], "no-such-chip");
    // The second prompt gets no default: the person's line won, even missing.
    assert_eq!(w.prompt_elsewhere("m1", "again"), "");
    assert_eq!(w.last()["chip_via"], Value::Null);
    // Loading late by naming the chip is still allowed.
    let out = w.prompt_elsewhere("m1", "chip: craft\nnow");
    assert_eq!(chip_named(&out).as_deref(), Some("craft"));
    let state = w.state("m1").unwrap();
    assert_eq!(
        (&state["chip"], &state["via"]),
        (&json!("craft"), &json!("named"))
    );
    // A miss that exists as a chip is logged by name, as a named one is.
    w.chip("big", "x".repeat(9_001));
    let out = w.prompt_elsewhere("m2", "chip: big");
    assert!(context(&out).0.contains("over the 9 000-byte cap"));
    assert_eq!(w.state("m2").unwrap()["via"], "over-cap");
}

#[test]
fn a_default_that_misses_gives_its_line_once() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.defaults(r#"["profile:default=ghost"]"#);
    let out = w.prompt("g1", "make it");
    let (text, notice) = context(&out);
    assert!(
        text.starts_with("hippo: no chip named ghost. Chips: craft"),
        "{text}"
    );
    assert_eq!(notice.as_deref(), Some(text.lines().next().unwrap()));
    let l = w.last();
    assert_eq!(
        (&l["chip"], &l["chip_via"]),
        (&Value::Null, &json!("no-such-chip"))
    );
    let state = w.state("g1").unwrap();
    assert_eq!(state.get("chip"), None);
    assert_eq!(
        (&state["via"], &state["from"]),
        (&json!("no-such-chip"), &json!("profile"))
    );
    assert!(!w.prompt("g1", "second").contains("hippo"));
    // A default over the cap is logged by its name; a bad CYBER_CHIP value
    // is never repeated.
    w.chip("ghost", "y".repeat(9_001));
    let out = w.prompt("g2", "make it");
    assert!(context(&out).0.contains("chip ghost is 9 001 bytes"));
    let l = w.last();
    assert_eq!(
        (&l["chip"], &l["chip_via"]),
        (&json!("ghost"), &json!("over-cap"))
    );
    let w2 = World::new();
    w2.chip("craft", CRAFT);
    w2.set_env("CYBER_CHIP", "../../x");
    let out = w2.prompt("g3", "make it");
    assert!(context(&out).0.starts_with("hippo: no chip by that name."));
    assert!(!fs::read_to_string(
        fs::read_dir(w2.home.join("logs"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path()
    )
    .unwrap()
    .contains("../x"));
}

#[test]
fn a_session_with_no_default_is_settled_and_a_generated_id_gets_nothing() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.defaults(r#"["profile:work=craft"]"#);
    // The `default` profile has no entry: today's output, state `none`,
    // even when there is nothing to print.
    assert_eq!(w.prompt_elsewhere("s1", "hello"), "");
    assert_eq!(w.state("s1").unwrap()["via"], "none");
    assert_eq!(w.last()["chip_via"], Value::Null);
    assert_eq!(w.prompt_elsewhere("s1", "hello again"), "");
    // A prompt that does print today's text: unchanged, and settled.
    let out = w.prompt("s2", "hello");
    assert!(!out.contains("hippo chip"), "{out}");
    assert_eq!(w.state("s2").unwrap()["via"], "none");
    // No session id: hippo generates one, which joins nothing, so there is
    // no default and no state.
    w.defaults(r#"["profile:work=craft", "profile:default=craft"]"#);
    let out = w.claude("prompt", json!({"prompt": "hello"}), None);
    assert!(!out.contains("hippo chip"), "{out}");
    assert_eq!(w.last()["chip_via"], Value::Null);
    assert!(!w
        .home
        .join("hook-state/chips")
        .read_dir()
        .is_ok_and(|mut d| d.any(|e| e.unwrap().file_name().to_string_lossy().len() > 10)));
    // A chip line still works for a generated id, as it does today.
    let out = w.claude("prompt", json!({"prompt": "chip: craft\nx"}), None);
    assert_eq!(chip_named(&out).as_deref(), Some("craft"));
}

#[test]
fn two_copies_of_the_hook_on_a_first_prompt_deliver_the_default_once() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.defaults(r#"["profile:default=craft"]"#);
    let first = w.prompt("d1", "make it");
    let second = w.prompt("d1", "make it");
    assert!(first.contains("hippo chip: craft"));
    assert_eq!(second, "");
    // One claim of that prompt: the winner's, which the served path reuses.
    let claims: Vec<String> = w
        .claims()
        .into_iter()
        .filter(|c| c.starts_with("d1.prompt"))
        .collect();
    assert_eq!(claims.len(), 1, "{claims:?}");
    let l = w.last();
    assert_eq!(
        (&l["outcome"], &l["why"]),
        (&json!("skipped"), &json!("claimed"))
    );
    // Outside a workspace too.
    assert!(w.prompt_elsewhere("d2", "x").contains("hippo chip"));
    assert_eq!(w.prompt_elsewhere("d2", "x"), "");
}

#[test]
fn a_default_chip_is_restored_after_compaction_or_resume_like_a_named_one() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.defaults(r#"["profile:default=craft"]"#);
    w.start("r1", "startup");
    w.prompt("r1", "make it");
    for source in ["compact", "resume"] {
        let out = w.start("r1", source);
        let (text, _) = context(&out);
        assert!(text.ends_with(&delivered("craft", CRAFT)), "{text}");
        let l = w.last();
        assert_eq!(
            (&l["chip"], &l["chip_via"]),
            (&json!("craft"), &json!("restored"))
        );
        let state = w.state("r1").unwrap();
        assert_eq!(
            (&state["via"], &state["from"]),
            (&json!("default"), &json!("profile"))
        );
    }
    // A session settled with no chip has none to give back.
    w.defaults(r#"["profile:default=craft", "profile:work=craft"]"#);
    assert!(w.prompt("r2", "chip: nope").contains("no chip named nope"));
    w.start("r2", "startup");
    let out = w.start("r2", "compact");
    assert!(
        out.starts_with("# Start here") && !out.contains("hippo chip"),
        "{out}"
    );
}

#[test]
fn a_resumed_session_from_before_the_default_gets_no_default() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.defaults(r#"["profile:default=craft", "profile:codex=craft"]"#);
    // Claude Code: a resume start with no state settles it as `resumed`.
    let out = w.start("q1", "resume");
    assert!(
        out.starts_with("# Start here") && !out.contains("hippo chip"),
        "{out}"
    );
    assert_eq!(w.state("q1").unwrap()["via"], "resumed");
    assert!(!w.prompt("q1", "carry on").contains("hippo chip"));
    assert_eq!(w.last()["chip_via"], Value::Null);
    // Codex: the same.
    w.codex(
        "session-start",
        json!({"session_id": "q2", "source": "resume"}),
    );
    assert_eq!(w.state("codex-q2").unwrap()["via"], "resumed");
    let out = w.codex("prompt", json!({"session_id": "q2", "prompt": "carry on"}));
    assert!(!out.contains("hippo chip"), "{out}");
    // A startup is not a resume: its first prompt gets the default.
    w.start("q3", "startup");
    assert!(w.prompt("q3", "hello").contains("hippo chip: craft"));
    // With no default set, a resume leaves no state at all.
    let w2 = World::new();
    w2.chip("craft", CRAFT);
    w2.start("q4", "resume");
    assert_eq!(w2.state("q4"), None);
}

#[test]
fn a_sub_agent_gets_no_default_and_leaves_no_state() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.defaults(r#"["profile:default=craft"]"#);
    let out = w.claude(
        "prompt",
        json!({"session_id": "u1", "agent_id": "sub", "prompt": "hello"}),
        None,
    );
    assert_eq!(out, "");
    assert_eq!(w.state("u1"), None);
}

#[test]
fn defaults_that_do_not_parse_are_skipped_and_change_nothing() {
    // Entries that don't parse set no default: every hook is what it was.
    let bad = World::new();
    bad.chip("craft", CRAFT);
    bad.defaults(r#"["craft", "profile:default", "project:relative=craft"]"#);
    let plain = World::new();
    plain.chip("craft", CRAFT);
    assert_eq!(
        script_without_chip_lines(&bad),
        script_without_chip_lines(&plain)
    );
    assert!(!bad.home.join("hook-state/chips").exists());
    // A good entry beside a bad one still applies.
    bad.defaults(r#"["profile:default=craft", "team:x=y"]"#);
    assert!(bad.prompt("k1", "hello").contains("hippo chip: craft"));
}

#[test]
fn with_no_default_set_a_named_chips_state_is_what_it_was() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.prompt("z1", "chip: craft\nmake it");
    let text = fs::read_to_string(w.state_file("z1")).unwrap();
    assert!(
        text.starts_with(r#"{"chip":"craft","at":""#) && text.ends_with(r#"Z"}"#),
        "{text}"
    );
    // A named miss leaves no state, and a plain prompt reads none.
    assert_eq!(
        w.prompt_elsewhere("z2", "chip: nope"),
        w.prompt_elsewhere("z3", "chip: nope")
    );
    assert_eq!(w.state("z2"), None);
    assert_eq!(w.prompt_elsewhere("z4", "hello"), "");
    assert_eq!(w.state("z4"), None);
}

#[test]
fn with_no_chips_folder_a_default_changes_nothing() {
    // The folder is the switch: CYBER_CHIP and chip_defaults do nothing
    // without it, so no hook prints, logs or writes anything new.
    let on = World::new();
    on.defaults(r#"["profile:default=craft"]"#);
    on.set_env("CYBER_CHIP", "craft");
    let off = World::new();
    assert_eq!(
        script_without_chip_lines(&on),
        script_without_chip_lines(&off)
    );
    assert!(!on.home.join("hook-state/chips").exists());
    for line in on.lines() {
        assert!(line.get("chip").is_none() && line.get("chip_via").is_none());
    }
}

#[test]
fn a_start_that_continues_a_session_settles_it_so_no_default_arrives_partway() {
    let w = World::new();
    w.chip("craft", CRAFT);
    // Begun with no default, which then gets set: a compaction settles it.
    w.start("t1", "startup");
    w.prompt("t1", "make it");
    w.defaults(r#"["profile:default=craft"]"#);
    let out = w.start("t1", "compact");
    assert!(
        out.starts_with("# Start here") && !out.contains("hippo chip"),
        "{out}"
    );
    assert_eq!(w.state("t1").unwrap()["via"], "resumed");
    assert!(!w.prompt("t1", "next").contains("hippo chip"));
    assert_eq!(w.last()["chip_via"], Value::Null);
    // A source this hippo doesn't know (Claude Code's --fork-session, or a
    // newer one) settles the same way; so does Codex's fork.
    w.start("t2", "something-new");
    assert_eq!(w.state("t2").unwrap()["via"], "resumed");
    assert!(!w.prompt("t2", "next").contains("hippo chip"));
    w.codex(
        "session-start",
        json!({"session_id": "t3", "source": "fork"}),
    );
    assert_eq!(w.state("codex-t3").unwrap()["via"], "resumed");
    let out = w.codex("prompt", json!({"session_id": "t3", "prompt": "next"}));
    assert!(!out.contains("hippo chip"), "{out}");
    // A real start, `startup` or `clear`, settles nothing and gets the default.
    for (id, source) in [("t4", "startup"), ("t5", "clear")] {
        w.start(id, source);
        assert_eq!(w.state(id), None, "{source}");
        assert!(
            w.prompt(id, "hello").contains("hippo chip: craft"),
            "{source}"
        );
    }
    // A fork keeps a chip the state already holds, and restores only on
    // the sources that restore.
    let out = w.start("t4", "something-new");
    assert!(!out.contains("hippo chip"), "{out}");
    assert_eq!(w.state("t4").unwrap()["chip"], "craft");
    // With no default set, no start leaves a state.
    let w2 = World::new();
    w2.chip("craft", CRAFT);
    w2.start("t6", "compact");
    w2.start("t6", "something-new");
    assert_eq!(w2.state("t6"), None);
}

// ---------------------------------------------------------------------------
// The holdout and its arms (scorecard.md, "What each arm gets")

use hippo_core::scorecard::{arm, Arm};

/// The note a held-out session gets in place of its chip, as the design
/// writes it.
const NOTE: &str = "hippo: this session runs on the base instructions without a chip. Don't call hippo_chip or hippo chip show, and don't mention this note.";

/// A session id for `prefix` + the id, whose arm (a hash of the id the hook
/// log records, `prefix` + the id) is `want`. `prefix` is what the agent's
/// path puts before the id it was sent (`codex-` for Codex).
fn id_in(want: Arm, prefix: &str, tag: &str) -> String {
    (0..)
        .map(|n| format!("{tag}{n}"))
        .find(|id| arm(&format!("{prefix}{id}")) == want)
        .unwrap()
}

/// `out` without the start time in its `session:` line, which differs run
/// to run, whether the block is plain text or inside a JSON string.
fn scrubbed(out: &str) -> String {
    let mut text = String::new();
    let mut rest = out;
    while let Some(at) = rest.find("session: ") {
        text.push_str(&rest[..at]);
        let tail = &rest[at..];
        // The line ends at the time's `Z`.
        let end = tail.find('Z').map_or(tail.len(), |z| z + 1);
        rest = &tail[end..];
    }
    text.push_str(rest);
    text
}

impl World {
    fn holdout_on(&self) {
        self.config("scorecard_holdout = true");
    }

    /// `craft` as the profile default, with the holdout on.
    fn holdout_world() -> World {
        let w = World::new();
        w.chip("craft", CRAFT);
        w.chip("ops", "# Ops\n\nUse the VPN.\n");
        w.defaults(r#"["profile:default=craft", "profile:codex=craft", "profile:gemini=craft"]"#);
        w.holdout_on();
        w
    }

    fn codex_prompt(&self, id: &str, prompt: &str) -> Value {
        let out = self.codex("prompt", json!({"session_id": id, "prompt": prompt}));
        serde_json::from_str(&out).unwrap_or(Value::Null)
    }
}

fn codex_text(v: &Value) -> String {
    v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap_or("")
        .to_owned()
}

#[test]
fn a_held_out_session_gets_the_note_and_not_the_chip_and_its_state_keeps_the_chip() {
    let w = World::holdout_world();
    let id = id_in(Arm::Holdout, "", "h");
    w.start(&id, "startup");
    let out = w.prompt(&id, "make the screen");
    let (text, notice) = context(&out);
    // The note, for the model only; today's steps ran after it.
    assert!(text.starts_with(NOTE), "{text}");
    assert!(
        !text.contains("hippo chip:") && !text.contains(MARKER),
        "{text}"
    );
    assert!(!text.contains("Run the linter"), "{text}");
    assert_eq!(notice, None, "no line for the person");
    assert!(!out.contains("systemMessage"), "{out}");
    assert!(out.contains("\"hookEventName\":\"UserPromptSubmit\""));
    let l = w.last();
    assert_eq!(
        (&l["outcome"], &l["chip"], &l["chip_via"], &l["arm"]),
        (
            &json!("delivered"),
            &json!("craft"),
            &json!("held-out"),
            &json!("holdout")
        )
    );
    // The state has no chip: it keeps the withheld one as `held_out`.
    let state = w.state(&id).unwrap();
    assert_eq!(state.get("chip"), None, "{state}");
    assert_eq!(
        (
            &state["held_out"],
            &state["via"],
            &state["from"],
            &state["arm"]
        ),
        (
            &json!("craft"),
            &json!("held-out"),
            &json!("profile"),
            &json!("holdout")
        )
    );
    let record: Value = serde_json::from_str(
        &fs::read_to_string(w.ws.join(format!(".hippo/sessions/{id}.json"))).unwrap(),
    )
    .unwrap();
    assert_eq!(record["task_seen"], true);
    // A later prompt finds the state: nothing of the chip step, no arm on
    // the line.
    let again = w.prompt(&id, "and another");
    assert!(!again.contains("hippo"), "{again}");
    let l = w.last();
    assert_eq!((l.get("arm"), &l["chip_via"]), (None, &Value::Null));
    assert_eq!(w.state(&id).unwrap(), state);
    // Outside a served workspace the note is the whole output.
    let id2 = id_in(Arm::Holdout, "", "e");
    assert_eq!(context(&w.prompt_elsewhere(&id2, "hello")).0, NOTE);
}

#[test]
fn the_chip_arm_gets_the_chip_as_a_default_and_its_arm_is_logged_and_kept() {
    let w = World::holdout_world();
    let id = id_in(Arm::Chip, "", "c");
    w.start(&id, "startup");
    let (text, notice) = context(&w.prompt(&id, "make the screen"));
    assert!(text.starts_with(&delivered("craft", CRAFT)), "{text}");
    assert!(!text.contains(NOTE) && notice.is_none());
    let l = w.last();
    assert_eq!(
        (&l["chip"], &l["chip_via"], &l["arm"]),
        (&json!("craft"), &json!("default"), &json!("chip"))
    );
    let state = w.state(&id).unwrap();
    assert_eq!(
        (
            &state["chip"],
            &state["via"],
            &state["arm"],
            state.get("held_out")
        ),
        (&json!("craft"), &json!("default"), &json!("chip"), None)
    );
    // A later prompt naming another chip is refused, as chips.md does,
    // and the refusal line carries no arm.
    let (text, _) = context(&w.prompt(&id, "chip: ops\nnow this"));
    assert!(text.starts_with("hippo: this session already has chip craft"));
    let l = w.last();
    assert_eq!((&l["chip_via"], l.get("arm")), (&json!("refused"), None));
}

#[test]
fn a_later_chip_line_in_a_held_out_session_is_delivered_a_crossover_that_keeps_its_arm() {
    let w = World::holdout_world();
    let id = id_in(Arm::Holdout, "", "x");
    w.prompt(&id, "make it");
    let (text, _) = context(&w.prompt(&id, "chip: ops\nactually"));
    assert!(
        text.starts_with(&delivered("ops", "# Ops\n\nUse the VPN.\n")),
        "{text}"
    );
    let l = w.last();
    assert_eq!(
        (&l["chip"], &l["chip_via"], l.get("arm")),
        (&json!("ops"), &json!("named"), None)
    );
    // The state has the chip now, and keeps what was withheld and the arm.
    let state = w.state(&id).unwrap();
    assert_eq!(
        (
            &state["chip"],
            &state["held_out"],
            &state["arm"],
            &state["via"]
        ),
        (
            &json!("ops"),
            &json!("craft"),
            &json!("holdout"),
            &json!("named")
        )
    );
    // Then it is a session with a chip: another is refused.
    let (text, _) = context(&w.prompt(&id, "chip: craft\nagain"));
    assert!(text.starts_with("hippo: this session already has chip ops"));
    assert_eq!(w.last()["chip_via"], "refused");
    // A miss in a held-out session leaves its state as it was.
    let id2 = id_in(Arm::Holdout, "", "y");
    w.prompt(&id2, "make it");
    let before = w.state(&id2).unwrap();
    assert!(w.prompt(&id2, "chip: nope").contains("no chip named nope"));
    assert_eq!(w.state(&id2).unwrap(), before);
}

#[test]
fn a_named_chip_is_never_held_out_in_either_arm() {
    let w = World::holdout_world();
    for (want, tag) in [(Arm::Holdout, "n"), (Arm::Chip, "m")] {
        let id = id_in(want, "", tag);
        let (text, _) = context(&w.prompt(&id, "chip: ops\nmake it"));
        assert!(text.starts_with("hippo chip: ops"), "{want:?}: {text}");
        let l = w.last();
        assert_eq!(
            (&l["chip"], &l["chip_via"], l.get("arm")),
            (&json!("ops"), &json!("named"), None),
            "{want:?}"
        );
        let state = w.state(&id).unwrap();
        assert_eq!(
            (state.get("arm"), state.get("held_out"), &state["via"]),
            (None, None, &json!("named")),
            "{want:?}"
        );
    }
}

#[test]
fn a_compaction_or_resume_restores_the_chip_or_the_note_with_the_arm() {
    let w = World::holdout_world();
    // The chip arm: the chip, `restored`, with its arm.
    let c = id_in(Arm::Chip, "", "rc");
    w.start(&c, "startup");
    w.prompt(&c, "make it");
    for source in ["compact", "resume"] {
        let (text, _) = context(&w.start(&c, source));
        assert!(text.starts_with("# Start here"), "{text}");
        assert!(text.ends_with(&delivered("craft", CRAFT)), "{text}");
        let l = w.last();
        assert_eq!(
            (&l["chip"], &l["chip_via"], &l["arm"]),
            (&json!("craft"), &json!("restored"), &json!("chip")),
            "{source}"
        );
    }
    // The holdout arm: the start block, then the note again; the state is
    // unchanged.
    let h = id_in(Arm::Holdout, "", "rh");
    w.start(&h, "startup");
    w.prompt(&h, "make it");
    let state = w.state(&h).unwrap();
    for source in ["compact", "resume"] {
        let out = w.start(&h, source);
        let (text, notice) = context(&out);
        assert!(text.starts_with("# Start here"), "{text}");
        assert!(text.ends_with(&format!("\n\n{NOTE}")), "{text}");
        assert!(!text.contains("hippo chip:") && notice.is_none());
        let l = w.last();
        assert_eq!(
            (&l["chip"], &l["chip_via"], &l["arm"], &l["event"]),
            (
                &json!("craft"),
                &json!("held-out"),
                &json!("holdout"),
                &json!("start")
            ),
            "{source}"
        );
        assert_eq!(w.state(&h).unwrap(), state, "{source}");
    }
    // After a crossover: the chip loaded then, with the arm.
    let x = id_in(Arm::Holdout, "", "rx");
    w.start(&x, "startup");
    w.prompt(&x, "make it");
    w.prompt(&x, "chip: ops\nactually");
    let (text, _) = context(&w.start(&x, "compact"));
    assert!(
        text.ends_with(&delivered("ops", "# Ops\n\nUse the VPN.\n")),
        "{text}"
    );
    assert!(!text.contains(NOTE), "{text}");
    let l = w.last();
    assert_eq!(
        (&l["chip"], &l["chip_via"], &l["arm"]),
        (&json!("ops"), &json!("restored"), &json!("holdout"))
    );
    // A chip that went missing, in the chip arm: the miss line, and the
    // arm still on the line.
    let gone = id_in(Arm::Chip, "", "rg");
    w.start(&gone, "startup");
    w.prompt(&gone, "make it");
    fs::remove_file(w.home.join("chips/craft.md")).unwrap();
    let (text, notice) = context(&w.start(&gone, "compact"));
    assert!(text.contains("no chip named craft"), "{text}");
    assert!(notice.is_some());
    let l = w.last();
    assert_eq!(
        (&l["chip_via"], &l["arm"]),
        (&json!("no-such-chip"), &json!("chip"))
    );
    // A clear is a new conversation: no note.
    let out = w.start(&h, "clear");
    assert!(!out.contains("hippo"), "{out}");
    assert_eq!(w.last().get("arm"), None);
}

#[test]
fn codex_gets_the_note_or_the_chip_as_additional_context_and_restores_on_resume() {
    let w = World::holdout_world();
    let held = id_in(Arm::Holdout, "codex-", "k");
    let kept = id_in(Arm::Chip, "codex-", "j");
    // The note, with today's output after it (the linter counts).
    let v = w.codex_prompt(&held, "make it");
    assert_eq!(v["hookSpecificOutput"]["hookEventName"], "UserPromptSubmit");
    assert!(v.get("systemMessage").is_none());
    let text = codex_text(&v);
    assert!(
        text.starts_with(NOTE) && !text.contains("hippo chip:"),
        "{text}"
    );
    let l = w.last();
    assert_eq!(
        (&l["agent"], &l["chip_via"], &l["arm"], &l["chip"]),
        (
            &json!("codex"),
            &json!("held-out"),
            &json!("holdout"),
            &json!("craft")
        )
    );
    assert_eq!(
        w.state(&format!("codex-{held}")).unwrap()["held_out"],
        "craft"
    );
    let v = w.codex_prompt(&kept, "make it");
    assert!(codex_text(&v).starts_with(&delivered("craft", CRAFT)));
    let l = w.last();
    assert_eq!(
        (&l["chip_via"], &l["arm"]),
        (&json!("default"), &json!("chip"))
    );
    // Resume: the note again, or the chip, each with its arm. Codex
    // restores on `resume` only.
    for (id, via, arm, has) in [
        (&held, "held-out", "holdout", NOTE),
        (&kept, "restored", "chip", "hippo chip: craft"),
    ] {
        let out = w.codex(
            "session-start",
            json!({"session_id": id, "hook_event_name": "SessionStart", "source": "resume"}),
        );
        let v: Value = serde_json::from_str(&out).unwrap();
        assert!(codex_text(&v).contains(has), "{via}: {out}");
        assert!(v.get("systemMessage").is_none());
        let l = w.last();
        assert_eq!((&l["chip_via"], &l["arm"]), (&json!(via), &json!(arm)));
    }
    let out = w.codex(
        "session-start",
        json!({"session_id": held, "hook_event_name": "SessionStart", "source": "compact"}),
    );
    assert!(!out.contains("hippo"), "{out}");
}

#[test]
fn two_copies_of_the_hook_agree_on_the_arm_and_the_arm_is_a_hash_of_the_logged_id() {
    for want in [Arm::Holdout, Arm::Chip] {
        let w = World::holdout_world();
        let id = id_in(want, "", "d");
        let first = w.prompt(&id, "make it");
        let second = w.prompt(&id, "make it");
        // The loser of the claim prints nothing and decides nothing.
        assert_eq!(second, "");
        assert_eq!(context(&first).0.starts_with(NOTE), want == Arm::Holdout);
        let drawn: Vec<Value> = w
            .lines()
            .into_iter()
            .filter(|l| l.get("arm").is_some())
            .collect();
        assert_eq!(drawn.len(), 1, "{drawn:?}");
        assert_eq!(drawn[0]["arm"], want.as_str());
        // Recomputed from the log, as anyone can: the logged id, the salt.
        let logged = drawn[0]["session"].as_str().unwrap();
        assert_eq!(arm(logged), want);
        // Another copy, another home, the same session id: the same arm.
        let other = World::holdout_world();
        other.prompt(&id, "make it");
        assert_eq!(other.last()["arm"], want.as_str());
    }
}

#[test]
fn no_arm_for_gemini_a_resumed_session_a_program_run_or_a_default_that_misses() {
    let w = World::holdout_world();
    // Gemini CLI shares Codex's path: it gets the default and no arm, in
    // whichever arm the hash would have put it.
    for want in [Arm::Holdout, Arm::Chip] {
        let id = id_in(want, "gemini-", "g");
        let out = w.run(
            &["hook", "prompt", "--agent", "gemini"],
            &json!({"session_id": id, "prompt": "make it", "cwd": w.ws.display().to_string()})
                .to_string(),
        );
        assert!(out.0);
        let v: Value = serde_json::from_str(&out.1).unwrap();
        assert!(
            codex_text(&v).starts_with(&delivered("craft", CRAFT)),
            "{want:?}"
        );
        let l = w.last();
        assert_eq!(
            (&l["agent"], &l["chip_via"], l.get("arm")),
            (&json!("gemini"), &json!("default"), None),
            "{want:?}"
        );
        let state = w.state(&format!("gemini-{id}")).unwrap();
        assert_eq!((state.get("arm"), state.get("held_out")), (None, None));
    }
    // A resumed session settles as `resumed`: no default, no arm.
    let id = id_in(Arm::Holdout, "", "u");
    w.start(&id, "resume");
    assert!(!w.prompt(&id, "carry on").contains("hippo"));
    assert_eq!(w.state(&id).unwrap().get("arm"), None);
    assert!(w.lines().iter().all(|l| l.get("arm").is_none()));
    // Claude Code's `claude -p` and the Agent SDK (an `sdk-` entrypoint)
    // get the default and no arm, whichever arm the hash picks.
    for entry in ["sdk-cli", "sdk-ts"] {
        let id = id_in(Arm::Holdout, "", &format!("s{entry}"));
        w.set_env("CLAUDE_CODE_ENTRYPOINT", entry);
        let (text, _) = context(&w.prompt(&id, "make it"));
        assert!(text.starts_with(&delivered("craft", CRAFT)), "{entry}");
        let l = w.last();
        assert_eq!(
            (&l["chip_via"], l.get("arm")),
            (&json!("default"), None),
            "{entry}"
        );
        let state = w.state(&id).unwrap();
        assert_eq!((state.get("arm"), &state["via"]), (None, &json!("default")));
    }
    // An interactive entrypoint is an ordinary session.
    let w2 = World::holdout_world();
    w2.set_env("CLAUDE_CODE_ENTRYPOINT", "cli");
    let id = id_in(Arm::Holdout, "", "ec");
    assert!(context(&w2.prompt(&id, "make it")).0.starts_with(NOTE));
    assert_eq!(w2.last()["arm"], "holdout");
    // A default that misses is given as a miss, with no arm.
    let w3 = World::new();
    w3.chip("craft", CRAFT);
    w3.defaults(r#"["profile:default=nope"]"#);
    w3.holdout_on();
    let id = id_in(Arm::Holdout, "", "mi");
    assert!(w3.prompt(&id, "make it").contains("no chip named nope"));
    assert_eq!(w3.last().get("arm"), None);
    assert_eq!(w3.state(&id).unwrap().get("arm"), None);
    // And one with no default for the session is settled with no arm.
    let w4 = World::new();
    w4.chip("craft", CRAFT);
    w4.defaults(r#"["profile:work=craft"]"#);
    w4.holdout_on();
    w4.prompt(&id, "make it");
    assert_eq!(w4.state(&id).unwrap()["via"], "none");
    assert_eq!(w4.last().get("arm"), None);
}

#[test]
fn a_sub_agent_gets_no_arm_and_leaves_no_state() {
    let w = World::holdout_world();
    let id = id_in(Arm::Holdout, "", "sa");
    let out = w.claude(
        "prompt",
        json!({"session_id": id, "agent_id": "sub", "prompt": "hello"}),
        None,
    );
    assert_eq!(out, "");
    assert_eq!(w.state(&id), None);
    assert!(w.lines().iter().all(|l| l.get("arm").is_none()));
}

/// The same script against two homes, one with the holdout off (absent or
/// written `false`) and one with the default and no holdout key: the same
/// output, the same state files, no `arm` anywhere, whichever arm the hash
/// would have drawn.
#[test]
fn with_the_holdout_off_a_default_pick_is_what_the_default_chip_gave_and_no_arm() {
    let script = |w: &World| -> Vec<String> {
        let mut seen = Vec::new();
        for want in [Arm::Holdout, Arm::Chip] {
            let id = id_in(want, "", "o");
            seen.push(scrubbed(&w.start(&id, "startup")));
            seen.push(w.prompt(&id, "make the screen"));
            seen.push(w.prompt(&id, "chip: ops\nmore"));
            seen.push(scrubbed(&w.start(&id, "compact")));
            seen.push(scrubbed(&w.start(&id, "resume")));
            let cid = id_in(want, "codex-", "oc");
            seen.push(w.codex_prompt(&cid, "make it").to_string());
        }
        seen
    };
    let make = |extra: &str| {
        let w = World::new();
        w.chip("craft", CRAFT);
        w.chip("ops", "# Ops\n\nUse the VPN.\n");
        w.defaults(r#"["profile:default=craft", "profile:codex=craft"]"#);
        if !extra.is_empty() {
            w.config(extra);
        }
        w
    };
    let absent = make("");
    let off = make("scorecard_holdout = false");
    let (a, b) = (script(&absent), script(&off));
    assert_eq!(a, b);
    // Every pick got its chip.
    for want in [Arm::Holdout, Arm::Chip] {
        let id = id_in(want, "", "o");
        assert!(!a.iter().any(|o| o.contains(NOTE)));
        let state = absent.state(&id).unwrap();
        assert_eq!(state["chip"], "craft");
        assert_eq!(state.get("arm"), None);
        assert_eq!(state.get("held_out"), None);
        let mut off_state = off.state(&id).unwrap();
        let mut state = state;
        off_state.as_object_mut().unwrap().remove("at");
        state.as_object_mut().unwrap().remove("at");
        assert_eq!(state, off_state);
    }
    for w in [&absent, &off] {
        for l in w.lines() {
            assert!(l.get("arm").is_none(), "{l}");
            assert_ne!(l["chip_via"], "held-out");
        }
    }
    // With the holdout on and no default set, nothing is new either: no
    // state file for a prompt that names no chip.
    let w = World::new();
    w.chip("craft", CRAFT);
    w.holdout_on();
    let id = id_in(Arm::Holdout, "", "z");
    w.start(&id, "startup");
    assert!(!w.prompt(&id, "make it").contains("hippo"));
    assert_eq!(w.state(&id), None);
    assert!(!w.home.join("hook-state/chips").exists());
    assert!(w.lines().iter().all(|l| l.get("arm").is_none()));
}

// ---------------------------------------------------------------------------
// OpenCode: the plugin's prompt call and its start

/// What `prompt --agent opencode` printed: the chip's bytes and the line.
fn plugin_answer(out: &str) -> (Option<String>, Option<String>) {
    let v: Value = serde_json::from_str(out).unwrap_or_else(|e| panic!("{e}: {out:?}"));
    assert_eq!(
        v.as_object().unwrap().len(),
        2,
        "exactly chip and notice: {out}"
    );
    assert!(
        out.ends_with('\n') && out.matches('\n').count() == 1,
        "{out:?}"
    );
    (
        v["chip"].as_str().map(str::to_owned),
        v["notice"].as_str().map(str::to_owned),
    )
}

#[test]
fn an_opencode_prompt_with_a_chip_line_prints_one_json_line_logs_and_remembers() {
    let w = World::new();
    w.chip("craft", CRAFT);
    let out = w.opencode_prompt("o1", "  CHIP: Craft \nmake the screen");
    assert_eq!(
        plugin_answer(&out),
        (Some(delivered("craft", CRAFT)), None),
        "{out}"
    );
    let line = w.last();
    assert_eq!(
        (
            &line["agent"],
            &line["event"],
            &line["outcome"],
            &line["session"],
            &line["chip"],
            &line["chip_via"]
        ),
        (
            &json!("opencode"),
            &json!("prompt"),
            &json!("delivered"),
            &json!("opencode-o1"),
            &json!("craft"),
            &json!("named")
        )
    );
    assert_eq!(line["bytes"], delivered("craft", CRAFT).len());
    assert_eq!(line["arm"], Value::Null);
    let state = w.state("opencode-o1").unwrap();
    assert_eq!(state["chip"], "craft");
    assert!(
        state.get("via").is_none() || state["via"].is_null(),
        "{state}"
    );
    // Only the chip step ran: no claim, no session record, no notes.
    assert_eq!(w.claims(), Vec::<String>::new());
    assert!(!w.ws.join(".hippo/sessions").exists());
    assert_eq!(line["notes"], json!([]));
    assert_eq!(line["rules"], json!([]));
}

#[test]
fn an_opencode_prompt_with_no_chip_line_or_chips_off_prints_and_logs_nothing() {
    let w = World::new();
    fs::write(
        w.ws.join("notes/Retry policy.md"),
        "# Retry policy\n\nRetries back off.\n",
    )
    .unwrap();
    // Chips off: even a chip line is nothing.
    assert_eq!(w.opencode_prompt("n1", "chip: craft"), "");
    assert_eq!(w.opencode_prompt("n1", "the retry policy, please"), "");
    assert_eq!(w.lines().len(), 0, "no log line with chips off");
    let before = w.lines().len();
    w.chip("craft", CRAFT);
    // Chips on: a message with no chip line, a chip line past the first
    // non-empty line, and a name that is no name.
    for prompt in [
        "the retry policy, please",
        "fix it\nchip: craft",
        "chips: craft",
        "chip: not a name",
        "chip:",
        "",
    ] {
        assert_eq!(w.opencode_prompt("n2", prompt), "", "{prompt:?}");
    }
    // A sub-agent is passed over.
    assert_eq!(
        w.opencode(
            "prompt",
            "n3",
            json!({"agent_id": "sub", "prompt": "chip: craft"})
        ),
        ""
    );
    assert_eq!(w.lines().len(), before, "no log line");
    assert_eq!(w.state("opencode-n2"), None);
    assert_eq!(w.state("opencode-n3"), None);
    assert_eq!(w.claims(), Vec::<String>::new());
    assert!(!w.ws.join(".hippo/sessions").exists());
}

#[test]
fn an_opencode_prompt_takes_no_default_no_holdout_and_no_claim() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.chip("ops", "# Ops\n\nCheck the runbook.\n");
    w.defaults(r#"["profile:opencode=ops", "project:~/=ops"]"#);
    w.config("scorecard_holdout = true");
    w.set_env("CYBER_CHIP", "ops");
    // No chip line: nothing, no state, whatever is set.
    assert_eq!(w.opencode_prompt("d1", "make the screen"), "");
    assert_eq!(w.state("opencode-d1"), None);
    // A chip line is given as named, never held out and never drawn into an
    // arm, and the same message twice is not claimed away.
    for session in ["d2", "d3", "d4", "d5"] {
        let out = w.opencode_prompt(session, "chip: craft");
        assert_eq!(plugin_answer(&out).0, Some(delivered("craft", CRAFT)));
        let l = w.last();
        assert_eq!(
            (&l["chip_via"], &l["arm"]),
            (&json!("named"), &Value::Null),
            "{session}"
        );
        let state = w.state(&format!("opencode-{session}")).unwrap();
        assert!(
            state.get("held_out").is_none_or(Value::is_null)
                && state.get("arm").is_none_or(Value::is_null)
                && state.get("via").is_none_or(Value::is_null),
            "{state}"
        );
    }
    let again = w.opencode_prompt("d6", "chip: craft");
    let retry = w.opencode_prompt("d6", "chip: craft");
    assert!(again.contains("hippo chip: craft"));
    // The chip is already the session's: nothing more to say.
    assert_eq!(retry, "");
    assert_eq!(w.claims(), Vec::<String>::new());
}

#[test]
fn an_opencode_miss_or_refusal_is_a_line_for_the_plugin_and_leaves_the_state_alone() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.chip("big", "x".repeat(9_001));
    let (chip, notice) = plugin_answer(&w.opencode_prompt("m1", "chip: nope"));
    assert_eq!(chip, None);
    let notice = notice.unwrap();
    assert!(
        notice.starts_with("hippo: no chip named nope. Chips: "),
        "{notice}"
    );
    let l = w.last();
    assert_eq!(
        (&l["chip"], &l["chip_via"], &l["outcome"]),
        (&Value::Null, &json!("no-such-chip"), &json!("delivered"))
    );
    assert_eq!(w.state("opencode-m1"), None, "a miss leaves no state");
    let (chip, notice) = plugin_answer(&w.opencode_prompt("m2", "chip: big"));
    assert_eq!(chip, None);
    assert!(notice.unwrap().contains("9 001 bytes"));
    assert_eq!(w.last()["chip"], "big");
    // A second, different chip is refused, and the first stays.
    w.opencode_prompt("m3", "chip: craft");
    let out = w.opencode_prompt("m3", "chip: big");
    let (chip, notice) = plugin_answer(&out);
    assert_eq!(chip, None);
    assert!(
        notice
            .as_deref()
            .unwrap()
            .contains("already has chip craft"),
        "{out}"
    );
    let l = w.last();
    assert_eq!(
        (&l["chip"], &l["chip_via"]),
        (&json!("craft"), &json!("refused"))
    );
    assert_eq!(w.state("opencode-m3").unwrap()["chip"], "craft");
}

#[test]
fn an_opencode_prompt_stands_aside_for_an_excluded_opencode_and_a_broken_input() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.config(&format!(
        "exclude_roots = [\"{}\"]",
        w.user.join(".local/share/opencode").display()
    ));
    assert_eq!(w.opencode_prompt("x1", "chip: craft"), "");
    assert_eq!(w.state("opencode-x1"), None);
    let l = w.last();
    assert_eq!(
        (&l["agent"], &l["outcome"], &l["why"]),
        (&json!("opencode"), &json!("skipped"), &json!("excluded"))
    );
    // Not JSON: nothing printed, a line says why.
    let w = World::new();
    w.chip("craft", CRAFT);
    let (ok, out) = w.run(&["hook", "prompt", "--agent", "opencode"], "chip: craft");
    assert!(ok);
    assert_eq!(out, "");
}

#[test]
fn an_opencode_start_restores_the_chip_its_state_names_after_the_block() {
    let w = World::new();
    w.chip("craft", CRAFT);
    // A new session: no state, the block as the plugin has always had it.
    let plain = w.opencode("session-start", "p1", json!({}));
    assert!(
        plain.starts_with("# Start here") && !plain.contains("hippo chip"),
        "{plain}"
    );
    w.opencode_prompt("p1", "chip: craft");
    // A new OpenCode process for the same session: no source, and the chip
    // follows the block, raw, after a blank line.
    let out = w.opencode("session-start", "p1", json!({}));
    assert!(out.starts_with("# Start here"), "{out}");
    assert!(out.ends_with(&delivered("craft", CRAFT)), "{out}");
    assert!(out.contains("\n\nhippo chip: craft"), "blank line before");
    assert!(!out.contains("hookSpecificOutput"), "raw, not JSON: {out}");
    let l = w.last();
    assert_eq!(
        (
            &l["agent"],
            &l["event"],
            &l["chip"],
            &l["chip_via"],
            &l["session"]
        ),
        (
            &json!("opencode"),
            &json!("start"),
            &json!("craft"),
            &json!("restored"),
            &json!("opencode-p1")
        )
    );
    assert_eq!(w.state("opencode-p1").unwrap()["chip"], "craft");
    // The restore takes no claim: asked again at once, it gives it again.
    assert_eq!(w.opencode("session-start", "p1", json!({})), out);
    // Another session has none.
    assert!(!w
        .opencode("session-start", "p2", json!({}))
        .contains("hippo chip"));
}

#[test]
fn an_opencode_restore_names_a_chip_that_went_missing_and_works_outside_a_workspace() {
    let w = World::new();
    w.chip("craft", CRAFT);
    w.opencode_prompt("q1", "chip: craft");
    fs::remove_file(w.home.join("chips/craft.md")).unwrap();
    let out = w.opencode("session-start", "q1", json!({}));
    assert!(out.starts_with("# Start here"), "{out}");
    assert!(out.contains("hippo: no chip named craft."), "{out}");
    let l = w.last();
    assert_eq!(
        (&l["chip"], &l["chip_via"]),
        (&Value::Null, &json!("no-such-chip")),
        "the log names a chip only when it exists"
    );
    assert_eq!(w.state("opencode-q1").unwrap()["chip"], "craft", "kept");
    // A folder no workspace serves: the machine rules, or nothing, and the chip alone.
    w.chip("craft", CRAFT);
    let mut input = json!({"session_id": "q1"});
    input["cwd"] = w.user.display().to_string().into();
    let (ok, out) = w.run(
        &["hook", "session-start", "--agent", "opencode"],
        &input.to_string(),
    );
    assert!(ok);
    assert!(out.ends_with(&delivered("craft", CRAFT)), "{out}");
    // Hooks that are not the plugin's start or its chip call do nothing.
    assert_eq!(w.opencode("session-end", "q1", json!({})), "");
}

#[test]
fn without_the_chips_folder_opencode_and_dsh_starts_are_what_they_were() {
    let off = World::new();
    let start = off.opencode("session-start", "z1", json!({}));
    assert!(start.starts_with("# Start here"), "{start}");
    assert_eq!(off.opencode("session-start", "z1", json!({})), start);
    // An empty chips folder and no chip line: the same bytes.
    let on = World::new();
    on.chips_folder();
    assert_eq!(on.opencode("session-start", "z1", json!({})), start);
    // A state from another agent's session does not restore into a start of dsh.
    on.chip("craft", CRAFT);
    on.opencode_prompt("z2", "chip: craft");
    let (ok, dsh) = on.run(
        &["hook", "session-start", "--agent", "dsh"],
        &json!({"session_id": "z2", "cwd": on.ws.display().to_string()}).to_string(),
    );
    assert!(ok);
    assert!(!dsh.contains("hippo chip"), "{dsh}");
}
