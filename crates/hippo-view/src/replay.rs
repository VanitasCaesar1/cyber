//! Replay: the day counts `hippo start` prints
//!
//! One lane per top-level session with a turn that day, its sub-agents and
//! delegated sessions as child tracks under it. A track is the stretches a
//! session worked, waited on the person or stood at a usage limit, read
//! from the index's turns of the day. The day's line counts them. No model
//! call, nothing written.

use std::collections::{HashMap, HashSet};

use hippo_core::incidents::subject::{is_request, IDLE_GAP, RUN_CAP};
use hippo_core::index::{Index, TurnMark};
use hippo_core::rollup::{self, parse_ts, InRange, Rollup};
use time::{Date, Duration, OffsetDateTime, UtcOffset};

use crate::fleet::tail::ends_with_question;

/// How far beyond the day the turns are read, so a wait or a working
/// stretch that crosses midnight is whole.
pub const MARGIN: Duration = Duration::hours(12);
/// A lone turn is drawn this wide.
const LONE: Duration = Duration::seconds(30);

/// What a stretch of a track was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpanKind {
    /// The session was working: turns close together, or a call running.
    Working,
    /// It waited on the person: a question or a plan to approve.
    Waiting,
    /// It stood at a usage limit.
    Limit,
}

/// One stretch of a track.
#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub start: OffsetDateTime,
    pub end: OffsetDateTime,
    pub kind: SpanKind,
}

impl Span {
    pub fn len(&self) -> Duration {
        self.end - self.start
    }
}

/// One session's drawing.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Track {
    pub id: String,
    /// In time order, clipped to the day.
    pub spans: Vec<Span>,
    /// Its first turn inside the day.
    pub first: Option<OffsetDateTime>,
}

impl Track {
    /// The time of its spans of `kind`.
    pub fn total(&self, kind: SpanKind) -> Duration {
        self.spans
            .iter()
            .filter(|s| s.kind == kind)
            .map(Span::len)
            .sum()
    }
}

/// A top-level session's lane.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Lane {
    pub track: Track,
    /// Its sub-agents, workflow agents and delegated sessions active that
    /// day, by first activity.
    pub children: Vec<Track>,
}

/// The day's line: counts only.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DayLine {
    pub threads: usize,
    pub subs: usize,
    /// Working time of every session, sub-agents included.
    pub work: Duration,
    /// Time lanes waited on the person, and in how many waits.
    pub waited: Duration,
    pub questions: usize,
    pub limits: usize,
}

/// One day.
#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    pub lanes: Vec<Lane>,
    pub line: DayLine,
}

fn ts(t: &TurnMark) -> Option<OffsetDateTime> {
    parse_ts(&t.ts)
}

