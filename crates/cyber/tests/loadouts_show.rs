#![allow(clippy::disallowed_methods)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::{json, Value};

const CYBER: &str = env!("CARGO_BIN_EXE_cyber");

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

fn clean(cmd: &mut Command) -> &mut Command {
    for marker in MARKERS {
        cmd.env_remove(marker);
    }
    cmd
}

struct World {
    _dir: tempfile::TempDir,
    home: PathBuf,
    user: PathBuf,
    project: PathBuf,
}

fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn skill(name: &str, description: &str) -> String {
    format!("---\nname: {name}\ndescription: {description}\n---\n")
}

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let base = dir.path().canonicalize().unwrap();
        let user = base.join("user");
        let home = base.join("cyber");
        let project = base.join("project");
        fs::create_dir_all(&home).unwrap();
        fs::write(home.join("config.toml"), "exclude_roots = []\n").unwrap();
        fs::create_dir_all(&project).unwrap();
        for (name, description) in [
            ("design", "Visual design"),
            ("longer", "A long one"),
            ("ops-tool", "Operations"),
        ] {
            put(
                &user.join(format!(".claude/skills/{name}/SKILL.md")),
                &skill(name, description),
            );
        }
        put(
            &user.join(".claude/skills/renamed/SKILL.md"),
            &skill("something-else", "Folder and name differ"),
        );
        let plugin = user.join("plugin-cache/kit");
        put(
            &plugin.join("skills/review/SKILL.md"),
            "---\ndescription: Review\n---\n",
        );
        put(
            &user.join(".claude/plugins/installed_plugins.json"),
            &format!(
                r#"{{"version": 2, "plugins": {{"kit@market": [{{"scope": "user", "installPath": "{}"}}]}}}}"#,
                plugin.display()
            ),
        );
        put(
            &user.join(".claude/settings.json"),
            "{\"enabledPlugins\": {\"kit@market\": true}}\n",
        );
        put(
            &project.join(".claude/skills/local/SKILL.md"),
            "---\ndescription: Here\n---\n",
        );
        for (name, description) in [
            ("cx", "Codex one"),
            ("design", "Visual design"),
            ("cx-extra", "Codex two"),
        ] {
            put(
                &user.join(format!(".agents/skills/{name}/SKILL.md")),
                &skill(name, description),
            );
        }
        put(
            &user.join(".codex/skills/.system/sys/SKILL.md"),
            "---\ndescription: System\n---\n",
        );
        World {
            _dir: dir,
            home,
            user,
            project,
        }
    }

    fn run(&self, args: &[&str]) -> Output {
        self.run_in(&self.project, args)
    }

    fn run_in(&self, folder: &Path, args: &[&str]) -> Output {
        clean(Command::new(CYBER).args(args))
            .current_dir(folder)
            .env("CYBER_HOME", &self.home)
            .env("HOME", &self.user)
            .env("CODEX_HOME", self.user.join(".codex"))
            .env_remove("CLAUDE_CONFIG_DIR")
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn files(&self) {
        put(
            &self.home.join("instincts/design.toml"),
            "protocol = \"CYBER_V1\"\ndescription = \"Visual design.\"\nskills = [\"design\", \"cx\", \"ghost\", \"review\", \"local\"]\n",
        );
        put(
            &self.home.join("instincts/always.toml"),
            "protocol = \"CYBER_V1\"\nskills = [\"ops-tool\"]\n",
        );
        put(
            &self.home.join("loadouts/web.toml"),
            "protocol = \"CYBER_V1\"\ndescription = \"Web front ends.\"\ninstincts = [\"design\"]\n",
        );
        put(
            &self.home.join("loadouts/design.toml"),
            "protocol = \"CYBER_V1\"\ninstincts = []\n",
        );
    }
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn json_of(o: &Output) -> Value {
    assert_eq!(o.status.code(), Some(0), "{}", err(o));
    serde_json::from_str(&out(o)).unwrap()
}

fn yours(mut list: Value) -> Value {
    list["loadouts"]
        .as_array_mut()
        .unwrap()
        .retain(|l| l["state"] != "available");
    list
}

#[test]
fn list_names_every_loadout_and_instinct_and_leaves_problems_null_when_fine() {
    let w = World::new();
    w.files();
    let got = yours(json_of(&w.run(&["loadout", "list", "--json"])));
    assert_eq!(
        got,
        json!({
            "v": 1,
            "loadouts": [
                {"name": "design", "path": w.home.join("loadouts/design.toml"), "problem": null, "installed": null},
                {"name": "web", "path": w.home.join("loadouts/web.toml"), "problem": null, "installed": null},
            ],
            "instincts": [
                {"name": "always", "path": w.home.join("instincts/always.toml"), "problem": null},
                {"name": "design", "path": w.home.join("instincts/design.toml"), "problem": null},
            ],
        })
    );
    let text = out(&w.run(&["loadout", "list"]));
    assert!(text.contains("Loadouts (2)"), "{text}");
    assert!(text.contains("Web front ends."), "{text}");
    assert!(text.contains("instincts: design"), "{text}");
    assert!(text.contains("Instincts (2)"), "{text}");
    assert!(
        text.contains("skills: design, cx, ghost, review, local"),
        "{text}"
    );
}

#[test]
fn list_says_so_when_there_is_nothing_and_never_creates_a_folder() {
    let w = World::new();
    let o = w.run(&["loadout", "list"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let text = out(&o);
    assert!(text.starts_with("First-party loadouts (5)\n"), "{text}");
    assert!(!text.contains("\nLoadouts ("), "{text}");
    assert!(!text.contains("\nInstincts ("), "{text}");
    let got = yours(json_of(&w.run(&["loadout", "list", "--json"])));
    assert_eq!(got, json!({"v": 1, "loadouts": [], "instincts": []}));
    assert!(!w.home.join("loadouts").exists());
    assert!(!w.home.join("instincts").exists());
}

#[test]
fn list_reports_each_problem_on_its_own_file() {
    let w = World::new();
    w.files();
    put(
        &w.home.join("loadouts/lost.toml"),
        "protocol = \"CYBER_V1\"\ninstincts = [\"frontend\"]\n",
    );
    put(
        &w.home.join("loadouts/none.toml"),
        "protocol = \"CYBER_V1\"\ninstincts = []\n",
    );
    put(
        &w.home.join("loadouts/greedy.toml"),
        "protocol = \"CYBER_V1\"\ninstincts = [\"always\"]\n",
    );
    put(
        &w.home.join("instincts/odd.toml"),
        "protocol = \"CYBER_V1\"\nskills = []\nextra = 1\n",
    );
    put(
        &w.home.join("instincts/old.toml"),
        "protocol = \"CYBER_V0\"\nskills = []\n",
    );
    put(
        &w.home.join("instincts/Upper.toml"),
        "protocol = \"CYBER_V1\"\nskills = []\n",
    );
    put(&w.home.join("instincts/notes.md"), "not a toml file\n");
    let got = json_of(&w.run(&["loadout", "list", "--json"]));
    let problem = |kind: &str, name: &str| -> Value {
        got[kind]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["name"] == name)
            .unwrap_or_else(|| panic!("{kind} {name} in {got}"))["problem"]
            .clone()
    };
    assert_eq!(
        problem("loadouts", "lost"),
        json!("instinct \"frontend\" not found")
    );
    let none = problem("loadouts", "none");
    assert!(
        none.as_str().unwrap().contains("\"none\" is reserved"),
        "{none}"
    );
    let greedy = problem("loadouts", "greedy");
    assert!(
        greedy.as_str().unwrap().contains("\"always\" is reserved"),
        "{greedy}"
    );
    assert!(problem("loadouts", "web").is_null());
    let odd = problem("instincts", "odd");
    assert!(
        odd.as_str().unwrap().contains("unknown field `extra`"),
        "{odd}"
    );
    let old = problem("instincts", "old");
    assert!(
        old.as_str()
            .unwrap()
            .contains("protocol \"CYBER_V0\" is not CYBER_V1"),
        "{old}"
    );
    let upper = problem("instincts", "Upper");
    assert!(
        upper
            .as_str()
            .unwrap()
            .contains("not a valid instinct name"),
        "{upper}"
    );
    assert!(got["instincts"]
        .as_array()
        .unwrap()
        .iter()
        .all(|e| e["name"] != "notes"));
    let text = out(&w.run(&["loadout", "list"]));
    assert!(
        text.contains("problem: instinct \"frontend\" not found"),
        "{text}"
    );
}

#[test]
fn a_broken_always_instinct_is_a_problem_for_every_loadout() {
    let w = World::new();
    w.files();
    put(
        &w.home.join("instincts/always.toml"),
        "protocol = \"CYBER_V1\"\nskills = 3\n",
    );
    let got = yours(json_of(&w.run(&["loadout", "list", "--json"])));
    for loadout in got["loadouts"].as_array().unwrap() {
        assert!(
            loadout["problem"]
                .as_str()
                .unwrap()
                .contains("instincts/always.toml"),
            "{loadout}"
        );
    }
}

#[test]
fn show_keeps_always_and_names_what_is_hidden_visible_and_missing_on_claude_code() {
    let w = World::new();
    w.files();
    let got = json_of(&w.run(&["loadout", "show", "web", "--json"]));
    assert_eq!(got["v"], 1);
    assert_eq!(got["loadout"], "web");
    assert_eq!(got["agent"], "claude-code");
    assert_eq!(got["profile"], "default");
    assert_eq!(got["on"], json!(["design", "ops-tool"]));
    assert_eq!(got["hidden"], json!(["longer"]));
    assert_eq!(
        got["visible"],
        json!([
            {"name": "local", "why": "project"},
            {"name": "renamed", "why": "name differs"},
            {"name": "review", "why": "plugin"},
        ])
    );
    assert_eq!(got["missing"], json!(["cx", "ghost"]));
    let before: u64 = [6 + 13, 6 + 10, 8 + 10, 14 + 22, 6 + 6, 5 + 4].iter().sum();
    assert_eq!(got["bytes_before"], before);
    assert_eq!(got["bytes_after"], before - (6 + 10));
    assert_eq!(got["hash"].as_str().unwrap().len(), 64);
    assert_eq!(
        got["command"],
        json!([
            "claude",
            "--settings",
            "{\"skillOverrides\":{\"longer\":\"off\"}}"
        ])
    );
    assert!(got["command_problem"].is_null());
}

#[test]
fn show_text_lists_every_group_and_the_command() {
    let w = World::new();
    w.files();
    let o = w.run(&["loadout", "show", "web"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let text = out(&o);
    assert!(
        text.starts_with(
            "web for Claude Code (default): 2 skills on, 1 hidden, 3 visible (project: 1, name differs: 1, plugin: 1)\nWeb front ends.\n"
        ),
        "{text}"
    );
    assert!(text.contains("On (2):\n  design, ops-tool\n"), "{text}");
    assert!(text.contains("Hidden (1):\n  longer\n"), "{text}");
    assert!(text.contains("  review  plugin\n"), "{text}");
    assert!(text.contains("  local  project\n"), "{text}");
    assert!(text.contains("Not on claude (2):\n  cx, ghost\n"), "{text}");
    assert!(text.contains("Bytes: "), "{text}");
    assert!(
        text.contains("Command: claude --settings '{\"skillOverrides\":{\"longer\":\"off\"}}'\n"),
        "{text}"
    );
    assert!(text.contains("Hash: "), "{text}");
}

#[test]
fn show_for_codex_hides_by_skill_path_and_leaves_project_and_system_visible() {
    let w = World::new();
    w.files();
    put(
        &w.project.join(".agents/skills/proj/SKILL.md"),
        "---\ndescription: Project one\n---\n",
    );
    let got = json_of(&w.run(&["loadout", "show", "web", "--agent", "codex", "--json"]));
    assert_eq!(got["agent"], "codex");
    assert_eq!(got["profile"], "codex");
    assert_eq!(got["on"], json!(["cx", "design"]));
    assert_eq!(got["hidden"], json!(["cx-extra"]));
    assert_eq!(
        got["visible"],
        json!([
            {"name": "proj", "why": "project"},
            {"name": "sys", "why": "system"},
        ])
    );
    assert_eq!(
        got["missing"],
        json!(["ghost", "local", "ops-tool", "review"])
    );
    let hidden_path = w.user.join(".agents/skills/cx-extra/SKILL.md");
    assert_eq!(
        got["command"],
        json!([
            "codex",
            "-c",
            format!(
                "skills.config=[{{path=\"{}\",enabled=false}}]",
                hidden_path.display()
            )
        ])
    );
    let text = out(&w.run(&["loadout", "show", "web", "--agent", "codex"]));
    assert!(
        text.contains("web for Codex: 2 skills on, 1 hidden, 2 visible"),
        "{text}"
    );
    assert!(text.contains("Not on codex (4):"), "{text}");
}

#[test]
fn a_loadout_that_keeps_everything_prints_a_bare_command() {
    let w = World::new();
    put(
        &w.home.join("instincts/all.toml"),
        "protocol = \"CYBER_V1\"\nskills = [\"design\", \"longer\", \"ops-tool\"]\n",
    );
    put(
        &w.home.join("loadouts/everything.toml"),
        "protocol = \"CYBER_V1\"\ninstincts = [\"all\"]\n",
    );
    let got = json_of(&w.run(&["loadout", "show", "everything", "--json"]));
    assert_eq!(got["hidden"], json!([]));
    assert_eq!(got["command"], json!(["claude"]));
    assert_eq!(got["bytes_before"], got["bytes_after"]);
}

#[test]
fn an_agent_without_skills_has_every_named_skill_missing() {
    let w = World::new();
    w.files();
    fs::remove_dir_all(w.user.join(".agents")).unwrap();
    fs::remove_dir_all(w.user.join(".codex")).unwrap();
    let got = json_of(&w.run(&["loadout", "show", "web", "--agent", "codex", "--json"]));
    assert_eq!(got["on"], json!([]));
    assert_eq!(got["hidden"], json!([]));
    assert_eq!(got["bytes_before"], 0);
    assert_eq!(
        got["missing"],
        json!(["cx", "design", "ghost", "local", "ops-tool", "review"])
    );
}

#[test]
fn show_picks_the_profile_from_the_flag_or_claude_config_dir() {
    let w = World::new();
    w.files();
    put(
        &w.user.join(".claude-work/skills/design/SKILL.md"),
        &skill("design", "Visual design"),
    );
    put(&w.user.join(".claude-work/settings.json"), "{}\n");
    let got = json_of(&w.run(&["loadout", "show", "web", "--profile", "work", "--json"]));
    assert_eq!(got["profile"], "work");
    assert_eq!(got["on"], json!(["design"]));
    let o = clean(Command::new(CYBER).args(["loadout", "show", "web", "--json"]))
        .current_dir(&w.project)
        .env("CYBER_HOME", &w.home)
        .env("HOME", &w.user)
        .env("CODEX_HOME", w.user.join(".codex"))
        .env("CLAUDE_CONFIG_DIR", w.user.join(".claude-work"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(json_of(&o)["profile"], "work");

    let o = w.run(&["loadout", "show", "web", "--profile", "nope"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(
        err(&o),
        "cyber: no Claude Code profile named nope; profiles: default, work\n"
    );
    let o = w.run(&[
        "loadout",
        "show",
        "web",
        "--agent",
        "codex",
        "--profile",
        "work",
    ]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("Codex has no profiles"), "{}", err(&o));
}

#[test]
fn show_stops_with_a_line_for_a_loadout_it_cannot_read() {
    let w = World::new();
    w.files();
    let o = w.run(&["loadout", "show", "absent"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(err(&o), "cyber: loadout \"absent\" not found\n");
    assert_eq!(out(&o), "");
    let o = w.run(&["loadout", "show", "none"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("\"none\" is reserved"), "{}", err(&o));
    put(
        &w.home.join("loadouts/lost.toml"),
        "protocol = \"CYBER_V1\"\ninstincts = [\"frontend\"]\n",
    );
    let o = w.run(&["loadout", "show", "lost"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(err(&o), "cyber: instinct \"frontend\" not found\n");
}

#[test]
fn a_codex_skill_path_is_given_as_the_folder_lists_it_not_resolved_through_a_link() {
    let w = World::new();
    put(
        &w.user.join(".agents/skills/odd/SKILL.md"),
        &skill("odd", "Odd"),
    );
    let link = w.user.join("q\"uote\\dir");
    fs::create_dir_all(&link).unwrap();
    fs::rename(w.user.join(".agents/skills/odd"), link.join("odd")).unwrap();
    std::os::unix::fs::symlink(link.join("odd"), w.user.join(".agents/skills/odd")).unwrap();
    put(
        &w.home.join("loadouts/empty.toml"),
        "protocol = \"CYBER_V1\"\ninstincts = []\n",
    );
    let got = json_of(&w.run(&["loadout", "show", "empty", "--agent", "codex", "--json"]));
    let arg = got["command"][2].as_str().unwrap();
    let path = w.user.join(".agents/skills/odd/SKILL.md");
    assert!(
        arg.contains(&format!("path=\"{}\"", path.display())),
        "{arg}"
    );
    assert!(
        arg.starts_with("skills.config=[") && arg.ends_with("]"),
        "{arg}"
    );
}

#[test]
fn doctor_names_each_broken_loadout_and_default_and_stays_quiet_when_fine() {
    let w = World::new();
    let row = |name: &str| -> String {
        let o = w.run(&["doctor"]);
        out(&o)
            .lines()
            .find(|l| l.starts_with(&format!("{name} |")))
            .unwrap_or_default()
            .to_owned()
    };
    assert_eq!(row("loadouts"), "");
    assert_eq!(row("loadout defaults"), "");
    w.files();
    let ok = row("loadouts");
    assert!(ok.contains("2 loadouts, 2 instincts"), "{ok}");
    assert!(ok.contains("ok"), "{ok}");
    put(
        &w.home.join("loadouts/lost.toml"),
        "protocol = \"CYBER_V1\"\ninstincts = [\"frontend\"]\n",
    );
    put(
        &w.home.join("loadouts/none.toml"),
        "protocol = \"CYBER_V1\"\ninstincts = []\n",
    );
    put(
        &w.home.join("instincts/odd.toml"),
        "protocol = \"CYBER_V1\"\nskills = []\nextra = 1\n",
    );
    let bad = row("loadouts");
    assert!(bad.contains("warn"), "{bad}");
    assert!(
        bad.contains("loadout lost: instinct \"frontend\" not found"),
        "{bad}"
    );
    assert!(bad.contains("loadout none: "), "{bad}");
    assert!(bad.contains("\"none\" is reserved"), "{bad}");
    assert!(bad.contains("instinct odd: "), "{bad}");
    assert!(bad.contains("unknown field `extra`"), "{bad}");
    assert!(bad.contains("starts the agent unchanged"), "{bad}");

    fs::write(
        w.home.join("config.toml"),
        "exclude_roots = []\nloadout_defaults = [\"profile:work=web\", \"project:relative=web\", \"profile:x\", \"project:/a/b=Not A Name\"]\n",
    )
    .unwrap();
    let defaults = row("loadout defaults");
    assert!(defaults.contains("warn"), "{defaults}");
    assert!(defaults.contains("1 in use; "), "{defaults}");
    for skipped in [
        "\"project:relative=web\" is skipped: the folder is not absolute",
        "\"profile:x\" is skipped: it has no `=` before the loadout",
        "\"project:/a/b=Not A Name\" is skipped: the loadout is not a loadout name",
        "cyber config remove loadout_defaults",
    ] {
        assert!(defaults.contains(skipped), "{defaults}");
    }
}

#[test]
fn loadout_defaults_is_a_person_only_list_that_takes_loadout_entries() {
    let w = World::new();
    let o = w.run(&[
        "config",
        "add",
        "loadout_defaults",
        "project:~/code/site=Web",
    ]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(
        out(&o).contains("+ loadout_defaults = [\"project:~/code/site=web\"]"),
        "{}",
        out(&o)
    );
    assert!(out(&o).contains("nothing written"), "{}", out(&o));
    assert!(!fs::read_to_string(w.home.join("config.toml"))
        .unwrap()
        .contains("loadout_defaults"));

    let o = w.run(&["config", "add", "loadout_defaults", "site=web", "--yes"]);
    assert_eq!(o.status.code(), Some(1));
    let o = w.run(&[
        "config",
        "add",
        "loadout_defaults",
        "profile:work=web",
        "--yes",
    ]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("needs a terminal"), "{}", err(&o));
    let o = clean(Command::new(CYBER).args([
        "config",
        "add",
        "loadout_defaults",
        "profile:work=web",
        "--yes",
    ]))
    .current_dir(&w.project)
    .env("CYBER_HOME", &w.home)
    .env("HOME", &w.user)
    .env("CLAUDECODE", "1")
    .stdin(Stdio::null())
    .output()
    .unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("CLAUDECODE"), "{}", err(&o));

    let o = w.run(&["config", "set", "loadout_defaults", "profile:work=web"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("is a list"), "{}", err(&o));

    let o = w.run(&[
        "config",
        "add",
        "loadout_defaults",
        "profile:work=Not A Loadout",
    ]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("is not a loadout default"), "{}", err(&o));
    assert!(
        err(&o).contains("profile:<profile>=<loadout>"),
        "{}",
        err(&o)
    );

    let shown = out(&w.run(&["config", "show"]));
    assert!(shown.contains("loadout_defaults"), "{shown}");
}
