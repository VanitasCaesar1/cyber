use std::cell::{Cell, RefCell};
use std::collections::{HashSet, VecDeque};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::fetch::{self, Protocols};
use super::swap::{self, Journal, Phase, JOURNAL_FORMAT};
use super::tools::{Download, Reason, SelfCheck, Tools};
use super::*;

const NEW: &str = "1.2.0";
const OLD: &str = "1.1.0";
const OLDER: &str = "1.0.0";

#[derive(Clone)]
struct Spec {
    version: String,
    binary: String,
    signed: bool,
    notarised: &'static str,
    id: &'static str,
    self_check: &'static str,
    engine_version: Option<String>,
    engine_contract: u32,
    plist_contract: Option<u32>,
    self_check_key: bool,
    shape: &'static str,
}

impl Spec {
    fn new(version: &str) -> Spec {
        Spec {
            version: version.to_owned(),
            binary: format!("binary-{version}"),
            signed: true,
            notarised: "notarised",
            id: "dev.cyber.app",
            self_check: "ok",
            engine_version: None,
            engine_contract: 9,
            plist_contract: Some(9),
            self_check_key: true,
            shape: "normal",
        }
    }

    fn files(&self) -> Vec<(String, String)> {
        let mut plist = format!(
            "CFBundleIdentifier={}\nCFBundleShortVersionString={}\n",
            self.id, self.version
        );
        if let Some(c) = self.plist_contract {
            plist.push_str(&format!("CyberOnboardContract={c}\n"));
        }
        if self.self_check_key {
            plist.push_str("CyberSelfCheck=1\n");
        }
        let fake = format!(
            "signed={}\nnotarised={}\nselfcheck={}\nengine_version={}\nengine_contract={}\n",
            u8::from(self.signed),
            self.notarised,
            self.self_check,
            self.engine_version.as_deref().unwrap_or(&self.version),
            self.engine_contract
        );
        vec![
            ("Contents/MacOS/cyber-app".to_owned(), self.binary.clone()),
            ("Contents/Helpers/cyber".to_owned(), "engine".to_owned()),
            ("Contents/Info.plist".to_owned(), plist),
            ("Contents/.fake".to_owned(), fake),
        ]
    }
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn make_app(dir: &Path, spec: &Spec) -> PathBuf {
    let app = dir.join("Cyber.app");
    for (name, text) in spec.files() {
        write(&app.join(name), &text);
    }
    app
}

fn hash_of(app: &Path) -> String {
    record::binary_sha256(app).unwrap()
}

fn fake_key(app: &Path, name: &str, key: &str) -> Option<String> {
    let text = fs::read_to_string(app.join("Contents").join(name)).ok()?;
    text.lines()
        .find_map(|l| l.strip_prefix(&format!("{key}=")).map(str::to_owned))
}

fn app_root(path: &Path) -> PathBuf {
    path.ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .unwrap_or(path)
        .to_path_buf()
}

struct Fake {
    server: PathBuf,
    latest: RefCell<Reason<String>>,
    open: Cell<bool>,
    quit_ok: Cell<bool>,
    quit_closes: Cell<bool>,
    arm: Cell<bool>,
    alive: RefCell<HashSet<u32>>,
    exdev_from: RefCell<Option<PathBuf>>,
    fail_rename_from: RefCell<Option<PathBuf>>,
    swap_fails: Cell<bool>,
    download_fails: Cell<bool>,
    calls: RefCell<Vec<String>>,
}

impl Tools for Fake {
    fn curl_head(&self, _url: &str, _protocols: Protocols) -> Reason<String> {
        self.calls.borrow_mut().push("head".to_owned());
        self.latest.borrow().clone()
    }

    fn curl_get(
        &self,
        url: &str,
        dest: &Path,
        _protocols: Protocols,
    ) -> std::result::Result<(), Download> {
        let file = url.rsplit('/').next().unwrap().to_owned();
        self.calls.borrow_mut().push(format!("get {file}"));
        if self.download_fails.get() {
            return Err(Download::Failed("timed out".to_owned()));
        }
        match fs::copy(self.server.join(&file), dest) {
            Ok(_) => Ok(()),
            Err(_) => Err(Download::Missing),
        }
    }

    fn ditto_unpack(&self, zip: &Path, dest: &Path) -> Reason<()> {
        let text = fs::read_to_string(zip).map_err(|e| e.to_string())?;
        let (shape, files): (String, Vec<(String, String)>) =
            serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let name = if shape == "wrong" {
            "Other.app"
        } else {
            "Cyber.app"
        };
        for (file, body) in files {
            write(&dest.join(name).join(file), &body);
        }
        if shape == "two" {
            fs::create_dir_all(dest.join("Extra.app")).unwrap();
        }
        if shape == "link" {
            std::os::unix::fs::symlink("/", dest.join(name).join("link")).unwrap();
        }
        Ok(())
    }

    fn codesign_verify(&self, path: &Path, _requirement: &str) -> Reason<()> {
        self.calls
            .borrow_mut()
            .push(format!("codesign {}", path.display()));
        match fake_key(&app_root(path), ".fake", "signed").as_deref() {
            Some("1") => Ok(()),
            _ => Err("not signed by the team".to_owned()),
        }
    }

    fn spctl_assess(&self, path: &Path) -> Reason<String> {
        match fake_key(path, ".fake", "notarised").as_deref() {
            Some("notarised") => Ok("accepted\nsource=Notarized Developer ID".to_owned()),
            Some("developer") => Ok("accepted\nsource=Developer ID".to_owned()),
            _ => Err("rejected".to_owned()),
        }
    }

    fn plist_read(&self, plist: &Path, key: &str) -> Option<String> {
        let text = fs::read_to_string(plist).ok()?;
        text.lines()
            .find_map(|l| l.strip_prefix(&format!("{key}=")).map(str::to_owned))
    }

    fn run_engine_version(&self, engine: &Path) -> Reason<String> {
        let root = app_root(engine);
        if root != engine {
            return fake_key(&root, ".fake", "engine_version").ok_or_else(|| "nothing".to_owned());
        }
        let text = fs::read_to_string(engine).map_err(|e| e.to_string())?;
        text.lines()
            .find_map(|l| l.strip_prefix("version=").map(str::to_owned))
            .ok_or_else(|| "nothing".to_owned())
    }

    fn run_engine_status(&self, engine: &Path, scratch: &Path) -> Reason<String> {
        assert!(scratch.join("home").is_dir() && scratch.join("user").is_dir());
        let root = app_root(engine);
        let contract = if root != engine {
            fake_key(&root, ".fake", "engine_contract")
        } else {
            fs::read_to_string(engine).ok().and_then(|t| {
                t.lines()
                    .find_map(|l| l.strip_prefix("contract=").map(str::to_owned))
            })
        };
        match contract {
            Some(c) => Ok(format!(
                "{{\"event\":\"noise\"}}\n{{\"event\":\"status\",\"engine\":{{\"version\":\"x\",\"contract\":{c}}}}}\n"
            )),
            None => Err("no status".to_owned()),
        }
    }

    fn self_check(&self, executable: &Path, _timeout: Duration) -> SelfCheck {
        let app = executable
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        match fake_key(app, ".fake", "selfcheck").as_deref() {
            Some("ok") => SelfCheck::Passed,
            Some("timeout") => SelfCheck::TimedOut,
            _ => SelfCheck::Failed("self-check failed: a font does not parse".to_owned()),
        }
    }

    fn running(&self, _app: &Path) -> bool {
        self.open.get()
    }

    fn process_alive(&self, pid: u32) -> bool {
        self.alive.borrow().contains(&pid)
    }

    fn quit_app(&self, _app: &Path) -> Reason<()> {
        self.calls.borrow_mut().push("quit".to_owned());
        if !self.quit_ok.get() {
            return Err("refused".to_owned());
        }
        if self.quit_closes.get() {
            self.open.set(false);
        }
        Ok(())
    }

    fn is_arm64(&self) -> bool {
        self.arm.get()
    }

