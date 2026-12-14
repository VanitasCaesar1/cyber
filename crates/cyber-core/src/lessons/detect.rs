use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;
use time::format_description::well_known::Rfc3339;
use time::{OffsetDateTime, UtcOffset};

use crate::error::Result;
use crate::index::{Index, SessionTurn};
use crate::rollup::{Rollup, SessionFacts};
use crate::session_meta::{self, TurnKind};

use super::{Evidence, Kind};

pub const MAX_PERSON_CHARS: usize = 400;
pub const QUOTE_CHARS: usize = 160;
pub const KEEP_EVIDENCE: usize = 6;
const LOOK_BACK: u32 = 12;
pub const FAILURE_DAY: usize = 3;
pub const FAILURE_WINDOW: usize = 4;

pub type Item = (Evidence, Vec<String>);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cluster {
    pub kind: Kind,
    pub key: String,
    pub terms: BTreeSet<String>,
    pub count: usize,
    pub evidence: Vec<Evidence>,
    pub sessions: BTreeSet<String>,
    pub profiles: BTreeSet<String>,
    pub first: OffsetDateTime,
    pub last: OffsetDateTime,
    pub most_in_a_day: usize,
    pub reverses: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Found {
    pub sessions: usize,
    pub corrections: Vec<Cluster>,
    pub failures: Vec<Cluster>,
}

pub fn eligible(facts: &SessionFacts) -> bool {
    facts.parent.is_none() && !facts.automated && !facts.id.contains("-agent-")
}

fn people_sessions(
    rollup: &Rollup,
    since: OffsetDateTime,
) -> Result<HashMap<String, SessionFacts>> {
    let now = OffsetDateTime::now_utc() + time::Duration::minutes(1);
    Ok(rollup
        .sessions_in(since, now.max(since + time::Duration::seconds(1)))?
        .into_iter()
        .map(|r| r.facts)
        .filter(eligible)
        .map(|f| (f.id.clone(), f))
        .collect())
}

pub fn find(
    index: &Index,
    rollup: &Rollup,
    since: OffsetDateTime,
    offset: UtcOffset,
) -> Result<Found> {
    let (sessions, corrections) = corrections(index, rollup, since)?;
    Ok(Found {
        sessions,
        corrections: cluster_corrections(corrections, offset),
        failures: failures(index, rollup, since, offset)?,
    })
}

pub fn session_count(rollup: &Rollup, since: OffsetDateTime) -> Result<usize> {
    Ok(people_sessions(rollup, since)?.len())
}

pub fn failures(
    index: &Index,
    rollup: &Rollup,
    since: OffsetDateTime,
    offset: UtcOffset,
) -> Result<Vec<Cluster>> {
    let people = people_sessions(rollup, since)?;

    let mut failures: Vec<(Evidence, String)> = Vec::new();
    for turn in index.failed_results_since(since, 4000)? {
        let root = root_of(&turn.session);
        let Some(facts) = people.get(root) else {
            continue;
        };
        let Some(sig) = signature(&turn.text) else {
            continue;
        };
        let before = index.turns_before(&turn.session, turn.ordinal, 1, 600)?;
        let action = before
            .first()
            .filter(|t| kind_of(t) == TurnKind::ToolCall)
            .map(call_line);
        let mut ev = evidence(
            &turn,
            facts.profile(),
            facts.project.clone(),
            sig.clone(),
            action,
        );
        ev.session = turn.session.clone();
        failures.push((ev, sig));
    }
    Ok(cluster_failures(failures, offset))
}

pub fn corrections(
    index: &Index,
    rollup: &Rollup,
    since: OffsetDateTime,
) -> Result<(usize, Vec<Item>)> {
    let people = people_sessions(rollup, since)?;
    let turns = index.user_turns_since(since, MAX_PERSON_CHARS * 4)?;
    let corrections = correction_items(index, &turns, |session| {
        people
            .get(session)
            .map(|facts| (facts.profile(), facts.project.clone()))
    })?;
    Ok((people.len(), corrections))
}

pub fn session_corrections(
    index: &Index,
    session: &str,
    profile: Option<String>,
    project: Option<String>,
) -> Result<Vec<Item>> {
    let max = MAX_PERSON_CHARS * 4;
    let turns: Vec<SessionTurn> = index
        .turns_for_session(session)?
        .into_iter()
        .filter(|t| t.role == "user" && t.text.chars().count() <= max)
        .map(|t| SessionTurn {
            session: session.to_owned(),
            ordinal: t.ordinal,
            role: t.role,
            ts: t.ts,
            tool_name: t.tool_name,
            text: t.text,
        })
        .collect();
    correction_items(index, &turns, |id| {
        (id == session).then(|| (profile.clone(), project.clone()))
    })
}

type Who = (Option<String>, Option<String>);

fn correction_items(
    index: &Index,
    turns: &[SessionTurn],
    who: impl Fn(&str) -> Option<Who>,
) -> Result<Vec<Item>> {
    let mut corrections: Vec<(Evidence, Vec<String>)> = Vec::new();
    let replayed = replayed_turns(turns);
    for turn in turns {
        let Some((profile, project)) = who(&turn.session) else {
            continue;
        };
        if replayed.contains(&(turn.session.as_str(), turn.ts.as_str())) {
            continue;
        }
        if !person_text(&turn.text).is_some_and(|t| is_correction(&t)) {
            continue;
        }
        let before = index.turns_before(&turn.session, turn.ordinal, LOOK_BACK, 2000)?;
        let Some(c) = correction_at(turn, &before) else {
            continue;
        };
        let ev = evidence(turn, profile, project, c.quote, Some(c.action));
        if corrections
            .iter()
            .any(|(e, _)| same_correction_copied(e, &ev))
        {
            continue;
        }
        corrections.push((ev, c.terms));
    }
    Ok(corrections)
}

pub fn person_sessions(
    index: &Index,
    rollup: &Rollup,
    since: OffsetDateTime,
) -> Result<BTreeMap<String, OffsetDateTime>> {
    let people = people_sessions(rollup, since)?;
    let turns = index.user_turns_since(since, MAX_PERSON_CHARS * 4)?;
    let replayed = replayed_turns(&turns);
    let mut out: BTreeMap<String, OffsetDateTime> = BTreeMap::new();
    for turn in &turns {
        if !people.contains_key(&turn.session)
            || replayed.contains(&(turn.session.as_str(), turn.ts.as_str()))
            || person_text(&turn.text).is_none()
        {
            continue;
        }
        let Ok(at) = OffsetDateTime::parse(&turn.ts, &Rfc3339) else {
            continue;
        };
        let e = out.entry(turn.session.clone()).or_insert(at);
        if at < *e {
            *e = at;
        }
    }
    Ok(out)
}

pub const REPLAY_TURNS: usize = 3;

pub fn replayed_turns(turns: &[SessionTurn]) -> BTreeSet<(&str, &str)> {
    let mut counts: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for t in turns
        .iter()
        .filter(|t| !t.ts.is_empty() && !t.ts.starts_with("1970-"))
    {
        *counts
            .entry((t.session.as_str(), t.ts.as_str()))
            .or_default() += 1;
    }
    counts
        .into_iter()
        .filter(|(_, n)| *n >= REPLAY_TURNS)
        .map(|(k, _)| k)
        .collect()
}

pub fn same_correction_copied(a: &Evidence, b: &Evidence) -> bool {
    a.session != b.session
        && root_of(&a.session) != root_of(&b.session)
        && a.quote == b.quote
        && (a.at - b.at).abs() <= time::Duration::minutes(1)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Correction {
    pub quote: String,
    pub terms: Vec<String>,
    pub action: String,
    pub action_ordinal: Option<u32>,
}

pub const CORRECTION_LOOK_BACK: u32 = LOOK_BACK;

pub fn correction_at(turn: &SessionTurn, before: &[SessionTurn]) -> Option<Correction> {
    let text = person_text(&turn.text)?;
    if !is_correction(&text) {
        return None;
    }
    let terms = key_terms(&text);
    if terms.len() < 2 && !(terms.len() == 1 && short_rule(&text)) {
        return None;
    }
    let quoted = t3_quote(&turn.text)
        .map(|(_, q)| q)
        .filter(|q| !q.trim().is_empty());
    let (action, action_ordinal) = match quoted {
        Some(q) => (format!("agent: {}", one_line(&q, QUOTE_CHARS - 7)), None),
        None => {
            let action = agent_action(before)?;
            (action, agent_action_turn(before).map(|t| t.ordinal))
        }
    };
    Some(Correction {
        quote: one_line(&text, QUOTE_CHARS),
        terms,
        action,
        action_ordinal,
    })
}

fn root_of(id: &str) -> &str {
    id.split_once("-agent-").map_or(id, |(p, _)| p)
}

fn evidence(
    turn: &SessionTurn,
    profile: Option<String>,
    project: Option<String>,
    quote: String,
    action: Option<String>,
) -> Evidence {
    Evidence {
        session: turn.session.clone(),
        ordinal: turn.ordinal,
        profile,
        project,
        at: OffsetDateTime::parse(&turn.ts, &Rfc3339).unwrap_or(OffsetDateTime::UNIX_EPOCH),
        quote,
        action,
    }
}

const RELAYED: &[&str] = &[
    "Delegated task node:",
    "Stop hook feedback",
    "A session-scoped Stop hook",
    "Note: the T3 server",
    "Continue where you left off.",
];

static ROLE_LABEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\W{0,3}(?:(?i:advisor|orchestrator|reviewer|builder|planner|supervisor|coordinator|lead|manager|parent[ -]agent|sub-?agent|agent|assistant)|[A-Z][\w'-]*(?: [A-Z][\w'-]*)? (?i:correction|feedback|review|note|says))\W{0,2}:",
    )
    .expect("valid regex")
});

