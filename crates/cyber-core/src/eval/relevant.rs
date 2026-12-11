use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};

use crate::config::Workspace;
use crate::context::{self, rank};
use crate::error::Result;
use crate::index::Index;
use crate::notes::{normalise, Notes};
use crate::rollup::Rollup;
use crate::{session_meta, sessions};

const REQUEST_TURNS: usize = 60;

pub const HUB_SHARE: f64 = 0.1;

fn popular(used: &[Vec<PathBuf>]) -> Vec<PathBuf> {
    let mut uses: HashMap<&PathBuf, usize> = HashMap::new();
    for p in used.iter().flatten() {
        *uses.entry(p).or_default() += 1;
    }
    let mut ranked: Vec<(&PathBuf, usize)> = uses.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    ranked
        .into_iter()
        .take(rank::LIMIT)
        .map(|(p, _)| p.clone())
        .collect()
}

#[derive(Debug, Clone)]
pub struct Options {
    pub days: i64,
    pub holdout: f64,
    pub subagents: bool,
    pub params: rank::Params,
    pub now: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize)]
pub struct Case {
    pub session: String,
    pub started: String,
    pub held_out: bool,
    pub subagent: bool,
    pub task: String,
    pub repo: Option<String>,
    pub expected: Vec<PathBuf>,
    pub v1: Vec<PathBuf>,
    pub picked: Vec<PathBuf>,
    pub why: Vec<String>,
    pub popular: Vec<PathBuf>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Metrics {
    pub sessions: usize,
    pub recall: f64,
    pub precision: f64,
    pub mrr: f64,
    pub hit_rate: f64,
    pub listed: f64,
    pub empty: usize,
}

impl Metrics {
    pub fn of<'a>(cases: impl Iterator<Item = (&'a [PathBuf], &'a [PathBuf])>) -> Metrics {
        let mut m = Metrics::default();
        let (mut hits, mut listed) = (0usize, 0usize);
        for (expected, picked) in cases {
            m.sessions += 1;
            let found = picked.iter().filter(|p| expected.contains(p)).count();
            hits += found;
            listed += picked.len();
            if !expected.is_empty() {
                m.recall += found as f64 / expected.len() as f64;
            }
            if let Some(i) = picked.iter().position(|p| expected.contains(p)) {
                m.mrr += 1.0 / (i + 1) as f64;
                m.hit_rate += 1.0;
            }
            if picked.is_empty() {
                m.empty += 1;
            }
        }
        if m.sessions > 0 {
            let n = m.sessions as f64;
            m.recall /= n;
            m.mrr /= n;
            m.hit_rate /= n;
            m.listed = listed as f64 / n;
        }
        if listed > 0 {
            m.precision = hits as f64 / listed as f64;
        }
        m
    }

