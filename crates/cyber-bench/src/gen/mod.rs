//! The synthetic history generator.
//!
//! `generate(scale, seed, dir)` writes Claude Code transcripts (with
//! sub-agent folders and background-task notices), Codex rollouts and one
//! OpenCode database. The tree is a pure function of
//! [`GENERATOR_VERSION`], the scale and the seed: no clock, no environment,
//! no directory order and no dependency's random numbers reach the bytes.
//! The bytes also depend on two shared fixtures, `fixtures/redaction/leaks.txt`
//! and `fixtures/opencode/schema.sql`, and on the bundled SQLite and
//! `serde_json`. Change anything that changes the bytes and you change the
//! version, because every bench result records it; the pinned digest in
//! `tests/ingest.rs` fails when the bytes move.
//!
//! Every file is marked synthetic: the `{"synthetic": true}` first line of
//! each transcript, the `synthetic` row of the database's `kv` table and
//! `synthetic.json` at the root. Secret-shaped strings come from
//! `fixtures/redaction/leaks.txt` (every one invented), so redaction has
//! work to do.

mod claude;
mod codex;
mod opencode;
mod rng;
mod script;
mod text;

use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::Path;
use std::str::FromStr;

use sha2::{Digest, Sha256};
use walkdir::WalkDir;

use rng::Rng;
use script::{script, Params};
use text::{hex, uuid, Vocab};

/// Bumped whenever the generator's output changes.
pub const GENERATOR_VERSION: u32 = 2;

/// 2026-10-01T00:00:00Z in ms: every session sits at an offset from here.
const ANCHOR_MS: u64 = 1_790_812_800_000;
/// Sessions start within this many days of the anchor.
const SPAN_DAYS: u64 = 60;

const LEAKS: &str = include_str!("../../../../fixtures/redaction/leaks.txt");

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scale {
    S,
    M,
    L,
}

/// A scale's shape, in rounded generic numbers.
struct Shape {
    /// Transcript files (Claude Code, its sub-agents and Codex).
    files: u64,
    /// OpenCode sessions, in the one database.
    opencode_sessions: u64,
    /// Turns across all of them, about.
    turns: u64,
    projects: u64,
    /// The heaviest file's weight over the median's, which bounds the tail.
    tail: u64,
    /// Multiplies tool output lengths.
    bulk: u64,
}

impl Scale {
    pub fn name(self) -> &'static str {
        match self {
            Scale::S => "S",
            Scale::M => "M",
            Scale::L => "L",
        }
    }

    fn shape(self) -> Shape {
        match self {
            Scale::S => Shape {
                files: 60,
                opencode_sessions: 8,
                turns: 4_000,
                projects: 6,
                tail: 150,
                bulk: 1,
            },
            Scale::M => Shape {
                files: 1_000,
                opencode_sessions: 100,
                turns: 300_000,
                projects: 40,
                tail: 1_500,
                bulk: 1,
            },
            Scale::L => Shape {
                files: 4_000,
                opencode_sessions: 400,
                turns: 2_000_000,
                projects: 120,
                tail: 3_000,
                bulk: 4,
            },
        }
    }
}

impl FromStr for Scale {
    type Err = String;

    fn from_str(s: &str) -> Result<Scale, String> {
        match s {
            "S" | "s" => Ok(Scale::S),
            "M" | "m" => Ok(Scale::M),
            "L" | "l" => Ok(Scale::L),
            other => Err(format!("scale must be S, M or L, not {other:?}")),
        }
    }
}

/// What a generation wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    /// Files written, the database and `synthetic.json` included.
    pub files: u64,
    /// Sessions a cyber ingest indexes from them.
    pub sessions: u64,
    /// Turns the generator emitted (a tool call and its result are two).
    pub turns: u64,
    pub bytes: u64,
}

/// A writer that counts what passes through it.
pub(crate) struct Counted<W: Write> {
    inner: W,
    pub count: u64,
}

impl<W: Write> Counted<W> {
    pub fn new(inner: W) -> Self {
        Counted { inner, count: 0 }
    }
}

impl<W: Write> Write for Counted<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.count += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// `2026-10-01T00:00:00.000Z` for `ms` since the epoch.
pub(crate) fn iso(ms: u64) -> String {
    let (secs, milli) = (ms / 1000, ms % 1000);
    let (days, rem) = (secs / 86_400, secs % 86_400);
    // Days to a civil date: Howard Hinnant's algorithm.
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{milli:03}Z",
        rem / 3600,
        rem / 60 % 60,
        rem % 60
    )
}

enum Plan {
    Top { project: u64, subs: u32 },
    Sub { parent: usize },
    Codex { project: u64 },
}

struct FilePlan {
    plan: Plan,
    turns: u64,
    start: u64,
}