    fn swap(&self, a: &Path, b: &Path) -> io::Result<()> {
        if self.swap_fails.get() {
            return Err(io::Error::other("not supported"));
        }
        let hold = a.with_extension("swapping");
        fs::rename(a, &hold)?;
        fs::rename(b, a)?;
        fs::rename(&hold, b)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        if let Some(prefix) = &*self.exdev_from.borrow() {
            if from.starts_with(prefix) {
                return Err(io::Error::from_raw_os_error(libc::EXDEV));
            }
        }
        if let Some(prefix) = &*self.fail_rename_from.borrow() {
            if from.starts_with(prefix) {
                return Err(io::Error::other("disk is full"));
            }
        }
        fs::rename(from, to)
    }

    fn copy_tree(&self, from: &Path, to: &Path) -> Reason<()> {
        crate::util::copy_dir(from, to).map_err(|e| e.to_string())
    }
}

struct Rig {
    dir: tempfile::TempDir,
    paths: Paths,
    fake: Fake,
    answers: RefCell<VecDeque<Reply>>,
    default_reply: Cell<Reply>,
    asked: RefCell<Vec<String>>,
    source: Source,
}

impl Rig {
    fn new() -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        for sub in ["apps", "home", "server", "bin", "brew"] {
            fs::create_dir_all(root.join(sub)).unwrap();
        }
        let paths = Paths {
            apps: root.join("apps"),
            home: root.join("home"),
            brew_prefixes: vec![root.join("brew")],
            path_dirs: vec![root.join("bin")],
        };
        let source =
            Source::from_value(Some(&format!("file://{}", root.join("server").display()))).unwrap();
        let fake = Fake {
            server: root.join("server"),
            latest: RefCell::new(Ok(format!("https://example/tag/v{NEW}"))),
            open: Cell::new(false),
            quit_ok: Cell::new(true),
            quit_closes: Cell::new(true),
            arm: Cell::new(true),
            alive: RefCell::new(HashSet::new()),
            exdev_from: RefCell::new(None),
            fail_rename_from: RefCell::new(None),
            swap_fails: Cell::new(false),
            download_fails: Cell::new(false),
            calls: RefCell::new(Vec::new()),
        };
        Rig {
            dir,
            paths,
            fake,
            answers: RefCell::new(VecDeque::new()),
            default_reply: Cell::new(Reply::No),
            asked: RefCell::new(Vec::new()),
            source,
        }
    }

    fn run<T>(&self, f: impl FnOnce(&Env) -> T) -> T {
        let answer = |question: &str| {
            self.asked.borrow_mut().push(question.to_owned());
            self.answers
                .borrow_mut()
                .pop_front()
                .unwrap_or(self.default_reply.get())
        };
        let env = Env {
            paths: &self.paths,
            tools: &self.fake,
            answer: &answer,
            source: self.source.clone(),
            timing: Timing {
                quit_wait: Duration::from_millis(40),
                poll: Duration::from_millis(5),
                ..Timing::default()
            },
        };
        f(&env)
    }

    fn publish(&self, spec: &Spec) {
        let asset = fetch::asset_name(&spec.version, Chip::Arm);
        let body = serde_json::to_string(&(spec.shape, spec.files())).unwrap();
        let server = self.dir.path().join("server");
        fs::write(server.join(&asset), &body).unwrap();
        let sum = record::file_sha256(&server.join(&asset)).unwrap();
        fs::write(
            server.join(format!("{asset}.sha256")),
            format!("{sum}  {asset}\n"),
        )
        .unwrap();
    }

    fn corrupt_checksum(&self, version: &str) {
        let asset = fetch::asset_name(version, Chip::Arm);
        let file = self
            .dir
            .path()
            .join("server")
            .join(format!("{asset}.sha256"));
        fs::write(file, format!("{}  {asset}\n", "0".repeat(64))).unwrap();
    }

    fn installed(&self, spec: &Spec) -> PathBuf {
        make_app(&self.paths.apps, spec)
    }

    fn owned(&self, spec: &Spec) -> PathBuf {
        let app = self.installed(spec);
        let record = Record::new(&spec.version, &app, &hash_of(&app));
        record::write(&self.paths.home, &record).unwrap();
        app
    }

    fn reply(&self, replies: &[Reply]) {
        self.answers.borrow_mut().extend(replies.iter().copied());
    }

    fn install(&self, version: Option<&str>, replace: bool) -> Result<Done> {
        let options = InstallOptions {
            version: version.map(str::to_owned),
            replace,
        };
        self.run(|env| install(env, &options))
    }

    fn update(&self, version: Option<&str>) -> Result<Done> {
        self.run(|env| update(env, version))
    }

    fn rollback(&self) -> Result<Done> {
        self.run(rollback)
    }

    fn uninstall(&self, forget: bool) -> Result<Done> {
        self.run(|env| uninstall(env, forget))
    }

    fn owner(&self) -> Owner {
        owner(&self.paths, &self.fake)
    }

    fn app_hash(&self) -> Option<String> {
        record::binary_sha256(&self.paths.app())
    }

    fn calls(&self) -> Vec<String> {
        self.fake.calls.borrow().clone()
    }

    fn no_staging(&self) -> bool {
        !self.paths.staging().exists()
    }

    fn json(&self) -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(record::path(&self.paths.home)).unwrap()).unwrap()
    }
}

fn message(result: Result<Done>) -> String {
    result.unwrap_err().to_string()
}

fn lines(result: Result<Done>) -> Vec<String> {
    result.unwrap().lines
}

#[test]
fn owner_homebrew_wins_whatever_else_is_there() {
    let rig = Rig::new();
    fs::create_dir_all(rig.dir.path().join("brew/Caskroom/cyber")).unwrap();
    assert_eq!(rig.owner(), Owner::Homebrew);
    rig.owned(&Spec::new(OLD));
    assert_eq!(rig.owner(), Owner::Homebrew);
}

#[test]
fn owner_this_home_needs_a_record_that_names_the_app_and_its_hash() {
    let rig = Rig::new();
    let app = rig.owned(&Spec::new(OLD));
    assert!(matches!(rig.owner(), Owner::ThisHome(r) if r.version == OLD));
    write(&app.join("Contents/MacOS/cyber-app"), "changed");
    assert_eq!(rig.owner(), Owner::OtherHome(OLD.to_owned()));
}

#[test]
fn owner_another_home_is_a_signed_app_without_a_record() {
    let rig = Rig::new();
    rig.installed(&Spec::new(OLD));
    assert_eq!(rig.owner(), Owner::OtherHome(OLD.to_owned()));
}

#[test]
fn owner_nobody_is_an_app_that_fails_the_requirement() {
    let rig = Rig::new();
    rig.installed(&Spec {
        signed: false,
        ..Spec::new(OLDER)
    });
    assert_eq!(rig.owner(), Owner::Nobody(Some(OLDER.to_owned())));
    fs::remove_file(rig.paths.app().join("Contents/Info.plist")).unwrap();
    assert_eq!(rig.owner(), Owner::Nobody(None));
}

#[test]
fn owner_missing_is_no_app_at_all() {
    let rig = Rig::new();
    assert_eq!(rig.owner(), Owner::Missing);
}

#[test]
fn a_fresh_install_puts_the_app_in_place_and_leaves_no_staging() {
    let rig = Rig::new();
    rig.publish(&Spec::new(NEW));
    let done = rig.install(Some(NEW), false).unwrap();
    assert_eq!(done.lines, [format!("Cyber {NEW} installed.")]);
    assert_eq!(
        rig.app_hash().as_deref(),
        Some(hash_of(&rig.paths.app()).as_str())
    );
    assert!(rig.paths.app().join("Contents/Info.plist").is_file());
    assert!(rig.no_staging());
    assert!(!rig.paths.previous_dir().exists());
    assert!(matches!(rig.owner(), Owner::ThisHome(_)));
    let calls = rig.calls();
    assert!(calls.contains(&format!("get Cyber-{NEW}-aarch64-apple-darwin.zip")));
    assert!(!calls.contains(&"head".to_owned()));
}

