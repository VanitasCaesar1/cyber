//! What a session says, independent of the file format: prompts, replies,
//! corrections and tool calls with their results, some of which fail. Each
//! format's writer turns [`Step`]s into its own records.

use std::io;

use serde_json::{json, Value};

use super::rng::Rng;
use super::text::{hex, Text, Vocab};

/// The tools a session calls, named as Claude Code names them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Bash,
    Read,
    Grep,
    Edit,
    Glob,
    Task,
}

#[derive(Debug)]
pub struct Call {
    pub kind: Kind,
    /// The input, with Claude Code's argument names.
    pub input: Value,
    pub output: String,
    pub failed: bool,
}

#[derive(Debug)]
pub enum Step {
    User {
        t: u64,
        text: String,
    },
    Assistant {
        t: u64,
        text: String,
    },
    Call {
        t: u64,
        done: u64,
        id: String,
        call: Call,
    },
    /// A background task's end, which only Claude Code's format has.
    Notice {
        t: u64,
        text: String,
    },
}

pub struct Params<'a> {
    pub project: &'a str,
    /// Turns to emit, at least; a call is two turns.
    pub turns: u64,
    /// Sub-agent calls to make, one per sub-agent file of this session.
    pub tasks: u32,
    /// Whether to end with a background-task notice.
    pub notice: bool,
    /// Multiplies tool output lengths.
    pub bulk: u64,
}

/// Roughly one leak line in this many user prompts and tool results.
const LEAK_USER: u64 = 30;
const LEAK_TOOL: u64 = 80;

/// Emits a session's steps, the first at `start` (ms since the epoch), and
/// returns the turns it emitted.
pub fn script(
    rng: &mut Rng,
    vocab: &Vocab,
    leaks: &[&str],
    start: u64,
    p: &Params<'_>,
    emit: &mut dyn FnMut(Step) -> io::Result<()>,
) -> io::Result<u64> {
    let mut t = start;
    let mut turns = 0u64;
    let mut tasks_left = p.tasks;
    let mut calls_in_prompt = 0u64;
    let mut calls_wanted = 4 + rng.below(16);

    macro_rules! text {
        () => {
            Text {
                rng: &mut *rng,
                vocab,
            }
        };
    }

    let mut first = true;
    while turns < p.turns || first {
        if first || calls_in_prompt >= calls_wanted {
            if !first {
                let len = rng.heavy(150, 6_000) as usize;
                let body = text!().prose(len);
                t += 2_000 + rng.below(8_000);
                emit(Step::Assistant { t, text: body })?;
                turns += 1;
                t += 20_000 + rng.below(600_000);
            }
            let mut body = if first {
                let len = rng.heavy(250, 60_000) as usize;
                text!().prose(len)
            } else if rng.chance(2, 5) {
                text!().correction(p.project)
            } else {
                let len = rng.heavy(250, 220_000) as usize;
                text!().prose(len)
            };
            if rng.chance(1, LEAK_USER) && !leaks.is_empty() {
                body.push('\n');
                let leak: &&str = rng.pick(leaks);
                body.push_str(leak);
            }
            emit(Step::User { t, text: body })?;
            turns += 1;
            first = false;
            calls_in_prompt = 0;
            calls_wanted = 4 + rng.below(16);
            continue;
        }
        if rng.chance(1, 4) {
            let len = rng.heavy(100, 4_000) as usize;
            let body = text!().prose(len);
            t += 2_000 + rng.below(6_000);
            emit(Step::Assistant { t, text: body })?;
            turns += 1;
        }
        t += 1_000 + rng.below(7_000);
        let id = format!("toolu_{}", hex(rng, 24));
        let kind = if tasks_left > 0 && rng.chance(1, 6) {
            tasks_left -= 1;
            Kind::Task
        } else {
            match rng.below(95) {
                0..=39 => Kind::Bash,
                40..=64 => Kind::Read,
                65..=76 => Kind::Grep,
                77..=88 => Kind::Edit,
                _ => Kind::Glob,
            }
        };
        let call = make_call(rng, vocab, leaks, kind, p);
        let done = t + 200 + rng.below(4_000);
        emit(Step::Call { t, done, id, call })?;
        turns += 2;
        t = done;
        calls_in_prompt += 1;
    }
    // Any sub-agent calls still owed come last, so every sub-agent file
    // has its call.
    while tasks_left > 0 {
        tasks_left -= 1;
        t += 1_000 + rng.below(7_000);
        let id = format!("toolu_{}", hex(rng, 24));
        let call = make_call(rng, vocab, leaks, Kind::Task, p);
        let done = t + 200 + rng.below(4_000);
        emit(Step::Call { t, done, id, call })?;
        turns += 2;
        t = done;
    }
    if p.notice {
        t += 5_000;
        let id = hex(rng, 9);
        let body = format!(
            "<task-notification>\n<task-id>{id}</task-id>\n<status>completed</status>\n<summary>Background command completed</summary>\n</task-notification>"
        );
        emit(Step::Notice { t, text: body })?;
        turns += 1;
    }
    Ok(turns)
}

