use std::path::PathBuf;
use std::time::{Duration, Instant};

use rune::{Key, KeyEvent, LiveRegion, TextEdit, Tx};

use crate::State;
use crate::data::agent_name;
use crate::onboard::{
    self, AgentPlan, Change, Delivered, Detected, DraftChange, Drafting, Estimate, Phase, Reading,
    Status, Waiting,
};
use crate::run::{Ask, Item, Message};
use crate::tokens::motion;
use crate::ui::error::{AppError, ErrorCode};
use crate::ui::toast::Toast;
use crate::welcome_name::{MOST, Typer};

pub const SEEN_EVERY: Duration = Duration::from_secs(5);

pub const CAPSULE: [&str; 7] = [
    "Install", "Agents", "Read", "Draft", "Keep", "Hooks", "Nightly",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Hello,
    Install,
    Detect,
    Index,
    Draft,
    Keep,
    Deliver,
    Schedule,
    Done,
}

impl Step {
    pub fn capsule(self) -> Option<usize> {
        match self {
            Step::Hello => None,
            Step::Install => Some(0),
            Step::Detect => Some(1),
            Step::Index => Some(2),
            Step::Draft => Some(3),
            Step::Keep => Some(4),
            Step::Deliver => Some(5),
            Step::Schedule => Some(6),
            Step::Done => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Step::Hello => "Hello",
            Step::Install => "Install",
            Step::Detect => "Detect",
            Step::Index => "Index",
            Step::Draft => "Draft",
            Step::Keep => "Keep",
            Step::Deliver => "Deliver",
            Step::Schedule => "Schedule",
            Step::Done => "Done",
        }
    }

    pub fn back(self) -> Option<Step> {
        match self {
            Step::Hello => None,
            Step::Install => Some(Step::Hello),
            Step::Detect => Some(Step::Install),
            Step::Index => Some(Step::Detect),
            Step::Draft => Some(Step::Index),
            Step::Keep => Some(Step::Draft),
            Step::Deliver => Some(Step::Keep),
            Step::Schedule => Some(Step::Deliver),
            Step::Done => None,
        }
    }

    pub fn return_presses(self) -> bool {
        matches!(
            self,
            Step::Hello | Step::Install | Step::Detect | Step::Keep | Step::Done
        )
    }

    pub fn writes(self) -> bool {
        !matches!(self, Step::Hello | Step::Done)
    }

    pub fn hero(self) -> bool {
        matches!(self, Step::Hello | Step::Done)
    }

    pub fn leaves_by_skip(self) -> bool {
        matches!(self, Step::Hello | Step::Install | Step::Detect)
    }

