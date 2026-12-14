use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs::File;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use time::OffsetDateTime;

use super::events::{Confirmed, Count, End, Event, Tally};
use super::listing::Listing;
use super::scratch::{self, Committed};
use crate::adapters::{self, Adapter};
use crate::config::Config;
use crate::error::{Error, Result};
use crate::index::Index;
use crate::ingest::{self, Found, Sink};
use crate::lessons::detect;
use crate::{rollup, session_meta};

const RECENT_DAYS: i64 = 30;

#[derive(Default)]
struct Seen {
    removed: BTreeMap<String, u64>,
    repositories: BTreeSet<String>,
}

enum Control {
    Confirm(Vec<PathBuf>),
    Abandon,
}

#[derive(Clone, Default)]
pub struct Handle {
    shared: Arc<Mutex<Option<Control>>>,
}

impl Handle {
    pub fn new() -> Handle {
        Handle::default()
    }

    pub fn confirm(&self, included: Vec<PathBuf>) {
        self.set(Control::Confirm(included));
    }

    pub fn abandon(&self) {
        self.set(Control::Abandon);
    }

    fn set(&self, control: Control) {
        let mut slot = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        if !matches!(*slot, Some(Control::Abandon)) {
            *slot = Some(control);
        }
    }

    fn take(&self) -> Option<Control> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Complete { committed: Option<Committed> },
    Abandoned,
}

pub struct Reader {
    cfg: Config,
    listing: Listing,
    adapters: Vec<Box<dyn Adapter>>,
    handle: Handle,
    _lock: File,
    sources: Vec<PathBuf>,
    protected: Vec<bool>,
    scratch: Vec<Option<Sink>>,
    direct: Option<(Sink, Vec<bool>)>,
    files: VecDeque<(usize, Found)>,
    total: u64,
    committed: Option<Committed>,
    wrote: bool,
}

impl Reader {
    pub fn start(cfg: &Config, listing: &Listing) -> Result<Reader> {
        let Some(lock) = ingest::lock(&cfg.home)? else {
            return Err(Error::Refused(
                "another read is running; wait for it to finish".to_owned(),
            ));
        };
        scratch::abandon(&cfg.home)?;
        let adapters = adapters::all();
        let mut sources = Vec::new();
        let mut protected = Vec::new();
        let mut sinks = Vec::new();
        let mut files: VecDeque<(usize, Found)> = VecDeque::new();
        for (at, dir) in listing.readable().enumerate() {
            sources.push(dir.path.clone());
            protected.push(dir.protected);
            if dir.protected {
                sinks.push(None);
                continue;
            }
            let part = scratch::part_dir(&cfg.home, &dir.path);
            let mut index = Index::open(&part, true)?;
            let found = scratch::discover_dir(cfg, &adapters, &dir.path, &mut index)?;
            sinks.push(Some(Sink::new(&cfg.home, index)?));
            files.extend(found.into_iter().map(|f| (at, f)));
        }
        files.make_contiguous().sort_by(newest_first);
        Ok(Reader {
            cfg: cfg.clone(),
            listing: listing.clone(),
            adapters,
            handle: Handle::new(),
            _lock: lock,
            sources,
            protected,
            scratch: sinks,
            direct: None,
            total: files.len() as u64,
            files,
            committed: None,
            wrote: false,
        })
    }

    pub fn handle(&self) -> Handle {
        self.handle.clone()
    }

    pub fn total(&self) -> u64 {
        self.total
    }

