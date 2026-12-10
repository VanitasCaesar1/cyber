//! The Claude Code plugin's session-start hook (`plugin/hooks/hooks.json`),
//! run through `sh` as Claude Code runs it, under a scratch `$HOME` so the
//! real `~/.hippo` and `~/.cyber` are never read. It finds the home by the
//! rule (`fixtures/rename/home-rule.json`, the table every resolver runs;
//! `docs/designs/rename.md`, The home), runs the path in that home's
//! `bin-path`, and otherwise looks for `hippo`, then `cyber`, on `PATH` and
//! in `~/.local/bin` and `~/.cargo/bin`. Each binary here is a stub that
//! prints which one ran and what it was asked.

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const ARGS: &str = "hook session-start --plugin";

fn read_json(rel: &str) -> Value {
    let path = Path::new(ROOT).join(rel);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap()
}

/// The shell command of the plugin's one SessionStart hook.
fn hook_command() -> String {
    let hooks = read_json("plugin/hooks/hooks.json");
    let list = hooks["hooks"]["SessionStart"].as_array().unwrap();
    assert_eq!(list.len(), 1);
    let inner = list[0]["hooks"].as_array().unwrap();
    assert_eq!(inner.len(), 1);
    assert_eq!(inner[0]["type"], "command");
    inner[0]["command"].as_str().unwrap().to_owned()
}

/// A stub binary that prints `label|<its arguments>`.
fn stub(path: &Path, label: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, format!("#!/bin/sh\necho '{label}|'\"$*\"\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

struct Run {
    status: i32,
    stdout: String,
    stderr: String,
}

/// Runs the hook with only what a case names in its environment.
fn run_hook(home: &Path, vars: &[(&str, String)], path: &str) -> Run {
    let out = Command::new("sh")
        .arg("-c")
        .arg(hook_command())
        .env_clear()
        .env("HOME", home)
        .env("PATH", path)
        .envs(vars.iter().map(|(k, v)| (*k, v)))
        .output()
        .unwrap();
    Run {
        status: out.status.code().unwrap(),
        stdout: String::from_utf8(out.stdout).unwrap(),
        stderr: String::from_utf8(out.stderr).unwrap(),
    }
}

/// Builds `folder` in the state a case of the table names.
fn build(folder: &Path, state: &str, other: &Path) {
    let touch = |rel: &str| {
        let path = folder.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "x").unwrap();
    };
    match state {
        "absent" => {}
        "empty" => fs::create_dir_all(folder).unwrap(),
        "chips" => fs::create_dir_all(folder.join("chips")).unwrap(),
        "index" => touch("index.sqlite"),
        "guard-check" => {
            touch("guard/compiled.json");
            fs::create_dir_all(folder.join("accepted")).unwrap();
        }
        "machine" => touch("guard/machine.toml"),
        "config" => touch("config.toml"),
        "link-to-cyber" => symlink(other, folder).unwrap(),
        other => panic!("unknown folder state {other}"),
    }
}

const SYSTEM_PATH: &str = "/usr/bin:/bin";

#[test]
fn the_hook_finds_the_home_by_the_table() {
    let table = read_json("fixtures/rename/home-rule.json");
    let cases = table["cases"].as_array().unwrap();
    assert!(cases.len() > 30, "the table is the proof; it shrank");
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let user = tmp.path().canonicalize().unwrap();
        let (hippo, cyber) = (user.join(".hippo"), user.join(".cyber"));
        build(&cyber, case["cyber"].as_str().unwrap(), &hippo);
        build(&hippo, case["hippo"].as_str().unwrap(), Path::new(".cyber"));

        // A stub in every folder the table can name, each saying which
        // folder's `bin-path` named it. A link and its target are one folder.
        let mut seen = BTreeSet::new();
        for dir in [
            &cyber,
            &hippo,
            &user.join("vars/one"),
            &user.join("vars/two"),
        ] {
            fs::create_dir_all(dir).unwrap();
            let real = dir.canonicalize().unwrap();
            if !seen.insert(real.clone()) {
                continue;
            }
            stub(&real.join("stub"), real.to_str().unwrap());
            fs::write(
                real.join("bin-path"),
                format!("{}\n", real.join("stub").display()),
            )
            .unwrap();
        }

        let at = |key: &str| {
            case[key]
                .as_str()
                .map(|v| v.replace("$HOME", user.to_str().unwrap()))
        };
        let mut vars: Vec<(&str, String)> = Vec::new();
        for (name, key) in [("CYBER_HOME", "cyber_home"), ("HIPPO_HOME", "hippo_home")] {
            if let Some(v) = at(key) {
                vars.push((name, v));
            }
        }

        let run = run_hook(&user, &vars, SYSTEM_PATH);
        let want: PathBuf = PathBuf::from(at("home").unwrap()).canonicalize().unwrap();
        assert_eq!(run.status, 0, "{name}");
        assert_eq!(run.stderr, "", "{name}");
        assert_eq!(
            run.stdout,
            format!("{}|{ARGS}\n", want.display()),
            "{name}: the hook ran the binary named in the chosen home"
        );
    }
}

