use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use super::state;
use super::tests::Env;
use super::*;
use crate::config::Config;
use crate::context;
use crate::error::Error;
use crate::hooks::{AgentDirs, RowAgent};
use crate::lessons;

struct World {
    env: Env,
    dirs: AgentDirs,
}

impl World {
    fn new() -> World {
        let env = Env::new();
        env.corrected("", "d1", 1, "no, use pnpm here, never npm");
        env.corrected("", "d2", 2, "no, use pnpm here, never npm");
        env.corrected("-work", "d3", 3, "no, use pnpm here, never npm");
        fs::create_dir_all(env.user.join(".codex")).unwrap();
        let dirs = AgentDirs {
            user_home: Some(env.user.clone()),
            claude_config_dir: None,
            codex_home: Some(env.user.join(".codex")),
        };
        World { env, dirs }
    }

    fn cfg(&self) -> &Config {
        &self.env.cfg
    }

    fn home(&self) -> &Path {
        &self.env.home
    }

    fn user(&self) -> &Path {
        &self.env.user
    }

    fn claude(&self, name: &str) -> PathBuf {
        self.user().join(format!(".claude{name}"))
    }

    fn codex_file(&self) -> PathBuf {
        self.user().join(".codex/hooks.json")
    }

    fn listing(&self) -> Listing {
        self.env.listing()
    }

    fn with_codex(&self, sessions: u64) -> Listing {
        let mut listing = self.listing();
        listing.agents.push(Agent {
            tool: "codex",
            sessions,
            bytes: 10,
            newest: None,
            oldest: None,
            dirs: Vec::new(),
        });
        listing
    }

    fn with_every_agent(&self) -> Listing {
        let mut listing = self.with_codex(1);
        for tool in ["cursor", "gemini"] {
            listing.agents.push(Agent {
                tool,
                sessions: 1,
                bytes: 10,
                newest: None,
                oldest: None,
                dirs: Vec::new(),
            });
        }
        listing
    }

    fn exclude_work(&mut self) {
        let work = self.claude("-work").join("projects");
        self.env.cfg.exclude_roots = vec![work.to_string_lossy().into_owned()];
    }

    fn state(&self) -> serde_json::Value {
        let mut state: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(path(self.home())).unwrap()).unwrap();
        state.as_object_mut().unwrap().remove("hooked");
        state
    }
}

fn tree(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let Ok(entries) = fs::read_dir(root) else {
        return out;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            out.extend(tree(&p));
        } else {
            out.insert(p.clone(), fs::read(&p).unwrap());
        }
    }
    out
}

fn installed(file: &Path) -> bool {
    fs::read_to_string(file).is_ok_and(|t| t.contains("session-start"))
}

#[test]
fn the_plan_lists_each_agents_profiles_and_files_and_marks_the_most_used() {
    let w = World::new();
    let listing = w.with_codex(1);
    let plan = hook_plan(w.cfg(), &w.dirs, &listing).unwrap();
    let agents: Vec<RowAgent> = plan.agents.iter().map(|a| a.agent).collect();
    assert_eq!(agents, [RowAgent::ClaudeCode, RowAgent::Codex]);
    assert_eq!(plan.default_agent(), Some(RowAgent::ClaudeCode));
    assert!(plan.agents[0].default && !plan.agents[1].default);
    assert_eq!(plan.agents[0].sessions, 3);
    let claude: Vec<(Option<&str>, &Path)> = plan.agents[0]
        .files
        .iter()
        .map(|f| (f.profile.as_deref(), f.file.as_path()))
        .collect();
    assert_eq!(
        claude,
        [
            (
                Some("default"),
                w.claude("").join("settings.json").as_path()
            ),
            (
                Some("work"),
                w.claude("-work").join("settings.json").as_path()
            )
        ]
    );
    assert!(plan.agents[0]
        .files
        .iter()
        .all(|f| f.change == Change::Write));
    assert_eq!(plan.agents[1].files.len(), 1);
    assert_eq!(plan.agents[1].files[0].file, w.codex_file());
    assert_eq!(plan.agents[1].files[0].profile, None);
}

#[test]
fn the_default_is_the_agent_with_the_most_sessions() {
    let w = World::new();
    let listing = w.with_codex(40);
    let plan = hook_plan(w.cfg(), &w.dirs, &listing).unwrap();
    assert_eq!(plan.default_agent(), Some(RowAgent::Codex));
    assert_eq!(plan.agents[0].agent, RowAgent::Codex);
}

