//! What Home shows, read from hippo's files through `hippo-core` and nothing else.
//!
//! [`load`] reads a home and returns a [`HomeData`], a plain value the screen draws. It
//! writes nothing: the configuration is read with [`Config::load_quiet_in`] (the loud one
//! tightens a home's permissions), the workspace with [`Workspace::load_optional_read_only`]
//! (the other records an accepted setting), the index with [`Index::open_read_only`], and
//! the hook log and the lessons are only listed. `tests/read_only.rs` checks it. The pieces that decide something (the status
//! sentence, the day cells, what needs the person) are plain functions of what was read, so
//! tests build the input by hand.
//!
//! Some things the design shows have no data yet, and are left out rather than made up:
//! the Backup chip and its Needs-you items (no backup exists), "Add a model to draft rules",
//! "Reverted", "Went stale" and "Retired" in This week (a lesson has no such state), a
//! repository's rule count, sessions today and agents seen (the report does not break them
//! down), and "Indexing" (no ingest lock is recorded).

use std::path::{Path, PathBuf};

use hippo_core::config::{self, Config, Workspace};
use hippo_core::coverage::{self, Absent, Coverage, Measure};
use hippo_core::error::Error;
use hippo_core::hook_log::{self, Event, Outcome};
use hippo_core::hooks::{AgentDirs, RowAgent, RowState};
use hippo_core::index::Index;
use hippo_core::lessons::{self, Keeper, Lesson, Status as LessonStatus};
use hippo_core::usage::local_offset_at;
use time::{Date, Duration, OffsetDateTime};

use crate::loadout::LoadoutData;
use crate::settings::SettingsData;
use crate::ui::coverage::Day;

/// The window the lead tile shows: the same 14 days `hippo doctor --coverage` reads.
pub const WINDOW_DAYS: i64 = 14;

/// "Not working" below this share of sessions, with at least [`NOT_WORKING_FROM`] eligible
/// ones (desktop.md, Home).
pub const NOT_WORKING_BELOW_PERCENT: usize = 90;
pub const NOT_WORKING_FROM: usize = 20;

/// The default nightly run time when the configuration does not say.
pub const DEFAULT_DREAM_AT: &str = "03:30";

/// The status sentence's state, in the design's order of precedence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Headline {
    EngineTooOld,
    Error,
    NotWorking,
    Working,
    /// A new install with nothing to learn from yet.
    Empty,
}

/// A command the person can run that fixes what the sentence or a card says. The app only
/// shows and copies it; it never runs it (the first stages are read-only).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fix {
    /// The button's label, as the design words it ("Install hook in work2").
    pub label: String,
    /// The command line, without a leading `hippo` only when it is the CLI's; always shown whole.
    pub command: String,
}

/// The status sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub headline: Headline,
    /// The first line: bright when working, muted when not.
    pub first: String,
    /// The second line.
    pub second: String,
    /// What the lead tile's button does, when there is a fix.
    pub fix: Option<Fix>,
}

/// One repository: a block on Home's map. A repository is identified by its name and key
/// (`coverage.rs` keeps two folders of one name apart by key).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repository {
    pub name: String,
    /// What keeps two repositories of one name apart: a remote, or the folder's path. None when
    /// the report gave none.
    pub key: Option<String>,
    /// Eligible sessions in the window.
    pub sessions: usize,
    /// Of those, how many got their memory.
    pub covered: usize,
}

/// What the person has to do. Shown in the design's order; the bell counts them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Need {
    pub key: &'static str,
    pub title: String,
    pub fix: Option<Fix>,
}

/// The six numbers of "This week" that exist today.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Week {
    pub kept_by_hippo: usize,
    pub kept_by_you: usize,
    pub dismissed: usize,
    pub waiting: usize,
}

/// The largest start block of the window against the budget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartBlock {
    pub bytes: usize,
    pub budget: usize,
}

/// How the Hooks chip reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Ok,
    Warn,
    Bad,
}

/// The Hooks chip: agents with a hook against agents found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hooks {
    pub with_hook: usize,
    pub found: usize,
    pub tone: Tone,
}

