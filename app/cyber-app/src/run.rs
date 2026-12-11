use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};

use rune::Waker;

pub const HOMEBREW_BINS: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];
pub const ALREADY_RUNNING: &str = "Already running";
pub const STDERR_KEPT: usize = 4096;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    Dream,
    ScheduleInstall,
}

impl Job {
    pub fn args(self) -> &'static [&'static str] {
        match self {
            Job::Dream => &["dream"],
            Job::ScheduleInstall => &["schedule", "install"],
        }
    }

    pub fn words(self) -> String {
        self.args().join(" ")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub job: Job,
    pub succeeded: bool,
    pub code: Option<i32>,
    pub stderr: String,
    pub problem: Option<String>,
}

impl Outcome {
    pub fn details(&self) -> String {
        let mut out = String::new();
        if let Some(problem) = &self.problem {
            out.push_str(problem);
        }
        if let Some(code) = self.code {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&format!("Exit code {code}"));
        }
        if !self.stderr.trim().is_empty() {
            out.push('\n');
            out.push_str(self.stderr.trim_end());
        }
        out
    }
}

pub fn tail_of(bytes: &[u8], keep: usize) -> String {
    let from = bytes.len().saturating_sub(keep);
    String::from_utf8_lossy(&bytes[from..]).into_owned()
}

#[allow(clippy::disallowed_methods)]
fn stderr_file(job: Job) -> std::io::Result<(std::fs::File, PathBuf)> {
    let path = std::env::temp_dir().join(format!(
        "cyber-app-{}-{}.stderr",
        std::process::id(),
        job.args().join("-")
    ));
    std::fs::File::create(&path).map(|f| (f, path))
}

#[allow(clippy::disallowed_methods)]
pub fn spawn_job(
    bin: &Path,
    home: &Path,
    job: Job,
    stderr: Stdio,
) -> std::io::Result<std::process::Child> {
    use std::os::unix::process::CommandExt;
    Command::new(bin)
        .args(job.args())
        .env("CYBER_HOME", home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(stderr)
        .process_group(0)
        .spawn()
}

#[allow(clippy::disallowed_methods)]
fn wait(bin: &Path, home: &Path, job: Job) -> Outcome {
    let failed = |problem: String| Outcome {
        job,
        succeeded: false,
        code: None,
        stderr: String::new(),
        problem: Some(problem),
    };
    let Ok((file, path)) = stderr_file(job) else {
        return failed("Can't keep the run's messages.".to_owned());
    };
    let mut outcome = match spawn_job(bin, home, job, Stdio::from(file)) {
        Err(e) => failed(format!("Can't start {}: {e}", bin.display())),
        Ok(mut child) => match child.wait() {
            Ok(status) => Outcome {
                job,
                succeeded: status.success(),
                code: status.code(),
                stderr: String::new(),
                problem: None,
            },
            Err(e) => failed(format!("Lost the run: {e}")),
        },
    };
    if let Ok(bytes) = std::fs::read(&path) {
        outcome.stderr = tail_of(&bytes, STDERR_KEPT);
    }
    let _ = std::fs::remove_file(&path);
    outcome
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
    running: Vec<Job>,
    waker: Option<Waker>,
}

impl Default for Runner {
    fn default() -> Self {
        let (tx, rx) = channel();
        Runner {
            tx,
            rx,
            running: Vec::new(),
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

    pub fn is_running(&self, job: Job) -> bool {
        self.running.contains(&job)
    }

    pub fn start(&mut self, job: Job, bin: PathBuf, home: PathBuf) -> Started {
        if self.is_running(job) {
            return Started::AlreadyRunning;
        }
        self.running.push(job);
        let tx = self.tx.clone();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let _ = tx.send(wait(&bin, &home, job));
            if let Some(w) = waker {
                w();
            }
        });
        Started::Yes
    }

    pub fn finished(&mut self) -> Vec<Outcome> {
        let done: Vec<Outcome> = self.rx.try_iter().collect();
        for o in &done {
            self.running.retain(|j| *j != o.job);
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
    fn a_second_start_while_the_first_runs_starts_nothing() {
        let home = tempfile::tempdir().unwrap();
        let bin = home.path().join("cyber");
        exe(
            &bin,
            "#!/bin/sh\necho x >> \"$CYBER_HOME/starts\"\nsleep 1\n",
        );
        let mut runner = Runner::default();
        assert_eq!(
            runner.start(Job::Dream, bin.clone(), home.path().to_path_buf()),
            Started::Yes
        );
        assert_eq!(
            runner.start(Job::Dream, bin, home.path().to_path_buf()),
            Started::AlreadyRunning
        );
        assert!(runner.is_running(Job::Dream));
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let starts = std::fs::read_to_string(home.path().join("starts")).unwrap();
        assert_eq!(starts.lines().count(), 1);
    }

    #[test]
    fn the_fixed_commands_are_dream_and_schedule_install_only() {
        assert_eq!(Job::Dream.args(), ["dream"]);
        assert_eq!(Job::ScheduleInstall.args(), ["schedule", "install"]);
    }

    #[test]
    fn a_failed_run_keeps_the_exit_code_and_the_last_four_kilobytes_of_stderr() {
        let home = tempfile::tempdir().unwrap();
        let bin = home.path().join("cyber");
        exe(
            &bin,
            "#!/bin/sh\ni=0\nwhile [ $i -lt 600 ]; do echo \"line $i of the error\" >&2; i=$((i+1)); done\necho out\nexit 3\n",
        );
        let o = wait(&bin, home.path(), Job::Dream);
        assert!(!o.succeeded);
        assert_eq!(o.code, Some(3));
        assert!(o.stderr.len() <= STDERR_KEPT + 4);
        assert!(o.stderr.contains("line 599 of the error"));
        assert!(!o.stderr.contains("line 0 of"));
        assert!(!o.stderr.contains("out\n"), "standard output is discarded");
        assert!(o.details().starts_with("Exit code 3"));
    }

    #[test]
    fn the_run_has_the_home_set_its_own_process_group_and_no_time_limit() {
        let home = tempfile::tempdir().unwrap();
        let bin = home.path().join("cyber");
        exe(
            &bin,
            "#!/bin/sh\ncd \"$CYBER_HOME\"\necho \"$CYBER_HOME $1\" > out\nps -o pgid= -p $$ > pgid\nexit 3\n",
        );
        let mut child = spawn_job(&bin, home.path(), Job::Dream, Stdio::null()).unwrap();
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
