use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use cyber_core::changes::Changes;
use cyber_core::config::Workspace;
use cyber_core::dream::{History, RevertState};
use cyber_core::fleet::pending::PendingRule;
use cyber_core::index::Index;
use cyber_core::lessons::{Kind, Lesson, Status};
use cyber_core::records::{ProposalKind, Verdict};
use cyber_core::rollup::Rollup;
use serde::Serialize;
use time::{OffsetDateTime, UtcOffset};
use ulid::Ulid;

use super::{agent, count, day_hm, hm, long_date, took, Agent};
use crate::dreaming::{Dreaming, Run};
use crate::worddiff::{Piece, WordDiff};

const SIDE_CHARS: usize = 90;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Morning {
    pub kicker: String,
    pub headline: String,
    pub lead: String,
    pub pass: Option<Pass>,
    pub repeats: Option<Repeats>,
    pub figures: Figures,
    pub rules: Vec<RuleCard>,
    pub kept_for_you: Vec<KeptForYou>,
    pub pending: Vec<Undecided>,
    pub pending_note: Option<String>,
    pub applied: Vec<Fix>,
    pub rejected: Vec<Fix>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Undecided {
    pub key: String,
    pub label: String,
    pub days_waited: u64,
    pub unattended_matches: Option<u64>,
    pub words: String,
}

impl Undecided {
    pub fn of(rule: &PendingRule) -> Undecided {
        let waited = count(rule.days_waited as usize, "day", "days");
        let words = match rule.unattended_matches {
            Some(n) => format!(
                "waiting {waited}; {} in the last 30 days",
                count(
                    n as usize,
                    "automated or sub-agent call matched",
                    "automated or sub-agent calls matched"
                )
            ),
            None => format!("waiting {waited}"),
        };
        Undecided {
            key: rule.content_key.clone(),
            label: rule.label.clone(),
            days_waited: rule.days_waited,
            unattended_matches: rule.unattended_matches,
            words,
        }
    }
}

pub const PENDING_NOTE: &str = "These stay on this machine until you decide. Run cyber fleet mark <id> --fleet to send one to the fleet, or --this-machine to keep it here.";

pub fn pending_for(home: &Path, now: OffsetDateTime) -> Vec<PendingRule> {
    if !cyber_core::fleet::marks::is_primary(home) {
        return Vec::new();
    }
    let Ok(index) = Index::open_read_only(home) else {
        return Vec::new();
    };
    cyber_core::fleet::pending::pending_at(home, &index, now).unwrap_or_default()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pass {
    pub report: PathBuf,
    #[serde(with = "time::serde::rfc3339::option")]
    pub started: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub ended: Option<OffsetDateTime>,
    pub seconds: Option<i64>,
    pub at: String,
    pub took: Option<String>,
    pub failed: bool,
    pub sessions_read: usize,
    pub by_agent: Vec<(Agent, usize)>,
    pub notes_checked: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KeptForYou {
    pub id: Ulid,
    pub rule: String,
    pub by: String,
    pub at: String,
    pub undo: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Repeats {
    pub this_week: Option<f64>,
    pub four_weeks_ago: Option<f64>,
    pub figure: String,
    pub words: String,
    pub then: String,
}

impl Repeats {
    pub fn placeholder() -> Repeats {
        Repeats {
            this_week: None,
            four_weeks_ago: None,
            figure: "00.0".to_owned(),
            words: "repeats per 100 sessions this week".to_owned(),
            then: "00.0 four weeks ago".to_owned(),
        }
    }

    pub fn of(r: &cyber_core::lessons::repeats::Report) -> Repeats {
        let (this, before) = r.headline();
        let fmt = |v: Option<f64>| v.map_or_else(|| "–".to_owned(), |x| format!("{x:.1}"));
        let then = match before {
            Some(_) => format!("{} four weeks ago", fmt(before)),
            None if !r.backfilled => {
                "four weeks ago: not in the groups yet; cyber lessons backfill adds your history"
                    .to_owned()
            }
            None => "four weeks ago: no sessions".to_owned(),
        };
        Repeats {
            this_week: this,
            four_weeks_ago: before,
            figure: fmt(this),
            words: "repeats per 100 sessions this week".to_owned(),
            then,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct Figures {
    pub rules_waiting: usize,
    pub notes_fixed: usize,
    pub fixes_rejected: usize,
    pub notes_checked: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RuleCard {
    pub id: Ulid,
    pub kind: &'static str,
    pub from: String,
    pub title: String,
    pub rule: String,
    pub note: Option<PathBuf>,
    pub note_label: Option<String>,
    pub new_note: bool,
    pub verdict: Option<String>,
    pub agrees: bool,
    pub evidence: Vec<Said>,
    pub shared: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Said {
    pub session: String,
    pub ordinal: u32,
    pub agent: Option<Agent>,
    pub profile: Option<String>,
    pub session_title: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    pub when: String,
    pub said: Option<String>,
    pub failed: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Fix {
    pub proposal: Ulid,
    pub receipt: Option<Ulid>,
    pub note: PathBuf,
    pub title: String,
    pub was: Option<String>,
    pub now: String,
    pub reason: String,
    pub at: String,
    pub undo: Option<Vec<String>>,
    pub reverted: bool,
}

pub struct Inputs<'a> {
    pub ws: &'a Workspace,
    pub history: &'a History,
    pub dreaming: &'a Dreaming,
    pub lessons: &'a [Lesson],
    pub rollup: Option<&'a Rollup>,
    pub titles: &'a HashMap<PathBuf, String>,
    pub repeats: Option<&'a cyber_core::lessons::repeats::Report>,
    pub pending: &'a [PendingRule],
    pub now: OffsetDateTime,
    pub offset: UtcOffset,
}

pub fn last_run(d: &Dreaming) -> Option<&Run> {
    d.runs.iter().find(|r| {
        r.report
            .record
            .as_ref()
            .is_ok_and(|rec| !rec.status.dry_run)
    })
}

fn window(run: &Run) -> Option<(OffsetDateTime, OffsetDateTime)> {
    let d = run.digest.as_ref()?;
    let fmt = &time::format_description::well_known::Rfc3339;
    let mut lo: Option<OffsetDateTime> = None;
    let mut hi: Option<OffsetDateTime> = None;
    for w in &d.window {
        let Some((a, rest)) = w.split_once(" to ") else {
            continue;
        };
        let b = rest.rsplit_once(": ").map_or(rest, |(b, _)| b);
        if let (Ok(a), Ok(b)) = (
            OffsetDateTime::parse(a.trim(), fmt),
            OffsetDateTime::parse(b.trim(), fmt),
        ) {
            lo = Some(lo.map_or(a, |x| x.min(a)));
            hi = Some(hi.map_or(b, |x| x.max(b)));
        }
    }
    Some((lo?, hi?))
}

fn label(path: &Path, notes_dir: &Path) -> String {
    let below = path.strip_prefix(notes_dir).unwrap_or(path);
    below.with_extension("").to_string_lossy().into_owned()
}

fn title_of(path: &Path, titles: &HashMap<PathBuf, String>) -> String {
    titles.get(path).cloned().unwrap_or_else(|| {
        path.file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    })
}

pub fn was_now(old: &str, new: &str) -> (Option<String>, String) {
    let (old_p, new_p) = (crate::edition::plain(old), crate::edition::plain(new));
    if old.trim().is_empty() {
        return (None, crate::edition::sentences(&new_p, SIDE_CHARS));
    }
    let diff = WordDiff::new(&old_p, &new_p);
    if !diff.changed() {
        return (
            Some(crate::edition::sentences(&old_p, SIDE_CHARS)),
            crate::edition::sentences(&new_p, SIDE_CHARS),
        );
    }
    let mut was = Vec::new();
    let mut now = Vec::new();
    for p in diff.excerpt(2, 1, 12) {
        match p {
            Piece::Same(t) => {
                was.push(t.clone());
                now.push(t);
            }
            Piece::Old(t) => was.push(t),
            Piece::New(t) => now.push(t),
            Piece::Cut => {}
        }
    }
    let join = |v: Vec<String>| {
        let s = v.join(" ");
        crate::edition::sentences(s.trim(), SIDE_CHARS)
    };
    let was = join(was);
    (Some(was).filter(|w| !w.is_empty()), join(now))
}

pub fn build(inp: &Inputs<'_>) -> Morning {
    let notes_dir = cyber_core::notes::normalise(&inp.ws.notes_dir);
    let run = last_run(inp.dreaming);
    let pass = run.map(|r| pass_of(inp, r));

    let mut applied = Vec::new();
    let mut rejected = Vec::new();
    if let Some(r) = run {
        for change in &r.changes {
            let Ok(p) = &change.proposal.record else {
                continue;
            };
            let (was, now) = match p.kind {
                ProposalKind::Append => (
                    None,
                    crate::edition::sentences(&crate::edition::plain(&p.new), SIDE_CHARS),
                ),
                _ => was_now(&p.old, &p.new),
            };
            let reverted = change.receipts.iter().any(|x| x.verdict == Verdict::Revert);
            let confirm = change
                .receipts
                .iter()
                .find(|x| x.verdict == Verdict::Confirm && x.applied.is_some());
            let reject = change
                .receipts
                .iter()
                .find(|x| x.verdict == Verdict::Reject);
            let title = title_of(&p.note, inp.titles);
            if let Some(c) = confirm {
                let state = cyber_core::dream::revert_state_in(inp.ws, inp.history, c.id).ok();
                let undo = match state {
                    Some(RevertState::Revertible) => Some(vec!["revert".into(), c.id.to_string()]),
                    Some(RevertState::NoteChanged) => {
                        Some(vec!["revert".into(), "--force".into(), c.id.to_string()])
                    }
                    _ => None,
                };
                applied.push(Fix {
                    proposal: change.proposal_id,
                    receipt: Some(c.id),
                    note: p.note.clone(),
                    title,
                    was,
                    now,
                    reason: c.notes.clone(),
                    at: hm(c.applied.unwrap_or(c.at), inp.offset),
                    undo,
                    reverted,
                });
            } else if let Some(x) = reject {
                rejected.push(Fix {
                    proposal: change.proposal_id,
                    receipt: Some(x.id),
                    note: p.note.clone(),
                    title,
                    was,
                    now,
                    reason: x.notes.clone(),
                    at: hm(x.at, inp.offset),
                    undo: None,
                    reverted: false,
                });
            }
        }
    }

    let mut rules: Vec<RuleCard> = inp
        .lessons
        .iter()
        .filter(|l| l.status == Status::Pending)
        .map(|l| rule_card(inp, l, &notes_dir))
        .collect();
    let changes = changes_of(inp);
    let waiting: HashMap<Ulid, usize> = changes
        .waiting
        .iter()
        .enumerate()
        .map(|(n, w)| (w.id, n))
        .collect();
    rules.sort_by(|a, b| {
        let last = |r: &RuleCard| r.evidence.iter().map(|e| e.at).max();
        let place = |r: &RuleCard| waiting.get(&r.id).copied().unwrap_or(usize::MAX);
        place(a)
            .cmp(&place(b))
            .then_with(|| last(b).cmp(&last(a)))
            .then(a.id.cmp(&b.id))
    });

    let fixed: BTreeSet<&PathBuf> = applied
        .iter()
        .filter(|f| !f.reverted)
        .map(|f| &f.note)
        .collect();
    let figures = Figures {
        rules_waiting: rules.len(),
        notes_fixed: fixed.len(),
        fixes_rejected: rejected.len(),
        notes_checked: pass.as_ref().map_or(0, |p| p.notes_checked),
    };
    let today = inp.now.to_offset(inp.offset).date();
    let (kicker, headline) = match &pass {
        Some(p) => {
            let when = match &p.took {
                Some(t) => format!("night pass at {}, {t}", p.at),
                None => format!("night pass at {}", p.at),
            };
            let last = match p.ended.or(p.started) {
                Some(t)
                    if t.to_offset(inp.offset).date() == today
                        && t.to_offset(inp.offset).hour() < 12 =>
                {
                    "Last night"
                }
                Some(t) if t.to_offset(inp.offset).date() == today => "Today",
                Some(t) if t.to_offset(inp.offset).date().next_day() == Some(today) => "Yesterday",
                _ => "Last time",
            };
            (
                format!("{} · {when}", long_date(today)),
                if p.failed {
                    format!("{last} cyber's pass failed")
                } else {
                    format!(
                        "{last} cyber read {}",
                        count(p.sessions_read, "session", "sessions")
                    )
                },
            )
        }
        None => (
            long_date(today),
            "cyber has not run a night pass yet".to_owned(),
        ),
    };
    let lead = lead(&figures, pass.is_some());
    Morning {
        kicker,
        headline,
        lead,
        pass,
        repeats: inp.repeats.map(Repeats::of),
        kept_for_you: kept_for_you(inp, &changes),
        pending: inp.pending.iter().map(Undecided::of).collect(),
        pending_note: (!inp.pending.is_empty()).then(|| PENDING_NOTE.to_owned()),
        figures,
        rules,
        applied,
        rejected,
    }
}

fn kept_for_you(inp: &Inputs<'_>, changes: &Changes) -> Vec<KeptForYou> {
    use cyber_core::lessons::Keeper;
    changes
        .kept
        .iter()
        .filter_map(|c| {
            let by = match c.by? {
                Keeper::Agent => "an agent recorded your answer",
                Keeper::Auto => "auto_keep",
                Keeper::Person => return None,
            };
            Some(KeptForYou {
                id: c.id,
                rule: c.rule.clone(),
                by: by.to_owned(),
                at: day_hm(c.at, inp.now, inp.offset),
                undo: c.reverse.clone().unwrap_or_default(),
            })
        })
        .collect()
}

fn changes_of(inp: &Inputs<'_>) -> Changes {
    let since = inp.now - time::Duration::days(14);
    let until = inp.now + time::Duration::days(1);
    Changes::build(inp.lessons, None, since, until, inp.now)
}

fn lead(f: &Figures, ran: bool) -> String {
    let mut parts = Vec::new();
    if f.rules_waiting > 0 {
        parts.push(format!(
            "drafted {} from what you told your agents",
            count(f.rules_waiting, "rule", "rules")
        ));
    }
    if f.notes_fixed > 0 {
        parts.push(format!("fixed {}", count(f.notes_fixed, "note", "notes")));
    }
    if !ran && parts.is_empty() {
        return "The first night pass reads the day's sessions and checks your notes against them."
            .to_owned();
    }
    let mut s = if parts.is_empty() {
        "Nothing waits for you".to_owned()
    } else {
        format!("It {}", parts.join(" and "))
    };
    s.push('.');
    if f.fixes_rejected > 0 {
        s.push_str(&format!(
            " The second model rejected {}.",
            count(f.fixes_rejected, "fix", "fixes")
        ));
    }
    s
}

fn pass_of(inp: &Inputs<'_>, run: &Run) -> Pass {
    let rec = run.report.record.as_ref().ok();
    let started = rec.and_then(|r| r.started);
    let ended = run.written.map(OffsetDateTime::from);
    let seconds = match (started, ended) {
        (Some(a), Some(b)) if b >= a => Some((b - a).whole_seconds()),
        _ => None,
    };
    let mut by: BTreeMap<String, usize> = BTreeMap::new();
    let mut read = 0;
    if let (Some(r), Some((from, to))) = (inp.rollup, window(run)) {
        for s in r.sessions_in(from, to).unwrap_or_default() {
            if s.facts.parent.is_some() || s.facts.automated {
                continue;
            }
            read += 1;
            *by.entry(s.facts.tool.clone()).or_default() += 1;
        }
    }
    let mut by_agent: Vec<(Agent, usize)> = by.into_iter().map(|(t, n)| (agent(&t), n)).collect();
    by_agent.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.name.cmp(&b.0.name)));
    let checked: BTreeSet<&str> = run
        .digest
        .iter()
        .flat_map(|d| &d.checked)
        .map(String::as_str)
        .collect();
    let report = run
        .report
        .path
        .strip_prefix(&inp.ws.root)
        .unwrap_or(&run.report.path)
        .to_path_buf();
    Pass {
        report,
        started,
        ended,
        seconds,
        at: started
            .or(ended)
            .map(|t| hm(t, inp.offset))
            .unwrap_or_default(),
        took: seconds.map(took),
        failed: rec.is_some_and(|r| r.status.failed),
        sessions_read: read,
        by_agent,
        notes_checked: checked.len(),
    }
}

fn rule_card(inp: &Inputs<'_>, l: &Lesson, notes_dir: &Path) -> RuleCard {
    let n = l.seen.sessions.max(l.evidence.len());
    let from = match l.kind {
        Kind::Correction => format!("From {}", count(n, "correction", "corrections")),
        Kind::Failure => format!("From {}", count(n, "failed run", "failed runs")),
        Kind::AskRule | Kind::AskNote => "From a question you asked".to_owned(),
        Kind::Miss => format!(
            "From {}",
            count(
                n,
                "search that found nothing",
                "searches that found nothing"
            )
        ),
    };
    let evidence = l
        .evidence
        .iter()
        .map(|e| {
            let facts = inp
                .rollup
                .and_then(|r| r.session(&e.session).ok().flatten());
            let quote = crate::text::visible(&e.quote);
            let (said, failed) = match l.kind {
                Kind::Failure => (None, Some(quote)),
                _ => (Some(quote), None),
            };
            Said {
                session: e.session.clone(),
                ordinal: e.ordinal,
                agent: facts.as_ref().map(|f| agent(&f.tool)),
                profile: e
                    .profile
                    .clone()
                    .or_else(|| facts.as_ref().and_then(|f| f.profile())),
                session_title: facts.as_ref().and_then(|f| f.title.clone()),
                at: e.at,
                when: day_hm(e.at, inp.now, inp.offset),
                said,
                failed,
            }
        })
        .collect();
    let review = l.review.as_ref();
    RuleCard {
        id: l.id,
        kind: l.kind.as_str(),
        from,
        title: l.title.clone(),
        rule: l.rule.clone(),
        note: l.target.as_ref().map(|t| t.note.clone()),
        note_label: l.target.as_ref().map(|t| label(&t.note, notes_dir)),
        new_note: l.target.as_ref().is_some_and(|t| t.new),
        verdict: review.map(|r| crate::edition::sentences(&r.notes, 160)),
        agrees: review.is_some_and(|r| r.verdict == Verdict::Confirm),
        evidence,
        shared: l.shared.is_some(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn was_now_cuts_around_the_change() {
        let (was, now) = was_now(
            "Thumbnails are made at 3 sizes for every upload.",
            "Thumbnails are made at 4 sizes (1600 px added) for every upload.",
        );
        assert_eq!(was.as_deref(), Some("made at 3 sizes for every"));
        assert_eq!(now, "made at 4 sizes (1600 px added) for every");
    }

    #[test]
    fn an_addition_has_no_was() {
        let (was, now) = was_now("", "Exports pass --chunk 500.");
        assert_eq!(was, None);
        assert_eq!(now, "Exports pass --chunk 500.");
    }

    #[test]
    fn the_lead_names_what_happened() {
        let f = Figures {
            rules_waiting: 3,
            notes_fixed: 2,
            fixes_rejected: 1,
            notes_checked: 10,
        };
        assert_eq!(
            lead(&f, true),
            "It drafted 3 rules from what you told your agents and fixed 2 notes. The second model rejected 1 fix."
        );
        assert_eq!(lead(&Figures::default(), true), "Nothing waits for you.");
    }
}