#[test]
fn planning_writes_nothing() {
    let w = World::new();
    let before = tree(w.user());
    let listing = w.with_codex(1);
    hook_plan(w.cfg(), &w.dirs, &listing).unwrap();
    assert_eq!(tree(w.user()), before);
    assert!(!w.home().join("installed-hooks.json").exists());
    assert!(!w.home().join("bin-path").exists());
    assert!(!path(w.home()).exists());
}

#[test]
fn an_agent_with_no_hook_writer_is_not_offered() {
    let w = World::new();
    let mut listing = w.listing();
    listing.agents.push(Agent {
        tool: "opencode",
        sessions: 99,
        bytes: 1,
        newest: None,
        oldest: None,
        dirs: Vec::new(),
    });
    let plan = hook_plan(w.cfg(), &w.dirs, &listing).unwrap();
    assert_eq!(plan.agents.len(), 1);
    assert_eq!(plan.default_agent(), Some(RowAgent::ClaudeCode));
}

#[test]
fn deliver_installs_in_the_profiles_detect_kept_and_never_touches_an_excluded_one() {
    let mut w = World::new();
    w.exclude_work();
    let work = w.claude("-work");
    fs::write(work.join("settings.json"), "{\"theme\": \"dark\"}\n").unwrap();
    let before = tree(&work);
    let listing = w.listing();
    assert_eq!(listing.agents.len(), 1);
    assert_eq!(listing.agents[0].dirs.len(), 1);
    let plan = hook_plan(w.cfg(), &w.dirs, &listing).unwrap();
    assert_eq!(plan.agents[0].files.len(), 1);
    assert_eq!(
        plan.agents[0].files[0].file,
        w.claude("").join("settings.json")
    );
    let done = deliver(w.cfg(), &w.dirs, &listing, &[RowAgent::ClaudeCode]).unwrap();
    assert_eq!(done.written, [w.claude("").join("settings.json")]);
    assert!(done.removed.is_empty());
    assert!(installed(&w.claude("").join("settings.json")));
    assert_eq!(tree(&work), before);
}

#[test]
fn an_excluded_profile_with_no_settings_file_gets_none() {
    let mut w = World::new();
    w.exclude_work();
    let listing = w.listing();
    deliver(w.cfg(), &w.dirs, &listing, &[RowAgent::ClaudeCode]).unwrap();
    assert!(!w.claude("-work").join("settings.json").exists());
}

#[test]
fn an_agent_not_chosen_is_recorded_declined_and_read_back() {
    let w = World::new();
    let listing = w.with_codex(1);
    reach(w.home(), Step::Deliver).unwrap();
    let done = deliver(w.cfg(), &w.dirs, &listing, &[RowAgent::ClaudeCode]).unwrap();
    assert_eq!(done.chosen, [RowAgent::ClaudeCode]);
    assert_eq!(done.declined, [RowAgent::Codex]);
    assert!(installed(&w.claude("").join("settings.json")));
    assert!(installed(&w.claude("-work").join("settings.json")));
    assert!(!w.codex_file().exists());
    assert_eq!(
        w.state(),
        json!({"step": "schedule", "skipped": false, "done": false, "declined": ["codex"]})
    );
    assert_eq!(declined(w.home()), [RowAgent::Codex]);
    assert_eq!(
        status(w.home()).unwrap(),
        Status::InProgress(Step::Schedule)
    );
}

#[test]
fn choosing_every_agent_records_none_declined_and_leaves_the_field_out() {
    let w = World::new();
    let listing = w.with_codex(1);
    deliver(
        w.cfg(),
        &w.dirs,
        &listing,
        &[RowAgent::ClaudeCode, RowAgent::Codex],
    )
    .unwrap();
    assert!(installed(&w.codex_file()));
    assert_eq!(
        w.state(),
        json!({"step": "schedule", "skipped": false, "done": false})
    );
    assert!(declined(w.home()).is_empty());
}

#[test]
fn skipping_hooks_declines_every_agent_and_writes_no_hook() {
    let w = World::new();
    let listing = w.with_codex(1);
    let before = tree(w.user());
    let done = deliver(w.cfg(), &w.dirs, &listing, &[]).unwrap();
    assert!(done.chosen.is_empty());
    assert_eq!(done.declined, [RowAgent::ClaudeCode, RowAgent::Codex]);
    assert_eq!(tree(w.user()), before);
    assert!(!w.home().join("installed-hooks.json").exists());
    assert_eq!(declined(w.home()), [RowAgent::ClaudeCode, RowAgent::Codex]);
    assert_eq!(
        status(w.home()).unwrap(),
        Status::InProgress(Step::Schedule)
    );
}

