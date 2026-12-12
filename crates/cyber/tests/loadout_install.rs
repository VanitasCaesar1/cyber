#![allow(clippy::disallowed_methods)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::Value;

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
    _dir: tempfile::TempDir,
    home: PathBuf,
    user: PathBuf,
    folder: PathBuf,
}

fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let base = dir.path().canonicalize().unwrap();
        let home = base.join("cyber");
        let user = base.join("user");
        let folder = base.join("not-a-workspace");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&user).unwrap();
        fs::create_dir_all(&folder).unwrap();
        fs::write(home.join("config.toml"), "exclude_roots = []\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&home, fs::Permissions::from_mode(0o700)).unwrap();
        }
        World {
            _dir: dir,
            home,
            user,
            folder,
        }
    }

    fn run(&self, args: &[&str]) -> Output {
        self.run_with(args, &[])
    }

    fn run_with(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        let mut command = Command::new(CYBER);
        command.args(args);
        for marker in MARKERS {
            command.env_remove(marker);
        }
        for (key, value) in env {
            command.env(key, value);
        }
        command
            .current_dir(&self.folder)
            .env("CYBER_HOME", &self.home)
            .env("HOME", &self.user)
            .env_remove("CLAUDE_CONFIG_DIR")
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn plant(&self, name: &str) -> PathBuf {
        let dir = self.home.join("installed/loadouts").join(name);
        put(
            &dir.join("loadout.toml"),
            "protocol = \"CYBER_V1\"\ndescription = \"A planted loadout.\"\ninstincts = [\"design\", \"writing\"]\n",
        );
        put(
            &dir.join("instincts/design/instinct.toml"),
            "protocol = \"CYBER_V1\"\nskills = [\"swatch\"]\n",
        );
        put(
            &dir.join("instincts/writing/instinct.toml"),
            "protocol = \"CYBER_V1\"\nskills = [\"outline\", \"tone\"]\n",
        );
        dir
    }

    fn untouched(&self) {
        assert!(!self.home.join("installed").exists(), "installed/ was made");
        assert!(!self.home.join("logs").exists(), "a log was written");
        assert!(!self.folder.join(".cyber").exists(), "a workspace was made");
    }
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn a_bare_name_the_build_does_not_list_is_refused_outside_a_workspace() {
    let w = World::new();
    let o = w.run(&["add", "ghost"]);
    assert_eq!(o.status.code(), Some(1), "{}", err(&o));
    assert_eq!(
        out(&o),
        "no first-party loadout named ghost; first-party loadouts: web, ios, backend, data, writing\n"
    );
    assert_eq!(err(&o), "");
    w.untouched();
}

#[test]
fn dry_run_is_for_packs() {
    let w = World::new();
    let o = w.run(&["add", "web", "--dry-run"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(err(&o), "cyber: --dry-run is for packs\n");
    assert_eq!(out(&o), "");
    w.untouched();
}

#[test]
fn a_bare_name_with_a_registry_still_means_a_pack() {
    let w = World::new();
    let index = w.folder.join("index.json");
    fs::write(&index, "{}").unwrap();
    let o = w.run(&["add", "web", "--registry", index.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(1));
    assert!(!err(&o).contains("loadout"), "{}", err(&o));
    assert!(!out(&o).contains("first-party"), "{}", out(&o));
}

#[test]
fn list_and_show_name_an_installed_loadout_whose_receipt_is_gone() {
    let w = World::new();
    w.plant("ghost");
    let o = w.run(&["loadout", "list", "--json"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let got: Value = serde_json::from_str(&out(&o)).unwrap();
    let loadouts = got["loadouts"].as_array().unwrap();
    assert_eq!(loadouts.len(), 6, "{got}");
    let ghost = &loadouts[5];
    assert_eq!(ghost["name"], "ghost");
    assert_eq!(ghost["state"], "installed");
    assert_eq!(ghost["installed"], Value::Null);
    assert!(ghost["problem"]
        .as_str()
        .unwrap()
        .starts_with("installed loadout ghost changed on disk (origin.json is missing)"));

    let text = out(&w.run(&["loadout", "list"]));
    assert!(text.contains("First-party loadouts (6)\n"), "{text}");
    assert!(text.contains("  ghost    installed"), "{text}");
    assert!(
        text.contains("problem: installed loadout ghost changed on disk"),
        "{text}"
    );

    let o = w.run(&["loadout", "show", "ghost"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let text = out(&o);
    assert!(text.starts_with("ghost (installed)\n"), "{text}");
    assert!(text.contains("A planted loadout.\n"), "{text}");
    assert!(
        text.contains("Instincts (2):\n  design: swatch\n  writing: outline, tone\n"),
        "{text}"
    );
    assert!(text.contains("Skills: 3\n"), "{text}");
    assert!(
        text.contains("Problem: installed loadout ghost changed on disk"),
        "{text}"
    );

    let o = w.run(&["loadout", "show", "ghost", "--json"]);
    let got: Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(got["state"], "installed");
    assert_eq!(got["status"], "broken");
    assert_eq!(got["skills"], 3);
    assert_eq!(got["instincts"][1]["name"], "writing");
    assert_eq!(
        got["instincts"][1]["skills"],
        serde_json::json!(["outline", "tone"])
    );
}

#[test]
fn remove_is_for_the_person_at_a_terminal_and_removes_nothing_otherwise() {
    let w = World::new();
    let dir = w.plant("web");
    let o = w.run(&["loadout", "remove", "web"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(
        err(&o).starts_with("cyber loadout remove asks a question and needs a terminal"),
        "{}",
        err(&o)
    );
    let o = w.run_with(&["loadout", "remove", "web"], &[("CLAUDECODE", "1")]);
    assert_eq!(o.status.code(), Some(1));
    assert!(
        err(&o).starts_with("cyber loadout remove is for the person, not an agent"),
        "{}",
        err(&o)
    );
    assert!(dir.join("loadout.toml").is_file());
    assert!(!w.home.join("logs").exists());
}
