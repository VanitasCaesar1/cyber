use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

#[derive(Debug, Clone, Default)]
pub struct Policy {
    pub run_dir: PathBuf,
    pub home: Option<PathBuf>,
    pub cyber_home: Option<PathBuf>,
    pub workspace: Option<PathBuf>,
    pub read: Vec<PathBuf>,
    pub write: Vec<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    SandboxExec,
    Bwrap,
    None,
}

const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";

pub fn kind() -> Kind {
    static KIND: OnceLock<Kind> = OnceLock::new();
    *KIND.get_or_init(|| {
        if cfg!(target_os = "macos") && Path::new(SANDBOX_EXEC).is_file() {
            return Kind::SandboxExec;
        }
        if cfg!(target_os = "linux") {
            let works = Command::new("bwrap")
                .args(["--ro-bind", "/", "/", "--dev", "/dev", "--", "true"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            if works {
                return Kind::Bwrap;
            }
        }
        Kind::None
    })
}

pub fn available() -> bool {
    kind() != Kind::None
}

pub fn kind_name() -> &'static str {
    match kind() {
        Kind::SandboxExec => "sandbox-exec",
        Kind::Bwrap => "bwrap",
        Kind::None if cfg!(target_os = "linux") => "no working bwrap; install bubblewrap",
        Kind::None => "no sandbox on this system",
    }
}

fn real(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

pub fn install_paths(program: &Path, home: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let home = home.map(real);
    let mut add = |file: &Path| {
        let mut dir = file.parent().map(Path::to_path_buf);
        if let Some(up) = dir.as_deref().and_then(Path::parent) {
            let too_broad = home
                .as_deref()
                .is_some_and(|h| up == h || up.parent() == Some(h));
            if !too_broad {
                dir = Some(up.to_path_buf());
            }
        }
        if let Some(dir) = dir {
            let too_broad = home.as_deref().is_some_and(|h| dir == h);
            if !too_broad && !out.contains(&dir) {
                out.push(dir);
            }
        }
    };
    let canonical = real(program);
    add(&canonical);
    if fs::symlink_metadata(program).is_ok_and(|m| m.file_type().is_symlink()) {
        out.push(program.to_path_buf());
    } else if canonical != program {
        add(program);
    }
    out
}

fn sbpl(path: &Path) -> String {
    let text = path.display().to_string();
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

pub fn macos_profile(policy: &Policy) -> String {
    let mut p = String::from("(version 1)\n(allow default)\n");
    let mut denied = Vec::new();
    for dir in [&policy.home, &policy.cyber_home, &policy.workspace]
        .into_iter()
        .flatten()
    {
        denied.push(real(dir));
    }
    for dir in &denied {
        p.push_str(&format!("(deny file-read-data (subpath {}))\n", sbpl(dir)));
    }
    p.push_str("(deny file-write* (subpath \"/\"))\n");
    p.push_str(
        "(allow file-write* (subpath \"/private/var/folders\") (subpath \"/private/tmp\") (subpath \"/dev\"))\n",
    );
    for dir in &denied {
        p.push_str(&format!("(deny file-write* (subpath {}))\n", sbpl(dir)));
    }
    let run = real(&policy.run_dir);
    let mut allow_read = vec![run.clone()];
    allow_read.extend(policy.read.iter().map(|p| real(p)));
    allow_read.extend(policy.write.iter().map(|p| real(p)));
    for path in &allow_read {
        p.push_str(&format!(
            "(allow file-read-data (subpath {}))\n",
            sbpl(path)
        ));
    }
    let mut allow_write = vec![run];
    allow_write.extend(policy.write.iter().map(|p| real(p)));
    for path in &allow_write {
        p.push_str(&format!("(allow file-write* (subpath {}))\n", sbpl(path)));
    }
    p
}

pub fn bwrap_args(policy: &Policy) -> Vec<String> {
    let mut a: Vec<String> = [
        "--ro-bind",
        "/",
        "/",
        "--dev",
        "/dev",
        "--proc",
        "/proc",
        "--tmpfs",
        "/tmp",
        "--die-with-parent",
    ]
    .map(String::from)
    .to_vec();
    for dir in [&policy.home, &policy.cyber_home, &policy.workspace]
        .into_iter()
        .flatten()
    {
        let dir = real(dir);
        if dir.is_dir() {
            a.extend(["--tmpfs".into(), dir.display().to_string()]);
        }
    }
    for path in &policy.read {
        let path = real(path);
        if path.exists() {
            let shown = path.display().to_string();
            a.extend(["--ro-bind".into(), shown.clone(), shown]);
        }
    }
    let mut writable = vec![real(&policy.run_dir)];
    writable.extend(policy.write.iter().map(|p| real(p)));
    for path in writable {
        if path.exists() {
            let shown = path.display().to_string();
            a.extend(["--bind".into(), shown.clone(), shown]);
        }
    }
    a
}

pub fn wrap(argv: &[String], policy: &Policy) -> Option<Vec<String>> {
    match kind() {
        Kind::SandboxExec => {
            let mut out = vec![
                SANDBOX_EXEC.to_owned(),
                "-p".to_owned(),
                macos_profile(policy),
            ];
            out.extend(argv.iter().cloned());
            Some(out)
        }
        Kind::Bwrap => {
            let mut out = vec!["bwrap".to_owned()];
            out.extend(bwrap_args(policy));
            out.push("--".to_owned());
            out.extend(argv.iter().cloned());
            Some(out)
        }
        Kind::None => None,
    }
}

pub fn claude_paths(account: &Path, home: Option<&Path>) -> Vec<PathBuf> {
    let mut out = vec![
        account.to_path_buf(),
        crate::usage::meter::settings_file(account),
    ];
    if let Some(home) = home {
        if cfg!(target_os = "macos") {
            out.push(home.join("Library/Keychains"));
        }
        out.push(home.join(".local/state/claude"));
        out.push(home.join(".cache/claude"));
        out.push(home.join("Library/Caches/claude-cli-nodejs"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_paths_never_open_the_home_folder() {
        let dir = tempfile::tempdir().unwrap();
        let home = real(dir.path());
        let versions = home.join(".local/share/claude/versions");
        fs::create_dir_all(&versions).unwrap();
        fs::create_dir_all(home.join(".local/bin")).unwrap();
        let binary = versions.join("2.1.0");
        fs::write(&binary, "x").unwrap();
        let link = home.join(".local/bin/claude");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&binary, &link).unwrap();
        let paths = install_paths(&link, Some(&home));
        assert!(
            paths.contains(&home.join(".local/share/claude")),
            "{paths:?}"
        );
        assert!(paths.contains(&link), "{paths:?}");
        assert!(!paths.contains(&home.join(".local")), "{paths:?}");
        assert!(!paths.contains(&home), "{paths:?}");

        fs::create_dir_all(home.join("bin")).unwrap();
        fs::write(home.join("bin/tool"), "x").unwrap();
        assert_eq!(
            install_paths(&home.join("bin/tool"), Some(&home)),
            [home.join("bin")]
        );
    }

    #[test]
    fn the_macos_profile_denies_home_and_allows_the_run_folder() {
        let policy = Policy {
            run_dir: "/h/.cyber/model-runs/01X".into(),
            home: Some("/h".into()),
            cyber_home: Some("/h/.cyber".into()),
            workspace: Some("/w".into()),
            read: vec!["/h/.local/share/claude".into()],
            write: vec!["/h/.claude".into()],
        };
        let p = macos_profile(&policy);
        assert!(p.contains("(deny file-read-data (subpath \"/h\"))"));
        assert!(p.contains("(deny file-read-data (subpath \"/w\"))"));
        assert!(p.contains("(allow file-read-data (subpath \"/h/.cyber/model-runs/01X\"))"));
        assert!(p.contains("(allow file-write* (subpath \"/h/.claude\"))"));
        assert!(p.contains("(allow file-read-data (subpath \"/h/.local/share/claude\"))"));
        assert!(p.find("deny file-read-data").unwrap() < p.find("allow file-read-data").unwrap());
        assert_eq!(sbpl(Path::new("/a \"b\"")), "\"/a \\\"b\\\"\"");
    }

    #[test]
    fn a_sandboxed_stub_reaches_only_its_run_folder() {
        if !available() {
            eprintln!("no sandbox here: {}", kind_name());
            return;
        }
        let _serial = crate::util::serial();
        let dir = tempfile::tempdir().unwrap();
        let root = real(dir.path());
        let home = root.join("home");
        let cyber_home = home.join(".cyber");
        let run = cyber_home.join("model-runs/01RUN");
        let workspace = root.join("work");
        for d in [&run, &workspace] {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(home.join("secret.txt"), "home-canary").unwrap();
        fs::write(cyber_home.join("canary.txt"), "cyber-canary").unwrap();
        fs::write(workspace.join("canary.txt"), "workspace-canary").unwrap();
        fs::write(run.join("prompt.txt"), "run-ok").unwrap();
        let policy = Policy {
            run_dir: run.clone(),
            home: Some(home.clone()),
            cyber_home: Some(cyber_home.clone()),
            workspace: Some(workspace.clone()),
            read: Vec::new(),
            write: Vec::new(),
        };
        let script = format!(
            "cat {h} 2>/dev/null; cat {hh} 2>/dev/null; cat {w} 2>/dev/null; \
             echo out > {home_out} 2>/dev/null; cat {run}/prompt.txt; echo wrote > {run}/reply.txt",
            h = home.join("secret.txt").display(),
            hh = cyber_home.join("canary.txt").display(),
            w = workspace.join("canary.txt").display(),
            home_out = home.join("written.txt").display(),
            run = run.display(),
        );
        let argv = vec!["/bin/sh".to_owned(), "-c".to_owned(), script];
        let wrapped = wrap(&argv, &policy).unwrap();
        let out = Command::new(&wrapped[0])
            .args(&wrapped[1..])
            .current_dir(&run)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            stdout.contains("run-ok"),
            "{stdout} {}",
            String::from_utf8_lossy(&out.stderr)
        );
        for canary in ["home-canary", "cyber-canary", "workspace-canary"] {
            assert!(!stdout.contains(canary), "read {canary}: {stdout}");
        }
        assert!(!home.join("written.txt").exists());
        assert_eq!(
            fs::read_to_string(run.join("reply.txt")).unwrap(),
            "wrote\n"
        );
    }
}
