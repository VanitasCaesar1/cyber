use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;

use serde::Serialize;
use time::{OffsetDateTime, UtcOffset};

use crate::lessons::detect::{cluster_by_terms, same_correction_copied, same_terms, Cluster, Item};
use crate::lessons::Evidence;

pub const TOP: usize = 3;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    Count(Count),
    Confirmed(Confirmed),
    Repeated(Repeated),
    ThirtyDays(ThirtyDays),
    End(End),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Count {
    pub files_done: u64,
    pub files_total: u64,
    pub sessions: u64,
    pub corrections: u64,
    pub by_agent: BTreeMap<String, u64>,
    pub removed: BTreeMap<String, u64>,
    pub repositories: u64,
    #[serde(with = "time::serde::rfc3339::option")]
    pub reached: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Confirmed {
    pub excluded: Vec<PathBuf>,
    pub sessions: u64,
    pub corrections: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Repeated {
    pub id: usize,
    pub quote: String,
    pub count: usize,
    #[serde(with = "time::serde::rfc3339")]
    pub last: OffsetDateTime,
    pub agents: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ThirtyDays {
    pub corrections: usize,
    pub by_agent: BTreeMap<String, u64>,
    pub top: Vec<Repeated>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct End {
    pub files_done: u64,
    pub sessions: u64,
    pub corrections: u64,
    pub committed: bool,
}

struct Group {
    terms: BTreeSet<String>,
    count: usize,
    last: OffsetDateTime,
    quote: String,
    agents: BTreeSet<String>,
}

impl Group {
    fn repeated(&self, id: usize) -> Repeated {
        Repeated {
            id,
            quote: self.quote.clone(),
            count: self.count,
            last: self.last,
            agents: self.agents.iter().cloned().collect(),
        }
    }
}

struct Logged {
    part: usize,
    id: String,
    tool: String,
    found: Vec<Item>,
    after_thirty: bool,
}

pub(crate) struct Tally {
    since: OffsetDateTime,
    log: Option<Vec<Logged>>,
    seen: HashMap<String, Vec<Evidence>>,
    within: Vec<Item>,
    within_agents: BTreeMap<String, u64>,
    agents: BTreeMap<String, u64>,
    tools: HashMap<String, String>,
    groups: Vec<Group>,
    thirty: bool,
    pub(crate) sessions: u64,
    pub(crate) corrections: u64,
}

impl Tally {
    pub(crate) fn new(since: OffsetDateTime) -> Tally {
        Tally {
            since,
            log: Some(Vec::new()),
            seen: HashMap::new(),
            within: Vec::new(),
            within_agents: BTreeMap::new(),
            agents: BTreeMap::new(),
            tools: HashMap::new(),
            groups: Vec::new(),
            thirty: false,
            sessions: 0,
            corrections: 0,
        }
    }

    pub(crate) fn by_agent(&self) -> BTreeMap<String, u64> {
        self.agents.clone()
    }

    pub(crate) fn thirty_done(&self) -> bool {
        self.thirty
    }

    pub(crate) fn reopen_for(&mut self, modified: Option<OffsetDateTime>) {
        if modified.is_none_or(|m| m >= self.since) {
            self.thirty = false;
        }
    }

    pub(crate) fn session(
        &mut self,
        part: usize,
        id: &str,
        tool: &str,
        found: Vec<Item>,
    ) -> Vec<Event> {
        if let Some(log) = self.log.as_mut() {
            log.push(Logged {
                part,
                id: id.to_owned(),
                tool: tool.to_owned(),
                found: found.clone(),
                after_thirty: self.thirty,
            });
        }
        self.sessions += 1;
        self.tools.insert(id.to_owned(), tool.to_owned());
        let mut events = Vec::new();
        for (evidence, terms) in found {
            let earlier = self.seen.entry(evidence.quote.clone()).or_default();
            if earlier.iter().any(|e| same_correction_copied(e, &evidence)) {
                continue;
            }
            earlier.push(evidence.clone());
            self.corrections += 1;
            *self.agents.entry(tool.to_owned()).or_default() += 1;
            if self.thirty || evidence.at < self.since {
                continue;
            }
            if let Some(event) = self.group(&evidence, &terms, tool) {
                events.push(event);
            }
            *self.within_agents.entry(tool.to_owned()).or_default() += 1;
            self.within.push((evidence, terms));
        }
        events
    }

    pub(crate) fn settle(&mut self, keep: &[bool]) -> Vec<Event> {
        let Some(log) = self.log.take() else {
            return Vec::new();
        };
        let thirty_was_done = self.thirty;
        if keep.iter().all(|k| *k) {
            return if thirty_was_done {
                vec![self.thirty_days()]
            } else {
                Vec::new()
            };
        }
        let mut fresh = Tally::new(self.since);
        fresh.log = None;
        for entry in log.into_iter().filter(|e| keep[e.part]) {
            fresh.thirty = entry.after_thirty;
            fresh.session(entry.part, &entry.id, &entry.tool, entry.found);
        }
        let mut events: Vec<Event> = Vec::new();
        if thirty_was_done {
            events.push(fresh.thirty_days());
        } else {
            fresh.thirty = false;
            events.extend(
                fresh
                    .groups
                    .iter()
                    .enumerate()
                    .filter(|(_, g)| g.count >= 2)
                    .map(|(id, g)| Event::Repeated(g.repeated(id))),
            );
        }
        *self = fresh;
        events
    }

    fn group(&mut self, evidence: &Evidence, terms: &[String], tool: &str) -> Option<Event> {
        let set: BTreeSet<String> = terms.iter().cloned().collect();
        let at = self.groups.iter().position(|g| same_terms(&g.terms, &set));
        let id = match at {
            Some(id) => id,
            None => {
                self.groups.push(Group {
                    terms: BTreeSet::new(),
                    count: 0,
                    last: evidence.at,
                    quote: evidence.quote.clone(),
                    agents: BTreeSet::new(),
                });
                self.groups.len() - 1
            }
        };
        let group = &mut self.groups[id];
        group.terms.extend(set);
        group.count += 1;
        if evidence.at >= group.last {
            group.last = evidence.at;
            group.quote.clone_from(&evidence.quote);
        }
        group.agents.insert(tool.to_owned());
        (group.count >= 2).then(|| Event::Repeated(group.repeated(id)))
    }

    pub(crate) fn thirty_days(&mut self) -> Event {
        self.thirty = true;
        let clusters = cluster_by_terms(self.within.clone(), UtcOffset::UTC);
        let corrections = clusters.iter().map(|c| c.count).sum();
        let mut ranked: Vec<&Cluster> = clusters.iter().filter(|c| c.count >= 2).collect();
        ranked.sort_by(|a, b| {
            b.count
                .cmp(&a.count)
                .then_with(|| b.last.cmp(&a.last))
                .then_with(|| a.key.cmp(&b.key))
        });
        let top = ranked
            .into_iter()
            .take(TOP)
            .enumerate()
            .map(|(id, c)| Repeated {
                id,
                quote: c
                    .evidence
                    .first()
                    .map(|e| e.quote.clone())
                    .unwrap_or_default(),
                count: c.count,
                last: c.last,
                agents: c
                    .sessions
                    .iter()
                    .filter_map(|s| self.tools.get(s))
                    .cloned()
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect(),
            })
            .collect();
        self.groups.clear();
        Event::ThirtyDays(ThirtyDays {
            corrections,
            by_agent: self.within_agents.clone(),
            top,
        })
    }
}
