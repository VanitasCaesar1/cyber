use std::path::PathBuf;
use std::time::{Duration, Instant};

use rune::{Key, KeyEvent, LiveRegion, TextEdit, Tx};

use crate::State;
use crate::onboard::{
    self, AgentPlan, Change, Delivered, Detected, DraftChange, Drafting, Estimate, Phase, Reading,
    Status, Waiting,
};
use crate::run::{Ask, Item, Message};
use crate::tokens::motion;
use crate::ui::error::{AppError, ErrorCode};
use crate::ui::toast::Toast;

pub const CAPSULE: [&str; 7] = [
    "Install", "Detect", "Index", "Draft", "Keep", "Deliver", "Schedule",
];

pub const RESTORE_EVERY: Duration = Duration::from_secs(3);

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
        }
    }

    pub fn back(self) -> Option<Step> {
        match self {
            Step::Install => Some(Step::Hello),
            Step::Detect => Some(Step::Install),
            Step::Hello
            | Step::Index
            | Step::Draft
            | Step::Keep
            | Step::Deliver
            | Step::Schedule => None,
        }
    }

    pub fn return_presses(self) -> bool {
        matches!(
            self,
            Step::Hello | Step::Install | Step::Detect | Step::Draft | Step::Keep
        )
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
                Some("draft" | "keep") => Some(Step::Keep),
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Keep,
    Edit,
    Dismiss,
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

#[derive(Clone, Default)]
pub struct KeepState {
    pub waiting: Option<Vec<Waiting>>,
    pub total: usize,
    pub kept: usize,
    pub dismissed: usize,
    pub deciding: Option<(u64, How, String)>,
    pub edit: Option<EditSheet>,
    pub failed: Option<String>,
    pub leaving: bool,
}

impl KeepState {
    pub fn current(&self) -> Option<&Waiting> {
        self.waiting.as_ref().and_then(|w| w.first())
    }

    pub fn place(&self) -> usize {
        self.kept + self.dismissed + 1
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
    pub arrived: bool,
    pub frozen: Option<f32>,
    pub resumed: bool,
    pub confirmed: bool,
    pub restore_open: bool,
    pub restore_asked: Option<Instant>,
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
    pub stopping: bool,
    pub keep: KeepState,
    pub start_block: Option<String>,
    pub plan: PlanState,
    pub agent_ticks: Vec<bool>,
    pub delivering: bool,
    pub delivered: Option<Delivered>,
    pub night: TextEdit,
    pub scheduling: Option<bool>,
    pub details_open: bool,
    pub error_of: Option<(u64, String)>,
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
            arrived: false,
            frozen: None,
            resumed: step == Step::Index,
            confirmed: false,
            restore_open: false,
            restore_asked: None,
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
            stopping: false,
            keep: KeepState::default(),
            start_block: None,
            plan: PlanState::Idle,
            agent_ticks: Vec::new(),
            delivering: false,
            delivered: None,
            night: TextEdit::new(DEFAULT_NIGHT.to_owned()),
            scheduling: None,
            details_open: false,
            error_of: None,
        }
    }

    pub fn busy(&self) -> bool {
        self.delivering
            || self.scheduling.is_some()
            || self.keep.deciding.is_some()
            || self.keep.leaving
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
            Step::Install => self.engine.is_some(),
            Step::Detect => {
                self.detected()
                    .is_some_and(|d| !d.agents.is_empty() && self.ticks.iter().any(|t| *t))
                    && matches!(self.read, ReadState::Running)
            }
            Step::Index => {
                self.reading.ended
                    && self.reading.failed.is_none()
                    && self
                        .estimate
                        .as_ref()
                        .is_some_and(|e| e.model_found && e.calls > 0)
                    && !self.keep.leaving
            }
            Step::Draft => self.drafting.ended() && self.drafting.failed.is_none(),
            Step::Keep => {
                self.keep.waiting.is_some()
                    && self.keep.deciding.is_none()
                    && self.keep.edit.is_none()
                    && !self.keep.leaving
            }
            Step::Deliver => {
                self.delivered.is_some()
                    || (matches!(self.plan, PlanState::Ready(_))
                        && self.agent_ticks.iter().any(|t| *t)
                        && !self.delivering)
            }
            Step::Schedule => self.night_valid() && self.scheduling.is_none(),
        }
    }

    pub fn announcement(&self) -> String {
        match self.step.capsule() {
            Some(n) => format!("Step {} of {}, {}", n + 1, CAPSULE.len(), self.step.name()),
            None => "Welcome".to_owned(),
        }
    }

    fn focus_key(step: Step) -> &'static str {
        match step {
            Step::Index | Step::Deliver | Step::Schedule => "welcome/evidence",
            _ => "welcome/primary",
        }
    }

    fn enter(&mut self, step: Step) {
        self.step = step;
        self.focus = Some(Welcome::focus_key(step));
        self.announce = Some(self.announcement());
    }

    fn begin(&mut self, to: Step, back: bool, reduced: bool) {
        if reduced {
            self.enter(to);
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
                self.enter(m.to);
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
        status: Option<Status>,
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

    fn spawn_with(&mut self, ask: Ask, extra: &[String]) -> Option<u64> {
        let bin = self.engine_path()?;
        Some(self.feed.start_with(ask, extra, bin, self.home.clone()))
    }

    pub fn ask_welcome(&mut self, reopen: bool) {
        if self.spawn(Ask::Status).is_some() {
            self.welcome = Slot::Asking {
                reopen,
                status: None,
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
        w.path_on_shell = self.path_has_local_bin();
        w.focus = Some(Welcome::focus_key(step));
        w.announce = Some(w.announcement());
        self.welcome = Slot::Open(Box::new(w));
        self.spawn(Ask::Version);
        match step {
            Step::Detect => self.begin_detect(),
            Step::Index => self.begin_resume(),
            Step::Keep => self.begin_keep(),
            Step::Deliver => self.begin_deliver(),
            Step::Hello | Step::Install | Step::Draft | Step::Schedule => {}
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
        match w.step {
            Step::Hello => self.move_to(Step::Install, false, reduced),
            Step::Install => {
                self.move_to(Step::Detect, false, reduced);
                self.begin_detect();
            }
            Step::Detect => self.confirm_read(reduced),
            Step::Index => self.start_draft(reduced),
            Step::Draft => self.go_keep(reduced),
            Step::Keep => self.review_hooks(reduced),
            Step::Deliver => self.install_hooks_step(reduced),
            Step::Schedule => self.run_nightly(),
        }
        true
    }

    fn move_to(&mut self, to: Step, back: bool, reduced: bool) {
        if let Some(w) = self.welcome_mut() {
            w.begin(to, back, reduced);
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
        if !w.ready() {
            return false;
        }
        match w.step {
            Step::Hello | Step::Install | Step::Detect => self.leave_by_skip(),
            Step::Index => self.skip_drafting(),
            Step::Draft => self.stop_drafting(reduced),
            Step::Keep => return false,
            Step::Deliver => self.skip_hooks(),
            Step::Schedule => self.skip_schedule(),
        }
        true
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
                self.spawn(Ask::Skip);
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
            w.step == Step::Index
                && w.estimate
                    .as_ref()
                    .is_some_and(|e| e.calls > 0 || !e.model_found)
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

    fn start_draft(&mut self, reduced: bool) {
        let Some(calls) = self
            .welcome_shown()
            .and_then(|w| w.estimate.as_ref())
            .map(|e| e.calls)
        else {
            return;
        };
        self.move_to(Step::Draft, false, reduced);
        self.run_draft(calls);
    }

    fn run_draft(&mut self, calls: usize) {
        let run = self.spawn_with(Ask::Draft, &["--calls".to_owned(), calls.to_string()]);
        if let Some(w) = self.welcome_mut() {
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
            w.keep = KeepState::default();
            w.start_block = None;
        }
        self.spawn(Ask::Queue);
        self.spawn(Ask::Preview);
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
        self.begin_deliver();
    }

    fn begin_deliver(&mut self) {
        let block = self
            .welcome_shown()
            .is_some_and(|w| w.start_block.is_some());
        if let Some(w) = self.welcome_mut() {
            w.plan = PlanState::Loading;
            w.agent_ticks.clear();
            w.delivered = None;
            w.delivering = false;
        }
        if self.spawn(Ask::Plan).is_none() {
            self.plan_failed("Cyber isn't installed where the app looks.".to_owned());
        }
        if !block {
            self.spawn(Ask::Preview);
        }
    }

    fn plan_failed(&mut self, why: String) {
        if let Some(w) = self.welcome_mut() {
            w.plan = PlanState::Failed(why);
        }
    }

    pub fn welcome_decide(&mut self, how: How) -> bool {
        let Some(w) = self.welcome_shown() else {
            return false;
        };
        if w.step != Step::Keep || !w.ready() || w.keep.deciding.is_some() {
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

    pub fn welcome_edit(&mut self) -> bool {
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        if w.step != Step::Keep || !w.ready() || w.keep.deciding.is_some() {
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

    pub fn welcome_back(&mut self) -> bool {
        let reduced = self.reduced();
        let Some(w) = self.welcome_shown() else {
            return false;
        };
        if !w.ready() {
            return false;
        }
        let Some(to) = w.step.back() else {
            return false;
        };
        if w.step == Step::Detect {
            self.abandon_read();
        }
        self.move_to(to, true, reduced);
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
        if !w.ready() || w.step != Step::Detect {
            return false;
        }
        self.abandon_read();
        self.begin_detect();
        true
    }

    pub fn welcome_restore(&mut self) -> bool {
        let Some(w) = self.welcome_mut() else {
            return false;
        };
        if !w.ready() {
            return false;
        }
        w.restore_open = !w.restore_open;
        w.restore_asked = None;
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
            return true;
        }
        match ev.key {
            Key::Enter => {
                if w.keep.edit.is_none() && w.step.return_presses() && w.primary_enabled() {
                    self.welcome_primary();
                    true
                } else {
                    false
                }
            }
            Key::Escape => {
                if !self.welcome_close_edit() {
                    self.welcome_back();
                }
                true
            }
            _ => false,
        }
    }

    pub fn tick_welcome(&mut self, tx: &mut Tx) -> (bool, bool) {
        let mut changed = self.land_welcome();
        let mut animated = false;
        let reduced = self.reduced();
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
            if let Some(text) = w.announce.take() {
                tx.announce(text, LiveRegion::Polite);
            }
            if let Some(key) = w.focus.take() {
                tx.focus_when_shown(key, false);
            }
        }
        changed |= self.poll_restore();
        if let Some(wait) = self.welcome_wait(reduced) {
            tx.wake_after_key(crate::WAKE_WELCOME, wait);
        }
        (changed, animated)
    }

    fn welcome_wait(&self, reduced: bool) -> Option<Duration> {
        let w = self.welcome_shown()?;
        let mut waits = Vec::new();
        waits.extend(w.motion_wait());
        if let Probe::Pending(since) = w.detect {
            let skeleton = Duration::from_secs_f32(motion::SKELETON_AFTER);
            if since.elapsed() < skeleton {
                waits.push(skeleton - since.elapsed());
            }
        }
        if w.restore_open {
            waits.push(RESTORE_EVERY);
        }
        if !w.arrived && !reduced {
            waits.push(Duration::from_millis(16));
        }
        waits.into_iter().min()
    }

    fn poll_restore(&mut self) -> bool {
        let due = self.welcome_shown().is_some_and(|w| {
            w.restore_open
                && w.restore_asked
                    .is_none_or(|at| at.elapsed() >= RESTORE_EVERY)
        });
        if !due || self.feed.is_running(Ask::Status) {
            return false;
        }
        if let Some(w) = self.welcome_mut() {
            w.restore_asked = Some(Instant::now());
        }
        self.spawn(Ask::Status);
        false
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
                    Ask::Draft
                        | Ask::Decide
                        | Ask::Deliver
                        | Ask::Schedule
                        | Ask::Queue
                        | Ask::Plan
                        | Ask::Include
                        | Ask::Leave
                        | Ask::SkipDrafting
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
                    && let Some(e) = w.engine.as_mut()
                {
                    e.version = Some(line.trim().to_owned());
                    return true;
                }
                false
            }
            (Ask::Status, Item::Line(line)) => {
                if let Some(status) = Status::parse(&line) {
                    if let Slot::Asking { status: slot, .. } = &mut self.welcome {
                        *slot = Some(status);
                    } else {
                        self.restore_seen(&status);
                    }
                }
                false
            }
            (Ask::Status, Item::Ended { code, stderr }) => self.status_ended(code, stderr),
            (Ask::Status, Item::Failed(_)) => {
                self.welcome = Slot::None;
                true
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
        if matches!(w.step, Step::Index | Step::Keep) {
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
        w.keep.total = waiting.len();
        w.keep.waiting = Some(waiting);
        w.keep.failed = None;
        w.appeared = true;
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
            if let Some(list) = w.keep.waiting.as_mut() {
                list.retain(|r| r.id != id);
            }
            match how {
                How::Dismiss => w.keep.dismissed += 1,
                How::Keep | How::Edit => w.keep.kept += 1,
            }
            w.keep.edit = None;
            w.appeared = true;
            self.spawn(Ask::Preview);
        } else {
            if how != How::Dismiss {
                self.spawn(Ask::Preview);
            }
            self.toast(run_error(Ask::Decide, code, details));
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
        let removals = w.delivered.as_ref().is_some_and(|d| !d.removed.is_empty());
        if removals {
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
        self.welcome = Slot::None;
        if skipped {
            self.toast(
                Toast::info("The nightly run is off")
                    .detail("Turn it on in Settings, under Schedule."),
            );
        }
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

    fn restore_seen(&mut self, status: &Status) {
        let restored =
            self.welcome_shown().is_some_and(|w| w.restore_open) && !status.opens_on_launch();
        if restored {
            self.welcome = Slot::None;
            self.reload_after_write();
        }
    }

    fn status_ended(&mut self, code: Option<i32>, stderr: String) -> bool {
        let Slot::Asking { reopen, status } = std::mem::take(&mut self.welcome) else {
            return false;
        };
        let reopened = |reopen: bool, why: String, s: &mut State| {
            if reopen {
                s.toast(run_error(Ask::Status, code, why));
            }
        };
        let Some(status) = status.filter(|_| code == Some(0)) else {
            reopened(reopen, stderr, self);
            return true;
        };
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
