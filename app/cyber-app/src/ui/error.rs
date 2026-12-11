use cyber_core::doctor::LATE_HOURS;
use cyber_core::dream::report::{self, FailureKind};
use rune::{El, IntoPressHandler, col, text};

use super::button::{Button, Tier};
use super::ty;
use crate::tokens::{Tokens, space};

pub use crate::data::Tone;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reset {
    pub hour: u8,
    pub minute: u8,
    pub zone: Option<String>,
}

impl Reset {
    pub fn clock(&self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErrorCode {
    NightlyUsageLimit { resets: Option<Reset> },
    NightlyFailed,
    NightlyLate,
    ConfigUnreadable,
    IndexUnreadable,
    EngineTooOld,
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
    RunChecks,
    UpdateCyber,
    SetUpHooks,
    Repair,
    OpenInstall,
    TryAgain,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub label: &'static str,
    pub kind: ActionKind,
    pub tooltip: Option<String>,
}

impl Action {
    fn of(label: &'static str, kind: ActionKind) -> Action {
        Action {
            label,
            kind,
            tooltip: None,
        }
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
            | ErrorCode::NightlyLate
            | ErrorCode::HooksMissing { .. }
            | ErrorCode::HookFailing { .. } => Level::Health,
            ErrorCode::ConfigUnreadable | ErrorCode::IndexUnreadable | ErrorCode::EngineTooOld => {
                Level::Blocking
            }
            ErrorCode::CliNotFound | ErrorCode::CommandFailed { .. } | ErrorCode::WriteFailed => {
                Level::Action
            }
            ErrorCode::SearchFailed => Level::Section,
        }
    }
}

pub fn presentation(error: &AppError) -> Presentation {
    presentation_with(error, None)
}

pub fn presentation_with(error: &AppError, next_run: Option<&str>) -> Presentation {
    let level = error.code.level();
    let (tone, headline, sentence, action): (Tone, String, String, Option<Action>) =
        match &error.code {
            ErrorCode::NightlyUsageLimit { resets } => {
                let again = match next_run {
                    Some(at) => format!("Cyber runs it again at {at}."),
                    None => "Cyber runs it again on its next schedule.".to_owned(),
                };
                let (sentence, tooltip) = match resets {
                    Some(r) => {
                        let why = format!("The limit resets at {}.", r.clock());
                        (format!("{again} {why}"), Some(why))
                    }
                    None => (again, None),
                };
                let mut run = Action::of("Run now", ActionKind::RunNow);
                run.tooltip = tooltip;
                (
                    Tone::Warn,
                    "Last night's run stopped at Claude's usage limit".to_owned(),
                    sentence,
                    Some(run),
                )
            }
            ErrorCode::NightlyFailed => (
                Tone::Bad,
                "Last night's run failed".to_owned(),
                "Nothing new was learned from the latest sessions. Run it again, and open details if it fails twice.".to_owned(),
                Some(Action::of("Run again", ActionKind::RunAgain)),
            ),
            ErrorCode::NightlyLate => (
                Tone::Warn,
                "The nightly run is late".to_owned(),
                format!("It has not finished in over {LATE_HOURS} hours. Run it now to catch up."),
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
                Some(Action::of("Run checks", ActionKind::RunChecks)),
            ),
            ErrorCode::EngineTooOld => (
                Tone::Bad,
                "Cyber is older than this app".to_owned(),
                "Update it so the app and the command line agree on the files.".to_owned(),
                Some(Action::of("Update Cyber", ActionKind::UpdateCyber)),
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
                format!(
                    "The {hook} hook failed {count} {}",
                    if *count == 1 { "time today" } else { "times today" }
                ),
                "Some sessions started without memory. Repair checks the hooks and fixes what it can.".to_owned(),
                Some(Action::of("Repair", ActionKind::Repair)),
            ),
            ErrorCode::CliNotFound => (
                Tone::Bad,
                "Cyber's command-line tool was not found".to_owned(),
                "Install it, then try again.".to_owned(),
                Some(Action::of("Open install steps", ActionKind::OpenInstall)),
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

fn join_names(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

pub fn classify_dream(message: &str, at: time::OffsetDateTime) -> AppError {
    let offset = cyber_core::usage::local_offset_at(at);
    let failure = report::classify(message, at, offset);
    let code = match failure.kind {
        FailureKind::UsageLimit => ErrorCode::NightlyUsageLimit {
            resets: failure.resets_at.map(|r| {
                let local = r.to_offset(offset);
                Reset {
                    hour: local.hour(),
                    minute: local.minute(),
                    zone: None,
                }
            }),
        },
        FailureKind::Other => ErrorCode::NightlyFailed,
    };
    AppError::new(code, message)
}

pub fn field_error(t: &Tokens, key: &str, sentence: &str) -> El {
    text(sentence.to_owned())
        .key(key.to_owned())
        .role("alert")
        .font(ty::BODY)
        .color(t.text)
        .wrap()
        .w_full()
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
                .fill(t.well)
                .border(1.0, t.edge)
                .child(
                    text(error.detail.clone())
                        .font(ty::MONO)
                        .color(t.muted)
                        .wrap()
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

    fn err(code: ErrorCode) -> AppError {
        AppError::new(code, "raw text")
    }

    fn reset(hour: u8, minute: u8, zone: Option<&str>) -> Reset {
        Reset {
            hour,
            minute,
            zone: zone.map(str::to_owned),
        }
    }

    #[test]
    fn a_usage_limit_is_a_health_warning_with_a_run_now_that_names_the_reset() {
        let e = err(ErrorCode::NightlyUsageLimit {
            resets: Some(reset(5, 0, Some("Asia/Calcutta"))),
        });
        let p = presentation_with(&e, Some("22:00 tonight"));
        assert_eq!(p.level, Level::Health);
        assert_eq!(p.tone, Tone::Warn);
        assert_eq!(
            p.headline,
            "Last night's run stopped at Claude's usage limit"
        );
        assert_eq!(
            p.sentence,
            "Cyber runs it again at 22:00 tonight. The limit resets at 05:00."
        );
        let a = p.action.unwrap();
        assert_eq!((a.label, a.kind), ("Run now", ActionKind::RunNow));
        assert_eq!(a.tooltip.as_deref(), Some("The limit resets at 05:00."));
    }

    #[test]
    fn a_usage_limit_without_a_time_has_no_tooltip() {
        let p = presentation(&err(ErrorCode::NightlyUsageLimit { resets: None }));
        assert_eq!(p.sentence, "Cyber runs it again on its next schedule.");
        assert_eq!(p.action.unwrap().tooltip, None);
    }

    #[test]
    fn every_code_has_a_level_a_tone_words_and_the_right_action() {
        let cases: Vec<(ErrorCode, Level, Tone, &str, ActionKind)> = vec![
            (
                ErrorCode::NightlyFailed,
                Level::Health,
                Tone::Bad,
                "Run again",
                ActionKind::RunAgain,
            ),
            (
                ErrorCode::NightlyLate,
                Level::Health,
                Tone::Warn,
                "Run now",
                ActionKind::RunNow,
            ),
            (
                ErrorCode::ConfigUnreadable,
                Level::Blocking,
                Tone::Bad,
                "Open config",
                ActionKind::OpenConfig,
            ),
            (
                ErrorCode::IndexUnreadable,
                Level::Blocking,
                Tone::Bad,
                "Run checks",
                ActionKind::RunChecks,
            ),
            (
                ErrorCode::EngineTooOld,
                Level::Blocking,
                Tone::Bad,
                "Update Cyber",
                ActionKind::UpdateCyber,
            ),
            (
                ErrorCode::HooksMissing {
                    agents: vec!["Claude Code".to_owned(), "Codex".to_owned()],
                },
                Level::Health,
                Tone::Bad,
                "Set up hooks",
                ActionKind::SetUpHooks,
            ),
            (
                ErrorCode::HookFailing {
                    count: 3,
                    hook: "start".to_owned(),
                },
                Level::Health,
                Tone::Warn,
                "Repair",
                ActionKind::Repair,
            ),
            (
                ErrorCode::CliNotFound,
                Level::Action,
                Tone::Bad,
                "Open install steps",
                ActionKind::OpenInstall,
            ),
            (
                ErrorCode::CommandFailed {
                    args: "dream".to_owned(),
                    code: Some(2),
                },
                Level::Action,
                Tone::Bad,
                "Try again",
                ActionKind::TryAgain,
            ),
            (
                ErrorCode::WriteFailed,
                Level::Action,
                Tone::Bad,
                "Try again",
                ActionKind::TryAgain,
            ),
            (
                ErrorCode::SearchFailed,
                Level::Section,
                Tone::Bad,
                "Try again",
                ActionKind::TryAgain,
            ),
        ];
        for (code, level, tone, label, kind) in cases {
            let p = presentation(&err(code.clone()));
            assert_eq!((p.level, p.tone), (level, tone), "{code:?}");
            assert_eq!(code.level(), level, "{code:?}");
            let a = p.action.unwrap_or_else(|| panic!("{code:?} has an action"));
            assert_eq!((a.label, a.kind), (label, kind), "{code:?}");
            assert!(a.tooltip.is_none(), "{code:?}");
            assert!(!p.headline.is_empty() && !p.sentence.is_empty(), "{code:?}");
        }
    }

    #[test]
    fn the_words_follow_the_copy_rules_and_never_show_the_raw_text() {
        let codes = [
            ErrorCode::NightlyFailed,
            ErrorCode::NightlyLate,
            ErrorCode::ConfigUnreadable,
            ErrorCode::IndexUnreadable,
            ErrorCode::EngineTooOld,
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
            let p = presentation(&err(code.clone()));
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
        }
    }

    #[test]
    fn a_hook_that_failed_once_says_time_not_times() {
        let one = presentation(&err(ErrorCode::HookFailing {
            count: 1,
            hook: "start".to_owned(),
        }));
        assert_eq!(one.headline, "The start hook failed 1 time today");
        let two = presentation(&err(ErrorCode::HookFailing {
            count: 2,
            hook: "end".to_owned(),
        }));
        assert_eq!(two.headline, "The end hook failed 2 times today");
    }

    #[test]
    fn missing_hooks_name_the_agents() {
        let p = presentation(&err(ErrorCode::HooksMissing {
            agents: vec![
                "Claude Code".to_owned(),
                "Codex".to_owned(),
                "Gemini".to_owned(),
            ],
        }));
        assert_eq!(
            p.sentence,
            "Sessions start without memory. Set up the hook for Claude Code, Codex and Gemini."
        );
    }

    fn noon() -> time::OffsetDateTime {
        time::macros::datetime!(2026-12-10 12:00 UTC)
    }

    #[test]
    fn a_dream_error_is_classified_through_core() {
        let e = classify_dream(
            "You've hit your 5-hour limit · resets 5am (Asia/Calcutta)",
            noon(),
        );
        assert_eq!(
            e.code,
            ErrorCode::NightlyUsageLimit {
                resets: Some(reset(5, 0, None))
            }
        );
        assert_eq!(
            e.detail,
            "You've hit your 5-hour limit · resets 5am (Asia/Calcutta)"
        );
        let e = classify_dream("You've hit your 5-hour limit.", noon());
        assert_eq!(e.code, ErrorCode::NightlyUsageLimit { resets: None });
        let e = classify_dream("error: could not parse the transcript at line 4", noon());
        assert_eq!(e.code, ErrorCode::NightlyFailed);
        assert_eq!(e.detail, "error: could not parse the transcript at line 4");
    }

    #[test]
    fn a_reset_reads_as_a_zero_padded_clock() {
        assert_eq!(reset(5, 0, None).clock(), "05:00");
        assert_eq!(reset(23, 5, None).clock(), "23:05");
    }
}
