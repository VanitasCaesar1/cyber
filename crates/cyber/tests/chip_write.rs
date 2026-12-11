#![allow(clippy::disallowed_methods)]

use std::fs;
use std::path::{Path, PathBuf};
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

struct World {
    dir: tempfile::TempDir,
    home: PathBuf,
    from: PathBuf,
}

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let base = dir.path().canonicalize().unwrap();
        let home = base.join("cyber");
        fs::create_dir_all(home.join("chips")).unwrap();
        fs::write(home.join("chips/craft.md"), "# Craft\nold\n").unwrap();
        let from = base.join("new.md");
        fs::write(&from, "# Craft\nnew\n").unwrap();
        World { dir, home, from }
    }

    fn run(&self, args: &[&str], marker: Option<&str>) -> Output {
        let mut cmd = Command::new(CYBER);
        cmd.args(args)
            .env("CYBER_HOME", &self.home)
            .env("HOME", self.dir.path())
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
            fs::read_to_string(self.home.join("chips/craft.md")).unwrap(),
            "# Craft\nold\n"
        );
        assert!(!self.home.join("chips-undo").exists());
        assert!(!self.home.join("logs").exists());
        let names: Vec<_> = fs::read_dir(self.home.join("chips"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names, ["craft.md"]);
    }
}

fn err(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn out(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn commands(from: &Path) -> Vec<Vec<String>> {
    let from = from.display().to_string();
    let words = |w: &[&str]| w.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let mut write = words(&["chip", "write", "craft", "--from"]);
    write.push(from);
    vec![write, words(&["chip", "undo", "craft"])]
}

#[test]
fn both_commands_are_refused_under_each_agent_marker_and_write_nothing() {
    let w = World::new();
    for marker in MARKERS {
        for args in commands(&w.from) {
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let o = w.run(&args, Some(marker));
            assert_eq!(o.status.code(), Some(1), "{marker} {args:?}");
            let e = err(&o);
            assert!(
                e.contains(&format!(
                    "cyber chip {} is for the person, not an agent",
                    args[1]
                )) && e.contains(&format!("{marker} is set")),
                "{marker} {args:?}: {e}"
            );
            assert_eq!(out(&o), "", "{marker} {args:?}");
            w.untouched();
        }
    }
}

#[test]
fn both_commands_are_refused_without_a_terminal_and_name_the_reason() {
    let w = World::new();
    for args in commands(&w.from) {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let o = w.run(&args, None);
        assert_eq!(o.status.code(), Some(1), "{args:?}");
        let e = err(&o);
        assert!(
            e.contains("asks a question and needs a terminal on stdin and stdout"),
            "{e}"
        );
        assert_eq!(out(&o), "");
        w.untouched();
    }
}

#[test]
fn a_symlink_for_from_and_a_missing_chips_folder_change_nothing() {
    let w = World::new();
    let link = w.from.with_file_name("link.md");
    std::os::unix::fs::symlink(&w.from, &link).unwrap();
    let o = w.run(
        &["chip", "write", "craft", "--from", link.to_str().unwrap()],
        None,
    );
    assert_eq!(o.status.code(), Some(1));
    w.untouched();
    fs::remove_dir_all(w.home.join("chips")).unwrap();
    let o = w.run(
        &["chip", "write", "craft", "--from", w.from.to_str().unwrap()],
        None,
    );
    assert_eq!(o.status.code(), Some(1));
    assert!(!w.home.join("chips").exists());
}

#[test]
fn list_and_show_still_work_for_an_agent() {
    let w = World::new();
    let o = w.run(&["chip", "show", "craft"], Some("CLAUDECODE"));
    assert!(o.status.success());
    assert!(out(&o).contains("cyber chip: craft"));
    let o = w.run(&["chip", "list"], Some("CLAUDECODE"));
    assert!(o.status.success());
}

#[test]
fn the_help_says_write_and_undo_are_for_the_person_and_ask() {
    let w = World::new();
    for args in [["chip", "write", "--help"], ["chip", "undo", "--help"]] {
        let h = out(&w.run(&args, None));
        assert!(
            h.contains("For you, at a terminal: it shows the change and asks"),
            "{h}"
        );
    }
}

#[test]
fn chip_on_is_refused_under_each_agent_marker_and_without_a_terminal_and_makes_no_folder() {
    let w = World::new();
    fs::remove_dir_all(w.home.join("chips")).unwrap();
    for marker in MARKERS {
        let o = w.run(&["chip", "on"], Some(marker));
        assert_eq!(o.status.code(), Some(1), "{marker}");
        let e = err(&o);
        assert!(
            e.contains("cyber chip on is for the person, not an agent")
                && e.contains(&format!("{marker} is set")),
            "{marker}: {e}"
        );
        assert_eq!(out(&o), "", "{marker}");
        assert!(!w.home.join("chips").exists(), "{marker}");
    }
    let o = w.run(&["chip", "on"], None);
    assert_eq!(o.status.code(), Some(1));
    assert!(
        err(&o).contains("asks a question and needs a terminal on stdin and stdout"),
        "{}",
        err(&o)
    );
    assert_eq!(out(&o), "");
    assert!(!w.home.join("chips").exists());
}
