use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::Value;
use time::OffsetDateTime;

use super::marks::{self, Answer, Bundled, Marks, Target};
use super::records::{Author, AuthorKind, Body, FleetKind, LessonBody, Measured, Record, RuleBody};
use crate::config::CYBER_VERSION;
use crate::error::{Error, Result};
use crate::guard;
use crate::org::common::{Count, CyberVersion, Protocol, Time, Ulid, Version};
use crate::org::{ContractError, Shape};
use crate::util::write_atomic;

#[derive(Debug, Clone, PartialEq)]
pub struct BundleSummary {
    pub fleet_id: String,
    pub out: PathBuf,
    pub rules: usize,
    pub lessons: usize,
    pub at_warn: Vec<String>,
    pub skipped: Vec<(String, String)>,
    pub removed: Vec<String>,
}

enum Payload {
    Rule(RuleBody),
    Lesson(LessonBody),
}

impl Payload {
    fn kind(&self) -> FleetKind {
        match self {
            Payload::Rule(_) => FleetKind::Rule,
            Payload::Lesson(_) => FleetKind::Lesson,
        }
    }

    fn body(&self) -> Result<Value> {
        Ok(match self {
            Payload::Rule(body) => serde_json::to_value(body)?,
            Payload::Lesson(body) => serde_json::to_value(body)?,
        })
    }

    fn from_bundled(bundled: &Bundled) -> Result<Payload> {
        Ok(match bundled.kind {
            FleetKind::Lesson => Payload::Lesson(serde_json::from_value(bundled.body.clone())?),
            _ => Payload::Rule(serde_json::from_value(bundled.body.clone())?),
        })
    }
}

struct Output {
    key: String,
    rule_id: Ulid,
    payload: Payload,
    version: u64,
    deleted: bool,
}

struct Item {
    payload: Payload,
    hash_of: Value,
}

fn contract(e: ContractError) -> Error {
    Error::Refused(e.to_string())
}

fn count(n: u64) -> Result<Count> {
    Count::new(n).ok_or_else(|| Error::Refused(format!("{n} is not a count")))
}

fn digest(value: &Value) -> Result<String> {
    let bytes = serde_json::to_vec(value)?;
    Ok(crate::util::hex(&crate::util::sha256(&bytes)))
}

pub fn write(home: &Path, out: &Path) -> Result<BundleSummary> {
    write_at(home, out, OffsetDateTime::now_utc())
}

pub fn write_at(home: &Path, out: &Path, now: OffsetDateTime) -> Result<BundleSummary> {
    let Some(mut held) = Marks::load(home)? else {
        return Err(Error::Refused(
            "nothing is marked for a fleet yet: run cyber fleet mark first".to_owned(),
        ));
    };
    let rules: HashMap<String, guard::Rule> = marks::machine_rules(home)
        .into_iter()
        .map(|r| (guard::content_key(&r), r))
        .collect();
    let measured = guard::Measured::load(home);
    let mut summary = BundleSummary {
        fleet_id: held.fleet_id.as_str().to_owned(),
        out: out.to_path_buf(),
        rules: 0,
        lessons: 0,
        at_warn: Vec::new(),
        skipped: Vec::new(),
        removed: Vec::new(),
    };
    let mut live: HashMap<String, Item> = HashMap::new();
    for (key, mark) in &held.marks {
        if mark.answer != Answer::Fleet {
            continue;
        }
        let item = if let Some(hash) = key.strip_prefix(marks::RULE_PREFIX) {
            let Some(rule) = rules.get(hash) else {
                summary.skipped.push((
                    key.clone(),
                    "the rule is no longer in machine.toml".to_owned(),
                ));
                continue;
            };
            rule_item(mark.rule_id.clone(), rule, &measured, &mut summary)?
        } else if let Some(id) = key.strip_prefix(marks::LESSON_PREFIX) {
            let Some(lesson) = marks::kept_lesson(home, id) else {
                summary.skipped.push((
                    key.clone(),
                    "the lesson is no longer kept machine-wide".to_owned(),
                ));
                continue;
            };
            let label = Target::Lesson(lesson.clone()).label();
            match marks::lesson_body(mark.rule_id.clone(), &lesson.text) {
                Ok(body) => Some(Item {
                    hash_of: serde_json::to_value(&body)?,
                    payload: Payload::Lesson(body),
                }),
                Err(why) => {
                    summary.skipped.push((label, why));
                    None
                }
            }
        } else {
            summary
                .skipped
                .push((key.clone(), "not a rule or lesson key".to_owned()));
            None
        };
        if let Some(item) = item {
            live.insert(key.clone(), item);
        }
    }

    let mut outputs = Vec::new();
    let keys: Vec<String> = held.marks.keys().cloned().collect();
    for key in keys {
        let mark = held
            .marks
            .get_mut(&key)
            .expect("the key came from the marks");
        let rule_id = mark.rule_id.clone();
        match (live.remove(&key), mark.bundled.clone()) {
            (Some(item), prior) => {
                let hash = digest(&item.hash_of)?;
                if prior.is_some_and(|b| b.deleted || b.hash != hash) {
                    mark.version += 1;
                }
                mark.bundled = Some(Bundled {
                    kind: item.payload.kind(),
                    body: item.payload.body()?,
                    hash,
                    deleted: false,
                });
                outputs.push(Output {
                    key,
                    rule_id,
                    payload: item.payload,
                    version: mark.version,
                    deleted: false,
                });
            }
            (None, Some(mut bundled)) => {
                if !bundled.deleted {
                    mark.version += 1;
                    bundled.deleted = true;
                    mark.bundled = Some(bundled.clone());
                    summary.removed.push(key.clone());
                }
                outputs.push(Output {
                    key,
                    rule_id,
                    payload: Payload::from_bundled(&bundled)?,
                    version: mark.version,
                    deleted: true,
                });
            }
            (None, None) => {}
        }
    }
    outputs.sort_by(|a, b| {
        let rank = |o: &Output| matches!(o.payload, Payload::Lesson(_));
        rank(a).cmp(&rank(b)).then(a.key.cmp(&b.key))
    });
    let mut lines = Vec::new();
    for (n, output) in outputs.iter().enumerate() {
        let at = Stamp {
            seq: (n + 1) as u64,
            version: output.version,
            deleted: output.deleted,
            now,
        };
        match &output.payload {
            Payload::Rule(body) => {
                lines.push(line(
                    &held,
                    &output.rule_id,
                    FleetKind::Rule,
                    body.clone(),
                    &at,
                )?);
                if !output.deleted {
                    summary.rules += 1;
                }
            }
            Payload::Lesson(body) => {
                lines.push(line(
                    &held,
                    &output.rule_id,
                    FleetKind::Lesson,
                    body.clone(),
                    &at,
                )?);
                if !output.deleted {
                    summary.lessons += 1;
                }
            }
        }
    }
    held.save(home)?;
    let mut text = lines.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    write_atomic(out, text.as_bytes())?;
    Ok(summary)
}