fn make_call(rng: &mut Rng, vocab: &Vocab, leaks: &[&str], kind: Kind, p: &Params<'_>) -> Call {
    let len = rng.heavy(200 * p.bulk, 120_000 * p.bulk) as usize;
    let mut tx = Text { rng, vocab };
    let project = p.project;
    let (input, mut output, failed) = match kind {
        Kind::Bash => {
            let sub = tx.rng.below(5);
            let ident = tx.ident().to_owned();
            let (command, out) = match sub {
                0 => (
                    format!("cargo test {ident} 2>&1 | tail -n 80"),
                    tx.test_output(len, false),
                ),
                1 => (format!("tail -n 200 logs/{ident}.log"), tx.log_lines(len)),
                2 => (format!("git diff -- src/{ident}"), tx.diff(len, project)),
                3 => (
                    format!("ls -la /work/synthetic/{project}/{ident}"),
                    tx.grep_lines(len.min(2_000), project),
                ),
                _ => (format!("./scripts/{ident}.sh"), tx.log_lines(len)),
            };
            let failed = tx.rng.chance(12, 100);
            let out = if failed {
                let n = 1 + tx.rng.below(2);
                let body = tx.test_output(len.min(4_000), true);
                if tx.rng.chance(1, 2) {
                    format!("Error: Exit code {n}\n{body}")
                } else {
                    format!("{body}\nprocess finished with exit code {n}")
                }
            } else {
                out
            };
            let desc = tx.prose(40);
            (
                json!({"command": command, "description": desc}),
                out,
                failed,
            )
        }
        Kind::Read => {
            let path = tx.path(project);
            let failed = tx.rng.chance(5, 100);
            let out = if failed {
                format!("<tool_use_error>File does not exist: {path}</tool_use_error>")
            } else {
                tx.code(len, true)
            };
            (json!({"file_path": path}), out, failed)
        }
        Kind::Grep => {
            let pattern = tx.ident().to_owned();
            let out = tx.grep_lines(len, project);
            (
                json!({"pattern": pattern, "path": format!("/work/synthetic/{project}")}),
                out,
                false,
            )
        }
        Kind::Edit => {
            let path = tx.path(project);
            let old = tx.code(120, false);
            let new = tx.code(160, false);
            let failed = tx.rng.chance(4, 100);
            let out = if failed {
                format!("<tool_use_error>String to replace not found in file.\nString: {}</tool_use_error>", old.trim())
            } else {
                let snippet = tx.code(len.min(3_000), true);
                format!("The file {path} has been updated. Here's the result of running `cat -n` on a snippet of the edited file:\n{snippet}")
            };
            (
                json!({"file_path": path, "old_string": old, "new_string": new}),
                out,
                failed,
            )
        }
        Kind::Glob => {
            let ext = tx.ident().to_owned();
            let mut out = String::new();
            while out.len() < len.min(8_000) {
                out.push_str(&tx.path(project));
                out.push('\n');
            }
            (json!({"pattern": format!("**/*{ext}*")}), out, false)
        }
        Kind::Task => {
            let description = tx.prose(50);
            let prompt = tx.prose(300);
            let out = tx.prose(len.min(6_000));
            (
                json!({"description": description, "prompt": prompt, "subagent_type": "general-purpose"}),
                out,
                false,
            )
        }
    };
    if !failed && rng.chance(1, LEAK_TOOL) && !leaks.is_empty() {
        output = format!("{output}\n{}", rng.pick::<&str>(leaks));
    }
    Call {
        kind,
        input,
        output,
        failed,
    }
}