#[test]
fn a_later_deliver_that_chooses_a_declined_agent_clears_it() {
    let w = World::new();
    let listing = w.with_codex(1);
    deliver(w.cfg(), &w.dirs, &listing, &[RowAgent::ClaudeCode]).unwrap();
    assert_eq!(declined(w.home()), [RowAgent::Codex]);
    deliver(
        w.cfg(),
        &w.dirs,
        &listing,
        &[RowAgent::ClaudeCode, RowAgent::Codex],
    )
    .unwrap();
    assert!(declined(w.home()).is_empty());
    assert!(installed(&w.codex_file()));
}

#[test]
fn an_agent_deliver_does_not_offer_is_refused_before_anything_is_written() {
    let w = World::new();
    let listing = w.listing();
    let before = tree(w.user());
    let err = deliver(w.cfg(), &w.dirs, &listing, &[RowAgent::Codex]).unwrap_err();
    assert!(matches!(err, Error::Refused(_)), "{err}");
    assert_eq!(tree(w.user()), before);
    assert!(!path(w.home()).exists());
}

#[test]
fn a_hook_file_that_cannot_be_planned_stops_deliver_at_deliver_with_nothing_written() {
    let w = World::new();
    let listing = w.with_codex(1);
    reach(w.home(), Step::Deliver).unwrap();
    fs::write(w.codex_file(), "{not json").unwrap();
    let before = tree(w.user());
    assert!(deliver(w.cfg(), &w.dirs, &listing, &[RowAgent::ClaudeCode]).is_err());
    assert_eq!(tree(w.user()), before);
    assert_eq!(status(w.home()).unwrap(), Status::InProgress(Step::Deliver));
    assert!(declined(w.home()).is_empty());
}

#[test]
fn deliver_is_idempotent() {
    let w = World::new();
    let listing = w.listing();
    deliver(w.cfg(), &w.dirs, &listing, &[RowAgent::ClaudeCode]).unwrap();
    let after = tree(w.user());
    let again = deliver(w.cfg(), &w.dirs, &listing, &[RowAgent::ClaudeCode]).unwrap();
    assert!(again.written.is_empty() && again.replaced.is_empty());
    assert_eq!(again.unchanged.len(), 2);
    assert_eq!(tree(w.user()), after);
}

#[test]
fn declined_survives_every_other_state_write() {
    let w = World::new();
    state::reach_hooking(w.home(), Step::Schedule, &[RowAgent::Gemini], Vec::new()).unwrap();
    reach(w.home(), Step::Keep).unwrap();
    assert_eq!(declined(w.home()), [RowAgent::Gemini]);
    skip(w.home(), Step::Index).unwrap();
    assert_eq!(declined(w.home()), [RowAgent::Gemini]);
    finish(w.home()).unwrap();
    assert_eq!(declined(w.home()), [RowAgent::Gemini]);
    assert_eq!(status(w.home()).unwrap(), Status::Done);
}

#[test]
fn a_state_file_from_before_declined_reads_as_none_declined() {
    let w = World::new();
    fs::create_dir_all(w.home()).unwrap();
    fs::write(
        path(w.home()),
        "{\"step\": \"deliver\", \"skipped\": false, \"done\": false}\n",
    )
    .unwrap();
    assert!(declined(w.home()).is_empty());
    assert_eq!(status(w.home()).unwrap(), Status::InProgress(Step::Deliver));
}

#[test]
fn resume_picks_up_at_deliver_then_at_schedule_then_is_done() {
    let w = World::new();
    let listing = w.listing();
    reach(w.home(), Step::Deliver).unwrap();
    assert_eq!(status(w.home()).unwrap().resume_at(), Some(Step::Deliver));
    deliver(w.cfg(), &w.dirs, &listing, &[RowAgent::ClaudeCode]).unwrap();
    assert_eq!(status(w.home()).unwrap().resume_at(), Some(Step::Schedule));
    schedule(w.home(), Nightly::Skip, &|| Ok(())).unwrap();
    assert_eq!(status(w.home()).unwrap(), Status::Done);
    assert_eq!(status(w.home()).unwrap().resume_at(), None);
}

fn config_text(home: &Path) -> String {
    fs::read_to_string(home.join("config.toml")).unwrap_or_default()
}