/// Everything Home draws.
#[derive(Clone, Debug, PartialEq)]
pub struct HomeData {
    pub status: Status,
    /// Fourteen days, oldest first; the last is today.
    pub days: Vec<Day>,
    pub today: usize,
    /// The report's one sentence, for the field's accessible name.
    pub field_name: String,
    /// The share of sessions that got their memory, floored, once enough sessions count.
    pub percent: Option<usize>,
    /// Eligible sessions in the window, and how many are from a day's count above 15.
    pub eligible: usize,
    pub covered: usize,
    /// Agents outside Goal 1's target with sessions in the window, as "Cursor 4".
    pub not_measured: Vec<String>,
    pub repositories: Vec<Repository>,
    pub agents_seen: usize,
    pub repositories_seen: usize,
    pub start_block: Option<StartBlock>,
    pub budget: usize,
    pub needs: Vec<Need>,
    pub week: Week,
    pub auto_keep: bool,
    pub hooks: Hooks,
    /// When the brake or the home has nothing to measure from, why.
    pub not_measured_why: Option<String>,
    pub dream_at: String,
    /// What Settings draws; read with the rest, so one background load serves both screens.
    pub settings: SettingsData,
    /// What the Loadout draws, read with the rest.
    pub loadout: LoadoutData,
}

impl HomeData {
    /// Whether the bell shows its dot: something needs the person.
    pub fn needs_you(&self) -> bool {
        !self.needs.is_empty()
    }
}

/// Reads `home` at `now`. `dirs` says where the agents keep their files (the process's
/// environment in the app, a scratch home in tests).
pub fn load(home: &Path, dirs: &AgentDirs, now: OffsetDateTime) -> HomeData {
    let format = config::home_format(home);
    let cfg = match Config::load_quiet_in(home) {
        Ok(cfg) => Ok(cfg),
        Err(Error::NotSetUp(_)) => Err(None),
        Err(e) => Err(Some(e.to_string())),
    };
    let setup = match &cfg {
        Ok(cfg) => cfg.clone(),
        // Nothing to read with: the defaults, so the screen can still say what it can.
        Err(_) => Config::defaults_in(home),
    };
    // Read-only: no format upgrade, no checkpoint, nothing written to the index.
    let index = Index::open_read_only(home);
    let index_error = match &index {
        Err(Error::MissingIndex) | Ok(_) => None,
        Err(e) => Some(format!("The index can't be opened: {e}")),
    };
    let measure = coverage::measure(
        &setup,
        index.as_ref().ok(),
        dirs,
        Duration::days(WINDOW_DAYS),
        now,
    );
    let (cov, absent) = match measure {
        Measure::Measured(c) => (c, None),
        Measure::NotMeasured { why, coverage } => (coverage, Some(why)),
    };
    // Read-only: `load_optional` would record a tightened security setting as accepted.
    let ws = Workspace::load_optional_read_only(&setup).ok().flatten();
    let budget = ws
        .as_ref()
        .map_or(hippo_core::DEFAULT_CONTEXT_BUDGET, |w| w.budget_bytes);
    let dream_failed = ws
        .as_ref()
        .and_then(|w| hippo_core::dream::report::newest(w).ok().flatten())
        .filter(|r| r.failed)
        .map(|r| {
            r.error
                .unwrap_or_else(|| "the last dreaming run failed".to_owned())
        });
    let runs = hook_log::read(
        home,
        now - Duration::days(WINDOW_DAYS),
        &[
            Event::Start,
            Event::RulesOnly,
            Event::Prompt,
            Event::Topic,
            Event::SessionEnd,
        ],
    );
    let lessons = lessons::list(home).unwrap_or_default();
    let settings = crate::settings::load(&cov, &setup, dirs, now);
    let mut data = Inputs {
        now,
        cov: &cov,
        absent,
        set_up: cfg.is_ok() || !matches!(cfg, Err(None)),
        config_error: cfg.as_ref().err().cloned().flatten(),
        index_error,
        dream_failed,
        engine_too_old: (format.format > config::HOME_FORMAT).then(|| format.engine.clone()),
        auto_keep: setup.remember.auto_keep,
        dream_at: if setup.dream_at.is_empty() {
            DEFAULT_DREAM_AT.to_owned()
        } else {
            setup.dream_at.clone()
        },
        budget,
        runs: &runs,
        lessons: &lessons,
    }
    .build();
    data.settings = settings;
    data.loadout = crate::loadout::load(home);
    data
}