pub fn relayed(text: &str) -> bool {
    let text = text.trim_start();
    RELAYED.iter().any(|p| text.starts_with(p)) || ROLE_LABEL.is_match(text)
}

static THIRD_PERSON: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bthe (user|human|person|parent)\b|\bthe [a-z]+ (said|says|asked|asks|wants|told|decided|prefers|approved|confirmed)\b").expect("valid regex")
});

static CITATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\[Assistant quote\]\(t3-citation://[^)?]*\?([^)\s]*)\)").expect("valid regex")
});

fn url_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => match u8::from_str_radix(&text[i + 1..i + 3], 16) {
                Ok(b) => {
                    out.push(b);
                    i += 2;
                }
                Err(_) => out.push(b'%'),
            },
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn t3_quote(raw: &str) -> Option<(String, String)> {
    let c = CITATION.captures(raw)?;
    let mut quoted = String::new();
    let mut comment = String::new();
    for pair in c[1].split('&') {
        match pair.split_once('=') {
            Some(("text", v)) => quoted = url_decode(v),
            Some(("comment", v)) => comment = url_decode(v),
            _ => {}
        }
    }
    let whole = c.get(0).expect("match");
    let rest = format!("{} {}", &raw[..whole.start()], &raw[whole.end()..]);
    let person = format!("{} {}", comment.trim(), rest.trim())
        .trim()
        .to_owned();
    Some((person, quoted))
}

