//! The app's state, with no window code: the section and each section's
//! stack of views, Memory's notes list, selections by id, the reload's
//! one-running-one-waiting rule, and the actions run this session.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use hippo_core::config::{Config, Workspace};
use hippo_core::dream::{self, History};
use hippo_view::setup::{self, Setup};
use hippo_view::status::{self, Status};
use hippo_view::{brain, dreaming, sessions};
use time::OffsetDateTime;
use ulid::Ulid;

use crate::actions::Ctx;
use crate::rows::Panels;

/// A section: the four the top bar names, the older views (⌘1 to ⌘6) and
/// Settings (`Manage` in code; ⌘, and the top bar's gear).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Section {
    /// The night map's views (`docs/designs/app-night-map.md`).
    Morning,
    Brain,
    Agents,
    Guard,
    Home,
    Inbox,
    Fleet,
    /// What went wrong, which agent did it and whether it had been told.
    Incidents,
    Memory,
    Manage,
}

impl Section {
    pub const ALL: [Section; 10] = [
        Section::Morning,
        Section::Brain,
        Section::Agents,
        Section::Guard,
        Section::Home,
        Section::Inbox,
        Section::Fleet,
        Section::Incidents,
        Section::Memory,
        Section::Manage,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Section::Morning => "Morning",
            Section::Brain => "Brain",
            Section::Agents => "Agents",
            Section::Guard => "Guard",
            Section::Home => "Home",
            Section::Inbox => "Inbox",
            Section::Fleet => "Fleet",
            Section::Incidents => "Incidents",
            Section::Memory => "Memory",
            Section::Manage => "Settings",
        }
    }

    /// The view the section opens on.
    pub fn root(self) -> Tab {
        match self {
            Section::Morning => Tab::Morning,
            Section::Brain => Tab::Brain,
            Section::Agents => Tab::Agents,
            Section::Guard => Tab::Guard,
            Section::Home => Tab::Home,
            Section::Inbox => Tab::Inbox,
            Section::Fleet => Tab::Fleet,
            Section::Incidents => Tab::Incidents,
            Section::Memory => Tab::Memory,
            Section::Manage => Tab::Manage,
        }
    }
}

/// What the main view shows: a section's own view, or an item opened from
/// it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tab {
    /// The last night pass and what waits on the person.
    Morning,
    /// The notes as a map.
    Brain,
    /// Accounts and sessions by what they need.
    Agents,
    /// The guard's incidents in plain words.
    Guard,
    /// The Ask bar, headroom, the inbox and the fleet at a glance.
    Home,
    /// The answer to a question asked in the Ask bar.
    Ask,
    /// Dreaming changes to look at, and the recent runs.
    Inbox,
    /// Today's sessions and each profile's headroom.
    Fleet,
    /// What went wrong this week.
    Incidents,
    /// The notes list beside the selected (else the entry) note.
    Memory,
    /// Settings, and what later steps bring.
    Manage,
    /// One incident's page, by its id.
    Incident(String),
    Note(PathBuf),
    Session {
        id: String,
        ordinal: Option<u32>,
    },
    Proposal(Ulid),
    /// A session's context x-ray: what it was given, what it used, what it
    /// searched for, and its claims' evidence.
    Xray(String),
    /// A sub-task of a session as its own page: task `ord` of
    /// session `session`'s tasks, in call order.
    Task {
        session: String,
        ord: usize,
    },
    /// The start block for a new agent on the Ask bar's task (Brief mode).
    Brief,
    /// A dreaming run, by its report file.
    Report(PathBuf),
    /// The notes that need attention, from the linter.
    Attention,
    Context,
    Help,
}

impl Tab {
    /// Whether two tabs show the same item. A session's tab is one per
    /// session whatever turn it is scrolled to.
    pub fn same_item(&self, other: &Tab) -> bool {
        match (self, other) {
            (Tab::Session { id: a, .. }, Tab::Session { id: b, .. }) => a == b,
            _ => self == other,
        }
    }

    /// A section's own view, not an item opened from it.
    pub fn is_root(&self) -> bool {
        matches!(
            self,
            Tab::Morning
                | Tab::Brain
                | Tab::Agents
                | Tab::Guard
                | Tab::Home
                | Tab::Inbox
                | Tab::Fleet
                | Tab::Incidents
                | Tab::Memory
                | Tab::Manage
        )
    }

    /// The title when nothing better is known.
    pub fn default_title(&self) -> String {
        match self {
            Tab::Morning => "Morning".to_owned(),
            Tab::Brain => "Brain".to_owned(),
            Tab::Agents => "Agents".to_owned(),
            Tab::Guard => "Guard".to_owned(),
            Tab::Home => "Home".to_owned(),
            Tab::Ask => "Ask".to_owned(),
            Tab::Brief => "Brief a new agent".to_owned(),
            Tab::Inbox => "Inbox".to_owned(),
            Tab::Fleet => "Fleet".to_owned(),
            Tab::Incidents => "Incidents".to_owned(),
            Tab::Incident(_) => "Incident".to_owned(),
            Tab::Memory => "Memory".to_owned(),
            Tab::Manage => "Settings".to_owned(),
            Tab::Note(path) => path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string()),
            Tab::Session { id, .. } => crate::rows::id_title(id),
            Tab::Xray(id) => crate::rows::id_title(id),
            Tab::Task { .. } => "Sub-task".to_owned(),
            Tab::Proposal(id) => format!("Proposal {id}"),
            Tab::Report(path) => report_title(path),
            Tab::Attention => "Needs attention".into(),
            Tab::Context => "Context".into(),
            Tab::Help => "Help".into(),
        }
    }
}

