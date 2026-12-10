use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};

use rune::Waker;

pub const HOMEBREW_BINS: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];
pub const ALREADY_RUNNING: &str = "Already running";
const LOCK_FILE: &str = "ingest.lock";
const DREAM: &str = "dream";

pub fn resolve(home: &Path, user_home: Option<&Path>) -> Option<PathBuf> {
    resolve_in(home, user_home, &HOMEBREW_BINS.map(Path::new))
}

pub fn resolve_in(home: &Path, user_home: Option<&Path>, homebrew: &[&Path]) -> Option<PathBuf> {
    let recorded = std::fs::read_to_string(home.join("bin-path"))
        .ok()
        .map(|s| PathBuf::from(s.trim()))
        .filter(|p| !p.as_os_str().is_empty() && executable(p));
    let local = user_home.map(|u| u.join(".local/bin/cyber"));
    let brewed = homebrew.iter().map(|dir| dir.join("cyber"));
    let cargo = user_home.map(|u| u.join(".cargo/bin/cyber"));
    recorded.or_else(|| {
        local
            .into_iter()
            .chain(brewed)
            .chain(cargo)
            .find(|p| executable(p))
    })
}

fn executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

pub fn dream_is_running(home: &Path) -> bool {
    File::open(home.join(LOCK_FILE))
        .is_ok_and(|f| matches!(f.try_lock(), Err(std::fs::TryLockError::WouldBlock)))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub ok: bool,
    pub problem: Option<String>,
}