#[test]
fn schedule_sets_the_time_runs_the_installer_once_and_finishes() {
    let w = World::new();
    reach(w.home(), Step::Schedule).unwrap();
    let calls = Cell::new(0);
    let done = schedule(w.home(), Nightly::At("04:15".to_owned()), &|| {
        calls.set(calls.get() + 1);
        Ok(())
    })
    .unwrap();
    assert_eq!(calls.get(), 1);
    assert_eq!(done.at.as_deref(), Some("04:15"));
    assert!(config_text(w.home()).contains("dream_at = \"04:15\""));
    assert_eq!(Config::load_in(w.home()).unwrap().dream_at, "04:15");
    assert_eq!(status(w.home()).unwrap(), Status::Done);
}

#[test]
fn schedule_defaults_to_half_past_three() {
    assert_eq!(Nightly::default_time(), Nightly::At("03:30".to_owned()));
    let w = World::new();
    let done = schedule(w.home(), Nightly::default_time(), &|| Ok(())).unwrap();
    assert_eq!(done.at.as_deref(), Some("03:30"));
    assert_eq!(Config::load_in(w.home()).unwrap().dream_at, "03:30");
}

#[test]
fn skipping_the_schedule_installs_nothing_changes_no_config_and_finishes() {
    let w = World::new();
    reach(w.home(), Step::Schedule).unwrap();
    let calls = Cell::new(0);
    let done = schedule(w.home(), Nightly::Skip, &|| {
        calls.set(calls.get() + 1);
        Ok(())
    })
    .unwrap();
    assert_eq!(calls.get(), 0);
    assert_eq!(done.at, None);
    assert!(!w.home().join("config.toml").exists());
    assert_eq!(status(w.home()).unwrap(), Status::Done);
}

#[test]
fn a_failing_installer_leaves_the_run_at_schedule() {
    let w = World::new();
    reach(w.home(), Step::Schedule).unwrap();
    let err = schedule(w.home(), Nightly::default_time(), &|| {
        Err(Error::Refused("launchctl failed".to_owned()))
    })
    .unwrap_err();
    assert!(err.to_string().contains("launchctl failed"));
    assert_eq!(
        status(w.home()).unwrap(),
        Status::InProgress(Step::Schedule)
    );
}

#[test]
fn a_time_that_is_not_a_clock_time_is_refused_before_anything_runs() {
    let w = World::new();
    reach(w.home(), Step::Schedule).unwrap();
    for bad in ["25:00", "3:30", "03:60", "noon", ""] {
        let calls = Cell::new(0);
        let result = schedule(w.home(), Nightly::At(bad.to_owned()), &|| {
            calls.set(calls.get() + 1);
            Ok(())
        });
        assert!(result.is_err(), "{bad}");
        assert_eq!(calls.get(), 0, "{bad}");
    }
    assert!(!config_text(w.home()).contains("dream_at"));
    assert_eq!(
        status(w.home()).unwrap(),
        Status::InProgress(Step::Schedule)
    );
}

const KEPT: [(&str, &str); 2] = [
    ("01JF0000000000000000000041", "Use pnpm, never npm."),
    ("01JF0000000000000000000042", "Ask before pushing to main."),
];

fn keep_lesson(home: &Path, id: &str, rule: &str, scope: &str, day: u32) {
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
            "last": format!("2026-11-{day:02}T00:00:00Z")},
        "status": "kept",
        "created": "2026-11-01T00:00:00Z",
        "updated": "2026-11-02T00:00:00Z",
        "scope": scope,
    });
    let dir = lessons::dir(home);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(format!("{id}.json")), record.to_string()).unwrap();
}

#[test]
fn the_preview_is_the_start_block_the_kept_machine_rules_give() {
    let w = World::new();
    for (n, (id, rule)) in KEPT.iter().enumerate() {
        keep_lesson(w.home(), id, rule, "machine", 5 + n as u32);
    }
    let block = preview(w.cfg(), None).unwrap();
    assert!(block.text.starts_with(context::RULES_HEADING));
    for (_, rule) in KEPT {
        assert!(
            block.text.contains(&format!("\n- {rule}")),
            "{}",
            block.text
        );
    }
    assert!(block.text.ends_with('\n'));
    assert_eq!(block.rules.len(), 2);
    let kept = lessons::kept_person_rules(w.home());
    let refs: Vec<&lessons::Rule> = kept.iter().collect();
    let (expected, ids) = context::rules_text(&refs, w.cfg().remember.rules_budget());
    assert_eq!(block.text, format!("{expected}\n"));
    assert_eq!(block.rules, ids);
}

