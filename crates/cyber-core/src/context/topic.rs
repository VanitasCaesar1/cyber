//! What a long session was given, and when its topic changes
//! (`docs/designs/remember.md`, "Topic change").
//!
//! `$CYBER_HOME/hook-state/<session>.json` holds, per session, the prompt
//! count, the key terms of the prompts since the last injection, and the
//! notes and rules already given. [`Topic::changed`] decides from the
//! prompt's terms alone, so a prompt that is not a new topic costs no notes
//! scan. What each hook run gave is in the hook log ([`crate::hook_log`]).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use ulid::Ulid;

use crate::error::{Error, Result};
use crate::hooks::GuardAgent;
use crate::util::write_atomic_relaxed;

/// The fewest key terms a prompt needs to be a new topic.
pub const MIN_TERMS: usize = 3;
/// A new topic shares less than this Jaccard index with the terms since
/// the last injection.
pub const MAX_OVERLAP: f64 = 0.2;
/// State files older than this many days are removed at a session start.
pub const KEEP_DAYS: i64 = 14;

/// One session's hook state.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Topic {
    pub prompts: usize,
    /// Prompts since the last injection (the first prompt's counts).
    pub since: usize,
    /// Key terms of the prompts since the last injection.
    pub terms: BTreeSet<String>,
    /// Notes already given, relative to the workspace.
    pub notes: Vec<PathBuf>,
    /// Rules already given.
    pub rules: Vec<Ulid>,
}

/// `$CYBER_HOME/hook-state/`.
pub fn dir(home: &Path) -> PathBuf {
    home.join("hook-state")
}

fn path(home: &Path, session: &str) -> PathBuf {
    // Session ids are `[A-Za-z0-9_-]`; anything else is replaced.
    let safe: String = session
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    dir(home).join(format!("{safe}.json"))
}