    pub fn from_status(status: &Status) -> Option<Step> {
        match status.phase {
            Phase::Done => None,
            Phase::NotStarted => Some(Step::Hello),
            Phase::InProgress | Phase::Skipped => match status.resume_at.as_deref() {
                Some("install") | None => Some(Step::Hello),
                Some("detect") => Some(Step::Detect),
                Some("index") => Some(Step::Index),
                Some("draft") => Some(Step::Index),
                Some("keep") => Some(Step::Keep),
                Some("deliver") => Some(Step::Deliver),
                Some("schedule") => Some(Step::Schedule),
                Some(_) => None,
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Engine {
    pub path: PathBuf,
    pub version: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Check {
    #[default]
    Fine,
    TooOld,
    Broken(String),
}

#[derive(Clone, Debug, Default)]
pub struct Heard {
    pub status: Option<Status>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Probe {
    Idle,
    Pending(Instant),
    Ready(Detected),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadState {
    Idle,
    Running,
    Failed(String),
}

pub const DEFAULT_NIGHT: &str = "03:30";
pub const NIGHT_STEP: i32 = 15;
pub const DOCS_URL: &str = "https://vanitascaesar1.github.io/cyber/docs/quick-start.html";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HelloTab {
    #[default]
    Said,
    Rule,
}

pub fn night_stepped(text: &str, minutes: i32) -> String {
    let at = text.trim();
    let from = match at.split_once(':') {
        Some((h, m)) if crate::settings_edit::clock_valid(at) => {
            h.parse::<i32>().unwrap_or(0) * 60 + m.parse::<i32>().unwrap_or(0)
        }
        _ => 3 * 60 + 30,
    };
    let day = 24 * 60;
    let to = (from + minutes).rem_euclid(day);
    format!("{:02}:{:02}", to / 60, to % 60)
}

pub fn time_zone() -> String {
    let linked = std::fs::read_link("/etc/localtime")
        .ok()
        .and_then(|p| {
            let shown = p.to_string_lossy().into_owned();
            shown
                .split_once("zoneinfo/")
                .map(|(_, name)| name.to_owned())
        })
        .filter(|n| !n.is_empty());
    if let Some(name) = linked {
        return name;
    }
    let now = time::OffsetDateTime::now_utc();
    let off = cyber_core::usage::local_offset_at(now);
    let (h, m, _) = off.as_hms();
    if m == 0 {
        format!("UTC{h:+}")
    } else {
        format!("UTC{h:+}:{:02}", m.abs())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Keep,
    Edit,
    Dismiss,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Kept,
    Dismissed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decided {
    pub id: String,
    pub title: String,
    pub rule: String,
    pub verdict: Verdict,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Undo {
    LeaveOut(String),
    TakeBack(String),
    Restore { id: String, taken_back: bool },
    Hooks(String),
    Schedule,
}

impl Undo {
    pub fn ask(&self) -> Ask {
        match self {
            Undo::LeaveOut(_) => Ask::LeaveOut,
            Undo::TakeBack(_) => Ask::UndoRule,
            Undo::Restore { .. } => Ask::RestoreRule,
            Undo::Hooks(_) => Ask::RemoveHooks,
            Undo::Schedule => Ask::RemoveSchedule,
        }
    }
}

#[derive(Clone)]
pub struct EditSheet {
    pub id: String,
    pub title: TextEdit,
    pub rule: TextEdit,
}

impl EditSheet {
    pub fn ready(&self) -> bool {
        !self.title.text.trim().is_empty() && !self.rule.text.trim().is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rest {
    Asking,
    Keeping,
    Stopped(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeepRest {
    pub titles: Vec<(String, String)>,
    pub phase: Rest,
}

impl KeepRest {
    pub fn kept(&self, waiting: &[Waiting]) -> Vec<String> {
        self.titles
            .iter()
            .filter(|(id, _)| !waiting.iter().any(|w| w.id == *id))
            .map(|(_, title)| title.clone())
            .collect()
    }

    pub fn left(&self, waiting: &[Waiting]) -> Vec<(String, String)> {
        self.titles
            .iter()
            .filter(|(id, _)| waiting.iter().any(|w| w.id == *id))
            .cloned()
            .collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BlockSize {
    pub kept: Option<u64>,
    pub with_current: Option<u64>,
    pub budget: Option<u64>,
    pub kept_run: Option<u64>,
    pub with_run: Option<u64>,
}

#[derive(Clone, Default)]
pub struct KeepState {
    pub at: usize,
    pub size: BlockSize,
    pub rest: Option<KeepRest>,
    pub waiting: Option<Vec<Waiting>>,
    pub total: usize,
    pub kept: usize,
    pub dismissed: usize,
    pub deciding: Option<(u64, How, String)>,
    pub decided: Vec<Decided>,
    pub edit: Option<EditSheet>,
    pub failed: Option<String>,
    pub leaving: bool,
}

impl KeepState {
    pub fn shown(&self) -> usize {
        let len = self.waiting.as_ref().map_or(0, Vec::len);
        self.at.min(len.saturating_sub(1))
    }

    pub fn current(&self) -> Option<&Waiting> {
        self.waiting.as_ref().and_then(|w| w.get(self.shown()))
    }

    pub fn place(&self) -> usize {
        self.kept + self.dismissed + self.shown() + 1
    }

    pub fn movable(&self) -> bool {
        self.deciding.is_none()
            && self.edit.is_none()
            && self.rest.is_none()
            && !self.leaving
            && self.failed.is_none()
    }

    pub fn keeping_rest(&self) -> bool {
        self.rest
            .as_ref()
            .is_some_and(|r| matches!(r.phase, Rest::Keeping))
    }

    pub fn kept_ids(&self) -> Vec<String> {
        self.decided
            .iter()
            .filter(|d| d.verdict == Verdict::Kept)
            .map(|d| d.id.clone())
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanState {
    Idle,
    Loading,
    Ready(Vec<AgentPlan>),
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HookRow {
    File(usize, usize),
    Out(usize, usize),
    Bare(usize),
}

impl HookRow {
    pub fn agent(self) -> usize {
        match self {
            HookRow::File(i, _) | HookRow::Out(i, _) | HookRow::Bare(i) => i,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moving {
    pub to: Step,
    pub back: bool,
    since: Instant,
    swapped: Option<Instant>,
}

impl Moving {
    pub fn leaving(&self) -> bool {
        self.swapped.is_none()
    }
}

#[derive(Clone)]
pub struct Welcome {
    pub step: Step,
    pub engine: Option<Engine>,
    pub detect: Probe,
    pub ticks: Vec<bool>,
    pub read: ReadState,
    pub read_run: Option<u64>,
    pub reading: Reading,
    pub moving: Option<Moving>,
    pub revisit: bool,
    pub undoing: Option<(u64, Undo)>,
    pub left_out: Vec<String>,
    pub hooks_removed: Vec<String>,
    pub scheduled: Option<String>,
    pub arrived: bool,
    pub frozen: Option<f32>,
    pub resumed: bool,
    pub confirmed: bool,
    pub announce: Option<String>,
    pub focus: Option<&'static str>,
    pub path_on_shell: bool,
    pub appeared: bool,
    pub estimate: Option<Estimate>,
    pub estimate_asked: bool,
    pub rerun: bool,
    pub redraft: bool,
    pub drafting: Drafting,
    pub draft_run: Option<u64>,
    pub draft_offered: bool,
    pub draft_started: bool,
    pub draft_all: bool,
    pub stopping: bool,
    pub keep: KeepState,
    pub start_block: Option<String>,
    pub plan: PlanState,
    pub agent_ticks: Vec<bool>,
    pub entries_open: Vec<bool>,
    pub delivering: bool,
    pub delivered: Option<Delivered>,
    pub seen: Vec<onboard::Seen>,
    pub seen_run: Option<u64>,
    pub seen_every: Duration,
    seen_asked: Option<Instant>,
    pub night: TextEdit,
    pub night_skipped: bool,
    pub hello_tab: HelloTab,
    pub sent_tab: bool,
    pub scheduling: Option<bool>,
    pub details_open: bool,
    pub error_of: Option<(u64, String)>,
    pub check: Check,
    pub checking: bool,
    pub heard: Heard,
    pub from_home: bool,
    pub copied: bool,
    pub bundle: Option<PathBuf>,
    pub bundle_run: Option<u64>,
    pub engine_run: Option<u64>,
    pub bundled_version: Option<String>,
    pub target: Option<PathBuf>,
    pub installing: Option<u64>,
    pub moved: bool,
    pub name: Typer,
    pub hello_run: Option<u64>,
    name_at: Option<Instant>,
    copy: Option<String>,
    open_docs: bool,
}

impl Welcome {
    pub fn grow_block(&mut self, rule: &str) {
        let line = format!("- {}\n", rule.trim());
        match self.start_block.as_mut() {
            Some(text) if !text.is_empty() => text.push_str(&line),
            _ => {
                self.start_block = Some(format!(
                    "rules (kept from your corrections; follow them):\n{line}"
                ));
            }
        }
    }

    pub fn at(step: Step) -> Welcome {
        Welcome {
            step,
            engine: None,
            detect: Probe::Idle,
            ticks: Vec::new(),
            read: ReadState::Idle,
            read_run: None,
            reading: Reading::default(),
            moving: None,
            revisit: false,
            undoing: None,
            left_out: Vec::new(),
            hooks_removed: Vec::new(),
            scheduled: None,
            arrived: false,
            frozen: None,
            resumed: step == Step::Index,
            confirmed: false,
            announce: None,
            focus: None,
            path_on_shell: true,
            appeared: false,
            estimate: None,
            estimate_asked: false,
            rerun: false,
            redraft: false,
            drafting: Drafting::default(),
            draft_run: None,
            draft_offered: false,
            draft_started: false,
            draft_all: false,
            stopping: false,
            keep: KeepState::default(),
            start_block: None,
            plan: PlanState::Idle,
            agent_ticks: Vec::new(),
            entries_open: Vec::new(),
            delivering: false,
            delivered: None,
            seen: Vec::new(),
            seen_run: None,
            seen_every: SEEN_EVERY,
            seen_asked: None,
            night: TextEdit::new(DEFAULT_NIGHT.to_owned()),
            night_skipped: false,
            hello_tab: HelloTab::default(),
            sent_tab: false,
            scheduling: None,
            details_open: false,
            error_of: None,
            check: Check::Fine,
            checking: false,
            heard: Heard::default(),
            from_home: false,
            copied: false,
            bundle: None,
            bundle_run: None,
            engine_run: None,
            bundled_version: None,
            target: None,
            installing: None,
            moved: false,
            name: Typer::default(),
            hello_run: None,
            name_at: None,
            copy: None,
            open_docs: false,
        }
    }

    pub fn brewed(&self) -> bool {
        self.engine
            .as_ref()
            .is_some_and(|e| onboard::is_homebrew(&e.path))
    }

    pub fn offers_install(&self) -> bool {
        self.step == Step::Install
            && self.bundle.is_some()
            && self.target.is_some()
            && match self.check {
                Check::Fine => self.engine.is_none(),
                Check::TooOld => !self.brewed(),
                Check::Broken(_) => false,
            }
    }

    pub fn installs(&self) -> bool {
        self.offers_install() && !self.moved
    }

    pub fn primary_writes(&self) -> bool {
        self.step.writes()
            && self.step != Step::Index
            && (self.step != Step::Install || self.offers_install())
    }

    pub fn engine_unusable(&self) -> bool {
        self.step == Step::Install && self.check != Check::Fine
    }

    pub fn update_line(&self) -> &'static str {
        self.engine
            .as_ref()
            .map_or(onboard::INSTALL_LINE, |e| onboard::update_line(&e.path))
    }

    pub fn busy(&self) -> bool {
        self.installing.is_some()
            || self.delivering
            || self.scheduling.is_some()
            || self.keep.deciding.is_some()
            || self.keep.keeping_rest()
            || self.keep.leaving
            || self.undoing.is_some()
    }

    pub fn rest_offered(&self) -> bool {
        self.step == Step::Keep
            && self.ready()
            && !self.busy()
            && self.keep.failed.is_none()
            && self.keep.edit.is_none()
            && self.keep.rest.is_none()
            && self.keep.waiting.as_ref().is_some_and(|w| w.len() >= 2)
    }

    pub fn read_here(&self) -> bool {
        self.confirmed && matches!(self.detect, Probe::Ready(_))
    }

    pub fn drafted(&self) -> bool {
        self.draft_run.is_some() || self.drafting.ended() || !self.drafting.drafts.is_empty()
    }

    pub fn earlier(&self) -> bool {
        match self.step {
            Step::Detect | Step::Index => matches!(self.detect, Probe::Idle),
            Step::Draft => !self.drafted() && !self.draft_offered,
            _ => false,
        }
    }

    pub fn can_back(&self) -> bool {
        self.ready() && !self.busy() && !(self.step == Step::Draft && self.draft_run.is_some())
    }

    pub fn draft_pending(&self) -> bool {
        self.step == Step::Draft && self.draft_offered && !self.draft_started
    }

    pub fn draft_sendable(&self) -> bool {
        self.draft_pending()
            && self
                .estimate
                .as_ref()
                .is_some_and(|e| e.model_found && e.calls > 0)
    }

    pub fn agents_done(&self) -> bool {
        self.step == Step::Detect && self.revisit && self.read_here()
    }

    pub fn keep_done(&self) -> bool {
        self.step == Step::Keep && self.revisit && !self.keep.decided.is_empty()
    }

    pub fn hooks_done(&self) -> bool {
        self.step == Step::Deliver
            && self
                .delivered
                .as_ref()
                .is_some_and(|d| !d.chosen.is_empty())
    }

    pub fn hooked_agents(&self) -> Vec<String> {
        self.delivered
            .iter()
            .flat_map(|d| d.agents.iter())
            .filter(|a| !self.hooks_removed.contains(a))
            .map(|a| agent_name(a))
            .collect()
    }

    pub fn seen_waiting(&self) -> bool {
        self.hooks_done() && self.seen.is_empty()
    }

    pub fn seen_due(&self) -> Option<Duration> {
        if !self.seen_waiting() || self.seen_run.is_some() {
            return None;
        }
        Some(match self.seen_asked {
            None => Duration::ZERO,
            Some(at) => self.seen_every.saturating_sub(at.elapsed()),
        })
    }

    pub fn seen_label_due(&self) -> Option<Duration> {
        if !self.hooks_done() {
            return None;
        }
        let latest = onboard::latest_seen(&self.seen)?;
        Some(onboard::ago_changes_in(
            time::OffsetDateTime::now_utc(),
            latest.at,
        ))
    }

    fn forget_seen(&mut self) {
        self.seen.clear();
        self.seen_run = None;
        self.seen_asked = None;
    }

    pub fn nightly_done(&self) -> bool {
        self.step == Step::Schedule && self.scheduled.is_some()
    }

    pub fn index_stuck(&self) -> bool {
        self.reading.failed.is_some()
            || matches!(self.detect, Probe::Failed(_))
            || self.nothing_found()
    }

    pub fn estimate_pending(&self) -> bool {
        self.step == Step::Index
            && self.estimate.is_none()
            && !self.index_stuck()
            && !self.earlier()
    }

    pub fn night_time(&self) -> String {
        self.night.text.trim().to_owned()
    }

    pub fn night_valid(&self) -> bool {
        crate::settings_edit::clock_valid(&self.night_time())
    }

    pub fn agents_ticked(&self) -> Vec<&AgentPlan> {
        match &self.plan {
            PlanState::Ready(agents) => agents
                .iter()
                .zip(&self.agent_ticks)
                .filter(|(_, on)| **on)
                .map(|(a, _)| a)
                .collect(),
            _ => Vec::new(),
        }
    }

    pub fn ready(&self) -> bool {
        self.moving.is_none()
    }

    pub fn detected(&self) -> Option<&Detected> {
        match &self.detect {
            Probe::Ready(d) => Some(d),
            _ => None,
        }
    }

    pub fn nothing_found(&self) -> bool {
        self.detected().is_some_and(|d| d.agents.is_empty())
    }

    pub fn primary_enabled(&self) -> bool {
        match self.step {
            Step::Hello => true,
            Step::Install if self.moved || self.installing.is_some() => false,
            Step::Install => match self.check {
                Check::Fine | Check::TooOld => {
                    (self.engine.is_some() || self.offers_install()) && !self.checking
                }
                Check::Broken(_) => !self.checking,
            },
            Step::Detect if self.earlier() || self.agents_done() => true,
            Step::Detect => {
                self.detected()
                    .is_some_and(|d| !d.agents.is_empty() && self.ticks.iter().any(|t| *t))
                    && matches!(self.read, ReadState::Running)
            }
            Step::Index if self.earlier() => true,
            Step::Index => {
                self.reading.ended
                    && self.reading.failed.is_none()
                    && self
                        .estimate
                        .as_ref()
                        .is_some_and(|e| e.model_found && e.calls > 0)
                    && !self.keep.leaving
            }
            Step::Draft if self.earlier() => true,
            Step::Draft if self.draft_pending() => self.draft_sendable(),
            Step::Draft => self.drafting.ended() && self.drafting.failed.is_none(),
            Step::Keep => {
                self.keep.waiting.is_some()
                    && self.keep.deciding.is_none()
                    && self.keep.edit.is_none()
                    && self.keep.rest.is_none()
                    && !self.keep.leaving
            }
            Step::Deliver => {
                self.delivered.is_some()
                    || (matches!(self.plan, PlanState::Ready(_))
                        && self.agent_ticks.iter().any(|t| *t)
                        && !self.delivering)
            }
            Step::Schedule => self.night_valid() && self.scheduling.is_none(),
            Step::Done => true,
        }
    }

    pub fn announcement(&self) -> String {
        match self.step.capsule() {
            Some(n) => format!("Step {} of {}, {}", n + 1, CAPSULE.len(), CAPSULE[n]),
            None if self.step == Step::Done => "Setup is done".to_owned(),
            None => "Welcome".to_owned(),
        }
    }

    pub fn draft_tabs(&self) -> bool {
        self.step == Step::Draft && !self.draft_pending() && self.estimate.is_some()
    }

    pub fn showing_sent(&self) -> bool {
        self.step == Step::Draft && (self.draft_pending() || (self.draft_tabs() && self.sent_tab))
    }

    pub fn hook_rows(&self) -> Vec<HookRow> {
        let PlanState::Ready(agents) = &self.plan else {
            return Vec::new();
        };
        let mut rows = Vec::new();
        for (i, a) in agents.iter().enumerate() {
            for n in 0..a.files.len() {
                rows.push(HookRow::File(i, n));
            }
            for n in 0..a.removes.len() {
                rows.push(HookRow::Out(i, n));
            }
            if a.files.is_empty() && a.removes.is_empty() {
                rows.push(HookRow::Bare(i));
            }
        }
        rows
    }

    pub fn nightly_summary(&self) -> Option<String> {
        self.scheduled.clone()
    }

    fn focus_key(step: Step) -> &'static str {
        match step {
            Step::Index | Step::Deliver | Step::Schedule => "welcome/evidence",
            _ => "welcome/primary",
        }
    }

    fn enter(&mut self, step: Step, back: bool) {
        self.step = step;
        self.revisit = back;
        self.focus = Some(Welcome::focus_key(step));
        self.announce = Some(self.announcement());
    }

    fn begin(&mut self, to: Step, back: bool, reduced: bool) {
        if reduced {
            self.enter(to, back);
            return;
        }
        self.moving = Some(Moving {
            to,
            back,
            since: Instant::now(),
            swapped: None,
        });
    }

    fn advance_motion(&mut self) -> Option<bool> {
        let m = self.moving?;
        let now = Instant::now();
        match m.swapped {
            None if now.duration_since(m.since).as_secs_f32() >= motion::STEP.exit => {
                self.enter(m.to, m.back);
                self.moving = Some(Moving {
                    swapped: Some(now),
                    ..m
                });
                Some(true)
            }
            Some(at) if now.duration_since(at).as_secs_f32() >= motion::STEP.enter => {
                self.moving = None;
                Some(false)
            }
            _ => None,
        }
    }

    fn advance_name(&mut self, still: bool, key: bool) -> bool {
        if self.step != Step::Hello || self.moving.is_some() || still || !key {
            self.name_at = None;
            return false;
        }
        let now = Instant::now();
        let secs = self
            .name_at
            .replace(now)
            .map_or(0.0, |at| now.duration_since(at).as_secs_f32());
        self.name.advance(secs)
    }

    fn name_wait(&self, still: bool, key: bool) -> Option<Duration> {
        let waits = self.step == Step::Hello && self.moving.is_none() && !still && key;
        waits.then(|| self.name.wait())
    }

    fn motion_wait(&self) -> Option<Duration> {
        let m = self.moving?;
        let now = Instant::now();
        let (from, len) = match m.swapped {
            None => (m.since, motion::STEP.exit),
            Some(at) => (at, motion::STEP.enter),
        };
        let left = len - now.duration_since(from).as_secs_f32();
        Some(Duration::from_secs_f32(left.max(0.0)))
    }

    pub fn tick_box(&mut self, i: usize) {
        if let Some(t) = self.ticks.get_mut(i) {
            *t = !*t;
        }
    }
}

#[derive(Default)]
pub enum Slot {
    #[default]
    None,
    Unasked,
    Asking {
        reopen: bool,
        heard: Heard,
    },
    Open(Box<Welcome>),
}

fn run_error(ask: Ask, code: Option<i32>, details: String) -> Toast {
    Toast::failure(
        AppError::new(
            ErrorCode::CommandFailed {
                args: ask.words(),
                code,
            },
            details,
        ),
        None,
    )
}

fn message_of(line: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    (v["event"] == "error")
        .then(|| v["message"].as_str().map(str::to_owned))
        .flatten()
}

impl State {
    pub fn welcome_open(&self) -> bool {
        matches!(self.welcome, Slot::Open(_))
    }

    pub fn welcome_asking(&self) -> bool {
        matches!(self.welcome, Slot::Asking { .. })
    }

    fn writes_refused(&self) -> bool {
        self.person.notice().is_some()
    }

    pub fn welcome_shown(&self) -> Option<&Welcome> {
        match &self.welcome {
            Slot::Open(w) => Some(w),
            _ => None,
        }
    }

    fn welcome_mut(&mut self) -> Option<&mut Welcome> {
        match &mut self.welcome {
            Slot::Open(w) => Some(w),
            _ => None,
        }
    }

    fn reduced(&self) -> bool {
        self.home_view.reduce_motion.get()
    }

    fn engine_path(&self) -> Option<PathBuf> {
        crate::run::resolve(&self.home, self.dirs.user_home.as_deref())
    }

    fn spawn(&mut self, ask: Ask) -> Option<u64> {
        self.spawn_with(ask, &[])
    }

    fn ask_engine_version(&mut self) {
        let run = self.spawn(Ask::Version);
        if let Some(w) = self.welcome_mut() {
            w.engine_run = run;
        }
    }

    fn spawn_with(&mut self, ask: Ask, extra: &[String]) -> Option<u64> {
        let bin = self.engine_path()?;
        Some(self.feed.start_with(ask, extra, bin, self.home.clone()))
    }

    pub fn ask_welcome(&mut self, reopen: bool) {
        let bin = self.engine_path().or_else(|| self.bundle.clone());
        let asked = bin.map(|bin| {
            self.feed
                .start_with(Ask::Status, &[], bin, self.home.clone())
        });
        if asked.is_some() {
            self.welcome = Slot::Asking {
                reopen,
                heard: Heard::default(),
            };
        } else {
            self.welcome = Slot::None;
        }
    }

    pub fn open_welcome(&mut self, step: Step) {
        let engine = self.engine_path().map(|path| Engine {
            path,
            version: None,
        });
        let mut w = Welcome::at(step);
        w.engine = engine;
        w.bundle = self.bundle.clone();
        w.target = self
            .dirs
            .user_home
            .as_deref()
            .map(|u| u.join(".local/bin/cyber"));
        w.moved = self
            .app_exe
            .as_deref()
            .is_some_and(crate::run::translocated);
        w.path_on_shell = self.path_has_local_bin();
        w.focus = Some(Welcome::focus_key(step));
        w.announce = Some(w.announcement());
        w.bundle_run = self
            .bundle
            .clone()
            .map(|bin| self.feed.start(Ask::Version, bin, self.home.clone()));
        self.welcome = Slot::Open(Box::new(w));
        self.ask_engine_version();
        match step {
            Step::Detect => self.begin_detect(),
            Step::Index => self.begin_resume(),
            Step::Keep => self.begin_keep(),
            Step::Deliver => self.begin_deliver(),
            Step::Schedule => self.note_scheduled(),
            Step::Hello => self.begin_hello(),
            Step::Install | Step::Draft | Step::Done => {}
        }
    }

    pub fn welcome_again(&mut self) {
        if self.welcome_open() || self.welcome_asking() {
            return;
        }
        if self.engine_path().is_none() {
            self.reopen_welcome();
            return;
        }
        self.open_welcome(Step::Hello);
        if let Some(w) = self.welcome_mut() {
            w.rerun = true;
        }
    }

    fn path_has_local_bin(&self) -> bool {
        let Some(user) = self.dirs.user_home.as_deref() else {
            return true;
        };
        let local = user.join(".local/bin");
        std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d == local))
    }

    fn begin_hello(&mut self) {
        let Some(bin) = self.engine_path().or_else(|| self.bundle.clone()) else {
            return;
        };
        let run = self.feed.start(Ask::Detect, bin, self.home.clone());
        if let Some(w) = self.welcome_mut() {
            w.hello_run = Some(run);
        }
    }

    fn is_seen_run(&self, run: u64) -> bool {
        self.welcome_shown()
            .is_some_and(|w| w.seen_run == Some(run))
    }

    fn poll_seen(&mut self) {
        if self.welcome_shown().and_then(Welcome::seen_due) != Some(Duration::ZERO) {
            return;
        }
        let run = self.spawn(Ask::Status);
        if let Some(w) = self.welcome_mut() {
            w.seen_run = run;
            w.seen_asked = Some(Instant::now());
        }
    }

    fn seen_line(&mut self, line: &str) -> bool {
        let Some(seen) = onboard::hooks_seen(line) else {
            return false;
        };
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        let Some(latest) = onboard::latest_seen(&seen) else {
            return false;
        };
        if !w.hooks_done() {
            return false;
        }
        w.announce = Some(onboard::session_started(latest.rules));
        w.seen = seen;
        true
    }

    fn is_hello_run(&self, run: u64) -> bool {
        self.welcome_shown()
            .is_some_and(|w| w.hello_run == Some(run))
    }

    fn hello_detect(&mut self, run: u64, line: Option<&str>) -> bool {
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        if w.hello_run != Some(run) {
            return false;
        }
        let Some(line) = line else {
            w.hello_run = None;
            return true;
        };
        if let Some(found) = Detected::parse(line) {
            let mut agents: Vec<&onboard::Agent> = found.agents.iter().collect();
            agents.sort_by_key(|a| std::cmp::Reverse(a.sessions));
            w.name.offer(
                agents
                    .into_iter()
                    .take(MOST)
                    .map(|a| agent_name(&a.tool))
                    .collect(),
            );
        }
        true
    }

    fn begin_detect(&mut self) {
        if let Some(w) = self.welcome_mut() {
            w.detect = Probe::Pending(Instant::now());
            w.read = ReadState::Idle;
            w.read_run = None;
            w.reading = Reading::default();
            w.confirmed = false;
        }
        if self.spawn(Ask::Detect).is_none() {
            self.welcome_failed("Cyber isn't installed where the app looks.");
        }
    }

    fn begin_resume(&mut self) {
        if let Some(w) = self.welcome_mut() {
            w.detect = Probe::Pending(Instant::now());
            w.reading = Reading::default();
        }
        if self.spawn(Ask::Detect).is_none() {
            self.welcome_failed("Cyber isn't installed where the app looks.");
        }
    }

    fn welcome_failed(&mut self, why: &str) {
        if let Some(w) = self.welcome_mut() {
            w.detect = Probe::Failed(why.to_owned());
        }
    }

    fn start_read(&mut self) {
        let run = self.spawn(Ask::Read);
        if let Some(w) = self.welcome_mut() {
            w.read_run = run;
            w.read = if run.is_some() {
                ReadState::Running
            } else {
                ReadState::Failed("Cyber isn't installed where the app looks.".to_owned())
            };
        }
    }

    fn abandon_read(&mut self) -> bool {
        let Some(run) = self.welcome_shown().and_then(|w| w.read_run) else {
            return false;
        };
        if self.welcome_shown().is_some_and(|w| w.confirmed) {
            return false;
        }
        let sent = self.feed.send(run, "{\"abandon\":true}");
        if let Some(w) = self.welcome_mut() {
            w.read = ReadState::Idle;
            w.read_run = None;
        }
        sent
    }

    pub fn welcome_primary(&mut self) -> bool {
        let reduced = self.reduced();
        let Some(w) = self.welcome_shown() else {
            return false;
        };
        if !w.ready() || !w.primary_enabled() {
            return false;
        }
        if w.primary_writes() && self.writes_refused() {
            return false;
        }
        let installs = w.installs();
        let (earlier, again, drafted, agents_done, pending) = (
            w.earlier(),
            w.read_here(),
            w.drafted(),
            w.agents_done(),
            w.draft_pending(),
        );
        match w.step {
            Step::Hello => self.move_to(Step::Install, false, reduced),
            Step::Install => match w.check {
                Check::Fine | Check::TooOld if installs => self.start_install(),
                Check::Fine => {
                    self.move_to(Step::Detect, false, reduced);
                    if !again {
                        self.begin_detect();
                    }
                }
                Check::TooOld => self.copy_update_line(),
                Check::Broken(_) => {
                    self.welcome_check_again();
                }
            },
            Step::Detect if earlier || agents_done => self.move_to(Step::Index, false, reduced),
            Step::Detect => self.confirm_read(reduced),
            Step::Index if earlier || drafted => self.move_to(Step::Draft, false, reduced),
            Step::Index => self.open_draft(reduced),
            Step::Draft if pending => self.start_draft(),
            Step::Draft => self.go_keep(reduced),
            Step::Keep => self.review_hooks(reduced),
            Step::Deliver => self.install_hooks_step(reduced),
            Step::Schedule => self.run_nightly(),
            Step::Done => self.finish_welcome(),
        }
        true
    }

    fn finish_welcome(&mut self) {
        let off = self
            .welcome_shown()
            .is_some_and(|w| w.night_skipped && w.scheduled.is_none());
        self.welcome = Slot::None;
        if off {
            self.toast(
                Toast::info("The nightly run is off")
                    .detail("Turn it on in Settings, under Schedule."),
            );
        }
        self.reload_after_write();
    }

    fn move_to(&mut self, to: Step, back: bool, reduced: bool) {
        if to == Step::Schedule {
            self.note_scheduled();
        }
        if let Some(w) = self.welcome_mut() {
            w.begin(to, back, reduced);
        }
    }

    fn note_scheduled(&mut self) {
        let on = self.dirs.user_home.as_deref().is_some_and(|h| {
            h.join("Library/LaunchAgents/dev.cyber.dream.plist")
                .is_file()
        });
        let at = self.overview().map(|o| o.dream_at.clone());
        if let Some(w) = self.welcome_mut() {
            w.scheduled = on.then(|| at.unwrap_or_else(|| w.night_time()));
        }
    }

    fn confirm_read(&mut self, reduced: bool) {
        let Some(w) = self.welcome_shown() else {
            return;
        };
        let Some(d) = w.detected() else {
            return;
        };
        let folders = d.chosen(&w.ticks);
        let Some(run) = w.read_run else {
            return;
        };
        let line = serde_json::json!({ "confirm": folders }).to_string();
        if !self.feed.send(run, &line) {
            if let Some(w) = self.welcome_mut() {
                w.read = ReadState::Failed("The read isn't listening.".to_owned());
            }
            return;
        }
        if let Some(w) = self.welcome_mut() {
            w.confirmed = true;
        }
        self.move_to(Step::Index, false, reduced);
    }

    pub fn welcome_leave(&mut self) -> bool {
        let reduced = self.reduced();
        let Some(w) = self.welcome_shown() else {
            return false;
        };
        if w.engine_unusable() {
            return self.leave_without_engine();
        }
        if self.writes_refused() {
            return false;
        }
        if !w.ready() || w.busy() || w.estimate_pending() {
            return false;
        }
        match w.step {
            Step::Hello | Step::Install | Step::Detect => self.leave_by_skip(),
            Step::Index => self.skip_drafting(),
            Step::Draft if w.draft_pending() => self.skip_drafting(),
            Step::Draft => self.stop_drafting(reduced),
            Step::Keep => return false,
            Step::Deliver => self.skip_hooks(),
            Step::Schedule => self.skip_schedule(),
            Step::Done => return false,
        }
        true
    }

    fn leave_without_engine(&mut self) -> bool {
        let Some(w) = self.welcome_shown() else {
            return false;
        };
        if !w.ready() || w.installing.is_some() {
            return false;
        }
        if w.check == Check::TooOld {
            let version = w
                .engine
                .as_ref()
                .and_then(|e| e.version.as_deref())
                .map(onboard::bare_version);
            self.engine_old = Some(version);
        }
        self.welcome = Slot::None;
        self.note_engine_old();
        true
    }

    fn start_install(&mut self) {
        let Some(w) = self.welcome_shown() else {
            return;
        };
        let (Some(bundle), Some(dir)) = (
            w.bundle.clone(),
            w.target
                .as_deref()
                .and_then(std::path::Path::parent)
                .map(|d| d.to_string_lossy().into_owned()),
        ) else {
            return;
        };
        let run = self
            .feed
            .start_with(Ask::Install, &[dir], bundle, self.home.clone());
        if let Some(w) = self.welcome_mut() {
            w.installing = Some(run);
            w.copied = false;
            w.announce = Some("Adding Cyber to your terminal.".to_owned());
        }
    }

    fn install_ended(&mut self, run: u64, code: Option<i32>, stderr: String) -> bool {
        let why = self.details_of(run, stderr);
        let reduced = self.reduced();
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        if w.installing != Some(run) {
            return false;
        }
        w.installing = None;
        if code != Some(0) {
            self.toast(run_error(Ask::Install, code, why));
            return true;
        }
        let check = w.check.clone();
        let engine = self.engine_path().map(|path| Engine {
            path,
            version: None,
        });
        if let Some(w) = self.welcome_mut() {
            w.engine = engine;
        }
        self.ask_engine_version();
        match check {
            Check::Fine => {
                self.move_to(Step::Detect, false, reduced);
                self.begin_detect();
            }
            Check::TooOld => {
                self.welcome_check_again();
            }
            Check::Broken(_) => {}
        }
        true
    }

    fn copy_update_line(&mut self) {
        if let Some(w) = self.welcome_mut() {
            w.copy = Some(w.update_line().to_owned());
            w.copied = true;
            w.announce = Some("Copied the update line.".to_owned());
        }
    }

    pub fn welcome_check_again(&mut self) -> bool {
        let Some(w) = self.welcome_shown() else {
            return false;
        };
        if w.step != Step::Install
            || w.check == Check::Fine
            || w.checking
            || w.installing.is_some()
            || !w.ready()
        {
            return false;
        }
        let path = self.engine_path();
        if self.spawn(Ask::Status).is_none() {
            if let Some(w) = self.welcome_mut() {
                w.engine = None;
                w.check = Check::Broken("Cyber isn't installed where the app looks.".to_owned());
            }
            return true;
        }
        if let Some(w) = self.welcome_mut() {
            w.checking = true;
            w.heard = Heard::default();
            w.copied = false;
            w.engine = path.map(|path| Engine {
                path,
                version: None,
            });
        }
        self.ask_engine_version();
        true
    }

    pub fn show_engine_update(&mut self) {
        if self.welcome_open() || self.welcome_asking() {
            return;
        }
        self.open_welcome(Step::Install);
        if let Some(w) = self.welcome_mut() {
            w.check = Check::TooOld;
            w.from_home = true;
        }
        if !self.writes_refused() && self.welcome_shown().is_some_and(Welcome::installs) {
            self.start_install();
        }
    }

    pub fn note_engine_old(&mut self) {
        let want = self.engine_old.clone();
        let Some(overview) = self.data.data_mut().and_then(|d| d.overview_mut()) else {
            return;
        };
        overview
            .health
            .retain(|e| !matches!(e.code, ErrorCode::OnboardTooOld { .. }));
        if let Some(version) = want {
            overview
                .health
                .push(AppError::new(ErrorCode::OnboardTooOld { version }, ""));
        }
    }

    fn leave_by_skip(&mut self) {
        let reading = self
            .welcome_shown()
            .and_then(|w| w.read_run)
            .filter(|_| self.feed.is_running(Ask::Read));
        self.skip_quiet = self.welcome_shown().is_some_and(|w| w.rerun);
        self.welcome = Slot::None;
        match reading {
            Some(run) => {
                self.feed.send(run, "{\"abandon\":true}");
                self.skip_after_read = Some(run);
            }
            None => {
                if self.spawn(Ask::Skip).is_none()
                    && let Some(bundle) = self.bundle.clone()
                {
                    self.feed.start(Ask::Skip, bundle, self.home.clone());
                }
            }
        }
    }

    fn skip_drafting(&mut self) {
        if let Some(w) = self.welcome_mut() {
            if w.keep.leaving {
                return;
            }
            w.keep.leaving = true;
        }
        let ask = if self.drafting_is_skipped() {
            Ask::SkipDrafting
        } else {
            Ask::Leave
        };
        if self.spawn(ask).is_none()
            && let Some(w) = self.welcome_mut()
        {
            w.keep.leaving = false;
        }
    }

    fn drafting_is_skipped(&self) -> bool {
        self.welcome_shown().is_some_and(|w| {
            matches!(w.step, Step::Index | Step::Draft)
                && w.estimate
                    .as_ref()
                    .is_none_or(|e| e.calls > 0 || !e.model_found)
        })
    }

    pub fn draft_rules_again(&mut self) {
        if self.welcome_open() || self.welcome_asking() {
            return;
        }
        if self.engine_path().is_none() {
            self.reopen_welcome();
            return;
        }
        self.open_welcome(Step::Index);
        if let Some(w) = self.welcome_mut() {
            w.rerun = true;
        }
    }

    fn open_draft(&mut self, reduced: bool) {
        if let Some(w) = self.welcome_mut() {
            w.draft_offered = true;
        }
        self.move_to(Step::Draft, false, reduced);
    }

    fn start_draft(&mut self) {
        let Some(calls) = self
            .welcome_shown()
            .filter(|w| w.draft_sendable())
            .and_then(|w| w.estimate.as_ref())
            .map(|e| e.calls)
        else {
            return;
        };
        self.run_draft(calls);
    }

    pub fn welcome_hello_tab(&mut self, tab: HelloTab) -> bool {
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        if w.step != Step::Hello || !w.ready() || w.hello_tab == tab {
            return false;
        }
        w.hello_tab = tab;
        w.appeared = true;
        true
    }

    pub fn welcome_draft_tab(&mut self, sent: bool) -> bool {
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        if !w.draft_tabs() || w.sent_tab == sent {
            return false;
        }
        w.sent_tab = sent;
        w.appeared = true;
        true
    }

    pub fn welcome_move(&mut self, delta: i32) -> bool {
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        if w.step != Step::Keep || !w.ready() || !w.keep.movable() {
            return false;
        }
        let len = w.keep.waiting.as_ref().map_or(0, Vec::len);
        let from = w.keep.shown();
        let to = (from as i64 + i64::from(delta)).clamp(0, len.saturating_sub(1) as i64) as usize;
        if len < 2 || to == from {
            return false;
        }
        w.keep.at = to;
        w.appeared = true;
        self.refresh_block();
        true
    }

    pub fn welcome_read_docs(&mut self) -> bool {
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        if w.step != Step::Done || !w.ready() {
            return false;
        }
        w.open_docs = true;
        true
    }

    pub fn welcome_night_step(&mut self, minutes: i32) -> bool {
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        if w.step != Step::Schedule || !w.ready() || w.scheduling.is_some() {
            return false;
        }
        let next = night_stepped(&w.night.text, minutes);
        w.night = TextEdit::new(next);
        true
    }

    pub fn welcome_show_all(&mut self) -> bool {
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        if !w.showing_sent() {
            return false;
        }
        w.draft_all = !w.draft_all;
        true
    }

    fn run_draft(&mut self, calls: usize) {
        let run = self.spawn_with(Ask::Draft, &["--calls".to_owned(), calls.to_string()]);
        if let Some(w) = self.welcome_mut() {
            w.draft_started = true;
            w.sent_tab = false;
            w.draft_run = run;
            w.stopping = false;
            w.drafting.begin();
            if run.is_none() {
                w.drafting
                    .apply("{\"event\":\"error\",\"message\":\"Cyber isn't installed where the app looks.\"}", &[]);
            }
        }
    }

    fn stop_drafting(&mut self, reduced: bool) {
        let Some(w) = self.welcome_shown() else {
            return;
        };
        let live = w.draft_run.filter(|_| self.feed.is_running(Ask::Draft));
        match live {
            Some(run) => {
                self.feed.send(run, "{\"stop\":true}");
                if let Some(w) = self.welcome_mut() {
                    w.stopping = true;
                }
            }
            None => self.go_keep(reduced),
        }
    }

    pub fn welcome_try_again(&mut self) -> bool {
        if self.writes_refused() {
            return false;
        }
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        if w.step != Step::Draft || w.drafting.failed.is_none() || !w.ready() {
            return false;
        }
        w.drafting.retry();
        w.redraft = true;
        w.estimate = None;
        w.estimate_asked = true;
        self.spawn(Ask::Estimate);
        true
    }

    fn go_keep(&mut self, reduced: bool) {
        self.move_to(Step::Keep, false, reduced);
        self.begin_keep();
    }

    fn begin_keep(&mut self) {
        if let Some(w) = self.welcome_mut() {
            w.keep = KeepState {
                decided: std::mem::take(&mut w.keep.decided),
                kept: w.keep.kept,
                dismissed: w.keep.dismissed,
                ..KeepState::default()
            };
            w.start_block = None;
        }
        self.spawn(Ask::Queue);
    }

    fn refresh_block(&mut self) {
        let Some(w) = self.welcome_shown() else {
            return;
        };
        let kept = w.keep.kept_ids();
        let current = w.keep.current().map(|c| c.id.clone());
        let kept_run = (!kept.is_empty())
            .then(|| self.spawn_with(Ask::PreviewRules, &[kept.join(",")]))
            .flatten();
        let with_run = current.and_then(|id| {
            let mut ids = kept.clone();
            ids.push(id);
            self.spawn_with(Ask::PreviewRules, &[ids.join(",")])
        });
        if let Some(w) = self.welcome_mut() {
            w.keep.size.kept_run = kept_run;
            w.keep.size.with_run = with_run;
            w.keep.size.with_current = None;
            if kept.is_empty() {
                w.keep.size.kept = Some(0);
                w.start_block = None;
            } else if kept_run.is_none() {
                w.keep.size.kept = None;
            }
        }
    }

    fn block_line(&mut self, run: u64, line: &str) -> bool {
        let Some(sized) = onboard::sized(line) else {
            return false;
        };
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        let size = &mut w.keep.size;
        if size.kept_run == Some(run) {
            size.kept = Some(sized.bytes);
            size.budget = Some(sized.budget);
            w.start_block = Some(sized.text);
        } else if size.with_run == Some(run) {
            size.with_current = Some(sized.bytes);
            size.budget = Some(sized.budget);
        } else {
            return false;
        }
        w.appeared = true;
        true
    }

    fn block_ended(&mut self, run: u64, code: Option<i32>) -> bool {
        if code == Some(0) {
            return false;
        }
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        let size = &mut w.keep.size;
        if size.kept_run == Some(run) {
            size.kept_run = None;
            size.kept = None;
            true
        } else if size.with_run == Some(run) {
            size.with_run = None;
            size.with_current = None;
            true
        } else {
            false
        }
    }

    fn review_hooks(&mut self, reduced: bool) {
        let undecided = self
            .welcome_shown()
            .and_then(|w| w.keep.waiting.as_ref())
            .is_some_and(|w| !w.is_empty());
        if undecided {
            self.skip_drafting();
        } else {
            self.go_deliver(reduced);
        }
    }

    fn go_deliver(&mut self, reduced: bool) {
        self.move_to(Step::Deliver, false, reduced);
        let hooked = self.welcome_shown().is_some_and(Welcome::hooks_done);
        if !hooked {
            self.begin_deliver();
        }
    }

    fn begin_deliver(&mut self) {
        if let Some(w) = self.welcome_mut() {
            w.plan = PlanState::Loading;
            w.agent_ticks.clear();
            w.entries_open.clear();
            w.delivered = None;
            w.delivering = false;
            w.forget_seen();
        }
        if self.spawn(Ask::Plan).is_none() {
            self.plan_failed("Cyber isn't installed where the app looks.".to_owned());
        }
        self.spawn(Ask::Preview);
    }

    fn plan_failed(&mut self, why: String) {
        if let Some(w) = self.welcome_mut() {
            w.plan = PlanState::Failed(why);
        }
    }

    pub fn welcome_decide(&mut self, how: How) -> bool {
        if self.writes_refused() {
            return false;
        }
        let Some(w) = self.welcome_shown() else {
            return false;
        };
        if w.step != Step::Keep || !w.ready() || w.keep.deciding.is_some() || w.keep.rest.is_some()
        {
            return false;
        }
        let Some(current) = w.keep.current() else {
            return false;
        };
        let id = current.id.clone();
        let mut args = vec![id.clone()];
        let rule = match how {
            How::Keep => {
                args.push("--keep".to_owned());
                current.rule.clone()
            }
            How::Dismiss => {
                args.push("--dismiss".to_owned());
                String::new()
            }
            How::Edit => {
                let Some(edit) = w.keep.edit.as_ref().filter(|e| e.id == id && e.ready()) else {
                    return false;
                };
                let (title, rule) = (
                    edit.title.text.trim().to_owned(),
                    edit.rule.text.trim().to_owned(),
                );
                args.extend(["--edit".to_owned(), title, rule.clone()]);
                rule
            }
        };
        let Some(run) = self.spawn_with(Ask::Decide, &args) else {
            return false;
        };
        if let Some(w) = self.welcome_mut() {
            w.keep.deciding = Some((run, how, id));
            if how != How::Dismiss {
                w.grow_block(&rule);
                w.appeared = true;
            }
        }
        true
    }

    pub fn welcome_keep_rest(&mut self) -> bool {
        if self.writes_refused() {
            return false;
        }
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        if !w.rest_offered() {
            return false;
        }
        let titles = w
            .keep
            .waiting
            .iter()
            .flatten()
            .map(|r| (r.id.clone(), r.title.clone()))
            .collect();
        w.keep.rest = Some(KeepRest {
            titles,
            phase: Rest::Asking,
        });
        w.appeared = true;
        true
    }

    pub fn welcome_keep_rest_go(&mut self) -> bool {
        if self.writes_refused() {
            return false;
        }
        let Some(w) = self.welcome_shown() else {
            return false;
        };
        let asked = w
            .keep
            .rest
            .as_ref()
            .is_some_and(|r| !matches!(r.phase, Rest::Keeping));
        if w.step != Step::Keep || !w.ready() || w.keep.deciding.is_some() || !asked {
            return false;
        }
        self.keep_next()
    }

    pub fn welcome_keep_rest_cancel(&mut self) -> bool {
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        if w.keep.keeping_rest() || w.keep.rest.is_none() {
            return false;
        }
        w.keep.rest = None;
        w.appeared = true;
        true
    }

    fn keep_next(&mut self) -> bool {
        let next = self.welcome_shown().and_then(|w| {
            let waiting = w.keep.waiting.as_deref().unwrap_or_default();
            w.keep
                .rest
                .as_ref()
                .and_then(|r| r.left(waiting).into_iter().next())
                .map(|(id, _)| id)
        });
        let Some(id) = next else {
            if let Some(w) = self.welcome_mut() {
                w.keep.rest = None;
            }
            return false;
        };
        let Some(run) = self.spawn_with(Ask::Decide, &[id.clone(), "--keep".to_owned()]) else {
            if let Some(w) = self.welcome_mut()
                && let Some(r) = w.keep.rest.as_mut()
            {
                r.phase = Rest::Stopped("Cyber isn't installed where the app looks.".to_owned());
            }
            return false;
        };
        if let Some(w) = self.welcome_mut() {
            w.keep.deciding = Some((run, How::Keep, id));
            if let Some(r) = w.keep.rest.as_mut() {
                r.phase = Rest::Keeping;
            }
        }
        true
    }

    fn keep_rest_ended(&mut self, ok: bool, why: String) {
        if !self.welcome_shown().is_some_and(|w| w.keep.keeping_rest()) {
            return;
        }
        if ok {
            self.keep_next();
            return;
        }
        let why = first_line(&why);
        if let Some(w) = self.welcome_mut()
            && let Some(r) = w.keep.rest.as_mut()
        {
            r.phase = Rest::Stopped(if why.is_empty() {
                "Cyber couldn't keep the rule.".to_owned()
            } else {
                why
            });
            w.appeared = true;
        }
    }

    pub fn welcome_edit(&mut self) -> bool {
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        if w.step != Step::Keep || !w.ready() || w.keep.deciding.is_some() || w.keep.rest.is_some()
        {
            return false;
        }
        let Some(current) = w.keep.current() else {
            return false;
        };
        w.keep.edit = Some(EditSheet {
            id: current.id.clone(),
            title: TextEdit::new(current.title.clone()),
            rule: TextEdit::new(current.rule.clone()),
        });
        true
    }

    pub fn welcome_close_edit(&mut self) -> bool {
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        w.keep.edit.take().is_some()
    }

    pub fn welcome_toggle_agent(&mut self, i: usize) -> bool {
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        if w.step != Step::Deliver || !w.ready() || w.delivering || w.delivered.is_some() {
            return false;
        }
        match w.agent_ticks.get_mut(i) {
            Some(t) => {
                *t = !*t;
                true
            }
            None => false,
        }
    }

    pub fn welcome_toggle_entries(&mut self, i: usize) -> bool {
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        if w.step != Step::Deliver {
            return false;
        }
        if w.entries_open.len() <= i {
            w.entries_open.resize(i + 1, false);
        }
        w.entries_open[i] = !w.entries_open[i];
        true
    }

    fn install_hooks_step(&mut self, reduced: bool) {
        let Some(w) = self.welcome_shown() else {
            return;
        };
        if w.delivered.is_some() {
            self.move_to(Step::Schedule, false, reduced);
            return;
        }
        let mut args: Vec<String> = Vec::new();
        for a in w.agents_ticked() {
            args.push("--agent".to_owned());
            args.push(a.agent.clone());
        }
        self.run_deliver(&args);
    }

    fn skip_hooks(&mut self) {
        let Some(w) = self.welcome_shown() else {
            return;
        };
        if w.delivering || w.delivered.is_some() || !matches!(w.plan, PlanState::Ready(_)) {
            return;
        }
        self.run_deliver(&["--none".to_owned()]);
    }

    fn run_deliver(&mut self, args: &[String]) {
        if self.spawn_with(Ask::Deliver, args).is_some()
            && let Some(w) = self.welcome_mut()
        {
            w.delivering = true;
        }
    }

    fn run_nightly(&mut self) {
        let Some(w) = self.welcome_shown() else {
            return;
        };
        if w.scheduling.is_some() {
            return;
        }
        let at = w.night_time();
        if self
            .spawn_with(Ask::Schedule, &["--at".to_owned(), at])
            .is_some()
            && let Some(w) = self.welcome_mut()
        {
            w.scheduling = Some(false);
        }
    }

    fn skip_schedule(&mut self) {
        if self.welcome_shown().is_some_and(|w| w.scheduling.is_some()) {
            return;
        }
        if self
            .spawn_with(Ask::Schedule, &["--skip".to_owned()])
            .is_some()
            && let Some(w) = self.welcome_mut()
        {
            w.scheduling = Some(true);
        }
    }

    pub fn welcome_retry_keep(&mut self) -> bool {
        let failed = self
            .welcome_shown()
            .is_some_and(|w| w.step == Step::Keep && w.keep.failed.is_some());
        if failed {
            self.begin_keep();
        }
        failed
    }

    pub fn welcome_retry_plan(&mut self) -> bool {
        let failed = self
            .welcome_shown()
            .is_some_and(|w| w.step == Step::Deliver && matches!(w.plan, PlanState::Failed(_)));
        if failed {
            self.begin_deliver();
        }
        failed
    }

    pub fn welcome_night(&mut self) -> Option<&mut TextEdit> {
        self.welcome_mut().map(|w| &mut w.night)
    }

    pub fn welcome_edit_title(&mut self) -> Option<&mut TextEdit> {
        self.welcome_mut()
            .and_then(|w| w.keep.edit.as_mut())
            .map(|e| &mut e.title)
    }

    pub fn welcome_edit_rule(&mut self) -> Option<&mut TextEdit> {
        self.welcome_mut()
            .and_then(|w| w.keep.edit.as_mut())
            .map(|e| &mut e.rule)
    }

    pub fn welcome_details(&mut self) -> bool {
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        w.details_open = !w.details_open;
        true
    }

    pub fn include_folder(&mut self, entries: &[String]) -> bool {
        let Some(first) = entries.first() else {
            return false;
        };
        self.spawn_with(Ask::Include, &[first.clone(), "--yes".to_owned()])
            .is_some()
    }

    fn undo_allowed(&self) -> bool {
        !self.writes_refused()
            && self
                .welcome_shown()
                .is_some_and(|w| w.ready() && w.undoing.is_none() && !w.busy())
    }

    fn start_undo(&mut self, what: Undo, args: &[String]) -> bool {
        let Some(run) = self.spawn_with(what.ask(), args) else {
            return false;
        };
        if let Some(w) = self.welcome_mut() {
            w.undoing = Some((run, what));
        }
        true
    }

    pub fn welcome_leave_out(&mut self, folder: &str) -> bool {
        if !self.undo_allowed() {
            return false;
        }
        let allowed = self.welcome_shown().is_some_and(|w| {
            w.agents_done()
                && !w.left_out.iter().any(|f| f == folder)
                && w.detected()
                    .is_some_and(|d| d.chosen(&w.ticks).iter().any(|f| f == folder))
        });
        allowed
            && self.start_undo(
                Undo::LeaveOut(folder.to_owned()),
                &[folder.to_owned(), "--yes".to_owned()],
            )
    }

    pub fn welcome_undo_rule(&mut self, id: &str) -> bool {
        if !self.undo_allowed() {
            return false;
        }
        let Some(verdict) = self
            .welcome_shown()
            .filter(|w| w.keep_done())
            .and_then(|w| w.keep.decided.iter().find(|d| d.id == id))
            .map(|d| d.verdict)
        else {
            return false;
        };
        let what = match verdict {
            Verdict::Kept => Undo::TakeBack(id.to_owned()),
            Verdict::Dismissed => Undo::Restore {
                id: id.to_owned(),
                taken_back: false,
            },
        };
        self.start_undo(what, &[id.to_owned()])
    }

    pub fn welcome_remove_hooks(&mut self, agent: &str) -> bool {
        if !self.undo_allowed() {
            return false;
        }
        let allowed = self.welcome_shown().is_some_and(|w| {
            w.hooks_done()
                && !w.hooks_removed.iter().any(|a| a == agent)
                && w.delivered
                    .as_ref()
                    .is_some_and(|d| d.agents.iter().any(|a| a == agent))
        });
        allowed && self.start_undo(Undo::Hooks(agent.to_owned()), &[agent.to_owned()])
    }

    pub fn welcome_remove_schedule(&mut self) -> bool {
        if !self.undo_allowed() {
            return false;
        }
        let allowed = self.welcome_shown().is_some_and(Welcome::nightly_done);
        allowed && self.start_undo(Undo::Schedule, &[])
    }

    fn undo_ended(&mut self, run: u64, code: Option<i32>, stderr: String) -> bool {
        let Some(w) = self.welcome_mut() else {
            self.reload_after_write();
            return false;
        };
        let Some((at, what)) = w.undoing.take() else {
            return false;
        };
        if at != run {
            w.undoing = Some((at, what));
            return false;
        }
        if code != Some(0) {
            if let Undo::Restore {
                id,
                taken_back: true,
            } = &what
                && let Some(d) = w.keep.decided.iter_mut().find(|d| d.id == *id)
            {
                d.verdict = Verdict::Dismissed;
                w.keep.kept = w.keep.kept.saturating_sub(1);
                w.keep.dismissed += 1;
            }
            self.toast(run_error(what.ask(), code, stderr));
            self.reload_after_write();
            return true;
        }
        match what {
            Undo::LeaveOut(folder) => w.left_out.push(folder),
            Undo::TakeBack(id) => {
                let next = Undo::Restore {
                    id: id.clone(),
                    taken_back: true,
                };
                self.start_undo(next, &[id]);
            }
            Undo::Restore { id, .. } => {
                if let Some(at) = w.keep.decided.iter().position(|d| d.id == id) {
                    let gone = w.keep.decided.remove(at);
                    match gone.verdict {
                        Verdict::Kept => w.keep.kept = w.keep.kept.saturating_sub(1),
                        Verdict::Dismissed => w.keep.dismissed = w.keep.dismissed.saturating_sub(1),
                    }
                }
                self.begin_keep();
            }
            Undo::Hooks(agent) => {
                w.hooks_removed.push(agent);
                let all = w
                    .delivered
                    .as_ref()
                    .is_some_and(|d| d.agents.iter().all(|a| w.hooks_removed.contains(a)));
                if all {
                    w.delivered = None;
                    w.hooks_removed.clear();
                    w.forget_seen();
                    self.begin_deliver();
                }
            }
            Undo::Schedule => w.scheduled = None,
        }
        self.reload_after_write();
        true
    }

    pub fn welcome_back(&mut self) -> bool {
        let reduced = self.reduced();
        let Some(w) = self.welcome_shown() else {
            return false;
        };
        if !w.can_back() {
            return false;
        }
        let Some(to) = w.step.back() else {
            return false;
        };
        let (redraw_keep, redraw_plan, forget_skip) = (
            to == Step::Keep && w.keep.waiting.is_none(),
            to == Step::Deliver && matches!(w.plan, PlanState::Idle),
            to == Step::Deliver && w.delivered.as_ref().is_some_and(|d| d.chosen.is_empty()),
        );
        if w.step == Step::Detect {
            self.abandon_read();
        }
        if forget_skip && let Some(w) = self.welcome_mut() {
            w.delivered = None;
        }
        self.move_to(to, true, reduced);
        if redraw_keep {
            self.begin_keep();
        }
        if redraw_plan {
            self.begin_deliver();
        }
        true
    }

    pub fn welcome_toggle(&mut self, i: usize) -> bool {
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        if !w.ready() || w.step != Step::Detect || w.confirmed {
            return false;
        }
        w.tick_box(i);
        true
    }

    pub fn welcome_look_again(&mut self) -> bool {
        let Some(w) = self.welcome_shown() else {
            return false;
        };
        if !w.ready() {
            return false;
        }
        match w.step {
            Step::Detect => {
                self.abandon_read();
                self.begin_detect();
            }
            Step::Index if matches!(w.detect, Probe::Failed(_)) || w.nothing_found() => {
                self.begin_resume();
            }
            _ => return false,
        }
        true
    }

    pub fn reopen_welcome(&mut self) {
        if self.welcome_open() || self.welcome_asking() {
            return;
        }
        self.ask_welcome(true);
        if !self.welcome_asking() {
            self.toast(Toast::failure(
                AppError::new(
                    ErrorCode::CliNotFound,
                    "Looked in the usual install folders.".to_owned(),
                ),
                None,
            ));
        }
    }

    pub fn welcome_key(&mut self, ev: &KeyEvent) -> bool {
        let Some(w) = self.welcome_shown() else {
            return false;
        };
        if ev.mods.cmd {
            return false;
        }
        let step = w.step;
        match &ev.key {
            Key::Enter => {
                if w.keep.edit.is_none()
                    && w.keep.rest.is_none()
                    && w.step.return_presses()
                    && w.primary_enabled()
                {
                    self.welcome_primary();
                    true
                } else {
                    false
                }
            }
            Key::Escape => {
                self.welcome_close_edit() || self.welcome_keep_rest_cancel() || self.welcome_back()
            }
            Key::Left | Key::Right if self.plain_keys(ev) => {
                let right = matches!(ev.key, Key::Right);
                match step {
                    Step::Hello => self.welcome_hello_tab(if right {
                        HelloTab::Rule
                    } else {
                        HelloTab::Said
                    }),
                    Step::Draft => self.welcome_draft_tab(!right),
                    _ => self.welcome_move(if right { 1 } else { -1 }),
                }
            }
            Key::Backspace | Key::Delete if step == Step::Keep && self.plain_keys(ev) => {
                self.welcome_decide(How::Dismiss)
            }
            Key::Text(t)
                if step == Step::Keep && t.eq_ignore_ascii_case("e") && self.plain_keys(ev) =>
            {
                self.welcome_edit()
            }
            _ => false,
        }
    }

    fn plain_keys(&self, ev: &KeyEvent) -> bool {
        let plain = !(ev.mods.cmd || ev.mods.ctrl || ev.mods.alt || ev.mods.shift);
        plain
            && self.welcome_shown().is_some_and(|w| {
                w.keep.edit.is_none()
                    && w.keep.rest.is_none()
                    && matches!(w.step, Step::Hello | Step::Draft | Step::Keep)
            })
    }

    fn open_link(&mut self, tx: &mut Tx, url: &str) {
        if let Err(e) = tx.open_url(url) {
            let error = crate::ui::error::AppError::new(
                crate::ui::error::ErrorCode::CommandFailed {
                    args: "open link".to_owned(),
                    code: None,
                },
                e.to_string(),
            );
            self.toast(Toast::failure(error, None));
        }
    }

    pub fn tick_welcome(&mut self, tx: &mut Tx) -> (bool, bool) {
        let mut changed = self.land_welcome();
        self.poll_seen();
        let mut animated = false;
        let reduced = self.reduced();
        let key = self.window_key;
        let mut docs = false;
        if let Some(w) = self.welcome_mut() {
            animated |= std::mem::take(&mut w.appeared);
            if !w.arrived {
                w.arrived = true;
                animated = true;
                changed = true;
            }
            if let Some(swapped) = w.advance_motion() {
                animated |= swapped;
                changed = true;
            }
            changed |= w.advance_name(reduced, key);
            if let Some(text) = w.announce.take() {
                tx.announce(text, LiveRegion::Polite);
            }
            if let Some(line) = w.copy.take() {
                tx.copy(line);
            }
            if std::mem::take(&mut w.open_docs) {
                docs = true;
            }
            if let Some(key) = w.focus.take() {
                tx.focus_when_shown(key, false);
            }
        }
        if docs {
            self.open_link(tx, DOCS_URL);
        }
        if let Some(wait) = self.welcome_wait(reduced) {
            tx.wake_after_key(crate::WAKE_WELCOME, wait);
        }
        (changed, animated)
    }

    pub fn welcome_wait(&self, reduced: bool) -> Option<Duration> {
        let w = self.welcome_shown()?;
        let mut waits = Vec::new();
        waits.extend(w.motion_wait());
        waits.extend(w.name_wait(reduced, self.window_key));
        waits.extend(w.seen_due());
        waits.extend(w.seen_label_due());
        if let Probe::Pending(since) = w.detect {
            let skeleton = Duration::from_secs_f32(motion::SKELETON_AFTER);
            if since.elapsed() < skeleton {
                waits.push(skeleton - since.elapsed());
            }
        }
        if !w.arrived && !reduced {
            waits.push(Duration::from_millis(16));
        }
        waits.into_iter().min()
    }

    pub fn land_welcome(&mut self) -> bool {
        let messages = self.feed.drain();
        let mut changed = false;
        for m in messages {
            changed |= self.land_message(m);
        }
        changed
    }

    fn land_message(&mut self, m: Message) -> bool {
        let item = match m.item {
            Item::Failed(why)
                if matches!(
                    m.ask,
                    Ask::Status
                        | Ask::Draft
                        | Ask::Decide
                        | Ask::Deliver
                        | Ask::Schedule
                        | Ask::Queue
                        | Ask::PreviewRules
                        | Ask::Plan
                        | Ask::Include
                        | Ask::Install
                        | Ask::Leave
                        | Ask::SkipDrafting
                        | Ask::LeaveOut
                        | Ask::UndoRule
                        | Ask::RestoreRule
                        | Ask::RemoveHooks
                        | Ask::RemoveSchedule
                ) =>
            {
                Item::Ended {
                    code: None,
                    stderr: why,
                }
            }
            other => other,
        };
        match (m.ask, item) {
            (Ask::Version, Item::Line(line)) => {
                if let Some(w) = self.welcome_mut()
                    && w.bundle_run == Some(m.run)
                {
                    w.bundled_version = Some(line.trim().to_owned());
                    return true;
                }
                if let Some(w) = self.welcome_mut()
                    && w.engine_run == Some(m.run)
                    && let Some(e) = w.engine.as_mut()
                    && e.version.is_none()
                {
                    e.version = Some(line.trim().to_owned());
                    return true;
                }
                false
            }
            (Ask::Version, Item::Ended { .. } | Item::Failed(_)) => {
                if let Some(w) = self.welcome_mut()
                    && w.engine_run == Some(m.run)
                {
                    w.engine_run = None;
                    return true;
                }
                false
            }
            (Ask::Status, Item::Line(line)) if self.is_seen_run(m.run) => self.seen_line(&line),
            (Ask::Status, Item::Ended { .. }) if self.is_seen_run(m.run) => {
                if let Some(w) = self.welcome_mut() {
                    w.seen_run = None;
                }
                true
            }
            (Ask::Status, Item::Line(line)) => {
                let status = Status::parse(&line);
                let error = message_of(&line);
                if let Some(heard) = self.heard_mut() {
                    if status.is_some() {
                        heard.status = status;
                    } else if error.is_some() {
                        heard.error = error;
                    }
                }
                false
            }
            (Ask::Status, Item::Ended { code, stderr }) => self.status_ended(code, stderr),
            (Ask::Detect, Item::Line(line)) if self.is_hello_run(m.run) => {
                self.hello_detect(m.run, Some(&line))
            }
            (Ask::Detect, Item::Ended { .. }) if self.is_hello_run(m.run) => {
                self.hello_detect(m.run, None)
            }
            (Ask::Detect, Item::Line(line)) => self.detect_line(&line),
            (Ask::Detect, Item::Ended { code, stderr }) => {
                let ready = self
                    .welcome_shown()
                    .is_some_and(|w| matches!(w.detect, Probe::Ready(_)));
                if code != Some(0) && !ready {
                    let why = if stderr.trim().is_empty() {
                        "Cyber couldn't list the agents on this Mac.".to_owned()
                    } else {
                        stderr.trim().to_owned()
                    };
                    self.welcome_failed(&why);
                    return true;
                }
                false
            }
            (Ask::Read, Item::Line(line)) => {
                let changed = self.read_line(m.run, &line);
                self.maybe_estimate();
                changed
            }
            (Ask::Estimate, Item::Line(line)) => self.estimate_line(&line),
            (Ask::Read, Item::Ended { code, stderr }) => self.read_ended(m.run, code, stderr),
            (Ask::Skip, Item::Ended { code, stderr }) => {
                let quiet = std::mem::take(&mut self.skip_quiet);
                if code == Some(0) {
                    self.reload_after_write();
                } else if !quiet {
                    self.toast(run_error(m.ask, code, stderr));
                    self.ask_welcome(true);
                }
                true
            }
            (Ask::Leave | Ask::SkipDrafting, Item::Ended { code, stderr }) => {
                self.leave_ended(code, stderr)
            }
            (Ask::Draft, Item::Line(line)) => self.draft_line(m.run, &line),
            (Ask::Draft, Item::Ended { code, stderr }) => self.draft_ended(m.run, code, stderr),
            (Ask::Queue, Item::Line(line)) => self.queue_line(&line),
            (Ask::Queue, Item::Ended { code, stderr }) => {
                let loaded = self
                    .welcome_shown()
                    .is_some_and(|w| w.keep.waiting.is_some());
                if code != Some(0) && !loaded {
                    let why = first_line(&stderr);
                    if let Some(w) = self.welcome_mut() {
                        w.keep.failed = Some(if why.is_empty() {
                            "Cyber couldn't list the drafts.".to_owned()
                        } else {
                            why
                        });
                    }
                    return true;
                }
                false
            }
            (Ask::PreviewRules, Item::Line(line)) => self.block_line(m.run, &line),
            (Ask::PreviewRules, Item::Ended { code, .. }) => self.block_ended(m.run, code),
            (Ask::Preview, Item::Line(line)) => {
                if let Some(text) = onboard::preview(&line)
                    && let Some(w) = self.welcome_mut()
                {
                    w.start_block = Some(text);
                    w.appeared = true;
                    return true;
                }
                false
            }
            (Ask::Decide, Item::Line(line)) => self.keep_error(m.run, &line),
            (Ask::Decide, Item::Ended { code, stderr }) => self.decide_ended(m.run, code, stderr),
            (Ask::Plan, Item::Line(line)) => self.plan_line(&line),
            (Ask::Plan, Item::Ended { code, stderr }) => {
                let ready = self
                    .welcome_shown()
                    .is_some_and(|w| matches!(w.plan, PlanState::Ready(_) | PlanState::Failed(_)));
                if code != Some(0) && !ready {
                    self.plan_failed(first_line(&stderr));
                    return true;
                }
                false
            }
            (Ask::Deliver, Item::Line(line)) => self.deliver_line(m.run, &line),
            (Ask::Deliver, Item::Ended { code, stderr }) => self.deliver_ended(m.run, code, stderr),
            (Ask::Schedule, Item::Line(line)) => self.keep_error(m.run, &line),
            (Ask::Schedule, Item::Ended { code, stderr }) => {
                self.schedule_ended(m.run, code, stderr)
            }
            (
                Ask::LeaveOut
                | Ask::UndoRule
                | Ask::RestoreRule
                | Ask::RemoveHooks
                | Ask::RemoveSchedule,
                Item::Ended { code, stderr },
            ) => self.undo_ended(m.run, code, stderr),
            (Ask::Install, Item::Line(line)) => {
                self.welcome_error(m.run, &line);
                false
            }
            (Ask::Install, Item::Ended { code, stderr }) => self.install_ended(m.run, code, stderr),
            (Ask::Include, Item::Ended { code, stderr }) => {
                if code == Some(0) {
                    self.reload_after_write();
                    self.toast(Toast::done("Folder included"));
                } else {
                    self.toast(run_error(Ask::Include, code, stderr));
                }
                true
            }
            (ask, Item::Failed(why)) => {
                self.toast(run_error(ask, None, why));
                true
            }
            _ => false,
        }
    }

    fn estimate_line(&mut self, line: &str) -> bool {
        let Some(e) = Estimate::parse(line) else {
            return false;
        };
        let reduced = self.reduced();
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        let redraft = std::mem::take(&mut w.redraft);
        let again = redraft && w.step == Step::Draft && e.model_found && e.calls > 0;
        let calls = e.calls;
        let done = redraft && w.step == Step::Draft && !again;
        w.estimate = Some(e);
        if again {
            self.run_draft(calls);
        } else if done {
            self.go_keep(reduced);
        }
        true
    }

    fn welcome_error(&mut self, run: u64, line: &str) {
        if let Some(why) = message_of(line)
            && let Some(w) = self.welcome_mut()
        {
            w.error_of = Some((run, why));
        }
    }

    fn details_of(&mut self, run: u64, stderr: String) -> String {
        let saved = self
            .welcome_mut()
            .and_then(|w| w.error_of.take())
            .filter(|(r, _)| *r == run)
            .map(|(_, why)| why);
        saved.unwrap_or(stderr)
    }

    fn leave_ended(&mut self, code: Option<i32>, stderr: String) -> bool {
        let reduced = self.reduced();
        if code != Some(0) {
            if let Some(w) = self.welcome_mut() {
                w.keep.leaving = false;
            }
            self.toast(run_error(Ask::Leave, code, stderr));
            return true;
        }
        let Some(w) = self.welcome_mut() else {
            self.reload_after_write();
            return false;
        };
        w.keep.leaving = false;
        if matches!(w.step, Step::Index | Step::Draft | Step::Keep) {
            self.go_deliver(reduced);
        }
        self.reload_after_write();
        true
    }

    fn draft_line(&mut self, run: u64, line: &str) -> bool {
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        if w.draft_run != Some(run) {
            return false;
        }
        let groups = w
            .estimate
            .as_ref()
            .map(|e| e.groups.clone())
            .unwrap_or_default();
        match w.drafting.apply(line, &groups) {
            DraftChange::None => false,
            DraftChange::Drafted | DraftChange::Verdict => {
                w.appeared = true;
                true
            }
            DraftChange::Ended => true,
        }
    }

    fn draft_ended(&mut self, run: u64, code: Option<i32>, stderr: String) -> bool {
        let reduced = self.reduced();
        let Some(w) = self.welcome_mut() else {
            self.reload_after_write();
            return false;
        };
        if w.draft_run != Some(run) {
            return false;
        }
        w.draft_run = None;
        if code != Some(0) && w.drafting.end.is_none() && w.drafting.failed.is_none() {
            let why = first_line(&stderr);
            w.drafting.fail(if why.is_empty() {
                "Drafting stopped before it finished.".to_owned()
            } else {
                why
            });
        }
        let stopping = std::mem::take(&mut w.stopping);
        if stopping && w.step == Step::Draft {
            self.go_keep(reduced);
        }
        self.reload_after_write();
        true
    }

    fn queue_line(&mut self, line: &str) -> bool {
        let Some(waiting) = onboard::queue(line) else {
            return false;
        };
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        w.keep.total = waiting.len() + w.keep.kept + w.keep.dismissed;
        w.keep.waiting = Some(waiting);
        w.keep.failed = None;
        w.appeared = true;
        self.refresh_block();
        true
    }

    fn keep_error(&mut self, run: u64, line: &str) -> bool {
        self.welcome_error(run, line);
        false
    }

    fn decide_ended(&mut self, run: u64, code: Option<i32>, stderr: String) -> bool {
        let details = self.details_of(run, stderr);
        let Some(w) = self.welcome_mut() else {
            self.reload_after_write();
            return false;
        };
        let Some((at, how, id)) = w.keep.deciding.take() else {
            return false;
        };
        if at != run {
            w.keep.deciding = Some((at, how, id));
            return false;
        }
        if code == Some(0) {
            let before = w
                .keep
                .waiting
                .as_ref()
                .and_then(|list| list.iter().find(|r| r.id == id))
                .map(|r| (r.title.clone(), r.rule.clone()));
            let (title, rule) = match (how, w.keep.edit.as_ref()) {
                (How::Edit, Some(e)) => (
                    e.title.text.trim().to_owned(),
                    e.rule.text.trim().to_owned(),
                ),
                _ => before.unwrap_or_default(),
            };
            w.keep.decided.push(Decided {
                id: id.clone(),
                title,
                rule,
                verdict: if how == How::Dismiss {
                    Verdict::Dismissed
                } else {
                    Verdict::Kept
                },
            });
            if let Some(list) = w.keep.waiting.as_mut() {
                list.retain(|r| r.id != id);
            }
            match how {
                How::Dismiss => w.keep.dismissed += 1,
                How::Keep | How::Edit => w.keep.kept += 1,
            }
            w.keep.edit = None;
            w.appeared = true;
            self.refresh_block();
            self.keep_rest_ended(true, String::new());
        } else {
            let bulk = w.keep.keeping_rest();
            self.refresh_block();
            if bulk {
                self.keep_rest_ended(false, details);
            } else {
                self.toast(run_error(Ask::Decide, code, details));
            }
        }
        self.reload_after_write();
        true
    }

    fn plan_line(&mut self, line: &str) -> bool {
        if let Some(agents) = onboard::plan(line) {
            let Some(w) = self.welcome_mut() else {
                return false;
            };
            w.agent_ticks = agents.iter().map(|a| a.default).collect();
            w.plan = PlanState::Ready(agents);
            w.entries_open = vec![false; w.hook_rows().len()];
            w.appeared = true;
            return true;
        }
        if let Some(why) = message_of(line) {
            self.plan_failed(why);
            return true;
        }
        false
    }

    fn deliver_line(&mut self, run: u64, line: &str) -> bool {
        if let Some(d) = onboard::delivered(line) {
            if let Some(w) = self.welcome_mut() {
                w.delivered = Some(d);
                w.forget_seen();
            }
            return true;
        }
        self.welcome_error(run, line);
        false
    }

    fn deliver_ended(&mut self, run: u64, code: Option<i32>, stderr: String) -> bool {
        let reduced = self.reduced();
        let details = self.details_of(run, stderr);
        let Some(w) = self.welcome_mut() else {
            self.reload_after_write();
            return false;
        };
        w.delivering = false;
        if code != Some(0) {
            w.delivered = None;
            self.toast(run_error(Ask::Deliver, code, details));
            return true;
        }
        let stays = w
            .delivered
            .as_ref()
            .is_some_and(|d| !d.removed.is_empty() || !d.chosen.is_empty());
        if stays {
            w.appeared = true;
        } else {
            self.move_to(Step::Schedule, false, reduced);
        }
        self.reload_after_write();
        true
    }

    fn schedule_ended(&mut self, run: u64, code: Option<i32>, stderr: String) -> bool {
        let details = self.details_of(run, stderr);
        let skipped = self
            .welcome_shown()
            .and_then(|w| w.scheduling)
            .unwrap_or(false);
        if code != Some(0) {
            if let Some(w) = self.welcome_mut() {
                w.scheduling = None;
            }
            self.toast(run_error(Ask::Schedule, code, details));
            return true;
        }
        let reduced = self.reduced();
        if let Some(w) = self.welcome_mut() {
            w.scheduling = None;
            w.night_skipped = skipped;
            w.scheduled = (!skipped).then(|| w.night_time());
        }
        self.move_to(Step::Done, false, reduced);
        self.reload_after_write();
        true
    }

    fn maybe_estimate(&mut self) {
        let due = self
            .welcome_shown()
            .is_some_and(|w| w.reading.ended && !w.estimate_asked && w.reading.failed.is_none());
        if !due {
            return;
        }
        if let Some(w) = self.welcome_mut() {
            w.estimate_asked = true;
        }
        self.spawn(Ask::Estimate);
    }

    fn heard_mut(&mut self) -> Option<&mut Heard> {
        match &mut self.welcome {
            Slot::Asking { heard, .. } => Some(heard),
            Slot::Open(w) if w.checking => Some(&mut w.heard),
            _ => None,
        }
    }

    fn status_ended(&mut self, code: Option<i32>, stderr: String) -> bool {
        if self.welcome_shown().is_some_and(|w| w.checking) {
            return self.recheck_ended(code, stderr);
        }
        let Slot::Asking { reopen, heard } = std::mem::take(&mut self.welcome) else {
            return false;
        };
        match onboard::judge(heard.status, heard.error, code, &stderr) {
            onboard::Answer::Ready(status) => {
                let step = if reopen {
                    Step::from_status(&status)
                } else {
                    status
                        .opens_on_launch()
                        .then(|| Step::from_status(&status))
                        .flatten()
                };
                if let Some(step) = step {
                    self.open_welcome(step);
                }
            }
            onboard::Answer::TooOld { version } => {
                self.engine_unusable(reopen, Check::TooOld, version)
            }
            onboard::Answer::Broken(why) => self.engine_unusable(reopen, Check::Broken(why), None),
        }
        true
    }

    fn engine_unusable(&mut self, reopen: bool, check: Check, version: Option<String>) {
        let finished = !reopen && !onboard::home_status(&self.home).opens_on_launch();
        if finished {
            if check == Check::TooOld {
                self.engine_old = Some(version);
                self.note_engine_old();
            }
            return;
        }
        self.open_welcome(Step::Install);
        if let Some(w) = self.welcome_mut() {
            w.check = check;
            if let (Some(v), Some(e)) = (version, w.engine.as_mut()) {
                e.version = Some(v);
            }
        }
    }

    fn recheck_ended(&mut self, code: Option<i32>, stderr: String) -> bool {
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        w.checking = false;
        let heard = std::mem::take(&mut w.heard);
        let (from_home, rerun) = (w.from_home, w.rerun);
        match onboard::judge(heard.status, heard.error, code, &stderr) {
            onboard::Answer::TooOld { version } => {
                w.check = Check::TooOld;
                if let (Some(v), Some(e)) = (version, w.engine.as_mut()) {
                    e.version = Some(v);
                }
            }
            onboard::Answer::Broken(why) => w.check = Check::Broken(why),
            onboard::Answer::Ready(status) => {
                self.engine_old = None;
                self.note_engine_old();
                if from_home && !status.opens_on_launch() {
                    self.welcome = Slot::None;
                    self.reload();
                    return true;
                }
                match Step::from_status(&status) {
                    Some(step) => {
                        self.open_welcome(step);
                        if let Some(w) = self.welcome_mut() {
                            w.rerun = rerun;
                            w.from_home = from_home;
                        }
                    }
                    None => {
                        if let Some(w) = self.welcome_mut() {
                            w.check = Check::Fine;
                        }
                    }
                }
            }
        }
        true
    }

    fn detect_line(&mut self, line: &str) -> bool {
        if let Some(d) = Detected::parse(line) {
            let starts = !d.agents.is_empty();
            let resumed = self.welcome_shown().is_some_and(|w| w.resumed);
            let Some(w) = self.welcome_mut() else {
                return false;
            };
            w.ticks = vec![true; d.folders().len()];
            w.detect = Probe::Ready(d);
            if starts {
                self.start_read();
                if resumed {
                    self.auto_confirm();
                }
            }
            return true;
        }
        if let Some(why) = message_of(line) {
            self.welcome_failed(&why);
            return true;
        }
        false
    }

    fn auto_confirm(&mut self) {
        if self.writes_refused() {
            return;
        }
        let Some(w) = self.welcome_shown() else {
            return;
        };
        let (Some(run), Some(d)) = (w.read_run, w.detected()) else {
            return;
        };
        let line = serde_json::json!({ "confirm": d.chosen(&w.ticks) }).to_string();
        if self.feed.send(run, &line)
            && let Some(w) = self.welcome_mut()
        {
            w.confirmed = true;
        }
    }

    fn read_line(&mut self, run: u64, line: &str) -> bool {
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        if w.read_run != Some(run) {
            return false;
        }
        match w.reading.apply(line) {
            Change::None => false,
            Change::Counted => true,
            Change::Quote | Change::Ranked => {
                w.appeared = true;
                true
            }
        }
    }

    fn read_ended(&mut self, run: u64, code: Option<i32>, stderr: String) -> bool {
        if self.skip_after_read == Some(run) {
            self.skip_after_read = None;
            self.spawn(Ask::Skip);
            return false;
        }
        let Some(w) = self.welcome_mut() else {
            self.reload_after_write();
            return false;
        };
        if w.read_run != Some(run) {
            return false;
        }
        w.read_run = None;
        if code != Some(0) && !w.reading.ended && w.reading.failed.is_none() {
            let why = if stderr.trim().is_empty() {
                "The read stopped before it finished.".to_owned()
            } else {
                stderr.trim().to_owned()
            };
            if w.confirmed {
                w.reading.failed = Some(why);
            } else {
                w.read = ReadState::Failed(why);
            }
        } else if let Some(why) = w.reading.failed.clone().filter(|_| !w.confirmed) {
            w.read = ReadState::Failed(why);
        } else {
            w.read = ReadState::Idle;
        }
        self.reload_after_write();
        true
    }

    pub fn welcome_retry_index(&mut self) -> bool {
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        if w.step != Step::Index || w.reading.failed.is_none() || !w.ready() {
            return false;
        }
        w.resumed = true;
        self.begin_resume();
        true
    }
}

pub fn first_line(s: &str) -> String {
    s.lines().next().unwrap_or_default().trim().to_owned()
}

pub fn counting_sentence(r: &Reading) -> String {
    if r.files_total == 0 {
        return "Starting to read.".to_owned();
    }
    format!(
        "Read {} of {} sessions.",
        onboard::number(r.files_done),
        onboard::number(r.files_total)
    )
}
