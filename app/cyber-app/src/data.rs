use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use cyber_core::chips;
use cyber_core::config::{self, Config, Workspace};
use cyber_core::coverage::{self, Absent, Coverage, Measure, Miss, Reason};
use cyber_core::doctor::{self, Lateness};
use cyber_core::error::Error;
use cyber_core::hook_log::{self, Event, Outcome};
use cyber_core::hooks::{AgentDirs, RowAgent, RowState};
use cyber_core::index::Index;
use cyber_core::lessons::{
    self, Keeper, Kind as LessonKind, Lesson, RuleScope, Status as LessonStatus,
};
use cyber_core::records::{DreamState, Verdict};
use cyber_core::scope::StoredScope;
use cyber_core::usage::local_offset_at;
use time::{Date, Duration, OffsetDateTime};

use crate::activity::Activity;
use crate::loadout::LoadoutData;
use crate::settings::SettingsData;
use crate::ui::coverage::Day;
use crate::ui::error::{Action, ActionKind, AppError, ErrorCode, classify_dream, present, worst};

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
    pub action: Option<Action>,
    pub error: Option<AppError>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissRow {
    pub session: String,
    pub started: OffsetDateTime,
    pub agent: String,
    pub reason: Reason,
    pub why: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repository {
    pub name: String,
    pub key: Option<String>,
    pub label: String,
    pub detail: String,
    pub sessions: usize,
    pub covered: usize,
    pub folder: Option<PathBuf>,
    pub profile: Option<String>,
    pub misses: Vec<MissRow>,
    pub default_chip: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderState {
    Ready,
    Missing,
    Unreadable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceRow {
    pub name: String,
    pub path: PathBuf,
    pub id: Option<String>,
    pub from_key: bool,
    pub state: FolderState,
}

impl WorkspaceRow {
    pub fn state_words(&self) -> Option<&'static str> {
        match self.state {
            FolderState::Ready => None,
            FolderState::Missing => Some("Folder not found"),
            FolderState::Unreadable => Some("Settings can't be read"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reach {
    Everywhere,
    Repository(String),
    Workspace(String),
    NoWorkspace,
    Unknown,
}

pub fn workspace_labels(paths: &[PathBuf]) -> Vec<String> {
    let last = |p: &Path| {
        p.file_name().map_or_else(
            || p.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
    };
    let first: Vec<String> = paths.iter().map(|p| last(p)).collect();
    paths
        .iter()
        .zip(&first)
        .map(|(path, label)| {
            let clash = first.iter().filter(|l| *l == label).count() > 1;
            match (clash, path.parent()) {
                (true, Some(parent)) if parent.file_name().is_some() => {
                    format!("{}/{label}", last(parent))
                }
                _ => label.clone(),
            }
        })
        .collect()
}

pub fn load_workspaces(cfg: &Config) -> (Vec<WorkspaceRow>, Vec<Workspace>) {
    let paths: Vec<PathBuf> = cfg.workspaces.iter().map(|e| e.path.clone()).collect();
    let names = workspace_labels(&paths);
    let mut rows = Vec::new();
    let mut loaded = Vec::new();
    for (entry, name) in cfg.workspaces.iter().zip(names) {
        let ws = Workspace::load_entry_read_only(cfg, entry).ok();
        let state = match (&ws, entry.path.is_dir()) {
            (Some(_), _) => FolderState::Ready,
            (None, false) => FolderState::Missing,
            (None, true) => FolderState::Unreadable,
        };
        rows.push(WorkspaceRow {
            name,
            path: entry.path.clone(),
            id: ws.as_ref().map(|w| cyber_core::accept::key(Some(w))),
            from_key: entry.from_key,
            state,
        });
        loaded.extend(ws);
    }
    (rows, loaded)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quote {
    pub session: String,
    pub at: OffsetDateTime,
    pub text: String,
    pub project: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Retirement {
    Dismissed,
    Undone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Checked {
    pub confirmed: bool,
    pub at: OffsetDateTime,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleRow {
    pub id: String,
    pub title: String,
    pub rule: String,
    pub origin: String,
    pub places: Vec<String>,
    pub note: Option<String>,
    pub note_root: Option<PathBuf>,
    pub reach: Reach,
    pub why: Option<String>,
    pub created: OffsetDateTime,
    pub kept_at: Option<OffsetDateTime>,
    pub receipt: Option<String>,
    pub updated: OffsetDateTime,
    pub quotes: Vec<Quote>,
    pub sessions: usize,
    pub from_you: bool,
    pub kept_by: Option<Keeper>,
    pub edited: bool,
    pub checked: Option<Checked>,
    pub retired: Option<Retirement>,
}

impl RuleRow {
    pub fn heading_and_rest(&self, max: usize) -> (String, Option<String>) {
        let source = if self.rule.trim().is_empty() {
            self.title.trim()
        } else {
            self.rule.trim()
        };
        let end = first_sentence_end(source);
        let (sentence, after) = source.split_at(end);
        let sentence = sentence.trim();
        let after = after.split_whitespace().collect::<Vec<_>>().join(" ");
        let (head, spill) = if sentence.chars().count() > max {
            let cut_at = sentence
                .char_indices()
                .nth(max)
                .map_or(sentence.len(), |(i, _)| i);
            let cut = match sentence[..cut_at].rsplit_once(' ') {
                Some((head, _)) => head.len(),
                None => cut_at,
            };
            let head = sentence[..cut].trim_end_matches([',', ';', ':', '.', ' ']);
            (format!("{head}\u{2026}"), sentence[cut..].trim().to_owned())
        } else {
            (
                sentence.trim_end_matches(['.', ':', ';', ',']).to_owned(),
                String::new(),
            )
        };
        let spill = spill.split_whitespace().collect::<Vec<_>>().join(" ");
        let rest = [spill, after]
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        (head, (!rest.is_empty()).then_some(rest))
    }

    pub fn note_name(&self) -> Option<String> {
        self.note.as_deref().map(|n| {
            Path::new(n)
                .file_stem()
                .map_or_else(|| n.to_owned(), |s| s.to_string_lossy().into_owned())
        })
    }
}

pub const QUOTES_KEPT: usize = 8;

fn quotes(l: &Lesson) -> Vec<Quote> {
    let mut out: Vec<Quote> = l
        .evidence
        .iter()
        .filter(|e| !e.quote.trim().is_empty())
        .map(|e| Quote {
            session: e.session.clone(),
            at: e.at,
            text: e.quote.trim().to_owned(),
            project: e.project.clone().filter(|p| !p.trim().is_empty()),
        })
        .collect();
    out.sort_by_key(|q| std::cmp::Reverse(q.at));
    out.truncate(QUOTES_KEPT);
    out
}

fn first_sentence_end(text: &str) -> usize {
    for (i, c) in text.char_indices() {
        if c == '\n' {
            return i;
        }
        if matches!(c, '.' | '!' | '?') {
            let end = i + c.len_utf8();
            let after = &text[end..];
            if !after.starts_with(char::is_whitespace) && !after.is_empty() {
                continue;
            }
            match after.chars().find(|n| n.is_alphanumeric()) {
                None => return end,
                Some(n) if n.is_uppercase() || n.is_ascii_digit() => return end,
                Some(_) => {}
            }
        }
    }
    text.len()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    pub waiting: Vec<RuleRow>,
    pub kept: Vec<RuleRow>,
    pub retired: Vec<RuleRow>,
}

impl Rules {
    pub fn waiting_in(&self, key: &str) -> Vec<&RuleRow> {
        self.waiting
            .iter()
            .filter(|r| r.places.iter().any(|p| p == key))
            .collect()
    }

    pub fn kept_in(&self, key: &str) -> Vec<&RuleRow> {
        self.kept
            .iter()
            .filter(|r| r.places.iter().any(|p| p == key))
            .collect()
    }

    pub fn take_waiting(&mut self, id: &str) -> Option<RuleRow> {
        let at = self.waiting.iter().position(|r| r.id == id)?;
        Some(self.waiting.remove(at))
    }

    pub fn take_kept(&mut self, id: &str) -> Option<RuleRow> {
        let at = self.kept.iter().position(|r| r.id == id)?;
        Some(self.kept.remove(at))
    }

    pub fn take_retired(&mut self, id: &str) -> Option<RuleRow> {
        let at = self.retired.iter().position(|r| r.id == id)?;
        Some(self.retired.remove(at))
    }

    pub fn put_waiting(&mut self, mut row: RuleRow) {
        row.kept_at = None;
        row.receipt = None;
        row.retired = None;
        self.waiting.retain(|r| r.id != row.id);
        self.waiting.push(row);
        self.waiting.sort_by_key(|a| std::cmp::Reverse(a.created));
    }

    pub fn put_retired(&mut self, mut row: RuleRow, how: Retirement, at: OffsetDateTime) {
        row.retired = Some(how);
        row.updated = at;
        self.retired.retain(|r| r.id != row.id);
        self.retired.push(row);
        self.retired.sort_by_key(|a| std::cmp::Reverse(a.updated));
    }

    pub fn put_kept(&mut self, mut row: RuleRow, receipt: String, at: OffsetDateTime) {
        row.kept_at = Some(at);
        row.receipt = Some(receipt);
        self.kept.retain(|r| r.id != row.id);
        self.kept.push(row);
        self.kept.sort_by_key(|a| std::cmp::Reverse(a.kept_at));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NeedAction {
    ReviewRules,
    CheckHooks,
    DraftRules,
    AddModel,
    UpdateEngine,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DraftNeed {
    Draft,
    Model(Vec<String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Need {
    pub key: &'static str,
    pub title: String,
    pub detail: String,
    pub action: NeedAction,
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
    pub missing: usize,
    pub tone: Tone,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HomeData {
    pub overview: Result<Overview, AppError>,
    pub settings: Result<SettingsData, AppError>,
    pub loadout: Result<LoadoutData, AppError>,
    pub activity: Activity,
}

impl HomeData {
    pub fn of(overview: Overview) -> HomeData {
        HomeData {
            overview: Ok(overview),
            settings: Ok(SettingsData::default()),
            loadout: Ok(LoadoutData::default()),
            activity: Activity::empty(OffsetDateTime::now_utc()),
        }
    }

    pub fn overview(&self) -> Option<&Overview> {
        self.overview.as_ref().ok()
    }

    pub fn overview_mut(&mut self) -> Option<&mut Overview> {
        self.overview.as_mut().ok()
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
    pub health: Vec<AppError>,
    pub next_step: Option<Action>,
    pub days: Vec<Day>,
    pub today: usize,
    pub field_name: String,
    pub percent: Option<usize>,
    pub eligible: usize,
    pub covered: usize,
    pub other_folders: usize,
    pub not_measured: Vec<String>,
    pub repositories: Vec<Repository>,
    pub agents_seen: usize,
    pub repositories_seen: usize,
    pub start_block: Option<StartBlock>,
    pub budget: usize,
    pub rules: Rules,
    pub set_up: bool,
    pub workspaces: Vec<WorkspaceRow>,
    pub auto_keep: bool,
    pub hooks: Hooks,
    pub not_measured_why: Option<String>,
    pub dream_at: String,
    pub draft_need: Option<DraftNeed>,
}

impl Overview {
    pub fn needs(&self) -> Vec<Need> {
        let mut out = Vec::new();
        let n = self.rules.waiting.len();
        if n > 0 {
            out.push(Need {
                key: "waiting",
                title: format!(
                    "{n} rule{} wait{} for you",
                    plural(n),
                    if n == 1 { "s" } else { "" }
                ),
                detail: self.waiting_origin(),
                action: NeedAction::ReviewRules,
            });
        }
        if let Some(code) = self.health.iter().find_map(|e| match &e.code {
            ErrorCode::HookFailing { count, hook } => Some((count, hook)),
            _ => None,
        }) {
            let (count, hook) = code;
            out.push(Need {
                key: "hook-failing",
                title: if *count == 1 {
                    "A hook is failing".to_owned()
                } else {
                    format!("A hook failed {count} times today")
                },
                detail: format!("The {hook} hook, in the last 24 hours"),
                action: NeedAction::CheckHooks,
            });
        }
        if let Some(version) = self.engine_old() {
            out.push(Need {
                key: "engine-old",
                title: "Cyber needs an update".to_owned(),
                detail: match version {
                    Some(v) => format!(
                        "The cyber on this Mac is {v}, older than this app can use. Welcome and the night's run need the new one."
                    ),
                    None => "The cyber on this Mac is older than this app can use. Welcome and the night's run need the new one.".to_owned(),
                },
                action: NeedAction::UpdateEngine,
            });
        }
        match &self.draft_need {
            Some(DraftNeed::Draft) => out.push(Need {
                key: "draft-rules",
                title: "Draft rules".to_owned(),
                detail: "You skipped drafting. Nothing is sent until you press it.".to_owned(),
                action: NeedAction::DraftRules,
            }),
            Some(DraftNeed::Model(looked_for)) => out.push(Need {
                key: "add-model",
                title: "Add a model to draft rules".to_owned(),
                detail: if looked_for.is_empty() {
                    "Cyber found no model command on this Mac.".to_owned()
                } else {
                    format!(
                        "Cyber looked for {} on this Mac and found none.",
                        crate::onboard::list(looked_for)
                    )
                },
                action: NeedAction::AddModel,
            }),
            None => {}
        }
        out
    }

    fn waiting_origin(&self) -> String {
        let mut places: HashSet<&str> = HashSet::new();
        let mut memory = false;
        for r in &self.rules.waiting {
            if r.places.is_empty() {
                memory = true;
            }
            places.extend(r.places.iter().map(String::as_str));
        }
        let repos = format!(
            "{} repositor{}",
            places.len(),
            if places.len() == 1 { "y" } else { "ies" }
        );
        match (places.is_empty(), memory) {
            (false, true) => format!("From {repos} and agents' memory"),
            (false, false) => format!("From {repos}"),
            (true, _) => "From agents' memory and your sessions".to_owned(),
        }
    }

    pub fn engine_old(&self) -> Option<Option<&str>> {
        self.health.iter().find_map(|e| match &e.code {
            ErrorCode::OnboardTooOld { version } => Some(version.as_deref()),
            _ => None,
        })
    }

    pub fn needs_you(&self) -> bool {
        self.needs_count() > 0
    }

    pub fn needs_count(&self) -> usize {
        usize::from(!self.rules.waiting.is_empty())
            + usize::from(
                self.health
                    .iter()
                    .any(|e| matches!(e.code, ErrorCode::HookFailing { .. })),
            )
            + usize::from(self.draft_need.is_some())
            + usize::from(self.engine_old().is_some())
    }

    pub fn repository(&self, name: &str, key: Option<&str>) -> Option<&Repository> {
        self.repositories
            .iter()
            .find(|r| r.name == name && r.key.as_deref() == key)
    }
}

pub fn repository_label(name: &str) -> String {
    if name.starts_with('/') {
        return Path::new(name)
            .file_name()
            .map_or_else(|| name.to_owned(), |n| n.to_string_lossy().into_owned());
    }
    let rest = name.split_once("://").map_or(name, |(_, rest)| rest);
    let rest = rest.rsplit_once('@').map_or(rest, |(_, rest)| rest);
    let path = match rest.split_once(':') {
        Some((host, path)) if !path.starts_with("//") && !host.contains('/') => {
            format!("{host}/{path}")
        }
        _ => rest.to_owned(),
    };
    let mut parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() > 1 {
        parts.remove(0);
    }
    if let Some(last) = parts.last_mut() {
        *last = last.strip_suffix(".git").unwrap_or(last);
    }
    let from = parts.len().saturating_sub(2);
    parts[from..].join("/")
}

fn parent_label(key: &str) -> String {
    let parts: Vec<&str> = key.split('/').filter(|p| !p.is_empty()).collect();
    let from = parts.len().saturating_sub(2);
    parts[from..].join("/")
}

pub fn repository_labels(names: &[(String, Option<String>)]) -> Vec<String> {
    let first: Vec<String> = names.iter().map(|(n, _)| repository_label(n)).collect();
    names
        .iter()
        .zip(&first)
        .map(|((name, key), label)| {
            let clash = first.iter().filter(|l| *l == label).count() > 1;
            match (clash, key) {
                (false, _) => label.clone(),
                (true, Some(key)) if key.starts_with('/') => parent_label(key),
                (true, _) => name.clone(),
            }
        })
        .collect()
}

pub fn reason_words(reason: Reason) -> (&'static str, Option<ActionKind>) {
    match reason {
        Reason::HooksOff => ("You turned hooks off for this agent", None),
        Reason::NoHookInstalled => (
            "No hook was installed when it started",
            Some(ActionKind::SetUpHooks),
        ),
        Reason::PluginNotUpdated => (
            "The agent's plugin doesn't call the hook yet",
            Some(ActionKind::CheckHooks),
        ),
        Reason::HookError => ("The hook failed", Some(ActionKind::CheckHooks)),
        Reason::EngineTooOld => ("The hook's Cyber was too old", Some(ActionKind::CheckHooks)),
        Reason::NotConfigured => ("Cyber had no config yet", Some(ActionKind::SetUpCyber)),
        Reason::RulesOnly => (
            "Only rules arrived, without the workspace's memory",
            Some(ActionKind::SetUpHooks),
        ),
        Reason::ClaimedNotDelivered => (
            "The hook started but delivered nothing",
            Some(ActionKind::CheckHooks),
        ),
        Reason::NoHookRun => (
            "The hook was installed but never ran",
            Some(ActionKind::CheckHooks),
        ),
    }
}

pub fn reason_action(kind: ActionKind) -> Action {
    match kind {
        ActionKind::SetUpHooks => Action::of("Set up hooks", ActionKind::SetUpHooks),
        ActionKind::SetUpCyber => Action::of("Set up Cyber", ActionKind::SetUpCyber),
        other => Action::of("Check hooks", other),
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
    let (workspaces, loaded) = load_workspaces(&setup);
    let budget = loaded
        .first()
        .map_or(cyber_core::DEFAULT_CONTEXT_BUDGET, |w| w.budget_bytes);
    let dream_failed = loaded
        .iter()
        .find_map(|w| {
            cyber_core::dream::report::newest(w)
                .ok()
                .flatten()
                .filter(|r| r.failed)
        })
        .map(|r| {
            let at = std::fs::metadata(&r.path)
                .and_then(|m| m.modified())
                .map_or(now, OffsetDateTime::from);
            let message = r
                .error
                .unwrap_or_else(|| "the last dreaming run failed".to_owned());
            classify_dream(&message, at)
        });
    let last_success = loaded
        .iter()
        .filter_map(|w| DreamState::load(&w.cyber_dir().join("dream-state.json")).ok())
        .filter_map(|s| s.last_success)
        .max();
    let scheduled = dirs.user_home.as_ref().is_some_and(|h| {
        h.join("Library/LaunchAgents/dev.cyber.dream.plist")
            .is_file()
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
    let scopes = index
        .as_ref()
        .ok()
        .and_then(|i| i.scopes().ok())
        .unwrap_or_default();
    let entries = chips::parse_entries(&setup.remember.chip_defaults, dirs.user_home.as_deref());
    let mut settings = crate::settings::load(&cov, &setup, dirs, now);
    settings.workspaces = workspaces.clone();
    let first_run = first_run_need(home, &setup);
    let overview = Inputs {
        now,
        cov: &cov,
        absent,
        set_up,
        dream_failed,
        last_success,
        scheduled,
        auto_keep: setup.remember.auto_keep,
        dream_at: if setup.dream_at.is_empty() {
            DEFAULT_DREAM_AT.to_owned()
        } else {
            setup.dream_at.clone()
        },
        budget,
        runs: &runs,
        lessons: &lessons,
        scopes: &scopes,
        chip_entries: &entries,
        workspaces: &workspaces,
        drafting_skipped: first_run.0,
        model_missing: first_run.1,
    }
    .build();
    let activity = Activity::build(&lessons, cyber_core::changes::read_health(home), now);
    Ok(HomeData {
        overview: Ok(overview),
        settings: Ok(settings),
        loadout: Ok(crate::loadout::load(home)),
        activity,
    })
}

fn first_run_need(home: &Path, cfg: &Config) -> (bool, Option<Vec<String>>) {
    if !cyber_core::onboard::drafting_skipped(home) {
        return (false, None);
    }
    let model = cyber_core::onboard::model_check(cfg);
    (true, (!model.found).then_some(model.looked_for))
}

pub struct Inputs<'a> {
    pub now: OffsetDateTime,
    pub cov: &'a Coverage,
    pub absent: Option<Absent>,
    pub set_up: bool,
    pub dream_failed: Option<AppError>,
    pub last_success: Option<OffsetDateTime>,
    pub scheduled: bool,
    pub auto_keep: bool,
    pub dream_at: String,
    pub budget: usize,
    pub runs: &'a [hook_log::HookRun],
    pub lessons: &'a [Lesson],
    pub scopes: &'a HashMap<String, StoredScope>,
    pub chip_entries: &'a [chips::Entry],
    pub workspaces: &'a [WorkspaceRow],
    pub drafting_skipped: bool,
    pub model_missing: Option<Vec<String>>,
}

impl<'a> Inputs<'a> {
    pub fn new(
        now: OffsetDateTime,
        cov: &'a Coverage,
        scopes: &'a HashMap<String, StoredScope>,
    ) -> Self {
        Inputs {
            now,
            cov,
            absent: None,
            set_up: true,
            dream_failed: None,
            last_success: None,
            scheduled: true,
            auto_keep: false,
            dream_at: DEFAULT_DREAM_AT.to_owned(),
            budget: cyber_core::DEFAULT_CONTEXT_BUDGET,
            runs: &[],
            lessons: &[],
            scopes,
            chip_entries: &[],
            workspaces: &[],
            drafting_skipped: false,
            model_missing: None,
        }
    }
}

pub fn no_scopes() -> &'static HashMap<String, StoredScope> {
    static NONE: std::sync::OnceLock<HashMap<String, StoredScope>> = std::sync::OnceLock::new();
    NONE.get_or_init(HashMap::new)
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

struct Place<'a> {
    scope: &'a StoredScope,
    session: &'a str,
}

fn repository_scope(scope: &StoredScope) -> Option<&str> {
    match scope.kind.as_str() {
        "repository-remote" | "repository-path" => scope.key.as_deref(),
        _ => None,
    }
}

fn clock(t: OffsetDateTime) -> String {
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        t.year(),
        u8::from(t.month()),
        t.day(),
        t.hour(),
        t.minute()
    )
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
        let health = self.health(&hooks);
        let draft_need = self.draft_need();
        let next_step = self.next_step(&hooks);
        let status = self.status(&hooks, &health, &next_step);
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
        let repositories = self.repositories();
        let other_folders = self
            .cov
            .by_repository
            .iter()
            .filter(|r| !r.repository)
            .map(|r| r.rate.eligible)
            .sum();
        let rules = self.rules();
        let field_name = field_name(self.cov);
        let biggest = self
            .runs
            .iter()
            .filter(|r| r.event == Event::Start && r.outcome == Outcome::Delivered && r.bytes > 0)
            .map(|r| r.bytes)
            .max();
        Overview {
            status,
            health,
            next_step,
            today: days.len() - 1,
            days,
            field_name,
            percent: self.cov.share().percent().filter(|_| self.cov.measured()),
            eligible: self.cov.eligible,
            covered: self.cov.covered,
            other_folders,
            not_measured,
            agents_seen,
            repositories_seen: repositories.len(),
            repositories,
            start_block: biggest.map(|bytes| StartBlock {
                bytes,
                budget: self.budget,
            }),
            budget: self.budget,
            rules,
            set_up: self.set_up,
            workspaces: self.workspaces.to_vec(),
            auto_keep: self.auto_keep,
            hooks,
            not_measured_why: self.absent.map(|a| a.text().to_owned()),
            draft_need,
            dream_at: self.dream_at,
        }
    }

    fn newest_places(&self) -> HashMap<&str, Place<'_>> {
        let mut newest: HashMap<&str, Place> = HashMap::new();
        for (session, scope) in self.scopes {
            let Some(key) = repository_scope(scope) else {
                continue;
            };
            let place = Place { scope, session };
            match newest.get(key) {
                Some(have)
                    if (have.scope.resolved_at, have.session)
                        >= (place.scope.resolved_at, place.session) => {}
                _ => {
                    newest.insert(key, place);
                }
            }
        }
        newest
    }

    fn repositories(&self) -> Vec<Repository> {
        let real: Vec<_> = self
            .cov
            .by_repository
            .iter()
            .filter(|r| r.repository && r.rate.eligible > 0)
            .collect();
        let names: Vec<(String, Option<String>)> = real
            .iter()
            .map(|r| (r.name.clone(), r.key.clone()))
            .collect();
        let labels = repository_labels(&names);
        let newest = self.newest_places();
        let mut misses: HashMap<&str, Vec<MissRow>> = HashMap::new();
        for miss in &self.cov.misses {
            let key = self
                .scopes
                .get(&miss.session)
                .and_then(repository_scope)
                .unwrap_or_default();
            misses.entry(key).or_default().push(miss_row(miss));
        }
        real.iter()
            .zip(labels)
            .map(|(r, label)| {
                let key = r.key.as_deref().unwrap_or_default();
                let place = newest.get(key);
                let folder = place.and_then(|p| p.scope.root.clone());
                let profile = place.and_then(|p| {
                    self.runs
                        .iter()
                        .filter(|run| run.session == p.session)
                        .find_map(|run| run.profile.clone())
                });
                let default_chip = folder.as_ref().and_then(|f| {
                    chips::default_for(
                        self.chip_entries,
                        profile.as_deref().unwrap_or_default(),
                        f,
                        None,
                    )
                    .map(|(name, _)| name)
                });
                let mut rows = misses.remove(key).unwrap_or_default();
                rows.sort_by_key(|a| std::cmp::Reverse(a.started));
                Repository {
                    name: r.name.clone(),
                    key: r.key.clone(),
                    label,
                    detail: r.key.clone().unwrap_or_else(|| r.name.clone()),
                    sessions: r.rate.eligible,
                    covered: r.rate.covered,
                    folder,
                    profile,
                    misses: rows,
                    default_chip,
                }
            })
            .collect()
    }

    fn rules(&self) -> Rules {
        let mut waiting = Vec::new();
        let mut kept = Vec::new();
        let mut retired = Vec::new();
        for l in self.lessons {
            match l.status {
                LessonStatus::Pending => waiting.push(self.rule_row(l)),
                LessonStatus::Kept => kept.push(self.rule_row(l)),
                LessonStatus::Dismissed => retired.push(self.rule_row(l)),
                _ => {}
            }
        }
        waiting.sort_by_key(|a: &RuleRow| std::cmp::Reverse(a.created));
        kept.sort_by_key(|a: &RuleRow| std::cmp::Reverse(a.kept_at));
        retired.sort_by_key(|a: &RuleRow| std::cmp::Reverse(a.updated));
        Rules {
            waiting,
            kept,
            retired,
        }
    }

    fn rule_row(&self, l: &Lesson) -> RuleRow {
        let mut places: Vec<String> = Vec::new();
        for e in &l.evidence {
            if let Some(key) = self.scopes.get(&e.session).and_then(repository_scope)
                && !places.iter().any(|p| p == key)
            {
                places.push(key.to_owned());
            }
        }
        let scope = l.rule_scope();
        let into_note = scope.as_ref().is_some_and(RuleScope::is_note);
        let note = l
            .target
            .as_ref()
            .filter(|_| into_note)
            .map(|t| t.note.to_string_lossy().into_owned());
        let serving = match &scope {
            Some(RuleScope::Note(Some(id))) => self
                .workspaces
                .iter()
                .find(|w| w.id.as_deref() == Some(id.as_str())),
            Some(RuleScope::Note(None)) => self.workspaces.iter().find(|w| w.from_key),
            _ => None,
        };
        let reach = match &scope {
            None => Reach::Unknown,
            Some(RuleScope::Person) => Reach::Everywhere,
            Some(RuleScope::Repository(key)) => Reach::Repository(key.clone()),
            Some(RuleScope::Note(_)) => {
                serving.map_or(Reach::NoWorkspace, |w| Reach::Workspace(w.name.clone()))
            }
        };
        RuleRow {
            id: l.id.to_string(),
            title: l.title.clone(),
            rule: l.rule.clone(),
            origin: origin_words(&places, l),
            places,
            note,
            note_root: serving.map(|w| w.path.clone()),
            reach,
            why: l.why.clone().filter(|w| !w.trim().is_empty()),
            created: l.created,
            kept_at: l.kept.as_ref().map(|k| k.at),
            receipt: l.kept.as_ref().map(|k| k.receipt.to_string()),
            updated: l.updated,
            quotes: quotes(l),
            sessions: l.seen.sessions,
            from_you: l.kind == LessonKind::Correction,
            kept_by: l.kept.as_ref().and_then(|k| k.by),
            edited: l.kept.as_ref().is_some_and(|k| k.edited),
            checked: l.review.as_ref().map(|r| Checked {
                confirmed: r.verdict == Verdict::Confirm,
                at: r.at,
            }),
            retired: (l.status == LessonStatus::Dismissed).then(|| {
                if l.kept.is_some() {
                    Retirement::Undone
                } else {
                    Retirement::Dismissed
                }
            }),
        }
    }

    fn hook_failing(&self) -> Option<(usize, String)> {
        let since = self.now - Duration::days(1);
        let mut counts: Vec<(&str, usize)> = Vec::new();
        for r in self
            .runs
            .iter()
            .filter(|r| r.outcome == Outcome::Error && r.at >= since)
        {
            let event = r.event.as_str();
            match counts.iter_mut().find(|(e, _)| *e == event) {
                Some((_, n)) => *n += 1,
                None => counts.push((event, 1)),
            }
        }
        let (event, count) = counts
            .iter()
            .copied()
            .reduce(|best, next| if next.1 > best.1 { next } else { best })?;
        Some((count, event.replace('-', " ")))
    }

    fn health(&self, hooks: &Hooks) -> Vec<AppError> {
        let mut out = Vec::new();
        if self.set_up && hooks.with_hook == 0 && hooks.found > 0 {
            let agents = found_agents(self.cov);
            out.push(AppError::new(
                ErrorCode::HooksMissing {
                    agents: agents.clone(),
                },
                format!("No hook was found for: {}.", agents.join(", ")),
            ));
        }
        out.extend(self.dream_failed.iter().cloned());
        if let Some((count, hook)) = self.hook_failing() {
            out.push(AppError::new(
                ErrorCode::HookFailing {
                    count,
                    hook: hook.clone(),
                },
                format!("{count} runs of the {hook} hook ended in an error in the last 24 hours."),
            ));
        }
        if let Some(last) = self.last_success {
            let words = format!("The last successful nightly run was at {}.", clock(last));
            match doctor::lateness(last, self.now, self.scheduled) {
                Lateness::Missed => out.push(AppError::new(ErrorCode::NightlyMissed, words)),
                Lateness::Late => out.push(AppError::new(
                    ErrorCode::NightlyLate { overdue: false },
                    words,
                )),
                Lateness::Overdue => out.push(AppError::new(
                    ErrorCode::NightlyLate { overdue: true },
                    words,
                )),
                Lateness::OnTime => {}
            }
        }
        out
    }

    fn draft_need(&self) -> Option<DraftNeed> {
        if !self.drafting_skipped || !self.lessons.is_empty() {
            return None;
        }
        Some(match &self.model_missing {
            Some(looked_for) => DraftNeed::Model(looked_for.clone()),
            None => DraftNeed::Draft,
        })
    }

    fn next_step(&self, hooks: &Hooks) -> Option<Action> {
        if !self.set_up {
            return Some(Action::of("Set up Cyber", ActionKind::SetUpCyber));
        }
        let gap = self.cov.open.iter().any(|o| o.command.is_some());
        if gap || (hooks.with_hook == 0 && hooks.found > 0) {
            return Some(Action::of("Set up hooks", ActionKind::SetUpHooks));
        }
        let nothing_yet =
            self.cov.eligible == 0 && self.lessons.is_empty() && self.cov.outside_target.is_empty();
        nothing_yet.then(|| Action::of("Run now", ActionKind::RunNow))
    }

    fn status(&self, hooks: &Hooks, health: &[AppError], next_step: &Option<Action>) -> Status {
        let cov = self.cov;
        let line = |headline, first: &str, second: String, action| Status {
            headline,
            tone: Some(match headline {
                Headline::Working => Tone::Ok,
                _ => Tone::Bad,
            }),
            first: first.to_owned(),
            second,
            action,
            error: None,
        };
        if let Some(status) = problem_status(health, self.now, &self.dream_at) {
            return status;
        }
        if !self.set_up {
            return self.empty();
        }
        let problem = cov.eligible >= NOT_WORKING_FROM
            && cov.covered * 100 < cov.eligible * NOT_WORKING_BELOW_PERCENT;
        if problem {
            let p = cov.covered * 100 / cov.eligible;
            return line(
                Headline::NotWorking,
                "Cyber is not working",
                format!(
                    "{p}% of {} sessions got their memory in {} days.",
                    cov.eligible, WINDOW_DAYS
                ),
                next_step
                    .clone()
                    .or_else(|| Some(Action::of("Show checks", ActionKind::ShowChecks))),
            );
        }
        if cov.eligible == 0 && self.lessons.is_empty() && cov.outside_target.is_empty() {
            return self.empty();
        }
        let second = match (cov.share().percent(), cov.measured()) {
            (Some(_), true) if hooks.missing > 0 => missing_hooks(hooks.missing),
            (Some(_), true) => format!("Next nightly run at {}", self.dream_at),
            (Some(_), false) => format!(
                "Measuring: {} of {} sessions so far",
                cov.eligible, NOT_WORKING_FROM
            ),
            _ => self.absent.map_or_else(
                || "No session has started yet".to_owned(),
                |a| a.text().to_owned(),
            ),
        };
        line(Headline::Working, "Cyber is working", second, None)
    }

    fn empty(&self) -> Status {
        let (first, second) = if self.set_up {
            (
                "Cyber is waiting for sessions",
                format!(
                    "It learns from them, and the first nightly run is at {}.",
                    self.dream_at
                ),
            )
        } else {
            (
                "Cyber isn't set up yet",
                "Set it up, and it starts learning from your sessions.".to_owned(),
            )
        };
        Status {
            headline: Headline::Empty,
            tone: None,
            first: first.to_owned(),
            second,
            action: None,
            error: None,
        }
    }
}

pub fn problem_status(health: &[AppError], now: OffsetDateTime, dream_at: &str) -> Option<Status> {
    let shown = present(health, now, next_dream(now, dream_at))?;
    Some(Status {
        headline: Headline::Problem,
        tone: Some(shown.tone),
        first: shown.headline,
        second: shown.sentence,
        action: shown.action,
        error: worst(health).cloned(),
    })
}

fn miss_row(m: &Miss) -> MissRow {
    MissRow {
        session: m.session.clone(),
        started: m.started,
        agent: agent_name(m.agent.as_str()),
        reason: m.reason,
        why: m.why.clone(),
    }
}

fn origin_words(places: &[String], l: &Lesson) -> String {
    match places {
        [first] => repository_label(first),
        [first, rest @ ..] => format!("{} and {} more", repository_label(first), rest.len()),
        [] => match l.links.source.as_deref() {
            Some(source) => {
                let agent = source.split(':').next().unwrap_or(source);
                format!("from {}'s memory", agent_name(agent))
            }
            None => match l.evidence.iter().find_map(|e| e.project.clone()) {
                Some(project) => project,
                None => "from your sessions".to_owned(),
            },
        },
    }
}

fn found_agents(cov: &Coverage) -> Vec<String> {
    let found = |s: RowState| {
        !matches!(
            s,
            RowState::Off | RowState::Excluded | RowState::NotAProfile
        )
    };
    let mut out: Vec<String> = Vec::new();
    for row in &cov.rows {
        if row.state.is_some_and(found) {
            let name = agent_name(row.agent.as_str());
            if !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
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

pub fn missing_hooks(n: usize) -> String {
    if n == 1 {
        "1 profile has no hook yet".to_owned()
    } else {
        format!("{n} profiles have no hook yet")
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
    let missing = cov.open.iter().filter(|o| o.command.is_some()).count();
    let problem = cov.eligible >= NOT_WORKING_FROM
        && cov.covered * 100 < cov.eligible * NOT_WORKING_BELOW_PERCENT;
    let tone = if problem {
        Tone::Bad
    } else if with.len() < all.len() || missing > 0 {
        Tone::Warn
    } else {
        Tone::Ok
    };
    Hooks {
        with_hook: with.len(),
        found: all.len(),
        missing,
        tone,
    }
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
        Inputs::new(now, cov, no_scopes())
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
    fn a_working_home_says_so_and_when_it_runs_next() {
        let cov = measured(214, 211);
        let d = inputs(&cov, datetime!(2026-12-09 12:00 UTC)).build();
        assert_eq!(d.status.headline, Headline::Working);
        assert_eq!(d.status.first, "Cyber is working");
        assert_eq!(
            d.status.second,
            format!("Next nightly run at {DEFAULT_DREAM_AT}")
        );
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
            s.action.map(|a| (a.label, a.kind)),
            Some(("Run again", ActionKind::RunAgain))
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
    fn a_new_install_has_one_next_step_and_no_second_headline() {
        let cov = empty_cov();
        let mut i = inputs(&cov, datetime!(2026-12-09 12:00 UTC));
        i.set_up = false;
        let o = i.build();
        assert_eq!(o.status.headline, Headline::Empty);
        assert_eq!(o.status.first, "Cyber isn't set up yet");
        assert_eq!(o.next_step.map(|a| a.kind), Some(ActionKind::SetUpCyber));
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