/// A day's short title: `Sun 8 Nov`.
pub fn edition_title(date: time::Date) -> String {
    date.format(time::macros::format_description!(
        "[weekday repr:short] [day padding:none] [month repr:short]"
    ))
    .unwrap_or_else(|_| date.to_string())
}

/// A run's title from its report's file name: `Run 2026-11-08`, and
/// `Run 2026-11-08 #2` for a later run that day.
pub fn report_title(path: &std::path::Path) -> String {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem = name.strip_suffix("-dream.md").unwrap_or(&name);
    // `<YYYY-MM-DD>` or `<YYYY-MM-DD>-<n>`.
    match (stem.get(..10), stem.get(10..)) {
        (Some(date), Some(rest)) if rest.starts_with('-') => format!("Run {date} #{}", &rest[1..]),
        (Some(date), _) => format!("Run {date}"),
        _ => format!("Run {stem}"),
    }
}

/// Where the person is: a section, and in each section a stack of its own
/// view with the items opened from it. There is no tab bar: an item opened
/// is pushed, the back link pops it, and choosing a section shows the top
/// of its stack (or, when it is already shown, its own view).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nav {
    current: Section,
    stacks: BTreeMap<Section, Vec<Tab>>,
}

impl Default for Nav {
    fn default() -> Nav {
        Nav {
            current: Section::Morning,
            stacks: Section::ALL.iter().map(|s| (*s, vec![s.root()])).collect(),
        }
    }
}

impl Nav {
    pub fn section(&self) -> Section {
        self.current
    }

    fn stack_mut(&mut self) -> &mut Vec<Tab> {
        self.stacks
            .entry(self.current)
            .or_insert_with(|| vec![self.current.root()])
    }

    /// The current section's stack, its own view first.
    pub fn stack(&self) -> &[Tab] {
        self.stacks.get(&self.current).map_or(&[], Vec::as_slice)
    }

    /// How deep the current section's stack is (1: its own view).
    pub fn depth(&self) -> usize {
        self.stack().len()
    }

    /// What the main view shows.
    pub fn active_tab(&self) -> Option<&Tab> {
        self.stack().last()
    }

    /// Chooses `section`. Chosen again while shown, it goes back to its
    /// own view.
    pub fn select(&mut self, section: Section) {
        if self.current == section {
            self.stack_mut().truncate(1);
        } else {
            self.current = section;
        }
    }

    /// Opens `tab` in the current section: the item on top is updated in
    /// place when it is the same item; otherwise `tab` is pushed.
    pub fn open(&mut self, tab: Tab) {
        let stack = self.stack_mut();
        if stack.last().is_some_and(|t| t.same_item(&tab)) {
            *stack.last_mut().expect("checked") = tab;
            return;
        }
        if tab.is_root() {
            stack.truncate(1);
            return;
        }
        stack.push(tab);
    }

    /// Shows `tab` in place of the item on top (a selection moving through
    /// a list), or pushes it when the section's own view is on top.
    pub fn show_preview(&mut self, tab: Tab) {
        let stack = self.stack_mut();
        if stack.len() > 1 {
            stack.pop();
        }
        if !tab.is_root() {
            stack.push(tab);
        }
    }

    /// A link followed: the item opens on top.
    pub fn follow(&mut self, tab: Tab, _double: bool) {
        self.open(tab);
    }

    /// Back to `tab` when it is below on the stack (a crumb followed);
    /// otherwise `tab` opens on top.
    pub fn back_to(&mut self, tab: Tab) {
        let stack = self.stack_mut();
        if let Some(i) = stack.iter().rposition(|t| t.same_item(&tab)) {
            stack.truncate(i + 1);
            return;
        }
        self.open(tab);
    }

    /// Back to what was shown before; `false` at the section's own view.
    pub fn back(&mut self) -> bool {
        let stack = self.stack_mut();
        if stack.len() > 1 {
            stack.pop();
            true
        } else {
            false
        }
    }
}

/// The notes list's smallest and largest width, in points.
pub const DOCK_MIN: f32 = 200.0;
pub const DOCK_MAX: f32 = 480.0;
/// Its width at launch, in points.
pub const DOCK_DEFAULT: f32 = 280.0;

/// Memory's notes list: how wide, shown or hidden.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dock {
    /// The width the user dragged to, in pixels; `None` is the default, which
    /// scales with the text size.
    pub dragged_width: Option<f32>,
    pub visible: bool,
}

impl Default for Dock {
    fn default() -> Self {
        Dock {
            dragged_width: None,
            visible: true,
        }
    }
}

impl Dock {
    /// A width in pixels dragged to, kept between the bounds (which scale
    /// with the text like every length, `scale_factor` being points to pixels).
    pub fn drag_to(&mut self, pixels: f32, scale_factor: f32) {
        self.dragged_width = Some(pixels.clamp(DOCK_MIN * scale_factor, DOCK_MAX * scale_factor));
    }
}

/// The text size steps: 80% to 200% of the theme's size, in 10% steps.
pub const SCALE_MIN: f32 = 0.8;
pub const SCALE_MAX: f32 = 2.0;

/// The session's text scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextScale(u8);

impl Default for TextScale {
    fn default() -> Self {
        TextScale(10)
    }
}

impl TextScale {
    pub fn value(self) -> f32 {
        f32::from(self.0) / 10.0
    }

    pub fn larger(&mut self) {
        self.0 = (self.0 + 1).min((SCALE_MAX * 10.0) as u8);
    }

    pub fn smaller(&mut self) {
        self.0 = (self.0 - 1).max((SCALE_MIN * 10.0) as u8);
    }

    pub fn reset(&mut self) {
        *self = TextScale::default();
    }

    pub fn percent(self) -> u32 {
        u32::from(self.0) * 10
    }
}