#[test]
fn the_record_has_the_specified_shape_and_mode() {
    let rig = Rig::new();
    rig.publish(&Spec::new(NEW));
    rig.install(Some(NEW), false).unwrap();
    let json = rig.json();
    let keys: Vec<&str> = json
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        [
            "asset",
            "asset_sha256",
            "binary_sha256",
            "format",
            "path",
            "previous",
            "team",
            "version"
        ]
    );
    assert_eq!(json["format"], 1);
    assert_eq!(json["version"], NEW);
    assert_eq!(json["path"], rig.paths.app().display().to_string());
    assert_eq!(
        json["asset"],
        format!("Cyber-{NEW}-aarch64-apple-darwin.zip")
    );
    assert_eq!(json["team"], "CAW7D69X8Q");
    assert_eq!(json["asset_sha256"].as_str().unwrap().len(), 64);
    assert_eq!(json["binary_sha256"], hash_of(&rig.paths.app()));
    assert!(json["previous"].is_null());
    let mode = fs::metadata(record::path(&rig.paths.home))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn an_intel_mac_fetches_the_intel_zip() {
    let rig = Rig::new();
    rig.fake.arm.set(false);
    rig.publish(&Spec::new(NEW));
    let line = message(rig.install(Some(NEW), false));
    assert_eq!(
        line,
        "Cyber 1.2.0 is not notarised yet. Nothing was installed."
    );
    assert!(rig
        .calls()
        .contains(&"get Cyber-1.2.0-x86_64-apple-darwin.zip".to_owned()));
}

#[test]
fn an_update_swaps_and_keeps_the_old_app_as_the_previous_copy() {
    let rig = Rig::new();
    let old = rig.owned(&Spec::new(OLD));
    let old_hash = hash_of(&old);
    rig.publish(&Spec::new(NEW));
    let done = rig.update(Some(NEW)).unwrap();
    assert_eq!(done.lines, [format!("Cyber {NEW} installed.")]);
    assert_ne!(rig.app_hash().unwrap(), old_hash);
    assert_eq!(hash_of(&rig.paths.previous_app()), old_hash);
    let json = rig.json();
    assert_eq!(json["version"], NEW);
    assert_eq!(json["previous"]["version"], OLD);
    assert_eq!(json["previous"]["ours"], true);
    assert!(rig.no_staging());
}

#[test]
fn an_update_without_a_version_asks_github_for_the_latest() {
    let mut rig = Rig::new();
    rig.source = Source::github();
    rig.owned(&Spec::new(OLD));
    rig.publish(&Spec::new(NEW));
    assert_eq!(lines(rig.update(None)), [format!("Cyber {NEW} installed.")]);
    assert!(rig.calls().contains(&"head".to_owned()));
}

#[test]
fn updating_to_the_installed_version_changes_nothing() {
    let rig = Rig::new();
    rig.owned(&Spec::new(NEW));
    let before = rig.app_hash();
    let done = rig.update(Some(NEW)).unwrap();
    assert_eq!(done.lines, [format!("Cyber {NEW} is already installed.")]);
    assert_eq!(rig.app_hash(), before);
    assert!(rig.calls().is_empty());
    assert!(rig.no_staging());
}

#[test]
fn install_when_this_home_owns_the_app_behaves_as_update() {
    let rig = Rig::new();
    rig.owned(&Spec::new(NEW));
    let done = rig.install(Some(NEW), false).unwrap();
    assert_eq!(done.lines, [format!("Cyber {NEW} is already installed.")]);
    rig.publish(&Spec::new(OLDER));
    rig.reply(&[Reply::NoTerminal]);
    let line = message(rig.install(Some(OLDER), false));
    assert_eq!(
        line,
        "Going back to 1.0.0 needs a yes; run this in a terminal."
    );
}

#[test]
fn a_latest_release_older_than_the_installed_app_is_refused() {
    let mut rig = Rig::new();
    rig.source = Source::github();
    *rig.fake.latest.borrow_mut() = Ok(format!("https://example/tag/v{OLDER}"));
    rig.owned(&Spec::new(OLD));
    let before = rig.app_hash();
    assert_eq!(
        message(rig.update(None)),
        "The latest release (1.0.0) is older than the installed Cyber (1.1.0). Nothing changed."
    );
    assert_eq!(rig.app_hash(), before);
    assert!(rig.no_staging());
}

#[test]
fn an_older_version_by_flag_needs_a_yes() {
    let rig = Rig::new();
    rig.owned(&Spec::new(OLD));
    rig.publish(&Spec::new(OLDER));
    let before = rig.app_hash();
    rig.reply(&[Reply::No]);
    assert_eq!(message(rig.update(Some(OLDER))), "Nothing changed.");
    assert_eq!(
        rig.asked.borrow().last().unwrap(),
        "Install the older Cyber 1.0.0 over 1.1.0? [y/N]"
    );
    rig.reply(&[Reply::NoTerminal]);
    assert_eq!(
        message(rig.update(Some(OLDER))),
        "Going back to 1.0.0 needs a yes; run this in a terminal."
    );
    assert_eq!(rig.app_hash(), before);
    assert!(rig.no_staging());
    rig.reply(&[Reply::Yes]);
    assert_eq!(lines(rig.update(Some(OLDER))), ["Cyber 1.0.0 installed."]);
    assert_ne!(rig.app_hash(), before);
}

#[test]
fn a_bad_version_is_refused_before_anything_is_touched() {
    let rig = Rig::new();
    for bad in ["x.y", "1.2", "1.2.3.4", "../1.2.3", "1.2.-3", "", "1.2.3 "] {
        assert_eq!(
            message(rig.install(Some(bad), false)),
            format!("{bad} is not a version.")
        );
        assert_eq!(
            message(rig.update(Some(bad))),
            format!("{bad} is not a version.")
        );
    }
    assert!(rig.no_staging());
    assert!(rig.calls().is_empty());
}

#[test]
fn a_folder_source_needs_a_version() {
    let rig = Rig::new();
    let line = message(rig.install(None, false));
    assert_eq!(
        line,
        "CYBER_BASE_URL is set, so --version is required. Nothing was installed."
    );
    assert!(rig.no_staging());
}

#[test]
fn another_homes_app_is_replaced_only_after_a_yes() {
    let rig = Rig::new();
    let old = rig.installed(&Spec::new(OLD));
    let old_hash = hash_of(&old);
    rig.publish(&Spec::new(NEW));
    rig.reply(&[Reply::No]);
    assert_eq!(message(rig.install(Some(NEW), false)), "Nothing changed.");
    assert_eq!(
        rig.asked.borrow().last().unwrap(),
        "Cyber 1.1.0 in /Applications was installed from another account or home. Replace it with 1.2.0? The old one is kept for cyber app rollback. [y/N]"
    );
    assert_eq!(rig.app_hash().unwrap(), old_hash);
    rig.reply(&[Reply::NoTerminal]);
    assert_eq!(
        message(rig.install(Some(NEW), false)),
        "Cyber.app in /Applications wasn't installed by cyber app install; run with --replace to replace it."
    );
    rig.reply(&[Reply::NoTerminal]);
    assert!(message(rig.update(Some(NEW))).contains("run cyber app install --replace"));
    rig.reply(&[Reply::Yes]);
    rig.install(Some(NEW), false).unwrap();
    assert_eq!(hash_of(&rig.paths.previous_app()), old_hash);
    assert_eq!(rig.json()["previous"]["ours"], true);
}

