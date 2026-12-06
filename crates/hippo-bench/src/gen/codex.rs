//! Codex rollouts: `{timestamp, type, payload}` lines, a `session_meta`
//! first, messages and `function_call` / `function_call_output` pairs.

use std::io::{self, Write};

use serde_json::{json, Value};

use super::script::{Call, Kind, Step};
use super::{iso, Counted};

pub struct Writer<W: Write> {
    out: Counted<W>,
}

/// The shell command a call stands for.
fn command(call: &Call) -> String {
    let s = |key: &str| {
        call.input
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    match call.kind {
        Kind::Bash => s("command"),
        Kind::Read => format!("sed -n '1,200p' {}", s("file_path")),
        Kind::Grep => format!("rg -n {} {}", s("pattern"), s("path")),
        Kind::Glob => format!("find . -path '{}'", s("pattern")),
        Kind::Edit => format!("apply_patch {}", s("file_path")),
        Kind::Task => format!("echo {}", s("description")),
    }
}

impl<W: Write> Writer<W> {
    pub fn new(out: W, id: &str, cwd: &str, start: u64) -> io::Result<Self> {
        let mut w = Writer {
            out: Counted::new(out),
        };
        w.out.write_all(b"{\"synthetic\": true}\n")?;
        w.line(
            start,
            "session_meta",
            json!({"id": id, "timestamp": iso(start), "cwd": cwd, "originator": "codex_cli_rs",
                   "cli_version": "0.0.0-synthetic", "instructions": null}),
        )?;
        w.line(
            start + 1,
            "response_item",
            json!({"type": "message", "role": "developer",
                   "content": [{"type": "input_text", "text": "Synthetic developer instructions."}]}),
        )?;
        Ok(w)
    }

    fn line(&mut self, t: u64, kind: &str, payload: Value) -> io::Result<()> {
        serde_json::to_writer(
            &mut self.out,
            &json!({"timestamp": iso(t), "type": kind, "payload": payload}),
        )?;
        self.out.write_all(b"\n")
    }

    pub fn step(&mut self, step: Step) -> io::Result<()> {
        match step {
            Step::User { t, text } => {
                self.line(
                    t,
                    "response_item",
                    json!({"type": "message", "role": "user",
                           "content": [{"type": "input_text", "text": text}]}),
                )?;
                self.line(
                    t + 1,
                    "event_msg",
                    json!({"type": "user_message", "message": "synthetic", "kind": "plain"}),
                )
            }
            Step::Assistant { t, text } => self.line(
                t,
                "response_item",
                json!({"type": "message", "role": "assistant",
                       "content": [{"type": "output_text", "text": text}]}),
            ),
            Step::Call { t, done, id, call } => {
                let cmd = command(&call);
                let (name, arguments) = if call.kind == Kind::Edit {
                    ("apply_patch", json!({"input": cmd}).to_string())
                } else {
                    (
                        "shell",
                        json!({"command": ["bash", "-lc", cmd]}).to_string(),
                    )
                };
                self.line(
                    t,
                    "response_item",
                    json!({"type": "function_call", "name": name, "arguments": arguments,
                           "call_id": id}),
                )?;
                let code = i32::from(call.failed);
                let output = json!({"output": call.output,
                                    "metadata": {"exit_code": code}})
                .to_string();
                self.line(
                    done,
                    "response_item",
                    json!({"type": "function_call_output", "call_id": id, "output": output}),
                )
            }
            Step::Notice { .. } => Ok(()),
        }
    }

    pub fn finish(mut self) -> io::Result<u64> {
        self.out.flush()?;
        Ok(self.out.count)
    }
}