/// One reload runs at a time; one asked for while another runs waits, and
/// further requests join the waiting one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Reloader {
    running: bool,
    waiting: bool,
}

impl Reloader {
    /// A reload is asked for. `true` means start it now.
    pub fn request(&mut self) -> bool {
        if self.running {
            self.waiting = true;
            false
        } else {
            self.running = true;
            true
        }
    }

    /// The running reload ended. `true` means the waiting one starts now.
    pub fn finish(&mut self) -> bool {
        self.running = false;
        if self.waiting {
            self.waiting = false;
            self.running = true;
            true
        } else {
            false
        }
    }

    #[cfg(test)]
    pub fn running(&self) -> bool {
        self.running
    }
}

/// What Morning's repeats figure is computed from. `hippo stats repeats`
/// reads every person-typed turn in the index, over a minute on a large one,
/// so the app computes it once per key and not on every reload: ingest
/// rewrites the index, `hippo lessons scan` rewrites the groups, and the
/// weeks move on with the day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepeatsKey {
    ingest: Option<OffsetDateTime>,
    groups: Option<SystemTime>,
    day: time::Date,
}

impl RepeatsKey {
    pub fn new(
        ingest: Option<OffsetDateTime>,
        groups: Option<SystemTime>,
        day: time::Date,
    ) -> RepeatsKey {
        RepeatsKey {
            ingest,
            groups,
            day,
        }
    }

    /// The key for a home at `now`: the last ingest the status already
    /// holds, the groups file's modification time, and the UTC day.
    pub fn of(cfg: &Config, status: Option<&Status>, now: OffsetDateTime) -> RepeatsKey {
        let groups = std::fs::metadata(hippo_core::lessons::groups::Store::path(&cfg.home))
            .and_then(|m| m.modified())
            .ok();
        RepeatsKey::new(status.and_then(|s| s.last_ingest), groups, now.date())
    }
}

/// How long the figure may take before its placeholder shows, so a fast
/// computation does not flash one.
pub const REPEATS_SKELETON_AFTER: std::time::Duration = std::time::Duration::from_millis(200);

/// What Morning draws where the repeats figure goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skeleton {
    /// Nothing is pending.
    None,
    /// Pending, not yet long enough for a placeholder: the room is kept.
    Hidden,
    /// Pending: the figure's shape.
    Shown,
}

/// What a reload does about the repeats figure.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// Computed already for this key: show it.
    Have(hippo_core::lessons::repeats::Report),
    /// A computation is running; its end shows the figure. Until then the
    /// last good report (see [`RepeatsFigure::last`]) is shown, if any.
    Wait,
    /// Start the computation now.
    Start,
    /// The computation for this key failed: nothing is shown, no placeholder
    /// and no room kept, and it is not computed again until the key changes.
    Failed,
}

/// What the end of a computation means.
#[derive(Debug, Clone, PartialEq)]
pub enum Finished {
    /// It was for the key the window wants: show this (`None`: it failed,
    /// and nothing is shown).
    Show(Option<hippo_core::lessons::repeats::Report>),
    /// A newer key is wanted: start its computation now. The report is the
    /// last good one, to show on the window's Night meanwhile (`None`: there
    /// is none, and the placeholder shows).
    Start(RepeatsKey, Option<hippo_core::lessons::repeats::Report>),
}

/// Morning's repeats figure, apart from the reload: one computation runs at
/// a time, the last report is kept for its key, and the placeholder waits
/// [`REPEATS_SKELETON_AFTER`].
#[derive(Debug, Clone, Default)]
pub struct RepeatsFigure {
    done: Option<(RepeatsKey, hippo_core::lessons::repeats::Report)>,
    running: Option<RepeatsKey>,
    wanted: Option<RepeatsKey>,
    failed: Option<RepeatsKey>,
    since: Option<std::time::Instant>,
}

impl RepeatsFigure {
    /// A reload ended with `key`.
    pub fn ask(&mut self, key: RepeatsKey, now: std::time::Instant) -> Ask {
        self.wanted = Some(key.clone());
        if let Some((k, report)) = &self.done
            && *k == key
        {
            self.since = None;
            return Ask::Have(report.clone());
        }
        if self.failed.as_ref() == Some(&key) {
            self.since = None;
            return Ask::Failed;
        }
        // The placeholder is only for a figure never seen: while a newer key
        // computes, the last good report stays up.
        if self.done.is_none() {
            self.since.get_or_insert(now);
        }
        if self.running.is_some() {
            return Ask::Wait;
        }
        self.running = Some(key);
        Ask::Start
    }

    /// The last good report, whatever its key.
    pub fn last(&self) -> Option<&hippo_core::lessons::repeats::Report> {
        self.done.as_ref().map(|(_, r)| r)
    }

    /// The computation for `key` ended with `report`. A failure is
    /// remembered for its key, which is not asked for again until it changes.
    pub fn finish(
        &mut self,
        key: RepeatsKey,
        report: Option<hippo_core::lessons::repeats::Report>,
    ) -> Finished {
        self.running = None;
        if let Some(r) = &report {
            self.done = Some((key.clone(), r.clone()));
            self.failed = None;
        } else {
            self.failed = Some(key.clone());
        }
        match self.wanted.clone() {
            Some(wanted) if wanted != key => {
                self.running = Some(wanted.clone());
                let shown = self.last().cloned();
                if shown.is_none() {
                    self.since.get_or_insert(std::time::Instant::now());
                }
                Finished::Start(wanted, shown)
            }
            _ => {
                self.since = None;
                Finished::Show(report)
            }
        }
    }

    /// How long until the placeholder is due, when it is hidden for now.
    pub fn skeleton_in(&self, now: std::time::Instant) -> Option<std::time::Duration> {
        match (self.skeleton(now), self.since) {
            (Skeleton::Hidden, Some(t)) => {
                Some(REPEATS_SKELETON_AFTER.saturating_sub(now.duration_since(t)))
            }
            _ => None,
        }
    }

