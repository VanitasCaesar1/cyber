//! R3 of the rename (`docs/designs/rename.md`: The link, Upgrade path,
//! Rollback, and the tests that prove old installs keep working).
//!
//! Two kinds of test, all in a temporary `HOME` (the real `~/.hippo`,
//! `~/.cyber`, `~/.local/bin` and agents' settings are never touched):
//!
//! * `install.sh` against local release archives, whose `hippo` is a shell
//!   script: the link and its rename, which folder it installs into, when it
//!   stops, and the way back.
//! * Every command that writes a path into a file, run through the `cyber`
//!   link that `install.sh` made: no file names `cyber`, and every agent's
//!   settings are byte for byte what `hippo` wrote.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures");

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn run(cmd: &mut Command) -> Output {
    cmd.stdin(Stdio::null()).output().unwrap()
}

/// The sha256 of a file, by the tool the platform has.
fn sha256(path: &Path) -> String {
    let out = Command::new("sh")
        .arg("-c")
        .arg(r#"sha256sum "$1" 2>/dev/null || shasum -a 256 "$1""#)
        .arg("sh")
        .arg(path)
        .output()
        .unwrap();
    String::from_utf8(out.stdout)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .to_owned()
}

/// A scratch `HOME` with a release folder, and `install.sh` run against it.
struct Scratch {
    _dir: tempfile::TempDir,
    home: PathBuf,
    dist: PathBuf,
}

const TARGET: &str = "x86_64-unknown-linux-musl";

impl Scratch {
    fn new() -> Scratch {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let home = root.join("home");
        let dist = root.join("dist");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&dist).unwrap();
        Scratch {
            _dir: dir,
            home,
            dist,
        }
    }

    /// Puts release `version` into the release folder: an archive holding
    /// `hippo` (a copy of `binary`) in `hippo-<version>-<target>/`, and its
    /// `.sha256`, as `scripts/release.sh` lays them out.
    fn release_file(&self, version: &str, binary: &Path) {
        let name = format!("hippo-{version}-{TARGET}");
        let stage = self.dist.join(format!("stage-{version}"));
        fs::create_dir_all(stage.join(&name)).unwrap();
        fs::copy(binary, stage.join(&name).join("hippo")).unwrap();
        let archive = self.dist.join(format!("{name}.tar.gz"));
        let out = run(Command::new("tar")
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(&stage)
            .arg(&name));
        assert!(out.status.success(), "{}", text(&out));
        fs::remove_dir_all(&stage).unwrap();
        fs::write(
            self.dist.join(format!("{name}.tar.gz.sha256")),
            format!("{}  {name}.tar.gz\n", sha256(&archive)),
        )
        .unwrap();
    }

    /// A release whose `hippo` is a script that prints `hippo <version>`.
    fn release(&self, version: &str) {
        let script = self.dist.join(format!("hippo-{version}.sh"));
        fs::write(
            &script,
            format!("#!/bin/sh\necho 'hippo {version}'\n").as_bytes(),
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        self.release_file(version, &script);
        fs::remove_file(&script).unwrap();
    }

    fn bin(&self) -> PathBuf {
        self.home.join(".local/bin")
    }

    /// `install.sh` with `CYBER_VERSION=version`, the release folder, and
    /// the Linux x86_64 target (so no launchd), plus `env`. `path` is
    /// `PATH`.
    fn install_with(&self, version: &str, env: &[(&str, &str)], path: &str) -> Output {
        let mut cmd = Command::new("sh");
        cmd.arg(format!("{ROOT}/install.sh"))
            .env_clear()
            .env("HOME", &self.home)
            .env("PATH", path)
            .env("TMPDIR", self.home.parent().unwrap())
            .env("CYBER_VERSION", version)
            .env("CYBER_BASE_URL", format!("file://{}", self.dist.display()))
            .env("CYBER_INSTALL_OS", "Linux")
            .env("CYBER_INSTALL_ARCH", "x86_64")
            .current_dir(&self.home);
        for (k, v) in env {
            cmd.env(k, v);
        }
        run(&mut cmd)
    }

    fn install(&self, version: &str, env: &[(&str, &str)]) -> Output {
        self.install_with(version, env, "/usr/bin:/bin")
    }

    fn ok(&self, version: &str, env: &[(&str, &str)]) -> String {
        let out = self.install(version, env);
        assert!(out.status.success(), "install.sh {version}: {}", text(&out));
        text(&out)
    }
}

fn read_link(path: &Path) -> Option<PathBuf> {
    fs::read_link(path).ok()
}

fn names(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(dir)
        .map(|rd| {
            rd.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

fn version_of(binary: &Path) -> String {
    let out = run(&mut Command::new(binary));
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn json_field(file: &Path, key: &str) -> String {
    let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap();
    v[key].as_str().unwrap().to_owned()
}

// ------------------------------------------------------------- the link

#[test]
fn the_script_makes_the_cyber_link_after_the_binary_by_rename() {
    let b = Scratch::new();
    b.release("1.0.0");
    let out = b.ok("1.0.0", &[]);
    let hippo = b.bin().join("hippo");
    let cyber = b.bin().join("cyber");

    assert_eq!(version_of(&hippo), "hippo 1.0.0");
    assert!(!fs::symlink_metadata(&hippo)
        .unwrap()
        .file_type()
        .is_symlink());
    // A relative link, so it follows the folder and the file, and `hippo` is
    // the real file.
    assert_eq!(read_link(&cyber), Some(PathBuf::from("hippo")));
    assert_eq!(version_of(&cyber), "hippo 1.0.0");
    assert!(out.contains("Linked "), "{out}");
    // Both by rename: nothing is left under a temporary name.
    assert_eq!(names(&b.bin()), ["cyber", "hippo"]);

    // A new install's home is ~/.cyber (R2's rule), and records the binary.
    let home = b.home.join(".cyber");
    assert_eq!(
        json_field(&home.join("install.json"), "binary"),
        hippo.display().to_string()
    );
    assert_eq!(
        json_field(&home.join("install.json"), "sha256"),
        sha256(&hippo)
    );
    assert_eq!(
        fs::read_to_string(home.join("bin-path")).unwrap(),
        format!("{}\n", hippo.display())
    );
    // The link is the real file's neighbour in the install folder only: it
    // is not recorded as a path anywhere.
    assert!(!fs::read_to_string(home.join("install.json"))
        .unwrap()
        .contains("cyber"));
}

#[test]
fn running_the_script_again_keeps_the_link_and_replaces_only_the_binary() {
    let b = Scratch::new();
    b.release("1.0.0");
    b.release("1.0.1");
    b.ok("1.0.0", &[]);
    let out = b.ok("1.0.1", &[]);
    assert!(out.contains("already links to hippo"), "{out}");
    assert_eq!(read_link(&b.bin().join("cyber")), Some("hippo".into()));
    assert_eq!(version_of(&b.bin().join("cyber")), "hippo 1.0.1");
    assert_eq!(names(&b.bin()), ["cyber", "hippo"]);
}

#[test]
fn a_cyber_that_is_not_a_link_to_hippo_is_left_alone() {
    let b = Scratch::new();
    b.release("1.0.0");
    fs::create_dir_all(b.bin()).unwrap();
    fs::write(b.bin().join("cyber"), "somebody else's program\n").unwrap();
    let out = b.ok("1.0.0", &[]);
    assert!(out.contains("Left "), "{out}");
    assert_eq!(
        fs::read_to_string(b.bin().join("cyber")).unwrap(),
        "somebody else's program\n"
    );
    assert_eq!(version_of(&b.bin().join("hippo")), "hippo 1.0.0");
    // And a link to another file, the same.
    fs::remove_file(b.bin().join("cyber")).unwrap();
    symlink("elsewhere", b.bin().join("cyber")).unwrap();
    b.ok("1.0.0", &[]);
    assert_eq!(read_link(&b.bin().join("cyber")), Some("elsewhere".into()));
}

#[test]
fn the_hippo_variables_still_work_and_the_cyber_ones_come_first() {
    let b = Scratch::new();
    b.release("1.0.0");
    let old = b.home.join("old/bin");
    let new = b.home.join("new/bin");
    // HIPPO_* alone.
    let out = b.install(
        "1.0.0",
        &[
            ("HIPPO_INSTALL_DIR", old.to_str().unwrap()),
            ("CYBER_VERSION", ""),
            ("HIPPO_VERSION", "1.0.0"),
            ("CYBER_BASE_URL", ""),
            ("HIPPO_BASE_URL", &format!("file://{}", b.dist.display())),
            ("CYBER_INSTALL_OS", ""),
            ("HIPPO_INSTALL_OS", "Linux"),
            ("CYBER_INSTALL_ARCH", ""),
            ("HIPPO_INSTALL_ARCH", "x86_64"),
        ],
    );
    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(names(&old), ["cyber", "hippo"]);
    // Both: CYBER_INSTALL_DIR wins.
    b.ok(
        "1.0.0",
        &[
            ("CYBER_INSTALL_DIR", new.to_str().unwrap()),
            ("HIPPO_INSTALL_DIR", old.to_str().unwrap()),
        ],
    );
    assert_eq!(names(&new), ["cyber", "hippo"]);
}

// --------------------------------------------- which folder it installs into

#[test]
fn it_adopts_the_recorded_folder_only_while_its_file_is_the_one_it_wrote() {
    let b = Scratch::new();
    b.release("1.0.0");
    let chosen = b.home.join("opt/bin");
    b.ok("1.0.0", &[("CYBER_INSTALL_DIR", chosen.to_str().unwrap())]);
    assert_eq!(names(&chosen), ["cyber", "hippo"]);

    // No folder named: the recorded one, since its file is untouched.
    b.ok("1.0.0", &[]);
    assert!(
        !b.bin().exists(),
        "it went to ~/.local/bin, not the recorded folder"
    );
    assert_eq!(names(&chosen), ["cyber", "hippo"]);

    // Someone replaced the file there (cargo install, say): not the file
    // install.sh wrote, so the folder isn't adopted. It goes to the default.
    let other = fs::read(chosen.join("hippo")).unwrap();
    fs::write(
        chosen.join("hippo"),
        [other.as_slice(), b"changed\n"].concat(),
    )
    .unwrap();
    let changed = fs::read(chosen.join("hippo")).unwrap();
    b.ok("1.0.0", &[]);
    assert_eq!(fs::read(chosen.join("hippo")).unwrap(), changed);
    assert_eq!(version_of(&b.bin().join("hippo")), "hippo 1.0.0");
    assert_eq!(names(&b.bin()), ["cyber", "hippo"]);
    // It records the folder it did write.
    assert_eq!(
        json_field(&b.home.join(".cyber/install.json"), "binary"),
        b.bin().join("hippo").display().to_string()
    );
}

#[test]
fn a_folder_found_through_bin_path_is_never_adopted() {
    let b = Scratch::new();
    b.release("1.0.0");
    let elsewhere = b.home.join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    fs::write(elsewhere.join("hippo"), "#!/bin/sh\necho 'hippo 0.8'\n").unwrap();
    // The hooks run it, as bin-path says. No install.json: it didn't write it.
    let home = b.home.join(".cyber");
    fs::create_dir_all(&home).unwrap();
    fs::write(
        home.join("bin-path"),
        format!("{}\n", elsewhere.join("hippo").display()),
    )
    .unwrap();
    b.ok("1.0.0", &[]);
    assert_eq!(
        fs::read_to_string(elsewhere.join("hippo")).unwrap(),
        "#!/bin/sh\necho 'hippo 0.8'\n"
    );
    assert_eq!(names(&elsewhere), ["hippo"]);
    assert_eq!(names(&b.bin()), ["cyber", "hippo"]);
}

#[test]
fn it_stops_with_the_channels_command_when_the_hooks_run_a_homebrew_or_cargo_hippo() {
    let cases = [
        // (what bin-path names, what the message must say)
        ("/opt/homebrew/bin/hippo", "brew upgrade hippo"),
        (
            "/usr/local/Cellar/hippo/0.9.0/bin/hippo",
            "brew upgrade hippo",
        ),
        ("$HOME/.cargo/bin/hippo", "cargo install --locked --git"),
    ];
    for (bin_path, says) in cases {
        let b = Scratch::new();
        b.release("1.0.0");
        let home = b.home.join(".cyber");
        fs::create_dir_all(&home).unwrap();
        let named = bin_path.replace("$HOME", b.home.to_str().unwrap());
        fs::write(home.join("bin-path"), format!("{named}\n")).unwrap();
        let before = fs::read(home.join("bin-path")).unwrap();

        let out = b.install("1.0.0", &[]);
        assert!(!out.status.success(), "{bin_path}: {}", text(&out));
        let said = text(&out);
        assert!(said.contains(says), "{bin_path}: {said}");
        assert!(said.contains("CYBER_INSTALL_DIR"), "{said}");
        assert!(said.contains("hooks install --all"), "{said}");
        // Nothing was written: no folder, no link, no install.json, the same
        // bin-path.
        assert!(!b.bin().exists(), "{bin_path}");
        assert_eq!(names(&home), ["bin-path"], "{bin_path}");
        assert_eq!(fs::read(home.join("bin-path")).unwrap(), before);

        // A folder named on purpose goes ahead: the switch is the person's.
        let chosen = b.home.join("mine/bin");
        b.ok("1.0.0", &[("CYBER_INSTALL_DIR", chosen.to_str().unwrap())]);
        assert_eq!(names(&chosen), ["cyber", "hippo"]);
    }
}

#[test]
fn a_homebrew_hippo_reached_through_a_link_is_still_homebrew() {
    // /usr/local/bin/hippo on an Intel Mac is a link into the Cellar.
    let b = Scratch::new();
    b.release("1.0.0");
    let prefix = b.home.join("prefix");
    fs::create_dir_all(prefix.join("bin")).unwrap();
    fs::create_dir_all(prefix.join("Cellar/hippo/0.9.0/bin")).unwrap();
    symlink("../Cellar/hippo/0.9.0/bin/hippo", prefix.join("bin/hippo")).unwrap();
    let home = b.home.join(".cyber");
    fs::create_dir_all(&home).unwrap();
    fs::write(
        home.join("bin-path"),
        format!("{}\n", prefix.join("bin/hippo").display()),
    )
    .unwrap();
    let out = b.install("1.0.0", &[]);
    assert!(!out.status.success());
    assert!(text(&out).contains("Homebrew"), "{}", text(&out));
    assert!(!b.bin().exists());
}

// -------------------------------------------------------------- the way back

/// A probe on `PATH`: a `mv` that notes whether `cyber` is still in
/// `dir` when `hippo` is renamed into place.
fn probe(b: &Scratch) -> (String, PathBuf) {
    let shims = b.home.parent().unwrap().join("shims");
    fs::create_dir_all(&shims).unwrap();
    let log = b.home.parent().unwrap().join("mv.log");
    let real = ["/bin/mv", "/usr/bin/mv"]
        .into_iter()
        .find(|p| Path::new(p).exists())
        .unwrap();
    fs::write(
        shims.join("mv"),
        format!(
            "#!/bin/sh\ncase \"$*\" in *.hippo.new.*)\n  if [ -L '{bin}/cyber' ] || [ -e '{bin}/cyber' ]; then echo 'cyber present' >> '{log}'; else echo 'cyber gone' >> '{log}'; fi ;;\nesac\nexec {real} \"$@\"\n",
            bin = b.bin().display(),
            log = log.display(),
        ),
    )
    .unwrap();
    fs::set_permissions(shims.join("mv"), fs::Permissions::from_mode(0o755)).unwrap();
    (format!("{}:/usr/bin:/bin", shims.display()), log)
}

#[test]
fn a_version_before_1_0_links_the_home_removes_cyber_then_replaces_hippo() {
    let b = Scratch::new();
    b.release("1.0.0");
    b.release("0.9.0");
    b.ok("1.0.0", &[]);
    let home = b.home.join(".cyber");
    fs::write(home.join("config.toml"), "# the 1.0 home's own file\n").unwrap();
    assert_eq!(read_link(&b.bin().join("cyber")), Some("hippo".into()));

    let (path, log) = probe(&b);
    let out = b.install_with("0.9.0", &[], &path);
    assert!(out.status.success(), "{}", text(&out));

    // Order: the link was gone before the older hippo was renamed into place.
    assert_eq!(fs::read_to_string(&log).unwrap().trim(), "cyber gone");
    assert!(
        fs::symlink_metadata(b.bin().join("cyber")).is_err(),
        "cyber is gone"
    );
    assert_eq!(version_of(&b.bin().join("hippo")), "hippo 0.9.0");
    // 0.9.0 reads ~/.hippo; it is a link to the 1.0 home.
    assert_eq!(read_link(&b.home.join(".hippo")), Some(".cyber".into()));
    assert_eq!(
        fs::read_to_string(b.home.join(".hippo/config.toml")).unwrap(),
        "# the 1.0 home's own file\n"
    );
    // The recorded binary is the 0.9.0 file, in the home 1.0 used.
    assert_eq!(json_field(&home.join("install.json"), "version"), "0.9.0");
    assert_eq!(names(&b.bin()), ["hippo"]);

    // And forward again: the rule finds the same folder through the link, and
    // the link comes back with the binary.
    b.ok("1.0.0", &[]);
    assert_eq!(read_link(&b.home.join(".hippo")), Some(".cyber".into()));
    assert_eq!(read_link(&b.bin().join("cyber")), Some("hippo".into()));
    assert_eq!(json_field(&home.join("install.json"), "version"), "1.0.0");
}

#[test]
fn a_downgrade_stops_and_changes_nothing_when_something_is_at_dot_hippo() {
    for how in ["empty folder", "file", "link elsewhere"] {
        let b = Scratch::new();
        b.release("1.0.0");
        b.release("0.9.0");
        b.ok("1.0.0", &[]);
        let dot_hippo = b.home.join(".hippo");
        match how {
            "empty folder" => fs::create_dir(&dot_hippo).unwrap(),
            "file" => fs::write(&dot_hippo, "x").unwrap(),
            _ => symlink("somewhere-else", &dot_hippo).unwrap(),
        }
        let binary = fs::read(b.bin().join("hippo")).unwrap();
        let cyber_home = names(&b.home.join(".cyber"));

        let out = b.install("0.9.0", &[]);
        assert!(!out.status.success(), "{how}: {}", text(&out));
        assert!(
            text(&out).contains(".hippo already exists"),
            "{how}: {}",
            text(&out)
        );
        assert_eq!(fs::read(b.bin().join("hippo")).unwrap(), binary, "{how}");
        assert_eq!(
            read_link(&b.bin().join("cyber")),
            Some("hippo".into()),
            "{how}"
        );
        assert_eq!(names(&b.home.join(".cyber")), cyber_home, "{how}");
        assert_eq!(names(&b.bin()), ["cyber", "hippo"], "{how}");
        match how {
            "empty folder" => assert!(names(&dot_hippo).is_empty()),
            "file" => assert_eq!(fs::read_to_string(&dot_hippo).unwrap(), "x"),
            _ => assert_eq!(read_link(&dot_hippo), Some("somewhere-else".into())),
        }
    }
}

#[test]
fn an_upgraded_install_needs_no_home_link_to_go_back() {
    let b = Scratch::new();
    b.release("1.0.0");
    b.release("0.9.0");
    // An upgrader: ~/.hippo is set up, so the rule keeps it.
    let home = b.home.join(".hippo");
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("config.toml"), "workspace = \"x\"\n").unwrap();
    b.ok("1.0.0", &[]);
    assert_eq!(read_link(&b.bin().join("cyber")), Some("hippo".into()));
    assert!(home.join("install.json").is_file());
    assert!(!b.home.join(".cyber").exists());

    b.ok("0.9.0", &[]);
    assert_eq!(version_of(&b.bin().join("hippo")), "hippo 0.9.0");
    assert!(fs::symlink_metadata(b.bin().join("cyber")).is_err());
    assert!(!b.home.join(".cyber").exists(), "no second home");
    assert!(!fs::symlink_metadata(&home)
        .unwrap()
        .file_type()
        .is_symlink());
}

#[test]
fn going_back_removes_only_a_cyber_that_links_to_hippo() {
    let b = Scratch::new();
    b.release("0.9.0");
    fs::create_dir_all(b.bin()).unwrap();
    fs::write(b.bin().join("cyber"), "somebody else's program\n").unwrap();
    let out = b.ok("0.9.0", &[]);
    assert!(out.contains("Left "), "{out}");
    assert_eq!(
        fs::read_to_string(b.bin().join("cyber")).unwrap(),
        "somebody else's program\n"
    );
}

#[test]
fn going_back_with_a_cyber_home_variable_says_to_set_the_old_one_too() {
    let b = Scratch::new();
    b.release("0.9.0");
    let home = b.home.join("elsewhere");
    let out = b.ok("0.9.0", &[("CYBER_HOME", home.to_str().unwrap())]);
    assert!(out.contains("HIPPO_HOME"), "{out}");
    // The home is the variable's: nothing is linked at ~/.hippo.
    assert!(!b.home.join(".hippo").exists());
    assert!(home.join("install.json").is_file());
}

#[test]
fn going_back_from_a_homebrew_hippo_stops_with_its_reinstall() {
    let b = Scratch::new();
    b.release("0.9.0");
    let home = b.home.join(".hippo");
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("config.toml"), "").unwrap();
    fs::write(home.join("bin-path"), "/opt/homebrew/bin/hippo\n").unwrap();
    let out = b.install("0.9.0", &[]);
    assert!(!out.status.success());
    assert!(
        text(&out).contains("brew reinstall hippo"),
        "{}",
        text(&out)
    );
    assert!(!b.bin().exists());
}

// ------------------------------------------- every writer, through the link

/// Where each thing this test checks lives.
struct Machine {
    b: Scratch,
    project: PathBuf,
    stubs: PathBuf,
}

const HOOK_FIXTURE: &str = "claude-code/synthetic.jsonl";

fn machine() -> Machine {
    let b = Scratch::new();
    let home = b.home.clone();
    // Two Claude Code profiles; Codex with trust state in config.toml; Gemini
    // CLI; Cursor.
    for profile in [".claude", ".claude-work"] {
        fs::create_dir_all(home.join(profile).join("projects")).unwrap();
    }
    let history = home.join(".claude/projects/-work-tern");
    fs::create_dir_all(&history).unwrap();
    fs::copy(
        format!("{FIXTURES}/{HOOK_FIXTURE}"),
        history.join("synthetic.jsonl"),
    )
    .unwrap();
    fs::create_dir_all(home.join(".codex")).unwrap();
    fs::write(
        home.join(".codex/config.toml"),
        "model = \"stub\"\n\n[hooks.state]\n\"/synthetic:hooks.json:session_start:0:0\" = { trusted_hash = \"sha256:0000\" }\n",
    )
    .unwrap();
    fs::create_dir_all(home.join(".gemini")).unwrap();
    fs::write(
        home.join(".gemini/settings.json"),
        "{\n  \"theme\": \"dark\"\n}\n",
    )
    .unwrap();
    fs::create_dir_all(home.join(".cursor")).unwrap();
    let project = home.join("code/tern");
    fs::create_dir_all(project.join(".git")).unwrap();
    fs::create_dir_all(project.join("src")).unwrap();
    // A launchctl that records its arguments and succeeds: `schedule install`
    // runs it by name.
    let stubs = b.home.parent().unwrap().join("stubs");
    fs::create_dir_all(&stubs).unwrap();
    fs::write(
        stubs.join("launchctl"),
        format!(
            "#!/bin/sh\necho \"$@\" >> '{}'\nexit 0\n",
            stubs.join("launchctl.log").display()
        ),
    )
    .unwrap();
    fs::set_permissions(stubs.join("launchctl"), fs::Permissions::from_mode(0o755)).unwrap();
    Machine { b, project, stubs }
}

impl Machine {
    fn path(&self) -> String {
        format!(
            "{}:{}:/usr/bin:/bin",
            self.stubs.display(),
            self.b.bin().display()
        )
    }

    /// `program args…` in the project, with the agents' folders in the
    /// scratch home. `pinned`: `HIPPO_HOME` set, as a 0.9.0 machine has it
    /// for a person who set it; unset, the rule finds the home.
    fn command(&self, program: &Path, args: &[&str], pinned: bool) -> Output {
        let home = &self.b.home;
        let mut cmd = Command::new(program);
        cmd.args(args)
            .current_dir(&self.project)
            .env_clear()
            .env("HOME", home)
            .env("CODEX_HOME", home.join(".codex"))
            .env("CLAUDE_CONFIG_DIR", home.join(".claude"))
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_DATA_HOME", home.join(".local/share"))
            .env("PATH", self.path())
            .env("TZ", "UTC");
        if pinned {
            cmd.env("HIPPO_HOME", home.join(".hippo"));
        }
        run(&mut cmd)
    }

    /// `cyber setup --yes`, started by name from a shell, as a person types it.
    fn setup_by_name(&self, program: &str) -> Output {
        let home = &self.b.home;
        run(Command::new("sh")
            .arg("-c")
            .arg(format!("{program} setup --yes"))
            .current_dir(&self.project)
            .env_clear()
            .env("HOME", home)
            .env("CODEX_HOME", home.join(".codex"))
            .env("CLAUDE_CONFIG_DIR", home.join(".claude"))
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_DATA_HOME", home.join(".local/share"))
            .env("PATH", self.path())
            .env("TZ", "UTC"))
    }

    /// Every command that writes a path into a file, through `program`.
    fn writers(&self, program: &Path) {
        let step = |args: &[&str]| {
            let out = self.command(program, args, false);
            assert!(
                out.status.success(),
                "{} {}: {}",
                program.display(),
                args.join(" "),
                text(&out)
            );
            text(&out)
        };
        step(&["setup", "--yes"]);
        step(&["hooks", "install", "--all", "--yes"]);
        // A guard that fails closed, so Cursor's entry carries `failClosed`.
        step(&["config", "set", "guard.fail", "closed", "--yes"]);
        for agent in ["claude", "codex", "gemini", "cursor"] {
            step(&["guard", "install", "--agent", agent, "--yes"]);
        }
        for client in [
            "cursor",
            "claude-desktop",
            "windsurf",
            "zed",
            "vscode",
            "gemini",
        ] {
            step(&["mcp", "install", "--client", client, "--write"]);
        }
        let jobs = step(&["schedule", "install"]);
        if !cfg!(target_os = "macos") {
            // It prints the jobs, ready to copy: they name hippo too. Only
            // its own sentence above them says the name it was run as.
            let copied: Vec<&str> = jobs
                .lines()
                .filter(|l| !l.starts_with("cyber does not install jobs"))
                .collect();
            assert!(!copied.iter().any(|l| l.contains("cyber")), "{jobs}");
        }
    }

    /// The files whose bytes must not change when `cyber` writes them.
    fn settings(&self) -> Vec<PathBuf> {
        let h = &self.b.home;
        let mut files = vec![
            h.join(".claude/settings.json"),
            h.join(".claude-work/settings.json"),
            h.join(".codex/hooks.json"),
            h.join(".codex/config.toml"),
            h.join(".gemini/settings.json"),
            h.join(".cursor/hooks.json"),
            h.join(".cursor/mcp.json"),
            h.join(".codeium/windsurf/mcp_config.json"),
            h.join(".config/zed/settings.json"),
            h.join(".copilot/mcp-config.json"),
        ];
        files.push(if cfg!(target_os = "macos") {
            h.join("Library/Application Support/Claude/claude_desktop_config.json")
        } else {
            h.join(".config/Claude/claude_desktop_config.json")
        });
        if cfg!(target_os = "macos") {
            for label in ["ingest", "dream"] {
                let plist = h.join(format!("Library/LaunchAgents/dev.hippo.{label}.plist"));
                if plist.exists() {
                    files.push(plist);
                }
            }
        }
        files
    }

    fn snapshot(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        self.settings()
            .into_iter()
            .map(|f| {
                let bytes = fs::read(&f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
                assert!(!bytes.is_empty(), "{} is empty", f.display());
                (f, bytes)
            })
            .collect()
    }
}

/// What differs between two snapshots.
fn differences(a: &BTreeMap<PathBuf, Vec<u8>>, b: &BTreeMap<PathBuf, Vec<u8>>) -> Vec<String> {
    let mut out = Vec::new();
    for (path, was) in a {
        match b.get(path) {
            Some(now) if now == was => {}
            Some(_) => out.push(format!("{} changed", path.display())),
            None => out.push(format!("{} is gone", path.display())),
        }
    }
    for path in b.keys().filter(|p| !a.contains_key(*p)) {
        out.push(format!("{} is new", path.display()));
    }
    out
}

/// Every regular file under `home` that names `cyber`, leaving out the install
/// folder (its binary holds the word in its own text) and the release.
fn files_naming_cyber(home: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, skip: &Path, out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path == skip {
                continue;
            }
            let meta = fs::symlink_metadata(&path).unwrap();
            if meta.is_dir() {
                walk(&path, skip, out);
            } else if meta.is_file() {
                let bytes = fs::read(&path).unwrap();
                if bytes.windows(5).any(|w| w == b"cyber") {
                    out.push(path);
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(home, &home.join(".local/bin"), &mut out);
    out
}

#[test]
fn every_writer_run_through_the_cyber_link_writes_what_hippo_wrote() {
    let m = machine();
    let hippo = m.b.bin().join("hippo");
    let cyber = m.b.bin().join("cyber");

    // The install before: a plain hippo, no link, with its home pinned the
    // way an upgrader's is (~/.hippo, set up by the first command).
    fs::create_dir_all(m.b.bin()).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_hippo"), &hippo).unwrap();
    let first = m.command(&hippo, &["setup", "--yes"], true);
    assert!(first.status.success(), "{}", text(&first));
    m.writers(&hippo);
    assert!(m.b.home.join(".hippo/config.toml").is_file());
    let before = m.snapshot();
    // They name the real file, and the plist too on macOS.
    let hooks = String::from_utf8(before[&m.b.home.join(".claude/settings.json")].clone()).unwrap();
    assert!(
        hooks.contains(&format!("{}", hippo.display())),
        "settings name {}: {hooks}",
        hippo.display()
    );
    assert!(
        hooks.contains("guard"),
        "the guard's entry is in the Claude Code settings: {hooks}"
    );
    assert!(
        fs::read_to_string(m.b.home.join(".cursor/hooks.json"))
            .unwrap()
            .contains("failClosed"),
        "Cursor's guard entry carries failClosed"
    );

    // The upgrade: 1.0's install.sh from a local archive of this binary. It
    // finds ~/.hippo set up, so that is the home it records in.
    m.b.release_file("1.0.0", Path::new(env!("CARGO_BIN_EXE_hippo")));
    let out = m.b.install_with("1.0.0", &[], &m.path());
    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(read_link(&cyber), Some("hippo".into()));
    assert!(
        !m.b.home.join(".cyber").exists(),
        "the upgrader keeps ~/.hippo"
    );
    assert_eq!(
        fs::read_to_string(m.b.home.join(".hippo/bin-path")).unwrap(),
        format!("{}\n", hippo.display())
    );
    assert!(differences(&before, &m.snapshot()).is_empty());

    // Through the link, by its path, with no home variable: the rule.
    m.writers(&cyber);
    let diff = differences(&before, &m.snapshot());
    assert!(
        diff.is_empty(),
        "settings changed when written through cyber: {diff:?}"
    );
    // And `cyber setup`, started by name as a person types it: its steps run
    // through the same path, say `cyber`, and still write the real hippo.
    let setup = m.setup_by_name("cyber");
    assert!(setup.status.success(), "{}", text(&setup));
    let said = text(&setup);
    assert!(
        said.contains("[1/2] cyber hooks install --all --yes"),
        "{said}"
    );
    assert!(said.contains("[2/2] cyber ingest"), "{said}");
    let diff = differences(&before, &m.snapshot());
    assert!(diff.is_empty(), "after cyber setup: {diff:?}");
    assert!(!m.b.home.join(".cyber").exists(), "no second home was made");

    // No file names cyber: settings, MCP configs, bin-path, install.json, the
    // plists, and everything else under the scratch home.
    let naming = files_naming_cyber(&m.b.home);
    assert!(naming.is_empty(), "files name cyber: {naming:?}");
    for file in [".hippo/install.json", ".hippo/bin-path"] {
        assert!(m.b.home.join(file).is_file(), "{file}");
    }
    if cfg!(target_os = "macos") {
        let plist =
            fs::read_to_string(m.b.home.join("Library/LaunchAgents/dev.hippo.ingest.plist"))
                .unwrap();
        assert!(
            plist.contains(&format!("<string>{}</string>", hippo.display())),
            "the plist runs the stable hippo, not the path it was run as: {plist}"
        );
    }

    // The checks can fail. A repoint in a copy of the settings, from the
    // path hippo wrote to the link's, is a difference and a name.
    let mut repointed = m.snapshot();
    let claude = m.b.home.join(".claude/settings.json");
    let was = String::from_utf8(repointed[&claude].clone()).unwrap();
    let now = was.replace(&hippo.display().to_string(), &cyber.display().to_string());
    assert_ne!(was, now);
    repointed.insert(claude.clone(), now.clone().into_bytes());
    assert!(!differences(&before, &repointed).is_empty());
    let copy = m.b.home.join("repointed-copy.json");
    fs::write(&copy, now).unwrap();
    assert_eq!(files_naming_cyber(&m.b.home), [copy]);
}