impl Topic {
    /// The session's state; `None` when the hooks never started it.
    pub fn load(home: &Path, session: &str) -> Option<Topic> {
        let bytes = fs::read(path(home, session)).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    pub fn save(&self, home: &Path, session: &str) -> Result<()> {
        let d = dir(home);
        fs::create_dir_all(&d).map_err(|e| Error::io_at(&d, e))?;
        write_atomic_relaxed(&path(home, session), &serde_json::to_vec(self)?)
    }

    /// Counts a prompt with `terms` and says whether it is a new topic:
    /// at least [`MIN_TERMS`] terms, at least `every` prompts since the
    /// last injection, and an overlap under [`MAX_OVERLAP`] with the terms
    /// since then. When it is not, its terms join those.
    pub fn changed(&mut self, terms: &[String], every: usize) -> bool {
        self.prompts += 1;
        self.since += 1;
        let set: BTreeSet<String> = terms.iter().cloned().collect();
        let shared = set.intersection(&self.terms).count();
        let union = set.union(&self.terms).count();
        let overlap = if union == 0 {
            1.0
        } else {
            shared as f64 / union as f64
        };
        let new = set.len() >= MIN_TERMS && self.since > every && overlap < MAX_OVERLAP;
        if new {
            self.since = 0;
            self.terms = set;
        } else {
            self.terms.extend(set);
        }
        new
    }
}

/// Removes state files not changed for [`KEEP_DAYS`] days, passing over
/// folders (`claims/`, which [`crate::hook_log::sweep`] cleans). Errors
/// are ignored: this runs inside a hook.
pub fn sweep(home: &Path, now: std::time::SystemTime) {
    let Ok(entries) = fs::read_dir(dir(home)) else {
        return;
    };
    let limit = std::time::Duration::from_secs(u64::try_from(KEEP_DAYS).unwrap_or(14) * 86_400);
    for e in entries.flatten() {
        if !e.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|age| age > limit);
        if old {
            let _ = fs::remove_file(e.path());
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Guard<'a> {
    pub installed: Option<(&'a Path, GuardAgent)>,
    pub folder: Option<&'a Path>,
}

impl Guard<'_> {
    pub fn held(&self, home: &Path, rules: &[crate::lessons::Rule]) -> BTreeSet<Ulid> {
        crate::lessons::route::held_by_guard(home, self.installed, self.folder, rules)
    }
}

/// What a later prompt on a new topic gets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Topical {
    pub text: String,
    pub rules: Vec<Ulid>,
    pub held: Vec<Ulid>,
    pub notes: Vec<PathBuf>,
}

/// A later prompt of `session`: when its topic is new ([`Topic::changed`]),
/// the kept rules that share its words and were not given yet (at most 3)
/// and the relevant notes not given yet, within `budget` bytes (the
/// workspace's, less what the prompt hook gives first, a chip).
/// `None` when the topic is the same, the session has no state, or there is
/// nothing new. The state is saved either way.
pub fn next(
    cfg: &crate::config::Config,
    ws: &crate::config::Workspace,
    session: &str,
    prompt: &str,
    budget: usize,
    guard: &Guard<'_>,
) -> Result<Option<Topical>> {
    let Some(mut state) = Topic::load(&cfg.home, session) else {
        return Ok(None);
    };
    let terms = crate::lessons::detect::key_terms(prompt);
    if !state.changed(&terms, cfg.remember.reinject_every()) {
        state.save(&cfg.home, session)?;
        return Ok(None);
    }
    let compiled = super::compile(
        ws,
        None,
        Some(prompt),
        None,
        None,
        budget,
        super::PartSelection::Optional,
    )?;
    let notes = super::new_relevant_lines(&compiled, &state.notes);
    let matching: Vec<crate::lessons::Rule> = crate::lessons::rules_view(&cfg.home, false)
        .rules(Some(ws))
        .into_iter()
        .filter(|r| !state.rules.contains(&r.id))
        .filter(|r| r.terms.iter().any(|t| terms.contains(t)))
        .collect();
    let held = guard.held(&cfg.home, &matching);
    let rules: Vec<crate::lessons::Rule> = matching
        .into_iter()
        .filter(|r| !held.contains(&r.id))
        .take(3)
        .collect();
    if notes.is_empty() && rules.is_empty() {
        state.save(&cfg.home, session)?;
        return Ok(None);
    }
    let mut text = String::from("For the new topic:");
    let mut given_rules = Vec::new();
    for r in &rules {
        let line = format!("\n- {}", r.text);
        if text.len() + line.len() < budget {
            text.push_str(&line);
            given_rules.push(r.id);
        }
    }
    let mut given_notes = Vec::new();
    if !notes.is_empty() && text.len() + 10 < budget {
        text.push_str("\nrelevant:");
        for (path, line) in notes {
            if text.len() + line.len() + 1 < budget {
                text.push('\n');
                text.push_str(&line);
                given_notes.push(path);
            }
        }
    }
    text.push('\n');
    state.rules.extend(given_rules.iter().copied());
    state.notes.extend(given_notes.iter().cloned());
    state.save(&cfg.home, session)?;
    Ok(Some(Topical {
        text,
        rules: given_rules,
        held: held.into_iter().collect(),
        notes: given_notes,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_owned()).collect()
    }

    #[test]
    fn a_new_topic_needs_enough_words_enough_prompts_and_little_overlap() {
        let mut s = Topic::default();
        s.changed(&t(&["deploy", "staging", "docker"]), 2);
        // Too soon after the last injection.
        assert!(!s.changed(&t(&["invoice", "pdf", "layout"]), 2));
        assert!(!s.changed(&t(&["fix"]), 2), "too few words");
        // Overlaps what was said since (the invoice words joined).
        assert!(!s.changed(&t(&["invoice", "pdf", "footer"]), 2));
        assert!(s.changed(&t(&["android", "build", "gradle"]), 2));
        assert_eq!(s.since, 0);
        assert_eq!(s.prompts, 5);
    }

    #[test]
    fn state_round_trips_and_old_state_is_swept() {
        let home = tempfile::tempdir().unwrap();
        let mut s = Topic::default();
        s.notes.push(PathBuf::from("notes/A.md"));
        s.save(home.path(), "codex-a/b").unwrap();
        assert_eq!(Topic::load(home.path(), "codex-a/b"), Some(s));
        assert!(dir(home.path()).join("codex-a_b.json").exists());
        sweep(
            home.path(),
            std::time::SystemTime::now() + std::time::Duration::from_secs(15 * 86_400),
        );
        assert_eq!(Topic::load(home.path(), "codex-a/b"), None);
    }
}
