use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::Serialize;
use serde_json::Value;
use time::OffsetDateTime;
use ulid::Ulid;

use super::state::{self, Step};
use crate::config::{Config, Workspace};
use crate::error::{Error, Result};
use crate::index::Index;
use crate::ingest;
use crate::lessons::detect::{self, Cluster};
use crate::lessons::draft::{self, BatchFailure, Draft, Reach};
use crate::lessons::route;
use crate::lessons::{self, groups, Candidate, Lesson, Scope, Status};
use crate::model;
use crate::notes::Notes;
use crate::rollup::{self, Rollup};
use crate::runners::{self, Role, Runner};

pub const MAX_GROUPS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Group {
    pub id: usize,
    pub quote: String,
    pub sessions: usize,
    #[serde(with = "time::serde::rfc3339")]
    pub last: OffsetDateTime,
    pub evidence: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Commands {
    pub draft: Vec<String>,
    pub review: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Estimate {
    pub groups: Vec<Group>,
    pub calls: usize,
    pub commands: Commands,
    pub unmatched: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Consent {
    calls: usize,
    commands: Commands,
}

impl Consent {
    pub fn to(estimate: &Estimate) -> Consent {
        Consent {
            calls: estimate.calls,
            commands: estimate.commands.clone(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Stop(Arc<AtomicBool>);

impl Stop {
    pub fn new() -> Stop {
        Stop::default()
    }

    pub fn stop(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_stopped(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Draft,
    Review,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Drafted {
    pub group: usize,
    pub title: String,
    pub rule: String,
    pub scope: Option<Scope>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Judged {
    pub group: usize,
    pub lesson: Ulid,
    pub confirmed: bool,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NoRule {
    pub group: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Failed {
    pub stage: Stage,
    pub group: Option<usize>,
    pub error: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DraftEnd {
    pub confirmed: usize,
    pub rejected: usize,
    pub no_rule: usize,
    pub waiting: usize,
    pub calls: usize,
    pub failed: bool,
    pub stopped: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    Drafted(Drafted),
    Verdict(Judged),
    NoRule(NoRule),
    Failed(Failed),
    End(DraftEnd),
}

fn commands_for(cfg: &Config) -> Commands {
    let plan = runners::plan(cfg).ok();
    let run = |role: Role, fallback: Vec<String>| {
        plan.as_ref()
            .and_then(|p| p.runner(role))
            .map(Runner::argv)
            .unwrap_or(fallback)
    };
    Commands {
        draft: run(Role::Lessons, cfg.model_command.clone()),
        review: run(
            Role::Review,
            cfg.reviewer_command_override
                .clone()
                .unwrap_or_else(|| cfg.model_command.clone()),
        ),
    }
}

pub struct Plan {
    cfg: Config,
    ws: Option<Workspace>,
    notes: Option<Notes>,
    store: groups::Store,
    chosen: Vec<(Ulid, Cluster, Reach)>,
    estimate: Estimate,
}

impl Plan {
    pub fn prepare(cfg: &Config, ws: Option<&Workspace>) -> Result<Plan> {
        let index = Index::open(&cfg.home, false)?;
        rollup::refresh_with(&cfg.home, ws, &index, None)?;
        ingest::clear_rollup_pending(&cfg.home.join(ingest::ROLLUP_PENDING));
        let rollup = Rollup::open(&cfg.home)?.ok_or(Error::MissingIndex)?;
        Plan::build(cfg, ws, &index, &rollup)
    }

    pub fn preview(cfg: &Config, ws: Option<&Workspace>) -> Result<Plan> {
        let index = Index::open_read_only(&cfg.home)?;
        let scratch = tempfile::tempdir().map_err(Error::Io)?;
        rollup::refresh_on_a_copy(&cfg.home, scratch.path(), ws, &index)?;
        let rollup = Rollup::open(scratch.path())?.ok_or(Error::MissingIndex)?;
        Plan::build(cfg, ws, &index, &rollup)
    }

    fn build(cfg: &Config, ws: Option<&Workspace>, index: &Index, rollup: &Rollup) -> Result<Plan> {
        let now = OffsetDateTime::now_utc();
        let offset = crate::usage::local_offset_at(now);
        let since = now - time::Duration::days(lessons::CORRECTION_DAYS);
        let (_, items) = detect::corrections(index, rollup, since)?;
        let mut store = groups::Store::load(&cfg.home)?;
        let records = lessons::list(&cfg.home)?;
        let titles = |g: &groups::Group| {
            g.lesson
                .and_then(|id| records.iter().find(|l| l.id == id))
                .filter(|l| !l.title.is_empty())
                .map(|l| l.title.clone())
        };
        let placed = groups::place(&mut store, items, groups::Calls::None, &titles, now);
        let outdated: BTreeSet<Ulid> = store.groups.iter().filter_map(|g| g.reverses).collect();
        let mut chosen: Vec<(Ulid, Cluster)> = Vec::new();
        for g in &store.groups {
            if outdated.contains(&g.id) {
                continue;
            }
            let Some(mut cluster) = g.cluster(offset) else {
                continue;
            };
            if cluster.last < since {
                continue;
            }
            let lesson = g.lesson.and_then(|id| records.iter().find(|l| l.id == id));
            if !lessons::wants_draft(g, lesson, now) {
                continue;
            }
            cluster.reverses = lessons::reversed(&store, &records, g).map(|(_, rule)| rule);
            chosen.push((g.id, cluster));
        }
        chosen.sort_by(|a, b| {
            b.1.sessions
                .len()
                .cmp(&a.1.sessions.len())
                .then_with(|| b.1.last.cmp(&a.1.last))
                .then_with(|| a.0.cmp(&b.0))
        });
        chosen.truncate(MAX_GROUPS);
        let places = route::Places::new(index, crate::scope::single(ws.map(|w| w.root.as_path())))?;
        let serving_at = |root: &Path| ws.filter(|w| w.root == root).map(|_| 0);
        let chosen: Vec<(Ulid, Cluster, Reach)> = chosen
            .into_iter()
            .map(|(gid, cluster)| {
                let reach = lessons::reach_of(&places, &serving_at, &cluster);
                (gid, cluster, reach)
            })
            .collect();
        let notes = match ws {
            Some(ws) => Some(Notes::scan(&ws.notes_root())?),
            None => None,
        };
        let place = ws.zip(notes.as_ref());
        let estimate = Estimate {
            groups: chosen
                .iter()
                .enumerate()
                .map(|(id, (_, c, _))| Group {
                    id,
                    quote: c
                        .evidence
                        .last()
                        .map(|e| e.quote.clone())
                        .unwrap_or_default(),
                    sessions: c.sessions.len(),
                    last: c.last,
                    evidence: draft::item(id + 1, c, &draft::offered_for(place, c)),
                })
                .collect(),
            calls: if chosen.is_empty() {
                0
            } else {
                1 + chosen.len()
            },
            commands: commands_for(cfg),
            unmatched: placed.left,
        };
        Ok(Plan {
            cfg: cfg.clone(),
            ws: ws.cloned(),
            notes,
            store,
            chosen,
            estimate,
        })
    }

    pub fn estimate(&self) -> &Estimate {
        &self.estimate
    }

    pub fn start(self, consent: Consent) -> Result<Drafting> {
        if consent != Consent::to(&self.estimate) {
            return Err(Error::Refused(
                "the consent was given for a different estimate; show the estimate again"
                    .to_owned(),
            ));
        }
        state::reach(&self.cfg.home, Step::Draft)?;
        let records = lessons::list(&self.cfg.home)?;
        Ok(Drafting {
            cfg: self.cfg,
            ws: self.ws,
            notes: self.notes,
            store: self.store,
            records,
            slots: self
                .chosen
                .into_iter()
                .map(|(gid, cluster, reach)| Slot {
                    gid,
                    cluster,
                    reach,
                    state: Pending::Waiting,
                })
                .collect(),
            stop: Stop::new(),
            calls: 0,
            counts: Counts::default(),
        })
    }
}

enum Pending {
    Waiting,
    Drafted {
        draft: Draft,
        offered: Vec<Candidate>,
    },
    Done,
}

struct Slot {
    gid: Ulid,
    cluster: Cluster,
    reach: Reach,
    state: Pending,
}

#[derive(Default)]
struct Counts {
    confirmed: usize,
    rejected: usize,
    no_rule: usize,
}

pub struct Drafting {
    cfg: Config,
    ws: Option<Workspace>,
    notes: Option<Notes>,
    store: groups::Store,
    records: Vec<Lesson>,
    slots: Vec<Slot>,
    stop: Stop,
    calls: usize,
    counts: Counts,
}

impl Drafting {
    pub fn stop_handle(&self) -> Stop {
        self.stop.clone()
    }

    pub fn run(&mut self, on: &mut dyn FnMut(&Event)) -> Result<DraftEnd> {
        let failed = self.work(on)?;
        let stopped = self.stop.is_stopped();
        let end = DraftEnd {
            confirmed: self.counts.confirmed,
            rejected: self.counts.rejected,
            no_rule: self.counts.no_rule,
            waiting: self
                .slots
                .iter()
                .filter(|s| !matches!(s.state, Pending::Done))
                .count(),
            calls: self.calls,
            failed,
            stopped,
        };
        if !failed {
            state::reach(&self.cfg.home, Step::Keep)?;
        }
        on(&Event::End(end.clone()));
        Ok(end)
    }

    fn work(&mut self, on: &mut dyn FnMut(&Event)) -> Result<bool> {
        let all_waiting: Vec<usize> = (0..self.slots.len())
            .filter(|i| matches!(self.slots[*i].state, Pending::Waiting))
            .collect();
        for with_notes in [true, false] {
            let waiting: Vec<usize> = all_waiting
                .iter()
                .copied()
                .filter(|i| self.slots[*i].reach.serving.is_some() == with_notes)
                .collect();
            if waiting.is_empty() || self.stop.is_stopped() {
                continue;
            }
            let refs: Vec<&Cluster> = waiting.iter().map(|i| &self.slots[*i].cluster).collect();
            let place = if with_notes {
                self.ws.as_ref().zip(self.notes.as_ref())
            } else {
                None
            };
            let mode = if with_notes {
                draft::Mode::Notes
            } else {
                draft::Mode::Open
            };
            self.calls += 1;
            let result = model::with_stop(&self.stop.0, || {
                draft::draft_batch_in(&self.cfg, place, mode, &refs)
            });
            let batch = match result {
                Ok(batch) => batch,
                Err(failure) => {
                    if self.stop.is_stopped() {
                        return Ok(false);
                    }
                    let error = match failure {
                        BatchFailure::Call(err) => err.to_string(),
                        BatchFailure::Reply(why) => format!("the reply was not usable: {why}"),
                    };
                    on(&Event::Failed(Failed {
                        stage: Stage::Draft,
                        group: None,
                        error,
                    }));
                    return Ok(true);
                }
            };
            for (k, at) in waiting.iter().enumerate() {
                match &batch.drafts[k] {
                    Some(
                        drafted @ Draft::Yes {
                            title, rule, scope, ..
                        },
                    ) => {
                        on(&Event::Drafted(Drafted {
                            group: *at,
                            title: title.clone(),
                            rule: rule.clone(),
                            scope: draft::decide(
                                scope.as_ref(),
                                with_notes,
                                &self.slots[*at].reach,
                            )
                            .scope,
                        }));
                        self.slots[*at].state = Pending::Drafted {
                            draft: drafted.clone(),
                            offered: batch.offered[k].clone(),
                        };
                    }
                    declined => {
                        if declined.is_some() {
                            self.settle(*at, draft::Outcome::Declined)?;
                        }
                        self.counts.no_rule += 1;
                        self.slots[*at].state = Pending::Done;
                        on(&Event::NoRule(NoRule { group: *at }));
                    }
                }
            }
        }
        for at in 0..self.slots.len() {
            if self.stop.is_stopped() {
                return Ok(false);
            }
            let Pending::Drafted { draft, offered } = &self.slots[at].state else {
                continue;
            };
            self.calls += 1;
            let result = model::with_stop(&self.stop.0, || {
                draft::review_draft(
                    &self.cfg,
                    self.ws
                        .as_ref()
                        .filter(|_| self.slots[at].reach.serving.is_some()),
                    &self.slots[at].reach,
                    &self.slots[at].cluster,
                    offered,
                    draft,
                )
            });
            match result {
                Ok(outcome) => {
                    let lesson = self.settle(at, outcome)?;
                    let confirmed = lesson.status == Status::Pending;
                    if confirmed {
                        self.counts.confirmed += 1;
                    } else {
                        self.counts.rejected += 1;
                    }
                    self.slots[at].state = Pending::Done;
                    on(&Event::Verdict(Judged {
                        group: at,
                        lesson: lesson.id,
                        confirmed,
                        reason: lesson.review.map(|r| r.notes).unwrap_or_default(),
                    }));
                }
                Err(err) => {
                    if self.stop.is_stopped() {
                        return Ok(false);
                    }
                    on(&Event::Failed(Failed {
                        stage: Stage::Review,
                        group: Some(at),
                        error: err.to_string(),
                    }));
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    fn settle(&mut self, at: usize, outcome: draft::Outcome) -> Result<Lesson> {
        let index = Index::open(&self.cfg.home, false)?;
        let slot = &self.slots[at];
        let lesson = lessons::settle(
            &self.cfg,
            &index,
            &mut self.store,
            &mut self.records,
            Some(slot.gid),
            &slot.cluster,
            outcome,
            OffsetDateTime::now_utc(),
            true,
        )?;
        self.store.save(&self.cfg.home)?;
        Ok(lesson)
    }
}