/// What [`HomeData`] is made from, so a test can hand each part in.
pub struct Inputs<'a> {
    pub now: OffsetDateTime,
    pub cov: &'a Coverage,
    /// Why there is no report to measure from, when so.
    pub absent: Option<Absent>,
    /// The home has a `config.toml`.
    pub set_up: bool,
    /// The configuration is there and can't be read.
    pub config_error: Option<String>,
    pub index_error: Option<String>,
    /// The newest dreaming report says it failed: its error.
    pub dream_failed: Option<String>,
    /// `format.json` is newer than this engine: the engine it names.
    pub engine_too_old: Option<Option<String>>,
    pub auto_keep: bool,
    pub dream_at: String,
    pub budget: usize,
    pub runs: &'a [hook_log::HookRun],
    pub lessons: &'a [Lesson],
}

impl Inputs<'_> {
    pub fn build(self) -> HomeData {
        let today_date = local_date(self.now);
        let kept_days: Vec<Date> = self
            .lessons
            .iter()
            .filter_map(|l| l.kept.as_ref().map(|k| local_date(k.at)))
            .collect();
        let days = day_cells(self.cov, today_date, &kept_days);
        let hooks = hooks_chip(self.cov);
        let week = week(self.lessons, self.now);
        let needs = self.needs(&week);
        let status = self.status(&hooks);
        let not_measured = self
            .cov
            .outside_target
            .iter()
            .filter(|o| o.sessions > 0)
            .map(|o| format!("{} {}", agent_name(&o.agent), o.sessions))
            .collect();
        let agents_seen = self
            .cov
            .by_agent
            .iter()
            .filter(|a| a.rate.eligible > 0)
            .count()
            + self
                .cov
                .outside_target
                .iter()
                .filter(|o| o.sessions > 0)
                .count();
        let repositories: Vec<Repository> = self
            .cov
            .by_repository
            .iter()
            .filter(|r| r.rate.eligible > 0)
            .map(|r| Repository {
                name: r.name.clone(),
                key: r.key.clone(),
                sessions: r.rate.eligible,
                covered: r.rate.covered,
            })
            .collect();
        let field_name = field_name(self.cov);
        let biggest = self
            .runs
            .iter()
            .filter(|r| r.event == Event::Start && r.outcome == Outcome::Delivered && r.bytes > 0)
            .map(|r| r.bytes)
            .max();
        HomeData {
            status,
            today: days.len() - 1,
            days,
            field_name,
            percent: self.cov.share().percent().filter(|_| self.cov.measured()),
            eligible: self.cov.eligible,
            covered: self.cov.covered,
            not_measured,
            agents_seen,
            repositories_seen: repositories.len(),
            repositories,
            start_block: biggest.map(|bytes| StartBlock {
                bytes,
                budget: self.budget,
            }),
            budget: self.budget,
            needs,
            week,
            auto_keep: self.auto_keep,
            hooks,
            not_measured_why: self.absent.map(|a| a.text().to_owned()),
            dream_at: self.dream_at,
            settings: SettingsData::default(),
            loadout: LoadoutData::default(),
        }
    }

    /// First match wins (desktop.md, Home).
    fn status(&self, hooks: &Hooks) -> Status {
        let cov = self.cov;
        let line = |headline, first: &str, second: String, fix| Status {
            headline,
            first: first.to_owned(),
            second,
            fix,
        };
        if let Some(engine) = &self.engine_too_old {
            let second = match engine {
                Some(v) => format!("This home was upgraded by Cyber {v}. Update the app."),
                None => "This home was upgraded by a newer Cyber. Update the app.".to_owned(),
            };
            return line(
                Headline::EngineTooOld,
                "Cyber needs an update",
                second,
                None,
            );
        }
        let error = self
            .config_error
            .as_ref()
            .map(|e| {
                format!(
                    "Cyber can't read its configuration: {}",
                    sentence(&crate::words::plain(e))
                )
            })
            .or_else(|| self.index_error.as_deref().map(crate::words::plain))
            .or_else(|| {
                self.dream_failed
                    .as_ref()
                    .map(|e| format!("The last nightly run failed: {}", sentence(e)))
            });
        if let Some(error) = error {
            let fix = Fix {
                label: "Run cyber doctor".to_owned(),
                command: "cyber doctor".to_owned(),
            };
            return line(Headline::Error, "Cyber hit a problem", error, Some(fix));
        }
        if !self.set_up {
            return self.empty();
        }
        let problem = cov.eligible >= NOT_WORKING_FROM
            && cov.covered * 100 < cov.eligible * NOT_WORKING_BELOW_PERCENT;
        let no_hooks = hooks.with_hook == 0 && hooks.found > 0;
        if no_hooks || problem {
            let why = if no_hooks {
                "No agent has Cyber's hook yet, so no session gets its memory.".to_owned()
            } else {
                let p = cov.covered * 100 / cov.eligible;
                format!(
                    "{p}% of {} sessions got their memory in {} days.",
                    cov.eligible, WINDOW_DAYS
                )
            };
            return line(
                Headline::NotWorking,
                "Cyber is not working",
                why,
                self.first_fix(),
            );
        }
        if cov.eligible == 0 && self.lessons.is_empty() && cov.outside_target.is_empty() {
            return self.empty();
        }
        let second = match (cov.share().percent(), cov.measured()) {
            (Some(p), true) => format!("{p}% of sessions got their memory"),
            (Some(_), false) => format!(
                "Measuring: {} of {} sessions so far",
                cov.eligible, NOT_WORKING_FROM
            ),
            _ => self.absent.map_or_else(
                || "No session has started yet".to_owned(),
                |a| a.text().to_owned(),
            ),
        };
        line(
            Headline::Working,
            "Cyber is working",
            second,
            self.first_fix(),
        )
    }

    fn empty(&self) -> Status {
        Status {
            headline: Headline::Empty,
            first: "Nothing learned yet".to_owned(),
            second: format!(
                "Cyber learns from your sessions; the first nightly run is at {}",
                self.dream_at
            ),
            fix: Some(Fix {
                label: "Run now".to_owned(),
                command: if self.set_up {
                    "cyber dream"
                } else {
                    "cyber init"
                }
                .to_owned(),
            }),
        }
    }

    /// A miss with a fix has the fix as the tile's button: the first open gap that has one.
    fn first_fix(&self) -> Option<Fix> {
        self.cov.open.iter().find_map(|o| {
            let command = o.command.as_ref()?;
            Some(Fix {
                label: o.menu.clone(),
                command: format!("cyber {}", command.join(" ")),
            })
        })
    }

    /// What only the person can do, in the design's order. A hook failing is an `error`
    /// outcome in the last day's log; waiting rules are the pending lessons.
    fn needs(&self, week: &Week) -> Vec<Need> {
        let mut out = Vec::new();
        if week.waiting > 0 {
            let n = week.waiting;
            out.push(Need {
                key: "waiting",
                title: format!(
                    "{n} rule{} wait{} for you",
                    plural(n),
                    if n == 1 { "s" } else { "" }
                ),
                fix: Some(Fix {
                    label: "Review".to_owned(),
                    command: "cyber lessons".to_owned(),
                }),
            });
        }
        let since = self.now - Duration::days(1);
        let failing = self
            .runs
            .iter()
            .filter(|r| r.outcome == Outcome::Error && r.at >= since)
            .count();
        if failing > 0 {
            out.push(Need {
                key: "hook-failing",
                title: if failing == 1 {
                    "A hook is failing".to_owned()
                } else {
                    format!("A hook failed {failing} times today")
                },
                fix: Some(Fix {
                    label: "Repair".to_owned(),
                    command: "cyber doctor --coverage".to_owned(),
                }),
            });
        }
        out
    }
}