    /// What to draw in the figure's place at `now`.
    pub fn skeleton(&self, now: std::time::Instant) -> Skeleton {
        match self.since {
            None => Skeleton::None,
            Some(t) if now.duration_since(t) < REPEATS_SKELETON_AFTER => Skeleton::Hidden,
            Some(_) => Skeleton::Shown,
        }
    }
}

/// The selected item of each section, by id (a note's path), kept across
/// reloads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selections(BTreeMap<Section, String>);

impl Selections {
    pub fn select(&mut self, section: Section, id: impl Into<String>) {
        self.0.insert(section, id.into());
    }

    pub fn get(&self, section: Section) -> Option<&str> {
        self.0.get(&section).map(String::as_str)
    }

    /// After a reload: keeps the selection when its item still exists, and
    /// otherwise clears it and returns the notice saying so.
    pub fn reconcile(&mut self, section: Section, exists: impl Fn(&str) -> bool) -> Option<String> {
        let id = self.0.get(&section)?;
        if exists(id) {
            return None;
        }
        let id = self.0.remove(&section)?;
        Some(format!(
            "The selected {} item ({id}) is gone after the reload.",
            section.name()
        ))
    }
}

/// What a reload reads: whether hippo is set up and, when it is, the status
/// bar's data, the notes and dreaming lists, today's fleet and what needs
/// the person.
#[derive(Debug, Clone)]
pub struct Loaded {
    pub setup: Setup,
    pub status: Option<Status>,
    pub panels: Option<Panels>,
    /// Today's sessions and each profile's headroom.
    pub fleet: Option<hippo_view::fleet::Fleet>,
    /// Why there is no fleet, when there is none.
    pub fleet_error: Option<String>,
    /// What needs the person (the dreaming review) and hippo's health.
    pub home: Option<hippo_view::home::Home>,
    /// Every session's title from the rollup, for items opened by id.
    pub titles: HashMap<String, String>,
    /// The Ask bar's suggestions: recent sessions' topics.
    pub suggestions: Vec<String>,
    /// Each opened session's indexed turn count.
    pub turns: HashMap<String, u64>,
    /// Each opened session's (and its sub-agents') title, project and
    /// parent.
    pub about: HashMap<String, hippo_view::sessions::About>,
    /// The lessons waiting in the Inbox, newest first.
    pub lessons: Vec<hippo_core::lessons::Lesson>,
    /// The last lessons scan.
    pub lessons_state: Option<hippo_core::lessons::State>,
    /// The team's shared Inbox, when it is on for this workspace on this
    /// Mac (`[team] inbox = "shared"`, accepted).
    pub team: Option<TeamInbox>,
    /// This week's incidents and session counts.
    pub incidents: Option<crate::incidents::Data>,
    /// Memory's map: every note with its reads, size, edits and freshness.
    pub memory: Option<hippo_view::memory::Map>,
    /// What keeps hippo from working, as Settings shows it: `ingest
    /// is off`, `hook not installed`.
    pub gaps: Vec<String>,
    /// The night map's models: Morning, the strip, Brain's map, Guard.
    pub night: Option<hippo_view::night::Night>,
    /// Morning's panel: the start block for a task, and the task.
    pub start_block: Option<(String, hippo_core::brief::Brief)>,
    /// Rules the person kept, newest first.
    pub kept_rules: Vec<String>,
}

impl Loaded {
    pub fn ready(&self) -> bool {
        matches!(self.setup, Setup::Ready { .. } | Setup::HistoryOnly { .. })
    }
}

