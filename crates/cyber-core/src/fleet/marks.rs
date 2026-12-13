use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use super::paths;
use super::records::{Body, FleetKind, LessonBody, Measured, RuleBody};
use crate::accept::{Action, PersonConfirmed};
use crate::error::{Error, Result};
use crate::guard;
use crate::lessons;
use crate::org::common::{Count, Protocol, Repo, Text, Time, Ulid};
use crate::perms;
use crate::person_log::{self, Entry};
use crate::redact;
use crate::util::write_atomic;

pub const RULE_PREFIX: &str = "rule:";
pub const LESSON_PREFIX: &str = "lesson:";
pub const MAX_REASON: usize = 120;
pub const SHORT_HASH: usize = 12;
pub const MIN_ID: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Answer {
    Fleet,
    ThisMachine,
    Undecided,
}

impl Answer {
    pub fn as_str(self) -> &'static str {
        match self {
            Answer::Fleet => "fleet",
            Answer::ThisMachine => "this-machine",
            Answer::Undecided => "undecided",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FleetAnswer {
    Fleet,
    ThisMachine,
}

impl From<FleetAnswer> for Answer {
    fn from(answer: FleetAnswer) -> Answer {
        match answer {
            FleetAnswer::Fleet => Answer::Fleet,
            FleetAnswer::ThisMachine => Answer::ThisMachine,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mark {
    pub rule_id: Ulid,
    pub answer: Answer,
    pub kept_at: Time,
    pub version: u64,
    pub bundled: Option<Bundled>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bundled {
    pub kind: FleetKind,
    pub body: serde_json::Value,
    pub hash: String,
    pub deleted: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Marks {
    pub protocol: Protocol,
    pub fleet_id: Ulid,
    pub author_id: Ulid,
    pub marks: BTreeMap<String, Mark>,
}

pub(super) fn mint() -> Ulid {
    Ulid::try_from(ulid::Ulid::generate().to_string()).expect("a generated ULID is a ULID")
}

fn stamp(at: OffsetDateTime) -> Result<Time> {
    Time::try_from(at).map_err(|e| Error::Refused(e.to_string()))
}

impl Marks {
    pub fn load(home: &Path) -> Result<Option<Marks>> {
        let path = paths(home).marks;
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(Error::io_at(&path, e)),
        };
        serde_json::from_str(&text)
            .map(Some)
            .map_err(|e| Error::Refused(format!("{} cannot be read: {e}", path.display())))
    }

    pub fn save(&self, home: &Path) -> Result<()> {
        let fleet = paths(home);
        perms::create_private_dir(&fleet.root)?;
        write_atomic(&fleet.marks, &serde_json::to_vec_pretty(self)?)
    }

    pub fn minted() -> Marks {
        Marks {
            protocol: Protocol::default(),
            fleet_id: mint(),
            author_id: mint(),
            marks: BTreeMap::new(),
        }
    }
}

pub fn is_primary(home: &Path) -> bool {
    paths(home).marks.is_file()
}

pub fn rule_key(rule: &guard::Rule) -> String {
    format!("{RULE_PREFIX}{}", guard::content_key(rule))
}

pub fn lesson_key(id: impl std::fmt::Display) -> String {
    format!("{LESSON_PREFIX}{id}")
}

pub fn short_id(key: &str) -> String {
    match key.strip_prefix(RULE_PREFIX) {
        Some(hash) => format!("{RULE_PREFIX}{}", hash.get(..SHORT_HASH).unwrap_or(hash)),
        None => key.to_owned(),
    }
}

pub fn resolve(home: &Path, text: &str) -> Result<String> {
    let text = text.trim();
    if text.starts_with("allow:") {
        return find(home, text).map(|_| text.to_owned());
    }
    let (rules, lessons_too, needle) = if let Some(rest) = text.strip_prefix(RULE_PREFIX) {
        (true, false, rest)
    } else if let Some(rest) = text.strip_prefix(LESSON_PREFIX) {
        (false, true, rest)
    } else {
        (true, true, text)
    };
    let mut hits = Vec::new();
    if needle.len() >= MIN_ID && needle.chars().all(|c| c.is_ascii_alphanumeric()) {
        if rules {
            let lower = needle.to_ascii_lowercase();
            hits.extend(
                machine_rules(home)
                    .iter()
                    .filter(|r| guard::content_key(r).starts_with(&lower))
                    .map(rule_key),
            );
        }
        if lessons_too {
            let upper = needle.to_ascii_uppercase();
            hits.extend(
                lessons::kept_rules(home, None)
                    .into_iter()
                    .filter(|r| r.machine && r.id.to_string().starts_with(&upper))
                    .map(|r| lesson_key(r.id)),
            );
        }
    }
    hits.sort();
    hits.dedup();
    match hits.len() {
        1 => Ok(hits.remove(0)),
        0 => Err(Error::Refused(format!(
            "no rule in machine.toml and no kept lesson has the id {text}; cyber fleet rules pending lists the rules waiting for an answer, and cyber lessons --all the lessons"
        ))),
        _ => Err(Error::Refused(format!(
            "{text} matches more than one rule or lesson; give more of the id (cyber fleet rules pending shows them)"
        ))),
    }
}

pub fn record_undecided(home: &Path, key: &str, kept_at: OffsetDateTime) -> Result<()> {
    let Some(mut marks) = Marks::load(home)? else {
        return Ok(());
    };
    if marks.marks.contains_key(key) {
        return Ok(());
    }
    marks.marks.insert(
        key.to_owned(),
        Mark {
            rule_id: mint(),
            answer: Answer::Undecided,
            kept_at: stamp(kept_at)?,
            version: 1,
            bundled: None,
        },
    );
    marks.save(home)
}

pub fn machine_rules(home: &Path) -> Vec<guard::Rule> {
    guard::candidate(home, None)
        .0
        .rules
        .into_iter()
        .filter(|r| r.layer == "machine")
        .collect()
}

pub fn kept_lesson(home: &Path, id: &str) -> Option<lessons::Rule> {
    lessons::kept_rules(home, None)
        .into_iter()
        .find(|r| r.machine && r.id.to_string() == id)
}

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Rule(guard::Rule),
    Lesson(lessons::Rule),
}

impl Target {
    pub fn label(&self) -> String {
        match self {
            Target::Rule(rule) => rule.label(),
            Target::Lesson(lesson) => {
                let line: String = lesson.text.chars().take(60).collect();
                format!("lesson {}: {line}", lesson.id)
            }
        }
    }

    pub fn refusal(&self) -> Option<String> {
        match self {
            Target::Rule(rule) => rule_refusal(rule),
            Target::Lesson(lesson) => lesson_refusal(&lesson.text),
        }
    }
}

pub fn find(home: &Path, key: &str) -> Result<Target> {
    if let Some(hash) = key.strip_prefix(RULE_PREFIX) {
        return machine_rules(home)
            .into_iter()
            .find(|r| guard::content_key(r) == hash)
            .map(Target::Rule)
            .ok_or_else(|| Error::Refused(format!("no rule in machine.toml has the key {key}")));
    }
    if let Some(id) = key.strip_prefix(LESSON_PREFIX) {
        return kept_lesson(home, id).map(Target::Lesson).ok_or_else(|| {
            Error::Refused(format!("no machine-wide kept lesson has the key {key}"))
        });
    }
    if key.starts_with("allow:") {
        return Err(Error::Refused(
            "an [allow] entry stays on this machine: it widens what runs, and a fleet never takes one"
                .to_owned(),
        ));
    }
    Err(Error::Refused(format!(
        "{key} is not a rule or lesson key (rule:<hash> or lesson:<id>)"
    )))
}

fn leaks(text: &str) -> bool {
    !redact::redact_counted(text).1.is_empty()
}

pub fn lesson_refusal(text: &str) -> Option<String> {
    if leaks(text) {
        return Some(
            "its text matches a redaction pattern (a key, token or personal data); edit it first"
                .to_owned(),
        );
    }
    Text::<1, 2000>::try_from(text.to_owned())
        .err()
        .map(|e| format!("its text does not fit a fleet lesson: {e}"))
}

pub fn rule_refusal(rule: &guard::Rule) -> Option<String> {
    let probe = Measured {
        calls: Count::new(0).expect("zero is a count"),
        share: 0.0,
        days: guard::DAYS,
    };
    rule_body(rule, mint(), rule.action, probe).err()
}

pub(super) fn rule_body(
    rule: &guard::Rule,
    rule_id: Ulid,
    action: guard::Action,
    measured: Measured,
) -> std::result::Result<RuleBody, String> {
    if rule.layer != "machine" {
        return Err("only a rule in machine.toml can go to a fleet".to_owned());
    }
    if rule.kind.is_some() {
        return Err(
            "it matches a built-in kind; a fleet rule matches a command or a pattern".to_owned(),
        );
    }
    if rule.path.is_some() {
        return Err(
            "it matches a file path, which names a place on this machine; a fleet rule matches a command or a pattern"
                .to_owned(),
        );
    }
    if let Some(folder) = rule
        .repo
        .iter()
        .flatten()
        .find(|r| r.starts_with(['/', '~']))
    {
        return Err(format!(
            "its repo names a folder ({folder}); a fleet rule names a repository by its remote, such as github.com/org/name"
        ));
    }
    let reason = rule
        .reason
        .clone()
        .filter(|r| !r.trim().is_empty())
        .ok_or_else(|| {
            "it has no reason; a fleet rule needs one (up to 120 characters)".to_owned()
        })?;
    let mut said = vec![reason.clone()];
    said.extend(rule.pattern.clone());
    said.extend(rule.command.iter().flatten().cloned());
    said.extend(rule.args.clone());
    said.extend(rule.unless.clone());
    said.extend(rule.repo.iter().flatten().cloned());
    if said.iter().any(|t| leaks(t)) {
        return Err(
            "its text matches a redaction pattern (a key, token or personal data); edit it first"
                .to_owned(),
        );
    }
    let field = |name: &str, e: crate::org::ContractError| {
        format!("its {name} does not fit a fleet rule: {e}")
    };
    let pattern = rule
        .pattern
        .clone()
        .map(Text::<1, 2000>::try_from)
        .transpose()
        .map_err(|e| field("match", e))?;
    let command = rule
        .command
        .clone()
        .map(|names| {
            names
                .into_iter()
                .map(Text::<1, 100>::try_from)
                .collect::<std::result::Result<Vec<_>, _>>()
        })
        .transpose()
        .map_err(|e| field("command", e))?;
    let args = rule
        .args
        .clone()
        .map(Text::<1, 500>::try_from)
        .transpose()
        .map_err(|e| field("args", e))?;
    let unless = rule
        .unless
        .clone()
        .map(Text::<1, 500>::try_from)
        .transpose()
        .map_err(|e| field("unless", e))?;
    let repo = rule
        .repo
        .clone()
        .map(|entries| {
            entries
                .into_iter()
                .map(Repo::try_from)
                .collect::<std::result::Result<Vec<_>, _>>()
        })
        .transpose()
        .map_err(|e| format!("its repo is not a remote address (github.com/org/name): {e}"))?;
    let body = RuleBody {
        rule_id,
        action,
        pattern,
        command,
        args,
        unless,
        repo,
        reason: Text::<1, MAX_REASON>::try_from(reason)
            .map_err(|e| format!("its reason is too long for a fleet rule: {e}"))?,
        measured,
    };
    body.check().map_err(|e| e.to_string())?;
    Ok(body)
}

pub(super) fn lesson_body(id: Ulid, text: &str) -> std::result::Result<LessonBody, String> {
    if let Some(why) = lesson_refusal(text) {
        return Err(why);
    }
    Ok(LessonBody {
        lesson_id: id,
        text: Text::<1, 2000>::try_from(text.to_owned()).map_err(|e| e.to_string())?,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct MarkOutcome {
    pub content_key: String,
    pub label: String,
    pub answer: Answer,
    pub fleet_id: Ulid,
    pub minted_fleet: bool,
    pub log_error: Option<String>,
}

pub fn mark(home: &Path, confirmed: &PersonConfirmed, now: OffsetDateTime) -> Result<MarkOutcome> {
    let Action::FleetMark {
        content_key,
        answer,
    } = confirmed.action()
    else {
        return Err(Error::Refused("that is not a fleet mark".to_owned()));
    };
    let answer = Answer::from(*answer);
    let target = find(home, content_key)?;
    if answer == Answer::Fleet {
        if let Some(why) = target.refusal() {
            return Err(Error::Refused(format!(
                "{} cannot go to the fleet: {why}",
                target.label()
            )));
        }
    }
    let existing = Marks::load(home)?;
    let minted_fleet = existing.is_none();
    let mut marks = existing.unwrap_or_else(Marks::minted);
    let before = marks.marks.get(content_key).map(|m| m.answer);
    match marks.marks.get_mut(content_key) {
        Some(mark) => mark.answer = answer,
        None => {
            marks.marks.insert(
                content_key.clone(),
                Mark {
                    rule_id: mint(),
                    answer,
                    kept_at: stamp(now)?,
                    version: 1,
                    bundled: None,
                },
            );
        }
    }
    marks.save(home)?;
    let log_error = person_log::append(
        home,
        now,
        confirmed.via(),
        &Entry::FleetMark {
            key: content_key.clone(),
            before: before.map(|a| a.as_str().to_owned()),
            after: answer.as_str().to_owned(),
        },
    )
    .err()
    .map(|e| e.to_string());
    Ok(MarkOutcome {
        content_key: content_key.clone(),
        label: target.label(),
        answer,
        fleet_id: marks.fleet_id,
        minted_fleet,
        log_error,
    })
}