#[test]
fn an_app_nobody_owns_is_replaced_after_a_yes_or_with_replace() {
    let rig = Rig::new();
    let old = rig.installed(&Spec {
        signed: false,
        ..Spec::new(OLDER)
    });
    let old_hash = hash_of(&old);
    rig.publish(&Spec::new(NEW));
    rig.reply(&[Reply::No]);
    assert_eq!(message(rig.install(Some(NEW), false)), "Nothing changed.");
    assert_eq!(
        rig.asked.borrow().last().unwrap(),
        "Cyber 1.0.0 is in /Applications, and cyber app install didn't put it there. Replace it with 1.2.0? The old one is kept for cyber app rollback. [y/N]"
    );
    rig.reply(&[Reply::NoTerminal]);
    assert_eq!(
        message(rig.install(Some(NEW), false)),
        "Cyber.app in /Applications wasn't installed by cyber app install; run with --replace to replace it."
    );
    let asked = rig.asked.borrow().len();
    rig.install(Some(NEW), true).unwrap();
    assert_eq!(rig.asked.borrow().len(), asked);
    assert_eq!(hash_of(&rig.paths.previous_app()), old_hash);
    assert_eq!(rig.json()["previous"]["ours"], false);
}

#[test]
fn update_and_rollback_name_the_state_when_there_is_nothing_to_act_on() {
    let rig = Rig::new();
    assert_eq!(
        message(rig.update(Some(NEW))),
        "Cyber.app is not installed. Run cyber app install."
    );
    assert_eq!(
        message(rig.rollback()),
        "Cyber.app is not installed. Run cyber app install."
    );
    assert_eq!(lines(rig.uninstall(false)), ["Cyber.app is not installed."]);
    rig.installed(&Spec {
        signed: false,
        ..Spec::new(OLDER)
    });
    let nobody = "Cyber.app in /Applications wasn't installed by cyber app install. Run cyber app install to replace it.";
    assert_eq!(message(rig.update(Some(NEW))), nobody);
    assert_eq!(message(rig.rollback()), nobody);
    let other = "cyber app uninstall removes only an app this home installed. Cyber.app in /Applications was not; move it to the Trash yourself.";
    assert_eq!(message(rig.uninstall(false)), other);
    assert!(rig.paths.app().exists());
    assert!(rig.no_staging());
}

#[test]
fn rollback_and_uninstall_for_another_homes_app_say_so() {
    let rig = Rig::new();
    rig.installed(&Spec::new(OLD));
    assert_eq!(
        message(rig.rollback()),
        "There is no previous Cyber to go back to."
    );
    let other = "cyber app uninstall removes only an app this home installed. Cyber.app in /Applications was not; move it to the Trash yourself.";
    assert_eq!(message(rig.uninstall(false)), other);
    assert!(rig.paths.app().exists());
}

#[test]
fn homebrew_blocks_every_command_but_forget() {
    let rig = Rig::new();
    fs::create_dir_all(rig.dir.path().join("brew/Caskroom/cyber")).unwrap();
    rig.owned(&Spec::new(OLD));
    let before = rig.app_hash();
    let line = "Homebrew installed Cyber.app. Use brew upgrade --cask cyber (or brew uninstall --cask cyber).";
    assert_eq!(message(rig.install(Some(NEW), false)), line);
    assert_eq!(message(rig.update(Some(NEW))), line);
    assert_eq!(message(rig.rollback()), line);
    assert_eq!(message(rig.uninstall(false)), line);
    assert_eq!(rig.app_hash(), before);
    assert!(rig.no_staging());
    assert_eq!(
        lines(rig.uninstall(true)),
        ["The record and previous copy were removed; Homebrew's Cyber.app stays."]
    );
    assert!(record::read(&rig.paths.home).is_none());
    assert!(rig.paths.app().exists());
}

fn refusal(rig: &Rig, spec: &Spec) -> String {
    rig.publish(spec);
    let before = rig.app_hash();
    let line = message(rig.update(Some(&spec.version)));
    assert_eq!(rig.app_hash(), before, "{line}");
    assert!(rig.no_staging(), "{line}");
    line
}

#[test]
fn every_refusal_before_the_swap_leaves_the_app_and_no_staging() {
    let rig = Rig::new();
    rig.owned(&Spec::new(OLD));
    let new = || Spec::new(NEW);

    rig.publish(&new());
    rig.corrupt_checksum(NEW);
    let line = message(rig.update(Some(NEW)));
    assert_eq!(
        line,
        "Cyber-1.2.0-aarch64-apple-darwin.zip doesn't match its .sha256. Nothing was installed."
    );
    assert!(rig.no_staging());

    let line = refusal(
        &rig,
        &Spec {
            shape: "two",
            ..new()
        },
    );
    assert_eq!(line, "Cyber-1.2.0-aarch64-apple-darwin.zip doesn't hold exactly one Cyber.app. Nothing was installed.");
    let line = refusal(
        &rig,
        &Spec {
            shape: "link",
            ..new()
        },
    );
    assert!(
        line.contains("doesn't hold exactly one Cyber.app"),
        "{line}"
    );
    let line = refusal(
        &rig,
        &Spec {
            shape: "wrong",
            ..new()
        },
    );
    assert!(
        line.contains("doesn't hold exactly one Cyber.app"),
        "{line}"
    );

    let line = refusal(
        &rig,
        &Spec {
            signed: false,
            ..new()
        },
    );
    assert_eq!(
        line,
        "Cyber 1.2.0 isn't signed by the Cyber project's Developer ID. Nothing was installed."
    );
    let line = refusal(
        &rig,
        &Spec {
            notarised: "reject",
            ..new()
        },
    );
    assert_eq!(
        line,
        "macOS doesn't accept Cyber 1.2.0 as notarised (rejected). Nothing was installed."
    );
    let line = refusal(
        &rig,
        &Spec {
            notarised: "developer",
            ..new()
        },
    );
    assert_eq!(line, "macOS doesn't accept Cyber 1.2.0 as notarised (source=Developer ID). Nothing was installed.");
    let line = refusal(
        &rig,
        &Spec {
            id: "dev.other.app",
            ..new()
        },
    );
    assert_eq!(
        line,
        "Cyber 1.2.0 isn't Cyber.app (its bundle id is dev.other.app). Nothing was installed."
    );

    rig.publish(&new());
    let zip = rig
        .dir
        .path()
        .join("server")
        .join("Cyber-1.2.0-aarch64-apple-darwin.zip");
    let wrong = Spec {
        version: "9.9.9".to_owned(),
        ..new()
    };
    let body = serde_json::to_string(&("normal", wrong.files())).unwrap();
    fs::write(&zip, &body).unwrap();
    let sum = record::file_sha256(&zip).unwrap();
    fs::write(
        rig.dir
            .path()
            .join("server")
            .join("Cyber-1.2.0-aarch64-apple-darwin.zip.sha256"),
        format!("{sum}  Cyber-1.2.0-aarch64-apple-darwin.zip"),
    )
    .unwrap();
    let line = message(rig.update(Some(NEW)));
    assert_eq!(
        line,
        "The app inside Cyber 1.2.0 reports version 9.9.9. Nothing was installed."
    );

    let older = "Cyber 1.2.0 is older than cyber app supports (it has no self-check). Download it from the release page.";
    assert_eq!(
        refusal(
            &rig,
            &Spec {
                self_check_key: false,
                ..new()
            }
        ),
        older
    );
    assert_eq!(
        refusal(
            &rig,
            &Spec {
                plist_contract: None,
                ..new()
            }
        ),
        older
    );

    let line = refusal(
        &rig,
        &Spec {
            engine_version: Some("1.1.9".to_owned()),
            ..new()
        },
    );
    assert_eq!(
        line,
        "The engine inside Cyber 1.2.0 reports 1.1.9. Nothing was installed."
    );
    let line = refusal(
        &rig,
        &Spec {
            engine_contract: 8,
            ..new()
        },
    );
    assert_eq!(line, "The engine inside Cyber 1.2.0 is older than its app (contract 8, needs 9). Nothing was installed.");
    let line = refusal(
        &rig,
        &Spec {
            self_check: "fail",
            ..new()
        },
    );
    assert_eq!(line, "Cyber 1.2.0 failed its self-check: self-check failed: a font does not parse. Nothing was installed.");
    let line = refusal(
        &rig,
        &Spec {
            self_check: "timeout",
            ..new()
        },
    );
    assert_eq!(
        line,
        "Cyber 1.2.0 didn't finish its self-check in 20 seconds. Nothing was installed."
    );
}