/// Reads everything a reload reads, at `now`. Blocks; the app calls it on the
/// background executor. Writes nothing.
pub fn load(home: &Path, now: OffsetDateTime) -> Loaded {
    // Dev-only: HIPPO_APP_TIMING prints how long each part took, on stderr.
    let timing = std::env::var_os("HIPPO_APP_TIMING").is_some();
    let mut last = std::time::Instant::now();
    let mut lap = |what: &str| {
        if timing {
            eprintln!("load {what}: {} ms", last.elapsed().as_millis());
            last = std::time::Instant::now();
        }
    };
    let setup = setup::load(home);
    let (status, panels) = match &setup {
        Setup::Ready { cfg, ws } => (Some(status::load(cfg, ws, now)), Some(load_panels(cfg, ws))),
        Setup::HistoryOnly { cfg } => (Some(status::load_history(cfg, now)), None),
        _ => (None, None),
    };
    lap("setup, status and panels");
    let mut loaded = Loaded {
        setup,
        status,
        panels,
        fleet: None,
        fleet_error: None,
        home: None,
        titles: HashMap::new(),
        suggestions: Vec::new(),
        turns: HashMap::new(),
        about: HashMap::new(),
        lessons: Vec::new(),
        lessons_state: None,
        team: None,
        incidents: None,
        memory: None,
        gaps: Vec::new(),
        night: None,
        start_block: None,
        kept_rules: Vec::new(),
    };
    if let Setup::Ready { cfg, .. } = &loaded.setup {
        loaded.lessons = hippo_core::lessons::pending(&cfg.home).unwrap_or_default();
        loaded.lessons_state = hippo_core::lessons::State::load(&cfg.home);
    }
    if let Setup::Ready { cfg, ws } = &loaded.setup {
        loaded.team = TeamInbox::load(cfg, ws);
    }
    let offset = crate::ui::status::local_offset();
    if loaded.ready() {
        let user = hippo_core::config::user_home();
        loaded.gaps = hippo_view::manage::setup_gaps(loaded.setup.workspace(), user.as_deref());
    }
    lap("lessons, team and gaps");
    if let Some(cfg) = loaded.setup.config().cloned() {
        let rollup = hippo_core::rollup::Rollup::open(&cfg.home).ok().flatten();
        loaded.incidents = crate::incidents::load(&cfg.home, now);
        lap("incidents");
        match fleet_at(&cfg, rollup.as_ref(), now) {
            Ok(f) => loaded.fleet = Some(f),
            Err(e) => loaded.fleet_error = Some(e),
        }
        if let Some(r) = rollup.as_ref() {
            loaded.titles = r.titles().unwrap_or_default();
            loaded.suggestions = suggestions(r, now);
        }
        lap("fleet, titles and suggestions");
        loaded.home = load_home(&loaded, rollup.as_ref(), now, offset);
        lap("home");
        if let Setup::Ready { cfg, ws } = &loaded.setup {
            loaded.night = hippo_view::night::load(cfg, ws, now, offset).ok();
            lap("night");
            let mut kept: Vec<hippo_core::lessons::Lesson> = hippo_core::lessons::list(&cfg.home)
                .unwrap_or_default()
                .into_iter()
                .filter(|l| l.status == hippo_core::lessons::Status::Kept)
                .collect();
            kept.sort_by_key(|l| std::cmp::Reverse(l.updated));
            loaded.kept_rules = kept.into_iter().map(|l| l.rule).collect();
            // The panel's task: the newest session's topic, else the entry
            // note's (an empty task still gives the required notes).
            let task = loaded.suggestions.first().cloned().unwrap_or_default();
            loaded.start_block = hippo_core::brief::run(cfg, ws, &task)
                .ok()
                .map(|b| (task, b));
            lap("start block");
        }
        if let (Some(panels), Some(ws)) = (loaded.panels.as_ref(), loaded.setup.workspace()) {
            // The x-ray's fleet week: what start blocks cost.
            let fleet = rollup
                .as_ref()
                .and_then(|r| hippo_view::memory::fleet(ws, r, now));
            lap("memory's fleet week");
            loaded.memory = Some(hippo_view::memory::load(&hippo_view::memory::Inputs {
                ws,
                brain: &panels.brain,
                history: panels.history.as_ref().ok(),
                rollup: rollup.as_ref(),
                fleet: fleet.as_ref(),
                now,
                offset,
            }));
            lap("memory");
        }
    }
    loaded
}

/// Today's fleet at `now`: the transcripts under the roots, the usage
/// cache and the rollup, read-only.
fn fleet_at(
    cfg: &Config,
    rollup: Option<&hippo_core::rollup::Rollup>,
    now: OffsetDateTime,
) -> Result<hippo_view::fleet::Fleet, String> {
    let offset = crate::ui::status::local_offset();
    let roots = hippo_core::adapters::transcript_roots(cfg);
    let snap = hippo_core::usage::Snapshot::read(&cfg.home, &roots, now, offset)
        .map_err(|e| e.to_string())?;
    let mut fleet = hippo_view::fleet::build(&hippo_view::fleet::Inputs {
        now,
        offset,
        roots: &roots,
        rollup,
        usage: &snap,
    });
    // The kept rules each session started with.
    if let Some(r) = rollup {
        let lessons = hippo_core::lessons::list(&cfg.home).unwrap_or_default();
        hippo_view::fleet::serve_rules(&mut fleet.rows, r, &lessons);
    }
    Ok(fleet)
}

/// Today's fleet, now: what the fleet's 30-second refresh reads.
pub fn load_fleet(cfg: &Config) -> Result<hippo_view::fleet::Fleet, String> {
    let rollup = hippo_core::rollup::Rollup::open(&cfg.home).ok().flatten();
    fleet_at(cfg, rollup.as_ref(), OffsetDateTime::now_utc())
}

/// Up to six topics of the newest top-level sessions of the last week,
/// each a few words of its title.
fn suggestions(rollup: &hippo_core::rollup::Rollup, now: OffsetDateTime) -> Vec<String> {
    let Ok(mut recent) = rollup.sessions_in(now - time::Duration::days(7), now) else {
        return Vec::new();
    };
    recent.retain(|s| s.facts.parent.is_none() && !s.facts.automated);
    recent.sort_by_key(|s| std::cmp::Reverse(s.facts.last_turn));
    let mut out: Vec<String> = Vec::new();
    for s in recent {
        let Some(title) = s.facts.title.as_deref() else {
            continue;
        };
        let topic = topic_of(title);
        if topic.split_whitespace().count() < 2 {
            continue;
        }
        if !out.iter().any(|t| t.eq_ignore_ascii_case(&topic)) {
            out.push(topic);
        }
        if out.len() == 6 {
            break;
        }
    }
    out
}

/// A title's topic, as a chip shows it: the part after a `project:`
/// prefix, up to its first comma, bracket or dash, at most four words.
pub fn topic_of(title: &str) -> String {
    let title = title.split_once(": ").map_or(title, |(_, t)| t);
    let cut = [",", "(", " — ", " – ", " - ", ";", ":", ". "]
        .iter()
        .filter_map(|m| title.find(m))
        .min()
        .unwrap_or(title.len());
    title[..cut]
        .split_whitespace()
        .take(4)
        .collect::<Vec<_>>()
        .join(" ")
}