pub const MAX_TYPED_CHARS: usize = 4_000;

pub fn typed_text(raw: &str) -> Option<String> {
    if session_meta::classify("user", None, raw) != TurnKind::Request {
        return None;
    }
    let owned;
    let raw = match t3_quote(raw) {
        Some((person, _)) => {
            owned = person;
            owned.as_str()
        }
        None => raw,
    };
    let body = session_meta::request_text(raw)?;
    let kept: Vec<&str> = body
        .lines()
        .filter(|l| {
            let t = l.trim_start();
            !(t.starts_with("[Attached image")
                || t.starts_with("[Image")
                || t.starts_with("[Attached file"))
        })
        .collect();
    let text = kept.join("\n").trim().to_owned();
    if text.is_empty() || relayed(&text) {
        return None;
    }
    Some(text)
}

pub fn cut_typed(text: &str) -> &str {
    match text.char_indices().nth(MAX_TYPED_CHARS) {
        Some((at, _)) => &text[..at],
        None => text,
    }
}

pub fn typed_prompt(raw: &str) -> Option<String> {
    typed_text(raw).map(|t| cut_typed(&t).to_owned())
}

pub fn person_text(raw: &str) -> Option<String> {
    let text = typed_prompt(raw)?;
    if text.chars().count() > MAX_PERSON_CHARS {
        return None;
    }
    let marked = text.contains("**") || text.contains('`');
    if THIRD_PERSON.is_match(&text) || marked {
        return None;
    }
    Some(text)
}

