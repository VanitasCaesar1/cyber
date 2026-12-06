//! Claude Code transcripts: one JSON record per line, user and assistant
//! records with `tool_use` and `tool_result` blocks, a `queued_command`
//! attachment where a background task ended.

use std::io::{self, Write};

use serde_json::{json, Value};

use super::rng::Rng;
use super::script::{Kind, Step};
use super::text::uuid;
use super::{iso, Counted};

pub struct Writer<W: Write> {
    out: Counted<W>,
    session: String,
    cwd: String,
    sidechain: bool,
    parent: Option<String>,
    ids: Rng,
}

impl<W: Write> Writer<W> {
    pub fn new(out: W, session: &str, cwd: &str, sidechain: bool, ids: Rng) -> io::Result<Self> {
        let mut w = Writer {
            out: Counted::new(out),
            session: session.to_owned(),
            cwd: cwd.to_owned(),
            sidechain,
            parent: None,
            ids,
        };
        w.out.write_all(b"{\"synthetic\": true}\n")?;
        Ok(w)
    }

    fn line(&mut self, value: &Value) -> io::Result<()> {
        serde_json::to_writer(&mut self.out, value)?;
        self.out.write_all(b"\n")
    }

    fn record(&mut self, kind: &str, t: u64, message: Value) -> io::Result<()> {
        let id = uuid(&mut self.ids);
        let record = json!({
            "parentUuid": self.parent,
            "isSidechain": self.sidechain,
            "userType": "external",
            "cwd": self.cwd,
            "sessionId": self.session,
            "version": "0.0.0-synthetic",
            "gitBranch": "main",
            "type": kind,
            "message": message,
            "uuid": id,
            "timestamp": iso(t),
        });
        self.parent = Some(id);
        self.line(&record)
    }

    fn assistant(&mut self, t: u64, content: Value) -> io::Result<()> {
        let msg = json!({
            "id": format!("msg_synthetic_{}", self.ids.next_u64() % 1_000_000_000),
            "type": "message",
            "role": "assistant",
            "model": "synthetic-model",
            "content": content,
            "stop_reason": null,
            "usage": {"input_tokens": 0, "output_tokens": 0},
        });
        self.record("assistant", t, msg)
    }

    pub fn step(&mut self, step: Step) -> io::Result<()> {
        match step {
            Step::User { t, text } => {
                self.record("user", t, json!({"role": "user", "content": text}))
            }
            Step::Assistant { t, text } => {
                self.assistant(t, json!([{"type": "text", "text": text}]))
            }
            Step::Call { t, done, id, call } => {
                let name = match call.kind {
                    Kind::Bash => "Bash",
                    Kind::Read => "Read",
                    Kind::Grep => "Grep",
                    Kind::Edit => "Edit",
                    Kind::Glob => "Glob",
                    Kind::Task => "Task",
                };
                self.assistant(
                    t,
                    json!([{"type": "tool_use", "id": id, "name": name, "input": call.input}]),
                )?;
                let mut block =
                    json!({"type": "tool_result", "tool_use_id": id, "content": call.output});
                if call.failed {
                    block["is_error"] = json!(true);
                }
                self.record("user", done, json!({"role": "user", "content": [block]}))
            }
            Step::Notice { t, text } => {
                let record = json!({
                    "type": "attachment",
                    "attachment": {"type": "queued_command", "prompt": text},
                    "sessionId": self.session,
                    "timestamp": iso(t),
                });
                self.line(&record)
            }
        }
    }

    pub fn finish(mut self) -> io::Result<u64> {
        self.out.flush()?;
        Ok(self.out.count)
    }
}