/// What needs the person (the dreaming review) and hippo's health, from the
/// dreaming history and its review marks and the rollup. Writes nothing.
pub fn load_home(
    loaded: &Loaded,
    rollup: Option<&hippo_core::rollup::Rollup>,
    now: OffsetDateTime,
    offset: time::UtcOffset,
) -> Option<hippo_view::home::Home> {
    let cfg = loaded.setup.config()?;
    let ws = loaded.setup.workspace();
    let marked = ws
        .and_then(|ws| hippo_core::dream::seen::marked(ws).ok())
        .unwrap_or_default();
    let panels = loaded.panels.as_ref();
    let history = panels.and_then(|p| p.history.as_ref().ok());
    let runs: &[dreaming::Run] = panels
        .and_then(|p| p.dreaming.as_ref().ok())
        .map_or(&[], |d| d.runs.as_slice());
    let notes: &[brain::NoteRow] = panels.map_or(&[], |p| p.brain.rows.as_slice());
    let profiles: Vec<String> = rollup
        .and_then(|r| r.summary().ok())
        .map(|s| s.profiles)
        .unwrap_or_default();
    Some(hippo_view::home::build(&hippo_view::home::Inputs {
        now,
        offset,
        today: None,
        yesterday: None,
        rollup,
        ws,
        history,
        marked: &marked,
        notes,
        runs,
        status: loaded.status.as_ref(),
        profiles: &profiles,
        ingest_interval_minutes: cfg.ingest_interval_minutes,
        dream_at: &cfg.dream_at,
    }))
}

/// Reads the three panels' lists. Writes nothing.
fn load_panels(cfg: &Config, ws: &Workspace) -> Panels {
    let history = dream::history(ws).map_err(|e| e.to_string());
    let empty = History {
        changes: Vec::new(),
        unreadable: Vec::new(),
    };
    let brain = brain::load(ws, history.as_ref().unwrap_or(&empty));
    let sessions = sessions::load(ws).map_err(|e| e.to_string());
    let dreaming = match &history {
        Ok(h) => dreaming::load(ws, h).map_err(|e| e.to_string()),
        Err(e) => Err(e.clone()),
    };
    let mut attention = brain::attention(&brain, &ws.notes_dir);
    // The notes with no frontmatter that changed last come first: they are
    // the ones in use.
    let modified: HashMap<&Path, SystemTime> = brain
        .rows
        .iter()
        .filter_map(|r| {
            let t = std::fs::metadata(ws.root.join(&r.path))
                .and_then(|m| m.modified())
                .ok()?;
            Some((r.path.as_path(), t))
        })
        .collect();
    attention
        .no_frontmatter
        .sort_by_key(|(p, _)| std::cmp::Reverse(modified.get(p.as_path()).copied()));
    Panels {
        brain,
        sessions,
        history,
        dreaming,
        attention,
        notes_dir: ws.notes_dir.clone(),
        dream_at: cfg.dream_at.clone(),
    }
}

/// The app's state.
#[derive(Debug, Clone, Default)]
pub struct AppState {
    pub tabs: Nav,
    pub dock: Dock,
    pub scale: TextScale,
    pub selections: Selections,
    /// Ids of the actions run this session, newest first.
    pub ran: Vec<&'static str>,
    pub notices: Vec<String>,
}

impl AppState {
    /// Notes that an action ran, for the palette's order.
    pub fn note_action(&mut self, id: &'static str) {
        self.ran.retain(|r| *r != id);
        self.ran.insert(0, id);
    }