static LEADING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\W*(no|nope|nah|not|stop|never|don'?t|dont|do not|wrong|why)\b")
        .expect("valid regex")
});

static ANYWHERE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?ix)
        \bhow\s+many\s+times\b
        | \bi\s+(said|told\s+you|asked)\b
        | \bwtf\b
        | \bwhy\b[^.?!]*\bagain\b
        | \bagain\s*[?!]
        | \bnever\s+\w+
        | \b(don'?t|dont|do\s+not)\s+\w+
        | \bstop\s+\w+ing\b
        | \binstead\s+of\b
        | \buse\s+\S+\s+not\b
        ",
    )
    .expect("valid regex")
});

pub fn is_correction(text: &str) -> bool {
    LEADING.is_match(text) || ANYWHERE.is_match(text) || shouting(text)
}

static OBJECTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\?|\b(no|not|dont|don't|isnt|isn't|never|why|wtf|wrong)\b")
        .expect("valid regex")
});

static RULE_LIKE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\W*(no|never|don'?t|dont|do not|stop|use)\b").expect("valid regex")
});

fn short_rule(text: &str) -> bool {
    text.split_whitespace().count() <= 6 && RULE_LIKE.is_match(text)
}

fn shouting(text: &str) -> bool {
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphabetic()).collect();
    let upper = letters.iter().filter(|c| c.is_uppercase()).count();
    text.split_whitespace().count() >= 3
        && letters.len() >= 10
        && upper * 10 >= letters.len() * 7
        && OBJECTION.is_match(text)
}

const STOP: &[&str] = &[
    "the",
    "and",
    "for",
    "you",
    "are",
    "was",
    "were",
    "not",
    "but",
    "with",
    "this",
    "that",
    "these",
    "those",
    "there",
    "their",
    "they",
    "them",
    "then",
    "than",
    "what",
    "when",
    "where",
    "which",
    "who",
    "why",
    "how",
    "its",
    "it's",
    "have",
    "has",
    "had",
    "does",
    "did",
    "doing",
    "done",
    "can",
    "cant",
    "can't",
    "could",
    "should",
    "would",
    "will",
    "won't",
    "just",
    "only",
    "also",
    "again",
    "still",
    "even",
    "any",
    "all",
    "some",
    "more",
    "most",
    "very",
    "too",
    "into",
    "from",
    "about",
    "out",
    "our",
    "your",
    "yours",
    "mine",
    "here",
    "now",
    "then",
    "never",
    "dont",
    "don't",
    "stop",
    "said",
    "told",
    "asked",
    "times",
    "many",
    "much",
    "use",
    "using",
    "used",
    "make",
    "made",
    "get",
    "got",
    "need",
    "want",
    "like",
    "look",
    "looks",
    "see",
    "say",
    "one",
    "thing",
    "things",
    "way",
    "yes",
    "nope",
    "nah",
    "instead",
    "wrong",
    "right",
    "okay",
    "it",
    "is",
    "be",
    "been",
    "being",
    "let",
    "lets",
    "let's",
    "know",
    "think",
    "should",
    "shouldn't",
    "isnt",
    "isn't",
    "arent",
    "aren't",
    "didnt",
    "didn't",
    "doesnt",
    "doesn't",
    "ever",
    "every",
    "each",
    "other",
    "same",
    "such",
    "own",
    "off",
    "over",
    "under",
    "again",
    "ive",
    "i've",
    "im",
    "i'm",
    "u",
    "ur",
    "pls",
    "please",
    "plz",
    "thanks",
    "thank",
    "wtf",
    "bruh",
    "man",
    "dude",
    "bro",
    "shit",
    "shitty",
    "damn",
    "fucking",
    "fuck",
    "idiot",
    "stupid",
    "lol",
    "lmao",
    "ugh",
    "omg",
    "hell",
    "crap",
    "seriously",
    "literally",
    "actually",
    "really",
    "bad",
    "good",
    "worse",
    "better",
    "garbage",
    "useless",
    "work",
    "works",
    "working",
    "thats",
    "that's",
    "whats",
    "what's",
    "go",
    "going",
    "put",
    "keep",
    "come",
    "take",
    "give",
    "show",
];