#[test]
fn a_release_without_the_plain_zip_is_not_notarised_yet() {
    let rig = Rig::new();
    rig.owned(&Spec::new(OLD));
    let before = rig.app_hash();
    assert_eq!(
        message(rig.update(Some(NEW))),
        "Cyber 1.2.0 is not notarised yet. Nothing was installed."
    );
    assert_eq!(rig.app_hash(), before);
    assert!(rig.no_staging());
}

#[test]
fn a_failed_download_says_why_and_leaves_nothing() {
    let rig = Rig::new();
    rig.owned(&Spec::new(OLD));
    rig.publish(&Spec::new(NEW));
    rig.fake.download_fails.set(true);
    assert_eq!(
        message(rig.update(Some(NEW))),
        "Couldn't download Cyber-1.2.0-aarch64-apple-darwin.zip (timed out). Nothing was installed; run the command again to retry."
    );
    assert!(rig.no_staging());
}

#[test]
fn a_standard_account_is_stopped_before_anything_is_downloaded() {
    let rig = Rig::new();
    rig.publish(&Spec::new(NEW));
    fs::set_permissions(&rig.paths.apps, fs::Permissions::from_mode(0o555)).unwrap();
    if swap::check_writable(&rig.paths).is_ok() {
        return;
    }
    let line = message(rig.install(Some(NEW), false));
    fs::set_permissions(&rig.paths.apps, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        line,
        format!(
            "This account can't write to {}. Run this from an administrator account.",
            rig.paths.apps.display()
        )
    );
    assert!(rig.calls().is_empty());
}

#[test]
fn an_open_app_is_quit_only_after_a_yes() {
    let rig = Rig::new();
    let old = rig.owned(&Spec::new(OLD));
    let before = hash_of(&old);
    rig.publish(&Spec::new(NEW));
    rig.fake.open.set(true);

    rig.reply(&[Reply::No]);
    assert_eq!(
        message(rig.update(Some(NEW))),
        "Quit Cyber, then run this again."
    );
    rig.reply(&[Reply::NoTerminal]);
    assert_eq!(
        message(rig.update(Some(NEW))),
        "Cyber is open; quit it, then run this again."
    );
    assert!(!rig.calls().contains(&"quit".to_owned()));

    rig.fake.quit_ok.set(false);
    rig.reply(&[Reply::Yes]);
    assert_eq!(
        message(rig.update(Some(NEW))),
        "Cyber is still open. Quit it, then run this again."
    );

    rig.fake.quit_ok.set(true);
    rig.fake.quit_closes.set(false);
    rig.reply(&[Reply::Yes]);
    assert_eq!(
        message(rig.update(Some(NEW))),
        "Cyber is still open. Quit it, then run this again."
    );
    assert_eq!(rig.app_hash().unwrap(), before);
    assert!(rig.no_staging());

    rig.fake.quit_closes.set(true);
    rig.reply(&[Reply::Yes]);
    rig.update(Some(NEW)).unwrap();
    assert_ne!(rig.app_hash().unwrap(), before);
    assert!(rig
        .asked
        .borrow()
        .iter()
        .any(|q| q == "Cyber is open. Quit it now? [y/N]"));
}

fn journal(rig: &Rig, phase: Phase, new: &str, old: Option<&str>) -> Journal {
    Journal {
        format: JOURNAL_FORMAT,
        phase,
        version: NEW.to_owned(),
        staged: rig.paths.new_app(),
        archive: Some(rig.paths.previous_app()),
        new_binary_sha256: new.to_owned(),
        old_binary_sha256: old.map(str::to_owned),
        old_ours: true,
        old_version: Some(OLD.to_owned()),
        home: rig.paths.home.clone(),
        new_ours: true,
        asset: Some("Cyber-1.2.0-aarch64-apple-darwin.zip".to_owned()),
        asset_sha256: Some("a".repeat(64)),
    }
}

struct Crash {
    old_hash: String,
    new_hash: String,
}

fn crash_fixture(rig: &Rig, phase: Phase, swapped: bool) -> Crash {
    let old = make_app(&rig.dir.path().join("o"), &Spec::new(OLD));
    let new = make_app(&rig.dir.path().join("n"), &Spec::new(NEW));
    let crash = Crash {
        old_hash: hash_of(&old),
        new_hash: hash_of(&new),
    };
    fs::create_dir_all(rig.paths.new_dir()).unwrap();
    let (installed, staged) = if swapped { (new, old) } else { (old, new) };
    fs::rename(&installed, rig.paths.app()).unwrap();
    fs::rename(&staged, rig.paths.new_app()).unwrap();
    let record = Record::new(OLD, &rig.paths.app(), &crash.old_hash);
    record::write(&rig.paths.home, &record).unwrap();
    swap::write_journal(
        &rig.paths,
        &journal(rig, phase, &crash.new_hash, Some(&crash.old_hash)),
    )
    .unwrap();
    crash
}

#[test]
fn recover_without_a_journal_deletes_stray_work_folders() {
    let rig = Rig::new();
    fs::create_dir_all(rig.paths.new_app()).unwrap();
    fs::create_dir_all(rig.paths.download_dir()).unwrap();
    fs::create_dir_all(rig.paths.partial_dir()).unwrap();
    let done = rig.run(recover).unwrap();
    assert!(done.lines.is_empty());
    assert!(rig.no_staging());
    assert!(!rig.paths.partial_dir().exists());
}

#[test]
fn recover_staged_with_the_old_app_installed_deletes_the_staging_folder() {
    let rig = Rig::new();
    let crash = crash_fixture(&rig, Phase::Staged, false);
    let done = rig.run(recover).unwrap();
    assert_eq!(done.lines.len(), 1);
    assert_eq!(rig.app_hash().unwrap(), crash.old_hash);
    assert!(rig.no_staging());
    assert!(!rig.paths.previous_dir().exists());
    assert_eq!(record::read(&rig.paths.home).unwrap().version, OLD);
}

#[test]
fn recover_staged_with_no_old_app_and_none_installed_clears_the_staging() {
    let rig = Rig::new();
    let new = make_app(&rig.dir.path().join("n"), &Spec::new(NEW));
    fs::create_dir_all(rig.paths.new_dir()).unwrap();
    fs::rename(&new, rig.paths.new_app()).unwrap();
    let mut j = journal(&rig, Phase::Staged, &hash_of(&rig.paths.new_app()), None);
    j.archive = None;
    swap::write_journal(&rig.paths, &j).unwrap();
    rig.run(recover).unwrap();
    assert!(!rig.paths.app().exists());
    assert!(rig.no_staging());
}

#[test]
fn recover_staged_but_already_swapped_archives_the_old_app_and_writes_the_record() {
    let rig = Rig::new();
    let crash = crash_fixture(&rig, Phase::Staged, true);
    rig.run(recover).unwrap();
    assert_eq!(rig.app_hash().unwrap(), crash.new_hash);
    assert_eq!(hash_of(&rig.paths.previous_app()), crash.old_hash);
    let record = record::read(&rig.paths.home).unwrap();
    assert_eq!(record.version, NEW);
    assert_eq!(record.binary_sha256, crash.new_hash);
    assert_eq!(record.previous.unwrap().version.as_deref(), Some(OLD));
    assert!(rig.no_staging());
}

#[test]
fn recover_swapped_finishes_the_archive_and_the_record() {
    let rig = Rig::new();
    let crash = crash_fixture(&rig, Phase::Swapped, true);
    let done = rig.run(recover).unwrap();
    assert_eq!(done.lines, ["Finished an interrupted Cyber 1.2.0 change."]);
    assert_eq!(hash_of(&rig.paths.previous_app()), crash.old_hash);
    assert_eq!(record::read(&rig.paths.home).unwrap().version, NEW);
    assert!(rig.no_staging());
}