    pub fn line(&self) -> String {
        format!(
            "recall@5 {:.3}  precision@5 {:.3}  mrr {:.3}  hit {:.3}  listed {:.2}  empty {}",
            self.recall, self.precision, self.mrr, self.hit_rate, self.listed, self.empty
        )
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Pair {
    pub v1: Metrics,
    pub current: Metrics,
    pub popular: Metrics,
}

impl Pair {
    fn of<'a>(cases: impl Iterator<Item = &'a Case>, hubs: &[PathBuf]) -> Pair {
        let kept: Vec<(&Case, Vec<PathBuf>)> = cases
            .map(|c| {
                let expected = c
                    .expected
                    .iter()
                    .filter(|p| !hubs.contains(p))
                    .cloned()
                    .collect();
                (c, expected)
            })
            .filter(|(_, e): &(&Case, Vec<PathBuf>)| !e.is_empty())
            .collect();
        let of = |pick: fn(&Case) -> &[PathBuf]| {
            Metrics::of(kept.iter().map(|(c, e)| (&e[..], pick(c))))
        };
        Pair {
            v1: of(|c| &c.v1),
            current: of(|c| &c.picked),
            popular: of(|c| &c.popular),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub days: i64,
    pub holdout: f64,
    pub subagents: bool,
    pub params: rank::Params,
    pub all: Pair,
    pub tuning: Pair,
    pub held_out: Pair,
    pub hubs: Vec<PathBuf>,
    pub all_specific: Pair,
    pub tuning_specific: Pair,
    pub held_out_specific: Pair,
    pub cases: Vec<Case>,
}

impl Report {
    pub fn render(&self) -> String {
        let mut out = format!(
            "relevant notes, last {} days, {} sessions ({} held out){}\n",
            self.days,
            self.all.current.sessions,
            self.held_out.current.sessions,
            if self.subagents {
                ", sub-agents included"
            } else {
                ""
            }
        );
        let hubs = format!("without the {} hub notes", self.hubs.len());
        for (name, pair) in [
            ("all".to_owned(), &self.all),
            ("tuning".to_owned(), &self.tuning),
            ("held out".to_owned(), &self.held_out),
            (format!("all, {hubs}"), &self.all_specific),
            (format!("tuning, {hubs}"), &self.tuning_specific),
            (format!("held out, {hubs}"), &self.held_out_specific),
        ] {
            out.push_str(&format!(
                "{name} ({} sessions):\n  v1       {}\n  current  {}\n  popular  {}\n",
                pair.current.sessions,
                pair.v1.line(),
                pair.current.line(),
                pair.popular.line()
            ));
        }
        out
    }
}

pub fn run(ws: &Workspace, index: &Index, rollup: &Rollup, opts: &Options) -> Result<Report> {
    let notes = Notes::scan(&ws.notes_root())?;
    let notes_dir = normalise(&ws.notes_dir);
    let skipped = context::skipped(ws, &notes);
    let start = opts.now - Duration::days(opts.days);
    let mut rows = rollup.sessions_in(start, opts.now)?;
    rows.retain(|r| {
        let f = &r.facts;
        f.first_turn.is_some_and(|t| t >= start)
            && !f.automated
            && (opts.subagents || f.parent.is_none())
    });
    rows.sort_by(|a, b| {
        a.facts
            .first_turn
            .cmp(&b.facts.first_turn)
            .then_with(|| a.facts.id.cmp(&b.facts.id))
    });

    let mut cases = Vec::new();
    let mut used: Vec<Vec<PathBuf>> = Vec::new();
    for row in rows {
        let f = &row.facts;
        let mut expected: Vec<PathBuf> = Vec::new();
        for seen in rollup.notes_of(&f.id)? {
            let note = normalise(&seen.note);
            let Ok(key) = note.strip_prefix(&notes_dir) else {
                continue;
            };
            if notes.notes.contains_key(key)
                && !skipped.iter().any(|s| s == key)
                && !expected.contains(&note)
            {
                expected.push(note);
            }
        }
        if expected.is_empty() {
            continue;
        }
        let Some(task) = first_request(ws, index, &f.id)? else {
            continue;
        };
        let cwd = match f.tool.as_str() {
            "codex" => crate::dream::observed::codex_cwd(&f.transcript_path),
            "dsh" => crate::adapters::dsh::header(&f.transcript_path).and_then(|h| h.cwd),
            "opencode" => {
                crate::adapters::opencode::info(&f.transcript_path).and_then(|i| i.directory)
            }
            "muse" => crate::adapters::muse::workspace_root(&f.transcript_path),
            "command-code" => {
                crate::adapters::command_code::header(&f.transcript_path).and_then(|h| h.cwd)
            }
            "cursor" => crate::adapters::cursor::cwd_of(&f.transcript_path),
            "gemini" => crate::adapters::gemini::project_root(&f.transcript_path),
            _ => transcript_cwd(&f.transcript_path),
        };
        let repo = cwd.and_then(|dir| rank::repo_name(&dir, &ws.root));
        let to_ws = |key: &Path| normalise(&ws.notes_dir.join(key));
        let v1 = rank::rank_v1(&notes, &task)
            .iter()
            .map(|k| to_ws(k))
            .collect();
        let picks = rank::rank(&notes, &task, repo.as_deref(), &skipped, &opts.params);
        cases.push(Case {
            session: f.id.clone(),
            started: f
                .first_turn
                .and_then(|t| t.format(&Rfc3339).ok())
                .unwrap_or_default(),
            held_out: false,
            subagent: f.parent.is_some(),
            picked: picks.iter().map(|p| to_ws(&p.path)).collect(),
            why: picks.iter().map(|p| p.reason(repo.as_deref())).collect(),
            popular: popular(&used),
            task,
            repo,
            expected: expected.clone(),
            v1,
        });
        used.push(expected);
    }
    let held = (cases.len() as f64 * opts.holdout.clamp(0.0, 1.0)).round() as usize;
    let first_held = cases.len() - held;
    for c in &mut cases[first_held..] {
        c.held_out = true;
    }
    let tuning: Vec<&Case> = cases.iter().filter(|c| !c.held_out).collect();
    let mut uses: HashMap<&PathBuf, usize> = HashMap::new();
    for c in &tuning {
        for p in &c.expected {
            *uses.entry(p).or_default() += 1;
        }
    }
    let mut hubs: Vec<PathBuf> = uses
        .into_iter()
        .filter(|(_, n)| *n as f64 > HUB_SHARE * tuning.len() as f64)
        .map(|(p, _)| p.clone())
        .collect();
    hubs.sort();
    let held = |c: &&Case| c.held_out;
    let tune = |c: &&Case| !c.held_out;
    Ok(Report {
        days: opts.days,
        holdout: opts.holdout,
        subagents: opts.subagents,
        params: opts.params.clone(),
        all: Pair::of(cases.iter(), &[]),
        tuning: Pair::of(cases.iter().filter(tune), &[]),
        held_out: Pair::of(cases.iter().filter(held), &[]),
        all_specific: Pair::of(cases.iter(), &hubs),
        tuning_specific: Pair::of(cases.iter().filter(tune), &hubs),
        held_out_specific: Pair::of(cases.iter().filter(held), &hubs),
        hubs,
        cases,
    })
}

fn first_request(ws: &Workspace, index: &Index, id: &str) -> Result<Option<String>> {
    if sessions::is_valid_id(id) {
        if let Some(record) = sessions::get(ws, id)? {
            if !record.derived && !record.task.trim().is_empty() {
                return Ok(Some(record.task));
            }
        }
    }
    Ok(index
        .turns_for_session(id)?
        .iter()
        .filter(|t| t.role == "user")
        .take(REQUEST_TURNS)
        .find_map(|t| session_meta::request_text(&t.text)))
}

fn transcript_cwd(path: &Path) -> Option<PathBuf> {
    let file = File::open(path).ok()?;
    for line in BufReader::new(file).lines().take(50) {
        let line = line.ok()?;
        if !line.contains("\"cwd\"") {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(&line) {
            if let Some(cwd) = v.get("cwd").and_then(Value::as_str) {
                return Some(PathBuf::from(cwd));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    #[test]
    fn metrics_score_recall_precision_and_rank() {
        let a = [p("a"), p("b")];
        let a_picked = [p("x"), p("a")];
        let b = [p("c")];
        let b_picked: Vec<PathBuf> = Vec::new();
        let m = Metrics::of([(&a[..], &a_picked[..]), (&b[..], &b_picked[..])].into_iter());
        assert_eq!(m.sessions, 2);
        assert!((m.recall - 0.25).abs() < 1e-9);
        assert!((m.precision - 0.5).abs() < 1e-9);
        assert!((m.mrr - 0.25).abs() < 1e-9);
        assert!((m.hit_rate - 0.5).abs() < 1e-9);
        assert!((m.listed - 1.0).abs() < 1e-9);
        assert_eq!(m.empty, 1);
    }

    #[test]
    fn a_transcript_names_its_cwd() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.jsonl");
        std::fs::write(
            &path,
            "{\"type\":\"summary\"}\n{\"type\":\"user\",\"cwd\":\"/work/tern\"}\n",
        )
        .unwrap();
        assert_eq!(transcript_cwd(&path), Some(p("/work/tern")));
    }
}