#[test]
fn the_preview_is_empty_before_any_rule_is_kept_and_grows_as_rules_are() {
    let w = World::new();
    let empty = preview(w.cfg(), None).unwrap();
    assert!(empty.text.is_empty() && empty.rules.is_empty());
    keep_lesson(w.home(), KEPT[0].0, KEPT[0].1, "machine", 5);
    let one = preview(w.cfg(), None).unwrap();
    assert_eq!(one.rules.len(), 1);
    keep_lesson(w.home(), KEPT[1].0, KEPT[1].1, "machine", 6);
    let two = preview(w.cfg(), None).unwrap();
    assert_eq!(two.rules.len(), 2);
    assert!(two.text.len() > one.text.len());
}

#[test]
fn a_set_of_rules_previews_only_those_rules() {
    let w = World::new();
    for (n, (id, rule)) in KEPT.iter().enumerate() {
        keep_lesson(w.home(), id, rule, "machine", 5 + n as u32);
    }
    let all = lessons::kept_person_rules(w.home());
    let first = &all[..1];
    let block = preview_of(w.cfg(), None, first).unwrap();
    assert_eq!(block.rules, [first[0].id]);
    assert!(block.text.contains(&first[0].text));
    assert!(!block.text.contains(&all[1].text));
}

#[test]
fn a_rule_scoped_to_a_repository_is_not_in_the_machine_wide_preview() {
    let w = World::new();
    keep_lesson(w.home(), KEPT[0].0, KEPT[0].1, "machine", 5);
    let scoped = lessons::kept_person_rules(w.home());
    assert_eq!(scoped.len(), 1);
    let mut rule = scoped[0].clone();
    rule.scope = lessons::RuleScope::Repository("github.com/acme/api".to_owned());
    let block = preview_of(w.cfg(), None, &[rule]).unwrap();
    assert!(block.text.is_empty() && block.rules.is_empty());
}

#[test]
fn the_preview_reads_without_writing_the_home() {
    let w = World::new();
    keep_lesson(w.home(), KEPT[0].0, KEPT[0].1, "machine", 5);
    let before = tree(w.home());
    preview(w.cfg(), None).unwrap();
    assert_eq!(tree(w.home()), before);
}

#[test]
fn an_agent_with_no_hook_writer_is_refused_naming_the_agents_deliver_covers() {
    let w = World::new();
    let listing = w.listing();
    for agent in [RowAgent::OpenCode, RowAgent::Dsh] {
        let err = deliver(w.cfg(), &w.dirs, &listing, &[agent])
            .unwrap_err()
            .to_string();
        assert!(!err.contains("no sessions Detect kept"), "{err}");
        for offered in ["claude-code", "codex", "cursor", "gemini"] {
            assert!(err.contains(offered), "{err}");
        }
    }
    assert!(!path(w.home()).exists());
}