#[test]
fn recover_swapped_when_the_archive_already_holds_the_old_app_only_removes_the_leftover() {
    let rig = Rig::new();
    let crash = crash_fixture(&rig, Phase::Swapped, true);
    fs::create_dir_all(rig.paths.previous_dir()).unwrap();
    crate::util::copy_dir(&rig.paths.new_app(), &rig.paths.previous_app()).unwrap();
    rig.run(recover).unwrap();
    assert_eq!(hash_of(&rig.paths.previous_app()), crash.old_hash);
    assert!(rig.no_staging());
}

#[test]
fn recover_archived_writes_the_record_and_removes_the_journal() {
    let rig = Rig::new();
    let crash = crash_fixture(&rig, Phase::Archived, true);
    fs::remove_dir_all(rig.paths.new_app()).unwrap();
    fs::create_dir_all(rig.paths.previous_dir()).unwrap();
    make_app(&rig.paths.previous_dir(), &Spec::new(OLD));
    rig.run(recover).unwrap();
    assert_eq!(
        record::read(&rig.paths.home).unwrap().binary_sha256,
        crash.new_hash
    );
    assert!(!rig.paths.journal_path().exists());
    assert!(rig.no_staging());
}

#[test]
fn recover_with_neither_hash_stops_and_changes_nothing() {
    let rig = Rig::new();
    crash_fixture(&rig, Phase::Swapped, true);
    write(
        &rig.paths.app().join("Contents/MacOS/cyber-app"),
        "someone else's build",
    );
    let before = fs::read_to_string(rig.paths.journal_path()).unwrap();
    let line = message(rig.run(recover));
    assert_eq!(
        line,
        "Cyber.app changed while a cyber app command was unfinished. Nothing was changed; run cyber app status."
    );
    assert_eq!(
        fs::read_to_string(rig.paths.journal_path()).unwrap(),
        before
    );
    assert!(rig.paths.new_app().exists());
    let line = message(rig.update(Some(NEW)));
    assert!(line.starts_with("Cyber.app changed while"), "{line}");
}

#[test]
fn a_journal_from_another_home_is_left_alone_and_stops_the_command() {
    let rig = Rig::new();
    crash_fixture(&rig, Phase::Swapped, true);
    let mut j = swap::read_journal(&rig.paths).unwrap().unwrap();
    j.home = PathBuf::from("/Users/someone/.cyber");
    swap::write_journal(&rig.paths, &j).unwrap();
    let line = message(rig.uninstall(false));
    assert_eq!(
        line,
        "A cyber app command from another account or home (/Users/someone/.cyber) did not finish. Run cyber app status there first."
    );
    assert!(rig.paths.journal_path().exists());
    assert!(rig.paths.new_app().exists());
}

#[test]
fn a_run_stopped_after_the_swap_is_finished_by_the_next_command() {
    let rig = Rig::new();
    let old = rig.owned(&Spec::new(OLD));
    let old_hash = hash_of(&old);
    rig.publish(&Spec::new(NEW));
    *rig.fake.fail_rename_from.borrow_mut() = Some(rig.paths.new_dir());
    let line = message(rig.update(Some(NEW)));
    assert!(line.contains("disk is full"), "{line}");
    let journal = swap::read_journal(&rig.paths).unwrap().unwrap();
    assert_eq!(journal.phase, Phase::Swapped);
    assert!(rig.paths.new_app().exists());
    *rig.fake.fail_rename_from.borrow_mut() = None;
    let done = rig.run(recover).unwrap();
    assert_eq!(done.lines.len(), 1);
    assert_eq!(hash_of(&rig.paths.previous_app()), old_hash);
    assert_eq!(record::read(&rig.paths.home).unwrap().version, NEW);
    assert!(rig.no_staging());
}

#[test]
fn a_run_stopped_before_the_record_is_finished_by_the_next_command() {
    let rig = Rig::new();
    rig.owned(&Spec::new(OLD));
    rig.publish(&Spec::new(NEW));
    let file = record::path(&rig.paths.home);
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    rig.reply(&[Reply::Yes]);
    assert!(rig.update(Some(NEW)).is_err());
    let journal = swap::read_journal(&rig.paths).unwrap().unwrap();
    assert_eq!(journal.phase, Phase::Archived);
    fs::remove_dir(&file).unwrap();
    rig.run(recover).unwrap();
    assert_eq!(record::read(&rig.paths.home).unwrap().version, NEW);
    assert!(rig.no_staging());
}

#[test]
fn a_failed_swap_changes_nothing_and_clears_the_journal() {
    let rig = Rig::new();
    let old = rig.owned(&Spec::new(OLD));
    let before = hash_of(&old);
    rig.publish(&Spec::new(NEW));
    rig.fake.swap_fails.set(true);
    let line = message(rig.update(Some(NEW)));
    assert_eq!(
        line,
        "Couldn't put Cyber 1.2.0 in place (not supported). Nothing was changed."
    );
    assert_eq!(rig.app_hash().unwrap(), before);
    assert!(rig.no_staging());
}

#[test]
fn the_archive_copies_across_volumes_and_ignores_a_leftover_partial() {
    let rig = Rig::new();
    let old = rig.owned(&Spec::new(OLD));
    let old_hash = hash_of(&old);
    rig.publish(&Spec::new(NEW));
    fs::create_dir_all(rig.paths.partial_dir().join("Cyber.app")).unwrap();
    write(&rig.paths.partial_dir().join("junk"), "left by a crash");
    *rig.fake.exdev_from.borrow_mut() = Some(rig.paths.staging());
    rig.update(Some(NEW)).unwrap();
    assert_eq!(hash_of(&rig.paths.previous_app()), old_hash);
    assert!(!rig.paths.partial_dir().exists());
    assert!(!rig.paths.previous_dir().join("junk").exists());
    assert!(rig.no_staging());
}

#[test]
fn rollback_of_an_owned_copy_is_checked_and_puts_the_old_app_back() {
    let rig = Rig::new();
    let old = rig.owned(&Spec::new(OLD));
    let old_hash = hash_of(&old);
    rig.publish(&Spec::new(NEW));
    rig.update(Some(NEW)).unwrap();
    rig.fake.calls.borrow_mut().clear();
    let done = rig.rollback().unwrap();
    assert_eq!(done.lines, ["Cyber 1.1.0 is back; 1.2.0 was removed."]);
    assert_eq!(rig.app_hash().unwrap(), old_hash);
    assert!(rig
        .fake
        .calls
        .borrow()
        .iter()
        .any(|c| c.starts_with("codesign") && c.contains("previous")));
    let json = rig.json();
    assert_eq!(json["version"], OLD);
    assert!(json["asset"].is_null());
    assert!(json["asset_sha256"].is_null());
    assert!(json["previous"].is_null());
    assert_eq!(json["binary_sha256"], old_hash);
    assert!(!rig.paths.previous_dir().exists());
    assert!(rig.no_staging());
    assert_eq!(
        message(rig.rollback()),
        "There is no previous Cyber to go back to."
    );
}

#[test]
fn rollback_to_a_copy_that_fails_its_checks_changes_nothing() {
    let rig = Rig::new();
    rig.owned(&Spec::new(OLD));
    rig.publish(&Spec::new(NEW));
    rig.update(Some(NEW)).unwrap();
    let before = rig.app_hash();
    write(
        &rig.paths.previous_app().join("Contents/.fake"),
        "signed=0\n",
    );
    let line = message(rig.rollback());
    assert!(
        line.contains("isn't signed by the Cyber project's Developer ID"),
        "{line}"
    );
    assert_eq!(rig.app_hash(), before);
    assert!(rig.paths.previous_app().exists());
    assert!(rig.no_staging());
}

