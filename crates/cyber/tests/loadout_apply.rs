#![allow(clippy::disallowed_methods)]

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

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

const SETTINGS: &str = "{\n  \"model\": \"opus\"\n}\n";

struct World {
    _dir: tempfile::TempDir,
    home: PathBuf,
    user: PathBuf,
}

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let base = dir.path().canonicalize().unwrap();
        let user = base.join("user");
        let home = base.join("cyber");
        fs::create_dir_all(home.join("loadouts")).unwrap();
        fs::create_dir_all(home.join("instincts")).unwrap();
        fs::write(
            home.join("loadouts/web.toml"),
            "protocol = \"CYBER_V1\"\ninstincts = [\"one\"]\n",
        )
        .unwrap();
        fs::write(
            home.join("instincts/one.toml"),
            "protocol = \"CYBER_V1\"\nskills = [\"design\"]\n",
        )
        .unwrap();
        for name in ["design", "other"] {
            let skill = user.join(format!(".claude/skills/{name}"));
            fs::create_dir_all(&skill).unwrap();
            fs::write(skill.join("SKILL.md"), "---\ndescription: A skill\n---\n").unwrap();
        }
        fs::write(user.join(".claude/settings.json"), SETTINGS).unwrap();
        let claude = user.join(".local/bin/claude");
        fs::create_dir_all(claude.parent().unwrap()).unwrap();
        fs::write(&claude, "#!/bin/sh\necho \"2.1.340 (Claude Code)\"\n").unwrap();
        fs::set_permissions(&claude, fs::Permissions::from_mode(0o755)).unwrap();
        World {
            _dir: dir,
            home,
            user,
        }
    }

    fn run(&self, args: &[&str], marker: Option<&str>) -> Output {
        let mut cmd = Command::new(CYBER);
        cmd.args(args)
            .env("CYBER_HOME", &self.home)
            .env("HOME", &self.user)
            .env_remove("CLAUDE_CONFIG_DIR")
            .stdin(Stdio::null());
        for m in MARKERS {
            cmd.env_remove(m);
        }
        if let Some(m) = marker {
            cmd.env(m, "1");
        }
        cmd.output().unwrap()
    }

    fn untouched(&self) {
        assert_eq!(
            fs::read_to_string(self.user.join(".claude/settings.json")).unwrap(),
            SETTINGS
        );
        assert!(!self.home.join("skills-undo").exists());
        assert!(!self.home.join("logs").exists());
    }
}

fn err(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

const COMMANDS: [(&str, &[&str]); 2] = [
    (
        "cyber loadout apply",
        &["loadout", "apply", "web", "--profile", "default"],
    ),
    (
        "cyber loadout apply --undo",
        &["loadout", "apply", "--undo", "--profile", "default"],
    ),
];

#[test]
fn both_forms_are_refused_under_each_agent_marker_and_write_nothing() {
    let w = World::new();
    for marker in MARKERS {
        for (command, args) in COMMANDS {
            let o = w.run(args, Some(marker));
            assert_eq!(o.status.code(), Some(1), "{marker} {args:?}");
            let e = err(&o);
            assert!(
                e.contains(&format!("{command} is for the person, not an agent"))
                    && e.contains(&format!("{marker} is set")),
                "{marker} {args:?}: {e}"
            );
            assert!(o.stdout.is_empty(), "{marker} {args:?}");
            w.untouched();
        }
    }
}

#[test]
fn both_forms_are_refused_without_a_terminal_and_name_the_reason() {
    let w = World::new();
    for (_, args) in COMMANDS {
        let o = w.run(args, None);
        assert_eq!(o.status.code(), Some(1), "{args:?}");
        assert!(
            err(&o).contains("asks a question and needs a terminal on stdin and stdout"),
            "{}",
            err(&o)
        );
        assert!(o.stdout.is_empty());
        w.untouched();
    }
}

#[test]
fn the_arguments_are_a_loadout_or_undo_and_always_a_profile() {
    let w = World::new();
    for args in [
        &["loadout", "apply", "--profile", "default"][..],
        &["loadout", "apply", "web"][..],
        &["loadout", "apply", "web", "--undo", "--profile", "default"][..],
        &["loadout", "apply", "--undo"][..],
    ] {
        let o = w.run(args, None);
        assert_eq!(o.status.code(), Some(2), "{args:?}: {}", err(&o));
        w.untouched();
    }
}

#[test]
fn the_help_says_apply_is_for_the_person_and_asks() {
    let w = World::new();
    let o = w.run(&["loadout", "apply", "--help"], None);
    let text = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(text.contains("For you, at a terminal"), "{text}");
    assert!(text.contains("--undo"), "{text}");
    assert!(text.contains("--profile"), "{text}");
}
