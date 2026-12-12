use cyber_core::config::{Config, Workspace};
use cyber_core::doctor::{self, Status as CheckStatus};
use cyber_core::hooks::{self, AgentDirs, RowState};
use cyber_core::lessons::{self, Lesson, Status as LessonStatus};
use rune::{El, Latest, col, el, row, text};
use time::OffsetDateTime;

use crate::State;
use crate::data::{RuleRow, Tone};
use crate::run;
use crate::tokens::{Tokens, space};
use crate::ui::button::{Button, Tier, screen_primary};
use crate::ui::console::{self, ModalHeight};
use crate::ui::error::{AppError, ErrorCode};
use crate::ui::state::mark_on_line;
use crate::ui::toast::{Toast, UNDO_REFUSED, Undo};
use crate::ui::ty;

const DETAIL_CHARS: usize = 220;
const RULE_CHARS: usize = 260;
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

pub fn run_checks(
    home: &std::path::Path,
    user_home: Option<&std::path::Path>,
) -> Result<Vec<CheckRow>, String> {
    let cfg =
        Config::load_quiet_in(home).map_err(|e| format!("Cyber's config can't be read: {e}"))?;
    let ws = Workspace::load_optional_read_only(&cfg)
        .map_err(|e| format!("The workspace can't be read: {e}"))?
        .ok_or_else(|| "No workspace is set up yet, so there is nothing to check.".to_owned())?;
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
        });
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
            self.reload();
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
        let now = OffsetDateTime::now_utc();
        match lessons::keep_rule(&cfg, ws.as_ref(), lesson.id, None, None, false, now) {
            Ok(kept) => {
                let receipt = kept.receipt.to_string();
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
                self.patch_rules(|r| {
                    if let Some(taken) = r.take_waiting(&undo_id) {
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
                self.reload();
            }
            Err(e) => {
                let id = id.to_owned();
                self.toast(Toast::failure(
                    AppError::new(ErrorCode::WriteFailed, e.to_string()),
                    Some(std::sync::Arc::new(move |s: &mut State| s.keep_rule(&id))),
                ));
            }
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
                self.toast(Toast::done("Put back in waiting"));
            }
            Err(why) => {
                self.patch_rules(|r| {
                    r.take_kept(id);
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
                            s.restore_rule(&id, restore_by_id);
                        })),
                    )
                    .titled(title)
                    .detail("It is still dismissed. Try again puts it back in waiting."),
                );
            }
        }
        self.reload();
    }

    pub fn restore_rule(&mut self, id: &str, restore: Restore) {
        if !self.write_gate() {
            return;
        }
        let Some((cfg, _)) = self.write_config() else {
            return;
        };
        match restore(&cfg, id, OffsetDateTime::now_utc()) {
            Ok(()) => self.toast(Toast::done("Put back in waiting")),
            Err(why) => {
                let id = id.to_owned();
                self.toast(
                    Toast::failure(
                        AppError::new(ErrorCode::WriteFailed, why),
                        Some(std::sync::Arc::new(move |s: &mut State| {
                            s.restore_rule(&id, restore_by_id);
                        })),
                    )
                    .titled("Still dismissed"),
                );
            }
        }
        self.reload();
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
                let undo_id = id.to_owned();
                self.patch_rules(|r| {
                    r.take_waiting(&undo_id);
                });
                self.toast(
                    Toast::undo(
                        "Rule dismissed",
                        Undo::now(move |s: &mut State| s.undo_dismiss(&undo_id, stamp)),
                    )
                    .detail(short(&row.title, TOAST_CHARS)),
                );
                self.reload();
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

    pub fn undo_dismiss(&mut self, id: &str, stamp: OffsetDateTime) {
        if !self.write_gate() {
            return;
        }
        let unchanged = find(&self.home, id)
            .is_some_and(|l| l.status == LessonStatus::Dismissed && l.updated == stamp);
        if !unchanged {
            self.toast(Toast::refused(UNDO_REFUSED));
            return;
        }
        self.restore_rule(id, restore_by_id);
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
        Sheet::Rules { trigger } => {
            let done = screen_primary(t, "rules/done", "Done")
                .build()
                .on_press(|s: &mut State| s.close_action_sheet());
            console::Modal::new("rules", "Rules waiting for you", rules_body(t, s))
                .title("Rules waiting")
                .width(SHEET_WIDTH)
                .height(ModalHeight::Fit)
                .primary(done)
                .focus_return(trigger.clone())
                .build(t, layer, close);
        }
    }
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
    let Some(overview) = s.overview() else {
        return waiting(t, "No rules are waiting.");
    };
    if overview.rules.waiting.is_empty() {
        return waiting(t, "No rules are waiting.");
    }
    let mut out = col().key("rules").w_full().gap(space::XS);
    for (i, r) in overview.rules.waiting.iter().enumerate() {
        if i > 0 {
            out = out.child(divider(t));
        }
        out = out.child(rule_row(t, r));
    }
    out
}

fn rule_row(t: &Tokens, r: &RuleRow) -> El {
    let key = format!("rule/{}", r.id);
    let (keep_id, dismiss_id) = (r.id.clone(), r.id.clone());
    let (heading, rest) = r.heading_and_rest(HEADING_CHARS);
    let mut body = col().grow(1.0).min_w(0.0).gap(space::XS).child(
        text(heading)
            .key(format!("{key}/title"))
            .font(ty::HEADING)
            .color(t.text)
            .w_full()
            .wrap(),
    );
    if let Some(rest) = rest {
        body = body.child(
            text(short(&rest, RULE_CHARS))
                .key(format!("{key}/body"))
                .font(ty::BODY)
                .color(t.muted)
                .w_full()
                .wrap(),
        );
    }
    let body = body.child(
        text(r.origin.clone())
            .font(ty::BODY)
            .color(t.faint)
            .w_full()
            .wrap(),
    );
    let buttons = row()
        .gap(space::S)
        .child(
            Button::new(t, format!("{key}/keep"), "Keep", Tier::Secondary)
                .compact()
                .writes()
                .build()
                .on_press(move |s: &mut State| s.keep_rule(&keep_id)),
        )
        .child(
            Button::new(t, format!("{key}/dismiss"), "Dismiss", Tier::Quiet)
                .compact()
                .writes()
                .build()
                .on_press(move |s: &mut State| s.dismiss_rule(&dismiss_id)),
        );
    row()
        .key(key)
        .w_full()
        .gap(space::L)
        .py(space::M)
        .child(body)
        .child(buttons)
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