fn plan_files(shape: &Shape, seed: u64) -> Vec<FilePlan> {
    let mut rng = Rng::stream(seed, u64::from(GENERATOR_VERSION), 0xF11E);
    let files = shape.files as usize;
    let codex = files / 5;
    let subs = files * 3 / 20;
    let tops = files - codex - subs;
    let mut plans: Vec<FilePlan> = Vec::with_capacity(files);
    let mut weights = Vec::with_capacity(files);
    for i in 0..files {
        let u = 1 + rng.below(65_536);
        let mut w = (1 + 65_536 / u).min(shape.tail);
        let start = ANCHOR_MS + rng.below(SPAN_DAYS * 86_400_000);
        let plan = if i < tops {
            Plan::Top {
                project: rng.below(shape.projects),
                subs: 0,
            }
        } else if i < tops + subs {
            w = (w / 4).max(1);
            Plan::Sub {
                parent: rng.below(tops as u64) as usize,
            }
        } else {
            Plan::Codex {
                project: rng.below(shape.projects),
            }
        };
        weights.push(w);
        plans.push(FilePlan {
            plan,
            turns: 0,
            start,
        });
    }
    for i in tops..tops + subs {
        let Plan::Sub { parent } = plans[i].plan else {
            continue;
        };
        // A sub-agent starts a little after its parent.
        plans[i].start = plans[parent].start + 30_000 + rng.below(600_000);
        if let Plan::Top { subs, .. } = &mut plans[parent].plan {
            *subs += 1;
        }
    }
    let budget = shape.turns * 9 / 10;
    let sum: u64 = weights.iter().sum();
    for (p, w) in plans.iter_mut().zip(&weights) {
        p.turns = (budget * w / sum).max(6);
    }
    plans
}

fn slug(project: u64) -> String {
    format!("p{project:03}")
}

fn open(path: &Path) -> io::Result<BufWriter<File>> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    Ok(BufWriter::with_capacity(1 << 20, File::create(path)?))
}

