use cyber_core::doctor::{FAILED_HOURS, LATE_HOURS, UNSCHEDULED_HOURS};
use cyber_core::dream::report::{self, FailureKind};
use rune::{El, IntoPressHandler, col, row, text};
use time::{Duration, OffsetDateTime};

use super::button::{Button, Tier};
use super::ty;
use crate::tokens::{Tokens, space};

pub use crate::data::Tone;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErrorCode {
    NightlyUsageLimit { resets: Option<OffsetDateTime> },
    NightlyFailed,
    NightlyLate { overdue: bool },
    NightlyMissed,
    ConfigUnreadable,
    IndexUnreadable,
    AppTooOld { by: Option<String> },
    OnboardTooOld { version: Option<String> },
    CoverageUnreadable,
    HooksMissing { agents: Vec<String> },
    HookFailing { count: usize, hook: String },
    CliNotFound,
    CommandFailed { args: String, code: Option<i32> },
    WriteFailed,
    SearchFailed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppError {
    pub code: ErrorCode,
    pub detail: String,
}

impl AppError {
    pub fn new(code: ErrorCode, detail: impl Into<String>) -> AppError {
        AppError {
            code,
            detail: detail.into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Field,
    Action,
    Section,
    Health,
    Blocking,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionKind {
    RunNow,
    RunAgain,
    OpenConfig,
    ShowChecks,
    UpdateApp,
    SetUpHooks,
    CheckHooks,
    SetUpCyber,
    InstallCyber,
    UpdateEngine,
    TryAgain,
}

impl ActionKind {
    pub fn writes(self) -> bool {
        matches!(
            self,
            ActionKind::RunNow
                | ActionKind::RunAgain
                | ActionKind::ShowChecks
                | ActionKind::SetUpHooks
                | ActionKind::CheckHooks
                | ActionKind::SetUpCyber
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub label: &'static str,
    pub kind: ActionKind,
    pub tooltip: Option<String>,
    pub out: bool,
    pub running: bool,
}

impl Action {
    pub fn of(label: &'static str, kind: ActionKind) -> Action {
        Action {
            label,
            kind,
            tooltip: None,
            out: false,
            running: false,
        }
    }

    pub fn running(mut self, running: bool) -> Action {
        self.running = running;
        self
    }

    fn out(mut self) -> Action {
        self.out = true;
        self
    }

    pub fn tip(mut self, tooltip: Option<String>) -> Action {
        self.tooltip = tooltip;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Presentation {
    pub level: Level,
    pub tone: Tone,
    pub headline: String,
    pub sentence: String,
    pub action: Option<Action>,
}

impl ErrorCode {
    pub fn level(&self) -> Level {
        match self {
            ErrorCode::NightlyUsageLimit { .. }
            | ErrorCode::NightlyFailed
            | ErrorCode::NightlyLate { .. }
            | ErrorCode::NightlyMissed
            | ErrorCode::HooksMissing { .. }
            | ErrorCode::HookFailing { .. } => Level::Health,
            ErrorCode::ConfigUnreadable
            | ErrorCode::IndexUnreadable
            | ErrorCode::AppTooOld { .. } => Level::Blocking,
            ErrorCode::CliNotFound
            | ErrorCode::OnboardTooOld { .. }
            | ErrorCode::CommandFailed { .. }
            | ErrorCode::WriteFailed => Level::Action,
            ErrorCode::CoverageUnreadable | ErrorCode::SearchFailed => Level::Section,
        }
    }

    fn precedence(&self) -> Option<u8> {
        match self {
            ErrorCode::AppTooOld { .. } => Some(0),
            ErrorCode::ConfigUnreadable => Some(1),
            ErrorCode::IndexUnreadable => Some(2),
            ErrorCode::HooksMissing { .. } => Some(3),
            ErrorCode::NightlyMissed => Some(4),
            ErrorCode::NightlyFailed => Some(5),
            ErrorCode::NightlyUsageLimit { .. } => Some(6),
            ErrorCode::HookFailing { .. } => Some(7),
            ErrorCode::NightlyLate { .. } => Some(8),
            _ => None,
        }
    }
}

pub fn presentation(error: &AppError) -> Presentation {
    presentation_with(error, None, None)
}

pub fn presentation_with(
    error: &AppError,
    now: Option<OffsetDateTime>,
    next_run: Option<OffsetDateTime>,
) -> Presentation {
    let level = error.code.level();
    let (tone, headline, sentence, action): (Tone, String, String, Option<Action>) =
        match &error.code {
            ErrorCode::NightlyUsageLimit { resets } => {
                let (sentence, tooltip) = usage_limit_words(*resets, now, next_run);
                (
                    Tone::Warn,
                    "Last night's run stopped at Claude's usage limit".to_owned(),
                    sentence,
                    Some(Action::of("Run now", ActionKind::RunNow).tip(tooltip)),
                )
            }
            ErrorCode::NightlyFailed => (
                Tone::Bad,
                "Last night's run failed".to_owned(),
                "Nothing new was learned from the latest sessions. Run it again, and open details if it fails twice.".to_owned(),
                Some(Action::of("Run again", ActionKind::RunAgain)),
            ),
            ErrorCode::NightlyLate { overdue: false } => (
                Tone::Warn,
                "The nightly run is late".to_owned(),
                format!("It has not finished in over {LATE_HOURS} hours. Run it now to catch up."),
                Some(Action::of("Run now", ActionKind::RunNow)),
            ),
            ErrorCode::NightlyLate { overdue: true } => (
                Tone::Warn,
                "The nightly run is overdue".to_owned(),
                format!("No schedule is installed, and it has not run in over {UNSCHEDULED_HOURS} hours. Run it now to catch up."),
                Some(Action::of("Run now", ActionKind::RunNow)),
            ),
            ErrorCode::NightlyMissed => (
                Tone::Bad,
                "The nightly run missed a night".to_owned(),
                format!("It has not finished in over {FAILED_HOURS} hours. Run it now to catch up."),
                Some(Action::of("Run now", ActionKind::RunNow)),
            ),
            ErrorCode::ConfigUnreadable => (
                Tone::Bad,
                "Cyber can't read its settings".to_owned(),
                "The settings file has a mistake, so nothing can load. Open it, fix the line and save.".to_owned(),
                Some(Action::of("Open config", ActionKind::OpenConfig)),
            ),
            ErrorCode::IndexUnreadable => (
                Tone::Bad,
                "Cyber can't read its index".to_owned(),
                "Search and sessions are unavailable until it opens. The checks show what is wrong.".to_owned(),
                Some(Action::of("Show checks", ActionKind::ShowChecks)),
            ),
            ErrorCode::AppTooOld { by } => (
                Tone::Bad,
                "This app is older than your files".to_owned(),
                match by {
                    Some(v) => format!("Your Cyber home was last written by Cyber {v}. Update the app so it reads those files correctly."),
                    None => "Your Cyber home was last written by a newer Cyber. Update the app so it reads those files correctly.".to_owned(),
                },
                Some(Action::of("Update the app", ActionKind::UpdateApp).out()),
            ),
            ErrorCode::OnboardTooOld { version } => (
                Tone::Warn,
                "Cyber needs an update".to_owned(),
                match version {
                    Some(v) => format!("The cyber on this Mac is {v}, older than this app can use. Update it, then check again."),
                    None => "The cyber on this Mac is older than this app can use. Update it, then check again.".to_owned(),
                },
                Some(Action::of("Update engine", ActionKind::UpdateEngine)),
            ),
            ErrorCode::CoverageUnreadable => (
                Tone::Bad,
                "Cyber can't build the coverage".to_owned(),
                "The map and its numbers are unavailable until the report can be read.".to_owned(),
                Some(Action::of("Try again", ActionKind::TryAgain)),
            ),
            ErrorCode::HooksMissing { agents } => (
                Tone::Bad,
                "No agent has the Cyber hook".to_owned(),
                match agents.as_slice() {
                    [] => "Sessions start without memory. Set up the hook to change that.".to_owned(),
                    list => format!(
                        "Sessions start without memory. Set up the hook for {}.",
                        join_names(list)
                    ),
                },
                Some(Action::of("Set up hooks", ActionKind::SetUpHooks)),
            ),
            ErrorCode::HookFailing { count, hook } => (
                Tone::Warn,
                format!("The {hook} hook failed {count} {}", times(*count)),
                "Some sessions started without memory. The checks show which hook fails and why.".to_owned(),
                Some(Action::of("Check hooks", ActionKind::CheckHooks)),
            ),
            ErrorCode::CliNotFound => (
                Tone::Bad,
                "Cyber's command-line tool was not found".to_owned(),
                "Install it, then try again.".to_owned(),
                Some(Action::of("Install Cyber", ActionKind::InstallCyber)),
            ),
            ErrorCode::CommandFailed { .. } => (
                Tone::Bad,
                "That didn't finish".to_owned(),
                "The command stopped with an error. Details has what it said.".to_owned(),
                Some(Action::of("Try again", ActionKind::TryAgain)),
            ),
            ErrorCode::WriteFailed => (
                Tone::Bad,
                "Cyber couldn't save that".to_owned(),
                "The change was not made. Try again.".to_owned(),
                Some(Action::of("Try again", ActionKind::TryAgain)),
            ),
            ErrorCode::SearchFailed => (
                Tone::Bad,
                "Search can't read the index".to_owned(),
                "Your sessions and notes are still there. Try again, or run the checks if it keeps failing.".to_owned(),
                Some(Action::of("Try again", ActionKind::TryAgain)),
            ),
        };
    Presentation {
        level,
        tone,
        headline,
        sentence,
        action,
    }
}

fn times(count: usize) -> &'static str {
    if count == 1 {
        "time today"
    } else {
        "times today"
    }
}

fn ranked(codes: &[AppError]) -> Vec<&AppError> {
    let mut ranked: Vec<(u8, &AppError)> = codes
        .iter()
        .filter_map(|e| e.code.precedence().map(|rank| (rank, e)))
        .collect();
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked.into_iter().map(|(_, e)| e).collect()
}

pub fn worst(codes: &[AppError]) -> Option<&AppError> {
    ranked(codes).first().copied()
}

pub fn present(
    codes: &[AppError],
    now: OffsetDateTime,
    next_run: Option<OffsetDateTime>,
) -> Option<Presentation> {
    let ranked = ranked(codes);
    let first = *ranked.first()?;
    let mut shown = presentation_with(first, Some(now), next_run);
    if first.code.level() == Level::Health
        && let Some(second) = ranked.get(1)
    {
        shown.sentence = format!("{} {}", shown.sentence, also(&second.code));
    }
    Some(shown)
}

fn also(code: &ErrorCode) -> String {
    match code {
        ErrorCode::HooksMissing { .. } => "No agent has the hook either.".to_owned(),
        ErrorCode::NightlyMissed => "A night was also missed.".to_owned(),
        ErrorCode::NightlyFailed => "The last nightly run also failed.".to_owned(),
        ErrorCode::NightlyUsageLimit { .. } => {
            "The last nightly run also stopped at the usage limit.".to_owned()
        }
        ErrorCode::HookFailing { count, .. } => {
            format!("The hook also failed {count} {}.", times(*count))
        }
        ErrorCode::NightlyLate { overdue: false } => "The nightly run is also late.".to_owned(),
        ErrorCode::NightlyLate { overdue: true } => "The nightly run is also overdue.".to_owned(),
        _ => String::new(),
    }
}

fn clock(t: OffsetDateTime) -> String {
    format!("{:02}:{:02}", t.hour(), t.minute())
}

fn when(target: OffsetDateTime, now: OffsetDateTime) -> String {
    let target = target.to_offset(now.offset());
    let away = (target - now).abs();
    if away < Duration::hours(24) {
        format!("at {}", clock(target))
    } else {
        format!("on {} at {}", target.weekday(), clock(target))
    }
}

fn run_day(next: OffsetDateTime, now: OffsetDateTime) -> String {
    let next = next.to_offset(now.offset());
    if next - now > Duration::hours(24) {
        format!("on {}", next.weekday())
    } else if next.hour() >= 18 || next.hour() < 6 {
        "tonight".to_owned()
    } else if next.date() == now.date() {
        "today".to_owned()
    } else {
        "tomorrow".to_owned()
    }
}

fn usage_limit_words(
    resets: Option<OffsetDateTime>,
    now: Option<OffsetDateTime>,
    next_run: Option<OffsetDateTime>,
) -> (String, Option<String>) {
    let Some(now) = now else {
        return ("Cyber runs it again on its next schedule.".to_owned(), None);
    };
    let passed = resets.is_some_and(|r| now >= r);
    let first = match resets {
        Some(_) if passed => "The limit has reset.".to_owned(),
        Some(r) => format!("The limit resets {}.", when(r, now)),
        None => "The limit resets later.".to_owned(),
    };
    let next_before_reset = !passed && resets.is_some_and(|r| next_run.is_some_and(|n| n < r));
    let second = match next_run {
        Some(n) if next_before_reset => {
            let at = clock(n.to_offset(now.offset()));
            match run_day(n, now).as_str() {
                "tonight" => format!("Tonight's {at} run may stop the same way."),
                day => format!("The run at {at} {day} may stop the same way."),
            }
        }
        Some(n) => format!(
            "Cyber runs it again at {} {}.",
            clock(n.to_offset(now.offset())),
            run_day(n, now)
        ),
        None if passed => "Run it now to catch up.".to_owned(),
        None => String::new(),
    };
    let sentence = if second.is_empty() {
        first
    } else {
        format!("{first} {second}")
    };
    let tooltip = match resets {
        Some(r) if passed => Some(format!("The limit reset {}.", when(r, now))),
        Some(r) => Some(format!(
            "A run before {} may stop the same way.",
            clock(r.to_offset(now.offset()))
        )),
        None => Some("A run may stop the same way.".to_owned()),
    };
    (sentence, tooltip)
}

fn join_names(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

pub fn classify_dream(message: &str, at: OffsetDateTime) -> AppError {
    let offset = cyber_core::usage::local_offset_at(at);
    let failure = report::classify(message, at, offset);
    let code = match failure.kind {
        FailureKind::UsageLimit => ErrorCode::NightlyUsageLimit {
            resets: failure.resets_at,
        },
        FailureKind::Other => ErrorCode::NightlyFailed,
    };
    AppError::new(code, message)
}

pub const INSTALL_URL: &str = "https://github.com/VanitasCaesar1/cyber/releases/latest";

pub fn action_button(t: &Tokens, key: &str, action: &Action, tier: Tier) -> Option<El> {
    Some(action_press(
        action,
        Button::new(t, key, action.label, tier),
    ))
}

pub fn primary_action_button(t: &Tokens, key: &str, action: &Action) -> El {
    action_press(action, super::button::screen_primary(t, key, action.label))
}

fn action_press(action: &Action, mut b: Button) -> El {
    let kind = action.kind;
    if action.out {
        b = b.out();
    }
    if let Some(tip) = &action.tooltip {
        b = b.tip(tip.clone());
    }
    if kind.writes() {
        b = b.writes();
    }
    b.running(action.running)
        .build()
        .on_press(move |s: &mut crate::State, tx: &mut rune::Tx| s.run_action(kind, tx))
}

pub fn failure_action<'a>(
    t: &'a Tokens,
    key: &'a str,
) -> impl Fn(&Presentation) -> Option<El> + 'a {
    move |p| {
        p.action
            .as_ref()
            .and_then(|a| action_button(t, key, a, Tier::Secondary))
    }
}

pub fn field_error(t: &Tokens, key: &str, sentence: &str) -> El {
    row()
        .key(key.to_owned())
        .role("alert")
        .label(sentence.to_owned())
        .w_full()
        .gap(space::S)
        .child(super::state::mark_on_line(t, Tone::Warn))
        .child(
            text(sentence.to_owned())
                .font(ty::BODY)
                .color(t.text)
                .wrap()
                .grow(1.0)
                .min_w(0.0)
                .a11y_hidden(),
        )
}

pub fn details<A, B>(
    t: &Tokens,
    key: &str,
    error: &AppError,
    open: bool,
    on_toggle: impl IntoPressHandler<A>,
    on_copy: impl IntoPressHandler<B>,
) -> El {
    let mut out = col()
        .key(key.to_owned())
        .w_full()
        .items_start()
        .gap(space::S)
        .child(
            Button::new(t, format!("{key}/toggle"), "Details", Tier::Quiet)
                .compact()
                .flush()
                .disclosure(open)
                .build()
                .expanded(open)
                .on_press(on_toggle),
        );
    if open {
        out = out.child(
            col()
                .key(format!("{key}/raw"))
                .role("group")
                .label("Details")
                .w_full()
                .gap(space::S)
                .padding(space::M)
                .radius(space::CORNER)
                .continuous_corners()
                .fill(t.well)
                .border(1.0, t.edge)
                .child(
                    text(error.detail.clone())
                        .font(ty::MONO)
                        .color(t.muted)
                        .wrap_anywhere()
                        .selectable(true)
                        .w_full(),
                )
                .child(
                    Button::new(t, format!("{key}/copy"), "Copy", Tier::Quiet)
                        .compact()
                        .build()
                        .on_press(on_copy),
                ),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    fn err(code: ErrorCode) -> AppError {
        AppError::new(code, "raw text")
    }

    fn at(code: ErrorCode) -> Presentation {
        presentation(&err(code))
    }

    fn limit(resets: Option<OffsetDateTime>) -> AppError {
        err(ErrorCode::NightlyUsageLimit { resets })
    }

    const NINE: OffsetDateTime = datetime!(2026-12-10 09:00 UTC);
    const THREE: OffsetDateTime = datetime!(2026-12-10 03:00 UTC);
    const RESET: OffsetDateTime = datetime!(2026-12-10 05:00 UTC);
    const TWO_TONIGHT: OffsetDateTime = datetime!(2026-12-11 02:00 UTC);

    fn expect(p: &Presentation, level: Level, tone: Tone, label: &str, kind: ActionKind) {
        assert_eq!((p.level, p.tone), (level, tone));
        let a = p.action.as_ref().expect("an action");
        assert_eq!((a.label, a.kind), (label, kind));
    }

    #[test]
    fn nightly_usage_limit_is_a_health_warning_with_run_now() {
        let p = presentation_with(&limit(Some(RESET)), Some(NINE), Some(TWO_TONIGHT));
        expect(&p, Level::Health, Tone::Warn, "Run now", ActionKind::RunNow);
        assert_eq!(
            p.headline,
            "Last night's run stopped at Claude's usage limit"
        );
    }

    #[test]
    fn cuj_1_after_the_reset_says_the_limit_has_reset_and_when_it_runs_again() {
        let p = presentation_with(&limit(Some(RESET)), Some(NINE), Some(TWO_TONIGHT));
        assert_eq!(
            p.sentence,
            "The limit has reset. Cyber runs it again at 02:00 tonight."
        );
        assert_eq!(
            p.action.unwrap().tooltip.as_deref(),
            Some("The limit reset at 05:00.")
        );
    }

    #[test]
    fn cuj_1_before_the_reset_says_when_it_resets_and_warns_in_the_tooltip() {
        let p = presentation_with(&limit(Some(RESET)), Some(THREE), Some(TWO_TONIGHT));
        assert_eq!(
            p.sentence,
            "The limit resets at 05:00. Cyber runs it again at 02:00 tonight."
        );
        assert_eq!(
            p.action.unwrap().tooltip.as_deref(),
            Some("A run before 05:00 may stop the same way.")
        );
    }

    #[test]
    fn cuj_1_a_run_before_the_reset_says_it_may_stop_the_same_way() {
        let now = datetime!(2026-12-10 00:30 UTC);
        let next = datetime!(2026-12-10 02:00 UTC);
        let p = presentation_with(&limit(Some(RESET)), Some(now), Some(next));
        assert_eq!(
            p.sentence,
            "The limit resets at 05:00. Tonight's 02:00 run may stop the same way."
        );
    }

    #[test]
    fn a_weekly_limit_names_its_day() {
        let friday = datetime!(2026-12-11 09:00 UTC);
        let p = presentation_with(&limit(Some(friday)), Some(NINE), None);
        assert_eq!(p.sentence, "The limit resets on Friday at 09:00.");
    }

    #[test]
    fn a_limit_with_no_time_says_it_resets_later() {
        let p = presentation_with(&limit(None), Some(NINE), Some(TWO_TONIGHT));
        assert_eq!(
            p.sentence,
            "The limit resets later. Cyber runs it again at 02:00 tonight."
        );
        assert_eq!(
            p.action.unwrap().tooltip.as_deref(),
            Some("A run may stop the same way.")
        );
    }

    #[test]
    fn a_limit_that_has_reset_with_no_schedule_offers_the_catch_up() {
        let p = presentation_with(&limit(Some(RESET)), Some(NINE), None);
        assert_eq!(p.sentence, "The limit has reset. Run it now to catch up.");
    }

    #[test]
    fn nightly_failed_is_a_health_error_with_run_again() {
        let p = at(ErrorCode::NightlyFailed);
        expect(
            &p,
            Level::Health,
            Tone::Bad,
            "Run again",
            ActionKind::RunAgain,
        );
    }

    #[test]
    fn nightly_late_and_overdue_are_warnings_that_name_which() {
        let late = at(ErrorCode::NightlyLate { overdue: false });
        let overdue = at(ErrorCode::NightlyLate { overdue: true });
        expect(
            &late,
            Level::Health,
            Tone::Warn,
            "Run now",
            ActionKind::RunNow,
        );
        expect(
            &overdue,
            Level::Health,
            Tone::Warn,
            "Run now",
            ActionKind::RunNow,
        );
        assert_eq!(late.headline, "The nightly run is late");
        assert_eq!(overdue.headline, "The nightly run is overdue");
        assert!(late.sentence.contains("26 hours"), "{}", late.sentence);
        assert!(
            overdue.sentence.contains("36 hours"),
            "{}",
            overdue.sentence
        );
        assert_ne!(late.sentence, overdue.sentence);
    }

    #[test]
    fn nightly_missed_is_a_health_error_with_run_now() {
        let p = at(ErrorCode::NightlyMissed);
        expect(&p, Level::Health, Tone::Bad, "Run now", ActionKind::RunNow);
        assert!(p.sentence.contains("50 hours"), "{}", p.sentence);
    }

    #[test]
    fn config_unreadable_is_blocking_with_open_config() {
        let p = at(ErrorCode::ConfigUnreadable);
        expect(
            &p,
            Level::Blocking,
            Tone::Bad,
            "Open config",
            ActionKind::OpenConfig,
        );
    }

    #[test]
    fn index_unreadable_is_blocking_with_show_checks() {
        let p = at(ErrorCode::IndexUnreadable);
        expect(
            &p,
            Level::Blocking,
            Tone::Bad,
            "Show checks",
            ActionKind::ShowChecks,
        );
    }

    #[test]
    fn app_too_old_is_blocking_with_update_the_app_opening_outside() {
        let p = at(ErrorCode::AppTooOld {
            by: Some("1.3.0".to_owned()),
        });
        expect(
            &p,
            Level::Blocking,
            Tone::Bad,
            "Update the app",
            ActionKind::UpdateApp,
        );
        assert!(p.action.unwrap().out);
        assert_eq!(p.headline, "This app is older than your files");
        assert!(p.sentence.contains("Cyber 1.3.0"), "{}", p.sentence);
    }

    #[test]
    fn onboard_too_old_is_an_action_error_with_update_engine_and_never_blocks_the_home() {
        let p = at(ErrorCode::OnboardTooOld {
            version: Some("0.9.0".to_owned()),
        });
        expect(
            &p,
            Level::Action,
            Tone::Warn,
            "Update engine",
            ActionKind::UpdateEngine,
        );
        assert!(!p.action.unwrap().out);
        assert_eq!(p.headline, "Cyber needs an update");
        assert!(p.sentence.contains("0.9.0"), "{}", p.sentence);
        assert!(!ActionKind::UpdateEngine.writes());
        assert!(
            worst(&[err(ErrorCode::OnboardTooOld { version: None })]).is_none(),
            "it never speaks for the status sentence"
        );
    }

    #[test]
    fn coverage_unreadable_is_a_section_error_with_try_again() {
        let p = at(ErrorCode::CoverageUnreadable);
        expect(
            &p,
            Level::Section,
            Tone::Bad,
            "Try again",
            ActionKind::TryAgain,
        );
    }

    #[test]
    fn hooks_missing_is_a_health_error_that_names_the_agents() {
        let p = at(ErrorCode::HooksMissing {
            agents: vec!["Claude Code".to_owned(), "Codex".to_owned()],
        });
        expect(
            &p,
            Level::Health,
            Tone::Bad,
            "Set up hooks",
            ActionKind::SetUpHooks,
        );
        assert_eq!(
            p.sentence,
            "Sessions start without memory. Set up the hook for Claude Code and Codex."
        );
    }

    #[test]
    fn hook_failing_is_a_health_warning_with_check_hooks_and_one_time_is_not_times() {
        let one = at(ErrorCode::HookFailing {
            count: 1,
            hook: "start".to_owned(),
        });
        expect(
            &one,
            Level::Health,
            Tone::Warn,
            "Check hooks",
            ActionKind::CheckHooks,
        );
        assert_eq!(one.headline, "The start hook failed 1 time today");
        let two = at(ErrorCode::HookFailing {
            count: 2,
            hook: "end".to_owned(),
        });
        assert_eq!(two.headline, "The end hook failed 2 times today");
    }

    #[test]
    fn cli_not_found_is_an_action_error_with_install_cyber() {
        let p = at(ErrorCode::CliNotFound);
        expect(
            &p,
            Level::Action,
            Tone::Bad,
            "Install Cyber",
            ActionKind::InstallCyber,
        );
    }

    #[test]
    fn command_failed_is_an_action_error_with_try_again() {
        let p = at(ErrorCode::CommandFailed {
            args: "dream".to_owned(),
            code: Some(2),
        });
        expect(
            &p,
            Level::Action,
            Tone::Bad,
            "Try again",
            ActionKind::TryAgain,
        );
    }

    #[test]
    fn write_failed_is_an_action_error_with_try_again() {
        let p = at(ErrorCode::WriteFailed);
        expect(
            &p,
            Level::Action,
            Tone::Bad,
            "Try again",
            ActionKind::TryAgain,
        );
    }

    #[test]
    fn search_failed_is_a_section_error_with_try_again() {
        let p = at(ErrorCode::SearchFailed);
        expect(
            &p,
            Level::Section,
            Tone::Bad,
            "Try again",
            ActionKind::TryAgain,
        );
    }

    #[test]
    fn the_words_follow_the_copy_rules_and_never_show_the_raw_text() {
        let codes = [
            ErrorCode::NightlyFailed,
            ErrorCode::NightlyLate { overdue: false },
            ErrorCode::NightlyLate { overdue: true },
            ErrorCode::NightlyMissed,
            ErrorCode::ConfigUnreadable,
            ErrorCode::IndexUnreadable,
            ErrorCode::AppTooOld { by: None },
            ErrorCode::OnboardTooOld { version: None },
            ErrorCode::OnboardTooOld {
                version: Some("0.9.0".to_owned()),
            },
            ErrorCode::CoverageUnreadable,
            ErrorCode::HooksMissing { agents: vec![] },
            ErrorCode::HookFailing {
                count: 1,
                hook: "start".to_owned(),
            },
            ErrorCode::CliNotFound,
            ErrorCode::CommandFailed {
                args: "dream".to_owned(),
                code: None,
            },
            ErrorCode::WriteFailed,
            ErrorCode::SearchFailed,
            ErrorCode::NightlyUsageLimit { resets: None },
        ];
        for code in codes {
            let p = presentation_with(&err(code.clone()), Some(NINE), None);
            for words in [&p.headline, &p.sentence] {
                assert!(
                    !words.contains('—') && !words.contains('`'),
                    "{code:?}: {words}"
                );
                assert!(
                    !words.contains('!') && !words.contains("raw text"),
                    "{code:?}"
                );
                assert!(
                    words.chars().next().is_some_and(char::is_uppercase),
                    "{code:?}"
                );
            }
            assert!(!p.headline.is_empty() && !p.sentence.is_empty(), "{code:?}");
        }
    }

    #[test]
    fn a_blocking_code_replaces_the_body_and_names_no_second() {
        let codes = [
            err(ErrorCode::HooksMissing { agents: vec![] }),
            err(ErrorCode::IndexUnreadable),
            err(ErrorCode::ConfigUnreadable),
        ];
        let p = present(&codes, NINE, None).unwrap();
        assert_eq!(p.level, Level::Blocking);
        assert_eq!(p.headline, "Cyber can't read its settings");
        assert!(!p.sentence.contains("also"), "{}", p.sentence);
    }

    #[test]
    fn health_codes_come_in_the_documented_order_and_the_second_is_named() {
        let codes = [
            err(ErrorCode::NightlyLate { overdue: false }),
            err(ErrorCode::HookFailing {
                count: 3,
                hook: "start".to_owned(),
            }),
            err(ErrorCode::NightlyFailed),
            err(ErrorCode::HooksMissing { agents: vec![] }),
        ];
        let p = present(&codes, NINE, None).unwrap();
        assert_eq!(p.headline, "No agent has the Cyber hook");
        assert!(
            p.sentence.ends_with("The last nightly run also failed."),
            "{}",
            p.sentence
        );
        let rest = [codes[0].clone(), codes[1].clone()];
        let p = present(&rest, NINE, None).unwrap();
        assert_eq!(p.headline, "The start hook failed 3 times today");
        assert!(
            p.sentence.ends_with("The nightly run is also late."),
            "{}",
            p.sentence
        );
        let hook_second = [err(ErrorCode::NightlyMissed), codes[1].clone()];
        let p = present(&hook_second, NINE, None).unwrap();
        assert!(
            p.sentence.ends_with("The hook also failed 3 times today."),
            "{}",
            p.sentence
        );
    }

    #[test]
    fn the_codes_that_belong_to_a_press_or_a_section_never_reach_the_status_card() {
        let codes = [err(ErrorCode::WriteFailed), err(ErrorCode::SearchFailed)];
        assert_eq!(present(&codes, NINE, None), None);
    }

    #[test]
    fn present_passes_now_and_the_next_run_to_the_usage_limit_words() {
        let codes = [limit(Some(RESET))];
        let p = present(&codes, NINE, Some(TWO_TONIGHT)).unwrap();
        assert_eq!(
            p.sentence,
            "The limit has reset. Cyber runs it again at 02:00 tonight."
        );
    }

    #[test]
    fn a_dream_error_is_classified_through_core() {
        let at = NINE;
        let e = classify_dream(
            "You've hit your 5-hour limit · resets 5am (Asia/Calcutta)",
            at,
        );
        assert!(matches!(
            e.code,
            ErrorCode::NightlyUsageLimit { resets: Some(_) }
        ));
        let e = classify_dream("You've hit your 5-hour limit.", at);
        assert_eq!(e.code, ErrorCode::NightlyUsageLimit { resets: None });
        let e = classify_dream("error: could not parse the transcript at line 4", at);
        assert_eq!(e.code, ErrorCode::NightlyFailed);
        assert_eq!(e.detail, "error: could not parse the transcript at line 4");
    }
}
