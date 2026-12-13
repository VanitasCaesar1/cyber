#![allow(clippy::disallowed_methods)]

use std::collections::BTreeMap;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use cyber_core::adapters::Role;
use cyber_core::hook_log::{self, Event, HookRun, LoggedLoadoutVia};
use cyber_core::index::{Index, SessionSource, Turn};
use cyber_core::records::Tool;
use cyber_core::redact::redact;
use serde_json::{json, Value};
use time::{Duration, OffsetDateTime};

mod installed_fixture;

const CYBER: &str = env!("CARGO_BIN_EXE_cyber");

const STUB: &str = r#"#!/bin/sh
if [ -n "$STUB_VERSION" ]; then echo "$STUB_VERSION"; exit 0; fi
out="${STUB_OUT:-/dev/null}"
{
  for a in "$@"; do printf 'arg:%s\n' "$a"; done
  env | grep '^CYBER_' | sort | sed 's/^/env:/'
  printf 'umask:%s\n' "$(umask)"
} > "$out"
exit "${STUB_EXIT:-0}"
"#;

fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn skill(name: &str, description: &str) -> String {
    format!("---\nname: {name}\ndescription: {description}\n---\n")
}

fn exe(path: &Path, text: &str) {
    put(path, text);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

struct World {
    _dir: tempfile::TempDir,
    home: PathBuf,
    user: PathBuf,
    project: PathBuf,
    bin: PathBuf,
    out: PathBuf,
}

#[derive(Debug)]
struct Seen {
    args: Vec<String>,
    env: BTreeMap<String, String>,
    umask: u32,
}

impl World {
    fn new(rich: bool) -> World {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let base = dir.path().canonicalize().unwrap();
        let user = base.join("user");
        let home = base.join("cyber");
        let project = base.join("project");
        let bin = base.join("bin");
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
        for (name, description) in [("cx", "Codex one"), ("cx-extra", "Codex two")] {
            put(
                &user.join(format!(".agents/skills/{name}/SKILL.md")),
                &skill(name, description),
            );
        }
        if rich {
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
        }
        exe(&bin.join("claude"), STUB);
        exe(&bin.join("codex"), STUB);
        let out = base.join("seen.txt");
        World {
            _dir: dir,
            home,
            user,
            project,
            bin,
            out,
        }
    }

    fn path(&self) -> String {
        format!("{}:/usr/bin:/bin", self.bin.display())
    }

    fn files(&self) {
        put(
            &self.home.join("instincts/design.toml"),
            "protocol = \"CYBER_V1\"\nskills = [\"design\", \"cx\", \"ghost\", \"review\", \"local\"]\n",
        );
        put(
            &self.home.join("instincts/always.toml"),
            "protocol = \"CYBER_V1\"\nskills = [\"ops-tool\"]\n",
        );
        put(
            &self.home.join("loadouts/web.toml"),
            "protocol = \"CYBER_V1\"\ninstincts = [\"design\"]\n",
        );
        put(
            &self.home.join("loadouts/everything.toml"),
            "protocol = \"CYBER_V1\"\ninstincts = [\"all\"]\n",
        );
        put(
            &self.home.join("instincts/all.toml"),
            "protocol = \"CYBER_V1\"\nskills = [\"design\", \"longer\", \"ops-tool\", \"cx\", \"cx-extra\"]\n",
        );
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(CYBER);
        cmd.env_clear()
            .env("HOME", &self.user)
            .env("CYBER_HOME", &self.home)
            .env("CODEX_HOME", self.user.join(".codex"))
            .env("PATH", self.path())
            .env("TZ", "UTC")
            .env("STUB_OUT", &self.out)
            .args(args)
            .current_dir(&self.project)
            .stdin(Stdio::null());
        cmd
    }

    fn run(&self, args: &[&str]) -> Output {
        let _ = fs::remove_file(&self.out);
        self.command(args).output().unwrap()
    }

    fn seen(&self) -> Seen {
        let text = fs::read_to_string(&self.out).expect("the stub agent did not run");
        let mut args = Vec::new();
        let mut env = BTreeMap::new();
        let mut umask = 0;
        for line in text.lines() {
            if let Some(a) = line.strip_prefix("arg:") {
                args.push(a.to_owned());
            } else if let Some(e) = line.strip_prefix("env:") {
                let (k, v) = e.split_once('=').unwrap();
                env.insert(k.to_owned(), v.to_owned());
            } else if let Some(u) = line.strip_prefix("umask:") {
                umask = u32::from_str_radix(u.trim(), 8).unwrap();
            }
        }
        Seen { args, env, umask }
    }

    fn not_run(&self) -> bool {
        !self.out.exists()
    }
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn loadout_vars(seen: &Seen) -> Vec<&String> {
    seen.env
        .keys()
        .filter(|k| k.starts_with("CYBER_LOADOUT") || *k == "CYBER_LAUNCHED")
        .collect()
}

#[test]
fn with_no_loadout_the_agent_gets_the_same_arguments_environment_and_umask() {
    let w = World::new(true);
    w.files();
    let _ = fs::remove_file(&w.out);
    let o = w
        .command(&["claude", "-h", "--version", "-p", "a b", "--loadout"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert_eq!(err(&o), "");
    let seen = w.seen();
    assert_eq!(seen.args, ["-h", "--version", "-p", "a b", "--loadout"]);
    assert!(loadout_vars(&seen).is_empty(), "{:?}", seen.env);
    let _ = fs::remove_file(&w.out);
    let o = w.command(&["codex", "exec", "go"]).output().unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let seen = w.seen();
    assert_eq!(seen.args, ["exec", "go"]);
    assert!(loadout_vars(&seen).is_empty());
}

#[cfg(unix)]
#[test]
fn the_agent_gets_the_umask_the_person_had() {
    let w = World::new(true);
    w.files();
    for args in [
        vec!["claude", "-p", "x"],
        vec!["claude", "--loadout", "web", "-p", "x"],
    ] {
        let _ = fs::remove_file(&w.out);
        let mut cmd = Command::new("/bin/sh");
        cmd.arg("-c")
            .arg("umask 0027; exec \"$@\"")
            .arg("sh")
            .arg(CYBER)
            .args(&args)
            .env_clear()
            .env("HOME", &w.user)
            .env("CYBER_HOME", &w.home)
            .env("PATH", w.path())
            .env("STUB_OUT", &w.out)
            .current_dir(&w.project)
            .stdin(Stdio::null());
        let o = cmd.output().unwrap();
        assert_eq!(o.status.code(), Some(0), "{}", err(&o));
        assert_eq!(w.seen().umask, 0o027, "{args:?}");
    }
}

#[test]
fn a_loadout_adds_one_settings_argument_the_variables_and_one_line() {
    let w = World::new(true);
    w.files();
    let o = w.run(&["claude", "--loadout", "web", "--resume", "abc"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert_eq!(
        err(&o),
        "cyber: web: 2 skills on, 1 hidden, 3 visible (project: 1, name differs: 1, plugin: 1)\n"
    );
    let seen = w.seen();
    assert_eq!(
        seen.args,
        [
            "--settings",
            r#"{"skillOverrides":{"longer":"off"}}"#,
            "--resume",
            "abc"
        ]
    );
    assert_eq!(seen.env["CYBER_LOADOUT"], "web");
    assert_eq!(seen.env["CYBER_LOADOUT_VIA"], "flag");
    assert_eq!(seen.env["CYBER_LOADOUT_HASH"].len(), 64);
    assert!(seen.env["CYBER_LAUNCHED"].parse::<u32>().is_ok());
    let shown = Command::new(CYBER)
        .args(["loadout", "show", "web", "--json"])
        .env_clear()
        .env("HOME", &w.user)
        .env("CYBER_HOME", &w.home)
        .current_dir(&w.project)
        .output()
        .unwrap();
    let shown: Value = serde_json::from_slice(&shown.stdout).unwrap();
    assert_eq!(shown["hash"], seen.env["CYBER_LOADOUT_HASH"].as_str());
}

#[test]
fn nothing_visible_and_quiet() {
    let w = World::new(false);
    w.files();
    let o = w.run(&["claude", "--loadout", "web"]);
    assert_eq!(
        err(&o),
        "cyber: web: 2 skills on, 1 hidden, nothing visible\n"
    );
    let o = w.run(&["claude", "--quiet", "--loadout", "web", "-p", "x"]);
    assert_eq!(err(&o), "");
    let seen = w.seen();
    assert_eq!(seen.env["CYBER_LOADOUT"], "web");
    assert_eq!(seen.args.last().unwrap(), "x");
}

#[test]
fn cybers_flags_come_first_then_the_agent_gets_everything_unchanged() {
    let w = World::new(true);
    w.files();
    let o = w.run(&[
        "claude",
        "--quiet",
        "--loadout",
        "web",
        "--",
        "--loadout",
        "x",
        "--help",
    ]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert_eq!(w.seen().args[2..], ["--loadout", "x", "--help"]);
    let o = w.run(&["claude", "--quiet", "--loadout", "web", "--help"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert_eq!(w.seen().args[2..], ["--help"]);
    let o = w.run(&["claude", "--version"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert_eq!(w.seen().args, ["--version"]);
    let o = w.run(&["help", "claude"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(out(&o).contains("--loadout"), "{}", out(&o));
    assert!(w.not_run());
}

#[test]
fn the_agents_exit_code_comes_back() {
    let w = World::new(true);
    w.files();
    let _ = fs::remove_file(&w.out);
    let o = w
        .command(&["claude", "--loadout", "web"])
        .env("STUB_EXIT", "7")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(7));
    let _ = fs::remove_file(&w.out);
    let o = w
        .command(&["claude"])
        .env("STUB_EXIT", "3")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(3));
}

fn fails_open(w: &World, args: &[&str], line: &str, agent: &str, rest: &[&str]) {
    let o = w.run(args);
    assert_eq!(o.status.code(), Some(0), "{args:?}: {}", err(&o));
    assert_eq!(
        err(&o),
        format!("{line}; starting {agent} unchanged\n"),
        "{args:?}"
    );
    let seen = w.seen();
    assert_eq!(seen.args, rest, "{args:?}");
    assert!(loadout_vars(&seen).is_empty(), "{args:?}: {:?}", seen.env);
}

#[test]
fn each_case_that_cannot_apply_a_loadout_starts_the_agent_unchanged_with_its_reason() {
    let w = World::new(true);
    w.files();
    fails_open(
        &w,
        &["claude", "--loadout", "ghost", "-p", "x"],
        "cyber: ghost not applied: loadout \"ghost\" not found",
        "claude",
        &["-p", "x"],
    );
    put(
        &w.home.join("loadouts/lost.toml"),
        "protocol = \"CYBER_V1\"\ninstincts = [\"frontend\"]\n",
    );
    fails_open(
        &w,
        &["claude", "--loadout", "lost"],
        "cyber: lost not applied: instinct \"frontend\" not found",
        "claude",
        &[],
    );
    put(&w.home.join("loadouts/broken.toml"), "protocol = [");
    let line = err(&w.run(&["claude", "--loadout", "broken"]));
    assert!(
        line.starts_with("cyber: broken not applied: ")
            && line.contains("broken.toml: ")
            && line.ends_with("; starting claude unchanged\n"),
        "{line}"
    );
    assert!(w.seen().args.is_empty());
    put(
        &w.home.join("loadouts/extra.toml"),
        "protocol = \"CYBER_V1\"\ninstincts = []\nmore = 1\n",
    );
    let line = err(&w.run(&["claude", "--loadout", "extra"]));
    assert!(
        line.contains("extra.toml: ") && line.contains("more"),
        "{line}"
    );
    put(
        &w.home.join("loadouts/old.toml"),
        "protocol = \"CYBER_V0\"\ninstincts = []\n",
    );
    let line = err(&w.run(&["claude", "--loadout", "old"]));
    assert!(
        line.contains("old.toml: protocol \"CYBER_V0\" is not CYBER_V1"),
        "{line}"
    );
    fails_open(
        &w,
        &[
            "claude",
            "--loadout",
            "web",
            "--settings",
            "x.json",
            "-p",
            "q",
        ],
        "cyber: web not applied: your --settings is passed as given",
        "claude",
        &["--settings", "x.json", "-p", "q"],
    );
    fails_open(
        &w,
        &["claude", "--loadout", "web", "--settings={}"],
        "cyber: web not applied: your --settings is passed as given",
        "claude",
        &["--settings={}"],
    );
}

#[test]
fn a_codex_loadout_adds_one_skills_config_argument_the_variables_and_one_line() {
    let w = World::new(false);
    w.files();
    let o = w.run(&["codex", "--loadout", "web", "exec", "go"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(err(&o).starts_with("cyber: web: "), "{}", err(&o));
    let seen = w.seen();
    let hidden = w.user.join(".agents/skills/cx-extra/SKILL.md");
    assert_eq!(
        seen.args,
        [
            "-c".to_owned(),
            format!(
                "skills.config=[{{path=\"{}\",enabled=false}}]",
                hidden.display()
            ),
            "exec".to_owned(),
            "go".to_owned(),
        ]
    );
    assert_eq!(seen.env["CYBER_LOADOUT"], "web");
    assert_eq!(seen.env["CYBER_LOADOUT_VIA"], "flag");
    assert_eq!(seen.env["CYBER_LOADOUT_HASH"].len(), 64);
}

#[test]
fn a_default_for_the_folder_applies_without_a_flag_and_none_turns_it_off() {
    let w = World::new(true);
    w.files();
    let cfg = format!(
        "exclude_roots = []\nloadout_defaults = [\"project:{}=web\"]\n",
        w.project.display()
    );
    put(&w.home.join("config.toml"), &cfg);
    let o = w.run(&["claude", "-p", "x"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let seen = w.seen();
    assert_eq!(seen.env["CYBER_LOADOUT"], "web");
    assert_eq!(seen.env["CYBER_LOADOUT_VIA"], "project");
    let o = w.run(&["claude", "--loadout", "none", "-p", "x"]);
    assert_eq!(err(&o), "");
    let seen = w.seen();
    assert_eq!(seen.args, ["-p", "x"]);
    assert!(loadout_vars(&seen).is_empty());
}

#[cfg(unix)]
#[test]
fn a_claude_on_path_that_runs_cyber_claude_again_is_refused() {
    let w = World::new(true);
    w.files();
    let looping = w.bin.join("looping");
    exe(
        &looping.join("claude"),
        &format!("#!/bin/sh\nexec {CYBER} claude \"$@\"\n"),
    );
    let _ = fs::remove_file(&w.out);
    let path = format!("{}:{}", looping.display(), w.path());
    let o = w
        .command(&["claude", "--loadout", "web"])
        .env("PATH", path)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(127), "{}", err(&o));
    assert!(
        err(&o).ends_with(
            "cyber: the claude on PATH runs cyber claude again; run the real claude by its path\n"
        ),
        "{}",
        err(&o)
    );
    assert!(w.not_run());
    let o = w
        .command(&["claude", "--loadout", "web"])
        .env("CYBER_LAUNCHED", std::process::id().to_string())
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(127), "{}", err(&o));
}

#[cfg(unix)]
#[test]
fn a_launched_agent_that_starts_cyber_claude_from_its_own_shell_works() {
    let w = World::new(true);
    w.files();
    let _ = fs::remove_file(&w.out);
    let o = w
        .command(&["claude", "--loadout", "web"])
        .env("CYBER_LAUNCHED", "999999")
        .env("CYBER_LOADOUT", "other")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert_eq!(w.seen().env["CYBER_LOADOUT"], "web");
}

#[cfg(unix)]
#[test]
fn without_an_agent_besides_cyber_on_path_the_launcher_exits_127() {
    let w = World::new(true);
    let only = w._dir.path().join("only-cyber");
    fs::create_dir_all(&only).unwrap();
    std::os::unix::fs::symlink(CYBER, only.join("claude")).unwrap();
    let o = w
        .command(&["claude", "--loadout", "web"])
        .env("PATH", format!("{}:/usr/bin:/bin", only.display()))
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(127));
    assert_eq!(err(&o), "cyber: no claude on PATH besides cyber\n");
    let o = w
        .command(&["codex"])
        .env("PATH", "/usr/bin:/bin")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(127));
    assert_eq!(err(&o), "cyber: no codex on PATH besides cyber\n");
}

#[test]
fn the_two_launchers_are_in_the_every_day_help_group() {
    let w = World::new(true);
    let o = w.run(&["--help"]);
    let text = out(&o);
    let every_day = text
        .split("Every day:")
        .nth(1)
        .and_then(|t| t.split("\n\n").next())
        .unwrap();
    for name in ["claude", "codex", "loadout"] {
        assert!(
            every_day.lines().any(|l| l.trim_start().starts_with(name)),
            "{name} in\n{every_day}"
        );
    }
}

struct Hook<'a> {
    w: &'a World,
    ws: PathBuf,
}

impl<'a> Hook<'a> {
    fn new(w: &'a World) -> Hook<'a> {
        let ws = w.user.join("ws");
        put(
            &ws.join("notes/START HERE.md"),
            "# Start here\n\nRead me.\n",
        );
        let ws_arg = ws.display().to_string();
        let o = w
            .command(&[
                "init",
                "--workspace",
                &ws_arg,
                "--notes-dir",
                "notes",
                "--entry-note",
                "notes/START HERE.md",
            ])
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", err(&o));
        Hook { w, ws }
    }

    fn run(&self, args: &[&str], input: Value, extra: &[(&str, String)]) -> Output {
        let mut cmd = self.w.command(args);
        cmd.current_dir(&self.w.user)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (k, v) in extra {
            cmd.env(k, v);
        }
        let mut input = input;
        input["cwd"] = self.ws.display().to_string().into();
        let mut child = cmd.spawn().unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.to_string().as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert_eq!(err(&out), "");
        out
    }

    fn lines(&self) -> Vec<Value> {
        let Ok(entries) = fs::read_dir(self.w.home.join("logs")) else {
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
}

fn launched_vars(launched: &str, hash: &str) -> Vec<(&'static str, String)> {
    vec![
        ("CYBER_LAUNCHED", launched.to_owned()),
        ("CYBER_LOADOUT", "web".to_owned()),
        ("CYBER_LOADOUT_HASH", hash.to_owned()),
        ("CYBER_LOADOUT_VIA", "profile".to_owned()),
    ]
}

#[test]
fn no_hook_logs_a_loadout_key_when_no_loadout_is_in_use() {
    let w = World::new(true);
    let hook = Hook::new(&w);
    for (agent, session) in [("claude-code", "plain-c"), ("codex", "plain-x")] {
        let agent_args: Vec<&str> = if agent == "claude-code" {
            vec![]
        } else {
            vec!["--agent", "codex"]
        };
        for (name, input) in [
            (
                "session-start",
                json!({"session_id": session, "hook_event_name": "SessionStart", "source": "startup"}),
            ),
            (
                "prompt",
                json!({"session_id": session, "hook_event_name": "UserPromptSubmit", "prompt": "do the thing"}),
            ),
            (
                "session-end",
                json!({"session_id": session, "hook_event_name": "SessionEnd", "reason": "other"}),
            ),
        ] {
            let mut args = vec!["hook", name];
            args.extend(&agent_args);
            let o = hook.run(&args, input, &[]);
            assert!(o.status.success());
        }
    }
    let lines = hook.lines();
    assert!(lines.len() >= 4, "{lines:?}");
    for line in &lines {
        for key in ["loadout", "loadout_hash", "loadout_via"] {
            assert!(line.get(key).is_none(), "{key} in {line}");
        }
    }
}

#[cfg(unix)]
#[test]
fn the_start_hook_logs_the_loadout_when_the_launcher_is_its_parent_or_grandparent() {
    let w = World::new(true);
    let hook = Hook::new(&w);
    let hash = "ab".repeat(32);
    let me = std::process::id().to_string();
    let input =
        |s: &str| json!({"session_id": s, "hook_event_name": "SessionStart", "source": "startup"});
    hook.run(
        &["hook", "session-start"],
        input("parent"),
        &launched_vars(&me, &hash),
    );
    let mut cmd = Command::new("/bin/sh");
    cmd.arg("-c")
        .arg("\"$@\"; exit 0")
        .arg("sh")
        .arg(CYBER)
        .args(["hook", "session-start"])
        .env_clear()
        .env("HOME", &w.user)
        .env("CYBER_HOME", &w.home)
        .env("PATH", w.path())
        .current_dir(&w.user)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    for (k, v) in launched_vars(&me, &hash) {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().unwrap();
    let mut body = input("grandparent");
    body["cwd"] = hook.ws.display().to_string().into();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(body.to_string().as_bytes())
        .unwrap();
    assert!(child.wait_with_output().unwrap().status.success());
    hook.run(
        &["hook", "session-start"],
        input("stranger"),
        &launched_vars("1", &hash),
    );
    hook.run(
        &["hook", "session-start"],
        input("far"),
        &launched_vars(&me, "not-a-hash"),
    );
    let lines = hook.lines();
    let of = |s: &str| {
        lines
            .iter()
            .find(|l| l["session"] == s)
            .unwrap_or_else(|| panic!("no line for {s} in {lines:?}"))
            .clone()
    };
    for s in ["parent", "grandparent"] {
        let line = of(s);
        assert_eq!(line["loadout"], "web", "{s}: {line}");
        assert_eq!(line["loadout_hash"], hash.as_str(), "{s}");
        assert_eq!(line["loadout_via"], "profile", "{s}");
    }
    for s in ["stranger", "far"] {
        let line = of(s);
        assert!(line.get("loadout").is_none(), "{s}: {line}");
        assert!(line.get("loadout_via").is_none(), "{s}: {line}");
    }
}

#[cfg(unix)]
#[test]
fn a_start_that_prints_nothing_still_counts_as_launched() {
    let w = World::new(true);
    let hook = Hook::new(&w);
    let hash = "cd".repeat(32);
    let me = std::process::id().to_string();
    let o = hook.run(
        &["hook", "session-start", "--rules-only"],
        json!({"session_id": "quiet", "hook_event_name": "SessionStart", "source": "startup"}),
        &launched_vars(&me, &hash),
    );
    assert!(o.status.success());
    let lines = hook.lines();
    let line = lines.iter().find(|l| l["session"] == "quiet").unwrap();
    assert_eq!(line["event"], "rules-only");
    assert_eq!(line["loadout"], "web");
    let o = hook.run(
        &["hook", "session-start", "--agent", "codex"],
        json!({"session_id": "quiet-x", "hook_event_name": "SessionStart", "source": "startup"}),
        &launched_vars(&me, &hash),
    );
    assert!(o.status.success());
    let lines = hook.lines();
    let line = lines
        .iter()
        .find(|l| l["session"] == "codex-quiet-x")
        .unwrap();
    assert_eq!(line["loadout_hash"], hash.as_str());
}

fn applied_record(w: &World, profile: &str, loadout: &str, hash: &str, skills: &[&str]) {
    let skills: Vec<Value> = skills
        .iter()
        .map(|s| json!({"skill": s, "before": null, "after": "off"}))
        .collect();
    let file = if profile == "default" {
        "claude-code-default.json".to_owned()
    } else {
        format!("claude-code-{profile}.json")
    };
    put(
        &w.home.join("skills-undo").join(file),
        &json!({
            "v": 2,
            "at": "2026-12-13T09:30:00Z",
            "agent": "claude-code",
            "profile": profile,
            "loadout": loadout,
            "hash": hash,
            "skills": skills,
            "added_parent": false,
        })
        .to_string(),
    );
}

fn start(
    hook: &Hook,
    session: &str,
    extra: &[(&str, String)],
    agent: &[&str],
    transcript: Option<&Path>,
) {
    let mut args = vec!["hook", "session-start"];
    args.extend(agent);
    let mut input =
        json!({"session_id": session, "hook_event_name": "SessionStart", "source": "startup"});
    if let Some(path) = transcript {
        input["transcript_path"] = path.display().to_string().into();
    }
    let o = hook.run(&args, input, extra);
    assert!(o.status.success());
}

fn line_of(hook: &Hook, session: &str) -> Value {
    hook.lines()
        .into_iter()
        .find(|l| l["session"] == session)
        .unwrap_or_else(|| panic!("no line for {session}"))
}

#[test]
fn the_start_hook_logs_the_applied_loadout_from_the_profiles_record_as_apply() {
    let w = World::new(true);
    let hook = Hook::new(&w);
    let hash = "ef".repeat(32);
    applied_record(&w, "default", "web", &hash, &["longer"]);
    start(&hook, "applied", &[], &[], None);
    let line = line_of(&hook, "applied");
    assert_eq!(line["loadout"], "web", "{line}");
    assert_eq!(line["loadout_hash"], hash.as_str());
    assert_eq!(line["loadout_via"], "apply");
    let other = w.user.join(".claude-work/projects/p/s.jsonl");
    start(&hook, "elsewhere", &[], &[], Some(&other));
    let line = line_of(&hook, "elsewhere");
    assert!(line.get("loadout").is_none(), "another profile: {line}");
    assert!(line.get("loadout_via").is_none(), "{line}");
    start(&hook, "codex", &[], &["--agent", "codex"], None);
    let line = line_of(&hook, "codex-codex");
    assert!(line.get("loadout").is_none(), "{line}");
}

#[cfg(unix)]
#[test]
fn the_launchers_variables_win_over_the_applied_record_and_a_stranger_gets_the_record() {
    let w = World::new(true);
    let hook = Hook::new(&w);
    let applied = "ef".repeat(32);
    let launched = "ab".repeat(32);
    applied_record(&w, "default", "ios", &applied, &["longer"]);
    let me = std::process::id().to_string();
    start(&hook, "near", &launched_vars(&me, &launched), &[], None);
    let line = line_of(&hook, "near");
    assert_eq!(line["loadout"], "web");
    assert_eq!(line["loadout_hash"], launched.as_str());
    assert_eq!(line["loadout_via"], "profile");
    start(&hook, "far", &launched_vars("1", &launched), &[], None);
    let line = line_of(&hook, "far");
    assert_eq!(line["loadout"], "ios");
    assert_eq!(line["loadout_hash"], applied.as_str());
    assert_eq!(line["loadout_via"], "apply");
}

#[test]
fn a_one_skill_record_or_a_bad_loadout_record_labels_no_session() {
    let w = World::new(true);
    let hook = Hook::new(&w);
    put(
        &w.home.join("skills-undo/claude-code-default.json"),
        r#"{"at": "2026-12-10T14:02:30Z", "agent": "claude-code", "profile": "default", "skill": "design", "before": null, "after": "off", "added_parent": false}"#,
    );
    start(&hook, "one-skill", &[], &[], None);
    assert!(line_of(&hook, "one-skill").get("loadout").is_none());
    put(
        &w.home.join("skills-undo/claude-code-default.json"),
        r#"{"v": 2, "loadout": "web"}"#,
    );
    start(&hook, "bad", &[], &[], None);
    assert!(line_of(&hook, "bad").get("loadout").is_none());
}

fn applied_world() -> World {
    let w = World::new(false);
    w.files();
    put(
        &w.user.join(".claude/settings.json"),
        "{\n  \"skillOverrides\": {\n    \"longer\": \"off\",\n    \"design\": \"off\",\n    \"ops-tool\": \"off\"\n  }\n}\n",
    );
    applied_record(
        &w,
        "default",
        "ios",
        &"cd".repeat(32),
        &["longer", "design"],
    );
    w
}

#[test]
fn the_launcher_passes_on_only_for_skills_the_applied_record_switched_off() {
    let w = applied_world();
    let o = w.run(&["claude", "--loadout", "web", "-p", "x"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let seen = w.seen();
    assert_eq!(
        seen.args,
        [
            "--settings",
            r#"{"skillOverrides":{"design":"on","longer":"off"}}"#,
            "-p",
            "x"
        ]
    );
    assert_eq!(seen.env["CYBER_LOADOUT"], "web");
    let shown = Command::new(CYBER)
        .args(["loadout", "show", "web", "--json"])
        .env_clear()
        .env("HOME", &w.user)
        .env("CYBER_HOME", &w.home)
        .current_dir(&w.project)
        .output()
        .unwrap();
    let shown: Value = serde_json::from_slice(&shown.stdout).unwrap();
    assert_eq!(
        shown["command"],
        json!([
            "claude",
            "--settings",
            r#"{"skillOverrides":{"design":"on","longer":"off"}}"#
        ])
    );
}

#[test]
fn a_skill_the_person_turned_off_themselves_stays_off_in_an_applied_profile() {
    let w = applied_world();
    let o = w.run(&["claude", "--loadout", "web"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let args = w.seen().args;
    assert!(!args[1].contains("ops-tool"), "{args:?}");
}

#[test]
fn in_a_profile_with_no_applied_loadout_the_launcher_passes_no_on() {
    let w = World::new(false);
    w.files();
    put(
        &w.user.join(".claude/settings.json"),
        "{\n  \"skillOverrides\": {\n    \"design\": \"off\"\n  }\n}\n",
    );
    let o = w.run(&["claude", "--loadout", "web"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert_eq!(
        w.seen().args,
        ["--settings", r#"{"skillOverrides":{"longer":"off"}}"#]
    );
}

fn now() -> OffsetDateTime {
    OffsetDateTime::now_utc()
}

fn index_session(w: &World, id: &str, tool: Tool, path: &Path, ts: OffsetDateTime) {
    let mut index = Index::open(&w.home, true).unwrap();
    let turn = |ordinal: u32, role: Role, ts: OffsetDateTime| Turn {
        ordinal,
        role,
        ts,
        tool_name: None,
        text: redact("a synthetic turn"),
    };
    let source = SessionSource {
        id,
        tool,
        transcript_path: path,
        file_hash: id,
    };
    index
        .replace_session(
            &source,
            &[
                turn(0, Role::User, ts),
                turn(1, Role::Assistant, ts + Duration::minutes(1)),
            ],
        )
        .unwrap();
}

fn log_start(w: &World, agent: &str, id: &str, at: OffsetDateTime, loadout: Option<(&str, &str)>) {
    let mut run = HookRun::new(at, agent, id, Event::Start);
    run.source = Some("startup".to_owned());
    if let Some((name, hash)) = loadout {
        run.loadout = Some(name.to_owned());
        run.loadout_hash = Some(hash.to_owned());
        run.loadout_via = Some(LoggedLoadoutVia::Flag);
    }
    hook_log::append(&w.home, &run, true);
}

fn shown_hash(w: &World, agent: &str) -> String {
    let o = w.run(&["loadout", "show", "web", "--agent", agent, "--json"]);
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    v["hash"].as_str().unwrap().to_owned()
}

fn claude_transcript(w: &World, id: &str, listing: Option<&str>) -> PathBuf {
    let path = w.user.join(format!(".claude/projects/p/{id}.jsonl"));
    let mut lines = vec![json!({"type": "user", "sessionId": id}).to_string()];
    if let Some(listing) = listing {
        lines.push(
            json!({"type": "attachment", "sessionId": id,
                   "attachment": {"type": "skill_listing", "content": listing}})
            .to_string(),
        );
    }
    put(&path, &(lines.join("\n") + "\n"));
    path
}

fn codex_transcript(w: &World, id: &str, body: Option<&str>) -> PathBuf {
    let path = w.user.join(format!(".codex/sessions/rollout-{id}.jsonl"));
    let mut lines = vec![
        json!({"type": "session_meta", "timestamp": "2026-12-01T08:00:00.000Z",
                                 "payload": {"id": id, "cwd": "/work/app"}})
        .to_string(),
    ];
    if let Some(body) = body {
        lines.push(
            json!({"type": "turn_context", "timestamp": "2026-12-01T08:00:01.000Z",
                   "payload": {"state": {"host_skills": {"body": body}}}})
            .to_string(),
        );
    }
    put(&path, &(lines.join("\n") + "\n"));
    path
}

#[test]
fn xray_shows_the_sessions_loadout_its_short_hash_and_how_it_was_chosen() {
    let w = World::new(true);
    w.files();
    let hash = shown_hash(&w, "claude");
    let path = claude_transcript(&w, "x1", None);
    index_session(&w, "x1", Tool::ClaudeCode, &path, now());
    log_start(&w, "claude-code", "x1", now(), Some(("web", &hash)));
    let o = w.run(&["xray", "x1"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let line = format!("loadout: web ({}, flag)", &hash[..12]);
    assert!(out(&o).lines().any(|l| l == line), "{}", out(&o));
    let o = w.run(&["xray", "x1", "--json"]);
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(
        v["loadout"],
        json!({"name": "web", "hash": &hash[..12], "via": "flag"})
    );
    let path = claude_transcript(&w, "x2", None);
    index_session(&w, "x2", Tool::ClaudeCode, &path, now());
    log_start(&w, "claude-code", "x2", now(), None);
    let o = w.run(&["xray", "x2"]);
    assert!(!out(&o).contains("loadout:"), "{}", out(&o));
    let o = w.run(&["xray", "x2", "--json"]);
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(v.get("loadout").is_none());
}

fn check(w: &World, id: &str) -> (Option<i32>, Value, String) {
    let o = w.run(&["loadout", "check", id, "--json"]);
    let v = serde_json::from_slice(&o.stdout).unwrap_or(Value::Null);
    (o.status.code(), v, err(&o))
}

#[test]
fn check_passes_when_the_listing_holds_exactly_what_the_loadout_keeps() {
    let w = World::new(true);
    w.files();
    let hash = shown_hash(&w, "claude");
    let listing = "- design: Visual design\n- ops-tool: Operations\n- plugin:review: A plugin skill\n- something-else: Name differs\n- local: Here\n";
    let path = claude_transcript(&w, "c1", Some(listing));
    index_session(&w, "c1", Tool::ClaudeCode, &path, now());
    log_start(&w, "claude-code", "c1", now(), Some(("web", &hash)));
    let (code, v, said) = check(&w, "c1");
    assert_eq!(code, Some(0), "{said}");
    assert!(!said.contains("compared with"), "{said}");
    assert_eq!(v["v"], 1);
    assert_eq!(v["session"], "c1");
    assert_eq!(v["agent"], "claude-code");
    assert_eq!(v["loadout"], "web");
    assert_eq!(v["expected_hash"], hash.as_str());
    assert_eq!(v["result"], "pass");
    assert_eq!(v["unexpected"], json!([]));
    assert_eq!(v["absent"], json!([]));
    assert_eq!(
        v["listed"],
        json!([
            "design",
            "ops-tool",
            "plugin:review",
            "something-else",
            "local"
        ])
    );
    let o = w.run(&["loadout", "check", "c1"]);
    assert_eq!(o.status.code(), Some(0));
    assert!(out(&o).contains("result: pass"), "{}", out(&o));
}

#[test]
fn check_names_a_hidden_skill_that_was_listed_and_a_kept_one_that_was_not() {
    let w = World::new(true);
    w.files();
    let hash = shown_hash(&w, "claude");
    let path = claude_transcript(
        &w,
        "c2",
        Some("- design: Visual\n- longer: Should be hidden\n"),
    );
    index_session(&w, "c2", Tool::ClaudeCode, &path, now());
    log_start(&w, "claude-code", "c2", now(), Some(("web", &hash)));
    let (code, v, _) = check(&w, "c2");
    assert_eq!(code, Some(1));
    assert_eq!(v["result"], "mismatch");
    assert_eq!(v["unexpected"], json!(["longer"]));
    assert_eq!(v["absent"], json!(["ops-tool"]));
    let o = w.run(&["loadout", "check", "c2"]);
    assert_eq!(o.status.code(), Some(1));
    let text = out(&o);
    assert!(text.contains("result: mismatch"), "{text}");
    assert!(
        text.contains("Listed but hidden by the loadout (1):\n  longer\n"),
        "{text}"
    );
    assert!(
        text.contains("Kept by the loadout but not listed (1):\n  ops-tool\n"),
        "{text}"
    );
}

#[test]
fn check_exits_2_when_the_listing_cannot_be_read_and_never_passes_it() {
    let w = World::new(true);
    w.files();
    let hash = shown_hash(&w, "claude");
    let path = claude_transcript(&w, "c3", None);
    index_session(&w, "c3", Tool::ClaudeCode, &path, now());
    log_start(&w, "claude-code", "c3", now(), Some(("web", &hash)));
    let (code, v, said) = check(&w, "c3");
    assert_eq!(code, Some(2));
    assert_eq!(v["result"], "unreadable");
    assert_eq!(v["listed"], json!([]));
    assert!(
        said.contains("skill_listing") && said.contains("nothing was compared"),
        "{said}"
    );
    let path = claude_transcript(&w, "c4", Some("- design: x\n"));
    index_session(&w, "c4", Tool::ClaudeCode, &path, now());
    log_start(&w, "claude-code", "c4", now(), None);
    let (code, _, said) = check(&w, "c4");
    assert_eq!(code, Some(2));
    assert!(said.contains("no loadout"), "{said}");
}

#[test]
fn check_says_when_it_compared_with_a_loadout_that_changed_since_the_session() {
    let w = World::new(true);
    w.files();
    let path = claude_transcript(&w, "c5", Some("- design: x\n- ops-tool: y\n"));
    index_session(&w, "c5", Tool::ClaudeCode, &path, now());
    log_start(
        &w,
        "claude-code",
        "c5",
        now(),
        Some(("web", &"0".repeat(64))),
    );
    let (code, v, said) = check(&w, "c5");
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(v["result"], "pass");
    assert!(
        said.contains("changed since this session") && said.contains("compared with today's list"),
        "{said}"
    );
    let o = w.run(&["loadout", "check", "c5"]);
    assert!(
        out(&o).contains("compared with today's list"),
        "{}",
        out(&o)
    );
}

#[test]
fn check_reads_a_codex_listing_too() {
    let w = World::new(true);
    w.files();
    let hash = shown_hash(&w, "codex");
    let body =
        "### Available skills\n- cx: (file: r1/cx/SKILL.md)\n- sys: (file: r2/sys/SKILL.md)\n";
    let path = codex_transcript(&w, "x1", Some(body));
    index_session(&w, "codex-x1", Tool::Codex, &path, now());
    log_start(&w, "codex", "codex-x1", now(), Some(("web", &hash)));
    let (code, v, said) = check(&w, "codex-x1");
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(v["agent"], "codex");
    assert_eq!(v["result"], "pass");
    assert_eq!(v["listed"], json!(["cx", "sys"]));
    let body = "### Available skills\n- cx: (file: r1/cx/SKILL.md)\n- cx-extra: (file: r1/cx-extra/SKILL.md)\n";
    let path = codex_transcript(&w, "x2", Some(body));
    index_session(&w, "codex-x2", Tool::Codex, &path, now());
    log_start(&w, "codex", "codex-x2", now(), Some(("web", &hash)));
    let (code, v, _) = check(&w, "codex-x2");
    assert_eq!(code, Some(1));
    assert_eq!(v["unexpected"], json!(["cx-extra"]));
    let path = codex_transcript(&w, "x3", None);
    index_session(&w, "codex-x3", Tool::Codex, &path, now());
    log_start(&w, "codex", "codex-x3", now(), Some(("web", &hash)));
    let (code, v, said) = check(&w, "codex-x3");
    assert_eq!(code, Some(2));
    assert_eq!(v["result"], "unreadable");
    assert!(said.contains("host_skills"), "{said}");
}

#[test]
fn doctor_names_an_agent_on_path_older_than_the_launcher_needs_only_when_loadouts_are_in_use() {
    let w = World::new(true);
    let rows = |w: &World| -> Vec<String> {
        let o = w.command(&["doctor"]).output().unwrap();
        out(&o)
            .lines()
            .filter(|l| l.contains(" on PATH | "))
            .map(str::to_owned)
            .collect()
    };
    assert!(rows(&w).is_empty());
    w.files();
    exe(
        &w.bin.join("claude"),
        "#!/bin/sh\necho '2.1.100 (Claude Code)'\n",
    );
    exe(
        &w.bin.join("codex"),
        "#!/bin/sh\necho 'codex-cli 0.174.9'\n",
    );
    let found = rows(&w);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found[0].starts_with("claude on PATH | warn | Claude Code 2.1.100 at ")
            && found[0].contains("is older than 2.1.129"),
        "{}",
        found[0]
    );
    assert!(
        found[1].starts_with("codex on PATH | warn | Codex 0.174.9 at ")
            && found[1].contains("is older than 0.177.3"),
        "{}",
        found[1]
    );
    exe(
        &w.bin.join("claude"),
        "#!/bin/sh\necho '2.1.346 (Claude Code)'\n",
    );
    exe(
        &w.bin.join("codex"),
        "#!/bin/sh\necho 'codex-cli 0.177.3'\n",
    );
    let found = rows(&w);
    assert!(
        found[0].starts_with("claude on PATH | ok | Claude Code 2.1.346 at "),
        "{}",
        found[0]
    );
    assert!(
        found[1].starts_with("codex on PATH | ok | Codex 0.177.3 at "),
        "{}",
        found[1]
    );
    exe(&w.bin.join("codex"), "#!/bin/sh\necho 'something else'\n");
    let found = rows(&w);
    assert!(
        found[1].starts_with("codex on PATH | warn | "),
        "{}",
        found[1]
    );
    assert!(
        found[1].contains("did not say a version cyber can read"),
        "{}",
        found[1]
    );
}

#[test]
fn stats_skills_groups_loads_by_the_loadout_the_hook_log_names() {
    let w = World::new(true);
    let stamp = now()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    let call = |session: &str, skill: &str| {
        json!({"type": "assistant", "sessionId": session, "timestamp": stamp,
               "message": {"role": "assistant", "content": [
                   {"type": "tool_use", "id": "t", "name": "Skill", "input": {"skill": skill}}]}})
        .to_string()
    };
    put(
        &w.user.join(".claude/projects/p/s-web.jsonl"),
        &(call("s-web", "design") + "\n"),
    );
    put(
        &w.user.join(".claude/projects/p/s-plain.jsonl"),
        &(call("s-plain", "design") + "\n"),
    );
    log_start(
        &w,
        "claude-code",
        "s-web",
        now(),
        Some(("web", &"ef".repeat(32))),
    );
    log_start(&w, "claude-code", "s-plain", now(), None);
    let o = w.run(&["stats", "skills", "--json"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["sessions_with_loadout"], 1);
    assert_eq!(v["sessions_without"], 1);
    let loads = v["loads"].as_array().unwrap();
    assert!(
        loads.contains(
            &json!({"skill": "design", "loadout": "web", "agent_loads": 1, "person_loads": 0})
        ),
        "{loads:?}"
    );
    assert!(
        loads.contains(
            &json!({"skill": "design", "loadout": Value::Null, "agent_loads": 1, "person_loads": 0})
        ),
        "{loads:?}"
    );
}

impl World {
    fn shop(&self) -> PathBuf {
        installed_fixture::guard(&self.user.join(".claude"));
        installed_fixture::install(&self.home, "shop", &["feel", "frontend"]).dir
    }
}

#[test]
fn an_installed_loadout_starts_claude_with_its_plugin_folder_and_the_installed_variable() {
    let w = World::new(true);
    w.files();
    let dir = w.shop();
    let o = w.run(&["claude", "--loadout", "shop", "--resume", "abc"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert_eq!(
        err(&o),
        "cyber: shop: 3 skills on (2 installed), 2 hidden, 3 visible (project: 1, name differs: 1, plugin: 1)\n"
    );
    let seen = w.seen();
    assert_eq!(
        seen.args,
        [
            "--plugin-dir",
            dir.join("plugin").to_str().unwrap(),
            "--settings",
            r#"{"skillOverrides":{"design":"off","longer":"off"}}"#,
            "--resume",
            "abc"
        ]
    );
    assert_eq!(seen.env["CYBER_INSTALLED"], "shop");
    assert_eq!(seen.env["CYBER_LOADOUT"], "shop");
    assert_eq!(seen.env["CYBER_LOADOUT_VIA"], "flag");
    assert_eq!(seen.env["CYBER_LOADOUT_HASH"].len(), 64);
}

#[test]
fn a_loadout_that_is_not_installed_leaves_the_installed_variable_unset() {
    let w = World::new(true);
    w.files();
    w.shop();
    let o = w.run(&["claude", "--loadout", "web"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(!w.seen().env.contains_key("CYBER_INSTALLED"));
    let o = w.run(&["claude", "--loadout", "none"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(!w.seen().env.contains_key("CYBER_INSTALLED"));
}

#[test]
fn an_installed_loadout_fails_open_without_the_guard_after_an_edit_and_on_codex() {
    let w = World::new(true);
    w.files();
    let dir = w.shop();
    let guard = w.user.join(".claude/settings.json");
    let kept = fs::read_to_string(&guard).unwrap();
    fs::remove_file(&guard).unwrap();
    fails_open(
        &w,
        &["claude", "--loadout", "shop", "-p", "x"],
        "cyber: shop not applied: installed skills need the guard in this profile",
        "claude",
        &["-p", "x"],
    );
    fs::write(&guard, kept).unwrap();
    fs::write(dir.join("plugin/skills/feel/SKILL.md"), "edited\n").unwrap();
    fails_open(
        &w,
        &["claude", "--loadout", "shop"],
        "cyber: shop not applied: installed loadout shop changed on disk; cyber add shop reinstalls it",
        "claude",
        &[],
    );
    fails_open(
        &w,
        &["codex", "--loadout", "shop", "exec"],
        "cyber: shop not applied: installed loadouts are claude code only",
        "codex",
        &["exec"],
    );
    put(
        &w.home.join("loadouts/shop.toml"),
        "protocol = \"CYBER_V1\"\ninstincts = [\"design\"]\n",
    );
    fails_open(
        &w,
        &["claude", "--loadout", "shop"],
        "cyber: shop not applied: two loadouts named shop: yours and an installed one",
        "claude",
        &[],
    );
}

fn launched_hash(w: &World) -> String {
    let o = w.run(&["claude", "--loadout", "shop", "--quiet"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    w.seen().env["CYBER_LOADOUT_HASH"].clone()
}

#[test]
fn check_reads_the_installed_skills_in_the_listing_as_the_loadouts() {
    let w = World::new(true);
    w.files();
    w.shop();
    let hash = launched_hash(&w);
    let listing = "- ops-tool: Operations\n- loadout-shop:feel: About feel\n- loadout-shop:frontend: About frontend\n- plugin:review: A plugin skill\n- something-else: Name differs\n- local: Here\n";
    let path = claude_transcript(&w, "i1", Some(listing));
    index_session(&w, "i1", Tool::ClaudeCode, &path, now());
    log_start(&w, "claude-code", "i1", now(), Some(("shop", &hash)));
    let (code, v, said) = check(&w, "i1");
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(v["result"], "pass");
    assert_eq!(v["expected_hash"], hash.as_str());
    assert_eq!(v["unexpected"], json!([]));
    assert_eq!(v["absent"], json!([]));

    let listing = "- ops-tool: Operations\n- loadout-shop:feel: About feel\n- loadout-shop:sneaky: Not installed\n- design: Should be hidden\n";
    let path = claude_transcript(&w, "i2", Some(listing));
    index_session(&w, "i2", Tool::ClaudeCode, &path, now());
    log_start(&w, "claude-code", "i2", now(), Some(("shop", &hash)));
    let (code, v, _) = check(&w, "i2");
    assert_eq!(code, Some(1));
    assert_eq!(v["result"], "mismatch");
    assert_eq!(v["absent"], json!(["loadout-shop:frontend"]));
    assert_eq!(v["unexpected"], json!(["design", "loadout-shop:sneaky"]));
}

#[test]
fn stats_skills_counts_an_installed_skill_under_its_own_name_and_the_loadout() {
    let w = World::new(true);
    w.files();
    w.shop();
    let hash = launched_hash(&w);
    let stamp = now()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    let call = json!({"type": "assistant", "sessionId": "s-shop", "timestamp": stamp,
        "message": {"role": "assistant", "content": [
            {"type": "tool_use", "id": "t", "name": "Skill", "input": {"skill": "loadout-shop:feel"}}]}})
    .to_string();
    put(
        &w.user.join(".claude/projects/p/s-shop.jsonl"),
        &(call + "\n"),
    );
    log_start(&w, "claude-code", "s-shop", now(), Some(("shop", &hash)));
    let o = w.run(&["stats", "skills", "--json"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    let loads = v["loads"].as_array().unwrap();
    assert!(
        loads.contains(
            &json!({"skill": "feel", "loadout": "shop", "agent_loads": 1, "person_loads": 0})
        ),
        "{loads:?}"
    );
}