/// `s` for a plural count.
fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// An error as one plain sentence: its first line, with a closing full stop.
fn sentence(raw: &str) -> String {
    let line = raw
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .trim_end_matches('.');
    format!("{line}.")
}

/// A local calendar date.
pub fn local_date(t: OffsetDateTime) -> Date {
    t.to_offset(local_offset_at(t)).date()
}

/// The 14 cells, oldest first: the report's days matched by date, an unseen day empty, a day
/// with a rule kept marked. A day's misses come first, so the red rings sit at the stack's foot.
pub fn day_cells(cov: &Coverage, today: Date, kept_days: &[Date]) -> Vec<Day> {
    (0..WINDOW_DAYS)
        .rev()
        .map(|back| {
            let date = today - Duration::days(back);
            let (eligible, covered) = cov
                .days
                .iter()
                .find(|d| d.date == date)
                .map_or((0, 0), |d| (d.eligible, d.covered));
            let missed = eligible.saturating_sub(covered);
            Day {
                sessions: (0..eligible).map(|i| i >= missed).collect(),
                kept_rule: kept_days.contains(&date),
            }
        })
        .collect()
}

/// The report's one sentence, which is the field's accessible name.
pub fn field_name(cov: &Coverage) -> String {
    let sessions = cov.eligible;
    match cov.share().percent() {
        Some(p) => format!(
            "Coverage, {WINDOW_DAYS} days: {p}% of {sessions} sessions got their memory, {} missed",
            cov.eligible - cov.covered
        ),
        None => format!("Coverage, {WINDOW_DAYS} days: no session yet"),
    }
}

