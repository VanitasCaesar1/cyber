use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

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

const ENTRY_NOTE: &str = "notes/START HERE.md";

const BASH_PATHS: &str = "cat src/main.rs src/lib.rs README.md && grep -rn TODO crates docs tests /usr/include ~/notes && cp a.txt b.txt out/ && ls -la src tests";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Case {
    Spawn,
    GuardBash,
    GuardBashPaths,
    GuardRead,
    GuardBlocked,
    SessionStart,
    Prompt,
    SessionEnd,
}

impl Case {
    pub const ALL: [Case; 8] = [
        Case::Spawn,
        Case::GuardBash,
        Case::GuardBashPaths,
        Case::GuardRead,
        Case::GuardBlocked,
        Case::SessionStart,
        Case::Prompt,
        Case::SessionEnd,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Case::Spawn => "spawn: cyber --version",
            Case::GuardBash => "guard check: Bash ls, allowed",
            Case::GuardBashPaths => "guard check: Bash with path arguments, allowed",
            Case::GuardRead => "guard check: Read a note, allowed",
            Case::GuardBlocked => "guard check: Write into the Cyber home, blocked",
            Case::SessionStart => "hook session-start: a new session",
            Case::Prompt => "hook prompt: the session's first prompt",
            Case::SessionEnd => "hook session-end",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Case::Spawn => "spawn",
            Case::GuardBash => "guard_bash",
            Case::GuardBashPaths => "guard_bash_paths",
            Case::GuardRead => "guard_read",
            Case::GuardBlocked => "guard_blocked",
            Case::SessionStart => "session_start",
            Case::Prompt => "prompt",
            Case::SessionEnd => "session_end",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub runs: usize,
    pub warmup: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Summary {
    pub n: usize,
    pub min: Duration,
    pub p50: Duration,
    pub p99: Duration,
    pub max: Duration,
    pub mean: Duration,
}

#[derive(Debug)]
pub struct Report {
    pub cyber_version: String,
    pub os: &'static str,
    pub arch: &'static str,
    pub runs: usize,
    pub warmup: usize,
    pub cases: Vec<(Case, Summary)>,
}

pub fn percentile(sorted: &[Duration], p: u32) -> Duration {
    if sorted.is_empty() {
        return Duration::ZERO;
    }
    let rank = (sorted.len() * p as usize).div_ceil(100);
    sorted[rank.clamp(1, sorted.len()) - 1]
}

pub fn summarize(samples: &[Duration]) -> Summary {
    let mut sorted = samples.to_vec();
    sorted.sort();
    let total: Duration = sorted.iter().sum();
    let n = sorted.len();
    Summary {
        n,
        min: sorted.first().copied().unwrap_or_default(),
        p50: percentile(&sorted, 50),
        p99: percentile(&sorted, 99),
        max: sorted.last().copied().unwrap_or_default(),
        mean: if n == 0 {
            Duration::ZERO
        } else {
            total / n as u32
        },
    }
}

struct Home {
    _dir: tempfile::TempDir,
    base: PathBuf,
    cyber: PathBuf,
}

impl Home {
    fn new(cyber: &Path) -> Result<Home> {
        let dir = tempfile::tempdir()?;
        let base = fs::canonicalize(dir.path())?;
        fs::create_dir_all(base.join("ws/notes"))?;
        fs::write(base.join("ws").join(ENTRY_NOTE), "# Start here\n")?;
        fs::create_dir_all(base.join("home"))?;
        let home = Home {
            _dir: dir,
            base,
            cyber: cyber.to_path_buf(),
        };
        let ws = home.ws().display().to_string();
        let out = home.run(
            &[
                "init",
                "--workspace",
                &ws,
                "--notes-dir",
                "notes",
                "--entry-note",
                ENTRY_NOTE,
            ],
            None,
        )?;
        if !out.ok {
            bail!("cyber init failed: {}", out.stderr);
        }
        Ok(home)
    }

    fn ws(&self) -> PathBuf {
        self.base.join("ws")
    }

    fn cyber_home(&self) -> PathBuf {
        self.base.join("cyber")
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(&self.cyber);
        cmd.args(args)
            .current_dir(self.ws())
            .env("HOME", self.base.join("home"))
            .env("CYBER_HOME", self.cyber_home())
            .env("CODEX_HOME", self.base.join("codex"))
            .env("XDG_CONFIG_HOME", self.base.join("xdg/config"))
            .env("XDG_DATA_HOME", self.base.join("xdg/data"))
            .env("PATH", "/usr/bin:/bin")
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("CYBER_RUNNER")
            .env_remove("RUST_LOG");
        for m in MARKERS {
            cmd.env_remove(m);
        }
        cmd
    }

    fn run(&self, args: &[&str], stdin: Option<&str>) -> Result<Ran> {
        let started = Instant::now();
        let mut child = self
            .command(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .with_context(|| format!("starting {}", self.cyber.display()))?;
        let mut input = child.stdin.take().context("no stdin")?;
        if let Some(text) = stdin {
            input.write_all(text.as_bytes())?;
        }
        drop(input);
        let out = child.wait_with_output()?;
        let took = started.elapsed();
        Ok(Ran {
            took,
            ok: out.status.success(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        })
    }

    fn tool(&self, tool: &str, input: Value, n: usize) -> String {
        json!({
            "session_id": "bench-guard",
            "transcript_path": "/dev/null",
            "cwd": self.ws(),
            "permission_mode": "default",
            "hook_event_name": "PreToolUse",
            "tool_name": tool,
            "tool_input": input,
            "tool_use_id": format!("toolu_bench_{n}"),
        })
        .to_string()
    }

    fn once(&self, case: Case, n: usize) -> Result<Ran> {
        let guard = ["guard", "check", "--agent", "claude-code"];
        let session = format!("bench-{n}");
        let ran = match case {
            Case::Spawn => self.run(&["--version"], None)?,
            Case::GuardBash => self.run(
                &guard,
                Some(&self.tool("Bash", json!({"command": "ls -la"}), n)),
            )?,
            Case::GuardBashPaths => self.run(
                &guard,
                Some(&self.tool("Bash", json!({"command": BASH_PATHS}), n)),
            )?,
            Case::GuardRead => self.run(
                &guard,
                Some(&self.tool(
                    "Read",
                    json!({"file_path": self.ws().join(ENTRY_NOTE)}),
                    n,
                )),
            )?,
            Case::GuardBlocked => self.run(
                &guard,
                Some(&self.tool(
                    "Write",
                    json!({"file_path": self.cyber_home().join("guard/compiled.json"), "content": "{}"}),
                    n,
                )),
            )?,
            Case::SessionStart => self.run(
                &["hook", "session-start", "--agent", "claude-code"],
                Some(
                    &json!({"session_id": session, "hook_event_name": "SessionStart", "source": "startup"})
                        .to_string(),
                ),
            )?,
            Case::Prompt => self.run(
                &["hook", "prompt", "--agent", "claude-code"],
                Some(
                    &json!({"session_id": session, "hook_event_name": "UserPromptSubmit", "prompt": "the retry policy, please"})
                        .to_string(),
                ),
            )?,
            Case::SessionEnd => self.run(
                &["hook", "session-end", "--agent", "claude-code"],
                Some(
                    &json!({"session_id": session, "hook_event_name": "SessionEnd"}).to_string(),
                ),
            )?,
        };
        expect(case, &ran)?;
        Ok(ran)
    }
}

struct Ran {
    took: Duration,
    ok: bool,
    stdout: String,
    stderr: String,
}

fn expect(case: Case, ran: &Ran) -> Result<()> {
    if !ran.ok {
        bail!("{} exited with an error: {}", case.name(), ran.stderr);
    }
    let denied = ran.stdout.contains("\"deny\"");
    let fine = match case {
        Case::Spawn => !ran.stdout.trim().is_empty(),
        Case::GuardBash | Case::GuardBashPaths | Case::GuardRead => !denied,
        Case::GuardBlocked => denied,
        Case::SessionStart => ran.stdout.starts_with("# Start here"),
        Case::Prompt | Case::SessionEnd => true,
    };
    if !fine {
        bail!(
            "{} gave an unexpected answer, so its time would not measure the real path: {}",
            case.name(),
            ran.stdout
        );
    }
    Ok(())
}

pub fn run(cyber: &Path, options: Options) -> Result<Report> {
    let mut reports = run_side_by_side(&[cyber], options)?;
    reports.pop().context("no report")
}

pub fn run_side_by_side(binaries: &[&Path], options: Options) -> Result<Vec<Report>> {
    if options.runs == 0 {
        bail!("--runs must be at least 1");
    }
    let mut homes = Vec::with_capacity(binaries.len());
    let mut versions = Vec::with_capacity(binaries.len());
    for bin in binaries {
        let bin = fs::canonicalize(bin).with_context(|| format!("{}", bin.display()))?;
        let home = Home::new(&bin)?;
        versions.push(home.run(&["--version"], None)?.stdout.trim().to_owned());
        homes.push(home);
    }
    let mut samples: Vec<Vec<Vec<Duration>>> =
        vec![vec![Vec::with_capacity(options.runs); Case::ALL.len()]; homes.len()];
    for n in 0..options.warmup + options.runs {
        for (i, case) in Case::ALL.iter().enumerate() {
            for (b, home) in homes.iter().enumerate() {
                let ran = home.once(*case, n)?;
                if n >= options.warmup {
                    samples[b][i].push(ran.took);
                }
            }
        }
    }
    Ok(versions
        .into_iter()
        .zip(samples)
        .map(|(cyber_version, per_case)| Report {
            cyber_version,
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
            runs: options.runs,
            warmup: options.warmup,
            cases: Case::ALL
                .iter()
                .zip(per_case.iter())
                .map(|(case, s)| (*case, summarize(s)))
                .collect(),
        })
        .collect())
}

pub fn difference(new: &Report, old: &Report) -> String {
    let width = new
        .cases
        .iter()
        .map(|(c, _)| c.name().len())
        .max()
        .unwrap_or(0);
    let mut out = format!(
        "{:width$}  {:>8}  {:>8}\n",
        "new minus old, ms", "p50", "p99"
    );
    for ((case, a), (_, b)) in new.cases.iter().zip(old.cases.iter()) {
        out.push_str(&format!(
            "{:width$}  {:>8}  {:>8}\n",
            case.name(),
            signed_ms(a.p50, b.p50),
            signed_ms(a.p99, b.p99)
        ));
    }
    out
}

fn signed_ms(a: Duration, b: Duration) -> String {
    format!("{:+.2}", (a.as_secs_f64() - b.as_secs_f64()) * 1000.0)
}

fn ms(d: Duration) -> String {
    format!("{:.2}", d.as_secs_f64() * 1000.0)
}

fn us(d: Duration) -> u64 {
    u64::try_from(d.as_micros()).unwrap_or(u64::MAX)
}

impl Report {
    pub fn table(&self) -> String {
        let width = self
            .cases
            .iter()
            .map(|(c, _)| c.name().len())
            .max()
            .unwrap_or(0);
        let mut out = format!(
            "{} on {} {}, {} runs per case after {} warm-up runs, times in ms\n\n",
            self.cyber_version, self.os, self.arch, self.runs, self.warmup
        );
        out.push_str(&format!(
            "{:width$}  {:>8}  {:>8}  {:>8}  {:>8}  {:>8}\n",
            "case", "min", "p50", "p99", "max", "mean"
        ));
        for (case, s) in &self.cases {
            out.push_str(&format!(
                "{:width$}  {:>8}  {:>8}  {:>8}  {:>8}  {:>8}\n",
                case.name(),
                ms(s.min),
                ms(s.p50),
                ms(s.p99),
                ms(s.max),
                ms(s.mean)
            ));
        }
        out
    }

    pub fn json(&self) -> Value {
        let cases: serde_json::Map<String, Value> = self
            .cases
            .iter()
            .map(|(case, s)| {
                (
                    case.key().to_owned(),
                    json!({
                        "n": s.n,
                        "min_us": us(s.min),
                        "p50_us": us(s.p50),
                        "p99_us": us(s.p99),
                        "max_us": us(s.max),
                        "mean_us": us(s.mean),
                    }),
                )
            })
            .collect();
        json!({
            "cyber": self.cyber_version,
            "os": self.os,
            "arch": self.arch,
            "runs": self.runs,
            "warmup": self.warmup,
            "cases": cases,
        })
    }
}