    pub fn ctx(&self, setup_ready: bool, filter_has_text: bool, picker_open: bool) -> Ctx {
        Ctx {
            setup_ready,
            depth: self.tabs.depth(),
            memory: self.tabs.section() == Section::Memory,
            filter_has_text,
            picker_open,
            active_file: false,
            revert_ready: false,
            confirm_open: false,
            brain_note: false,
            brain_arranged: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(name: &str) -> Tab {
        Tab::Note(PathBuf::from(name))
    }

    #[test]
    fn each_section_keeps_its_own_stack_and_opens_on_its_top() {
        let mut n = Nav::default();
        assert_eq!(n.active_tab(), Some(&Tab::Morning));
        n.select(Section::Home);
        assert_eq!(n.active_tab(), Some(&Tab::Home));
        n.open(Tab::Ask);
        n.open(Tab::Session {
            id: "s1".into(),
            ordinal: None,
        });
        assert_eq!(n.depth(), 3);
        n.select(Section::Fleet);
        assert_eq!(n.active_tab(), Some(&Tab::Fleet));
        n.open(note("a.md"));
        n.select(Section::Home);
        assert!(
            matches!(n.active_tab(), Some(Tab::Session { .. })),
            "Home kept its stack"
        );
        // Chosen again while shown: back to its own view.
        n.select(Section::Home);
        assert_eq!(n.active_tab(), Some(&Tab::Home));
        n.select(Section::Fleet);
        assert_eq!(n.active_tab(), Some(&note("a.md")));
    }

    #[test]
    fn back_pops_to_the_sections_own_view_and_no_further() {
        let mut n = Nav::default();
        n.open(Tab::Ask);
        assert!(n.back());
        assert_eq!(n.active_tab(), Some(&Tab::Morning));
        assert!(!n.back());
        assert_eq!(n.depth(), 1);
    }

    #[test]
    fn the_same_item_updates_in_place_and_a_preview_replaces_the_top() {
        let mut n = Nav::default();
        let s = |ordinal| Tab::Session {
            id: "s1".into(),
            ordinal,
        };
        n.open(s(None));
        n.open(s(Some(7)));
        assert_eq!(n.depth(), 2);
        assert_eq!(n.active_tab(), Some(&s(Some(7))));
        n.select(Section::Memory);
        n.show_preview(note("a.md"));
        n.show_preview(note("b.md"));
        assert_eq!(n.stack(), &[Tab::Memory, note("b.md")]);
        // A section's own view opened clears what was on top.
        n.open(Tab::Memory);
        assert_eq!(n.stack(), &[Tab::Memory]);
    }

    #[test]
    fn the_dock_width_stays_between_its_bounds() {
        let mut d = Dock::default();
        d.drag_to(10.0, 1.0);
        assert_eq!(d.dragged_width, Some(DOCK_MIN));
        d.drag_to(10_000.0, 2.0);
        assert_eq!(d.dragged_width, Some(DOCK_MAX * 2.0));
        d.drag_to(300.0, 1.0);
        assert_eq!(d.dragged_width, Some(300.0));
    }

    #[test]
    fn the_text_scale_runs_from_80_to_200_percent_in_steps_of_ten() {
        let mut s = TextScale::default();
        assert_eq!(s.percent(), 100);
        for _ in 0..20 {
            s.larger();
        }
        assert_eq!(s.percent(), 200);
        for _ in 0..20 {
            s.smaller();
        }
        assert_eq!(s.percent(), 80);
        s.reset();
        assert_eq!(s.value(), 1.0);
    }

    #[test]
    fn one_reload_runs_and_at_most_one_waits() {
        let mut r = Reloader::default();
        assert!(r.request());
        assert!(!r.request());
        assert!(!r.request());
        assert!(r.finish(), "the waiting reload starts");
        assert!(!r.finish());
        assert!(!r.running());
    }

    fn key(n: i64) -> RepeatsKey {
        RepeatsKey::new(
            Some(OffsetDateTime::UNIX_EPOCH + time::Duration::hours(n)),
            None,
            time::macros::date!(2026 - 11 - 08),
        )
    }

    fn report() -> hippo_core::lessons::repeats::Report {
        hippo_core::lessons::repeats::Report {
            weeks: Vec::new(),
            breakdown: Vec::new(),
            covered_from: None,
            backfilled: true,
        }
    }

    #[test]
    fn the_repeats_are_computed_once_per_key_and_not_on_every_reload() {
        let t0 = std::time::Instant::now();
        let mut r = RepeatsFigure::default();
        assert_eq!(r.ask(key(1), t0), Ask::Start);
        assert_eq!(r.ask(key(1), t0), Ask::Wait, "a reload while it runs");
        assert_eq!(
            r.finish(key(1), Some(report())),
            Finished::Show(Some(report()))
        );
        // Nothing changed in the index since: the report is reused.
        assert_eq!(r.ask(key(1), t0), Ask::Have(report()));
        assert_eq!(r.ask(key(1), t0), Ask::Have(report()));
        // An ingest changed it: computed again.
        assert_eq!(r.ask(key(2), t0), Ask::Start);
    }

    #[test]
    fn one_computation_runs_at_a_time_and_a_newer_key_follows_it() {
        let t0 = std::time::Instant::now();
        let mut r = RepeatsFigure::default();
        assert_eq!(r.ask(key(1), t0), Ask::Start);
        // The index changed while it ran: no second scan beside the first.
        assert_eq!(r.ask(key(2), t0), Ask::Wait);
        // The first ends for a key nobody wants now: it is not shown, and the
        // newer key starts.
        assert_eq!(
            r.finish(key(1), Some(report())),
            Finished::Start(key(2), Some(report()))
        );
        assert_eq!(
            r.finish(key(2), Some(report())),
            Finished::Show(Some(report()))
        );
    }

    #[test]
    fn a_failed_key_shows_nothing_and_is_not_tried_again_but_a_new_key_is() {
        let t0 = std::time::Instant::now();
        let later = t0 + std::time::Duration::from_secs(5);
        let mut r = RepeatsFigure::default();
        assert_eq!(r.ask(key(1), t0), Ask::Start);
        assert_eq!(r.finish(key(1), None), Finished::Show(None));
        assert_eq!(r.skeleton(later), Skeleton::None);
        // The next reload, same key: no scan, no placeholder, no room kept.
        assert_eq!(r.ask(key(1), later), Ask::Failed);
        assert_eq!(r.ask(key(1), later), Ask::Failed);
        assert_eq!(r.skeleton(later), Skeleton::None);
        // The index changed: tried again.
        assert_eq!(r.ask(key(2), later), Ask::Start);
        assert_eq!(
            r.finish(key(2), Some(report())),
            Finished::Show(Some(report()))
        );
        assert_eq!(r.ask(key(2), later), Ask::Have(report()));
    }

    #[test]
    fn a_newer_key_keeps_the_earlier_report_up_without_a_placeholder() {
        let t0 = std::time::Instant::now();
        let later = t0 + std::time::Duration::from_secs(5);
        let much_later = t0 + std::time::Duration::from_secs(10);
        let mut r = RepeatsFigure::default();
        // Nothing yet: the placeholder is for this.
        assert_eq!(r.ask(key(1), t0), Ask::Start);
        assert_eq!(r.skeleton(later), Skeleton::Shown);
        r.finish(key(1), Some(report()));
        // An ingest that changed nothing still makes a new key.
        assert_eq!(r.ask(key(2), later), Ask::Start);
        assert_eq!(r.last(), Some(&report()), "the earlier report is shown");
        assert_eq!(r.skeleton(much_later), Skeleton::None);
        assert_eq!(r.ask(key(2), later), Ask::Wait);
        assert_eq!(r.last(), Some(&report()));
        assert_eq!(r.skeleton(much_later), Skeleton::None);
    }

    #[test]
    fn a_finished_report_reaches_the_window_when_a_newer_key_started() {
        let t0 = std::time::Instant::now();
        let mut r = RepeatsFigure::default();
        assert_eq!(r.ask(key(1), t0), Ask::Start);
        assert_eq!(r.ask(key(2), t0), Ask::Wait);
        // The window's Night is not given the report by Show: Start carries it.
        assert_eq!(
            r.finish(key(1), Some(report())),
            Finished::Start(key(2), Some(report()))
        );
        // A failure with nothing earlier carries nothing: the placeholder stays.
        let mut r = RepeatsFigure::default();
        r.ask(key(1), t0);
        r.ask(key(2), t0);
        assert_eq!(r.finish(key(1), None), Finished::Start(key(2), None));
    }

    #[test]
    fn the_placeholder_waits_200_ms_and_goes_when_the_figure_arrives() {
        let t0 = std::time::Instant::now();
        let ms = std::time::Duration::from_millis;
        let mut r = RepeatsFigure::default();
        assert_eq!(r.skeleton(t0), Skeleton::None);
        r.ask(key(1), t0);
        assert_eq!(r.skeleton(t0), Skeleton::Hidden);
        assert_eq!(r.skeleton(t0 + ms(199)), Skeleton::Hidden);
        assert_eq!(r.skeleton(t0 + ms(200)), Skeleton::Shown);
        // A reload while it runs does not start the wait again.
        r.ask(key(1), t0 + ms(5000));
        assert_eq!(r.skeleton(t0 + ms(5000)), Skeleton::Shown);
        r.finish(key(1), Some(report()));
        assert_eq!(r.skeleton(t0 + ms(5001)), Skeleton::None);
    }

    #[test]
    fn a_selection_is_kept_by_id_and_cleared_with_a_notice_when_its_item_is_gone() {
        let mut s = Selections::default();
        s.select(Section::Memory, "notes/a.md");
        assert_eq!(s.reconcile(Section::Memory, |id| id == "notes/a.md"), None);
        let notice = s.reconcile(Section::Memory, |_| false).unwrap();
        assert!(notice.contains("notes/a.md"), "{notice}");
        assert_eq!(s.get(Section::Memory), None);
    }

    #[test]
    fn the_actions_run_are_kept_newest_first_without_repeats() {
        let mut s = AppState::default();
        s.note_action("Reload");
        s.note_action("ToggleDock");
        s.note_action("Reload");
        assert_eq!(s.ran, ["Reload", "ToggleDock"]);
    }

    #[test]
    fn a_topic_is_a_few_words_of_a_title() {
        assert_eq!(
            topic_of("hippo: make the Edition honest"),
            "make the Edition honest"
        );
        assert_eq!(
            topic_of("hippo: Fleet & memory app, part 1 (shell, Home)"),
            "Fleet & memory app"
        );
        assert_eq!(
            topic_of("Album desktop update rollback script"),
            "Album desktop update rollback"
        );
    }

    /// A reload writes nothing under the home or the workspace.
    #[test]
    #[allow(clippy::disallowed_methods)] // the test builds a temporary hippo home
    fn a_reload_changes_no_file() {
        use hippo_core::config::{InitOptions, init_in};
        use std::fs;
        use walk::snapshot;

        mod walk {
            use std::path::{Path, PathBuf};
            use std::time::SystemTime;
            pub fn snapshot(root: &Path) -> Vec<(PathBuf, u64, SystemTime)> {
                let mut out = Vec::new();
                let mut stack = vec![root.to_path_buf()];
                while let Some(dir) = stack.pop() {
                    for entry in std::fs::read_dir(&dir).unwrap() {
                        let path = entry.unwrap().path();
                        let meta = std::fs::symlink_metadata(&path).unwrap();
                        if meta.is_dir() {
                            stack.push(path.clone());
                        }
                        out.push((path, meta.len(), meta.modified().unwrap()));
                    }
                }
                out.sort();
                out
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let ws = dir.path().join("ws");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&ws).unwrap();
        init_in(
            &home,
            InitOptions {
                workspace: Some(ws),
                notes_dir: Some("notes".into()),
                entry_note: Some("index.md".into()),
                add_roots: Vec::new(),
                force: false,
            },
        )
        .unwrap();
        let before = snapshot(dir.path());
        let loaded = load(&home, OffsetDateTime::now_utc());
        assert!(loaded.ready());
        assert_eq!(snapshot(dir.path()), before);
    }
}

/// The shared Inbox as the app shows it (`docs/designs/team-brain.md`).
#[derive(Debug, Clone)]
pub struct TeamInbox {
    /// One entry per group of linked lesson directories.
    pub entries: Vec<hippo_core::lessons::team::Entry>,
    /// The person's handle (`member`), once set.
    pub member: Option<String>,
    /// The handle to offer when none is set: the local part of
    /// `git config user.email`.
    pub suggested: Option<String>,
    /// Whether the person said yes (`share_lessons = "rules"`).
    pub sharing: bool,
    /// Lessons of theirs the Share dialog would write, while not sharing.
    pub shareable: Vec<hippo_core::lessons::Lesson>,
}

impl TeamInbox {
    fn load(cfg: &Config, ws: &hippo_core::config::Workspace) -> Option<TeamInbox> {
        use hippo_core::lessons::team;
        if !team::enabled(ws) {
            return None;
        }
        let sharing = team::Share::of(cfg) == team::Share::Rules;
        Some(TeamInbox {
            entries: team::entries(ws),
            member: cfg.member.clone(),
            suggested: cfg
                .member
                .is_none()
                .then(|| team::suggested_handle(&ws.root))
                .flatten(),
            sharing,
            shareable: if sharing {
                Vec::new()
            } else {
                hippo_core::lessons::shareable(cfg, ws).unwrap_or_default()
            },
        })
    }

    /// Whether lesson record `id` is one of the shared entries, as its
    /// own directory: the Inbox then shows the shared entry only.
    pub fn shares(&self, l: &hippo_core::lessons::Lesson) -> bool {
        let dir = hippo_core::lessons::team::dir_name(l.id);
        self.entries
            .iter()
            .any(|e| e.holds(&dir) || l.shared.as_deref().is_some_and(|d| e.holds(d)))
    }
}