#[allow(clippy::disallowed_methods)]
pub fn spawn_dream(bin: &Path, home: &Path) -> std::io::Result<std::process::Child> {
    use std::os::unix::process::CommandExt;
    Command::new(bin)
        .arg(DREAM)
        .env("CYBER_HOME", home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
}

fn wait(bin: &Path, home: &Path) -> Outcome {
    match spawn_dream(bin, home) {
        Err(e) => Outcome {
            ok: false,
            problem: Some(format!("Can't start {}: {e}", bin.display())),
        },
        Ok(mut child) => match child.wait() {
            Ok(status) => Outcome {
                ok: status.success(),
                problem: None,
            },
            Err(e) => Outcome {
                ok: false,
                problem: Some(format!("Lost the run: {e}")),
            },
        },
    }
}

#[allow(clippy::disallowed_methods)]
pub fn open_in_terminal(bin: &Path, home: &Path, args: &[&str]) -> Result<(), String> {
    let quote = |s: &str| format!("'{}'", s.replace('\'', "'\\''"));
    let words: Vec<String> = args.iter().map(|a| quote(a)).collect();
    let shell = format!(
        "CYBER_HOME={} {} {}",
        quote(&home.to_string_lossy()),
        quote(&bin.to_string_lossy()),
        words.join(" ")
    );
    let script = format!(
        "tell application \"Terminal\"\nactivate\ndo script \"{}\"\nend tell",
        shell.replace('\\', "\\\\").replace('"', "\\\"")
    );
    Command::new("osascript")
        .args(["-e", &script])
        .output()
        .map_err(|e| format!("Can't open Terminal: {e}"))
        .and_then(|o| {
            o.status.success().then_some(()).ok_or_else(|| {
                format!(
                    "Terminal did not open: {}",
                    String::from_utf8_lossy(&o.stderr).trim()
                )
            })
        })
}

pub struct Runner {
    tx: Sender<Outcome>,
    rx: Receiver<Outcome>,
    running: bool,
    waker: Option<Waker>,
}

impl Default for Runner {
    fn default() -> Self {
        let (tx, rx) = channel();
        Runner {
            tx,
            rx,
            running: false,
            waker: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Started {
    Yes,
    AlreadyRunning,
}

impl Runner {
    pub fn set_waker(&mut self, waker: Waker) {
        self.waker = Some(waker);
    }

    pub fn dream_running(&self) -> bool {
        self.running
    }

    pub fn start_dream(&mut self, bin: PathBuf, home: PathBuf) -> Started {
        if self.running || dream_is_running(&home) {
            return Started::AlreadyRunning;
        }
        self.running = true;
        let tx = self.tx.clone();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let _ = tx.send(wait(&bin, &home));
            if let Some(w) = waker {
                w();
            }
        });
        Started::Yes
    }

    pub fn finished(&mut self) -> Vec<Outcome> {
        let done: Vec<Outcome> = self.rx.try_iter().collect();
        if !done.is_empty() {
            self.running = false;
        }
        done
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;

    fn exe(path: &Path, body: &str) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn the_binary_is_found_recorded_then_local_then_homebrew_then_cargo_and_never_on_path() {
        let home = tempfile::tempdir().unwrap();
        let user = tempfile::tempdir().unwrap();
        let brew = tempfile::tempdir().unwrap();
        let brews = [brew.path()];
        let find = || resolve_in(home.path(), Some(user.path()), &brews);
        assert_eq!(find(), None);
        let cargo = user.path().join(".cargo/bin/cyber");
        exe(&cargo, "#!/bin/sh\n");
        assert_eq!(find(), Some(cargo));
        let brewed = brew.path().join("cyber");
        exe(&brewed, "#!/bin/sh\n");
        assert_eq!(find(), Some(brewed));
        let local = user.path().join(".local/bin/cyber");
        exe(&local, "#!/bin/sh\n");
        assert_eq!(find(), Some(local));
        let recorded = home.path().join("elsewhere/cyber");
        exe(&recorded, "#!/bin/sh\n");
        std::fs::write(
            home.path().join("bin-path"),
            format!("{}\n", recorded.display()),
        )
        .unwrap();
        assert_eq!(find(), Some(recorded));
    }

    #[test]
    fn a_recorded_path_that_is_gone_or_not_executable_is_skipped() {
        let home = tempfile::tempdir().unwrap();
        let user = tempfile::tempdir().unwrap();
        let cargo = user.path().join(".cargo/bin/cyber");
        exe(&cargo, "#!/bin/sh\n");
        std::fs::write(home.path().join("bin-path"), "/nonexistent/cyber\n").unwrap();
        assert_eq!(resolve_in(home.path(), Some(user.path()), &[]), Some(cargo));
        let plain = home.path().join("plain");
        std::fs::write(&plain, "x").unwrap();
        std::fs::write(
            home.path().join("bin-path"),
            plain.to_string_lossy().as_ref(),
        )
        .unwrap();
        assert!(resolve_in(home.path(), None, &[]).is_none());
    }

    #[test]
    fn a_held_lock_means_already_running_and_nothing_starts() {
        let home = tempfile::tempdir().unwrap();
        let bin = home.path().join("cyber");
        exe(&bin, "#!/bin/sh\ntouch started\n");
        let held = File::create(home.path().join(LOCK_FILE)).unwrap();
        held.try_lock().unwrap();
        assert!(dream_is_running(home.path()));
        let mut runner = Runner::default();
        let started = runner.start_dream(bin, home.path().to_path_buf());
        assert_eq!(started, Started::AlreadyRunning);
        assert!(!runner.dream_running());
        assert!(!home.path().join("started").exists());
        held.unlock().unwrap();
        assert!(!dream_is_running(home.path()));
    }

    #[test]
    fn the_run_has_the_home_set_its_own_process_group_and_no_time_limit() {
        let home = tempfile::tempdir().unwrap();
        let bin = home.path().join("cyber");
        exe(
            &bin,
            "#!/bin/sh\ncd \"$CYBER_HOME\"\necho \"$CYBER_HOME $1\" > out\nps -o pgid= -p $$ > pgid\nexit 3\n",
        );
        let mut child = spawn_dream(&bin, home.path()).unwrap();
        let pid = child.id();
        let status = child.wait().unwrap();
        assert_eq!(status.code(), Some(3));
        let out = std::fs::read_to_string(home.path().join("out")).unwrap();
        assert_eq!(out.trim(), format!("{} dream", home.path().display()));
        let pgid: u32 = std::fs::read_to_string(home.path().join("pgid"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert_eq!(
            pgid, pid,
            "it leads its own group, so quitting the app leaves it running"
        );
    }
}