/// A session's track over the day `start..end` from its turns (read with
/// [`MARGIN`] on each side). `person`: a session a person started, whose
/// questions are waits.
pub fn track_of(
    id: &str,
    marks: &[TurnMark],
    person: bool,
    start: OffsetDateTime,
    end: OffsetDateTime,
) -> Track {
    let mut turns: Vec<(OffsetDateTime, &TurnMark)> =
        marks.iter().filter_map(|t| Some((ts(t)?, t))).collect();
    turns.sort_by_key(|(at, t)| (*at, t.ordinal));
    let mut held: Vec<Span> = Vec::new();
    let wait = |s: OffsetDateTime, e: OffsetDateTime| Span {
        start: s,
        end: e,
        kind: SpanKind::Waiting,
    };
    for (i, (at, t)) in turns.iter().enumerate() {
        let rest = &turns[i + 1..];
        if t.call
            && matches!(
                t.tool_name.as_deref(),
                Some("AskUserQuestion" | "ExitPlanMode")
            )
        {
            let answer = rest
                .iter()
                .find(|(_, u)| u.role == "tool" && !u.call && u.tool_name == t.tool_name);
            if let (true, Some((e, _))) = (person, answer) {
                held.push(wait(*at, *e));
            }
            continue;
        }
        if t.role != "assistant" {
            continue;
        }
        if rollup::is_usage_limit(&t.head) {
            held.push(Span {
                start: *at,
                end: rest.first().map_or(*at, |(e, _)| *e),
                kind: SpanKind::Limit,
            });
            continue;
        }
        let text = t.tail.as_deref().unwrap_or(&t.head);
        if !person || !ends_with_question(text) {
            continue;
        }
        // The next turn that is not an injection must be the person's.
        let next = rest.iter().find(|(_, u)| u.role != "user" || is_request(u));
        if let Some((e, u)) = next {
            if u.role == "user" && is_request(u) {
                held.push(wait(*at, *e));
            }
        }
    }
    held.retain(|s| s.end > s.start || s.kind == SpanKind::Limit);
    let inside_held = |t: OffsetDateTime| held.iter().any(|s| s.start <= t && t < s.end);
    // Working: turns close together, or a call running; never inside a
    // wait or a limit.
    let mut work: Vec<(OffsetDateTime, OffsetDateTime)> = Vec::new();
    let mut push = |s: OffsetDateTime, e: OffsetDateTime| match work.last_mut() {
        Some(last) if s <= last.1 + Duration::seconds(1) => last.1 = last.1.max(e),
        _ => work.push((s, e)),
    };
    for (i, (at, t)) in turns.iter().enumerate() {
        // A limit's own message is not work, even where it has no stretch
        // (a sub-agent stopped by its parent's limit writes one and ends).
        if inside_held(*at) || (t.role == "assistant" && rollup::is_usage_limit(&t.head)) {
            continue;
        }
        let next = turns.get(i + 1).map(|(e, _)| *e);
        match next {
            Some(e) if e - *at <= IDLE_GAP || (t.call && e - *at <= RUN_CAP) => {
                push(*at, e);
            }
            _ => push(*at, *at + LONE),
        }
    }
    let mut spans: Vec<Span> = work
        .into_iter()
        .map(|(start, end)| Span {
            start,
            end,
            kind: SpanKind::Working,
        })
        .collect();
    spans.extend(held);
    // Clip to the day.
    let mut spans: Vec<Span> = spans
        .into_iter()
        .filter(|s| (s.end > start || s.start >= start) && s.start < end)
        .map(|mut s| {
            s.start = s.start.max(start);
            s.end = s.end.min(end);
            s
        })
        .collect();
    spans.sort_by_key(|s| (s.start, s.kind as u8));
    Track {
        id: id.to_owned(),
        spans,
        first: turns
            .iter()
            .map(|(a, _)| *a)
            .find(|t| *t >= start && *t < end),
    }
}

/// The lane each session of the day draws in: itself when it is a lane,
/// else the top session above it that is active that day.
fn roots(
    days: &HashMap<&str, &InRange>,
    delegations: &HashMap<String, String>,
) -> HashMap<String, String> {
    let parent_of = |id: &str| -> Option<String> {
        let f = &days.get(id)?.facts;
        f.parent
            .clone()
            .or_else(|| id.split_once("-agent-").map(|(p, _)| p.to_owned()))
            .or_else(|| delegations.get(id).cloned())
    };
    let mut out = HashMap::new();
    for id in days.keys() {
        let mut cur = (*id).to_owned();
        let mut seen = HashSet::new();
        while let Some(p) = parent_of(&cur) {
            if !days.contains_key(p.as_str()) || !seen.insert(p.clone()) {
                break;
            }
            cur = p;
        }
        out.insert((*id).to_owned(), cur);
    }
    out
}

/// A pull request's short name: `owner/repo#12`.
pub fn pull_name(url: &str) -> String {
    let parts: Vec<&str> = url.trim_end_matches('/').split('/').collect();
    match parts.as_slice() {
        [.., owner, repo, "pull", n] => format!("{owner}/{repo}#{n}"),
        _ => url.to_owned(),
    }
}