#[test]
fn rollback_of_a_copy_nobody_owned_asks_skips_the_checks_and_removes_the_record() {
    let rig = Rig::new();
    let old = rig.installed(&Spec {
        signed: false,
        ..Spec::new(OLDER)
    });
    let old_hash = hash_of(&old);
    rig.publish(&Spec::new(NEW));
    rig.install(Some(NEW), true).unwrap();
    rig.fake.calls.borrow_mut().clear();

    rig.reply(&[Reply::No]);
    assert_eq!(message(rig.rollback()), "Nothing changed.");
    assert_eq!(
        rig.asked.borrow().last().unwrap(),
        "Put back Cyber 1.0.0, which was on this Mac before cyber app install replaced it? It is not a release cyber app can check. [y/N]"
    );
    rig.reply(&[Reply::NoTerminal]);
    assert_eq!(
        message(rig.rollback()),
        "Going back to 1.0.0 needs a yes; run this in a terminal."
    );
    rig.reply(&[Reply::Yes]);
    let done = rig.rollback().unwrap();
    assert_eq!(done.lines, ["Cyber 1.0.0 is back; 1.2.0 was removed."]);
    assert_eq!(rig.app_hash().unwrap(), old_hash);
    assert!(record::read(&rig.paths.home).is_none());
    assert!(!rig
        .fake
        .calls
        .borrow()
        .iter()
        .any(|c| c.contains("previous")));
    assert!(matches!(rig.owner(), Owner::Nobody(_)));
    assert!(!rig.paths.previous_dir().exists());
    assert_eq!(message(rig.rollback()), "Cyber.app in /Applications wasn't installed by cyber app install. Run cyber app install to replace it.");
}

#[test]
fn rollback_with_no_previous_copy_says_so() {
    let rig = Rig::new();
    rig.owned(&Spec::new(OLD));
    assert_eq!(
        message(rig.rollback()),
        "There is no previous Cyber to go back to."
    );
    assert!(rig.no_staging());
}

#[test]
fn uninstall_removes_the_app_the_previous_copy_and_the_record() {
    let rig = Rig::new();
    rig.owned(&Spec::new(OLD));
    rig.publish(&Spec::new(NEW));
    rig.update(Some(NEW)).unwrap();
    assert!(rig.paths.previous_app().exists());
    let done = rig.uninstall(false).unwrap();
    assert_eq!(
        done.lines,
        ["Cyber.app, its previous copy and its record were removed. The cyber command on PATH stays."]
    );
    assert!(!rig.paths.app().exists());
    assert!(!rig.paths.previous_dir().exists());
    assert!(record::read(&rig.paths.home).is_none());
    assert!(rig.no_staging());
}

#[test]
fn uninstall_of_an_open_app_asks_to_quit_first() {
    let rig = Rig::new();
    rig.owned(&Spec::new(OLD));
    rig.fake.open.set(true);
    rig.reply(&[Reply::No]);
    assert_eq!(
        message(rig.uninstall(false)),
        "Quit Cyber, then run this again."
    );
    assert!(rig.paths.app().exists());
    rig.reply(&[Reply::Yes]);
    rig.uninstall(false).unwrap();
    assert!(!rig.paths.app().exists());
}

#[test]
fn uninstall_forget_removes_only_the_record_and_the_previous_copy() {
    let rig = Rig::new();
    rig.owned(&Spec::new(OLD));
    rig.publish(&Spec::new(NEW));
    rig.update(Some(NEW)).unwrap();
    let done = rig.uninstall(true).unwrap();
    assert_eq!(
        done.lines,
        ["The record and previous copy were removed; Cyber.app stays."]
    );
    assert!(rig.paths.app().exists());
    assert!(!rig.paths.previous_dir().exists());
    assert!(record::read(&rig.paths.home).is_none());
}

fn lock_text(pid: u32, at: time::OffsetDateTime) -> String {
    let at = at
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    format!("{{\"pid\":{pid},\"home\":\"/x\",\"at\":\"{at}\"}}")
}

fn held_by(rig: &Rig, pid: u32, at: time::OffsetDateTime) {
    fs::create_dir_all(rig.paths.staging()).unwrap();
    fs::write(rig.paths.lock_path(), lock_text(pid, at)).unwrap();
}

#[test]
fn a_live_lock_stops_the_command_and_is_left_alone() {
    let rig = Rig::new();
    held_by(&rig, 4242, time::OffsetDateTime::now_utc());
    rig.fake.alive.borrow_mut().insert(4242);
    assert_eq!(
        message(rig.uninstall(false)),
        "Another cyber app command is running (pid 4242). Try again when it ends."
    );
    assert!(rig.paths.lock_path().exists());
}

#[test]
fn a_lock_whose_process_is_gone_is_taken_over() {
    let rig = Rig::new();
    held_by(&rig, 4242, time::OffsetDateTime::now_utc());
    assert_eq!(lines(rig.uninstall(false)), ["Cyber.app is not installed."]);
    assert!(rig.no_staging());
}

#[test]
fn a_lock_over_an_hour_old_is_taken_over_even_when_its_process_lives() {
    let rig = Rig::new();
    let old = time::OffsetDateTime::now_utc() - time::Duration::minutes(61);
    held_by(&rig, 4242, old);
    rig.fake.alive.borrow_mut().insert(4242);
    assert_eq!(lines(rig.uninstall(false)), ["Cyber.app is not installed."]);
    held_by(
        &rig,
        4242,
        time::OffsetDateTime::now_utc() - time::Duration::minutes(59),
    );
    assert!(rig.uninstall(false).is_err());
}

#[test]
fn the_staging_folder_lock_and_journal_are_shared_by_every_administrator() {
    let rig = Rig::new();
    let lock = swap::lock(&rig.paths, &rig.fake).unwrap();
    let mode = |p: PathBuf| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(rig.paths.staging()), 0o775);
    assert_eq!(mode(rig.paths.lock_path()), 0o664);
    let text: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(rig.paths.lock_path()).unwrap()).unwrap();
    assert_eq!(text["pid"], std::process::id());
    assert_eq!(text["home"], rig.paths.home.display().to_string());
    assert!(text["at"].is_string());
    swap::write_journal(&rig.paths, &journal(&rig, Phase::Staged, "a", None)).unwrap();
    assert_eq!(mode(rig.paths.journal_path()), 0o664);
    drop(lock);
    assert!(!rig.paths.lock_path().exists());
}

