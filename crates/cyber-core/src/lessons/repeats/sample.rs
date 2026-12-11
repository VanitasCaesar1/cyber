use std::path::Path;

use serde::Serialize;
use time::{Date, Duration, OffsetDateTime};

use super::{group_repeats, root, window, Cause, Delivered};
use crate::config::CYBER_VERSION;
use crate::error::Result;
use crate::lessons::groups::{Group, Member, Source, Store};
use crate::lessons::Lesson;
use crate::util::{sha256, write_new};

pub const SAMPLE_FORMAT: &str = "cyber-repeats-sample-1";
pub const KEY_FORMAT: &str = "cyber-repeats-key-1";

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

const RECENT: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Header {
    pub format: &'static str,
    pub seed: u64,
    #[serde(with = "day::option")]
    pub window_start: Option<Date>,
    #[serde(with = "day::option")]
    pub window_end: Option<Date>,
    #[serde(with = "time::serde::rfc3339")]
    pub drawn_at: OffsetDateTime,
    pub cyber_version: &'static str,
    pub total_in_window: usize,
    pub n: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct This {
    pub quote: String,
    pub action: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    pub profile: Option<String>,
    pub project: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Earlier {
    pub quote: String,
    pub action: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    pub source: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Rule {
    pub lesson: String,
    pub title: String,
    pub text: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Item {
    pub number: usize,
    pub this: This,
    pub earlier: Vec<Earlier>,
    pub label: Option<String>,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SampleFile {
    #[serde(flatten)]
    pub header: Header,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyItem {
    pub number: usize,
    pub group: String,
    pub session: String,
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    pub cause: Cause,
    pub rule: Option<Rule>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyFile {
    #[serde(flatten)]
    pub header: Header,
    pub items: Vec<KeyItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drawn {
    pub sample: SampleFile,
    pub key: KeyFile,
}

fn order_key(seed: u64, group: &str, session: &str) -> [u8; 32] {
    let mut bytes = Vec::with_capacity(8 + group.len() + 1 + session.len());
    bytes.extend_from_slice(&seed.to_be_bytes());
    bytes.extend_from_slice(group.as_bytes());
    bytes.push(0);
    bytes.extend_from_slice(session.as_bytes());
    sha256(&bytes)
}

fn earlier_of(m: &Member) -> Earlier {
    Earlier {
        quote: m.quote.clone(),
        action: m.action.clone(),
        at: m.at,
        source: match m.source {
            Source::Correction => "correction",
            Source::Memory => "memory",
        },
    }
}

fn earlier(g: &Group, session: &str, this: OffsetDateTime) -> Vec<Earlier> {
    let mut before: Vec<&Member> = g
        .members
        .iter()
        .filter(|m| m.at < this)
        .filter(|m| m.session.as_deref().map(root) != Some(session))
        .collect();
    before.sort_by_key(|m| m.at);
    let from = before.len().saturating_sub(RECENT).max(1);
    before
        .first()
        .into_iter()
        .chain(before.iter().skip(from))
        .map(|m| earlier_of(m))
        .collect()
}

pub fn draw(
    store: &Store,
    lessons: &[Lesson],
    d: &Delivered,
    weeks: usize,
    now: OffsetDateTime,
    seed: u64,
    n: usize,
) -> Drawn {
    let (starts, _) = window(store, weeks, now);
    let window_start = starts.first().copied();
    let window_end = starts
        .last()
        .map(|s| *s + Duration::weeks(1) - Duration::days(1));
    let eligible = |t: OffsetDateTime| {
        starts
            .iter()
            .any(|s| t.date() >= *s && t.date() < *s + Duration::weeks(1))
    };
    let mut all: Vec<([u8; 32], &Group, super::Repeat)> = Vec::new();
    for g in &store.groups {
        for r in group_repeats(g, lessons, d)
            .into_iter()
            .filter(|r| eligible(r.at))
        {
            all.push((order_key(seed, &g.id.to_string(), &r.session), g, r));
        }
    }
    all.sort_by_key(|a| a.0);
    let total_in_window = all.len();
    all.truncate(n);
    let header = Header {
        format: SAMPLE_FORMAT,
        seed,
        window_start,
        window_end,
        drawn_at: now,
        cyber_version: CYBER_VERSION,
        total_in_window,
        n: all.len(),
    };
    let mut items = Vec::new();
    let mut key_items = Vec::new();
    for (k, (_, g, r)) in all.iter().enumerate() {
        let number = k + 1;
        let this = g
            .members
            .iter()
            .filter(|m| m.source == Source::Correction)
            .filter(|m| m.session.as_deref().map(root) == Some(r.session.as_str()))
            .min_by_key(|m| m.at)
            .expect("a repeat comes from a correction of its session");
        let rule = g
            .lesson
            .and_then(|id| lessons.iter().find(|l| l.id == id))
            .map(|l| Rule {
                lesson: l.id.to_string(),
                title: l.title.clone(),
                text: l.rule.clone(),
                status: l.status.as_str().to_owned(),
            });
        items.push(Item {
            number,
            this: This {
                quote: this.quote.clone(),
                action: this.action.clone(),
                at: this.at,
                profile: this.profile.clone(),
                project: this.project.clone(),
            },
            earlier: earlier(g, &r.session, this.at),
            label: None,
            note: String::new(),
        });
        key_items.push(KeyItem {
            number,
            group: g.id.to_string(),
            session: r.session.clone(),
            at: r.at,
            cause: r.cause,
            rule,
        });
    }
    Drawn {
        sample: SampleFile {
            header: header.clone(),
            items,
        },
        key: KeyFile {
            header: Header {
                format: KEY_FORMAT,
                ..header
            },
            items: key_items,
        },
    }
}

pub fn write_files(drawn: &Drawn, out: &Path, key: &Path) -> Result<()> {
    for p in [out, key] {
        if std::fs::symlink_metadata(p).is_ok() {
            return Err(crate::error::Error::Io(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                format!("{} already exists", p.display()),
            )));
        }
    }
    let mut sample = serde_json::to_vec_pretty(&drawn.sample)?;
    sample.push(b'\n');
    let mut keyed = serde_json::to_vec_pretty(&drawn.key)?;
    keyed.push(b'\n');
    write_new(out, &sample)?;
    write_new(key, &keyed).inspect_err(|_| {
        let _ = std::fs::remove_file(out);
    })
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use ulid::Ulid;

    use super::*;
    use crate::lessons::groups::Matched;

    fn at(day: i64) -> OffsetDateTime {
        OffsetDateTime::parse(
            "2026-11-02T10:00:00Z",
            &time::format_description::well_known::Rfc3339,
        )
        .unwrap()
            + Duration::days(day)
    }

    fn member(session: &str, day: i64, quote: &str) -> Member {
        Member {
            session: Some(session.to_owned()),
            ordinal: Some(1),
            at: at(day),
            profile: Some("work".into()),
            project: Some("app".into()),
            quote: quote.into(),
            action: Some("ran a tool".into()),
            terms: vec!["pnpm".into()],
            source: Source::Correction,
            memory: None,
            matched: Matched::New,
        }
    }

    fn store(groups: usize, sessions: usize) -> Store {
        let mut store = Store {
            covered_from: Some(OffsetDateTime::UNIX_EPOCH),
            ..Store::default()
        };
        for g in 1..=groups {
            store.groups.push(Group {
                id: Ulid::from(g as u128),
                reverses: None,
                lesson: None,
                members: (0..sessions)
                    .map(|s| {
                        member(
                            &format!("sess-{g}-{s}"),
                            s as i64,
                            &format!("quote {g} {s}"),
                        )
                    })
                    .collect(),
                created: at(0),
            });
        }
        store
    }

    fn drawn(store: &Store, lessons: &[Lesson], seed: u64, n: usize) -> Drawn {
        let log = BTreeMap::new();
        let none = |_: &str| None;
        let d = Delivered {
            log: &log,
            held: &log,
            text: &none,
        };
        draw(store, lessons, &d, 4, at(10), seed, n)
    }

    fn numbers_to_sessions(d: &Drawn) -> Vec<String> {
        d.key.items.iter().map(|k| k.session.clone()).collect()
    }

    #[test]
    fn the_same_seed_gives_the_same_order_and_another_seed_another() {
        let s = store(3, 5);
        let a = drawn(&s, &[], 7, 8);
        let b = drawn(&s, &[], 7, 8);
        assert_eq!(a, b);
        assert_eq!(a.sample.items.len(), 8);
        assert_eq!(a.sample.header.total_in_window, 12);
        let c = drawn(&s, &[], 8, 8);
        assert_ne!(numbers_to_sessions(&a), numbers_to_sessions(&c));
    }

    #[test]
    fn the_order_is_the_documented_key() {
        let s = store(2, 3);
        let a = drawn(&s, &[], 20261210, 100);
        let mut expected: Vec<(String, String)> = a
            .key
            .items
            .iter()
            .map(|k| (k.group.clone(), k.session.clone()))
            .collect();
        expected.sort_by_key(|(g, s)| {
            let mut bytes = 20261210u64.to_be_bytes().to_vec();
            bytes.extend_from_slice(g.as_bytes());
            bytes.push(0);
            bytes.extend_from_slice(s.as_bytes());
            sha256(&bytes)
        });
        let got: Vec<(String, String)> = a
            .key
            .items
            .iter()
            .map(|k| (k.group.clone(), k.session.clone()))
            .collect();
        assert_eq!(got, expected);
    }

    #[test]
    fn fewer_repeats_than_n_takes_all_of_them() {
        let s = store(2, 3);
        let a = drawn(&s, &[], 1, 100);
        assert_eq!(a.sample.items.len(), 4);
        assert_eq!(a.sample.header.n, 4);
        assert_eq!(a.sample.header.total_in_window, 4);
    }

    #[test]
    fn the_window_decides_which_repeats_are_eligible() {
        let s = store(1, 12);
        let a = drawn(&s, &[], 1, 100);
        assert!(a.key.items.iter().all(|k| k.at.date() >= at(-14).date()));
        let narrow = {
            let log = BTreeMap::new();
            let none = |_: &str| None;
            let d = Delivered {
                log: &log,
                held: &log,
                text: &none,
            };
            draw(&s, &[], &d, 1, at(10), 1, 100)
        };
        assert_eq!(narrow.sample.header.total_in_window, 5);
        assert_eq!(narrow.sample.header.window_start, Some(at(7).date()));
        assert_eq!(narrow.sample.header.window_end, Some(at(13).date()));
    }

    #[test]
    fn the_sample_holds_no_session_group_or_cause_and_the_key_maps_every_number() {
        let mut s = store(2, 4);
        let lesson_id = Ulid::from(99u128);
        s.groups[0].lesson = Some(lesson_id);
        let lesson: Lesson = serde_json::from_value(serde_json::json!({
            "id": lesson_id.to_string(), "kind": "correction", "key": "k", "title": "Use pnpm",
            "rule": "Use pnpm, never npm.", "target": null, "evidence": [],
            "seen": {"sessions": 2, "profiles": [], "first": "2026-11-01T00:00:00Z", "last": "2026-11-01T00:00:00Z"},
            "status": "pending", "created": "2026-11-01T00:00:00Z", "updated": "2026-11-01T00:00:00Z"
        }))
        .unwrap();
        let a = drawn(&s, &[lesson], 3, 100);
        let text = serde_json::to_string(&a.sample).unwrap();
        for g in &s.groups {
            assert!(!text.contains(&g.id.to_string()));
            for m in &g.members {
                assert!(!text.contains(m.session.as_deref().unwrap()));
            }
        }
        assert!(!text.contains(&lesson_id.to_string()));
        for cause in ["not-learned", "not-delivered", "delivered-ignored"] {
            assert!(!text.contains(cause));
        }
        assert!(!text.contains("\"cause\"") && !text.contains("\"session\""));
        assert!(!text.contains("Use pnpm, never npm.") && !text.contains("\"rule\""));
        let rule = a.key.items.iter().find_map(|k| k.rule.as_ref()).unwrap();
        assert_eq!(rule.lesson, lesson_id.to_string());
        assert_eq!(rule.text, "Use pnpm, never npm.");
        let numbers: Vec<usize> = a.key.items.iter().map(|k| k.number).collect();
        assert_eq!(numbers, (1..=6).collect::<Vec<_>>());
        assert_eq!(
            a.sample.items.iter().map(|i| i.number).collect::<Vec<_>>(),
            numbers
        );
        let sessions: BTreeSet<&str> = a.key.items.iter().map(|k| k.session.as_str()).collect();
        assert_eq!(sessions.len(), 6);
        assert_eq!(a.key.header.format, KEY_FORMAT);
        assert_eq!(a.sample.header.format, SAMPLE_FORMAT);
        let header = serde_json::to_value(&a.sample).unwrap();
        let start = a.sample.header.window_start.unwrap();
        assert_eq!(header["window_start"], start.to_string());
        assert!(a.sample.items.iter().all(|i| i.label.is_none()));
    }

    #[test]
    fn earlier_is_the_first_member_and_the_three_most_recent_oldest_first() {
        let mut s = store(1, 0);
        s.groups[0].members = (0..8)
            .map(|k| member(&format!("s{k}"), k, &format!("q{k}")))
            .collect();
        let mut mem = member("x", -1, "memory line");
        mem.session = None;
        mem.source = Source::Memory;
        s.groups[0].members.insert(0, mem);
        let a = drawn(&s, &[], 1, 100);
        let item = a
            .sample
            .items
            .iter()
            .find(|i| i.this.quote == "q7")
            .unwrap();
        let quotes: Vec<&str> = item.earlier.iter().map(|e| e.quote.as_str()).collect();
        assert_eq!(quotes, ["memory line", "q4", "q5", "q6"]);
        assert_eq!(item.earlier[0].source, "memory");
        assert_eq!(item.earlier[1].source, "correction");
        let item = a
            .sample
            .items
            .iter()
            .find(|i| i.this.quote == "q1")
            .unwrap();
        let quotes: Vec<&str> = item.earlier.iter().map(|e| e.quote.as_str()).collect();
        assert_eq!(quotes, ["memory line", "q0"]);
        let item = a
            .sample
            .items
            .iter()
            .find(|i| i.this.quote == "q0")
            .unwrap();
        assert_eq!(item.earlier.len(), 1);
    }

    #[test]
    fn an_agent_subsession_folds_into_its_root_and_is_not_earlier() {
        let mut s = store(1, 0);
        s.groups[0].members = vec![
            member("a", 0, "first"),
            member("b", 1, "second"),
            member("b-agent-9", 1, "second again"),
        ];
        let a = drawn(&s, &[], 1, 100);
        assert_eq!(a.sample.items.len(), 1);
        let item = &a.sample.items[0];
        assert_eq!(item.this.quote, "second");
        assert_eq!(item.earlier.len(), 1);
        assert_eq!(a.key.items[0].session, "b");
    }

    #[cfg(unix)]
    #[test]
    fn write_files_creates_both_0600_and_never_replaces() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("repeats.json");
        let key = dir.path().join("repeats.key.json");
        let a = drawn(&store(1, 3), &[], 1, 10);
        write_files(&a, &out, &key).unwrap();
        for p in [&out, &key] {
            assert_eq!(
                std::fs::metadata(p).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        assert!(write_files(&a, &out, &key).is_err());
        std::fs::remove_file(&key).unwrap();
        assert!(write_files(&a, &out, &key).is_err());
        assert!(!key.exists());
    }
}