/// Reads one local day. Writes nothing.
pub fn load(
    rollup: &Rollup,
    index: &Index,
    date: Date,
    offset: UtcOffset,
) -> hippo_core::error::Result<Day> {
    let (start, end) = rollup::day_range(date, offset);
    let ranged = rollup.sessions_in(start, end)?;
    let days: HashMap<&str, &InRange> = ranged.iter().map(|s| (s.facts.id.as_str(), s)).collect();
    let delegations = rollup.delegations().unwrap_or_default();
    let root = roots(&days, &delegations);
    let track = |id: &str, person: bool| {
        let marks = index
            .turn_marks(id, start - MARGIN, end + MARGIN)
            .unwrap_or_default();
        track_of(id, &marks, person, start, end)
    };
    let mut lanes: Vec<Lane> = Vec::new();
    let mut lane_of: HashMap<String, usize> = HashMap::new();
    let mut tops: Vec<&InRange> = ranged
        .iter()
        .filter(|s| root.get(&s.facts.id) == Some(&s.facts.id) && !s.facts.automated)
        .collect();
    tops.sort_by_key(|s| (s.first, s.facts.id.clone()));
    for s in tops {
        let track = track(&s.facts.id, true);
        if track.first.is_none() {
            continue;
        }
        lane_of.insert(s.facts.id.clone(), lanes.len());
        lanes.push(Lane {
            track,
            children: Vec::new(),
        });
    }
    // Children, under their lane.
    let mut kids: Vec<&InRange> = ranged
        .iter()
        .filter(|s| root.get(&s.facts.id).is_some_and(|r| *r != s.facts.id))
        .collect();
    kids.sort_by_key(|s| (s.first, s.facts.id.clone()));
    for s in kids {
        let Some(&k) = root.get(&s.facts.id).and_then(|r| lane_of.get(r)) else {
            continue;
        };
        let track = track(&s.facts.id, false);
        if track.first.is_some() {
            lanes[k].children.push(track);
        }
    }
    let line = day_line(&lanes);
    Ok(Day { lanes, line })
}

