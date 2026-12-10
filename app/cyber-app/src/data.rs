use std::path::{Path, PathBuf};

use cyber_core::config::{self, Config, Workspace};
use cyber_core::coverage::{self, Absent, Coverage, Measure};
use cyber_core::error::Error;
use cyber_core::hook_log::{self, Event, Outcome};
use cyber_core::hooks::{AgentDirs, RowAgent, RowState};
use cyber_core::index::Index;
use cyber_core::lessons::{self, Keeper, Lesson, Status as LessonStatus};
use cyber_core::usage::local_offset_at;
use time::{Date, Duration, OffsetDateTime};

use crate::loadout::LoadoutData;
use crate::settings::SettingsData;
use crate::ui::coverage::Day;
use crate::ui::error::{AppError, ErrorCode, classify_dream, present};

pub const WINDOW_DAYS: i64 = 14;

pub const NOT_WORKING_BELOW_PERCENT: usize = 90;
pub const NOT_WORKING_FROM: usize = 20;

pub const DEFAULT_DREAM_AT: &str = "03:30";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Headline {
    Problem,
    NotWorking,
    Working,
    Empty,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fix {
    pub label: String,
    pub command: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub headline: Headline,
    pub tone: Option<Tone>,
    pub first: String,
    pub second: String,
    pub fix: Option<Fix>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repository {
    pub name: String,
    pub key: Option<String>,
    pub sessions: usize,
    pub covered: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Need {
    pub key: &'static str,
    pub title: String,
    pub fix: Option<Fix>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Week {
    pub kept_by_cyber: usize,
    pub kept_by_you: usize,
    pub dismissed: usize,
    pub waiting: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartBlock {
    pub bytes: usize,
    pub budget: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Ok,
    Warn,
    Bad,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hooks {
    pub with_hook: usize,
    pub found: usize,
    pub tone: Tone,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HomeData {
    pub overview: Result<Overview, AppError>,
    pub settings: Result<SettingsData, AppError>,
    pub loadout: Result<LoadoutData, AppError>,
}

impl HomeData {
    pub fn of(overview: Overview) -> HomeData {
        HomeData {
            overview: Ok(overview),
            settings: Ok(SettingsData::default()),
            loadout: Ok(LoadoutData::default()),
        }
    }

    pub fn overview(&self) -> Option<&Overview> {
        self.overview.as_ref().ok()
    }

    pub fn settings(&self) -> Option<&SettingsData> {
        self.settings.as_ref().ok()
    }

    pub fn loadout(&self) -> Option<&LoadoutData> {
        self.loadout.as_ref().ok()
    }

    pub fn loadout_mut(&mut self) -> Option<&mut LoadoutData> {
        self.loadout.as_mut().ok()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Overview {
    pub status: Status,
    pub days: Vec<Day>,
    pub today: usize,
    pub field_name: String,
    pub percent: Option<usize>,
    pub eligible: usize,
    pub covered: usize,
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
    pub not_measured_why: Option<String>,
    pub dream_at: String,
}

impl Overview {
    pub fn needs_you(&self) -> bool {
        !self.needs.is_empty()
    }
}

pub fn load(home: &Path, dirs: &AgentDirs, now: OffsetDateTime) -> Result<HomeData, AppError> {
    let format = config::home_format(home);
    if format.format > config::HOME_FORMAT {
        return Err(AppError::new(
            ErrorCode::AppTooOld {
                by: format.engine.clone(),
            },
            format!(
                "format.json says format {}, written by {}; this app reads format {}.",
                format.format,
                format.engine.as_deref().unwrap_or("a newer Cyber"),
                config::HOME_FORMAT
            ),
        ));
    }
    let cfg = match Config::load_quiet_in(home) {
        Ok(cfg) => Some(cfg),
        Err(Error::NotSetUp(_)) => None,
        Err(e) => return Err(AppError::new(ErrorCode::ConfigUnreadable, e.to_string())),
    };
    let set_up = cfg.is_some();
    let setup = cfg.unwrap_or_else(|| Config::defaults_in(home));
    let index = Index::open_read_only(home);
    if let Err(e) = &index
        && !matches!(e, Error::MissingIndex)
    {
        return Err(AppError::new(
            ErrorCode::IndexUnreadable,
            format!("The index can't be opened: {e}"),
        ));
    }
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
    let ws = Workspace::load_optional_read_only(&setup).ok().flatten();
    let budget = ws
        .as_ref()
        .map_or(cyber_core::DEFAULT_CONTEXT_BUDGET, |w| w.budget_bytes);
    let dream_failed = ws
        .as_ref()
        .and_then(|w| cyber_core::dream::report::newest(w).ok().flatten())
        .filter(|r| r.failed)
        .map(|r| {
            let at = std::fs::metadata(&r.path)
                .and_then(|m| m.modified())
                .map_or(now, OffsetDateTime::from);
            let message = r
                .error
                .unwrap_or_else(|| "the last dreaming run failed".to_owned());
            classify_dream(&message, at)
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
    let overview = Inputs {
        now,
        cov: &cov,
        absent,
        set_up,
        dream_failed,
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
    Ok(HomeData {
        overview: Ok(overview),
        settings: Ok(settings),
        loadout: Ok(crate::loadout::load(home)),
    })
}

pub struct Inputs<'a> {
    pub now: OffsetDateTime,
    pub cov: &'a Coverage,
    pub absent: Option<Absent>,
    pub set_up: bool,
    pub dream_failed: Option<AppError>,
    pub auto_keep: bool,
    pub dream_at: String,
    pub budget: usize,
    pub runs: &'a [hook_log::HookRun],
    pub lessons: &'a [Lesson],
}

pub fn next_dream(now: OffsetDateTime, dream_at: &str) -> Option<OffsetDateTime> {
    let (h, m) = dream_at.split_once(':')?;
    let time = time::Time::from_hms(h.parse().ok()?, m.parse().ok()?, 0).ok()?;
    let local = now.to_offset(local_offset_at(now));
    let today = local.replace_time(time);
    Some(if today > local {
        today
    } else {
        today + Duration::days(1)
    })
}

impl Inputs<'_> {
    pub fn build(self) -> Overview {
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
        Overview {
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
        }
    }

    fn status(&self, hooks: &Hooks) -> Status {
        let cov = self.cov;
        let line = |headline, first: &str, second: String, fix| Status {
            headline,
            tone: Some(match headline {
                Headline::Working => Tone::Ok,
                _ => Tone::Bad,
            }),
            first: first.to_owned(),
            second,
            fix,
        };
        let problems: Vec<AppError> = self.dream_failed.iter().cloned().collect();
        if let Some(shown) = present(&problems, self.now, next_dream(self.now, &self.dream_at)) {
            let fix = shown.action.as_ref().map(|a| Fix {
                label: a.label.to_owned(),
                command: "cyber dream".to_owned(),
            });
            return Status {
                headline: Headline::Problem,
                tone: Some(shown.tone),
                first: shown.headline,
                second: shown.sentence,
                fix,
            };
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
            tone: None,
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

    fn first_fix(&self) -> Option<Fix> {
        self.cov.open.iter().find_map(|o| {
            let command = o.command.as_ref()?;
            Some(Fix {
                label: o.menu.clone(),
                command: format!("cyber {}", command.join(" ")),
            })
        })
    }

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

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

pub fn local_date(t: OffsetDateTime) -> Date {
    t.to_offset(local_offset_at(t)).date()
}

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

pub fn week(lessons: &[Lesson], now: OffsetDateTime) -> Week {
    let since = now - Duration::days(7);
    let mut w = Week::default();
    for l in lessons {
        match &l.status {
            LessonStatus::Pending => w.waiting += 1,
            LessonStatus::Kept => {
                if let Some(k) = l.kept.as_ref().filter(|k| k.at >= since) {
                    match k.by {
                        Some(Keeper::Auto) => w.kept_by_cyber += 1,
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

pub fn home() -> PathBuf {
    config::home()
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;
    use cyber_core::coverage::{AgentRate, Day as CovDay, Rate, RepositoryRate};
    use time::macros::{date, datetime};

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
            kept(4, None, recent),
            kept(5, Some("agent"), recent),
            kept(6, Some("person"), "2026-11-25T10:00:00Z"),
        ];
        let w = week(&lessons, now);
        assert_eq!((w.kept_by_cyber, w.kept_by_you), (2, 2));
    }

    fn empty_cov() -> Coverage {
        let Measure::NotMeasured { coverage, .. } = coverage::measure(
            &Config::defaults_in(Path::new("/nonexistent-cyber-home")),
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
            dream_failed: None,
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
    fn a_nightly_failure_comes_before_the_coverage_problem() {
        let cov = measured(100, 50);
        let now = datetime!(2026-12-09 12:00 UTC);
        let s = inputs(&cov, now).build().status;
        assert_eq!(s.headline, Headline::NotWorking);
        assert_eq!(s.first, "Cyber is not working");
        assert_eq!(s.second, "50% of 100 sessions got their memory in 14 days.");
        let mut i = inputs(&cov, now);
        i.dream_failed = Some(classify_dream("the model exited 1", now));
        assert_eq!(i.build().status.headline, Headline::Problem);
    }

    #[test]
    fn a_failed_nightly_run_is_the_error_systems_sentence_and_offers_to_run_again() {
        let cov = measured(100, 100);
        let now = datetime!(2026-12-09 12:00 UTC);
        let mut i = inputs(&cov, now);
        i.dream_failed = Some(classify_dream("the model exited 1\nsecond line", now));
        let s = i.build().status;
        assert_eq!(s.first, "Last night's run failed");
        assert_eq!(s.tone, Some(Tone::Bad));
        assert_eq!(
            s.fix,
            Some(Fix {
                label: "Run again".to_owned(),
                command: "cyber dream".to_owned()
            })
        );
    }

    #[test]
    fn a_usage_limit_is_a_warning_that_names_the_reset_and_the_next_run() {
        let cov = measured(100, 100);
        let now = datetime!(2026-12-09 12:00 UTC);
        let mut i = inputs(&cov, now);
        i.dream_failed = Some(AppError::new(
            ErrorCode::NightlyUsageLimit {
                resets: Some(datetime!(2026-12-09 05:00 UTC)),
            },
            "limit",
        ));
        let s = i.build().status;
        assert_eq!(s.tone, Some(Tone::Warn));
        assert!(s.second.starts_with("The limit has reset."), "{}", s.second);
    }

    #[test]
    fn the_next_run_is_the_next_time_the_clock_reads_dream_at() {
        let now = datetime!(2026-12-09 12:00 UTC);
        let next = next_dream(now, "03:30").unwrap();
        assert!(next > now && next - now <= Duration::hours(24));
        assert_eq!(next.hour(), 3);
        assert_eq!(next_dream(now, "soon"), None);
    }

    fn a_home_with(format: &str) -> (tempfile::TempDir, AgentDirs) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("format.json"), format).unwrap();
        (dir, AgentDirs::default())
    }

    #[test]
    fn a_home_written_by_a_newer_cyber_fails_the_whole_read_as_app_too_old() {
        let (dir, dirs) = a_home_with(r#"{"format": 99, "engine": "9.9.9"}"#);
        let e = load(dir.path(), &dirs, datetime!(2026-12-09 12:00 UTC)).unwrap_err();
        assert_eq!(
            e.code,
            ErrorCode::AppTooOld {
                by: Some("9.9.9".to_owned())
            }
        );
    }

    #[test]
    fn a_config_that_does_not_parse_fails_the_whole_read() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("config.toml"), "this is = not [valid").unwrap();
        let e = load(
            dir.path(),
            &AgentDirs::default(),
            datetime!(2026-12-09 12:00 UTC),
        )
        .unwrap_err();
        assert_eq!(e.code, ErrorCode::ConfigUnreadable);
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
                repository: true,
                rate: Rate::of(3, 3),
            },
            RepositoryRate {
                name: "idle".to_owned(),
                key: None,
                repository: true,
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
                repository: true,
                rate: Rate::of(3, 3),
            },
            RepositoryRate {
                name: "web".to_owned(),
                key: Some("/code/b/web".to_owned()),
                repository: true,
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
    fn agents_have_the_names_people_know() {
        assert_eq!(agent_name("claude-code"), "Claude Code");
        assert_eq!(agent_name("gemini"), "Gemini CLI");
        assert_eq!(agent_name("muse"), "muse");
    }
}
