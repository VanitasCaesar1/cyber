use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use serde::Serialize;

use crate::doctor::{install_record, write_install_record};
use crate::error::{Error, Result};
use crate::hooks::write_bin_path;
use crate::util::{hex, sha256};

pub const HOMEBREW_BINS: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];

const NAME: &str = "cyber";
const EXECUTABLE: u32 = 0o755;
const TEXT_FILE_BUSY: i32 = 26;

#[derive(Debug, Clone, Serialize)]
pub struct Placed {
    pub path: PathBuf,
    pub version: String,
    pub replaced: bool,
}

fn refused(message: String) -> Error {
    Error::Refused(message)
}

fn resolved(path: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut here = path.to_path_buf();
    loop {
        if let Ok(real) = fs::canonicalize(&here) {
            return rest.iter().rev().fold(real, |acc, part| acc.join(part));
        }
        match (here.file_name().map(ToOwned::to_owned), here.parent()) {
            (Some(name), Some(parent)) => {
                rest.push(name);
                here = parent.to_path_buf();
            }
            _ => return path.to_path_buf(),
        }
    }
}

pub fn homebrew_folder(dir: &Path, bins: &[&Path]) -> bool {
    let dir = resolved(dir);
    if bins.iter().any(|bin| dir.starts_with(resolved(bin))) {
        return true;
    }
    let text = dir.to_string_lossy();
    text.contains("/Cellar/")
        || text.starts_with("/opt/homebrew/")
        || text.starts_with("/home/linuxbrew/")
        || text.contains("/.linuxbrew/")
}

fn absolute(dir: &Path) -> Result<PathBuf> {
    let joined = if dir.is_absolute() {
        dir.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| Error::io_at(dir, e))?
            .join(dir)
    };
    Ok(joined
        .components()
        .filter(|c| !matches!(c, Component::CurDir))
        .collect())
}

pub(crate) fn run_version(binary: &Path) -> Result<String> {
    let mut tries = 0;
    let output = loop {
        match Command::new(binary)
            .arg("--version")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
        {
            Err(e) if e.raw_os_error() == Some(TEXT_FILE_BUSY) && tries < 20 => {
                tries += 1;
                thread::sleep(Duration::from_millis(50));
            }
            Err(e) => {
                return Err(refused(format!(
                    "the copy did not run, so nothing was installed: {e}"
                )))
            }
            Ok(output) => break output,
        }
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let version = text
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().last());
    match version {
        Some(version) if output.status.success() => Ok(version.to_owned()),
        _ => Err(refused(
            "the copy did not answer --version, so nothing was installed".to_owned(),
        )),
    }
}

fn write_copy(temp: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(EXECUTABLE)
        .open(temp)?;
    file.write_all(bytes)?;
    file.set_permissions(fs::Permissions::from_mode(EXECUTABLE))?;
    file.sync_all()
}

fn recorded(home: &Path, target: &Path, have: &str) -> bool {
    install_record(home)
        .is_some_and(|record| record.sha256 == have && resolved(&record.binary) == resolved(target))
}

pub fn place(home: &Path, source: &Path, dir: &Path, homebrew: &[&Path]) -> Result<Placed> {
    let dir = absolute(dir)?;
    if homebrew_folder(&dir, homebrew) {
        return Err(refused(format!(
            "{} is a Homebrew folder, and Homebrew owns the files in it; upgrade with `brew upgrade cyber`. Nothing was installed.",
            dir.display()
        )));
    }
    let bytes = fs::read(source).map_err(|e| Error::io_at(source, e))?;
    let sum = hex(&sha256(&bytes));
    let target = dir.join(NAME);
    let existing = match fs::symlink_metadata(&target) {
        Ok(meta) => Some(meta),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(Error::io_at(&target, e)),
    };
    let mut identical = false;
    if let Some(meta) = &existing {
        if !meta.is_file() {
            return Err(refused(format!(
                "{} is not a plain file, so cyber did not replace it. Nothing was installed.",
                target.display()
            )));
        }
        let have = fs::read(&target).map_err(|e| Error::io_at(&target, e))?;
        let have_sum = hex(&sha256(&have));
        identical = have_sum == sum;
        if !identical && !recorded(home, &target, &have_sum) {
            return Err(refused(format!(
                "{} is not a copy cyber placed: install.json does not record it. Nothing was installed. Move it aside, or install somewhere else.",
                target.display()
            )));
        }
    }
    if identical {
        if existing.is_some_and(|m| m.permissions().mode() & 0o777 != EXECUTABLE) {
            fs::set_permissions(&target, fs::Permissions::from_mode(EXECUTABLE))
                .map_err(|e| Error::io_at(&target, e))?;
        }
        let version = run_version(&target)?;
        record(home, &target, &version, &sum)?;
        return Ok(Placed {
            path: target,
            version,
            replaced: false,
        });
    }
    fs::create_dir_all(&dir).map_err(|e| Error::io_at(&dir, e))?;
    let temp = dir.join(format!(".{NAME}.new.{}", std::process::id()));
    let _ = fs::remove_file(&temp);
    let version = write_copy(&temp, &bytes)
        .map_err(|e| Error::io_at(&temp, e))
        .and_then(|()| run_version(&temp))
        .and_then(|version| {
            fs::rename(&temp, &target)
                .map(|()| version)
                .map_err(|e| Error::io_at(&target, e))
        })
        .inspect_err(|_| {
            let _ = fs::remove_file(&temp);
        })?;
    record(home, &target, &version, &sum)?;
    Ok(Placed {
        path: target,
        version,
        replaced: existing.is_some(),
    })
}