/// The day's line from its lanes.
pub fn day_line(lanes: &[Lane]) -> DayLine {
    let mut line = DayLine {
        threads: lanes.len(),
        ..DayLine::default()
    };
    for l in lanes {
        line.subs += l.children.len();
        line.work += l.track.total(SpanKind::Working);
        line.work += l
            .children
            .iter()
            .map(|c| c.total(SpanKind::Working))
            .sum::<Duration>();
        for s in &l.track.spans {
            match s.kind {
                SpanKind::Waiting => {
                    line.waited += s.len();
                    line.questions += 1;
                }
                SpanKind::Limit => line.limits += 1,
                SpanKind::Working => {}
            }
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> OffsetDateTime {
        parse_ts(s).unwrap()
    }

    fn t(ord: u32, role: &str, ts: &str, tool: Option<&str>, head: &str, call: bool) -> TurnMark {
        TurnMark {
            ordinal: ord,
            role: role.to_owned(),
            ts: ts.to_owned(),
            tool_name: tool.map(str::to_owned),
            head: head.to_owned(),
            tail: None,
            file: None,
            about: None,
            command: None,
            call,
        }
    }

    const D0: &str = "2026-11-10T00:00:00Z";
    const D1: &str = "2026-11-11T00:00:00Z";

    fn kinds(tr: &Track) -> Vec<(SpanKind, String, String)> {
        let hm = |t: OffsetDateTime| format!("{:02}:{:02}", t.hour(), t.minute());
        // Working pieces merged for the test: consecutive pieces of one kind.
        let mut out: Vec<(SpanKind, OffsetDateTime, OffsetDateTime)> = Vec::new();
        for s in &tr.spans {
            match out.last_mut() {
                Some(l) if l.0 == s.kind && l.2 >= s.start => l.2 = s.end,
                _ => out.push((s.kind, s.start, s.end)),
            }
        }
        out.into_iter().map(|(k, a, b)| (k, hm(a), hm(b))).collect()
    }

    #[test]
    fn work_waits_and_limits_from_turns() {
        let mut call = t(
            1,
            "tool",
            "2026-11-10T09:01:00Z",
            Some("Bash"),
            "Bash {}",
            true,
        );
        call.about = Some("Run the tests".to_owned());
        let turns = vec![
            t(
                0,
                "user",
                "2026-11-10T09:00:00Z",
                None,
                "crop the covers",
                false,
            ),
            call,
            // A 20-minute command counts as work.
            t(2, "tool", "2026-11-10T09:21:00Z", Some("Bash"), "ok", false),
            t(
                3,
                "assistant",
                "2026-11-10T09:22:00Z",
                None,
                "Done. Shall I merge it?",
                false,
            ),
            // The person answers 30 minutes later: a wait.
            t(4, "user", "2026-11-10T09:52:00Z", None, "yes", false),
            t(
                5,
                "assistant",
                "2026-11-10T09:53:00Z",
                None,
                "Merging.",
                false,
            ),
            // An hour idle, then a limit, then the resume.
            t(
                6,
                "assistant",
                "2026-11-10T11:00:00Z",
                None,
                "You've hit your 5-hour limit · resets 1pm",
                false,
            ),
            t(
                7,
                "user",
                "2026-11-10T13:05:00Z",
                None,
                "Continue where you left off.",
                false,
            ),
            t(8, "assistant", "2026-11-10T13:06:00Z", None, "Back.", false),
        ];
        let tr = track_of("s", &turns, true, at(D0), at(D1));
        assert_eq!(
            kinds(&tr),
            vec![
                (SpanKind::Working, "09:00".into(), "09:22".into()),
                (SpanKind::Waiting, "09:22".into(), "09:52".into()),
                (SpanKind::Working, "09:52".into(), "09:53".into()),
                (SpanKind::Limit, "11:00".into(), "13:05".into()),
                (SpanKind::Working, "13:05".into(), "13:06".into()),
            ]
        );
        assert_eq!(tr.total(SpanKind::Waiting), Duration::minutes(30));
        assert_eq!(tr.first, Some(at("2026-11-10T09:00:00Z")));
    }

    #[test]
    fn an_ask_call_waits_until_its_answer_and_a_sub_agent_never_waits() {
        let turns = vec![
            t(
                0,
                "tool",
                "2026-11-10T10:00:00Z",
                Some("AskUserQuestion"),
                r#"AskUserQuestion {"questions":[{"question":"Which one?","header":"x"}]}"#,
                true,
            ),
            t(
                1,
                "tool",
                "2026-11-10T10:12:00Z",
                Some("AskUserQuestion"),
                "User has answered",
                false,
            ),
            t(
                2,
                "assistant",
                "2026-11-10T10:13:00Z",
                None,
                "Going with A.",
                false,
            ),
        ];
        let tr = track_of("s", &turns, true, at(D0), at(D1));
        let w = tr
            .spans
            .iter()
            .find(|s| s.kind == SpanKind::Waiting)
            .unwrap();
        assert_eq!(
            (w.start, w.end),
            (at("2026-11-10T10:00:00Z"), at("2026-11-10T10:12:00Z"))
        );
        let sub = track_of("s-agent-a", &turns, false, at(D0), at(D1));
        assert!(sub.spans.iter().all(|s| s.kind == SpanKind::Working));
    }

    #[test]
    fn a_lone_limit_message_is_not_work() {
        let turns = vec![t(
            0,
            "assistant",
            "2026-11-10T03:19:55Z",
            None,
            "You've hit your 5-hour limit · resets 5:20am",
            false,
        )];
        let tr = track_of("s-agent-w1", &turns, false, at(D0), at(D1));
        assert!(tr.spans.iter().all(|s| s.kind != SpanKind::Working));
    }

    #[test]
    fn a_question_answered_by_a_notification_is_not_a_wait() {
        let turns = vec![
            t(
                0,
                "assistant",
                "2026-11-10T10:00:00Z",
                None,
                "Shall I go on?",
                false,
            ),
            t(
                1,
                "user",
                "2026-11-10T10:30:00Z",
                None,
                "<task-notification> done",
                false,
            ),
            t(
                2,
                "assistant",
                "2026-11-10T10:31:00Z",
                None,
                "It finished.",
                false,
            ),
        ];
        let tr = track_of("s", &turns, true, at(D0), at(D1));
        assert!(tr.spans.iter().all(|s| s.kind != SpanKind::Waiting));
    }

    #[test]
    fn spans_are_clipped_to_the_day() {
        let turns = vec![
            t(
                0,
                "assistant",
                "2026-11-09T23:50:00Z",
                None,
                "Shall I?",
                false,
            ),
            t(1, "user", "2026-11-10T00:20:00Z", None, "go", false),
            t(2, "assistant", "2026-11-10T00:21:00Z", None, "ok", false),
        ];
        let tr = track_of("s", &turns, true, at(D0), at(D1));
        let k = kinds(&tr);
        assert_eq!(k[0], (SpanKind::Waiting, "00:00".into(), "00:20".into()));
        assert_eq!(
            k.last().unwrap(),
            &(SpanKind::Working, "00:20".into(), "00:21".into())
        );
    }

    #[test]
    fn pull_names_are_short() {
        assert_eq!(pull_name("https://github.com/o/r/pull/12"), "o/r#12");
    }
}
