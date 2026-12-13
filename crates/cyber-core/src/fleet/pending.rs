use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use time::OffsetDateTime;

use super::marks::{self, Answer, Marks, Target};
use crate::error::Result;
use crate::guard;
use crate::index::Index;
use crate::session_meta;

pub const WINDOW_DAYS: i64 = 30;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingRule {
    pub content_key: String,
    pub label: String,
    pub kept_at: OffsetDateTime,
    pub days_waited: u64,
    pub unattended_matches: Option<u64>,
}

pub fn pending(home: &Path, index: &Index) -> Result<Vec<PendingRule>> {
    pending_at(home, index, OffsetDateTime::now_utc())
}

pub fn pending_at(home: &Path, index: &Index, now: OffsetDateTime) -> Result<Vec<PendingRule>> {
    let Some(held) = Marks::load(home)? else {
        return Ok(Vec::new());
    };
    let mut waiting = Vec::new();
    for (key, mark) in &held.marks {
        if mark.answer == Answer::Undecided {
            if let Ok(target) = marks::find(home, key) {
                waiting.push((key.clone(), mark.kept_at.get(), target));
            }
        }
    }
    let mut context: Option<(HashMap<_, _>, HashMap<_, _>)> = None;
    let mut out = Vec::new();
    for (content_key, kept_at, target) in waiting {
        let unattended_matches = match &target {
            Target::Rule(rule) => {
                if context.is_none() {
                    context = Some((index.scopes()?, session_meta::origins(index)?));
                }
                let (scopes, origins) = context.as_ref().expect("the context was just built");
                let calls =
                    guard::replay_rule(home, index, scopes, rule, WINDOW_DAYS, &BTreeSet::new())?;
                let count = calls
                    .iter()
                    .filter(|c| c.in_scope && c.fired)
                    .filter(|c| {
                        origins
                            .get(&c.session)
                            .is_some_and(|o| o.automated || o.parent.is_some())
                    })
                    .count();
                Some(count as u64)
            }
            Target::Lesson(_) => None,
        };
        out.push(PendingRule {
            label: target.label(),
            days_waited: (now - kept_at).whole_days().max(0) as u64,
            content_key,
            kept_at,
            unattended_matches,
        });
    }
    out.sort_by(|a, b| {
        let matched = |p: &PendingRule| p.unattended_matches.is_some_and(|n| n > 0);
        matched(b)
            .cmp(&matched(a))
            .then(a.kept_at.cmp(&b.kept_at))
            .then(a.content_key.cmp(&b.content_key))
    });
    Ok(out)
}