/// Writes the history for `scale` and `seed` into `dir`, which must be
/// missing or empty.
pub fn generate(scale: Scale, seed: u64, dir: &Path) -> io::Result<Summary> {
    if dir.exists() && fs::read_dir(dir)?.next().is_some() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} is not empty", dir.display()),
        ));
    }
    fs::create_dir_all(dir)?;
    let shape = scale.shape();
    let vocab = Vocab::new();
    let leaks: Vec<&str> = LEAKS.lines().filter(|l| !l.is_empty()).collect();
    let plans = plan_files(&shape, seed);
    let mut summary = Summary {
        files: 0,
        sessions: 0,
        turns: 0,
        bytes: 0,
    };

    // Each file's identity comes from its own stream, so a file's content
    // does not depend on the files written before it. The parent of a
    // sub-agent needs the parent's session id, so ids are drawn first.
    let session_ids: Vec<String> = (0..plans.len())
        .map(|i| uuid(&mut Rng::stream(seed, i as u64 + 1, 0x1D)))
        .collect();
    let claude_root = dir.join("claude-code");
    let codex_root = dir.join("codex");

    for (i, fp) in plans.iter().enumerate() {
        let mut rng = Rng::stream(seed, i as u64 + 1, 0xC0);
        let (turns, bytes) = match fp.plan {
            Plan::Top { project, subs } => {
                let proj = slug(project);
                let sid = &session_ids[i];
                let path = claude_root.join(format!("-work-synthetic-{proj}/{sid}.jsonl"));
                let ids = Rng::stream(seed, i as u64 + 1, 0x1E);
                let mut w = claude::Writer::new(
                    open(&path)?,
                    sid,
                    &format!("/work/synthetic/{proj}"),
                    false,
                    ids,
                )?;
                let p = Params {
                    project: &proj,
                    turns: fp.turns,
                    tasks: subs,
                    notice: rng.chance(1, 25),
                    bulk: shape.bulk,
                };
                let turns = script(&mut rng, &vocab, &leaks, fp.start, &p, &mut |s| w.step(s))?;
                (turns, w.finish()?)
            }
            Plan::Sub { parent } => {
                let Plan::Top { project, .. } = plans[parent].plan else {
                    unreachable!("a sub-agent's parent is a top-level session");
                };
                let proj = slug(project);
                let psid = &session_ids[parent];
                let name = hex(&mut rng, 7);
                let path = claude_root.join(format!(
                    "-work-synthetic-{proj}/{psid}/subagents/agent-{name}.jsonl"
                ));
                let ids = Rng::stream(seed, i as u64 + 1, 0x1E);
                let mut w = claude::Writer::new(
                    open(&path)?,
                    psid,
                    &format!("/work/synthetic/{proj}"),
                    true,
                    ids,
                )?;
                let p = Params {
                    project: &proj,
                    turns: fp.turns,
                    tasks: 0,
                    notice: false,
                    bulk: shape.bulk,
                };
                let turns = script(&mut rng, &vocab, &leaks, fp.start, &p, &mut |s| w.step(s))?;
                (turns, w.finish()?)
            }
            Plan::Codex { project } => {
                let proj = slug(project);
                let stamp = iso(fp.start);
                let (date, clock) = stamp.split_at(10);
                let name = format!(
                    "rollout-{date}T{}-{}.jsonl",
                    clock[1..9].replace(':', "-"),
                    session_ids[i]
                );
                let path = codex_root.join(date.replace('-', "/")).join(name);
                let mut w = codex::Writer::new(
                    open(&path)?,
                    &session_ids[i],
                    &format!("/work/synthetic/{proj}"),
                    fp.start,
                )?;
                let p = Params {
                    project: &proj,
                    turns: fp.turns,
                    tasks: 0,
                    notice: false,
                    bulk: shape.bulk,
                };
                let turns = script(&mut rng, &vocab, &leaks, fp.start, &p, &mut |s| w.step(s))?;
                (turns, w.finish()?)
            }
        };
        summary.files += 1;
        summary.sessions += 1;
        summary.turns += turns;
        summary.bytes += bytes;
    }

    // The OpenCode database.
    let oc_dir = dir.join("opencode");
    fs::create_dir_all(&oc_dir)?;
    let db_path = oc_dir.join("opencode.db");
    let db_err = |e: rusqlite::Error| io::Error::other(e.to_string());
    let db = opencode::Db::create(&db_path).map_err(db_err)?;
    let oc_budget = (shape.turns - shape.turns * 9 / 10).max(shape.opencode_sessions * 6);
    let per = oc_budget / shape.opencode_sessions;
    for k in 0..shape.opencode_sessions {
        let mut rng = Rng::stream(seed, k + 1, 0x0C);
        let proj = slug(k % shape.projects);
        let pid = format!("prj_{proj}");
        let start = ANCHOR_MS + rng.below(SPAN_DAYS * 86_400_000);
        if k < shape.projects {
            db.project(&pid, &format!("/work/synthetic/{proj}"), ANCHOR_MS)
                .map_err(db_err)?;
        }
        let sid = format!("ses_{}", hex(&mut rng, 26));
        let turns_wanted = (per / 2 + rng.below(per.max(1))).max(6);
        let p = Params {
            project: &proj,
            turns: turns_wanted,
            tasks: 0,
            notice: false,
            bulk: shape.bulk,
        };
        let turns = db.session(
            &sid,
            &pid,
            &format!("/work/synthetic/{proj}"),
            &format!("Synthetic session {k}"),
            start,
            |emit| script(&mut rng, &vocab, &leaks, start, &p, emit),
        )?;
        summary.sessions += 1;
        summary.turns += turns;
    }
    db.finish().map_err(db_err)?;
    summary.files += 1;
    summary.bytes += fs::metadata(&db_path)?.len();

    let marker = format!(
        "{{\"synthetic\":true,\"generator_version\":{GENERATOR_VERSION},\"scale\":\"{}\",\"seed\":{seed}}}\n",
        scale.name()
    );
    fs::write(dir.join("synthetic.json"), &marker)?;
    summary.files += 1;
    summary.bytes += marker.len() as u64;
    Ok(summary)
}

/// SHA-256 over a tree: each file's path relative to `dir`, its length and
/// its bytes, in path order.
pub fn tree_digest(dir: &Path) -> io::Result<String> {
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    for entry in WalkDir::new(dir).sort_by_file_name() {
        let entry = entry.map_err(io::Error::other)?;
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = entry
            .path()
            .strip_prefix(dir)
            .map_err(io::Error::other)?
            .to_string_lossy()
            .into_owned();
        hasher.update(rel.as_bytes());
        hasher.update([0]);
        hasher.update(
            entry
                .metadata()
                .map_err(io::Error::other)?
                .len()
                .to_le_bytes(),
        );
        let mut file = File::open(entry.path())?;
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
    }
    let mut out = String::with_capacity(64);
    for b in hasher.finalize() {
        out.push_str(&format!("{b:02x}"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_anchor_is_the_first_of_october() {
        assert_eq!(iso(ANCHOR_MS), "2026-10-01T00:00:00.000Z");
        assert_eq!(
            iso(ANCHOR_MS + 86_400_000 * 31 + 3_723_004),
            "2026-11-01T01:02:03.004Z"
        );
        assert_eq!(iso(0), "1970-01-01T00:00:00.000Z");
    }
}