/// "Cursor", "Claude Code": the name a person knows an agent by.
pub fn agent_name(raw: &str) -> String {
    match raw {
        "claude-code" => "Claude Code",
        "codex" => "Codex",
        "cursor" => "Cursor",
        "gemini" => "Gemini CLI",
        "opencode" => "OpenCode",
        "dsh" => "dsh",
        other => return other.to_owned(),
    }
    .to_owned()
}

/// The two-letter mark of an agent on a repository card.
pub fn agent_mark(agent: RowAgent) -> &'static str {
    match agent {
        RowAgent::ClaudeCode => "Cl",
        RowAgent::Codex => "Cx",
        RowAgent::Gemini => "Ge",
        RowAgent::Cursor => "Cu",
        RowAgent::OpenCode => "Oc",
        RowAgent::Dsh => "Ds",
    }
}

/// The Hooks chip: agents with a hook against agents found. Ok when every agent found has one,
/// warn when one lacks it, bad when the coverage row is a problem (the sentence's rule).
pub fn hooks_chip(cov: &Coverage) -> Hooks {
    let found = |s: RowState| {
        !matches!(
            s,
            RowState::Off | RowState::Excluded | RowState::NotAProfile
        )
    };
    let mut with = Vec::new();
    let mut all = Vec::new();
    for row in &cov.rows {
        let Some(state) = row.state.filter(|s| found(*s)) else {
            continue;
        };
        if !all.contains(&row.agent) {
            all.push(row.agent);
        }
        if matches!(state, RowState::Installed | RowState::Plugin) && !with.contains(&row.agent) {
            with.push(row.agent);
        }
    }
    let problem = cov.eligible >= NOT_WORKING_FROM
        && cov.covered * 100 < cov.eligible * NOT_WORKING_BELOW_PERCENT;
    let tone = if problem {
        Tone::Bad
    } else if with.len() < all.len() {
        Tone::Warn
    } else {
        Tone::Ok
    };
    Hooks {
        with_hook: with.len(),
        found: all.len(),
        tone,
    }
}

/// "This week": the last 7 days of lessons. Waiting is whatever waits now.
pub fn week(lessons: &[Lesson], now: OffsetDateTime) -> Week {
    let since = now - Duration::days(7);
    let mut w = Week::default();
    for l in lessons {
        match &l.status {
            LessonStatus::Pending => w.waiting += 1,
            LessonStatus::Kept => {
                if let Some(k) = l.kept.as_ref().filter(|k| k.at >= since) {
                    // A rule kept before the keeper was recorded was the person's: automatic
                    // keeping did not exist then. An agent's keep (which the person-only rule
                    // now refuses) is neither the person's nor hippo's own.
                    match k.by {
                        Some(Keeper::Auto) => w.kept_by_hippo += 1,
                        Some(Keeper::Agent) => {}
                        Some(Keeper::Person) | None => w.kept_by_you += 1,
                    }
                }
            }
            LessonStatus::Dismissed if l.updated >= since => w.dismissed += 1,
            _ => {}
        }
    }
    w
}

/// The home the app reads: `$HIPPO_HOME`, else `~/.hippo`.
pub fn home() -> PathBuf {
    config::home()
}

#[cfg(test)]
mod tests {
    use super::*;
    use hippo_core::coverage::{AgentRate, Day as CovDay, Rate, RepositoryRate};
    use time::macros::{date, datetime};