fn parsed(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

fn on_disk(file: &Path) -> serde_json::Value {
    parsed(&fs::read_to_string(file).unwrap())
}

fn event_entries(value: &serde_json::Value) -> BTreeMap<String, Vec<serde_json::Value>> {
    value["hooks"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(event, entries)| (event.clone(), entries.as_array().unwrap().clone()))
        .collect()
}

#[test]
fn lines_equal_what_deliver_writes_for_every_agent() {
    let w = World::new();
    let listing = w.with_every_agent();
    let before = tree(w.user());
    let plan = hook_plan(w.cfg(), &w.dirs, &listing).unwrap();
    assert_eq!(tree(w.user()), before);
    let agents: Vec<RowAgent> = plan.agents.iter().map(|a| a.agent).collect();
    assert_eq!(
        agents,
        [
            RowAgent::ClaudeCode,
            RowAgent::Codex,
            RowAgent::Cursor,
            RowAgent::Gemini
        ]
    );
    let planned: Vec<(PathBuf, String)> = plan
        .agents
        .iter()
        .flat_map(|a| &a.files)
        .map(|f| {
            assert_eq!(f.change, Change::Write, "{}", f.file.display());
            assert_eq!(f.removes, None, "{}", f.file.display());
            (f.file.clone(), f.lines.clone().expect("lines for a write"))
        })
        .collect();
    assert_eq!(planned.len(), 5);
    deliver(w.cfg(), &w.dirs, &listing, &agents).unwrap();
    for (file, lines) in planned {
        let lines = parsed(&lines);
        let written = on_disk(&file);
        assert_eq!(
            event_entries(&lines),
            event_entries(&written),
            "{}",
            file.display()
        );
        assert_eq!(lines.as_object().unwrap().len(), 1);
        assert!(
            event_entries(&lines).values().flatten().all(|entry| entry
                .to_string()
                .contains("hook session-start")
                || entry.to_string().contains("hook prompt")
                || entry.to_string().contains("hook session-end")),
            "{}",
            file.display()
        );
    }
}

#[test]
fn lines_carry_only_the_entries_cyber_adds_beside_the_ones_already_there() {
    let w = World::new();
    let file = w.claude("").join("settings.json");
    let theirs = json!({"hooks": [{"type": "command", "command": "/usr/bin/true"}]});
    fs::write(
        &file,
        json!({"theme": "dark", "hooks": {"PostToolUse": [theirs.clone()]}}).to_string(),
    )
    .unwrap();
    let before = fs::read(&file).unwrap();
    let plan = hook_plan(w.cfg(), &w.dirs, &w.listing()).unwrap();
    let entry = plan.agents[0]
        .files
        .iter()
        .find(|f| f.file == file)
        .unwrap()
        .clone();
    assert_eq!(fs::read(&file).unwrap(), before);
    let lines = event_entries(&parsed(&entry.lines.unwrap()));
    assert_eq!(
        lines.keys().map(String::as_str).collect::<Vec<_>>(),
        ["SessionEnd", "SessionStart", "UserPromptSubmit"]
    );
    deliver(w.cfg(), &w.dirs, &w.listing(), &[RowAgent::ClaudeCode]).unwrap();
    let written = on_disk(&file);
    assert_eq!(written["theme"], "dark");
    let on_disk_entries = event_entries(&written);
    assert_eq!(on_disk_entries["PostToolUse"], [theirs]);
    for (event, entries) in lines {
        assert_eq!(on_disk_entries[&event], entries, "{event}");
    }
}

#[test]
fn a_replaced_entry_shows_as_it_will_stand_and_an_up_to_date_file_shows_none() {
    let w = World::new();
    let file = w.claude("").join("settings.json");
    fs::write(
        &file,
        json!({"hooks": {"SessionStart": [
            {"hooks": [{"type": "command", "command": "/old/place/cyber hook session-start"}]}
        ]}})
        .to_string(),
    )
    .unwrap();
    let listing = w.listing();
    let plan = hook_plan(w.cfg(), &w.dirs, &listing).unwrap();
    let entry = plan.agents[0]
        .files
        .iter()
        .find(|f| f.file == file)
        .unwrap()
        .clone();
    let lines = event_entries(&parsed(&entry.lines.unwrap()));
    assert!(!lines["SessionStart"][0].to_string().contains("/old/place"));
    deliver(w.cfg(), &w.dirs, &listing, &[RowAgent::ClaudeCode]).unwrap();
    let written = event_entries(&on_disk(&file));
    for (event, entries) in &lines {
        assert_eq!(&written[event], entries, "{event}");
    }
    let again = hook_plan(w.cfg(), &w.dirs, &listing).unwrap();
    let done = again.agents[0]
        .files
        .iter()
        .find(|f| f.file == file)
        .unwrap();
    assert_eq!(done.change, Change::Unchanged);
    assert_eq!((&done.lines, &done.removes), (&None, &None));
}

#[test]
fn claude_codes_removes_lists_exactly_the_user_level_entries_it_takes_out() {
    let w = World::new();
    let file = w.claude("").join("settings.json");
    let user_level =
        json!({"type": "command", "command": "/old/cyber hook session-start --rules-only"});
    let mine = json!({"type": "command", "command": "/usr/bin/true"});
    fs::write(
        &file,
        json!({"hooks": {"SessionStart": [
            {"hooks": [user_level.clone()]},
            {"hooks": [mine.clone()]}
        ]}})
        .to_string(),
    )
    .unwrap();
    let before = fs::read(&file).unwrap();
    let listing = w.listing();
    let plan = hook_plan(w.cfg(), &w.dirs, &listing).unwrap();
    let entry = plan.agents[0]
        .files
        .iter()
        .find(|f| f.file == file)
        .unwrap()
        .clone();
    assert_eq!(entry.change, Change::Replace);
    assert_eq!(fs::read(&file).unwrap(), before);
    let removes = event_entries(&parsed(&entry.removes.unwrap()));
    assert_eq!(
        removes.keys().map(String::as_str).collect::<Vec<_>>(),
        ["SessionStart"]
    );
    assert_eq!(removes["SessionStart"].len(), 1);
    assert_eq!(removes["SessionStart"][0], user_level);
    deliver(w.cfg(), &w.dirs, &listing, &[RowAgent::ClaudeCode]).unwrap();
    let written = fs::read_to_string(&file).unwrap();
    assert!(!written.contains("--rules-only"));
    assert!(written.contains("/usr/bin/true"));
    let other = plan.agents[0]
        .files
        .iter()
        .find(|f| f.file == w.claude("-work").join("settings.json"))
        .unwrap();
    assert_eq!(other.removes, None);
}

#[test]
fn removes_in_a_mixed_group_lists_only_cybers_hook() {
    let w = World::new();
    let file = w.claude("").join("settings.json");
    let user_level =
        json!({"type": "command", "command": "/old/cyber hook session-start --rules-only"});
    let mine = json!({"type": "command", "command": "/usr/bin/true"});
    fs::write(
        &file,
        json!({"hooks": {"SessionStart": [{"hooks": [mine.clone(), user_level.clone()]}]}})
            .to_string(),
    )
    .unwrap();
    let plan = hook_plan(w.cfg(), &w.dirs, &w.listing()).unwrap();
    let entry = plan.agents[0]
        .files
        .iter()
        .find(|f| f.file == file)
        .unwrap();
    let removes = event_entries(&parsed(entry.removes.as_ref().unwrap()));
    assert_eq!(removes["SessionStart"], [user_level]);
}

fn at(text: &str) -> time::OffsetDateTime {
    time::OffsetDateTime::parse(text, &time::format_description::well_known::Rfc3339).unwrap()
}

const INSTALLED: &str = "2026-12-01T10:00:00Z";

fn ran(
    w: &World,
    when: &str,
    agent: &str,
    profile: &str,
    event: crate::hook_log::Event,
    rules: usize,
) {
    use crate::hook_log::{self, HookRun};
    let mut run = HookRun::new(at(when), agent, "s1", event);
    run.profile = Some(profile.to_owned());
    run.rules = (0..rules)
        .map(|n| format!("01JF000000000000000000000{n}"))
        .collect();
    hook_log::append(w.home(), &run, true);
}

fn profile_of(w: &World, name: &str) -> String {
    crate::hooks::profile_name(&w.claude(name))
}

fn install_at(w: &World, listing: &Listing, agents: &[RowAgent], when: &str) {
    super::deliver::deliver_at(w.cfg(), &w.dirs, listing, agents, at(when)).unwrap();
}

#[test]
fn no_session_has_run_before_hooks_are_installed_and_before_the_first_one_after() {
    use crate::hook_log::Event;
    let w = World::new();
    assert!(hooks_seen(w.home()).is_empty());
    let listing = w.listing();
    install_at(&w, &listing, &[RowAgent::ClaudeCode], INSTALLED);
    assert!(hooks_seen(w.home()).is_empty());
    ran(
        &w,
        "2026-12-01T10:05:00Z",
        "claude-code",
        &profile_of(&w, ""),
        Event::Start,
        2,
    );
    assert_eq!(hooks_seen(w.home()).len(), 1);
}

#[test]
fn a_delivery_from_before_the_install_does_not_count() {
    use crate::hook_log::Event;
    let w = World::new();
    let profile = profile_of(&w, "");
    ran(
        &w,
        "2026-12-01T09:59:59Z",
        "claude-code",
        &profile,
        Event::Start,
        3,
    );
    let listing = w.listing();
    install_at(&w, &listing, &[RowAgent::ClaudeCode], INSTALLED);
    assert!(hooks_seen(w.home()).is_empty());
}

#[test]
fn the_latest_delivery_after_the_install_is_reported_with_its_rule_count() {
    use crate::hook_log::{Event, Outcome};
    let w = World::new();
    let listing = w.listing();
    install_at(&w, &listing, &[RowAgent::ClaudeCode], INSTALLED);
    let main = profile_of(&w, "");
    let work = profile_of(&w, "-work");
    ran(
        &w,
        "2026-12-01T10:05:00Z",
        "claude-code",
        &main,
        Event::Start,
        1,
    );
    ran(
        &w,
        "2026-12-01T11:00:00Z",
        "claude-code",
        &main,
        Event::RulesOnly,
        2,
    );
    ran(
        &w,
        "2026-12-01T12:00:00Z",
        "claude-code",
        &main,
        Event::Prompt,
        9,
    );
    ran(
        &w,
        "2026-12-01T13:00:00Z",
        "claude-code",
        &work,
        Event::Start,
        4,
    );
    let mut empty = crate::hook_log::HookRun::new(
        at("2026-12-01T14:00:00Z"),
        "claude-code",
        "s2",
        Event::Start,
    );
    empty.profile = Some(main.clone());
    empty.outcome = Outcome::Empty;
    crate::hook_log::append(w.home(), &empty, true);
    ran(
        &w,
        "2026-12-01T15:00:00Z",
        "claude-code",
        "elsewhere",
        Event::Start,
        7,
    );
    ran(
        &w,
        "2026-12-01T15:00:00Z",
        "codex",
        "codex",
        Event::Start,
        7,
    );
    let seen = hooks_seen(w.home());
    assert_eq!(seen.len(), 2);
    let main_seen = seen.iter().find(|s| s.profile == main).unwrap();
    assert_eq!(main_seen.agent, RowAgent::ClaudeCode);
    assert_eq!(main_seen.at, at("2026-12-01T11:00:00Z"));
    assert_eq!(main_seen.rules, 2);
    let work_seen = seen.iter().find(|s| s.profile == work).unwrap();
    assert_eq!(
        (work_seen.at, work_seen.rules),
        (at("2026-12-01T13:00:00Z"), 4)
    );
}

#[test]
fn an_agent_gets_a_profile_named_for_itself_and_only_chosen_agents_count() {
    use crate::hook_log::Event;
    let w = World::new();
    let listing = w.with_codex(1);
    install_at(&w, &listing, &[RowAgent::Codex], INSTALLED);
    ran(
        &w,
        "2026-12-01T10:30:00Z",
        "codex",
        "codex",
        Event::Start,
        3,
    );
    ran(
        &w,
        "2026-12-01T10:31:00Z",
        "claude-code",
        &profile_of(&w, ""),
        Event::Start,
        5,
    );
    let seen = hooks_seen(w.home());
    assert_eq!(seen.len(), 1);
    assert_eq!(
        (seen[0].agent, seen[0].profile.as_str(), seen[0].rules),
        (RowAgent::Codex, "codex", 3)
    );
}

#[test]
fn deliver_again_keeps_the_time_of_hooks_already_in_place() {
    use crate::hook_log::Event;
    let w = World::new();
    let listing = w.listing();
    install_at(&w, &listing, &[RowAgent::ClaudeCode], INSTALLED);
    ran(
        &w,
        "2026-12-01T10:30:00Z",
        "claude-code",
        &profile_of(&w, ""),
        Event::Start,
        2,
    );
    install_at(
        &w,
        &listing,
        &[RowAgent::ClaudeCode],
        "2026-12-01T11:00:00Z",
    );
    let seen = hooks_seen(w.home());
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].at, at("2026-12-01T10:30:00Z"));
}