pub fn key_terms(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in text.split(|c: char| !(c.is_alphanumeric() || c == '\'')) {
        let w = word.trim_matches('\'').to_lowercase();
        if w.chars().count() < 3
            || w.chars().all(|c| c.is_ascii_digit())
            || STOP.contains(&w.as_str())
        {
            continue;
        }
        let t: String = w.chars().take(6).collect();
        if !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

fn kind_of(t: &SessionTurn) -> TurnKind {
    session_meta::classify(&t.role, t.tool_name.as_deref(), &t.text)
}

pub fn agent_action(before: &[SessionTurn]) -> Option<String> {
    let stretch = stretch(before);
    if stretch.is_empty() {
        return None;
    }
    if let Some(call) = stretch.iter().find(|t| kind_of(t) == TurnKind::ToolCall) {
        return Some(call_line(call));
    }
    stretch
        .iter()
        .find(|t| t.role == "assistant" && !t.text.trim().is_empty())
        .map(|t| format!("agent: {}", last_sentence(&t.text)))
        .or_else(|| Some("agent ran a tool".to_owned()))
}

pub fn agent_action_turn(before: &[SessionTurn]) -> Option<&SessionTurn> {
    let stretch = stretch(before);
    stretch
        .iter()
        .find(|t| kind_of(t) == TurnKind::ToolCall)
        .or_else(|| {
            stretch
                .iter()
                .find(|t| t.role == "assistant" && !t.text.trim().is_empty())
        })
        .copied()
}

fn stretch(before: &[SessionTurn]) -> Vec<&SessionTurn> {
    let mut stretch = Vec::new();
    for t in before {
        match kind_of(t) {
            TurnKind::Injection(_) => continue,
            TurnKind::Request => break,
            _ => stretch.push(t),
        }
    }
    stretch
}

pub fn call_line(t: &SessionTurn) -> String {
    let name = t.tool_name.clone().unwrap_or_else(|| "tool".to_owned());
    let input = t.text.strip_prefix(&name).unwrap_or(&t.text).trim();
    let shown = serde_json::from_str::<Value>(input)
        .ok()
        .and_then(|v| {
            [
                "command",
                "cmd",
                "file_path",
                "path",
                "pattern",
                "url",
                "description",
                "prompt",
            ]
            .iter()
            .find_map(|k| match v.get(*k) {
                Some(Value::String(s)) => Some(s.clone()),
                Some(Value::Array(a)) => Some(
                    a.iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(" "),
                ),
                _ => None,
            })
        })
        .unwrap_or_else(|| input.to_owned());
    one_line(&format!("{name}: {shown}"), QUOTE_CHARS)
}

fn last_sentence(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = flat.trim_end_matches(['.', '!', ' ']);
    let start = trimmed.rfind(['.', '!', '?', '\n']).map_or(0, |i| i + 1);
    one_line(trimmed[start..].trim(), QUOTE_CHARS)
}

pub fn one_line(text: &str, max: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        return flat;
    }
    let cut: String = flat.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", cut.trim_end())
}

static ERROR_WORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(error|not found|no such file|no matches found|denied|failed|fatal|panicked|traceback|cannot|could not|unable to|refused|timed out|invalid|unknown|unexpected)")
        .expect("valid regex")
});
static PROGRAM_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\w.()\[\]-]+:\s").expect("valid regex"));
static EXIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^Exit code:? (-?\d+)").expect("valid regex"));
static GLOB: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\*\.\w+").expect("valid regex"));
static PATH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:~|\.{1,2}|[\w.@+-]+)?(?:/[\w.@+-]+)+/?").expect("valid regex")
});
static RUN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"={2,}").expect("valid regex"));
static HEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b[0-9a-f]{7,}\b").expect("valid regex"));
static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+").expect("valid regex"));
static QUOTED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"'[^']*'|"[^"]*"|`[^`]*`|‘[^’]*’|“[^”]*”"#).expect("valid regex")
});

pub fn signature(result: &str) -> Option<String> {
    let first = result.lines().next().unwrap_or_default();
    if let Some(c) = EXIT.captures(first) {
        if &c[1] == "0" {
            return None;
        }
    }
    if let Some(rest) = first.strip_prefix("<tool_use_error>") {
        let text = rest.replace("</tool_use_error>", "");
        let text = text.trim();
        return (!text.is_empty()).then(|| normalise(text));
    }
    let code_like = |l: &str| {
        ["return", "if ", "}", "//", "#", "*", "-", "+", ">"]
            .iter()
            .any(|p| l.starts_with(p))
    };
    let hits: Vec<&str> = result
        .lines()
        .skip(1)
        .take(60)
        .map(str::trim)
        .filter(|l| !l.is_empty() && l.len() < 300 && !code_like(l) && ERROR_WORD.is_match(l))
        .collect();
    let line = hits
        .iter()
        .find(|l| {
            PROGRAM_LINE.is_match(l)
                || l.to_lowercase().starts_with("error")
                || l.to_lowercase().starts_with("fatal")
        })
        .or(hits.first())?;
    Some(normalise(line))
}

fn normalise(line: &str) -> String {
    let s = GLOB.replace_all(line, "*.<ext>");
    let s = PATH.replace_all(&s, "<path>");
    let s = HEX.replace_all(&s, "<id>");
    let s = QUOTED.replace_all(&s, "<q>");
    let s = NUMBER.replace_all(&s, "N");
    let s = RUN.replace_all(&s, "==");
    one_line(&s, QUOTE_CHARS)
}

pub fn same_terms(a: &BTreeSet<String>, b: &BTreeSet<String>) -> bool {
    let shared = a.intersection(b).count();
    let union = a.union(b).count();
    shared >= 2 && union > 0 && shared * 100 >= union * 34
}

type Group = (BTreeSet<String>, Vec<(Evidence, Vec<String>)>);

pub fn cluster_by_terms(items: Vec<Item>, offset: UtcOffset) -> Vec<Cluster> {
    cluster_corrections(items, offset)
}

fn cluster_corrections(mut items: Vec<(Evidence, Vec<String>)>, offset: UtcOffset) -> Vec<Cluster> {
    items.sort_by_key(|i| i.0.at);
    let mut groups: Vec<Group> = Vec::new();
    for (ev, terms) in items {
        let set: BTreeSet<String> = terms.iter().cloned().collect();
        match groups.iter_mut().find(|(g, _)| same_terms(g, &set)) {
            Some((g, members)) => {
                g.extend(set);
                members.push((ev, terms));
            }
            None => groups.push((set, vec![(ev, terms)])),
        }
    }
    groups
        .into_iter()
        .map(|(terms, members)| {
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            for (_, ts) in &members {
                for t in ts {
                    *counts.entry(t.as_str()).or_default() += 1;
                }
            }
            let mut ranked: Vec<(&str, usize)> = counts.into_iter().collect();
            ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
            let mut key: Vec<&str> = ranked.iter().take(4).map(|(t, _)| *t).collect();
            key.sort_unstable();
            let key = key.join(" ");
            make_cluster(
                Kind::Correction,
                key,
                terms,
                members.into_iter().map(|(e, _)| e).collect(),
                offset,
            )
        })
        .collect()
}

pub(crate) fn same_error(a: &str, b: &str) -> bool {
    let head = |s: &str, n: usize| s.split_whitespace().take(n).collect::<Vec<_>>().join(" ");
    let long = |s: &str, n: usize| s.split_whitespace().count() >= n;
    if long(a, 6) && long(b, 6) && head(a, 5) == head(b, 5) {
        return true;
    }
    let same_start = long(a, 4) && head(a, 4) == head(b, 4);
    let terms = |s: &str| -> BTreeSet<String> {
        key_terms(&s.replace(['<', '>'], " ")).into_iter().collect()
    };
    let (a, b) = (terms(a), terms(b));
    let shared = a.intersection(&b).count();
    let union = a.union(&b).count();
    shared >= 2 && (shared * 10 >= union * 6 || (same_start && shared * 10 >= union * 4))
}

fn cluster_failures(items: Vec<(Evidence, String)>, offset: UtcOffset) -> Vec<Cluster> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for (_, sig) in &items {
        *counts.entry(sig.clone()).or_default() += 1;
    }
    let mut order: Vec<(String, usize)> = counts.into_iter().collect();
    order.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut name: HashMap<String, String> = HashMap::new();
    let mut heads: Vec<String> = Vec::new();
    for (sig, _) in order {
        let head = heads.iter().find(|h| same_error(h, &sig)).cloned();
        match head {
            Some(h) => {
                name.insert(sig, h);
            }
            None => {
                heads.push(sig.clone());
                name.insert(sig.clone(), sig);
            }
        }
    }
    let mut by_sig: BTreeMap<String, Vec<Evidence>> = BTreeMap::new();
    for (ev, sig) in items {
        let head = name.get(&sig).cloned().unwrap_or(sig);
        by_sig.entry(head).or_default().push(ev);
    }
    by_sig
        .into_iter()
        .filter_map(|(sig, evs)| {
            let mut newest: BTreeMap<String, Evidence> = BTreeMap::new();
            for ev in evs {
                let root = root_of(&ev.session).to_owned();
                match newest.get(&root) {
                    Some(old) if old.at >= ev.at => {}
                    _ => {
                        newest.insert(root, ev);
                    }
                }
            }
            let c = make_cluster(
                Kind::Failure,
                sig,
                BTreeSet::new(),
                newest.into_values().collect(),
                offset,
            );
            (c.most_in_a_day >= FAILURE_DAY || c.sessions.len() >= FAILURE_WINDOW).then_some(c)
        })
        .collect()
}

pub(crate) fn make_cluster(
    kind: Kind,
    key: String,
    terms: BTreeSet<String>,
    mut evidence: Vec<Evidence>,
    offset: UtcOffset,
) -> Cluster {
    evidence.sort_by_key(|e| std::cmp::Reverse(e.at));
    let sessions: BTreeSet<String> = evidence
        .iter()
        .map(|e| root_of(&e.session).to_owned())
        .collect();
    let profiles: BTreeSet<String> = evidence.iter().filter_map(|e| e.profile.clone()).collect();
    let mut days: BTreeMap<time::Date, BTreeSet<&str>> = BTreeMap::new();
    for e in &evidence {
        days.entry(e.at.to_offset(offset).date())
            .or_default()
            .insert(root_of(&e.session));
    }
    let most_in_a_day = days.values().map(BTreeSet::len).max().unwrap_or(0);
    let first = evidence.last().map_or(OffsetDateTime::UNIX_EPOCH, |e| e.at);
    let last = evidence
        .first()
        .map_or(OffsetDateTime::UNIX_EPOCH, |e| e.at);
    let count = evidence.len();
    evidence.truncate(KEEP_EVIDENCE);
    Cluster {
        kind,
        key,
        terms,
        count,
        evidence,
        sessions,
        profiles,
        first,
        last,
        most_in_a_day,
        reverses: None,
    }
}
