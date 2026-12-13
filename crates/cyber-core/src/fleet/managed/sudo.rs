use std::io::{self, Read as _};
use std::process::{Command, Stdio};
use std::time::Duration;

use wait_timeout::ChildExt as _;

use super::rule::{geteuid, Accounts, SystemAccounts};

const SUDO_TIMEOUT: Duration = Duration::from_secs(5);
const OUTPUT_LIMIT: u64 = 1 << 20;

pub fn parse_sudo_list(output: &str) -> bool {
    output.lines().any(|line| {
        line.contains("NOPASSWD:") || line.split([' ', ',']).any(|word| word == "!authenticate")
    })
}

pub(crate) struct Ran {
    pub success: bool,
    pub text: String,
}

fn run_sudo(args: &[&str]) -> Option<Ran> {
    let mut child = match Command::new("sudo")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
        Err(_) => return None,
    };
    let stdout = child.stdout.take()?;
    let stderr = child.stderr.take()?;
    let read = |source: Box<dyn io::Read + Send>| {
        std::thread::spawn(move || {
            let mut out = String::new();
            let _ = source.take(OUTPUT_LIMIT).read_to_string(&mut out);
            out
        })
    };
    let out = read(Box::new(stdout));
    let err = read(Box::new(stderr));
    let status = match child.wait_timeout(SUDO_TIMEOUT) {
        Ok(Some(status)) => status,
        _ => {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
    };
    let mut text = out.join().ok()?;
    text.push_str(&err.join().ok()?);
    Some(Ran {
        success: status.success(),
        text,
    })
}

pub(crate) fn decide(
    as_user: bool,
    run: &dyn Fn(&[&str]) -> Option<Ran>,
    user: &str,
) -> Option<bool> {
    if as_user {
        return run(&["-n", "true"]).map(|r| r.success);
    }
    let ran = run(&["-n", "-l", "-U", user])?;
    Some(parse_sudo_list(&ran.text))
}

pub fn sudo_without_password(user: &str) -> Option<bool> {
    let euid = geteuid();
    let target = SystemAccounts.lookup(user)?;
    if euid == target.uid {
        return decide(true, &run_sudo, user);
    }
    if euid == 0 {
        return decide(false, &run_sudo, user);
    }
    None
}