fn record(home: &Path, target: &Path, version: &str, sum: &str) -> Result<()> {
    write_bin_path(home, target)?;
    write_install_record(home, version, target, sum)
}

pub fn install(home: &Path, dir: &Path) -> Result<Placed> {
    let source = std::env::current_exe().map_err(|e| Error::io_at(Path::new("cyber"), e))?;
    let bins = HOMEBREW_BINS.map(Path::new);
    place(home, &source, dir, &bins)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doctor::{install_check, Status};

    const SCRIPT: &str = "#!/bin/sh\necho 'cyber 9.9.9'\n";

    struct Rig {
        _dir: tempfile::TempDir,
        base: PathBuf,
    }

    impl Rig {
        fn new() -> Rig {
            let dir = tempfile::tempdir().unwrap();
            let base = fs::canonicalize(dir.path()).unwrap();
            fs::write(base.join("source"), SCRIPT).unwrap();
            fs::set_permissions(base.join("source"), fs::Permissions::from_mode(0o700)).unwrap();
            Rig { _dir: dir, base }
        }

        fn home(&self) -> PathBuf {
            self.base.join("home")
        }

        fn source(&self) -> PathBuf {
            self.base.join("source")
        }

        fn bin(&self) -> PathBuf {
            self.base.join("bin")
        }

        fn place(&self) -> Result<Placed> {
            place(&self.home(), &self.source(), &self.bin(), &[])
        }
    }

    #[test]
    fn a_new_copy_is_executable_recorded_and_passes_the_doctor() {
        let rig = Rig::new();
        let placed = rig.place().unwrap();
        assert_eq!(placed.path, rig.bin().join("cyber"));
        assert_eq!(placed.version, "9.9.9");
        assert!(!placed.replaced);
        let mode = fs::metadata(&placed.path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
        assert_eq!(fs::read_to_string(&placed.path).unwrap(), SCRIPT);
        assert_eq!(
            crate::hooks::read_bin_path(&rig.home()).unwrap(),
            placed.path
        );
        let record = install_record(&rig.home()).unwrap();
        assert_eq!(record.binary, placed.path);
        assert_eq!(record.sha256, hex(&sha256(SCRIPT.as_bytes())));
        assert_eq!(record.version, "9.9.9");
        let check = install_check(&rig.home(), &[], &[], None);
        assert_eq!(check.status, Status::Ok, "{}", check.detail);
        let names: Vec<_> = fs::read_dir(rig.bin())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names, ["cyber"]);
    }

    #[test]
    fn identical_bytes_are_not_rewritten() {
        let rig = Rig::new();
        rig.place().unwrap();
        let first = fs::metadata(rig.bin().join("cyber")).unwrap();
        let again = rig.place().unwrap();
        assert!(!again.replaced);
        let second = fs::metadata(rig.bin().join("cyber")).unwrap();
        use std::os::unix::fs::MetadataExt as _;
        assert_eq!(first.ino(), second.ino());
        assert!(install_record(&rig.home()).is_some());
    }

    #[test]
    fn identical_bytes_are_accepted_without_a_record() {
        let rig = Rig::new();
        rig.place().unwrap();
        fs::remove_file(rig.home().join("install.json")).unwrap();
        let again = rig.place().unwrap();
        assert!(!again.replaced);
        assert!(install_record(&rig.home()).is_some());
    }

    #[test]
    fn a_recorded_older_copy_is_replaced() {
        let rig = Rig::new();
        rig.place().unwrap();
        fs::write(rig.source(), "#!/bin/sh\necho 'cyber 10.0.0'\n").unwrap();
        let placed = rig.place().unwrap();
        assert!(placed.replaced);
        assert_eq!(placed.version, "10.0.0");
        let check = install_check(&rig.home(), &[], &[], None);
        assert_eq!(check.status, Status::Ok, "{}", check.detail);
    }

    #[test]
    fn an_unrecorded_cyber_is_left_alone() {
        let rig = Rig::new();
        fs::create_dir_all(rig.bin()).unwrap();
        let theirs = rig.bin().join("cyber");
        fs::write(&theirs, "someone else's\n").unwrap();
        let err = rig.place().unwrap_err();
        assert!(err.to_string().contains("not a copy cyber placed"), "{err}");
        assert_eq!(fs::read_to_string(&theirs).unwrap(), "someone else's\n");
        assert!(!rig.home().exists());
        assert_eq!(fs::read_dir(rig.bin()).unwrap().count(), 1);
    }

    #[test]
    fn a_recorded_copy_that_changed_since_is_left_alone() {
        let rig = Rig::new();
        rig.place().unwrap();
        let path = rig.bin().join("cyber");
        fs::write(&path, "edited\n").unwrap();
        fs::write(rig.source(), "#!/bin/sh\necho 'cyber 10.0.0'\n").unwrap();
        assert!(rig.place().is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "edited\n");
    }

    #[test]
    fn a_link_in_place_of_the_file_is_left_alone() {
        let rig = Rig::new();
        fs::create_dir_all(rig.bin()).unwrap();
        std::os::unix::fs::symlink(rig.source(), rig.bin().join("cyber")).unwrap();
        let err = rig.place().unwrap_err();
        assert!(err.to_string().contains("not a plain file"), "{err}");
        assert!(!rig.home().exists());
    }

    #[test]
    fn a_homebrew_folder_is_refused_and_nothing_is_written() {
        let rig = Rig::new();
        let brew = rig.base.join("brew/bin");
        let err = place(&rig.home(), &rig.source(), &brew, &[&brew]).unwrap_err();
        assert!(err.to_string().contains("Homebrew"), "{err}");
        assert!(!rig.base.join("brew").exists());
        assert!(!rig.home().exists());
        let cellar = rig.base.join("Cellar/cyber/1/bin");
        assert!(place(&rig.home(), &rig.source(), &cellar, &[]).is_err());
    }

    #[test]
    fn a_link_into_a_homebrew_folder_is_refused() {
        let rig = Rig::new();
        let brew = rig.base.join("brew");
        fs::create_dir_all(&brew).unwrap();
        let link = rig.base.join("link");
        std::os::unix::fs::symlink(&brew, &link).unwrap();
        assert!(place(&rig.home(), &rig.source(), &link, &[&brew]).is_err());
        assert!(!rig.home().exists());
    }

    #[test]
    fn a_copy_that_does_not_run_is_removed() {
        let rig = Rig::new();
        fs::write(rig.source(), "#!/bin/sh\nexit 3\n").unwrap();
        assert!(rig.place().is_err());
        assert!(!rig.bin().join("cyber").exists());
        assert_eq!(fs::read_dir(rig.bin()).unwrap().count(), 0);
        assert!(!rig.home().exists());
    }

    #[test]
    fn other_keys_in_the_install_record_stay() {
        let rig = Rig::new();
        fs::create_dir_all(rig.home()).unwrap();
        fs::write(
            rig.home().join("install.json"),
            r#"{"version":"0.1.0","target":"t","asset":"a","app":{"path":"/Applications/Cyber.app"}}"#,
        )
        .unwrap();
        fs::set_permissions(
            rig.home().join("install.json"),
            fs::Permissions::from_mode(0o600),
        )
        .unwrap();
        rig.place().unwrap();
        let text = fs::read_to_string(rig.home().join("install.json")).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["app"]["path"], "/Applications/Cyber.app");
        assert_eq!(value["version"], "9.9.9");
        assert!(value.get("asset").is_none());
        assert!(value.get("target").is_none());
        let mode = fs::metadata(rig.home().join("install.json"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