#[test]
fn status_prints_the_six_labelled_lines_in_order() {
    let rig = Rig::new();
    rig.owned(&Spec::new(OLD));
    write(
        &rig.dir.path().join("bin/cyber"),
        "version=1.0.0\ncontract=7\n",
    );
    fs::set_permissions(
        rig.dir.path().join("bin/cyber"),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    let lines = rig.run(status).unwrap();
    let labels: Vec<&str> = lines.iter().map(|l| l.split(':').next().unwrap()).collect();
    assert_eq!(
        labels,
        [
            "app",
            "owner",
            "signature",
            "previous",
            "journal",
            "engine on PATH"
        ]
    );
    assert_eq!(
        lines[0],
        format!("app: Cyber 1.1.0 at {}", rig.paths.app().display())
    );
    assert_eq!(lines[1], "owner: this home (cyber app install)");
    assert_eq!(lines[2], "signature: ok (Developer ID, team CAW7D69X8Q)");
    assert_eq!(lines[3], "previous: none");
    assert_eq!(lines[4], "journal: none");
    assert_eq!(
        lines[5],
        "engine on PATH: 1.0.0, contract 7 (the app's engine: 1.1.0, contract 9; update it from the app's Install step)"
    );
}

#[test]
fn status_reads_and_repairs_nothing() {
    let rig = Rig::new();
    crash_fixture(&rig, Phase::Swapped, true);
    let before = fs::read_to_string(rig.paths.journal_path()).unwrap();
    let lines = rig.run(status).unwrap();
    assert!(
        lines[4].starts_with("journal: unfinished (swapped)"),
        "{}",
        lines[4]
    );
    assert_eq!(
        fs::read_to_string(rig.paths.journal_path()).unwrap(),
        before
    );
    assert!(rig.paths.new_app().exists());
    assert!(!rig.paths.previous_dir().exists());
}

#[test]
fn status_for_a_missing_or_foreign_app() {
    let rig = Rig::new();
    let lines = rig.run(status).unwrap();
    assert_eq!(lines[0], "app: not installed");
    assert_eq!(lines[1], "owner: none");
    assert!(lines[5].starts_with("engine on PATH: none found"));
    rig.installed(&Spec {
        signed: false,
        ..Spec::new(OLDER)
    });
    let lines = rig.run(status).unwrap();
    assert!(lines[1].starts_with("owner: nobody"));
    assert!(lines[2].starts_with("signature: failed"));
}

#[test]
fn an_older_engine_on_path_is_named_after_an_install() {
    let rig = Rig::new();
    write(
        &rig.dir.path().join("bin/cyber"),
        "version=1.0.0\ncontract=7\n",
    );
    fs::set_permissions(
        rig.dir.path().join("bin/cyber"),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    rig.publish(&Spec::new(NEW));
    let done = rig.install(Some(NEW), false).unwrap();
    assert_eq!(done.lines[0], "Cyber 1.2.0 installed.");
    assert_eq!(
        done.lines[1],
        "The cyber on PATH is older than the app's engine (contract 7, the app's is 9); update it from the app's Install step."
    );
}

#[test]
fn health_tells_the_doctor_who_owns_the_app() {
    let rig = Rig::new();
    assert!(health(&rig.paths, &rig.fake).is_none());
    let app = rig.owned(&Spec::new(OLD));
    let h = health(&rig.paths, &rig.fake).unwrap();
    assert_eq!(h.version.as_deref(), Some(OLD));
    assert_eq!(h.standing, Standing::ThisHome);
    assert_eq!(h.app_contract, Some(9));
    assert_eq!(h.unfinished, None);
    write(&app.join("Contents/MacOS/cyber-app"), "changed");
    assert_eq!(
        health(&rig.paths, &rig.fake).unwrap().standing,
        Standing::RecordMismatch
    );
    record::remove(&rig.paths.home).unwrap();
    assert_eq!(
        health(&rig.paths, &rig.fake).unwrap().standing,
        Standing::NotRecorded
    );
    fs::create_dir_all(rig.dir.path().join("brew/Caskroom/cyber")).unwrap();
    assert_eq!(
        health(&rig.paths, &rig.fake).unwrap().standing,
        Standing::Homebrew
    );
    fs::create_dir_all(rig.paths.staging()).unwrap();
    swap::write_journal(&rig.paths, &journal(&rig, Phase::Swapped, "a", None)).unwrap();
    assert_eq!(
        health(&rig.paths, &rig.fake).unwrap().unfinished,
        Some(Phase::Swapped)
    );
}

#[test]
fn a_version_is_three_numbers() {
    for good in ["1.2.3", "0.0.0", "10.20.30"] {
        assert!(fetch::is_version(good), "{good}");
    }
    for bad in [
        "1.2", "1.2.3.4", "a.b.c", "1..3", "-1.2.3", "1.2.3-pr", "", "1.2.3/..", "1.2.3\n",
    ] {
        assert!(!fetch::is_version(bad), "{bad:?}");
    }
}

#[test]
fn the_latest_version_comes_from_the_tag_at_the_end_of_the_redirect() {
    assert_eq!(
        fetch::parse_latest("https://github.com/VanitasCaesar1/cyber/releases/tag/v1.2.3\n")
            .as_deref(),
        Some("1.2.3")
    );
    assert_eq!(
        fetch::parse_latest("https://github.com/x/releases/tag/v1.2"),
        None
    );
    assert_eq!(
        fetch::parse_latest("https://github.com/x/releases/latest"),
        None
    );
    assert_eq!(
        fetch::parse_latest("https://github.com/x/releases/tag/v1.2.3/../x"),
        None
    );
}

#[test]
fn versions_compare_by_number_not_by_text() {
    use std::cmp::Ordering::{Equal, Greater, Less};
    assert_eq!(fetch::compare("1.10.0", "1.9.0"), Some(Greater));
    assert_eq!(fetch::compare("1.0.0", "1.0.1"), Some(Less));
    assert_eq!(fetch::compare("2.0.0", "2.0.0"), Some(Equal));
    assert_eq!(fetch::compare("2.0.0", "2.0.0-dev"), None);
}

#[test]
fn a_checksum_file_names_the_asset_or_nothing() {
    let sum = "ab".repeat(32);
    assert_eq!(
        fetch::parse_checksum(&format!("{sum}  a.zip\n"), "a.zip"),
        Some(sum.clone())
    );
    assert_eq!(
        fetch::parse_checksum(&format!("{sum}\n"), "a.zip"),
        Some(sum.clone())
    );
    assert_eq!(
        fetch::parse_checksum(&format!("{sum}  b.zip\n"), "a.zip"),
        None
    );
    assert_eq!(fetch::parse_checksum("abc  a.zip", "a.zip"), None);
    assert_eq!(
        fetch::parse_checksum(&format!("{}  a.zip", sum.to_uppercase()), "a.zip"),
        None
    );
}

#[test]
fn the_base_url_may_be_a_folder_loopback_or_https_and_sets_the_protocols() {
    let github = Source::from_value(None).unwrap();
    assert_eq!(github.protocols(), Protocols::Https);
    assert_eq!(
        github.file_url("1.2.3", "a.zip"),
        "https://github.com/VanitasCaesar1/cyber/releases/download/v1.2.3/a.zip"
    );
    let file = Source::from_value(Some("file:///tmp/x/")).unwrap();
    assert_eq!(file.protocols(), Protocols::Local);
    assert_eq!(file.file_url("1.2.3", "a.zip"), "file:///tmp/x/a.zip");
    let loopback = Source::from_value(Some("http://127.0.0.1:8000/r")).unwrap();
    assert_eq!(loopback.protocols(), Protocols::Local);
    let https = Source::from_value(Some("https://mirror.example/r")).unwrap();
    assert_eq!(https.protocols(), Protocols::Https);
    for bad in [
        "http://example.com/r",
        "http://127.0.0.1.evil.com/r",
        "ftp://x",
        "/tmp/x",
    ] {
        assert!(Source::from_value(Some(bad)).is_err(), "{bad}");
    }
    assert_eq!(Source::from_value(Some("  ")).unwrap(), Source::github());
}

#[test]
fn the_engine_contract_is_read_from_the_status_line() {
    let out = "{\"event\":\"hello\"}\nnot json\n{\"event\":\"status\",\"engine\":{\"version\":\"1.2.0\",\"contract\":9}}\n";
    assert_eq!(trust::contract_of(out), Some(9));
    assert_eq!(trust::contract_of("{\"event\":\"status\"}"), None);
    assert_eq!(trust::contract_of(""), None);
}

#[test]
fn the_requirement_pins_the_team_and_a_developer_id_certificate() {
    assert!(trust::REQUIREMENT.starts_with("anchor apple generic"));
    assert!(trust::REQUIREMENT.contains("1.2.840.113635.100.6.2.6"));
    assert!(trust::REQUIREMENT.contains("1.2.840.113635.100.6.1.13"));
    assert!(trust::REQUIREMENT.ends_with("leaf[subject.OU] = \"CAW7D69X8Q\""));
}

#[test]
fn the_paths_put_the_previous_copy_in_the_home_and_the_staging_beside_the_app() {
    let paths = Paths::system(Path::new("/Users/you/.cyber"));
    assert_eq!(paths.app(), Path::new("/Applications/Cyber.app"));
    assert_eq!(paths.staging(), Path::new("/Applications/.cyber-staging"));
    assert_eq!(
        paths.new_app(),
        Path::new("/Applications/.cyber-staging/new/Cyber.app")
    );
    assert_eq!(
        paths.previous_app(),
        Path::new("/Users/you/.cyber/app/previous/Cyber.app")
    );
    assert!(paths
        .brew_prefixes
        .iter()
        .any(|p| p == Path::new("/opt/homebrew")));
    assert!(paths
        .brew_prefixes
        .iter()
        .any(|p| p == Path::new("/usr/local")));
}
