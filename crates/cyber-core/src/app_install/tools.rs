use std::io;
use std::path::Path;
use std::time::Duration;

use super::fetch::Protocols;

pub type Reason<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Download {
    Missing,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelfCheck {
    Passed,
    Failed(String),
    TimedOut,
}

pub trait Tools {
    fn curl_head(&self, url: &str, protocols: Protocols) -> Reason<String>;
    fn curl_get(
        &self,
        url: &str,
        dest: &Path,
        protocols: Protocols,
    ) -> std::result::Result<(), Download>;
    fn ditto_unpack(&self, zip: &Path, dest: &Path) -> Reason<()>;
    fn codesign_verify(&self, path: &Path, requirement: &str) -> Reason<()>;
    fn spctl_assess(&self, path: &Path) -> Reason<String>;
    fn plist_read(&self, plist: &Path, key: &str) -> Option<String>;
    fn run_engine_version(&self, engine: &Path) -> Reason<String>;
    fn run_engine_status(&self, engine: &Path, scratch: &Path) -> Reason<String>;
    fn self_check(&self, executable: &Path, timeout: Duration) -> SelfCheck;
    fn running(&self, app: &Path) -> bool;
    fn process_alive(&self, pid: u32) -> bool;
    fn quit_app(&self, app: &Path) -> Reason<()>;
    fn is_arm64(&self) -> bool;
    fn swap(&self, a: &Path, b: &Path) -> io::Result<()>;
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    fn copy_tree(&self, from: &Path, to: &Path) -> Reason<()>;
}

#[cfg(target_os = "macos")]
pub use system::SystemTools;

#[cfg(target_os = "macos")]
mod system {
    use std::ffi::CString;
    use std::io::{self, Read as _};
    use std::os::unix::ffi::OsStrExt as _;
    use std::path::Path;
    use std::process::{Command, Stdio};
    use std::time::Duration;

    use wait_timeout::ChildExt as _;

    use super::{Download, Reason, SelfCheck, Tools};
    use crate::app_install::fetch::Protocols;

    const CURL: &str = "/usr/bin/curl";
    const CODESIGN: &str = "/usr/bin/codesign";
    const SPCTL: &str = "/usr/sbin/spctl";
    const PLUTIL: &str = "/usr/bin/plutil";
    const DITTO: &str = "/usr/bin/ditto";
    const OSASCRIPT: &str = "/usr/bin/osascript";
    const PS: &str = "/bin/ps";
    const SYSCTL: &str = "/usr/sbin/sysctl";
    const BUNDLE_ID: &str = "dev.cyber.app";
    const CURL_HTTP_ERROR: i32 = 22;

    #[derive(Debug, Default, Clone, Copy)]
    pub struct SystemTools;

    fn command(program: &str) -> Command {
        Command::new(program)
    }

    fn proto(protocols: Protocols) -> &'static str {
        match protocols {
            Protocols::Https => "=https",
            Protocols::Local => "=https,file,http",
        }
    }

    fn first_line(text: &str) -> String {
        text.lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("no output")
            .to_owned()
    }

    fn quiet(program: &str, args: &[&std::ffi::OsStr]) -> Reason<std::process::Output> {
        command(program)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("{program} did not start: {e}"))
    }

    impl Tools for SystemTools {
        fn curl_head(&self, url: &str, protocols: Protocols) -> Reason<String> {
            let output = command(CURL)
                .args(["-fsLI", "-o", "/dev/null", "-w", "%{url_effective}"])
                .args(["--proto", proto(protocols), "--max-time", "60", "--", url])
                .stdin(Stdio::null())
                .output()
                .map_err(|e| format!("curl did not start: {e}"))?;
            if output.status.success() {
                Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
            } else {
                Err(first_line(&String::from_utf8_lossy(&output.stderr)))
            }
        }

        fn curl_get(
            &self,
            url: &str,
            dest: &Path,
            protocols: Protocols,
        ) -> std::result::Result<(), Download> {
            use std::io::IsTerminal as _;
            let progress = if io::stderr().is_terminal() {
                "--progress-bar"
            } else {
                "-sS"
            };
            let output = command(CURL)
                .args(["-fL", progress, "--proto", proto(protocols), "-o"])
                .arg(dest)
                .args(["--", url])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::inherit())
                .status()
                .map_err(|e| Download::Failed(format!("curl did not start: {e}")))?;
            match output.code() {
                Some(0) => Ok(()),
                Some(CURL_HTTP_ERROR) => Err(Download::Missing),
                Some(code) => Err(Download::Failed(format!("curl exited with {code}"))),
                None => Err(Download::Failed("curl was stopped".to_owned())),
            }
        }

        fn ditto_unpack(&self, zip: &Path, dest: &Path) -> Reason<()> {
            let output = quiet(
                DITTO,
                &[
                    "-x".as_ref(),
                    "-k".as_ref(),
                    zip.as_os_str(),
                    dest.as_os_str(),
                ],
            )?;
            if output.status.success() {
                Ok(())
            } else {
                Err(first_line(&String::from_utf8_lossy(&output.stderr)))
            }
        }

        fn codesign_verify(&self, path: &Path, requirement: &str) -> Reason<()> {
            let requirement = format!("-R={requirement}");
            let output = quiet(
                CODESIGN,
                &[
                    "--verify".as_ref(),
                    "--strict".as_ref(),
                    "--deep".as_ref(),
                    requirement.as_ref(),
                    path.as_os_str(),
                ],
            )?;
            if output.status.success() {
                Ok(())
            } else {
                Err(first_line(&String::from_utf8_lossy(&output.stderr)))
            }
        }

        fn spctl_assess(&self, path: &Path) -> Reason<String> {
            let output = quiet(
                SPCTL,
                &[
                    "--assess".as_ref(),
                    "--type".as_ref(),
                    "execute".as_ref(),
                    "-v".as_ref(),
                    path.as_os_str(),
                ],
            )?;
            let text = format!(
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            if output.status.success() {
                Ok(text)
            } else {
                Err(first_line(&text))
            }
        }

        fn plist_read(&self, plist: &Path, key: &str) -> Option<String> {
            let output = quiet(
                PLUTIL,
                &[
                    "-extract".as_ref(),
                    key.as_ref(),
                    "raw".as_ref(),
                    "-o".as_ref(),
                    "-".as_ref(),
                    plist.as_os_str(),
                ],
            )
            .ok()?;
            output
                .status
                .success()
                .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
                .filter(|text| !text.is_empty())
        }

        fn run_engine_version(&self, engine: &Path) -> Reason<String> {
            crate::onboard::install::run_version(engine).map_err(|e| e.to_string())
        }

        fn run_engine_status(&self, engine: &Path, scratch: &Path) -> Reason<String> {
            let output = command_at(engine)
                .args(["onboard", "status"])
                .env("HOME", scratch.join("user"))
                .env("CYBER_HOME", scratch.join("home"))
                .env_remove("CLAUDE_CONFIG_DIR")
                .env_remove("CODEX_HOME")
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .map_err(|e| format!("the engine did not start: {e}"))?;
            if output.status.success() {
                Ok(String::from_utf8_lossy(&output.stdout).into_owned())
            } else {
                Err("onboard status failed".to_owned())
            }
        }

        fn self_check(&self, executable: &Path, timeout: Duration) -> SelfCheck {
            let mut child = match command_at(executable)
                .arg("--self-check")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
            {
                Ok(child) => child,
                Err(e) => return SelfCheck::Failed(format!("it did not start: {e}")),
            };
            let status = match child.wait_timeout(timeout) {
                Ok(Some(status)) => status,
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return SelfCheck::TimedOut;
                }
                Err(e) => return SelfCheck::Failed(e.to_string()),
            };
            let mut text = String::new();
            if let Some(mut out) = child.stdout.take() {
                let _ = out.read_to_string(&mut text);
            }
            if let Some(mut err) = child.stderr.take() {
                let _ = err.read_to_string(&mut text);
            }
            if status.success() {
                SelfCheck::Passed
            } else {
                SelfCheck::Failed(first_line(&text))
            }
        }

        fn running(&self, app: &Path) -> bool {
            let Ok(output) = quiet(PS, &["-axo".as_ref(), "comm=".as_ref()]) else {
                return false;
            };
            let prefix = app.join("Contents").join("MacOS");
            let prefix = prefix.to_string_lossy();
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .any(|line| line.trim_start().starts_with(prefix.as_ref()))
        }

        fn process_alive(&self, pid: u32) -> bool {
            quiet(PS, &["-p".as_ref(), pid.to_string().as_ref()])
                .is_ok_and(|output| output.status.success())
        }

        fn quit_app(&self, _app: &Path) -> Reason<()> {
            let script = format!("tell application id \"{BUNDLE_ID}\" to quit");
            let output = quiet(OSASCRIPT, &["-e".as_ref(), script.as_ref()])?;
            if output.status.success() {
                Ok(())
            } else {
                Err(first_line(&String::from_utf8_lossy(&output.stderr)))
            }
        }

        fn is_arm64(&self) -> bool {
            quiet(SYSCTL, &["-n".as_ref(), "hw.optional.arm64".as_ref()])
                .is_ok_and(|output| String::from_utf8_lossy(&output.stdout).trim() == "1")
        }

        fn swap(&self, a: &Path, b: &Path) -> io::Result<()> {
            let a = CString::new(a.as_os_str().as_bytes())
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
            let b = CString::new(b.as_os_str().as_bytes())
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
            // SAFETY: both pointers come from live CStrings that outlive the call.
            let status = unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) };
            if status == 0 {
                Ok(())
            } else {
                Err(io::Error::last_os_error())
            }
        }

        fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
            std::fs::rename(from, to)
        }

        fn copy_tree(&self, from: &Path, to: &Path) -> Reason<()> {
            let output = quiet(DITTO, &[from.as_os_str(), to.as_os_str()])?;
            if output.status.success() {
                Ok(())
            } else {
                Err(first_line(&String::from_utf8_lossy(&output.stderr)))
            }
        }
    }

    fn command_at(path: &Path) -> Command {
        Command::new(path)
    }
}
