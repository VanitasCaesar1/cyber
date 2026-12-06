//! One OpenCode database, built on the schema of `fixtures/opencode`:
//! sessions of user and assistant messages, the assistant's holding text
//! and tool items.

use std::path::Path;

use rusqlite::{params, Connection};
use serde_json::{json, Value};

use super::script::{Kind, Step};

const SCHEMA: &str = include_str!("../../../../fixtures/opencode/schema.sql");

pub struct Db {
    conn: Connection,
}

/// One session's messages, being assembled.
struct Session<'a> {
    conn: &'a Connection,
    id: String,
    seq: i64,
    items: Vec<Value>,
    started: u64,
    last: u64,
}

impl Session<'_> {
    fn message(&mut self, kind: &str, t: u64, data: Value) -> rusqlite::Result<()> {
        self.seq += 1;
        let id = format!("msg_{}_{:05}", &self.id[4..], self.seq);
        self.conn.execute(
            "INSERT INTO session_message (id, session_id, type, seq, time_created, time_updated, data) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?6)",
            params![id, self.id, kind, self.seq, t as i64, data.to_string()],
        )?;
        self.last = self.last.max(t);
        Ok(())
    }

    fn flush(&mut self) -> rusqlite::Result<()> {
        if self.items.is_empty() {
            return Ok(());
        }
        let items = std::mem::take(&mut self.items);
        let t = self.started;
        let data = json!({"agent": "build",
            "model": {"id": "synthetic-coder-1", "providerID": "synthetic", "variant": "high"},
            "finish": "stop", "content": items, "time": {"created": t, "completed": self.last}});
        self.message("assistant", t, data)
    }
}

impl Db {
    pub fn create(path: &Path) -> rusqlite::Result<Db> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA page_size = 4096; PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF;",
        )?;
        conn.execute_batch(SCHEMA)?;
        conn.execute_batch(
            "BEGIN;
             INSERT INTO migration (id, time_completed) VALUES ('20260804233008_loose_psylocke', 1790812800000);
             INSERT INTO migration (id, time_completed) VALUES ('20261029002625_session_part', 1790812800000);
             INSERT INTO migration (id, time_completed) VALUES ('20261029073502_session_time_busy', 1790812800000);
             INSERT INTO migration (id, time_completed) VALUES ('20261030054400_job', 1790812800000);
             INSERT INTO kv (key, value, time_created, time_updated) VALUES ('synthetic', 'true', 1790812800000, 1790812800000);",
        )?;
        Ok(Db { conn })
    }

    pub fn project(&self, id: &str, worktree: &str, t: u64) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO project (id, worktree, vcs, name, time_created, time_updated, sandboxes) \
             VALUES (?1, ?2, 'git', ?1, ?3, ?3, '[]')",
            params![id, worktree, t as i64],
        )?;
        Ok(())
    }

    /// Writes one session from `run`, which emits its steps; returns the
    /// turns the steps held, as `run` returns them.
    pub fn session(
        &self,
        id: &str,
        project: &str,
        directory: &str,
        title: &str,
        start: u64,
        run: impl FnOnce(&mut dyn FnMut(Step) -> std::io::Result<()>) -> std::io::Result<u64>,
    ) -> std::io::Result<u64> {
        let mut s = Session {
            conn: &self.conn,
            id: id.to_owned(),
            seq: 0,
            items: Vec::new(),
            started: start,
            last: start,
        };
        let db_err = |e: rusqlite::Error| std::io::Error::other(e.to_string());
        self.conn
            .execute(
                "INSERT INTO session_v2 (id, project_id, slug, directory, title, version, \
                 time_created, time_updated, time_busy, time_idle, idle_outcome) \
                 VALUES (?1, ?2, ?3, ?4, ?5, '2.2.7', ?6, ?6, ?6, ?6, 'succeeded')",
                params![id, project, &id[4..], directory, title, start as i64],
            )
            .map_err(db_err)?;
        let mut emit = |step: Step| -> std::io::Result<()> {
            match step {
                Step::User { t, text } => {
                    s.flush().map_err(db_err)?;
                    s.message("user", t, json!({"text": text, "time": {"created": t}}))
                        .map_err(db_err)?;
                    s.started = t;
                }
                Step::Assistant { t, text } => {
                    if s.items.is_empty() {
                        s.started = t;
                    }
                    s.last = s.last.max(t);
                    s.items.push(json!({"type": "text", "text": text}));
                }
                Step::Call { t, done, id, call } => {
                    if s.items.is_empty() {
                        s.started = t;
                    }
                    let name = match call.kind {
                        Kind::Bash => "shell",
                        Kind::Read => "read",
                        Kind::Grep => "grep",
                        Kind::Edit => "edit",
                        Kind::Glob => "glob",
                        Kind::Task => "task",
                    };
                    let state = if call.failed && call.kind != Kind::Bash {
                        json!({"status": "error", "input": call.input,
                               "error": {"type": "tool", "message": call.output}})
                    } else if call.kind == Kind::Bash {
                        let code = i32::from(call.failed);
                        let text = format!("{}\nExit code: {code}", call.output);
                        json!({"status": "completed", "input": call.input,
                               "content": [{"type": "text", "text": text}],
                               "metadata": {"exit": code}})
                    } else {
                        json!({"status": "completed", "input": call.input,
                               "content": [{"type": "text", "text": call.output}]})
                    };
                    s.last = s.last.max(done);
                    s.items.push(
                        json!({"type": "tool", "id": id, "name": name, "state": state,
                        "time": {"created": t, "ran": t + 100, "completed": done}}),
                    );
                }
                Step::Notice { .. } => {}
            }
            Ok(())
        };
        let turns = run(&mut emit)?;
        s.flush().map_err(db_err)?;
        let end = s.last + 1_000;
        s.message(
            "idle",
            end,
            json!({"outcome": "succeeded", "time": {"created": end}}),
        )
        .map_err(db_err)?;
        let (seq, last) = (s.seq, s.last);
        self.conn
            .execute(
                "UPDATE session_v2 SET time_updated = ?2, time_idle = ?2 WHERE id = ?1",
                params![id, last as i64],
            )
            .map_err(db_err)?;
        self.conn
            .execute(
                "INSERT INTO event_sequence (aggregate_id, seq) VALUES (?1, ?2)",
                params![id, seq],
            )
            .map_err(db_err)?;
        Ok(turns)
    }

    pub fn finish(self) -> rusqlite::Result<()> {
        self.conn.execute_batch("COMMIT;")?;
        self.conn.close().map_err(|(_, e)| e)
    }
}