/// A scratch `$HOME` with each place a binary can be looked for.
struct Scratch {
    _dir: tempfile::TempDir,
    home: PathBuf,
}

impl Scratch {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        Scratch { _dir: dir, home }
    }

    fn bin(&self, rel: &str) -> PathBuf {
        self.home.join(rel)
    }

    fn path(&self) -> String {
        format!("{}:{SYSTEM_PATH}", self.bin("on-path").display())
    }

    fn hook(&self) -> String {
        let run = run_hook(&self.home, &[], &self.path());
        assert_eq!((run.status, run.stderr.as_str()), (0, ""));
        run.stdout
    }
}

#[test]
fn without_a_bin_path_it_looks_for_hippo_then_cyber() {
    let s = Scratch::new();
    assert_eq!(
        s.hook(),
        "",
        "no binary: nothing printed, and it still exits 0"
    );

    stub(&s.bin(".cargo/bin/cyber"), "cargo-cyber");
    assert_eq!(
        s.hook(),
        format!("cargo-cyber|{ARGS}\n"),
        "cyber in ~/.cargo/bin"
    );

    stub(&s.bin(".local/bin/hippo"), "local-hippo");
    assert_eq!(
        s.hook(),
        format!("local-hippo|{ARGS}\n"),
        "hippo in ~/.local/bin beats cyber in ~/.cargo/bin"
    );

    stub(&s.bin("on-path/cyber"), "path-cyber");
    assert_eq!(
        s.hook(),
        format!("local-hippo|{ARGS}\n"),
        "hippo anywhere beats cyber on PATH"
    );

    fs::remove_file(s.bin(".local/bin/hippo")).unwrap();
    assert_eq!(
        s.hook(),
        format!("path-cyber|{ARGS}\n"),
        "cyber on PATH beats cyber in ~/.cargo/bin"
    );

    stub(&s.bin("on-path/hippo"), "path-hippo");
    assert_eq!(s.hook(), format!("path-hippo|{ARGS}\n"), "hippo on PATH");
}

#[test]
fn a_usable_bin_path_beats_the_search_and_an_unusable_one_falls_through() {
    let s = Scratch::new();
    stub(&s.bin("on-path/hippo"), "path-hippo");
    // A new install: the home is ~/.cyber.
    let home_dir = s.bin(".cyber");
    fs::create_dir_all(&home_dir).unwrap();
    let write = |text: &str| fs::write(home_dir.join("bin-path"), text).unwrap();

    stub(&s.bin("elsewhere/hippo"), "named");
    write(&format!(
        "{}\nignored second line\n",
        s.bin("elsewhere/hippo").display()
    ));
    assert_eq!(s.hook(), format!("named|{ARGS}\n"));

    write("relative/hippo\n");
    assert_eq!(
        s.hook(),
        format!("path-hippo|{ARGS}\n"),
        "a relative path is not used"
    );
    write(&format!("{}\n", s.bin("gone").display()));
    assert_eq!(
        s.hook(),
        format!("path-hippo|{ARGS}\n"),
        "a missing file is not used"
    );
    fs::write(s.bin("plain"), "#!/bin/sh\n").unwrap();
    write(&format!("{}\n", s.bin("plain").display()));
    assert_eq!(
        s.hook(),
        format!("path-hippo|{ARGS}\n"),
        "a file that is not executable is not used"
    );
    write(&format!("{}\n", s.home.display()));
    assert_eq!(
        s.hook(),
        format!("path-hippo|{ARGS}\n"),
        "a folder is not used"
    );
}

#[test]
fn the_hook_writes_nothing_in_an_empty_home() {
    let s = Scratch::new();
    assert_eq!(s.hook(), "");
    let left: Vec<_> = fs::read_dir(&s.home).unwrap().collect();
    assert!(left.is_empty(), "the hook created {left:?}");
}