    pub fn run(mut self, on: &mut dyn FnMut(&Event)) -> Result<Outcome> {
        let since = OffsetDateTime::now_utc() - time::Duration::days(RECENT_DAYS);
        let mut tally = Tally::new(since);
        let mut files = std::mem::take(&mut self.files);
        let mut done = 0u64;
        let mut skipped = 0u64;
        let mut seen = Seen::default();
        loop {
            if self.control(&mut files, &mut skipped, &mut tally, &mut seen, on)? {
                return Ok(Outcome::Abandoned);
            }
            let Some((part, found)) = files.pop_front() else {
                break;
            };
            let (part, found) = (&part, &found);
            if let Some((_, keep)) = &self.direct {
                if !keep[*part] {
                    continue;
                }
            }
            if !tally.thirty_done() && found.modified.is_some_and(|m| m < since) {
                on(&tally.thirty_days());
            }
            let adapter = self.adapters[found.adapter].as_ref();
            let sink = match self.direct.as_mut() {
                Some((sink, _)) => sink,
                None => self.scratch[*part].as_mut().expect("the part is open"),
            };
            if let Some(id) = sink.file(adapter, found)? {
                for (kind, n) in sink.index().removed_in(&id)? {
                    *seen.removed.entry(kind).or_default() += n;
                }
                seen.repositories.extend(sink.index().repository_in(&id)?);
                let tool = adapter.tool();
                let origin = session_meta::origin(&id, tool.as_str(), &found.path);
                let eligible =
                    origin.parent.is_none() && !id.contains("-agent-") && !origin.automated;
                let items = if eligible {
                    detect::session_corrections(
                        sink.index(),
                        &id,
                        rollup::profile_of(tool.as_str(), &found.path),
                        origin.project(),
                    )?
                } else {
                    Vec::new()
                };
                if self.direct.is_some() && !self.wrote {
                    self.wrote = true;
                    ingest::mark_rollup_pending(&self.cfg.home.join(ingest::ROLLUP_PENDING));
                }
                for event in tally.session(*part, &id, tool.as_str(), items) {
                    on(&event);
                }
            }
            done += 1;
            if files.is_empty() {
                seen = self.seen_now()?;
            }
            on(&Event::Count(Count {
                files_done: done,
                files_total: self.total - skipped,
                sessions: tally.sessions,
                corrections: tally.corrections,
                by_agent: tally.by_agent(),
                removed: seen.removed.clone(),
                repositories: seen.repositories.len() as u64,
                reached: found.modified,
            }));
        }
        if !tally.thirty_done() {
            on(&tally.thirty_days());
        }
        match self.direct.take() {
            Some((sink, _)) => drop(sink.into_index()),
            None => {
                for sink in self.scratch.drain(..).flatten() {
                    sink.into_index().finish()?;
                }
            }
        }
        on(&Event::End(End {
            files_done: done,
            sessions: tally.sessions,
            corrections: tally.corrections,
            committed: self.committed.is_some(),
        }));
        Ok(Outcome::Complete {
            committed: self.committed.take(),
        })
    }

    fn control(
        &mut self,
        files: &mut VecDeque<(usize, Found)>,
        skipped: &mut u64,
        tally: &mut Tally,
        seen: &mut Seen,
        on: &mut dyn FnMut(&Event),
    ) -> Result<bool> {
        match self.handle.take() {
            None => Ok(false),
            Some(Control::Abandon) => {
                self.scratch.clear();
                self.direct = None;
                scratch::abandon(&self.cfg.home)?;
                Ok(true)
            }
            Some(Control::Confirm(included)) => {
                if self.direct.is_some() || self.committed.is_some() {
                    return Ok(false);
                }
                for sink in self.scratch.drain(..).flatten() {
                    sink.into_index().finish()?;
                }
                let mut index = Index::open(&self.cfg.home, true)?;
                let done = scratch::commit_into(&self.cfg, &self.listing, &included, &mut index)?;
                let keep: Vec<bool> = self.sources.iter().map(|s| included.contains(s)).collect();
                *skipped += files.iter().filter(|(part, _)| !keep[*part]).count() as u64;
                let mut late = 0;
                for (at, source) in self.sources.iter().enumerate() {
                    if self.protected[at] && keep[at] {
                        let found =
                            scratch::discover_dir(&self.cfg, &self.adapters, source, &mut index)?;
                        late += found.len() as u64;
                        for f in &found {
                            tally.reopen_for(f.modified);
                        }
                        files.extend(found.into_iter().map(|f| (at, f)));
                    }
                }
                if late > 0 {
                    files.make_contiguous().sort_by(newest_first);
                    self.total += late;
                }
                let revised = tally.settle(&keep);
                on(&Event::Confirmed(Confirmed {
                    excluded: done.excluded.clone(),
                    sessions: tally.sessions,
                    corrections: tally.corrections,
                }));
                for event in &revised {
                    on(event);
                }
                self.direct = Some((Sink::new(&self.cfg.home, index)?, keep));
                self.committed = Some(done);
                *seen = self.seen_now()?;
                Ok(false)
            }
        }
    }

    fn seen_now(&self) -> Result<Seen> {
        match &self.direct {
            Some((sink, _)) => Ok(Seen {
                removed: sink.index().removed_by_kind()?,
                repositories: sink.index().repositories()?,
            }),
            None => {
                let mut all = Seen::default();
                for sink in self.scratch.iter().flatten() {
                    for (kind, n) in sink.index().removed_by_kind()? {
                        *all.removed.entry(kind).or_default() += n;
                    }
                    all.repositories.extend(sink.index().repositories()?);
                }
                Ok(all)
            }
        }
    }
}

fn newest_first(a: &(usize, Found), b: &(usize, Found)) -> std::cmp::Ordering {
    b.1.modified
        .cmp(&a.1.modified)
        .then_with(|| a.1.path.cmp(&b.1.path))
}