    /// A kept lesson as a record reads, by `by`: "person", "agent", "auto" or none.
    fn kept(n: u8, by: Option<&str>, at: &str) -> Lesson {
        let mut kept = serde_json::json!({
            "receipt": format!("01J000000000000000000000{n:02}"),
            "at": at,
            "edited": false,
        });
        if let Some(by) = by {
            kept["by"] = by.into();
        }
        serde_json::from_value(serde_json::json!({
            "id": format!("01J000000000000000000001{n:02}"),
            "kind": "correction",
            "key": format!("k{n}"),
            "title": "A rule",
            "rule": "Run migrations before tests",
            "evidence": [],
            "seen": {"sessions": 3, "profiles": [], "first": at, "last": at},
            "status": "kept",
            "created": at,
            "updated": at,
            "kept": kept,
        }))
        .expect("a lesson record")
    }

    #[test]
    fn this_week_counts_each_keeper_once_and_an_agents_keep_in_neither() {
        let now = datetime!(2026-12-09 12:00 UTC);
        let recent = "2026-12-08T10:00:00Z";
        let lessons = [
            kept(1, Some("auto"), recent),
            kept(2, Some("auto"), recent),
            kept(3, Some("person"), recent),
            // Kept before the keeper was recorded: the person's, because only they could.
            kept(4, None, recent),
            kept(5, Some("agent"), recent),
            // Kept two weeks ago: not this week.
            kept(6, Some("person"), "2026-11-25T10:00:00Z"),
        ];
        let w = week(&lessons, now);
        assert_eq!((w.kept_by_hippo, w.kept_by_you), (2, 2));
    }

    fn empty_cov() -> Coverage {
        // A home with nothing to measure from.
        let Measure::NotMeasured { coverage, .. } = coverage::measure(
            &Config::defaults_in(Path::new("/nonexistent-hippo-home")),
            None,
            &AgentDirs::default(),
            Duration::days(14),
            datetime!(2026-12-09 12:00 UTC),
        ) else {
            panic!("a home that is not there measures nothing");
        };
        coverage
    }

