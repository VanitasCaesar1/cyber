use cyber_core::config::{Config, Workspace};
use cyber_core::doctor::{self, Status as CheckStatus};
use cyber_core::fleet::marks::FleetAnswer;
use cyber_core::hooks::{self, AgentDirs, RowState};
use cyber_core::lessons::{self, Lesson, RuleScope, Status as LessonStatus};
use rune::{Curve, Easing, El, Key, KeyEvent, Latest, Transition, col, el, row, text};
use time::OffsetDateTime;

use crate::State;
use crate::data::{Retirement, RuleRow, Tone};
use crate::fleet_edit;
use crate::loadout_edit;
use crate::run;
use crate::tokens::{Tokens, motion, space};
use crate::ui::button::{Button, Dismiss, Tier, reduced_motion, screen_primary, step_button};
use crate::ui::console::{self, ModalHeight};
use crate::ui::error::{AppError, ErrorCode};
use crate::ui::state::{BlockSize, EmptyKind, Preview, mark_on_line};
use crate::ui::toast::{Toast, UNDO_REFUSED, Undo};
use crate::ui::ty;

const DETAIL_CHARS: usize = 220;
const HEADING_CHARS: usize = 90;
const TOAST_CHARS: usize = 90;
const SHEET_WIDTH: f32 = 720.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckRow {
    pub name: String,
    pub tone: Option<Tone>,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Load {
    Loading,
    Ready(Vec<CheckRow>),
    Unavailable(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sheet {
    Checks {
        trigger: String,
        hooks_first: bool,
        state: Load,
    },
    Rules {
        trigger: String,
        current: Option<String>,
    },
    Memory {
        trigger: String,
    },
}

pub type Restore = fn(&Config, &str, OffsetDateTime) -> Result<(), String>;

#[derive(Default)]
pub struct Actions {
    pub sheet: Option<Sheet>,
    pub checks: Latest<Result<Vec<CheckRow>, String>>,
    pub hooks: Latest<Result<usize, String>>,
    pub hooks_running: bool,
}

pub fn short(s: &str, n: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= n {
        return s.to_owned();
    }
    let cut: String = s.chars().take(n).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head);
    format!("{}\u{2026}", cut.trim_end_matches([',', ';', ':', '.']))
}

fn failed(args: &str, detail: impl Into<String>) -> AppError {
    AppError::new(
        ErrorCode::CommandFailed {
            args: args.to_owned(),
            code: None,
        },
        detail,
    )
}

pub fn restore_by_id(cfg: &Config, id: &str, now: OffsetDateTime) -> Result<(), String> {
    let lesson = find(&cfg.home, id).ok_or_else(|| format!("no rule {id}"))?;
    lessons::restore(cfg, lesson.id, now)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn find(home: &std::path::Path, id: &str) -> Option<Lesson> {
    lessons::list(home)
        .ok()?
        .into_iter()
        .find(|l| l.id.to_string() == id)
}

fn tone_of(status: CheckStatus) -> Option<Tone> {
    match status {
        CheckStatus::Ok => None,
        CheckStatus::Warn => Some(Tone::Warn),
        CheckStatus::Problem => Some(Tone::Bad),
    }
}

pub fn workspace_for(cfg: &Config, lesson: &Lesson, first: Option<Workspace>) -> Option<Workspace> {
    match lesson.rule_scope().filter(RuleScope::is_note) {
        Some(scope) => lessons::workspace_of(cfg, &scope).or(first),
        None => first,
    }
}

pub fn run_checks(
    home: &std::path::Path,
    user_home: Option<&std::path::Path>,
) -> Result<Vec<CheckRow>, String> {
    let cfg =
        Config::load_quiet_in(home).map_err(|e| format!("Cyber's config can't be read: {e}"))?;
    let entry = cfg
        .workspaces
        .first()
        .ok_or_else(|| "No workspace is set up yet, so there is nothing to check.".to_owned())?;
    let ws = Workspace::load_entry_read_only(&cfg, entry)
        .map_err(|e| format!("The workspace can't be read: {e}"))?;
    let bin = run::resolve(home, user_home)
        .ok_or_else(|| "Cyber's command-line tool was not found.".to_owned())?;
    Ok(doctor::run_for(&cfg, &ws, &bin)
        .checks
        .into_iter()
        .map(|c| CheckRow {
            name: c.name.to_owned(),
            tone: tone_of(c.status),
            detail: c.detail,
        })
        .collect())
}

pub fn install_hooks(
    home: &std::path::Path,
    dirs: &AgentDirs,
    bin: &std::path::Path,
) -> Result<usize, String> {
    let cfg = Config::load_in(home).map_err(|e| e.to_string())?;
    let bin = bin.to_string_lossy().into_owned();
    let mut written = 0;
    for row in hooks::status_all(home, dirs, &cfg) {
        if !matches!(
            row.state,
            RowState::Missing | RowState::Broken | RowState::RulesOnly
        ) {
            continue;
        }
        let Some(file) = &row.file else { continue };
        for agent in row.agent.file_agents() {
            let done = hooks::install_file(file, *agent, &bin)
                .map_err(|e| format!("{}: {e}", file.display()))?;
            if !done.is_empty() {
                written += 1;
            }
        }
    }
    Ok(written)
}

impl State {
    pub fn set_up_actions(&mut self, waker: &rune::Waker) {
        self.acts.checks.set_waker(waker.clone());
        self.acts.hooks.set_waker(waker.clone());
    }

    pub fn open_checks(&mut self, trigger: &str, hooks_first: bool) {
        if self.refuse() {
            return;
        }
        self.acts.sheet = Some(Sheet::Checks {
            trigger: trigger.to_owned(),
            hooks_first,
            state: Load::Loading,
        });
        self.start_checks();
    }

    pub fn start_checks(&mut self) {
        if let Some(Sheet::Checks { state, .. }) = self.acts.sheet.as_mut() {
            *state = Load::Loading;
        }
        let home = self.home.clone();
        let user_home = self.dirs.user_home.clone();
        self.acts
            .checks
            .request((home, user_home), |(home, user_home)| {
                run_checks(&home, user_home.as_deref())
            });
    }

    pub fn open_rules(&mut self, trigger: &str) {
        self.acts.sheet = Some(Sheet::Rules {
            trigger: trigger.to_owned(),
            current: None,
        });
    }

    pub fn open_rules_at(&mut self, trigger: &str, id: &str) {
        self.acts.sheet = Some(Sheet::Rules {
            trigger: trigger.to_owned(),
            current: Some(id.to_owned()),
        });
    }

    pub fn rules_open(&self) -> bool {
        matches!(self.acts.sheet, Some(Sheet::Rules { .. }))
    }

    pub fn rules_place(&self) -> Option<(usize, usize)> {
        let Some(Sheet::Rules { current, .. }) = &self.acts.sheet else {
            return None;
        };
        let waiting = &self.overview()?.rules.waiting;
        if waiting.is_empty() {
            return None;
        }
        let at = current
            .as_ref()
            .and_then(|c| waiting.iter().position(|r| &r.id == c))
            .unwrap_or(0);
        Some((at, waiting.len()))
    }

    pub fn current_rule(&self) -> Option<&RuleRow> {
        let (at, _) = self.rules_place()?;
        self.overview()?.rules.waiting.get(at)
    }

    pub fn step_rule(&mut self, by: isize) -> bool {
        let Some((at, len)) = self.rules_place() else {
            return false;
        };
        let Some(to) = at.checked_add_signed(by).filter(|to| *to < len) else {
            return false;
        };
        let id = self
            .overview()
            .and_then(|o| o.rules.waiting.get(to))
            .map(|r| r.id.clone());
        self.show_rule(id)
    }

    fn show_rule(&mut self, id: Option<String>) -> bool {
        match self.acts.sheet.as_mut() {
            Some(Sheet::Rules { current, .. }) => {
                *current = id;
                true
            }
            _ => false,
        }
    }

    fn leave_card(&mut self, id: &str) {
        let next = self.overview().and_then(|o| {
            let waiting = &o.rules.waiting;
            let at = waiting.iter().position(|r| r.id == id)?;
            waiting
                .get(at + 1)
                .or_else(|| at.checked_sub(1).and_then(|i| waiting.get(i)))
                .map(|r| r.id.clone())
        });
        self.show_rule(next);
    }

    pub fn rules_key(&mut self, ev: &KeyEvent) -> bool {
        if self.rules_place().is_none() || ev.mods.cmd || ev.mods.ctrl || ev.mods.alt {
            return false;
        }
        match ev.key {
            Key::Left => {
                self.step_rule(-1);
                true
            }
            Key::Right => {
                self.step_rule(1);
                true
            }
            Key::Backspace | Key::Delete => {
                if let Some(id) = self.current_rule().map(|r| r.id.clone()) {
                    self.dismiss_rule(&id);
                }
                true
            }
            _ => false,
        }
    }

    pub fn close_action_sheet(&mut self) {
        self.acts.sheet = None;
        self.acts.checks.cancel();
    }

    pub fn set_up_hooks(&mut self) -> bool {
        if self.refuse() {
            return false;
        }
        if self.acts.hooks_running {
            return false;
        }
        let Some(bin) = self.cyber_binary() else {
            return false;
        };
        self.acts.hooks_running = true;
        let home = self.home.clone();
        let dirs = self.dirs.clone();
        self.acts
            .hooks
            .request((home, dirs, bin), |(home, dirs, bin)| {
                install_hooks(&home, &dirs, &bin)
            });
        true
    }

    pub fn land_actions(&mut self) -> bool {
        let mut changed = false;
        if let Some(result) = self.acts.checks.take() {
            if let Some(Sheet::Checks { state, .. }) = self.acts.sheet.as_mut() {
                *state = match result {
                    Ok(rows) => Load::Ready(rows),
                    Err(why) => Load::Unavailable(why),
                };
            }
            changed = true;
        }
        if let Some(result) = self.acts.hooks.take() {
            self.acts.hooks_running = false;
            match result {
                Ok(0) => self.toast(Toast::info("Hooks were already set up")),
                Ok(n) => self.toast(Toast::done(if n == 1 {
                    "Set up hooks in 1 file".to_owned()
                } else {
                    format!("Set up hooks in {n} files")
                })),
                Err(why) => self.toast(Toast::failure(
                    failed("hooks install", why),
                    Some(std::sync::Arc::new(|s: &mut State| {
                        s.set_up_hooks();
                    })),
                )),
            }
            self.reload_after_write();
            changed = true;
        }
        changed
    }

    fn rule_row(&self, id: &str) -> Option<RuleRow> {
        let overview = self.overview()?;
        overview
            .rules
            .waiting
            .iter()
            .chain(&overview.rules.kept)
            .find(|r| r.id == id)
            .cloned()
    }

    fn write_gate(&mut self) -> bool {
        !self.refuse()
    }

    fn write_config(&mut self) -> Option<(Config, Option<Workspace>)> {
        match Config::load_in(&self.home) {
            Ok(cfg) => {
                let ws = Workspace::load_optional(&cfg).ok().flatten();
                Some((cfg, ws))
            }
            Err(e) => {
                self.toast(Toast::failure(
                    AppError::new(ErrorCode::ConfigUnreadable, e.to_string()),
                    None,
                ));
                None
            }
        }
    }

    fn patch_rules(&mut self, change: impl FnOnce(&mut crate::data::Rules)) {
        if let Some(o) = self.home_data_mut().and_then(|d| d.overview_mut()) {
            change(&mut o.rules);
        }
    }

    pub fn keep_rule(&mut self, id: &str) {
        self.keep_rule_with(id, None);
    }

    pub fn keep_edited(&mut self, id: &str, text: &str) {
        self.keep_rule_with(id, Some(text.trim().to_owned()));
    }

    fn keep_rule_with(&mut self, id: &str, text: Option<String>) {
        if !self.write_gate() {
            return;
        }
        let Some(row) = self.rule_row(id) else { return };
        let Some((cfg, ws)) = self.write_config() else {
            return;
        };
        let Some(lesson) = find(&self.home, id) else {
            return;
        };
        let ws = workspace_for(&cfg, &lesson, ws);
        let now = OffsetDateTime::now_utc();
        match lessons::keep_rule(
            &cfg,
            ws.as_ref(),
            lesson.id,
            None,
            text.as_deref(),
            false,
            now,
        ) {
            Ok(kept) => {
                let receipt = kept.receipt.to_string();
                let (kept_rule, kept_title) = (kept.lesson.rule.clone(), kept.lesson.title.clone());
                let (kept_by, edited) = kept
                    .lesson
                    .kept
                    .as_ref()
                    .map_or((None, false), |k| (k.by, k.edited));
                let machine_rule = kept.note.is_none()
                    && kept
                        .lesson
                        .rule_scope()
                        .is_some_and(|scope| scope.is_person());
                let note = kept
                    .note
                    .as_ref()
                    .and_then(|p| p.file_stem())
                    .map(|n| n.to_string_lossy().into_owned());
                let (said, said_detail) = match &note {
                    Some(n) => (
                        format!("Added to your {n} note"),
                        short(&row.title, TOAST_CHARS),
                    ),
                    None => ("Rule kept".to_owned(), short(&row.title, TOAST_CHARS)),
                };
                let (undo_id, undo_receipt) = (id.to_owned(), receipt.clone());
                self.leave_card(id);
                self.memory_leave(id);
                self.patch_rules(|r| {
                    if let Some(mut taken) = r.take_waiting(&undo_id) {
                        taken.rule = kept_rule;
                        taken.title = kept_title;
                        taken.kept_by = kept_by;
                        taken.edited = edited;
                        taken.updated = now;
                        r.put_kept(taken, receipt, now);
                    }
                });
                self.toast(
                    Toast::undo(
                        said,
                        Undo::now(move |s: &mut State| {
                            s.undo_keep(&undo_id, &undo_receipt, note.as_deref(), restore_by_id);
                        }),
                    )
                    .detail(said_detail),
                );
                if machine_rule && cyber_core::fleet::marks::is_primary(&self.home) {
                    self.offer_fleet(id, &row.title);
                }
                self.reload_after_write();
            }
            Err(e) => {
                let id = id.to_owned();
                self.toast(Toast::failure(
                    AppError::new(ErrorCode::WriteFailed, e.to_string()),
                    Some(std::sync::Arc::new(move |s: &mut State| {
                        s.keep_rule_with(&id, text.clone())
                    })),
                ));
            }
        }
    }

    pub fn undo_rule(&mut self, id: &str) {
        if !self.write_gate() {
            return;
        }
        let Some(row) = self.rule_row(id) else { return };
        let Some((cfg, ws)) = self.write_config() else {
            return;
        };
        let Some(lesson) = find(&self.home, id) else {
            self.toast(Toast::refused(UNDO_REFUSED));
            return;
        };
        if lesson.status != LessonStatus::Kept {
            self.toast(Toast::refused(UNDO_REFUSED));
            return;
        }
        let ws = workspace_for(&cfg, &lesson, ws);
        let now = OffsetDateTime::now_utc();
        match lessons::undo(&cfg, ws.as_ref(), lesson.id, now) {
            Ok(_) => {
                let undo_row = row.clone();
                self.memory_leave(id);
                self.patch_rules(|r| {
                    if let Some(taken) = r.take_kept(&undo_row.id) {
                        r.put_retired(taken, Retirement::Undone, now);
                    }
                });
                let said = format!("Same as cyber undo {}", short(&row.id, 12));
                self.toast(
                    Toast::undo(
                        "Undone",
                        Undo::now(move |s: &mut State| {
                            if s.undo_dismiss(&undo_row, now) {
                                s.keep_rule(&undo_row.id);
                            }
                        }),
                    )
                    .detail(said),
                );
                self.reload_after_write();
            }
            Err(e) => {
                let id = id.to_owned();
                self.toast(Toast::failure(
                    AppError::new(ErrorCode::WriteFailed, e.to_string()),
                    Some(std::sync::Arc::new(move |s: &mut State| s.undo_rule(&id))),
                ));
            }
        }
    }

    fn offer_fleet(&mut self, id: &str, title: &str) {
        let (machine_id, fleet_id) = (id.to_owned(), id.to_owned());
        self.toast(
            Toast::ask(
                "Where does this rule go?",
                (
                    "This machine",
                    std::sync::Arc::new(move |s: &mut State| {
                        s.mark_rule(&machine_id, FleetAnswer::ThisMachine)
                    }),
                ),
                (
                    "Fleet too",
                    std::sync::Arc::new(move |s: &mut State| {
                        s.mark_rule(&fleet_id, FleetAnswer::Fleet)
                    }),
                ),
            )
            .detail(short(title, TOAST_CHARS)),
        );
    }

    pub fn mark_rule(&mut self, id: &str, answer: FleetAnswer) {
        if !self.write_gate() {
            return;
        }
        let Some(lesson) = find(&self.home, id) else {
            return;
        };
        match fleet_edit::confirm_mark(&self.home, lesson.id, answer, &self.person) {
            Ok(_) => {
                let said = match answer {
                    FleetAnswer::Fleet => "Rule goes to the fleet",
                    FleetAnswer::ThisMachine => "Rule stays on this machine",
                };
                self.toast(Toast::done(said));
            }
            Err(why) => self.toast(
                Toast::refused("Rule left undecided")
                    .detail(format!("{why} It stays on this machine until you choose.")),
            ),
        }
    }

    pub fn undo_keep(&mut self, id: &str, receipt: &str, note: Option<&str>, restore: Restore) {
        if !self.write_gate() {
            return;
        }
        let Some((cfg, ws)) = self.write_config() else {
            return;
        };
        let Some(lesson) = find(&self.home, id) else {
            self.toast(Toast::refused(UNDO_REFUSED));
            return;
        };
        let same_keep = lesson.status == LessonStatus::Kept
            && lesson
                .kept
                .as_ref()
                .is_some_and(|k| k.receipt.to_string() == receipt);
        if !same_keep {
            self.toast(Toast::refused(UNDO_REFUSED));
            return;
        }
        let ws = workspace_for(&cfg, &lesson, ws);
        let now = OffsetDateTime::now_utc();
        if let Err(e) = lessons::undo(&cfg, ws.as_ref(), lesson.id, now) {
            self.toast(Toast::failure(
                AppError::new(ErrorCode::WriteFailed, e.to_string()),
                None,
            ));
            return;
        }
        match restore(&cfg, id, now) {
            Ok(()) => {
                self.patch_rules(|r| {
                    if let Some(taken) = r.take_kept(id) {
                        r.put_waiting(taken);
                    }
                });
                self.show_rule(Some(id.to_owned()));
                self.toast(Toast::done("Put back in waiting"));
            }
            Err(why) => {
                let mut taken = None;
                self.patch_rules(|r| {
                    taken = r.take_kept(id);
                    if let Some(row) = taken.clone() {
                        r.put_retired(row, Retirement::Undone, now);
                    }
                });
                let title = match note {
                    Some(n) => format!("Taken out of the {n} note"),
                    None => "Taken back out".to_owned(),
                };
                let id = id.to_owned();
                self.toast(
                    Toast::failure(
                        AppError::new(ErrorCode::WriteFailed, why),
                        Some(std::sync::Arc::new(move |s: &mut State| {
                            s.restore_rule(&id, taken.clone(), restore_by_id);
                        })),
                    )
                    .titled(title)
                    .detail("It is still dismissed. Try again puts it back in waiting."),
                );
            }
        }
        self.reload_after_write();
    }

    pub fn restore_rule(&mut self, id: &str, row: Option<RuleRow>, restore: Restore) -> bool {
        if !self.write_gate() {
            return false;
        }
        let Some((cfg, _)) = self.write_config() else {
            return false;
        };
        let done = match restore(&cfg, id, OffsetDateTime::now_utc()) {
            Ok(()) => {
                if let Some(back) = row {
                    self.patch_rules(|r| {
                        r.take_retired(&back.id);
                        r.put_waiting(back);
                    });
                    self.show_rule(Some(id.to_owned()));
                }
                self.toast(Toast::done("Put back in waiting"));
                true
            }
            Err(why) => {
                let id = id.to_owned();
                self.toast(
                    Toast::failure(
                        AppError::new(ErrorCode::WriteFailed, why),
                        Some(std::sync::Arc::new(move |s: &mut State| {
                            s.restore_rule(&id, row.clone(), restore_by_id);
                        })),
                    )
                    .titled("Still dismissed"),
                );
                false
            }
        };
        self.reload_after_write();
        done
    }

    pub fn dismiss_rule(&mut self, id: &str) {
        if !self.write_gate() {
            return;
        }
        let Some(row) = self.rule_row(id) else { return };
        let Some((cfg, _)) = self.write_config() else {
            return;
        };
        let Some(lesson) = find(&self.home, id) else {
            return;
        };
        let now = OffsetDateTime::now_utc();
        match lessons::dismiss(&cfg, lesson.id, now) {
            Ok(done) => {
                let stamp = done.updated;
                let undo_row = row.clone();
                self.leave_card(id);
                self.memory_leave(id);
                self.patch_rules(|r| {
                    if let Some(taken) = r.take_waiting(&undo_row.id) {
                        r.put_retired(taken, Retirement::Dismissed, stamp);
                    }
                });
                self.toast(
                    Toast::undo(
                        "Rule dismissed",
                        Undo::now(move |s: &mut State| {
                            s.undo_dismiss(&undo_row, stamp);
                        }),
                    )
                    .detail(short(&row.title, TOAST_CHARS)),
                );
                self.reload_after_write();
            }
            Err(e) => {
                let id = id.to_owned();
                self.toast(Toast::failure(
                    AppError::new(ErrorCode::WriteFailed, e.to_string()),
                    Some(std::sync::Arc::new(move |s: &mut State| {
                        s.dismiss_rule(&id)
                    })),
                ));
            }
        }
    }

    pub fn undo_dismiss(&mut self, row: &RuleRow, stamp: OffsetDateTime) -> bool {
        if !self.write_gate() {
            return false;
        }
        let unchanged = find(&self.home, &row.id)
            .is_some_and(|l| l.status == LessonStatus::Dismissed && l.updated == stamp);
        if !unchanged {
            self.toast(Toast::refused(UNDO_REFUSED));
            return false;
        }
        self.restore_rule(&row.id, Some(row.clone()), restore_by_id)
    }
}

fn waiting(t: &Tokens, words: &str) -> El {
    text(words.to_owned())
        .key("sheet/waiting")
        .font(ty::BODY)
        .color(t.muted)
}

fn divider(t: &Tokens) -> El {
    el().w_full().h(space::HAIRLINE).fill(t.edge).a11y_hidden()
}

pub fn build(t: &Tokens, s: &State, layer: &mut Vec<El>) {
    let Some(sheet) = &s.acts.sheet else { return };
    let close = |s: &mut State| s.close_action_sheet();
    match sheet {
        Sheet::Checks {
            trigger,
            hooks_first,
            state,
        } => {
            let busy = *state == Load::Loading;
            let rerun = screen_primary(t, "checks/run", "Run checks")
                .running(busy)
                .build()
                .on_press(|s: &mut State| s.start_checks());
            let close_button = Button::new(t, "checks/close", "Close", Tier::Quiet)
                .build()
                .on_press(|s: &mut State| s.close_action_sheet());
            console::Modal::new("checks", "Checks", checks_body(t, state, *hooks_first))
                .title("Checks")
                .width(SHEET_WIDTH)
                .height(ModalHeight::Fit)
                .footer(close_button)
                .primary(rerun)
                .focus_return(trigger.clone())
                .build(t, layer, close);
        }
        Sheet::Memory { trigger } => crate::memory_view::sheet(t, s, trigger, layer),
        Sheet::Rules { trigger, .. } => {
            let mut modal = console::Modal::new("rules", "Rules waiting for you", rules_body(t, s))
                .title("Rules waiting")
                .width(SHEET_WIDTH)
                .height(ModalHeight::Fixed(space::SHEET_RULES))
                .over(crate::ui::toast::above_sheet(t, s, space::SHEET_RULES))
                .focus_return(trigger.clone());
            if let (Some(r), Some((at, len))) = (s.current_rule(), s.rules_place()) {
                let (keep_id, dismiss_id) = (r.id.clone(), r.id.clone());
                let keep = screen_primary(t, "rules/keep", "Keep")
                    .writes()
                    .build()
                    .on_press(move |s: &mut State| s.keep_rule(&keep_id));
                let dismiss = Dismiss::new(t, "rules/dismiss", "Dismiss \u{232B}")
                    .writes()
                    .build()
                    .on_press(move |s: &mut State| s.dismiss_rule(&dismiss_id));
                modal = modal
                    .title_end(done_button(t))
                    .leading(rules_pager(t, at, len))
                    .footer(dismiss)
                    .primary(keep);
            }
            modal.build(t, layer, close);
        }
    }
}

fn done_button(t: &Tokens) -> El {
    Button::new(t, "rules/done", "Done", Tier::Quiet)
        .compact()
        .build()
        .on_press(|s: &mut State| s.close_action_sheet())
}

fn rules_pager(t: &Tokens, at: usize, len: usize) -> El {
    let position = format!("{} of {len}", at + 1);
    row()
        .key("rules/pager")
        .gap(space::XS)
        .center_y()
        .child(
            step_button(t, "rules/previous", "Previous rule", false, at > 0).on_press(
                |s: &mut State| {
                    s.step_rule(-1);
                },
            ),
        )
        .child(
            text(position.clone())
                .key("rules/position")
                .font(ty::BODY_NUMBER)
                .color(t.muted)
                .nowrap()
                .role("status")
                .label(format!("Rule {position}")),
        )
        .child(
            step_button(t, "rules/next", "Next rule", true, at + 1 < len).on_press(
                |s: &mut State| {
                    s.step_rule(1);
                },
            ),
        )
}

fn checks_body(t: &Tokens, state: &Load, hooks_first: bool) -> El {
    let rows = match state {
        Load::Loading => return waiting(t, "Running the checks\u{2026}"),
        Load::Unavailable(why) => {
            return text(why.clone())
                .key("checks/unavailable")
                .font(ty::BODY)
                .color(t.muted)
                .w_full()
                .wrap();
        }
        Load::Ready(rows) => rows,
    };
    let mut shown: Vec<&CheckRow> = rows.iter().filter(|c| c.tone == Some(Tone::Bad)).collect();
    shown.extend(rows.iter().filter(|c| c.tone == Some(Tone::Warn)));
    if hooks_first {
        let first = rows
            .iter()
            .filter(|c| c.name.contains("hook") && !shown.iter().any(|s| s.name == c.name));
        let mut head: Vec<&CheckRow> = shown
            .iter()
            .copied()
            .filter(|c| c.name.contains("hook"))
            .collect();
        head.extend(first);
        let tail = shown.iter().copied().filter(|c| !c.name.contains("hook"));
        shown = head.into_iter().chain(tail).collect();
    }
    let ok = rows
        .iter()
        .filter(|c| c.tone.is_none() && !shown.iter().any(|s| s.name == c.name))
        .count();
    let mut out = col().key("checks").w_full().gap(space::XS);
    for (i, c) in shown.iter().enumerate() {
        if i > 0 {
            out = out.child(divider(t));
        }
        out = out.child(check_row(t, c));
    }
    let line = match (shown.is_empty(), ok) {
        (true, n) => format!("All {n} checks are ok."),
        (false, 1) => "1 other check is ok.".to_owned(),
        (false, n) => format!("{n} other checks are ok."),
    };
    if !shown.is_empty() {
        out = out.child(divider(t));
    }
    out.child(
        row()
            .key("checks/ok")
            .role("group")
            .label(line.clone())
            .w_full()
            .gap(space::M)
            .py(space::S)
            .child(mark_on_line(t, Tone::Ok))
            .child(
                text(line)
                    .font(ty::BODY)
                    .color(t.muted)
                    .grow(1.0)
                    .min_w(0.0)
                    .a11y_hidden(),
            ),
    )
}

fn check_row(t: &Tokens, c: &CheckRow) -> El {
    let word = match c.tone {
        Some(Tone::Bad) => "Problem",
        _ => "Note",
    };
    let detail = short(&c.detail, DETAIL_CHARS);
    row()
        .key(format!("checks/{}", c.name.replace(' ', "-")))
        .role("group")
        .label(format!(
            "{word}: {}. {detail}",
            console::sentence_case(&c.name)
        ))
        .w_full()
        .gap(space::M)
        .py(space::S)
        .child(mark_on_line(t, c.tone.unwrap_or(Tone::Ok)))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(space::XS)
                .child(
                    text(console::sentence_case(&c.name))
                        .font(ty::HEADING)
                        .color(t.text)
                        .w_full(),
                )
                .child(text(detail).font(ty::BODY).color(t.muted).w_full().wrap()),
        )
}

fn rules_body(t: &Tokens, s: &State) -> El {
    match s.current_rule() {
        Some(r) => rule_card(t, r),
        None => rules_done(t),
    }
}

fn rules_done(t: &Tokens) -> El {
    let done = screen_primary(t, "rules/done", "Done")
        .build()
        .press_on_return()
        .default_button()
        .on_press(|s: &mut State| s.close_action_sheet());
    col()
        .key("rules")
        .w_full()
        .h(space::SHEET_EMPTY)
        .child(crate::ui::state::block(
            t,
            "rules",
            EmptyKind::Cleared,
            Some(Preview::Cards),
            "You're all caught up",
            Some("New rules appear here after a run."),
            Some(done),
            BlockSize::Full,
        ))
}

fn fact(t: &Tokens, key: &str, name: &str, value: String) -> El {
    row()
        .key(key.to_owned())
        .role("group")
        .label(format!("{name}: {value}"))
        .w_full()
        .gap(space::M)
        .child(
            text(name.to_owned())
                .font(ty::BODY)
                .color(t.faint)
                .w(space::FACT_LABEL)
                .a11y_hidden(),
        )
        .child(
            text(value)
                .font(ty::BODY)
                .color(t.muted)
                .grow(1.0)
                .min_w(0.0)
                .wrap()
                .a11y_hidden(),
        )
}

fn card_motion(card: El) -> El {
    let enter = if reduced_motion() {
        Transition::opacity()
    } else {
        Transition::offset(0.0, space::M).combined(Transition::opacity())
    };
    card.transition(enter).transition_motion(
        Curve::tween(motion::SHEET_IN, Easing::EASE_OUT),
        Curve::tween(motion::SHEET_OUT, Easing::EASE_IN),
    )
}

fn rule_card(t: &Tokens, r: &RuleRow) -> El {
    let key = format!("rule/{}", r.id);
    let (heading, rest) = r.heading_and_rest(HEADING_CHARS);
    let mut card = console::inset(t)
        .key(key.clone())
        .role("group")
        .label(heading.clone())
        .w_full()
        .padding(space::L)
        .gap(space::M)
        .child(
            text(heading)
                .key(format!("{key}/title"))
                .font(ty::HEADING)
                .color(t.text)
                .w_full()
                .wrap(),
        );
    if let Some(rest) = rest {
        card = card.child(
            text(rest)
                .key(format!("{key}/body"))
                .font(ty::BODY)
                .color(t.muted)
                .w_full()
                .wrap(),
        );
    }
    card = card
        .child(divider(t))
        .child(fact(t, &format!("{key}/from"), "From", r.origin.clone()))
        .child(fact(
            t,
            &format!("{key}/drafted"),
            "Drafted",
            loadout_edit::when(&r.created),
        ));
    if let Some(why) = &r.why {
        card = card.child(fact(t, &format!("{key}/why"), "Why it waited", why.clone()));
    }
    if let Some(note) = r.note_name() {
        card = card.child(fact(
            t,
            &format!("{key}/note"),
            "Goes into",
            format!("{note} note"),
        ));
    }
    card_motion(card)
}

pub fn sample_checks(s: &mut State) {
    let row = |name: &str, tone: Option<Tone>, detail: &str| CheckRow {
        name: name.to_owned(),
        tone,
        detail: detail.to_owned(),
    };
    s.acts.sheet = Some(Sheet::Checks {
        trigger: "home/status/checks".to_owned(),
        hooks_first: false,
        state: Load::Ready(vec![
            row(
                "last report",
                Some(Tone::Bad),
                "The last nightly report says the run failed: usage limit, resets 5am.",
            ),
            row(
                "linter",
                Some(Tone::Warn),
                "199 notes; 0 errors, 172 warnings (83 missing frontmatter).",
            ),
            row("config", None, "config.toml reads cleanly"),
            row("index", None, "last ingest just now"),
            row("hooks", None, "22 hooks in 8 files"),
        ]),
    });
}

pub fn sample_rules(s: &mut State) {
    s.open_rules("need/waiting");
}