fn rule_item(
    rule_id: Ulid,
    rule: &guard::Rule,
    measured: &guard::Measured,
    summary: &mut BundleSummary,
) -> Result<Option<Item>> {
    let label = rule.label();
    let m = measured.rules.get(&guard::measure_key(rule));
    let (calls, share, days) = m.map_or((0, 0.0, guard::DAYS), |m| (m.calls, m.share, m.days));
    if calls >= guard::MIN_CALLS && share > guard::BAR_WRITTEN {
        summary.skipped.push((
            label,
            format!(
                "it would have fired on {:.1}% of this machine's calls in {days} days, over the {:.0}% bar",
                share * 100.0,
                guard::BAR_WRITTEN * 100.0
            ),
        ));
        return Ok(None);
    }
    let held_at_warn = calls < guard::MIN_CALLS && rule.action != guard::Action::Warn;
    let action = if calls < guard::MIN_CALLS {
        guard::Action::Warn
    } else {
        rule.action
    };
    let share = if share.is_finite() {
        share.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let measured = Measured {
        calls: count(calls)?,
        share,
        days: days.clamp(1, 365),
    };
    let body = match marks::rule_body(rule, rule_id.clone(), action, measured) {
        Ok(body) => body,
        Err(why) => {
            summary.skipped.push((label, why));
            return Ok(None);
        }
    };
    if held_at_warn {
        summary.at_warn.push(label);
    }
    let mut hash_of = serde_json::to_value(&body)?;
    if let Some(object) = hash_of.as_object_mut() {
        object.remove("measured");
    }
    Ok(Some(Item {
        payload: Payload::Rule(body),
        hash_of,
    }))
}

struct Stamp {
    seq: u64,
    version: u64,
    deleted: bool,
    now: OffsetDateTime,
}

fn line<B: Body>(held: &Marks, id: &Ulid, kind: FleetKind, body: B, at: &Stamp) -> Result<String> {
    let record = Record {
        protocol: Protocol::default(),
        id: id.clone(),
        org_id: held.fleet_id.clone(),
        kind,
        seq: count(at.seq)?,
        version: count(at.version)?,
        base_version: if at.version > 1 {
            Some(count(at.version - 1)?)
        } else {
            None
        },
        written_at: Time::try_from(at.now).map_err(contract)?,
        cyber_version: CyberVersion::try_from(CYBER_VERSION.to_owned()).map_err(contract)?,
        min_cyber_version: Version::try_from(CYBER_VERSION.to_owned()).map_err(contract)?,
        author: Author {
            kind: AuthorKind::Person,
            id: held.author_id.clone(),
        },
        deleted: at.deleted,
        body,
    };
    record.check().map_err(contract)?;
    Ok(serde_json::to_string(&record)?)
}