    fn inputs<'a>(cov: &'a Coverage, now: OffsetDateTime) -> Inputs<'a> {
        Inputs {
            now,
            cov,
            absent: None,
            set_up: true,
            config_error: None,
            index_error: None,
            dream_failed: None,
            engine_too_old: None,
            auto_keep: false,
            dream_at: "03:30".to_owned(),
            budget: 25600,
            runs: &[],
            lessons: &[],
        }
    }

    fn measured(eligible: usize, covered: usize) -> Coverage {
        let mut c = empty_cov();
        c.eligible = eligible;
        c.covered = covered;
        c.rate = (eligible > 0).then(|| covered as f64 / eligible as f64);
        c.by_agent = vec![AgentRate {
            name: "claude-code".to_owned(),
            rate: Rate::of(eligible, covered),
        }];
        c
    }

    #[test]
    fn a_working_home_says_so_with_the_floored_share() {
        let cov = measured(214, 211);
        let d = inputs(&cov, datetime!(2026-12-09 12:00 UTC)).build();
        assert_eq!(d.status.headline, Headline::Working);
        assert_eq!(d.status.first, "Cyber is working");
        assert_eq!(d.status.second, "98% of sessions got their memory");
    }

    #[test]
    fn too_few_sessions_say_what_they_are_not_a_share() {
        let cov = measured(7, 7);
        let d = inputs(&cov, datetime!(2026-12-09 12:00 UTC)).build();
        assert_eq!(d.status.second, "Measuring: 7 of 20 sessions so far");
    }

    #[test]
    fn the_first_match_wins() {
        let cov = measured(100, 50);
        let now = datetime!(2026-12-09 12:00 UTC);
        // A problem, an error and a newer home: the newer home wins.
        let mut i = inputs(&cov, now);
        i.engine_too_old = Some(Some("0.12.0".to_owned()));
        i.index_error = Some("The index can't be opened: locked".to_owned());
        let s = i.build().status;
        assert_eq!(s.headline, Headline::EngineTooOld);
        assert_eq!(
            s.second,
            "This home was upgraded by Cyber 0.12.0. Update the app."
        );
        // Without it, the error wins over the problem.
        let mut i = inputs(&cov, now);
        i.index_error = Some("The index can't be opened: locked".to_owned());
        assert_eq!(i.build().status.headline, Headline::Error);
        // Without that, the problem.
        let s = inputs(&cov, now).build().status;
        assert_eq!(s.headline, Headline::NotWorking);
        assert_eq!(s.first, "Cyber is not working");
        assert_eq!(s.second, "50% of 100 sessions got their memory in 14 days.");
    }

    #[test]
    fn a_failed_nightly_run_is_an_error_in_one_sentence() {
        let cov = measured(100, 100);
        let mut i = inputs(&cov, datetime!(2026-12-09 12:00 UTC));
        i.dream_failed = Some("the model exited 1\nsecond line".to_owned());
        let s = i.build().status;
        assert_eq!(s.second, "The last nightly run failed: the model exited 1.");
        assert_eq!(s.fix.map(|f| f.command), Some("cyber doctor".to_owned()));
    }

    #[test]
    fn a_new_install_says_nothing_learned_and_when_the_first_run_is() {
        let cov = empty_cov();
        let mut i = inputs(&cov, datetime!(2026-12-09 12:00 UTC));
        i.set_up = false;
        let s = i.build().status;
        assert_eq!(s.headline, Headline::Empty);
        assert_eq!(s.first, "Nothing learned yet");
        assert_eq!(
            s.second,
            "Cyber learns from your sessions; the first nightly run is at 03:30"
        );
        assert_eq!(s.fix.map(|f| f.command), Some("cyber init".to_owned()));
    }

    #[test]
    fn the_report_fills_fourteen_days_by_date_with_misses_at_the_foot() {
        let mut cov = measured(5, 4);
        let today = date!(2026 - 12 - 09);
        cov.days = vec![
            CovDay {
                date: today,
                eligible: 3,
                covered: 2,
            },
            CovDay {
                date: today - Duration::days(2),
                eligible: 2,
                covered: 2,
            },
            // Outside the window: not drawn.
            CovDay {
                date: today - Duration::days(20),
                eligible: 9,
                covered: 9,
            },
        ];
        let days = day_cells(&cov, today, &[today - Duration::days(1)]);
        assert_eq!(days.len(), 14);
        assert_eq!(days[13].sessions, vec![false, true, true]);
        assert_eq!(days[11].sessions, vec![true, true]);
        assert!(days[12].sessions.is_empty() && days[12].kept_rule);
        assert!(days[0].sessions.is_empty() && !days[0].kept_rule);
    }

    #[test]
    fn repositories_with_no_session_are_no_cards() {
        let mut cov = measured(3, 3);
        cov.by_repository = vec![
            RepositoryRate {
                name: "acme/api".to_owned(),
                key: None,
                rate: Rate::of(3, 3),
            },
            RepositoryRate {
                name: "idle".to_owned(),
                key: None,
                rate: Rate::of(0, 0),
            },
        ];
        let d = inputs(&cov, datetime!(2026-12-09 12:00 UTC)).build();
        assert_eq!(d.repositories.len(), 1);
        assert_eq!(d.repositories_seen, 1);
        assert_eq!(d.repositories[0].name, "acme/api");
    }

    #[test]
    fn two_folders_of_one_name_stay_apart_by_key() {
        let mut cov = measured(5, 5);
        cov.by_repository = vec![
            RepositoryRate {
                name: "web".to_owned(),
                key: Some("/code/a/web".to_owned()),
                rate: Rate::of(3, 3),
            },
            RepositoryRate {
                name: "web".to_owned(),
                key: Some("/code/b/web".to_owned()),
                rate: Rate::of(2, 2),
            },
        ];
        let d = inputs(&cov, datetime!(2026-12-09 12:00 UTC)).build();
        let keys: Vec<_> = d.repositories.iter().map(|r| r.key.as_deref()).collect();
        assert_eq!(keys, [Some("/code/a/web"), Some("/code/b/web")]);
    }

    #[test]
    fn a_report_with_no_row_has_no_hooks_to_count() {
        let cov = measured(0, 0);
        let h = hooks_chip(&cov);
        assert_eq!((h.with_hook, h.found, h.tone), (0, 0, Tone::Ok));
    }

    #[test]
    fn sentences_end_in_one_full_stop() {
        assert_eq!(sentence("disk full."), "disk full.");
        assert_eq!(sentence("disk full\nmore"), "disk full.");
    }

    #[test]
    fn agents_have_the_names_people_know() {
        assert_eq!(agent_name("claude-code"), "Claude Code");
        assert_eq!(agent_name("gemini"), "Gemini CLI");
        assert_eq!(agent_name("muse"), "muse");
    }
}