#[test]
fn hooks_not_chosen_on_the_last_deliver_are_no_longer_watched() {
    use crate::hook_log::Event;
    let w = World::new();
    let listing = w.listing();
    install_at(&w, &listing, &[RowAgent::ClaudeCode], INSTALLED);
    install_at(&w, &listing, &[], "2026-12-01T10:10:00Z");
    ran(
        &w,
        "2026-12-01T10:30:00Z",
        "claude-code",
        &profile_of(&w, ""),
        Event::Start,
        2,
    );
    assert!(hooks_seen(w.home()).is_empty());
}

#[test]
fn asking_writes_nothing() {
    use crate::hook_log::Event;
    let w = World::new();
    let listing = w.listing();
    install_at(&w, &listing, &[RowAgent::ClaudeCode], INSTALLED);
    ran(
        &w,
        "2026-12-01T10:30:00Z",
        "claude-code",
        &profile_of(&w, ""),
        Event::Start,
        2,
    );
    let before = tree(w.home());
    let user = tree(w.user());
    assert_eq!(hooks_seen(w.home()).len(), 1);
    assert_eq!(tree(w.home()), before);
    assert_eq!(tree(w.user()), user);
    let bare = World::new();
    let empty = tree(bare.home());
    assert!(hooks_seen(bare.home()).is_empty());
    assert_eq!(tree(bare.home()), empty);
    assert!(!bare.home().join("onboard-state.json").exists());
}

#[test]
fn a_state_file_from_before_hooked_reads_as_no_hooks_watched() {
    let w = World::new();
    fs::create_dir_all(w.home()).unwrap();
    fs::write(
        path(w.home()),
        "{\"step\": \"schedule\", \"skipped\": false, \"done\": false}\n",
    )
    .unwrap();
    assert!(hooks_seen(w.home()).is_empty());
}

#[test]
fn hooked_survives_every_other_state_write() {
    let w = World::new();
    let listing = w.listing();
    install_at(&w, &listing, &[RowAgent::ClaudeCode], INSTALLED);
    let kept = state::hooked(w.home());
    assert_eq!(kept.len(), 2);
    reach(w.home(), Step::Keep).unwrap();
    skip(w.home(), Step::Index).unwrap();
    finish(w.home()).unwrap();
    assert_eq!(state::hooked(w.home()), kept);
}
