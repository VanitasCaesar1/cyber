use rune::{
    Align, AnimExt, Color, Curve, Easing, El, LoopSpec, ScrollSpec, TextStyle, Transition, Tx, col,
    el, row, text, text_input,
};

use time::OffsetDateTime;

use crate::State;
use crate::data::{Tone, agent_name};
use crate::loadout_view::edit_access;
use crate::onboard::{self, AgentPlan, Drafted, Quote, Reading, Waiting};
use crate::settings_view::input_box;
use crate::shell::TOP_BAR;
use crate::tokens::{CLEAR, Tokens, motion, space};
use crate::ui::button::{Button, Dismiss, Tier, screen_primary};
use crate::ui::icons::{self, Icon};
use crate::ui::state::{self, BlockSize, EmptyKind, Preview};
use crate::ui::{console, ty};
use crate::welcome::{
    CAPSULE, Check, HelloTab, HookRow, How, KeepState, Moving, PlanState, Probe, ReadState, Rest,
    Step, Verdict, Welcome, counting_sentence, first_line,
};
use crate::welcome_badge::{self as badge, Engine};
use crate::welcome_look as look;
use crate::welcome_name::STILL;

fn btn<'a>(
    t: &'a Tokens,
    key: impl Into<String>,
    label: impl Into<console::Label>,
    tier: Tier,
) -> Button<'a> {
    Button::new(t, key, label, tier).console()
}

const CLOCK_SENTENCE: &str = crate::settings_edit::CLOCK_SENTENCE;

const QUOTE_FADE_IN: Easing = Easing::EASE_OUT;
const QUOTE_FADE_OUT: Easing = Easing::EASE_IN;

pub fn screen(t: &Tokens, s: &State, leading: f32, window_w: f32, reduced: bool) -> El {
    let page = col().key("welcome").w_full().h_full().fill(t.canvas);
    let Some(w) = s.welcome_shown() else {
        return page.child(top_bar(t, None, leading, window_w >= space::WELCOME_WIDE));
    };
    let grid = Grid::of(window_w, w.step);
    page.child(look::grid(t, w.step.hero()))
        .child(top_bar(t, Some(w), leading, grid.wide))
        .children(
            s.person
                .notice()
                .map(|why| state::notice(t, "chrome/agent-notice", Tone::Warn, &why, None)),
        )
        .child(
            row()
                .key("welcome/frame")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .px(grid.side)
                .pt(if w.step.hero() {
                    look::HERO_TOP_PAD
                } else {
                    look::TOP_PAD
                })
                .pb(space::XL)
                .gap(look::GUTTER)
                .child(words_column(t, w, &grid, reduced))
                .child(evidence(t, s, w, reduced)),
        )
        .children(rest_line(t, w, grid.side))
        .child(foot(t, w, &words(w), grid.side, reduced))
}

#[derive(Clone, Copy, Debug)]
struct Grid {
    wide: bool,
    side: f32,
    words: f32,
    small: bool,
}

impl Grid {
    fn of(window_w: f32, step: Step) -> Grid {
        let wide = window_w >= space::WELCOME_WIDE;
        let margin = if wide {
            look::MARGIN
        } else {
            look::MARGIN_NARROW
        };
        let inner = (window_w - 2.0 * margin).clamp(0.0, look::STAGE_W);
        let k = inner / look::STAGE_W;
        let words = if step.hero() {
            look::HERO_WORDS_W * k
        } else {
            look::WORDS_W * k
        };
        Grid {
            wide,
            side: (window_w - inner) / 2.0,
            words,
            small: k < 1.0,
        }
    }
}

fn brand(t: &Tokens, w: Option<&Welcome>, wide: bool) -> El {
    row()
        .key("welcome/brand")
        .gap(space::M)
        .center_y()
        .child(look::mark(t.text))
        .child(
            row()
                .gap(space::COZY)
                .center_y()
                .child(
                    text("CYBER".to_owned())
                        .font(look::BRAND)
                        .color(t.text)
                        .a11y_hidden(),
                )
                .children(wide.then(|| versions(t, &Engine::of(w)))),
        )
}

fn versions(t: &Tokens, engine: &Engine) -> El {
    let value = |key: &'static str, shown: String, ink: Color, holds: bool| {
        row()
            .key(key)
            .min_w(if holds { look::VERSION_VALUE_W } else { 0.0 })
            .child(
                text(shown)
                    .font(look::VERSION)
                    .color(ink)
                    .nowrap()
                    .a11y_hidden(),
            )
    };
    let part = |key: &'static str, name: &'static str, value: El| {
        row()
            .key(key)
            .px(look::VERSION_PX)
            .py(look::VERSION_PY)
            .gap(look::VERSION_GAP)
            .center_y()
            .child(
                text(name.to_owned())
                    .font(look::VERSION)
                    .color(t.muted)
                    .a11y_hidden(),
            )
            .child(value)
    };
    let engine_ink = match engine {
        Engine::Checking => t.faint,
        other => other
            .tone()
            .map_or(t.text, |tone| state::tone_color(t, tone)),
    };
    row()
        .key("welcome/version")
        .role("group")
        .label(badge::label(engine))
        .center_y()
        .border(space::HAIRLINE, t.edge)
        .child(part(
            "welcome/version/app",
            "APP",
            value(
                "welcome/version/app/value",
                badge::APP.to_owned(),
                t.text,
                true,
            ),
        ))
        .child(
            part(
                "welcome/version/engine",
                "ENGINE",
                value(
                    "welcome/version/engine/value",
                    engine.value(),
                    engine_ink,
                    !matches!(
                        engine,
                        Engine::Missing | Engine::Unknown | Engine::Old(None)
                    ),
                ),
            )
            .border_sides([0.0, 0.0, 0.0, space::HAIRLINE], t.edge),
        )
}

fn top_bar(t: &Tokens, w: Option<&Welcome>, leading: f32, wide: bool) -> El {
    row()
        .key("welcome/top-bar")
        .w_full()
        .h(TOP_BAR)
        .center_y()
        .fill(t.canvas)
        .border_sides([0.0, 0.0, space::HAIRLINE, 0.0], t.edge)
        .window_drag()
        .child(
            row()
                .grow(1.0)
                .center_y()
                .child(el().w(leading))
                .child(brand(t, w, wide)),
        )
        .children(w.filter(|w| !w.step.hero()).map(|w| step_bar(t, w)))
        .child(el().grow(1.0))
}

fn step_bar(t: &Tokens, w: &Welcome) -> El {
    let at = w.step.capsule();
    let mut list = row()
        .key("welcome/capsule")
        .role("list")
        .label("Setup steps")
        .h(TOP_BAR);
    for (i, name) in CAPSULE.iter().enumerate() {
        let current = at == Some(i);
        let done = at.is_some_and(|a| i < a);
        let mut item = row()
            .key(format!("welcome/step/{}", name.to_lowercase()))
            .role("listitem")
            .label(if done {
                format!("{name}, done")
            } else {
                (*name).to_owned()
            })
            .a11y_selected(current)
            .h(TOP_BAR)
            .px(look::STEP_PAD)
            .gap(look::STEP_GAP)
            .center_y();
        if current || done {
            item = item.child(look::underline(
                if current { t.text } else { t.edge_strong },
                look::STEP_PAD,
            ));
        }
        let (ink, number) = if current {
            (t.text, t.muted)
        } else if done {
            (t.faint, state::tone_color(t, Tone::Ok))
        } else {
            (t.ahead, t.ahead_num)
        };
        list = list.child(
            item.child(
                text(format!("{:02}", i + 1))
                    .font(look::STEP)
                    .color(number)
                    .a11y_hidden(),
            )
            .child(
                text(look::caps(name))
                    .font(look::STEP)
                    .color(ink)
                    .a11y_hidden(),
            ),
        );
    }
    list
}

struct Words {
    headline: String,
    sentence: String,
    primary: &'static str,
    leave: Option<&'static str>,
    because: Option<String>,
}

const HELLO_LEDE: &str = "Cyber reads the sessions your coding agents leave on this Mac and turns what you keep correcting into rules. A second model checks each one, and every new session starts with the rules you keep. Nothing leaves this Mac until you press Start drafting.";
const HELLO_BOLD: [&str; 2] = [
    "what you keep correcting",
    "every new session starts with the rules you keep",
];

fn hello_spans(t: &Tokens) -> Vec<rune::Span> {
    HELLO_BOLD
        .iter()
        .filter_map(|phrase| {
            HELLO_LEDE.find(phrase).map(|at| {
                rune::Span::new(at, at + phrase.len())
                    .weight(500.0)
                    .color(t.text)
            })
        })
        .collect()
}

fn earlier_words(w: &Welcome) -> Words {
    let (headline, leave) = match w.step {
        Step::Detect => ("Read earlier.", Some("Skip setup")),
        Step::Index => ("Read earlier.", Some("Skip drafting")),
        _ => ("Drafted earlier.", None),
    };
    Words {
        headline: headline.to_owned(),
        sentence: "You finished this before closing Cyber. What it found is kept.".to_owned(),
        primary: "Continue",
        leave,
        because: None,
    }
}

fn plural_sessions(n: u64) -> String {
    onboard::plural(n, "session", "sessions")
}

fn agents_done_words(w: &Welcome) -> Words {
    let d = w.detected();
    let agents = d.map_or(0, |d| d.agents_ticked(&w.ticks)) as u64;
    Words {
        headline: format!("Read {}.", onboard::plural(agents, "agent", "agents")),
        sentence: "Leave one out and Cyber stops reading it. What it read stays in the index."
            .to_owned(),
        primary: "Continue",
        leave: Some("Skip setup"),
        because: None,
    }
}

fn keep_done_words(w: &Welcome) -> Words {
    let k = &w.keep;
    let left = k.waiting.as_ref().map_or(0, Vec::len);
    let mut sentence = format!(
        "{} kept, {} dismissed. Undo a kept rule or restore a dismissed one.",
        k.kept, k.dismissed
    );
    if left > 0 {
        sentence.push_str(&format!(" {left} still waiting."));
    }
    Words {
        headline: "Rules decided.".to_owned(),
        sentence,
        primary: "Review hooks",
        leave: None,
        because: None,
    }
}

fn words(w: &Welcome) -> Words {
    if w.earlier() {
        return earlier_words(w);
    }
    if w.agents_done() {
        return agents_done_words(w);
    }
    if w.keep_done() {
        return keep_done_words(w);
    }
    match w.step {
        Step::Hello => Words {
            headline: "Correct an agent once.".to_owned(),
            sentence: HELLO_LEDE.to_owned(),
            primary: "Set up Cyber",
            leave: Some("Skip setup"),
            because: None,
        },
        Step::Done => Words {
            headline: "You\u{2019}re set.".to_owned(),
            sentence: String::new(),
            primary: "Open Cyber",
            leave: None,
            because: None,
        },
        Step::Install => install_words(w),
        Step::Detect => detect_words(w),
        Step::Index => index_words(w),
        Step::Draft => draft_words(w),
        Step::Keep => keep_words(w),
        Step::Deliver => deliver_words(w),
        Step::Schedule => schedule_words(w),
    }
}

fn install_words(w: &Welcome) -> Words {
    let mut words = install_check_words(w);
    if w.moved {
        words.headline = "Move Cyber to Applications.".to_owned();
        words.sentence =
            "Cyber is running from Downloads. Drag it to Applications, then open it from there."
                .to_owned();
        words.because = Some("Move Cyber to Applications first.".to_owned());
    }
    words
}

fn install_check_words(w: &Welcome) -> Words {
    match &w.check {
        Check::TooOld => Words {
            headline: "Cyber needs an update.".to_owned(),
            sentence: if w.offers_install() {
                "The cyber on this Mac is older than this app can use. Update engine replaces it with the one this app carries.".to_owned()
            } else if w.brewed() {
                "The cyber from Homebrew is older than this app can use, and Homebrew keeps its files. Run the line shown, then press Check again.".to_owned()
            } else {
                "The cyber on this Mac is older than this app can use. Run the update line shown, then press Check again.".to_owned()
            },
            primary: "Update engine",
            leave: Some("Skip setup"),
            because: None,
        },
        Check::Broken(why) => Words {
            headline: "Cyber didn't start.".to_owned(),
            sentence: match first_line(why) {
                line if line.is_empty() => "It stopped before it answered.".to_owned(),
                line => line,
            },
            primary: "Try again",
            leave: Some("Skip setup"),
            because: None,
        },
        Check::Fine if w.offers_install() => Words {
            headline: "Add Cyber to your terminal.".to_owned(),
            sentence: "It goes in one folder, and your shell finds it there.".to_owned(),
            primary: "Add to terminal",
            leave: Some("Skip setup"),
            because: None,
        },
        Check::Fine => Words {
            headline: if w.engine.is_some() {
                "Cyber is installed.".to_owned()
            } else {
                "Cyber isn't installed.".to_owned()
            },
            sentence: if w.engine.is_some() {
                "Welcome runs the copy shown here.".to_owned()
            } else {
                "Install the cyber command, then open Welcome again.".to_owned()
            },
            primary: "Find agents",
            leave: Some("Skip setup"),
            because: w
                .engine
                .is_none()
                .then(|| "Cyber isn't installed where the app looks.".to_owned()),
        },
    }
}

fn draft_pending_words(w: &Welcome) -> Words {
    let because = match &w.estimate {
        None => Some("Cyber is working out the calls.".to_owned()),
        Some(e) if !e.model_found => Some("Add a model to draft rules.".to_owned()),
        Some(e) if e.calls == 0 => Some("There is nothing to draft from.".to_owned()),
        Some(_) => None,
    };
    Words {
        headline: "Draft with a model.".to_owned(),
        sentence: "Cyber sends only the turns around each correction, with keys and personal data taken out.".to_owned(),
        primary: "Start drafting",
        leave: Some("Skip drafting"),
        because,
    }
}

fn draft_words(w: &Welcome) -> Words {
    if w.draft_pending() {
        return draft_pending_words(w);
    }
    let d = &w.drafting;
    let about = match &w.estimate {
        Some(e) => format!(
            "About {} to {}, one at a time.",
            onboard::plural(e.calls as u64, "call", "calls"),
            e.command
        ),
        None => "Drafting from your repeated corrections.".to_owned(),
    };
    let mut out = Words {
        headline: "Drafting rules.".to_owned(),
        sentence: about,
        primary: "Review drafts",
        leave: Some("Stop drafting"),
        because: Some("Cyber is still drafting.".to_owned()),
    };
    if let Some(why) = &d.failed {
        out.headline = "Drafting stopped.".to_owned();
        out.sentence = first_line(why);
        out.because = Some("Try again first.".to_owned());
        return out;
    }
    if let Some(end) = &d.end {
        out.headline = "Rules drafted.".to_owned();
        out.sentence = if end.stopped {
            "Stopped. Cyber kept the drafts it had confirmed.".to_owned()
        } else if end.confirmed == 0 {
            "No draft passed review.".to_owned()
        } else {
            format!(
                "{} of {} passed review.",
                end.confirmed,
                end.confirmed + end.rejected
            )
        };
        out.because = None;
    }
    out
}

fn keep_words(w: &Welcome) -> Words {
    let k = &w.keep;
    let mut out = Words {
        headline: "Keep these rules?".to_owned(),
        sentence: "Cyber won't ask about a dismissed draft again.".to_owned(),
        primary: "Review hooks",
        leave: None,
        because: None,
    };
    if k.failed.is_some() {
        out.sentence = "Cyber couldn't list the drafts.".to_owned();
        out.because = Some("Try again first.".to_owned());
        return out;
    }
    let Some(waiting) = &k.waiting else {
        out.because = Some("Cyber is listing the drafts.".to_owned());
        return out;
    };
    if waiting.is_empty() {
        let decided = k.kept + k.dismissed;
        if decided > 0 {
            out.headline = "All decided.".to_owned();
            out.sentence = format!("{} kept, {} dismissed.", k.kept, k.dismissed);
        } else if w.drafting.end.as_ref().is_some_and(|e| e.rejected > 0) {
            out.headline = "Every draft was rejected.".to_owned();
            out.sentence = "The reviewer found none worth keeping.".to_owned();
        } else {
            out.headline = "No drafts to keep.".to_owned();
            out.sentence = "Only drafts that pass review reach this step. Any you left for later wait in Needs you.".to_owned();
        }
    }
    if k.deciding.is_some() {
        out.because = Some("Cyber is saving your choice.".to_owned());
    }
    if let Some(rest) = &k.rest {
        out.because = Some(
            match rest.phase {
                Rest::Asking => "Keep or cancel the list first.",
                Rest::Keeping => "Cyber is keeping the rules.",
                Rest::Stopped(_) => "Try again or cancel first.",
            }
            .to_owned(),
        );
    }
    out
}

fn deliver_words(w: &Welcome) -> Words {
    let mut out = Words {
        headline: "Start with one agent?".to_owned(),
        sentence:
            "Hooks add the start block to each new session. Cyber writes only the files listed."
                .to_owned(),
        primary: "Install hooks",
        leave: Some("Skip hooks"),
        because: None,
    };
    if let Some(d) = &w.delivered {
        out.headline = if d.chosen.is_empty() {
            "No hooks installed.".to_owned()
        } else {
            "Hooks installed.".to_owned()
        };
        out.sentence = if d.removed.is_empty() {
            format!(
                "Cyber wrote {}.",
                if d.written.is_empty() {
                    "no files".to_owned()
                } else {
                    onboard::plural(d.written.len() as u64, "file", "files")
                }
            )
        } else {
            format!(
                "Cyber took its hooks out of {} in folders you left out.",
                onboard::plural(d.removed.len() as u64, "file", "files")
            )
        };
        out.primary = "Set a schedule";
        out.leave = None;
        return out;
    }
    match &w.plan {
        PlanState::Idle | PlanState::Loading => {
            out.because = Some("Cyber is working out the files.".to_owned());
        }
        PlanState::Failed(_) => {
            out.sentence = "Cyber couldn't work out the files.".to_owned();
            out.because = Some("Try again first.".to_owned());
        }
        PlanState::Ready(agents) if agents.is_empty() => {
            out.headline = "No agent to hook.".to_owned();
            out.sentence = "Cyber found no agent it can add hooks to.".to_owned();
            out.because = Some("There is no agent to install in.".to_owned());
        }
        PlanState::Ready(agents) => {
            if agents.len() == 1 {
                out.headline = format!("Hook {}?", agents[0].name);
            }
            if !w.agent_ticks.iter().any(|t| *t) {
                out.because = Some("Tick one agent.".to_owned());
            } else if w.delivering {
                out.because = Some("Cyber is writing the files.".to_owned());
            }
        }
    }
    out
}

fn schedule_words(w: &Welcome) -> Words {
    let valid = w.night_valid();
    Words {
        headline: if w.scheduled.is_some() {
            "Nightly run is on.".to_owned()
        } else {
            "Learn while you sleep.".to_owned()
        },
        sentence: if let Some(at) = &w.scheduled {
            format!("Set for {at}, while this Mac is awake.")
        } else if valid {
            "Each night Cyber reads the day\u{2019}s sessions and drafts what\u{2019}s new. They wait in Needs you.".to_owned()
        } else {
            CLOCK_SENTENCE.to_owned()
        },
        primary: "Run nightly",
        leave: Some("Skip nightly"),
        because: if !valid {
            Some(CLOCK_SENTENCE.to_owned())
        } else if w.scheduling.is_some() {
            Some("Cyber is setting the schedule.".to_owned())
        } else {
            None
        },
    }
}

fn detect_words(w: &Welcome) -> Words {
    let mut out = Words {
        headline: "Which agents to read?".to_owned(),
        sentence: "Looking for agents on this Mac.".to_owned(),
        primary: "Read sessions",
        leave: Some("Skip setup"),
        because: Some("Cyber is still looking.".to_owned()),
    };
    match &w.detect {
        Probe::Idle | Probe::Pending(_) => {}
        Probe::Failed(_) => {
            out.sentence = "Cyber couldn't look for agents.".to_owned();
            out.because = Some("Look again first.".to_owned());
        }
        Probe::Ready(d) if d.agents.is_empty() => {
            out.headline = "No agents found.".to_owned();
            out.sentence = format!(
                "Cyber looked in {}.",
                onboard::plural(d.looked_in.len() as u64, "folder", "folders")
            );
            out.because = Some("There is nothing to read.".to_owned());
        }
        Probe::Ready(d) => {
            out.headline = format!(
                "Found {}.",
                onboard::plural(d.folders().len() as u64, "agent", "agents")
            );
            if w.ticks.iter().any(|t| *t) {
                out.sentence = "Cyber only reads them. Press an agent to leave it out.".to_owned();
                out.because = match &w.read {
                    ReadState::Running => None,
                    ReadState::Failed(_) => Some("The read stopped. Look again.".to_owned()),
                    ReadState::Idle => Some("Cyber is still getting ready.".to_owned()),
                };
            } else {
                out.sentence = "Tick one agent to read.".to_owned();
                out.because = Some("Tick one agent to read.".to_owned());
            }
        }
    }
    out
}

fn index_words(w: &Welcome) -> Words {
    let r = &w.reading;
    let mut out = Words {
        headline: "Counting your corrections.".to_owned(),
        sentence: counting_sentence(r),
        primary: "Draft",
        leave: Some("Skip drafting"),
        because: Some("Cyber is still reading.".to_owned()),
    };
    match &w.detect {
        Probe::Failed(_) => {
            out.headline = "Agents didn't load.".to_owned();
            out.sentence = "Cyber couldn't look for agents.".to_owned();
            out.because = Some("Look again first.".to_owned());
            return out;
        }
        Probe::Ready(d) if d.agents.is_empty() => {
            out.headline = "No agents found.".to_owned();
            out.sentence = format!(
                "Cyber looked in {}.",
                onboard::plural(d.looked_in.len() as u64, "folder", "folders")
            );
            out.because = Some("There is nothing to read.".to_owned());
            return out;
        }
        _ => {}
    }
    if let Some(why) = &r.failed {
        out.headline = "The read stopped.".to_owned();
        out.sentence = first_line(why);
        out.because = Some("The read stopped.".to_owned());
        return out;
    }
    let Some(ranked) = r.ranked() else {
        return out;
    };
    if ranked.top.is_empty() {
        out.headline = "No repeated corrections.".to_owned();
        out.sentence = "Cyber found nothing you corrected twice in 30 days.".to_owned();
        out.because = Some("There is nothing to draft from.".to_owned());
        return out;
    }
    out.headline = "Your repeated corrections.".to_owned();
    let n = ranked.top.len();
    let most = match n {
        1 => "The one you repeated most:".to_owned(),
        3 => "The three you repeated most:".to_owned(),
        n => format!("The {n} you repeated most:"),
    };
    out.sentence = format!(
        "You corrected your agents {} in 30 days. {most}",
        onboard::plural(ranked.corrections, "time", "times")
    );
    out.because = if !r.ended {
        Some("Cyber is still reading older sessions.".to_owned())
    } else {
        match &w.estimate {
            Some(e) if !e.model_found => Some("Add a model to draft rules.".to_owned()),
            Some(e) if e.calls == 0 => Some("There is nothing to draft from.".to_owned()),
            Some(_) => None,
            None => Some("Cyber is working out the calls.".to_owned()),
        }
    };
    out
}

fn consent(w: &Welcome) -> Option<String> {
    let at_read = w.step == Step::Index && w.reading.ended;
    if !at_read && !w.draft_pending() {
        return None;
    }
    let e = w.estimate.as_ref()?;
    if !e.model_found {
        return Some(format!(
            "Cyber looks for {} on this Mac and found none.",
            onboard::list(&e.looked_for)
        ));
    }
    if at_read {
        return None;
    }
    (e.calls > 0).then(|| {
        format!(
            "Cyber drafts rules with {}: about {}. The redacted turns go to your model provider and nowhere else. Drafts can be wrong, and redaction is pattern matching.",
            e.command,
            onboard::plural(e.calls as u64, "call", "calls")
        )
    })
}

fn tween(secs: f32, easing: Easing) -> Curve {
    Curve::tween(secs, easing)
}

fn slide(w: &Welcome, key: String, body: El, reduced: bool) -> El {
    let shift = motion::STEP.shift;
    let dir = |m: &Moving| if m.back { -1.0 } else { 1.0 };
    let enter = Transition::offset(w.moving.as_ref().map_or(0.0, |m| shift * dir(m)), 0.0)
        .combined(Transition::opacity());
    let base = body.key(key);
    if reduced {
        return base.transition(Transition::none());
    }
    let base = base
        .transition(Transition::asymmetric(enter, Transition::none()))
        .transition_motion(
            tween(motion::STEP.enter, Easing::EASE_OUT),
            tween(motion::STEP.exit, Easing::EASE_IN),
        );
    match w.moving.as_ref().filter(|m| m.leaving()) {
        Some(m) => base
            .offset(-shift * dir(m), 0.0)
            .offset_motion(tween(motion::STEP.exit, Easing::EASE_IN))
            .opacity(0.0)
            .opacity_motion(tween(motion::STEP.exit, Easing::EASE_IN)),
        None => base,
    }
}

fn arriving(w: &Welcome, index: usize, reduced: bool, e: El) -> El {
    if w.step != Step::Hello {
        return e;
    }
    let (opacity, blur) = match w.frozen {
        Some(p) => (p, motion::ARRIVE.blur * (1.0 - p)),
        None if w.arrived || reduced => (1.0, 0.0),
        None => (0.0, motion::ARRIVE.blur),
    };
    let curve =
        tween(motion::ARRIVE.enter, Easing::EASE_OUT).delay(index as f32 * motion::ARRIVE.gap);
    e.opacity(opacity)
        .opacity_motion(curve)
        .blur(blur)
        .blur_motion(curve)
}

struct Fact {
    label: &'static str,
    value: String,
    code: bool,
}

fn said(label: &'static str, value: impl Into<String>) -> Fact {
    Fact {
        label,
        value: value.into(),
        code: false,
    }
}

fn typed(label: &'static str, value: impl Into<String>) -> Fact {
    Fact {
        label,
        value: value.into(),
        code: true,
    }
}

fn read_facts(w: &Welcome) -> Vec<Fact> {
    match w.detected() {
        Some(d) => vec![
            said("Sessions", onboard::number(d.sessions(&w.ticks))),
            said("Agents", onboard::number(d.agents_ticked(&w.ticks) as u64)),
            said("Leaves this Mac", "Nothing"),
        ],
        None => vec![
            said("Reads", "Sessions of the agents you ticked"),
            said("Writes", "The index"),
        ],
    }
}

fn draft_facts(w: &Welcome) -> Vec<Fact> {
    match &w.estimate {
        Some(e) if e.model_found && e.calls > 0 => {
            let mut rows = vec![
                typed("Model", e.command.clone()),
                said("Calls", format!("About {}", e.calls)),
            ];
            if !e.commands.review.is_empty() {
                rows.push(said("Checked by", "A second call"));
            }
            rows
        }
        _ => vec![
            said("Sends", "Redacted turns to the draft and review commands"),
            said("Writes", "Drafts that wait for you"),
            said("Undo", "Stop drafting"),
        ],
    }
}

fn facts_of(w: &Welcome) -> Vec<Fact> {
    match w.step {
        Step::Hello | Step::Keep | Step::Done => Vec::new(),
        Step::Install => vec![
            typed("Writes", "~/.local/bin/cyber"),
            said("Undo", "Delete that file"),
        ],
        Step::Detect => vec![
            said("Reads", "Session folders"),
            said("Writes", "A scratch index, deleted unless you press Read"),
            said("Undo", "Untick"),
        ],
        Step::Index => read_facts(w),
        Step::Draft => draft_facts(w),
        Step::Deliver => vec![
            said("Writes", "The files listed"),
            typed("Undo", "cyber hooks uninstall --agent NAME"),
        ],
        Step::Schedule => vec![
            said("Writes", "A launchd job"),
            said("Needs", "This Mac awake"),
            said("Change later", "Settings \u{203a} Schedule"),
        ],
    }
}

fn facts_for(w: &Welcome) -> Vec<Fact> {
    if w.earlier() {
        return Vec::new();
    }
    if w.agents_done() {
        return vec![
            said("Reads", "Session folders"),
            said("Writes", "The index"),
            said("Undo", "Leave out from now on"),
        ];
    }
    if w.keep_done() {
        return vec![
            said("Writes", "The rules you keep"),
            said("Undo", "Undo or Restore, per rule"),
        ];
    }
    if w.nightly_done() {
        return vec![
            said("Writes", "A launchd job"),
            said("Needs", "This Mac awake then"),
            said("Undo", "Remove schedule"),
        ];
    }
    facts_of(w)
}

fn facts_table(t: &Tokens, w: &Welcome) -> Option<El> {
    let rows = facts_for(w);
    if rows.is_empty() || (w.step == Step::Install && !w.offers_install()) {
        return None;
    }
    let mut out = col()
        .key("welcome/facts")
        .role("group")
        .label("What this step does")
        .w_full()
        .mt(look::FACTS_EXTRA)
        .border_sides([space::HAIRLINE, 0.0, 0.0, 0.0], t.edge);
    for f in rows {
        let key = format!("welcome/facts/{}", f.label.to_lowercase().replace(' ', "-"));
        let label = format!("{}, {}", f.label, f.value);
        let value = text(f.value)
            .font(if f.code { look::FACT_CODE } else { look::FACT })
            .color(t.text)
            .wrap()
            .align(Align::End)
            .grow(1.0)
            .min_w(0.0)
            .a11y_hidden();
        out = out.child(
            row()
                .key(key)
                .role("group")
                .label(label)
                .w_full()
                .py(look::FACT_PY)
                .gap(space::L)
                .center_y()
                .border_sides([0.0, 0.0, space::HAIRLINE, 0.0], t.edge)
                .child(look::fact_label(t, f.label))
                .child(value),
        );
    }
    Some(out)
}

fn second_line(w: &Welcome) -> Option<String> {
    if w.earlier() || w.keep_done() {
        return None;
    }
    if w.agents_done() {
        return w
            .detected()
            .map(|d| format!("{}.", plural_sessions(d.sessions(&w.ticks))));
    }
    match w.step {
        Step::Hello => Some(STILL.to_owned()),
        Step::Done => Some("Correct once, from now on.".to_owned()),
        Step::Install => {
            if w.moved {
                return None;
            }
            let version = onboard::bare_version;
            match &w.check {
                Check::Broken(_) => None,
                Check::TooOld => w
                    .engine
                    .as_ref()
                    .and_then(|e| e.version.as_deref())
                    .map(|v| format!("Found version {}.", version(v))),
                Check::Fine if w.offers_install() => w
                    .bundled_version
                    .as_deref()
                    .map(|v| format!("Version {}.", version(v))),
                Check::Fine => w
                    .engine
                    .as_ref()
                    .and_then(|e| e.version.as_deref())
                    .map(|v| format!("Version {}.", version(v))),
            }
        }
        Step::Detect => match &w.detect {
            Probe::Ready(d) if !d.agents.is_empty() && w.ticks.iter().any(|t| *t) => Some(format!(
                "{} to read.",
                onboard::plural(d.sessions(&w.ticks), "session", "sessions")
            )),
            _ => None,
        },
        Step::Index => {
            let r = &w.reading;
            if r.failed.is_some() || !matches!(&w.detect, Probe::Ready(d) if !d.agents.is_empty()) {
                return None;
            }
            match r.ranked() {
                Some(ranked) if ranked.top.is_empty() => None,
                Some(ranked) => Some(format!(
                    "{} in 30 days.",
                    onboard::plural(ranked.corrections, "correction", "corrections")
                )),
                None if r.corrections > 0 => Some(format!(
                    "{} so far.",
                    onboard::plural(r.corrections, "correction", "corrections")
                )),
                None => None,
            }
        }
        Step::Draft if w.draft_pending() => Some("See what\u{2019}s sent first.".to_owned()),
        Step::Draft => {
            let d = &w.drafting;
            if d.failed.is_some() || d.ended() || d.drafts.is_empty() {
                None
            } else {
                Some(format!("{} drafted so far.", d.drafts.len()))
            }
        }
        Step::Keep => {
            let k = &w.keep;
            match &k.waiting {
                _ if k.failed.is_some() => None,
                Some(waiting) if waiting.is_empty() => None,
                _ => Some("You decide each one.".to_owned()),
            }
        }
        Step::Deliver => {
            if w.delivered.is_some() {
                return None;
            }
            match &w.plan {
                PlanState::Ready(agents) => {
                    let ticked: Vec<&AgentPlan> = agents
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| w.agent_ticks.get(*i).copied().unwrap_or(false))
                        .map(|(_, a)| a)
                        .collect();
                    if ticked.is_empty() {
                        return None;
                    }
                    let entries: usize = ticked.iter().map(|a| a.entries()).sum();
                    let files: usize = ticked
                        .iter()
                        .flat_map(|a| a.files.iter())
                        .filter(|f| f.change != "unchanged")
                        .count();
                    Some(if entries > 0 {
                        entries_line(entries)
                    } else if files > 0 {
                        format!("{} change.", onboard::plural(files as u64, "file", "files"))
                    } else {
                        "Nothing changes.".to_owned()
                    })
                }
                _ => None,
            }
        }
        Step::Schedule => w.night_valid().then(|| "New rules by morning.".to_owned()),
    }
}

fn entries_line(n: usize) -> String {
    const WORDS: [&str; 9] = [
        "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine",
    ];
    let count = WORDS
        .get(n.wrapping_sub(1))
        .map_or_else(|| onboard::number(n as u64), |w| (*w).to_owned());
    if n == 1 {
        format!("{count} entry changes.")
    } else {
        format!("{count} entries change.")
    }
}

fn headline(t: &Tokens, w: &Welcome, first: &str, grid: &Grid, reduced: bool) -> El {
    let style = match (w.step.hero(), grid.small) {
        (true, false) => look::H1,
        (true, true) => look::H1_SMALL,
        (false, false) => look::H2,
        (false, true) => look::H2_SMALL,
    };
    let mut lines = col()
        .key("welcome/headline")
        .role("heading")
        .level(1)
        .label(first.to_owned())
        .w_full()
        .child(
            text(first.to_owned())
                .font(style)
                .color(t.text)
                .wrap()
                .a11y_hidden(),
        );
    if w.step == Step::Hello && !reduced {
        lines = lines.child(typed_name(t, w, style));
    } else if let Some(line) = second_line(w) {
        lines = lines.child(
            text(line)
                .key("welcome/headline/then")
                .font(style)
                .color(t.muted)
                .wrap(),
        );
    }
    arriving(w, 0, reduced, lines)
}

fn typed_name(t: &Tokens, w: &Welcome, style: TextStyle) -> El {
    let caret = el()
        .key("welcome/headline/caret")
        .w(space::CARET_W)
        .h(style.size * ty::CARET_HEIGHT)
        .fill(if w.name.typing() { t.text } else { CLEAR })
        .a11y_hidden();
    col()
        .key("welcome/headline/then")
        .role("group")
        .label(STILL.to_owned())
        .w_full()
        .child(
            row()
                .key("welcome/headline/name")
                .h(style.line_height)
                .gap(space::CARET_GAP)
                .center_y()
                .child(
                    text(w.name.shown().to_owned())
                        .font(style)
                        .color(t.muted)
                        .nowrap()
                        .a11y_hidden(),
                )
                .child(caret),
        )
        .child(
            text("remembers.".to_owned())
                .font(style)
                .color(t.muted)
                .nowrap()
                .a11y_hidden(),
        )
}

fn words_column(t: &Tokens, w: &Welcome, grid: &Grid, reduced: bool) -> El {
    let width = grid.words;
    let words = words(w);
    let sentence = words.sentence.clone();
    let hello = w.step == Step::Hello;
    let mut body = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(space::L)
        .children(hello.then(|| {
            arriving(
                w,
                0,
                reduced,
                text(look::caps("Setup \u{b7} about three minutes"))
                    .key("welcome/eyebrow")
                    .font(look::LABEL)
                    .color(t.muted)
                    .nowrap(),
            )
        }))
        .children((w.step == Step::Done).then(|| {
            arriving(
                w,
                0,
                reduced,
                row()
                    .key("welcome/eyebrow")
                    .role("label")
                    .label("Set up")
                    .gap(space::S)
                    .center_y()
                    .child(look::dot(t, Tone::Ok))
                    .child(
                        text(look::caps("Set up"))
                            .font(look::LABEL)
                            .color(t.muted)
                            .nowrap()
                            .a11y_hidden(),
                    ),
            )
        }))
        .child(headline(t, w, &words.headline, grid, reduced))
        .children((!sentence.is_empty()).then(|| {
            let lede = text(sentence)
                .key("welcome/sentence")
                .font(look::LEDE)
                .color(t.muted)
                .wrap();
            arriving(
                w,
                1,
                reduced,
                if hello {
                    lede.spans(hello_spans(t))
                } else {
                    lede
                },
            )
        }));
    if hello {
        body = body.child(arriving(w, 2, reduced, works_with(t)));
    }
    if w.step == Step::Done {
        body = body.child(done_tiles(t, w));
    }
    if let Some(note) = consent(w) {
        body = body.child(
            row()
                .key("welcome/consent")
                .role("note")
                .label(note.clone())
                .w_full()
                .gap(space::S)
                .child(icons::icon(Icon::Info, t.muted, space::MARK).a11y_hidden())
                .child(
                    text(note)
                        .font(ty::CAPTION)
                        .color(t.muted)
                        .wrap()
                        .grow(1.0)
                        .a11y_hidden(),
                ),
        );
    }
    body = match block_panel(t, w) {
        Some(panel) => body.child(panel),
        None => body.children(facts_table(t, w)),
    };
    col().key("welcome/column").w(width).h_full().child(slide(
        w,
        format!("welcome/{}/column", w.step.name()),
        body,
        reduced,
    ))
}

const WORKS_WITH: [(&str, &str); 4] = [
    ("claude-code", "Claude Code"),
    ("codex", "Codex"),
    ("cursor", "Cursor"),
    ("opencode", "OpenCode"),
];

fn works_with(t: &Tokens) -> El {
    let mut chips = row()
        .key("welcome/works-with")
        .role("group")
        .label("Works with Claude Code, Codex, Cursor and OpenCode")
        .w_full()
        .gap(space::S)
        .mt(look::WORKS_TOP);
    for (tool, name) in WORKS_WITH {
        chips = chips.child(
            row()
                .key(format!("welcome/works-with/{tool}"))
                .px(look::WORKS_PX)
                .py(look::WORKS_PY)
                .gap(look::WORKS_GAP)
                .center_y()
                .fill(t.frame)
                .border(space::HAIRLINE, t.edge)
                .child(look::agent_mark(t, tool, t.text, look::MARK_SMALL))
                .child(
                    text(name.to_owned())
                        .font(look::NOTE)
                        .color(t.muted)
                        .nowrap()
                        .a11y_hidden(),
                ),
        );
    }
    chips
}

fn done_tile(t: &Tokens, key: &str, value: String, caption: &str, small: bool, last: bool) -> El {
    col()
        .key(format!("welcome/done/{key}"))
        .role("group")
        .label(format!("{value} {caption}"))
        .grow(1.0)
        .min_w(0.0)
        .px(look::TILE_PX)
        .pt(look::TILE_TOP)
        .pb(look::TILE_BOTTOM)
        .gap(space::S)
        .fill(t.frame)
        .border_sides(
            [0.0, if last { 0.0 } else { space::HAIRLINE }, 0.0, 0.0],
            t.edge,
        )
        .child(
            text(value)
                .font(if small { look::TILE_SMALL } else { look::TILE })
                .color(t.text)
                .nowrap()
                .a11y_hidden(),
        )
        .child(
            text(caption.to_owned())
                .font(look::NOTE)
                .color(t.muted)
                .wrap()
                .a11y_hidden(),
        )
}

fn done_tiles(t: &Tokens, w: &Welcome) -> El {
    let kept = w.keep.kept;
    let hooked = w.delivered.as_ref().map_or(0, |d| d.chosen.len());
    let night = w.scheduled.clone().unwrap_or_else(|| "Off".to_owned());
    row()
        .key("welcome/done/tiles")
        .w_full()
        .mt(look::DONE_TILES_TOP)
        .border(space::HAIRLINE, t.edge)
        .padding(space::HAIRLINE)
        .child(done_tile(
            t,
            "rules",
            onboard::number(kept as u64),
            if kept == 1 { "rule kept" } else { "rules kept" },
            false,
            false,
        ))
        .child(done_tile(
            t,
            "hooks",
            onboard::number(hooked as u64),
            if hooked == 1 {
                "agent hooked"
            } else {
                "agents hooked"
            },
            false,
            false,
        ))
        .child(done_tile(t, "nightly", night, "nightly", true, true))
}

fn foot(t: &Tokens, w: &Welcome, words: &Words, side: f32, reduced: bool) -> El {
    let leave = words.leave.map(|label| {
        let mut b = btn(t, "welcome/leave", label, Tier::Secondary)
            .outlined()
            .console()
            .enabled(!w.busy());
        if w.estimate_pending() {
            b = b.because("Cyber is working out the calls.");
        }
        if !w.engine_unusable() {
            b = b.writes();
        }
        b.build().w(look::LEAVE_W).on_press(|s: &mut State| {
            s.welcome_leave();
        })
    });
    let mut primary = screen_primary(t, "welcome/primary", words.primary)
        .console()
        .running(w.busy() || w.checking)
        .return_key(w.step.return_presses() && w.keep.rest.is_none());
    if let Some(why) = &words.because {
        primary = primary.because(why.clone());
    }
    if w.primary_writes() {
        primary = primary.writes();
    }
    let live = words.because.is_none() && !w.busy() && !w.checking;
    let primary = primary
        .build()
        .w(look::PRIMARY_W)
        .on_press(|s: &mut State| {
            s.welcome_primary();
        });
    let primary = if live {
        look::brackets(t, primary)
    } else {
        primary
    };
    let back = w.step.back().map(|_| {
        row()
            .key("welcome/back-group")
            .gap(space::S)
            .center_y()
            .child(
                row()
                    .gap(space::TIGHT)
                    .center_y()
                    .child(
                        icons::icon(Icon::Chevron, t.muted, space::DISCLOSURE)
                            .w(space::DISCLOSURE)
                            .h(space::DISCLOSURE)
                            .rotate(std::f32::consts::PI)
                            .a11y_hidden(),
                    )
                    .child(
                        btn(t, "welcome/back", "Back", Tier::Quiet)
                            .console()
                            .flush()
                            .enabled(w.can_back())
                            .build()
                            .on_press(|s: &mut State| {
                                s.welcome_back();
                            }),
                    ),
            )
            .child(console::square_keycap(t.faint, t.edge, "esc"))
    });
    let hint = w.step == Step::Keep && w.keep.current().is_some();
    let resume = text(
        if hint {
            "\u{2190} \u{2192} to move \u{b7} \u{232b} dismiss \u{b7} E edit"
        } else {
            "Quit any time. Cyber picks up here."
        }
        .to_owned(),
    )
    .key("welcome/resume")
    .font(look::NOTE)
    .color(t.faint)
    .wrap()
    .min_w(0.0);
    let resume = if w.step == Step::Done {
        row().grow(1.0).min_w(0.0)
    } else if back.is_some() {
        row()
            .grow(1.0)
            .min_w(0.0)
            .pl(look::RESUME_PL)
            .border_sides([0.0, 0.0, 0.0, space::HAIRLINE], t.edge)
            .child(resume)
    } else {
        row().grow(1.0).min_w(0.0).child(resume)
    };
    row()
        .key("welcome/foot")
        .w_full()
        .h(space::WELCOME_FOOT)
        .px(side)
        .gap(space::L)
        .center_y()
        .fill(t.canvas)
        .border_sides([space::HAIRLINE, 0.0, 0.0, 0.0], t.edge)
        .children(back)
        .child(resume)
        .child(
            row()
                .key("welcome/foot/actions")
                .gap(space::M)
                .center_y()
                .children(leave.map(|l| arriving(w, 2, reduced, l)))
                .children(rest_action(t, w).map(|l| arriving(w, 2, reduced, l)))
                .children(docs_action(t, w).map(|l| arriving(w, 2, reduced, l)))
                .child(arriving(w, 2, reduced, primary)),
        )
}

fn head_aside(t: &Tokens, words: &str, tone: Option<Tone>) -> El {
    row()
        .key("welcome/evidence-aside")
        .role("label")
        .label(words.to_owned())
        .center_y()
        .child(look::tiny(t, words, tone))
}

fn panel_head(t: &Tokens, w: &Welcome) -> (&'static str, Option<El>) {
    if w.earlier() {
        return ("Done earlier", None);
    }
    if w.agents_done() {
        return ("Agents read", Some(head_aside(t, "Sessions", None)));
    }
    if w.keep_done() {
        return ("Rules decided", None);
    }
    match w.step {
        Step::Hello => ("What you said", Some(head_aside(t, "An example", None))),
        Step::Install => (
            "Engine",
            w.engine.as_ref().map(|_| match &w.check {
                Check::Fine => head_aside(t, "Ready", Some(Tone::Ok)),
                Check::TooOld => head_aside(t, "Update needed", Some(Tone::Warn)),
                Check::Broken(_) => head_aside(t, "Didn't start", Some(Tone::Bad)),
            }),
        ),
        Step::Detect => ("Agents on this Mac", Some(head_aside(t, "Sessions", None))),
        Step::Index => match w.reading.ranked() {
            Some(r) if !r.top.is_empty() => {
                ("Repeated most", Some(head_aside(t, "Times said", None)))
            }
            Some(_) => ("Repeated corrections", None),
            None => ("Quotes so far", Some(head_aside(t, "Times said", None))),
        },
        Step::Draft if w.draft_pending() => (
            "What\u{2019}s sent",
            w.estimate
                .as_ref()
                .map(|e| head_aside(t, &onboard::plural(e.calls as u64, "call", "calls"), None)),
        ),
        Step::Draft => ("Drafts", draft_aside(t, w)),
        Step::Keep => ("Rules", None),
        Step::Deliver => ("Hooks", Some(head_aside(t, "Files", None))),
        Step::Schedule => ("Nightly run", None),
        Step::Done => ("Next", None),
    }
}

fn draft_aside(t: &Tokens, w: &Welcome) -> Option<El> {
    let e = w.estimate.as_ref()?;
    let total = e.calls;
    let words = if w.showing_sent() {
        onboard::plural(total as u64, "call", "calls")
    } else if let Some(end) = &w.drafting.end {
        onboard::plural(end.calls, "call", "calls")
    } else if w.draft_run.is_some() || !w.drafting.drafts.is_empty() {
        let at = (w.drafting.calls_done() + 1).min(total.max(1));
        format!("Call {at} of {total}")
    } else {
        onboard::plural(total as u64, "call", "calls")
    };
    Some(head_aside(t, &words, None))
}

fn tab_set(t: &Tokens, w: &Welcome) -> Option<Vec<El>> {
    if w.earlier() {
        return None;
    }
    match w.step {
        Step::Hello => {
            let at = w.hello_tab;
            Some(vec![
                look::tab_button(
                    t,
                    "welcome/hello/tab/said",
                    "What you said",
                    at == HelloTab::Said,
                )
                .on_press(|s: &mut State| {
                    s.welcome_hello_tab(HelloTab::Said);
                }),
                look::tab_button(
                    t,
                    "welcome/hello/tab/rule",
                    "The rule",
                    at == HelloTab::Rule,
                )
                .on_press(|s: &mut State| {
                    s.welcome_hello_tab(HelloTab::Rule);
                }),
            ])
        }
        Step::Draft if w.draft_tabs() => {
            let sent = w.showing_sent();
            Some(vec![
                look::tab_button(t, "welcome/draft/tab/sent", "What\u{2019}s sent", sent).on_press(
                    |s: &mut State| {
                        s.welcome_draft_tab(true);
                    },
                ),
                look::tab_button(t, "welcome/draft/tab/drafting", "Drafting", !sent).on_press(
                    |s: &mut State| {
                        s.welcome_draft_tab(false);
                    },
                ),
            ])
        }
        _ => None,
    }
}

fn bare(w: &Welcome) -> bool {
    !w.earlier()
        && match w.step {
            Step::Index => true,
            Step::Detect => matches!(w.detect, Probe::Ready(_)) && !w.agents_done(),
            Step::Keep => !w.keep_done(),
            Step::Deliver => matches!(&w.plan, PlanState::Ready(a) if !a.is_empty()),
            Step::Schedule => true,
            Step::Done => true,
            _ => false,
        }
}

fn flush(w: &Welcome) -> bool {
    !w.earlier() && matches!(w.step, Step::Draft | Step::Hello)
}

fn panel_head_row(t: &Tokens, key: &str, title: &str, aside: Option<El>) -> El {
    look::head(t, key, title, aside)
}

fn evidence(t: &Tokens, s: &State, w: &Welcome, reduced: bool) -> El {
    let body = match w.step {
        _ if w.earlier() => earlier_evidence(t),
        Step::Detect if w.agents_done() => agents_done_evidence(t, w),
        Step::Keep if w.keep_done() => keep_done_evidence(t, w),
        Step::Hello => hello_evidence(t, w, reduced),
        Step::Install => install_evidence(t, s, w),
        Step::Detect => detect_evidence(t, w),
        Step::Index => index_evidence(t, s, w, reduced),
        Step::Draft if w.showing_sent() => sent_evidence(t, w),
        Step::Draft => draft_evidence(t, w, reduced),
        Step::Done => done_evidence(t, w),
        Step::Keep => keep_evidence(t, w, reduced),
        Step::Deliver => deliver_evidence(t, s, w, reduced),
        Step::Schedule => schedule_evidence(t, s, w),
    };
    let framed = !bare(w);
    let mut scroll = col()
        .key("welcome/evidence")
        .role("group")
        .label("What Cyber found")
        .focusable(true)
        .w_full()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .scroll_edge_fade(space::SCROLL_FADE)
        .child(slide(
            w,
            format!("welcome/{}/evidence", w.step.name()),
            body.w_full(),
            reduced,
        ));
    if framed {
        scroll = scroll.fill(t.well);
        if !flush(w) {
            scroll = scroll.px(look::OUT_PX).py(look::OUT_PY);
        }
    }
    let panel = if framed {
        let (title, aside) = panel_head(t, w);
        look::panel(t)
            .key("welcome/evidence-panel")
            .w_full()
            .min_w(0.0)
            .min_h(0.0)
            .child(match tab_set(t, w) {
                Some(tabs) => look::head_tabs(t, "welcome/evidence-head", tabs, aside),
                None => panel_head_row(t, "welcome/evidence-head", title, aside),
            })
            .child(scroll)
    } else {
        col()
            .key("welcome/evidence-panel")
            .w_full()
            .min_w(0.0)
            .min_h(0.0)
            .child(scroll)
    };
    col()
        .key("welcome/evidence-column")
        .grow(1.0)
        .h_full()
        .pt(if w.step.hero() {
            look::LABEL.line_height + space::L
        } else {
            0.0
        })
        .min_w(0.0)
        .min_h(0.0)
        .child(panel)
}

const EXAMPLE_SAID: [(&str, &str); 3] = [
    (
        "claude code \u{b7} acme/api \u{b7} 9 Dec",
        "no, use pnpm here, never npm",
    ),
    (
        "codex \u{b7} acme/web \u{b7} 5 Dec",
        "never npm in this repo, pnpm",
    ),
    (
        "claude code \u{b7} acme/api \u{b7} 2 Dec",
        "pnpm please, again",
    ),
];

fn hello_rule_lines(t: &Tokens, list: El) -> El {
    let mut list = list;
    let line = |key: &str, label: &str, value: El, bright: bool| {
        row()
            .key(format!("welcome/hello/rule/{key}"))
            .role("group")
            .w_full()
            .gap(space::M)
            .child(
                text(label.to_owned())
                    .font(look::OUT)
                    .color(if bright { t.text } else { t.faint })
                    .nowrap()
                    .w(look::HELLO_LABEL_W)
                    .a11y_hidden(),
            )
            .child(value)
    };
    list = list
        .child(line(
            "rule",
            "rule",
            text("Use pnpm, never npm.".to_owned())
                .font(look::OUT)
                .color(t.text)
                .wrap()
                .grow(1.0)
                .min_w(0.0),
            true,
        ))
        .child(line(
            "from",
            "from",
            text("3 corrections in 2 agents".to_owned())
                .font(look::OUT)
                .color(t.muted)
                .wrap()
                .grow(1.0)
                .min_w(0.0),
            false,
        ))
        .child(line(
            "check",
            "check",
            row()
                .gap(space::S)
                .center_y()
                .child(look::dot(t, Tone::Ok))
                .child(
                    text("confirmed by a second model".to_owned())
                        .font(look::OUT)
                        .color(t.muted)
                        .wrap(),
                ),
            false,
        ));
    list
}

fn hello_evidence(t: &Tokens, w: &Welcome, _reduced: bool) -> El {
    let mut list = look::out(t)
        .key("welcome/hello/example")
        .role("group")
        .label("An example of what Cyber finds")
        .min_h(look::HELLO_H)
        .gap(space::TIGHT);
    match w.hello_tab {
        HelloTab::Said => {
            for (i, (meta, quote)) in EXAMPLE_SAID.iter().enumerate() {
                list = list
                    .child(
                        text((*meta).to_owned())
                            .key(format!("welcome/hello/quote/{i}/meta"))
                            .font(look::OUT)
                            .color(t.faint)
                            .wrap(),
                    )
                    .child(
                        text(format!("\u{201c}{quote}\u{201d}"))
                            .key(format!("welcome/hello/quote/{i}"))
                            .font(look::OUT)
                            .color(t.text)
                            .wrap()
                            .pl(space::M),
                    );
            }
            list = hello_rule_lines(t, list.child(el().h(space::M)));
        }
        HelloTab::Rule => {
            list = hello_rule_lines(t, list);
        }
    }
    col().w_full().child(list).child(look::caption(
        t,
        "Made-up words. Your own appear on the next steps.",
    ))
}

fn tilde(path: &std::path::Path, user: Option<&std::path::Path>) -> String {
    match user.and_then(|u| path.strip_prefix(u).ok()) {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

fn log_row(t: &Tokens, key: &str, tone: Option<Tone>, label: &str, value: El) -> El {
    row()
        .key(key.to_owned())
        .role("group")
        .label(label.to_owned())
        .w_full()
        .gap(space::M)
        .child(
            row()
                .w(look::LOG_LABEL_W)
                .gap(space::S)
                .center_y()
                .child(match tone {
                    Some(tone) => look::dot(t, tone),
                    None => look::dot_off(t),
                })
                .child(
                    text(label.to_owned())
                        .font(look::OUT)
                        .color(t.faint)
                        .nowrap()
                        .a11y_hidden(),
                ),
        )
        .child(value)
}

fn install_evidence(t: &Tokens, s: &State, w: &Welcome) -> El {
    let user = s.dirs.user_home.as_deref();
    let mut out = col().w_full().gap(space::TIGHT);
    let shown = match &w.engine {
        Some(e) => Some((tilde(&e.path, user), e.version.clone())),
        None if w.offers_install() => w
            .target
            .as_deref()
            .map(|target| (tilde(target, user), w.bundled_version.clone())),
        None => None,
    };
    match shown {
        None if matches!(w.check, Check::Broken(_)) => {}
        None => {
            return state::block(
                t,
                "welcome/install",
                EmptyKind::NotHereYet,
                Some(Preview::Rows(2)),
                "Cyber isn't here",
                Some("Install the cyber command, then open Welcome again."),
                None,
                BlockSize::Full,
            );
        }
        Some((path, version)) => {
            let ready = w.check == Check::Fine;
            out = out
                .child(log_row(
                    t,
                    "welcome/engine/path",
                    ready.then_some(Tone::Ok),
                    "Where",
                    text(path.clone())
                        .font(look::OUT)
                        .color(t.text)
                        .wrap()
                        .wrap_anywhere()
                        .grow(1.0)
                        .min_w(0.0)
                        .a11y_hidden(),
                ))
                .children((w.check == Check::Fine || version.is_some()).then(|| {
                    let (tone, note) = match &w.check {
                        Check::TooOld => (Some(Tone::Warn), Some("older than this app can use")),
                        Check::Fine => (Some(Tone::Ok), None),
                        Check::Broken(_) => (None, None),
                    };
                    log_row(
                        t,
                        "welcome/engine/version",
                        tone,
                        "Version",
                        row()
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(space::M)
                            .child(
                                text(version.unwrap_or_else(|| "Checking".to_owned()))
                                    .font(look::OUT)
                                    .color(t.text)
                                    .nowrap()
                                    .a11y_hidden(),
                            )
                            .children(note.map(|n| {
                                text(n.to_owned())
                                    .font(look::OUT)
                                    .color(t.muted)
                                    .wrap()
                                    .a11y_hidden()
                            })),
                    )
                }));
            if w.check == Check::Fine && !w.path_on_shell && path.starts_with("~/.local/bin") {
                let line = "export PATH=\"$HOME/.local/bin:$PATH\"".to_owned();
                let copy = line.clone();
                out = out.child(log_row(
                    t,
                    "welcome/engine/path-line",
                    Some(Tone::Warn),
                    "On your PATH",
                    row()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(space::S)
                        .center_y()
                        .child(
                            text(line)
                                .font(look::OUT)
                                .color(t.text)
                                .grow(1.0)
                                .min_w(0.0)
                                .wrap()
                                .wrap_anywhere()
                                .a11y_hidden(),
                        )
                        .child(
                            btn(t, "welcome/engine/copy", "Copy line", Tier::Quiet)
                                .compact()
                                .build()
                                .on_press(move |_: &mut State, tx: &mut Tx| tx.copy(copy.clone())),
                        ),
                ));
            }
        }
    }
    let out = col().w_full().gap(space::M).child(out);
    match &w.check {
        Check::Fine => out,
        Check::TooOld => out
            .child(
                col()
                    .key("welcome/engine/update")
                    .w_full()
                    .gap(space::XS)
                    .child(text("Update".to_owned()).font(ty::BODY).color(t.muted))
                    .child(command_line(
                        t,
                        "welcome/engine/update-line",
                        w.update_line(),
                    )),
            )
            .child(update_note(t, w))
            .child(
                row().child(
                    btn(t, "welcome/engine/check", "Check again", Tier::Secondary)
                        .running(w.checking)
                        .enabled(!w.checking && w.installing.is_none())
                        .build()
                        .on_press(|s: &mut State| {
                            s.welcome_check_again();
                        }),
                ),
            ),
        Check::Broken(why) => out.children(broken_details(t, w, why)),
    }
}

fn update_note(t: &Tokens, w: &Welcome) -> El {
    let words = if w.checking {
        "Checking the engine."
    } else if w.installing.is_some() {
        "Replacing it with the one this app carries."
    } else if w.copied {
        "Copied. Run it in a terminal, then press Check again."
    } else if w.offers_install() {
        "Or run the line in a terminal, then press Check again."
    } else {
        "Run it in a terminal, then press Check again."
    };
    text(words.to_owned())
        .key("welcome/engine/update-note")
        .font(ty::BODY)
        .color(t.muted)
        .wrap()
}

fn broken_details(t: &Tokens, w: &Welcome, why: &str) -> Option<El> {
    let rest: Vec<&str> = why.lines().skip(1).collect();
    if rest.iter().all(|l| l.trim().is_empty()) {
        return None;
    }
    let mut details = col().key("welcome/details").w_full().gap(space::S).child(
        row().child(
            btn(t, "welcome/details/open", "Details", Tier::Quiet)
                .compact()
                .flush()
                .disclosure(w.details_open)
                .build()
                .on_press(|s: &mut State| {
                    s.welcome_details();
                }),
        ),
    );
    if w.details_open {
        details = details.child(
            text(rest.join("\n"))
                .key("welcome/engine/said")
                .font(ty::MONO)
                .color(t.muted)
                .wrap(),
        );
    }
    Some(details)
}

fn tick_box(t: &Tokens, on: bool) -> El {
    let b = el().size(look::BOX, look::BOX).center();
    if on {
        b.fill(t.text)
            .border(look::RULE, t.text)
            .child(icons::tick_glyph(t.bright_ink, look::BOX - 3.0))
    } else {
        b.border(look::RULE, t.edge_strong)
    }
}

fn skeleton(t: &Tokens) -> El {
    let kit = t.kit();
    let mut out = col().key("welcome/detect/loading").w_full().gap(space::M);
    for _ in 0..3 {
        out = out.child(console::skeleton_bar(
            t,
            &kit,
            space::SKELETON_HIT,
            space::ROW_REGULAR,
        ));
    }
    out
}

fn probe_block(t: &Tokens, w: &Welcome) -> Option<El> {
    let again = || {
        btn(t, "welcome/look-again", "Look again", Tier::Secondary)
            .build()
            .on_press(|s: &mut State| {
                s.welcome_look_again();
            })
    };
    match &w.detect {
        Probe::Failed(why) => Some(state::block(
            t,
            "welcome/detect",
            EmptyKind::NotHereYet,
            Some(Preview::Rows(3)),
            "Agents didn't load",
            Some(&first_line(why)),
            Some(again()),
            BlockSize::Full,
        )),
        Probe::Ready(d) if d.agents.is_empty() => Some(state::block(
            t,
            "welcome/detect",
            EmptyKind::NotHereYet,
            Some(Preview::Rows(3)),
            "No agents found",
            (!d.looked_in.is_empty())
                .then(|| {
                    format!(
                        "Cyber looked in {}.",
                        d.looked_in
                            .iter()
                            .take(3)
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                })
                .as_deref(),
            Some(again()),
            BlockSize::Full,
        )),
        _ => None,
    }
}

fn detect_evidence(t: &Tokens, w: &Welcome) -> El {
    if let Some(block) = probe_block(t, w) {
        return block;
    }
    match &w.detect {
        Probe::Idle | Probe::Failed(_) => el(),
        Probe::Pending(since) => {
            if since.elapsed().as_secs_f32() >= motion::SKELETON_AFTER {
                skeleton(t)
            } else {
                el()
            }
        }
        Probe::Ready(d) => {
            let folders = d.folders();
            let count = folders.len();
            let mut cells = Vec::new();
            for (i, (agent, folder)) in folders.into_iter().enumerate() {
                let on = w.ticks.get(i).copied().unwrap_or(false);
                let name = agent_name(&agent.tool);
                let shown = if folder.profile.is_empty() || folder.profile == "default" {
                    name.clone()
                } else {
                    format!("{name}, {}", folder.profile)
                };
                let span = match (agent.oldest, agent.newest) {
                    (Some(a), Some(b)) => format!(
                        "{} · {}",
                        onboard::plural(folder.files, "session", "sessions"),
                        onboard::span(a, b)
                    ),
                    _ => onboard::plural(folder.files, "session", "sessions"),
                };
                let (ink, sub) = if on {
                    (t.text, t.faint)
                } else {
                    (t.faint, t.faint)
                };
                let state_words = if !on {
                    "Left out"
                } else if folder.protected {
                    "After you confirm"
                } else {
                    "Read"
                };
                let right = i % 2 == 0 && i + 1 < count;
                let bottom = i + 2 < count + (count % 2);
                let cell = row()
                    .key(format!("welcome/row/{i}"))
                    .role("checkbox")
                    .label(format!("{shown}, {span}"))
                    .checked(on)
                    .hit()
                    .grow(1.0)
                    .min_w(0.0)
                    .px(look::CELL_PX)
                    .py(look::CELL_PY)
                    .gap(look::CELL_GAP)
                    .center_y()
                    .fill(if on { t.frame } else { t.canvas })
                    .hover_fill(t.raised)
                    .border_sides(
                        [
                            0.0,
                            if right { space::HAIRLINE } else { 0.0 },
                            if bottom { space::HAIRLINE } else { 0.0 },
                            0.0,
                        ],
                        t.edge,
                    )
                    .child(look::agent_mark(t, &agent.tool, ink, look::MARK_SOCK))
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(space::XS)
                            .child(
                                text(shown)
                                    .font(look::NAME)
                                    .color(ink)
                                    .truncate()
                                    .a11y_hidden(),
                            )
                            .child(
                                text(look::caps(&onboard::plural(
                                    folder.files,
                                    "session",
                                    "sessions",
                                )))
                                .font(look::TINY)
                                .color(sub)
                                .nowrap()
                                .a11y_hidden(),
                            ),
                    )
                    .child(
                        row()
                            .gap(space::S)
                            .center_y()
                            .max_w(look::STATE_MAX)
                            .children(on.then(|| look::dot(t, Tone::Ok)))
                            .child(
                                text(look::caps(state_words))
                                    .font(look::TINY)
                                    .color(t.muted)
                                    .a11y_hidden(),
                            )
                            .a11y_hidden(),
                    )
                    .on_press(move |s: &mut State| {
                        s.welcome_toggle(i);
                    });
                cells.push(console::quick(console::focusable(cell, t)));
            }
            let mut grid = col()
                .key("welcome/agents")
                .w_full()
                .border(space::HAIRLINE, t.edge)
                .padding(space::HAIRLINE);
            let mut it = cells.into_iter();
            while let Some(first) = it.next() {
                let second = it
                    .next()
                    .unwrap_or_else(|| el().grow(1.0).min_w(0.0).fill(t.canvas).a11y_hidden());
                grid = grid.child(row().w_full().child(first).child(second));
            }
            col().w_full().gap(space::L).child(grid)
        }
    }
}

fn appear(e: El, reduced: bool) -> El {
    e.transition(if reduced {
        Transition::none()
    } else {
        Transition::opacity()
    })
    .transition_motion(
        tween(motion::APPEAR.fade, QUOTE_FADE_IN),
        tween(motion::APPEAR.fade, QUOTE_FADE_OUT),
    )
}

fn mini_count(t: &Tokens, count: u64, most: u64) -> El {
    let on = ((count as f64 / most.max(1) as f64) * look::MINI_TICKS as f64).round() as usize;
    look::mini_ticks(t, on.clamp(1, look::MINI_TICKS), look::MINI_TICKS)
}

fn count_number(t: &Tokens, count: u64) -> El {
    text(count.to_string())
        .font(look::OUT)
        .color(t.text)
        .align(Align::End)
        .w(space::XL)
        .a11y_hidden()
}

fn quote_line(t: &Tokens, q: &Quote, most: u64, top: bool, reduced: bool) -> El {
    let r = row()
        .key(format!("welcome/quote/{}", q.id))
        .role("group")
        .label(format!(
            "“{}”, {}",
            q.quote,
            onboard::plural(q.count, "time", "times")
        ))
        .w_full()
        .h(look::ROW_H)
        .gap(space::M)
        .center_y()
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .gap(space::S)
                .center_y()
                .children(top.then(|| {
                    text("\u{25b8}".to_owned())
                        .font(look::OUT)
                        .color(state::tone_color(t, Tone::Ok))
                        .a11y_hidden()
                }))
                .child(
                    text(format!("“{}”", q.quote))
                        .font(look::OUT)
                        .color(t.text)
                        .truncate()
                        .min_w(0.0)
                        .a11y_hidden(),
                ),
        )
        .child(mini_count(t, q.count, most))
        .child(count_number(t, q.count));
    appear(r, reduced)
}

fn quote_table(t: &Tokens, key: &str, title: &str, quotes: &[Quote], reduced: bool) -> El {
    let most = quotes.iter().map(|q| q.count).max().unwrap_or(1);
    let mut rows = col()
        .key(key.to_owned())
        .w_full()
        .px(look::OUT_PX)
        .py(space::S)
        .fill(t.well);
    for (i, q) in quotes.iter().enumerate() {
        rows = rows.child(quote_line(t, q, most, i == 0, reduced));
    }
    look::panel(t)
        .w_full()
        .child(panel_head_row(
            t,
            &format!("{key}/head"),
            title,
            Some(head_aside(t, "Times said", None)),
        ))
        .child(rows)
}

fn tile(t: &Tokens, s: &State, key: &str, n: u64, caption: &str, last: bool) -> El {
    let kit = t.kit();
    col()
        .key(format!("welcome/tile/{key}"))
        .role("group")
        .label(format!("{} {caption}", onboard::number(n)))
        .grow(1.0)
        .min_w(0.0)
        .px(look::TILE_PX)
        .pt(look::TILE_TOP)
        .pb(look::TILE_BOTTOM)
        .gap(space::S)
        .fill(t.frame)
        .border_sides(
            [0.0, if last { 0.0 } else { space::HAIRLINE }, 0.0, 0.0],
            t.edge,
        )
        .child(console::rolling(
            &kit,
            format!("welcome/tile/{key}/n"),
            onboard::number(n),
            look::TILE,
            t.text,
            s.home_view.reduce_motion.get(),
        ))
        .child(
            text(caption.to_owned())
                .font(look::NOTE)
                .color(t.muted)
                .wrap()
                .a11y_hidden(),
        )
}

fn third_tile(r: &Reading) -> Option<(&'static str, u64, &'static str, &'static str)> {
    if let Some(n) = r.repositories {
        return Some(("repositories", n, "repository", "repositories"));
    }
    let n = r.agent_corrections().len() as u64;
    (n > 0).then_some(("agents", n, "agent", "agents"))
}

fn tiles(t: &Tokens, s: &State, r: &Reading) -> El {
    let (n, caption) = match r.ranked() {
        Some(th) => (th.corrections, "corrections in 30 days"),
        None => (r.corrections, "corrections found"),
    };
    let third = third_tile(r);
    row()
        .key("welcome/tiles")
        .w_full()
        .border(space::HAIRLINE, t.edge)
        .padding(space::HAIRLINE)
        .child(tile(t, s, "corrections", n, caption, false))
        .child(tile(
            t,
            s,
            "sessions",
            r.sessions,
            "sessions read",
            third.is_none(),
        ))
        .children(
            third.map(|(key, n, one, many)| {
                tile(t, s, key, n, if n == 1 { one } else { many }, true)
            }),
        )
}

fn progress(t: &Tokens, r: &Reading) -> Option<El> {
    if r.files_total == 0 {
        return None;
    }
    let done = if r.ended { r.files_total } else { r.files_done };
    let label = if r.ended {
        "Read every older session".to_owned()
    } else {
        format!(
            "Reading older sessions: {} of {}",
            onboard::number(done),
            onboard::number(r.files_total)
        )
    };
    let share = if r.ended || r.files_total == 0 {
        1.0
    } else {
        (done as f64 / r.files_total as f64) as f32
    };
    Some(
        row()
            .key("welcome/older")
            .role("group")
            .label(label)
            .w_full()
            .mb(space::XS)
            .child(look::ticks_of(t, share)),
    )
}

fn index_evidence(t: &Tokens, s: &State, w: &Welcome, reduced: bool) -> El {
    if let Some(block) = probe_block(t, w) {
        return block;
    }
    let r = &w.reading;
    if let Some(why) = &r.failed {
        return col().w_full().gap(space::M).child(crate::ui::state::notice(
            t,
            "welcome/index/failed",
            Tone::Bad,
            &first_line(why),
            Some(
                btn(t, "welcome/index/retry", "Try again", Tier::Quiet)
                    .build()
                    .on_press(|s: &mut State| {
                        s.welcome_retry_index();
                    }),
            ),
        ));
    }
    let mut out = col().w_full().gap(space::M).child(tiles(t, s, r));
    out = out.children(progress(t, r));
    out = match r.ranked() {
        Some(ranked) if ranked.top.is_empty() => out.child(state::block(
            t,
            "welcome/index",
            EmptyKind::Cleared,
            Some(Preview::Rows(2)),
            "No repeated corrections",
            Some("Nothing you corrected twice in 30 days."),
            None,
            BlockSize::Compact,
        )),
        Some(ranked) => out.child(appear(
            col().key("welcome/ranked").w_full().child(quote_table(
                t,
                "welcome/ranked/list",
                "Repeated most",
                &ranked.top,
                reduced,
            )),
            reduced,
        )),
        None => out.child(appear(
            col().key("welcome/so-far").w_full().child(quote_table(
                t,
                "welcome/so-far/list",
                "Quotes so far",
                r.shown_quotes(),
                reduced,
            )),
            reduced,
        )),
    };
    out.children(removed_line(t, r))
}

fn removed_line(t: &Tokens, r: &Reading) -> Option<El> {
    let line = r.removed_line()?;
    Some(
        row()
            .key("welcome/removed")
            .role("note")
            .label(line.clone())
            .w_full()
            .gap(space::S)
            .child(icons::icon(Icon::Info, t.muted, space::MARK).a11y_hidden())
            .child(
                text(line)
                    .font(ty::CAPTION)
                    .color(t.muted)
                    .wrap()
                    .grow(1.0)
                    .min_w(0.0)
                    .a11y_hidden(),
            ),
    )
}

const SHEET_W: f32 = 520.0;
const RULE_FIELD_H: f32 = 120.0;

fn verdict_of(d: &Drafted) -> (Option<Tone>, &'static str) {
    match &d.verdict {
        None => (None, "Reviewing"),
        Some(v) if v.confirmed => (Some(Tone::Ok), "Confirmed"),
        Some(_) => (Some(Tone::Bad), "Rejected"),
    }
}

fn log_lead(t: &Tokens, words: String) -> El {
    text(words)
        .font(look::OUT)
        .color(t.faint)
        .nowrap()
        .w(look::LOG_LEAD)
        .a11y_hidden()
}

fn draft_row(
    t: &Tokens,
    d: &Drafted,
    at: (usize, usize),
    quote: &str,
    running: bool,
    reduced: bool,
) -> El {
    let (tone, word) = verdict_of(d);
    let lead = format!(
        "{} {} of {}",
        if running { "Drafting" } else { "Drafted" },
        at.0,
        at.1
    );
    let mut verdict = row()
        .grow(1.0)
        .min_w(0.0)
        .gap(space::SNUG)
        .center_y()
        .child(state::dot_of(t, tone))
        .child(
            text(word.to_lowercase())
                .font(look::OUT)
                .color(t.text)
                .nowrap()
                .a11y_hidden(),
        )
        .child(
            text(d.title.clone())
                .font(look::OUT)
                .color(t.muted)
                .truncate()
                .min_w(0.0)
                .a11y_hidden(),
        );
    if let Some(v) = d
        .verdict
        .as_ref()
        .filter(|v| !v.confirmed && !v.reason.is_empty())
    {
        verdict = verdict.child(
            text(format!("· {}", v.reason))
                .font(look::OUT)
                .color(t.muted)
                .truncate()
                .min_w(0.0)
                .a11y_hidden(),
        );
    }
    let r = col()
        .key(format!("welcome/draft/{}/{}", d.epoch, d.group))
        .role("group")
        .label(format!("{}, {word}", d.title))
        .w_full()
        .gap(space::XS)
        .child(
            row().w_full().gap(space::M).child(log_lead(t, lead)).child(
                text(format!("“{quote}”"))
                    .font(look::OUT)
                    .color(t.text)
                    .wrap()
                    .wrap_anywhere()
                    .grow(1.0)
                    .min_w(0.0)
                    .a11y_hidden(),
            ),
        )
        .child(
            row()
                .w_full()
                .gap(space::M)
                .child(el().w(look::LOG_LEAD))
                .child(verdict),
        );
    appear(r, reduced)
}

fn waiting_row(t: &Tokens, id: usize, at: (usize, usize), quote: &str) -> El {
    row()
        .key(format!("welcome/draft/waiting/{id}"))
        .role("group")
        .label(format!("\u{201c}{quote}\u{201d}, waiting"))
        .w_full()
        .gap(space::M)
        .child(log_lead(t, format!("Waiting {} of {}", at.0, at.1)))
        .child(
            text(format!("\u{201c}{quote}\u{201d}"))
                .font(look::OUT)
                .color(t.muted)
                .wrap()
                .wrap_anywhere()
                .grow(1.0)
                .min_w(0.0)
                .a11y_hidden(),
        )
}

fn sent_turn(t: &Tokens, key: String, turn: &onboard::Turn) -> El {
    let place = [
        turn.profile.as_ref().map(|p| format!("profile {p}")),
        turn.project.as_ref().map(|p| format!("project {p}")),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>();
    let mut label = format!("You said \u{201c}{}\u{201d}", turn.quote);
    if !turn.action.is_empty() {
        label = format!("The agent did {}. {label}", turn.action);
    }
    let mut meta = Vec::new();
    if !turn.action.is_empty() {
        meta.push(format!("Agent {}", turn.action));
    }
    meta.extend(place);
    let mut body = col()
        .key(key)
        .role("group")
        .label(label)
        .w_full()
        .gap(space::TIGHT)
        .child(
            text(format!("\u{201c}{}\u{201d}", turn.quote))
                .font(look::OUT)
                .color(t.text)
                .wrap()
                .wrap_anywhere()
                .w_full()
                .min_w(0.0)
                .a11y_hidden(),
        );
    if !meta.is_empty() {
        body = body.child(
            text(meta.join(" \u{b7} "))
                .font(look::OUT_SMALL)
                .color(t.muted)
                .wrap()
                .a11y_hidden(),
        );
    }
    body
}

fn sent_group(t: &Tokens, g: &onboard::Group, n: usize) -> El {
    let mut card = col()
        .key(format!("welcome/sent/{}", g.id))
        .role("group")
        .label(format!(
            "Group {n}, \u{201c}{}\u{201d}, in {}",
            g.quote,
            onboard::plural(g.sessions, "session", "sessions")
        ))
        .w_full()
        .gap(space::M)
        .child(
            row()
                .w_full()
                .gap(space::M)
                .center_y()
                .child(
                    text(look::caps(&format!("Group {n}")))
                        .font(look::FACT_LABEL)
                        .color(t.faint)
                        .a11y_hidden(),
                )
                .child(el().grow(1.0))
                .child(
                    text(format!(
                        "Repeated in {}",
                        onboard::plural(g.sessions, "session", "sessions")
                    ))
                    .font(look::OUT_SMALL)
                    .color(t.muted)
                    .a11y_hidden(),
                ),
        );
    for (i, turn) in g.sent.turns.iter().enumerate() {
        card = card.child(sent_turn(
            t,
            format!("welcome/sent/{}/turn/{i}", g.id),
            turn,
        ));
    }
    for (i, note) in g.sent.notes.iter().enumerate() {
        let headings = if note.headings.is_empty() {
            "no headings".to_owned()
        } else {
            note.headings.join(", ")
        };
        card = card.child(
            text(format!("Could go in: {} ({headings})", note.path))
                .key(format!("welcome/sent/{}/note/{i}", g.id))
                .font(look::OUT_SMALL)
                .color(t.muted)
                .wrap()
                .wrap_anywhere()
                .w_full()
                .min_w(0.0),
        );
    }
    if let Some(old) = &g.sent.reverses {
        card = card.child(
            text(format!("A draft would replace: \u{201c}{old}\u{201d}"))
                .key(format!("welcome/sent/{}/reverses", g.id))
                .font(look::OUT_SMALL)
                .color(t.muted)
                .wrap()
                .w_full()
                .min_w(0.0),
        );
    }
    card
}

fn command_text(argv: &[String]) -> String {
    argv.join(" ")
}

fn commands_table(t: &Tokens, e: &onboard::Estimate) -> El {
    let line = |key: &str, label: &str, argv: &[String], last: bool| {
        let shown = if argv.is_empty() {
            "none found".to_owned()
        } else {
            command_text(argv)
        };
        row()
            .key(key.to_owned())
            .role("group")
            .label(format!("{label} {shown}"))
            .w_full()
            .min_h(space::ROW_COMPACT)
            .py(space::S)
            .gap(space::L)
            .center_y()
            .border_sides(
                [0.0, 0.0, if last { 0.0 } else { space::HAIRLINE }, 0.0],
                t.edge,
            )
            .child(
                text(look::caps(label))
                    .font(look::FACT_LABEL)
                    .color(t.faint)
                    .w(space::FACT_LABEL)
                    .a11y_hidden(),
            )
            .child(
                text(shown)
                    .font(if argv.is_empty() { ty::BODY } else { look::OUT })
                    .color(t.text)
                    .wrap()
                    .wrap_anywhere()
                    .grow(1.0)
                    .min_w(0.0)
                    .a11y_hidden(),
            )
    };
    col()
        .key("welcome/sent/commands")
        .w_full()
        .px(space::L)
        .child(line(
            "welcome/sent/commands/draft",
            "Drafts with",
            &e.commands.draft,
            false,
        ))
        .child(line(
            "welcome/sent/commands/review",
            "Reviews with",
            &e.commands.review,
            true,
        ))
}

fn dark_field(t: &Tokens) -> El {
    look::out(t).gap(space::M)
}

fn sent_evidence(t: &Tokens, w: &Welcome) -> El {
    let Some(e) = &w.estimate else {
        return col()
            .key("welcome/sent")
            .w_full()
            .child(dark_field(t).child(skeleton(t)));
    };
    let mut groups = dark_field(t);
    let shown = if w.draft_all { e.groups.len() } else { 1 };
    for (i, g) in e.groups.iter().take(shown).enumerate() {
        groups = groups.child(sent_group(t, g, i + 1));
    }
    let more = e.groups.len().saturating_sub(1);
    if more > 0 {
        let label = if w.draft_all {
            "Show the first only".to_owned()
        } else {
            format!(
                "Show all {}",
                onboard::plural(e.groups.len() as u64, "group", "groups")
            )
        };
        groups = groups.child(
            row().w_full().child(
                btn(t, "welcome/draft/show-all", label, Tier::Quiet)
                    .flush()
                    .build()
                    .on_press(|s: &mut State| {
                        s.welcome_show_all();
                    }),
            ),
        );
    }
    col()
        .key("welcome/sent")
        .w_full()
        .child(groups)
        .child(commands_table(t, e))
}

fn draft_evidence(t: &Tokens, w: &Welcome, reduced: bool) -> El {
    let d = &w.drafting;
    let mut out = dark_field(t).key("welcome/draft/list");
    if let Some(why) = &d.failed {
        out = out.child(state::notice(
            t,
            "welcome/draft/failed",
            Tone::Bad,
            &first_line(why),
            Some(
                btn(t, "welcome/draft/retry", "Try again", Tier::Quiet)
                    .writes()
                    .build()
                    .on_press(|s: &mut State| {
                        s.welcome_try_again();
                    }),
            ),
        ));
    }
    let groups = w.estimate.as_ref().map(|e| e.groups.as_slice());
    let total = groups
        .map_or(d.drafts.len(), <[onboard::Group]>::len)
        .max(1);
    let place = |group: usize, fallback: usize| {
        groups
            .and_then(|g| g.iter().position(|x| x.id == group))
            .map_or(fallback, |p| p + 1)
    };
    let running = !d.ended();
    for (n, draft) in d.drafts.iter().enumerate() {
        let quote = groups
            .and_then(|g| g.iter().find(|x| x.id == draft.group))
            .map(|g| g.quote.as_str())
            .or(draft.quote.as_deref())
            .unwrap_or(&draft.title);
        out = out.child(draft_row(
            t,
            draft,
            (place(draft.group, n + 1), total),
            quote,
            running,
            reduced,
        ));
    }
    if running {
        if let Some(gs) = groups {
            for (n, g) in gs
                .iter()
                .enumerate()
                .filter(|(_, g)| {
                    !d.drafts
                        .iter()
                        .any(|x| x.epoch == d.epoch && x.group == g.id)
                })
                .filter(|(_, g)| !d.no_rule.contains(&g.id))
            {
                out = out.child(waiting_row(t, g.id, (n + 1, total), &g.quote));
            }
        }
        return out;
    }
    if d.drafts.is_empty() && d.failed.is_none() {
        return out.child(state::block(
            t,
            "welcome/draft",
            EmptyKind::Cleared,
            Some(Preview::Rows(2)),
            "No rules drafted",
            Some("Drafts that pass review wait for you in Keep."),
            None,
            BlockSize::Compact,
        ));
    }
    out
}

fn evidence_line(t: &Tokens, e: &onboard::Evidence) -> El {
    let meta = match (&e.place, e.at) {
        (Some(p), Some(a)) => format!("{p} \u{b7} {}", onboard::day(a)),
        (Some(p), None) => p.clone(),
        (None, Some(a)) => onboard::day(a),
        (None, None) => String::new(),
    };
    row()
        .w_full()
        .gap(space::COZY)
        .child(
            text(format!("\u{201c}{}\u{201d}", e.quote))
                .font(look::OUT)
                .color(t.text)
                .wrap()
                .wrap_anywhere()
                .min_w(0.0)
                .a11y_hidden(),
        )
        .children((!meta.is_empty()).then(|| {
            text(meta)
                .font(look::OUT_SMALL)
                .color(t.faint)
                .wrap()
                .grow(1.0)
                .min_w(0.0)
                .a11y_hidden()
        }))
}

const EVIDENCE_SHOWN: usize = 3;

fn rule_card(t: &Tokens, w: &Welcome, r: &Waiting, reduced: bool) -> El {
    let k = &w.keep;
    let place = format!("{} of {}", k.place(), k.total.max(k.place()));
    let busy = k.deciding.is_some() || k.rest.is_some();
    let len = k.waiting.as_ref().map_or(0, Vec::len);
    let can_prev = k.movable() && k.shown() > 0;
    let can_next = k.movable() && k.shown() + 1 < len;
    let key = format!("welcome/keep/{}", r.id);
    let already = r
        .already_in_files()
        .map(|files| format!("Already in your {files}."));
    let label = match &already {
        Some(line) => format!("{}. {} {line}", r.title, r.rule),
        None => format!("{}. {}", r.title, r.rule),
    };
    let mut body = col()
        .w_full()
        .px(look::CARD_PX)
        .pt(space::L)
        .pb(space::M)
        .gap(space::S)
        .child(
            row()
                .w_full()
                .gap(space::M)
                .center_y()
                .child(
                    text(r.title.clone())
                        .font(look::CARD_TITLE)
                        .color(t.text)
                        .wrap()
                        .grow(1.0)
                        .min_w(0.0)
                        .a11y_hidden(),
                )
                .child(
                    row()
                        .key("welcome/keep/verdict")
                        .role("group")
                        .label("Confirmed by the reviewer")
                        .gap(space::S)
                        .center_y()
                        .child(look::dot(t, Tone::Ok))
                        .child(look::label(t, "Confirmed")),
                ),
        )
        .child(
            text(r.rule.clone())
                .font(ty::BODY)
                .color(t.muted)
                .wrap()
                .a11y_hidden(),
        );
    if let Some(note) = r.reviewer.as_ref().filter(|n| !n.is_empty()) {
        body = body.child(
            text(format!("Reviewer: {note}"))
                .font(look::NOTE)
                .color(t.faint)
                .wrap()
                .a11y_hidden(),
        );
    }
    if let Some(line) = already {
        body = body.child(
            text(line)
                .key(format!("{key}/already-in"))
                .font(look::NOTE)
                .color(t.faint)
                .wrap()
                .a11y_hidden(),
        );
    }
    let dismiss = Dismiss::new(t, "welcome/keep/dismiss", "Dismiss")
        .console()
        .writes()
        .build()
        .on_press(|s: &mut State| {
            s.welcome_decide(How::Dismiss);
        });
    let edit = btn(t, "welcome/keep/edit", "Edit", Tier::Secondary)
        .compact()
        .enabled(!busy)
        .writes()
        .build()
        .on_press(|s: &mut State| {
            s.welcome_edit();
        });
    let keep = btn(t, "welcome/keep/keep", "Keep", Tier::Secondary)
        .compact()
        .filled()
        .enabled(k.rest.is_none())
        .running(matches!(k.deciding, Some((_, How::Keep, _))) && !k.keeping_rest())
        .writes()
        .build()
        .on_press(|s: &mut State| {
            s.welcome_decide(How::Keep);
        });
    let foot = row()
        .key("welcome/keep/actions")
        .w_full()
        .px(look::CAP_PX)
        .py(look::CARD_FOOT_PY)
        .gap(space::S)
        .center_y()
        .border_sides([space::HAIRLINE, 0.0, 0.0, 0.0], t.edge)
        .child(
            row()
                .key("welcome/keep/pager")
                .gap(space::S)
                .center_y()
                .child(
                    btn(t, "welcome/keep/prev", "\u{2039}", Tier::Quiet)
                        .compact()
                        .flush()
                        .enabled(can_prev)
                        .build()
                        .label("Previous draft")
                        .on_press(|s: &mut State| {
                            s.welcome_move(-1);
                        }),
                )
                .child(
                    text(place.clone())
                        .key("welcome/keep/position")
                        .font(look::POSITION)
                        .color(t.faint)
                        .nowrap()
                        .role("status")
                        .label(format!("Rule {place}")),
                )
                .child(
                    btn(t, "welcome/keep/next", "\u{203a}", Tier::Quiet)
                        .compact()
                        .flush()
                        .enabled(can_next)
                        .build()
                        .label("Next draft")
                        .on_press(|s: &mut State| {
                            s.welcome_move(1);
                        }),
                ),
        )
        .child(el().grow(1.0))
        .child(edit)
        .child(dismiss)
        .child(keep);
    let mut card = look::panel(t)
        .key(key.clone())
        .role("group")
        .label(label)
        .w_full();
    if !r.evidence.is_empty() {
        let mut from = col()
            .key(format!("{key}/evidence"))
            .w_full()
            .px(look::CARD_PX)
            .py(look::CARD_PY)
            .gap(space::XS)
            .fill(t.well)
            .border_sides([0.0, 0.0, space::HAIRLINE, 0.0], t.edge)
            .child(
                text(look::caps(&format!(
                    "You said this in {}",
                    onboard::plural(r.sessions.max(1), "session", "sessions")
                )))
                .font(look::TINY)
                .color(t.faint)
                .a11y_hidden(),
            );
        for e in r.evidence.iter().take(EVIDENCE_SHOWN) {
            from = from.child(evidence_line(t, e));
        }
        card = card.child(from);
    }
    look::brackets_wide(t, appear(card.child(body).child(foot), reduced))
}

struct SizeReading {
    kept: u64,
    budget: u64,
    with: Option<u64>,
}

fn size_of(k: &KeepState) -> Option<SizeReading> {
    Some(SizeReading {
        kept: k.size.kept?,
        budget: k.size.budget?,
        with: k.size.with_current,
    })
}

fn size_row(t: &Tokens, r: &SizeReading) -> El {
    let number = format!(
        "{} of {} bytes",
        onboard::number(r.kept),
        onboard::number(r.budget)
    );
    let m = console::Meter::of(r.kept as f64, r.budget as f64);
    let mut out = col()
        .key("welcome/block/size")
        .w_full()
        .gap(space::S)
        .child(
            col()
                .key("welcome/block/meter")
                .role("group")
                .label(format!("Start block size, {number}"))
                .w_full()
                .gap(space::S)
                .child(look::ticks_of(t, m.share))
                .child(
                    text(look::caps(&number))
                        .font(look::TINY)
                        .color(t.muted)
                        .nowrap()
                        .a11y_hidden(),
                ),
        );
    if let Some(with) = r.with.filter(|w| *w != r.kept) {
        let mut line = format!("With this rule {} bytes", onboard::number(with));
        if with > r.budget {
            line.push_str(", over the cap");
        }
        line.push('.');
        out = out.child(
            text(line)
                .key("welcome/block/with")
                .font(look::NOTE)
                .color(t.faint)
                .wrap()
                .w_full(),
        );
    }
    out
}

fn block_text(t: &Tokens, text_of: Option<&str>) -> El {
    match text_of.map(str::trim_end).filter(|b| !b.is_empty()) {
        Some(b) => text(b.to_owned())
            .key("welcome/block/text")
            .font(look::OUT)
            .color(t.text)
            .wrap()
            .w_full(),
        None => text("Rules you keep appear here.".to_owned())
            .key("welcome/block/text")
            .font(look::OUT)
            .color(t.faint)
            .wrap()
            .w_full(),
    }
}

fn block_card(t: &Tokens, text_of: Option<&str>, size: Option<&SizeReading>) -> El {
    look::out(t)
        .key("welcome/block")
        .role("group")
        .label("Start block")
        .gap(space::S)
        .child(
            text("Start block".to_owned())
                .font(ty::HEADING)
                .color(t.text)
                .a11y_hidden(),
        )
        .children(size.map(|r| size_row(t, r)))
        .child(block_text(t, text_of))
}

fn block_panel(t: &Tokens, w: &Welcome) -> Option<El> {
    let k = &w.keep;
    if w.earlier() || w.keep_done() || w.step != Step::Keep || k.failed.is_some() {
        return None;
    }
    k.waiting.as_ref()?;
    let size = size_of(k);
    let field = col()
        .w_full()
        .min_h(space::WELCOME_FIELD_MAX)
        .max_h(space::WELCOME_FIELD_MAX)
        .px(look::OUT_PX)
        .py(look::OUT_PY)
        .fill(t.well)
        .scroll(ScrollSpec::default())
        .scroll_edge_fade(space::SCROLL_FADE)
        .child(block_text(t, w.start_block.as_deref()));
    Some(
        look::panel(t)
            .key("welcome/block")
            .role("group")
            .label("Start block")
            .w_full()
            .child(panel_head_row(
                t,
                "welcome/block/head",
                "Start block",
                Some(head_aside(t, "Next session", None)),
            ))
            .child(field)
            .children(size.map(|r| {
                col()
                    .w_full()
                    .px(look::OUT_PX)
                    .py(look::OUT_PY)
                    .border_sides([space::HAIRLINE, 0.0, 0.0, 0.0], t.edge)
                    .child(size_row(t, &r))
            })),
    )
}

fn keep_evidence(t: &Tokens, w: &Welcome, reduced: bool) -> El {
    let k = &w.keep;
    if let Some(why) = &k.failed {
        return state::notice(
            t,
            "welcome/keep/failed",
            Tone::Bad,
            why,
            Some(
                btn(t, "welcome/keep/retry", "Try again", Tier::Quiet)
                    .build()
                    .on_press(|s: &mut State| {
                        s.welcome_retry_keep();
                    }),
            ),
        );
    }
    let Some(waiting) = &k.waiting else {
        return el();
    };
    let Some(current) = k.current() else {
        let words = keep_words(w);
        return col().w_full().gap(space::L).child(state::block(
            t,
            "welcome/keep",
            EmptyKind::Cleared,
            Some(Preview::Rows(2)),
            words.headline.trim_end_matches('.'),
            Some(&words.sentence),
            None,
            BlockSize::Compact,
        ));
    };
    col()
        .key("welcome/keep/queue-column")
        .w_full()
        .gap(space::S)
        .child(rule_card(t, w, current, reduced))
        .child(queue_chips(t, waiting, k.shown()))
}

const CHIPS_SHOWN: usize = 4;

fn queue_chip(t: &Tokens, key: String, title: &str, current: bool) -> El {
    row()
        .key(key)
        .role("group")
        .label(if current {
            format!("{title}, on screen")
        } else {
            title.to_owned()
        })
        .h(space::WELCOME_SEGMENT)
        .px(look::CHIP_PX)
        .gap(space::S)
        .center_y()
        .grow(1.0)
        .min_w(0.0)
        .fill(t.frame)
        .border(space::HAIRLINE, if current { t.text } else { t.edge })
        .child(look::dot_off(t))
        .child(
            text(look::caps(title))
                .font(look::CHIP)
                .color(if current { t.text } else { t.faint })
                .truncate()
                .min_w(0.0)
                .a11y_hidden(),
        )
}

fn queue_chips(t: &Tokens, waiting: &[Waiting], at: usize) -> El {
    let names: Vec<String> = waiting.iter().map(|r| r.title.clone()).collect();
    let mut chips = row()
        .key("welcome/keep/queue")
        .role("group")
        .label(format!("Waiting: {}", onboard::list(&names)))
        .w_full()
        .gap(space::S)
        .center_y();
    let from = (at + 1).saturating_sub(CHIPS_SHOWN);
    for (n, r) in waiting.iter().enumerate().skip(from).take(CHIPS_SHOWN) {
        chips = chips.child(queue_chip(
            t,
            format!("welcome/keep/queue/{}", r.id),
            &r.title,
            n == at,
        ));
    }
    if waiting.len() > from + CHIPS_SHOWN {
        chips = chips.child(
            text(format!("+{}", waiting.len() - from - CHIPS_SHOWN))
                .key("welcome/keep/queue/more")
                .font(ty::BODY_NUMBER)
                .color(t.muted)
                .nowrap(),
        );
    }
    chips
}

fn rest_action(t: &Tokens, w: &Welcome) -> Option<El> {
    let k = &w.keep;
    let n = k.waiting.as_ref().map_or(0, Vec::len);
    (w.step == Step::Keep && n >= 2 && k.rest.is_none()).then(|| {
        btn(
            t,
            "welcome/keep/rest",
            format!("Keep all {n}"),
            Tier::Secondary,
        )
        .outlined()
        .console()
        .enabled(w.rest_offered())
        .writes()
        .build()
        .w(look::LEAVE_W)
        .on_press(|s: &mut State| {
            s.welcome_keep_rest();
        })
    })
}

fn docs_action(t: &Tokens, w: &Welcome) -> Option<El> {
    (w.step == Step::Done).then(|| {
        btn(t, "welcome/docs", "Read the docs", Tier::Secondary)
            .outlined()
            .console()
            .build()
            .w(look::LEAVE_W)
            .on_press(|s: &mut State| {
                s.welcome_read_docs();
            })
    })
}

fn rest_sentence(w: &Welcome) -> Option<String> {
    let k = &w.keep;
    let rest = k.rest.as_ref()?;
    let waiting = k.waiting.as_deref().unwrap_or_default();
    let titles = |list: &[String]| list.join(", ");
    Some(match &rest.phase {
        Rest::Asking => {
            let all: Vec<String> = rest.titles.iter().map(|(_, t)| t.clone()).collect();
            format!("Keep {} rules: {}", all.len(), titles(&all))
        }
        Rest::Keeping => {
            let all: Vec<String> = rest.titles.iter().map(|(_, t)| t.clone()).collect();
            let kept = rest.kept(waiting).len();
            format!(
                "Keeping {} rules, {} kept so far: {}",
                all.len(),
                kept,
                titles(&all)
            )
        }
        Rest::Stopped(why) => {
            let kept = rest.kept(waiting);
            let left: Vec<String> = rest.left(waiting).into_iter().map(|(_, t)| t).collect();
            let mut line = String::new();
            if kept.is_empty() {
                line.push_str("Nothing was kept. ");
            } else {
                line.push_str(&format!("Kept {}. ", onboard::list(&kept)));
            }
            line.push_str(&format!(
                "Stopped at {}: {}.",
                left.first().map_or("the next rule", String::as_str),
                why.trim_end_matches('.')
            ));
            if left.len() > 1 {
                line.push_str(&format!(" Still waiting: {}.", titles(&left[1..])));
            }
            line
        }
    })
}

fn rest_line(t: &Tokens, w: &Welcome, margin: f32) -> Option<El> {
    let k = &w.keep;
    let rest = k.rest.as_ref()?;
    let sentence = rest_sentence(w)?;
    let waiting = k.waiting.as_deref().unwrap_or_default();
    let n = rest.left(waiting).len();
    let cancel = btn(t, "welcome/keep/rest/cancel", "Cancel", Tier::Quiet)
        .enabled(!k.keeping_rest())
        .build()
        .on_press(|s: &mut State| {
            s.welcome_keep_rest_cancel();
        });
    let (key, label) = match &rest.phase {
        Rest::Stopped(_) => ("welcome/keep/rest/retry", "Try again".to_owned()),
        _ => ("welcome/keep/rest/go", format!("Keep {n}")),
    };
    let go = btn(t, key, label, Tier::Secondary)
        .running(k.keeping_rest())
        .writes()
        .build()
        .on_press(|s: &mut State| {
            s.welcome_keep_rest_go();
        });
    Some(
        row()
            .key("welcome/keep/rest-line")
            .role("group")
            .label(sentence.clone())
            .w_full()
            .px(margin)
            .py(space::M)
            .gap(space::M)
            .center_y()
            .fill(t.frame)
            .border_sides([space::HAIRLINE, 0.0, 0.0, 0.0], t.edge)
            .child(
                text(sentence)
                    .key("welcome/keep/rest-text")
                    .font(ty::BODY)
                    .color(t.text)
                    .wrap()
                    .grow(1.0)
                    .min_w(0.0)
                    .a11y_hidden(),
            )
            .child(cancel)
            .child(go),
    )
}

fn change_word(change: &str) -> &'static str {
    match change {
        "write" => "New",
        "replace" => "Replaced",
        _ => "Unchanged",
    }
}

fn shorten(s: &State, shown: &str) -> String {
    match s
        .dirs
        .user_home
        .as_deref()
        .and_then(std::path::Path::to_str)
    {
        Some(home) if !home.is_empty() => shown.replace(&format!("{home}/"), "~/"),
        _ => shown.to_owned(),
    }
}

fn hook_rows(json: &str) -> Option<Vec<(String, String)>> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let mut rows = Vec::new();
    for (event, entries) in v.get("hooks")?.as_object()? {
        for entry in entries.as_array()? {
            let inner: Vec<&serde_json::Value> = match entry.get("hooks").and_then(|h| h.as_array())
            {
                Some(hooks) => hooks.iter().collect(),
                None => vec![entry],
            };
            for hook in inner {
                let what = hook
                    .get("command")
                    .and_then(|c| c.as_str())
                    .map_or_else(|| hook.to_string(), str::to_owned);
                rows.push((event.clone(), what));
            }
        }
    }
    (!rows.is_empty()).then_some(rows)
}

fn entries_block(t: &Tokens, s: &State, key: String, caption: &str, json: &str) -> El {
    let rows = hook_rows(json).map(|rows| {
        rows.into_iter()
            .map(|(event, what)| (event, shorten(s, &what)))
            .collect::<Vec<_>>()
    });
    let label = match &rows {
        Some(rows) => rows
            .iter()
            .map(|(event, what)| format!("{event}: {what}"))
            .collect::<Vec<_>>()
            .join("; "),
        None => json.split_whitespace().collect::<Vec<_>>().join(" "),
    };
    let mut inset = col()
        .w_full()
        .padding(space::M)
        .gap(space::S)
        .fill(t.well)
        .border(space::HAIRLINE, t.edge);
    match rows {
        Some(rows) => {
            for (event, what) in rows {
                inset = inset.child(
                    col()
                        .w_full()
                        .gap(space::TIGHT)
                        .child(text(event).font(look::NOTE).color(t.faint).a11y_hidden())
                        .child(
                            text(what)
                                .font(look::OUT_SMALL)
                                .color(t.text)
                                .wrap()
                                .wrap_anywhere()
                                .w_full()
                                .min_w(0.0)
                                .a11y_hidden(),
                        ),
                );
            }
        }
        None => {
            inset = inset.child(
                text(shorten(s, json.trim_end()))
                    .font(ty::MONO)
                    .color(t.text)
                    .wrap()
                    .wrap_anywhere()
                    .w_full()
                    .min_w(0.0)
                    .a11y_hidden(),
            );
        }
    }
    col()
        .key(key)
        .role("group")
        .label(format!("{caption}: {label}"))
        .w_full()
        .gap(space::XS)
        .child(
            text(caption.to_owned())
                .font(ty::CAPTION)
                .color(t.muted)
                .a11y_hidden(),
        )
        .child(inset)
}

struct HookLine {
    path: String,
    word: &'static str,
    tone: Option<Tone>,
}

fn hook_line(s: &State, w: &Welcome, i: usize, a: &AgentPlan, f: &onboard::HookFile) -> HookLine {
    let on = w.agent_ticks.get(i).copied().unwrap_or(false);
    let done = w.delivered.as_ref();
    let removed = w.hooks_removed.contains(&a.agent);
    let (word, tone) = match done {
        _ if !on => ("Left out", None),
        Some(_) if removed => ("Removed", None),
        Some(d) if d.written.contains(&f.path) => ("Written", Some(Tone::Ok)),
        Some(_) => ("Unchanged", None),
        None => match change_word(&f.change) {
            "Replaced" => ("Replaced", Some(Tone::Warn)),
            word => (word, None),
        },
    };
    HookLine {
        path: shorten(s, &f.path),
        word,
        tone,
    }
}

fn out_line(s: &State, w: &Welcome, path: &str) -> HookLine {
    HookLine {
        path: shorten(s, path),
        word: if w.delivered.is_some() {
            "Taken out"
        } else {
            "Comes out"
        },
        tone: Some(Tone::Warn),
    }
}

fn hook_cells(t: &Tokens, on: bool, lines: &[HookLine]) -> El {
    let mut files = col().grow(1.0).min_w(0.0).gap(space::S);
    for l in lines {
        files = files.child(
            row()
                .w_full()
                .gap(space::M)
                .center_y()
                .child(
                    text(l.path.clone())
                        .font(look::OUT_SMALL)
                        .color(if on { t.text } else { t.faint })
                        .wrap()
                        .wrap_anywhere()
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(
                    row()
                        .w(space::WELCOME_STATE_W)
                        .gap(space::S)
                        .center_y()
                        .child(match l.tone {
                            Some(tone) => look::dot(t, tone),
                            None => look::dot_off(t),
                        })
                        .child(
                            text(look::caps(l.word))
                                .font(look::TINY)
                                .color(t.muted)
                                .nowrap()
                                .a11y_hidden(),
                        ),
                ),
        );
    }
    files
}

fn hooks_head(t: &Tokens) -> El {
    let cell = |words: &str| {
        text(look::caps(words))
            .font(look::TINY)
            .color(t.faint)
            .a11y_hidden()
    };
    row()
        .key("welcome/hooks/head")
        .w_full()
        .px(look::TABLE_PX)
        .py(look::TABLE_PY)
        .gap(space::M)
        .center_y()
        .fill(t.canvas)
        .border_sides([0.0, 0.0, space::HAIRLINE, 0.0], t.edge)
        .child(el().w(look::BOX))
        .child(cell("Agent").w(space::WELCOME_AGENT_W))
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .gap(space::M)
                .child(cell("File").grow(1.0).min_w(0.0))
                .child(cell("State").w(space::WELCOME_STATE_W)),
        )
}

fn entries_count_words(n: usize) -> String {
    if n == 1 {
        "Show 1 entry".to_owned()
    } else {
        format!("Show {n} entries")
    }
}

fn hook_label(a: &AgentPlan, hr: HookRow) -> String {
    match hr {
        HookRow::File(_, n) => match a.files[n].profile.as_deref() {
            Some(p) => format!("{}, {p}", a.name),
            None => a.name.clone(),
        },
        _ => a.name.clone(),
    }
}

fn hook_row(
    t: &Tokens,
    s: &State,
    w: &Welcome,
    flat: usize,
    hr: HookRow,
    (first, last): (bool, bool),
) -> El {
    let PlanState::Ready(agents) = &w.plan else {
        return el();
    };
    let i = hr.agent();
    let a = &agents[i];
    let on = w.agent_ticks.get(i).copied().unwrap_or(false);
    let done = w.delivered.is_some();
    let sessions = onboard::plural(a.sessions, "session", "sessions");
    let name = hook_label(a, hr);
    let lines: Vec<HookLine> = match hr {
        HookRow::File(_, n) => vec![hook_line(s, w, i, a, &a.files[n])],
        HookRow::Out(_, n) => vec![out_line(s, w, &a.removes[n])],
        HookRow::Bare(_) => Vec::new(),
    };
    let ink = if on { t.text } else { t.faint };
    let cells = row()
        .w_full()
        .gap(space::M)
        .child(tick_box(t, on))
        .child(
            row()
                .w(space::WELCOME_AGENT_W)
                .gap(look::WORKS_GAP)
                .child(look::agent_mark(t, &a.agent, ink, look::MARK_SMALL))
                .child(
                    text(name.clone())
                        .font(look::FACT)
                        .color(ink)
                        .truncate()
                        .grow(1.0)
                        .min_w(0.0)
                        .a11y_hidden(),
                ),
        )
        .child(hook_cells(t, on, &lines));
    let open = w.entries_open.get(flat).copied().unwrap_or(false);
    let entries = match hr {
        HookRow::File(_, n) => a.files[n].added() + a.files[n].taken(),
        _ => 0,
    };
    let link = !done && entries > 0;
    let mut main = col()
        .key(format!("welcome/hooks/{flat}"))
        .role("checkbox")
        .label(format!("{name}, {sessions}"))
        .checked(on)
        .w_full()
        .px(look::TABLE_PX)
        .pt(look::TABLE_PY - space::TIGHT)
        .pb(if link { 0.0 } else { look::TABLE_PY })
        .child(cells);
    if !done {
        main = main
            .hit()
            .hover_fill(t.raised)
            .on_press(move |s: &mut State| {
                s.welcome_toggle_agent(i);
            });
    }
    let mut out = col()
        .key(format!("welcome/hooks/{flat}/row"))
        .w_full()
        .border_sides(
            [0.0, 0.0, if last { 0.0 } else { space::HAIRLINE }, 0.0],
            t.edge,
        )
        .child(console::quick(console::focusable(main, t)));
    let indent = look::TABLE_PX + look::BOX + space::M + space::WELCOME_AGENT_W + space::M;
    let action = if done {
        let id = a.agent.clone();
        let idle = w.undoing.is_none();
        let running = matches!(&w.undoing, Some((_, crate::welcome::Undo::Hooks(x))) if *x == id);
        let chosen = w.delivered.as_ref().is_some_and(|d| d.agents.contains(&id));
        (first && chosen && !w.hooks_removed.contains(&id)).then(|| {
            undo_button(
                t,
                format!("welcome/hooked/{id}/remove"),
                "Remove hooks",
                running,
                idle,
            )
            .flush()
            .build()
            .on_press(move |s: &mut State| {
                s.welcome_remove_hooks(&id);
            })
        })
    } else if entries > 0 {
        let label = if open {
            "Hide entries".to_owned()
        } else {
            entries_count_words(entries)
        };
        let words = look::caps(&label);
        Some(console::quick(console::focusable(
            row()
                .key(format!("welcome/hooks/{flat}/entries"))
                .role("button")
                .label(label)
                .hit()
                .py(space::TIGHT)
                .child(
                    text(words)
                        .font(look::TINY)
                        .color(t.faint)
                        .nowrap()
                        .a11y_hidden(),
                )
                .on_press(move |s: &mut State| {
                    s.welcome_toggle_entries(flat);
                }),
            t,
        )))
    } else {
        None
    };
    if let Some(action) = action {
        out = out.child(
            row()
                .w_full()
                .pl(indent)
                .pr(space::L)
                .pb(if link { space::XS } else { space::S })
                .child(action),
        );
    }
    if let (true, HookRow::File(_, n)) = (open && !done, hr) {
        let f = &a.files[n];
        let mut shown = col()
            .key(format!("welcome/hooks/{flat}/files"))
            .w_full()
            .pl(indent)
            .pr(space::L)
            .pb(space::M)
            .gap(space::S);
        if let Some(lines) = &f.lines {
            shown = shown.child(entries_block(
                t,
                s,
                format!("welcome/hooks/{flat}/adds"),
                "Adds or replaces",
                lines,
            ));
        }
        if let Some(gone) = &f.removes {
            shown = shown.child(entries_block(
                t,
                s,
                format!("welcome/hooks/{flat}/takes"),
                "Takes out",
                gone,
            ));
        }
        out = out.child(shown);
    }
    out
}

fn hooks_table(t: &Tokens, s: &State, w: &Welcome) -> El {
    let mut table = look::panel(t)
        .key("welcome/hooks")
        .role("group")
        .label("Hooks")
        .w_full()
        .child(hooks_head(t));
    let gone: Vec<HookLine> = w
        .delivered
        .iter()
        .flat_map(|d| d.removed.iter())
        .map(|p| HookLine {
            path: shorten(s, p),
            word: "Taken out",
            tone: Some(Tone::Warn),
        })
        .collect();
    let rows = w.hook_rows();
    let count = rows.len();
    let mut seen: Vec<usize> = Vec::new();
    for (flat, hr) in rows.into_iter().enumerate() {
        let i = hr.agent();
        let first = !seen.contains(&i);
        seen.push(i);
        let last = if gone.is_empty() {
            flat + 1 == count
        } else {
            false
        };
        table = table.child(hook_row(t, s, w, flat, hr, (first, last)));
    }
    if !gone.is_empty() {
        table = table.child(
            row()
                .key("welcome/delivered/gone")
                .w_full()
                .px(look::TABLE_PX)
                .py(look::TABLE_PY)
                .gap(space::M)
                .child(el().w(look::BOX))
                .child(
                    text("Folders you left out".to_owned())
                        .font(look::FACT)
                        .color(t.faint)
                        .wrap()
                        .w(space::WELCOME_AGENT_W),
                )
                .child(hook_cells(t, false, &gone)),
        );
    }
    table
}

fn deliver_evidence(t: &Tokens, s: &State, w: &Welcome, _reduced: bool) -> El {
    match &w.plan {
        PlanState::Idle | PlanState::Loading => el(),
        PlanState::Failed(why) => state::notice(
            t,
            "welcome/deliver/failed",
            Tone::Bad,
            &first_line(why),
            Some(
                btn(t, "welcome/deliver/retry", "Try again", Tier::Quiet)
                    .build()
                    .on_press(|s: &mut State| {
                        s.welcome_retry_plan();
                    }),
            ),
        ),
        PlanState::Ready(agents) if agents.is_empty() => state::block(
            t,
            "welcome/deliver",
            EmptyKind::NotHereYet,
            Some(Preview::Rows(2)),
            "No agent to hook",
            Some("Cyber found no agent it can add hooks to."),
            None,
            BlockSize::Compact,
        ),
        PlanState::Ready(_) => col()
            .w_full()
            .child(hooks_table(t, s, w))
            .children(hook_seen_row(t, s, w)),
    }
}

fn hook_seen_row(t: &Tokens, s: &State, w: &Welcome) -> Option<El> {
    if !w.hooks_done() {
        return None;
    }
    let reduced = s.home_view.reduce_motion.get();
    let (words, time, seen) = match onboard::latest_seen(&w.seen) {
        Some(latest) => (
            onboard::session_started(latest.rules),
            onboard::ago(OffsetDateTime::now_utc(), latest.at),
            true,
        ),
        None => (
            onboard::waiting_for_session(&w.hooked_agents()),
            "waiting".to_owned(),
            false,
        ),
    };
    let dot = if seen {
        look::dot(t, Tone::Ok)
    } else if reduced {
        look::dot_off(t)
    } else {
        look::dot_off(t).looping(LoopSpec::opacity(
            f64::from(motion::LIVE.pulse),
            0.0,
            motion::LIVE.dim,
            1.0,
        ))
    };
    let live = row()
        .key("welcome/hooks/live")
        .role("group")
        .label(if seen {
            format!("{words} {time}")
        } else {
            words.clone()
        })
        .w_full()
        .mt(look::LIVE_TOP)
        .px(look::LIVE_PX)
        .py(look::LIVE_PY)
        .gap(space::M)
        .center_y()
        .border(space::HAIRLINE, if seen { t.edge } else { t.edge_strong });
    let live = if seen {
        live.fill(t.frame)
    } else {
        live.border_dash(3.0, 3.0)
    };
    let live = live
        .child(dot)
        .child(
            text(words)
                .font(look::FACT)
                .color(if seen { t.text } else { t.muted })
                .wrap()
                .grow(1.0)
                .min_w(0.0)
                .a11y_hidden(),
        )
        .child(
            text(look::caps(&time))
                .font(look::LIVE_TIME)
                .color(t.faint)
                .nowrap()
                .a11y_hidden(),
        );
    Some(if reduced {
        live.transition(Transition::none())
    } else {
        live.transition(Transition::offset(0.0, motion::LIVE.shift).combined(Transition::opacity()))
            .transition_motion(
                tween(motion::LIVE.enter, Easing::ENTER),
                tween(motion::APPEAR.fade, Easing::EASE_IN),
            )
    })
}

fn command_line(t: &Tokens, key: &str, command: &str) -> El {
    let copy = command.to_owned();
    row()
        .key(key.to_owned())
        .w_full()
        .gap(space::S)
        .center_y()
        .child(
            text(command.to_owned())
                .font(ty::MONO)
                .color(t.text)
                .grow(1.0)
                .min_w(0.0)
                .wrap_anywhere(),
        )
        .child(
            btn(t, format!("{key}/copy"), "Copy", Tier::Quiet)
                .compact()
                .build()
                .on_press(move |_: &mut State, tx: &mut Tx| tx.copy(copy.clone())),
        )
}

fn day_strip(t: &Tokens, hour: Option<usize>) -> El {
    let mut ticks = row().w_full().gap(look::TICK_GAP);
    for h in 0..24 {
        let tick = el().grow(1.0).h(look::TICK_H);
        ticks = ticks.child(if hour == Some(h) {
            tick.fill(t.text).child(look::outline(t.text))
        } else {
            tick.fill(t.meter_track)
        });
    }
    let mut marks = row().w_full().justify_between();
    for label in ["00", "06", "12", "18", "24"] {
        marks = marks.child(text(label.to_owned()).font(look::TINY).color(t.faint));
    }
    col()
        .key("welcome/night/day")
        .role("group")
        .label("The hour the run starts, on a 24-hour day")
        .w_full()
        .gap(look::DAY_GAP)
        .child(ticks.a11y_hidden())
        .child(marks.a11y_hidden())
}

fn step_cell(t: &Tokens, key: &str, glyph: &str, label: &str, minutes: i32, first: bool) -> El {
    console::quick(console::focusable(
        row()
            .key(key.to_owned())
            .role("button")
            .label(label.to_owned())
            .w(look::STEPPER_W)
            .grow(1.0)
            .center()
            .hit()
            .hover_fill(t.raised)
            .border_sides(
                [if first { 0.0 } else { space::HAIRLINE }, 0.0, 0.0, 0.0],
                t.edge,
            )
            .child(
                text(glyph.to_owned())
                    .font(look::STEPPER)
                    .color(t.muted)
                    .nowrap()
                    .a11y_hidden(),
            )
            .on_press(move |s: &mut State| {
                s.welcome_night_step(minutes);
            }),
        t,
    ))
}

fn zone_cell(t: &Tokens) -> El {
    col()
        .key("welcome/night/zone")
        .role("group")
        .label(format!("Time zone {}", crate::welcome::time_zone()))
        .px(look::ZONE_PX)
        .gap(space::S)
        .justify_center()
        .border_sides([0.0, 0.0, 0.0, space::HAIRLINE], t.edge)
        .child(
            text(look::caps("Time zone"))
                .font(look::TINY)
                .color(t.faint)
                .nowrap()
                .a11y_hidden(),
        )
        .child(
            text(crate::welcome::time_zone())
                .font(look::ZONE)
                .color(t.muted)
                .nowrap()
                .a11y_hidden(),
        )
}

fn schedule_evidence(t: &Tokens, _s: &State, w: &Welcome) -> El {
    let time = look::clock(
        t,
        text_input(&w.night, look::CLOCK)
            .key("welcome/night/input")
            .label("Nightly run time")
            .color(t.text)
            .placeholder(crate::welcome::DEFAULT_NIGHT, t.faint)
            .single_line()
            .on_edit_opt(edit_access(|s: &mut State| s.welcome_night())),
        col()
            .key("welcome/night/stepper")
            .border_sides([0.0, 0.0, 0.0, space::HAIRLINE], t.edge)
            .child(step_cell(
                t,
                "welcome/night/up",
                "\u{25b2}",
                "Later by 15 minutes",
                crate::welcome::NIGHT_STEP,
                true,
            ))
            .child(step_cell(
                t,
                "welcome/night/down",
                "\u{25bc}",
                "Earlier by 15 minutes",
                -crate::welcome::NIGHT_STEP,
                false,
            )),
        zone_cell(t),
    );
    col()
        .w_full()
        .gap(space::L)
        .children(w.scheduled.as_ref().map(|at| schedule_set(t, w, at)))
        .child(
            row()
                .key("welcome/night")
                .role("group")
                .label("Time")
                .w_full()
                .child(time),
        )
        .child(day_strip(
            t,
            w.night_valid()
                .then(|| {
                    w.night_time()
                        .split(':')
                        .next()
                        .and_then(|h| h.parse().ok())
                })
                .flatten(),
        ))
}

fn done_next(w: &Welcome) -> [(String, String); 3] {
    let hooked: Vec<String> = w
        .delivered
        .iter()
        .flat_map(|d| d.chosen.iter())
        .map(|a| agent_name(a))
        .collect();
    let first = if hooked.is_empty() {
        (
            "Add hooks from Home.".to_owned(),
            "Its Hooks tab lists each agent.".to_owned(),
        )
    } else {
        (
            format!("Start a session in {}.", onboard::list(&hooked)),
            match w.keep.kept {
                0 => "It begins with the rules you keep.".to_owned(),
                1 => "It begins with the 1 rule you kept.".to_owned(),
                n => format!("It begins with the {n} rules you kept."),
            },
        )
    };
    let second = if w.scheduled.is_some() {
        (
            "Check Needs you each morning.".to_owned(),
            "New drafts from the night wait there.".to_owned(),
        )
    } else {
        (
            "Check Needs you for new drafts.".to_owned(),
            "Drafts you leave for later wait there.".to_owned(),
        )
    };
    let third = (
        "Change anything in Settings.".to_owned(),
        "Agents, hooks and the nightly time.".to_owned(),
    );
    [first, second, third]
}

fn done_evidence(t: &Tokens, w: &Welcome) -> El {
    let mut list = look::panel(t)
        .key("welcome/done/next")
        .role("list")
        .label("What to do next")
        .w_full();
    let items = done_next(w);
    let count = items.len();
    for (i, (title, body)) in items.into_iter().enumerate() {
        list = list.child(
            row()
                .key(format!("welcome/done/next/{i}"))
                .role("listitem")
                .label(format!("{title} {body}"))
                .w_full()
                .px(look::NEXT_PX)
                .py(look::NEXT_PY)
                .gap(look::NEXT_GAP)
                .fill(t.frame)
                .border_sides(
                    [
                        0.0,
                        0.0,
                        if i + 1 < count { space::HAIRLINE } else { 0.0 },
                        0.0,
                    ],
                    t.edge,
                )
                .child(
                    text(format!("{:02}", i + 1))
                        .font(look::NEXT_NUMBER)
                        .color(t.faint)
                        .nowrap()
                        .w(look::NEXT_NUM_W)
                        .a11y_hidden(),
                )
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(space::TIGHT)
                        .child(
                            text(title)
                                .font(look::NEXT_TITLE)
                                .color(t.text)
                                .wrap()
                                .a11y_hidden(),
                        )
                        .child(
                            text(body)
                                .font(look::NEXT_BODY)
                                .color(t.muted)
                                .wrap()
                                .a11y_hidden(),
                        ),
                ),
        );
    }
    col().w_full().child(list)
}

fn undo_button<'a>(
    t: &'a Tokens,
    key: String,
    label: &str,
    running: bool,
    enabled: bool,
) -> Button<'a> {
    btn(t, key, label, Tier::Quiet)
        .compact()
        .running(running)
        .enabled(enabled)
        .writes()
}

fn earlier_evidence(t: &Tokens) -> El {
    state::block(
        t,
        "welcome/earlier",
        EmptyKind::Cleared,
        Some(Preview::Rows(2)),
        "Done earlier",
        Some("Cyber keeps what it found, so there is nothing to redo."),
        None,
        BlockSize::Compact,
    )
}

fn stays_line(files: u64, left: bool) -> String {
    let stays = if files == 1 {
        "Its 1 session stays in the index".to_owned()
    } else {
        format!("Its {} sessions stay in the index", onboard::number(files))
    };
    if left {
        format!("Left out from now on. {stays}")
    } else {
        stays
    }
}

fn agents_done_evidence(t: &Tokens, w: &Welcome) -> El {
    let Probe::Ready(d) = &w.detect else {
        return el();
    };
    let idle = w.undoing.is_none();
    let mut rows = console::inset(t)
        .key("welcome/agents")
        .w_full()
        .gap(space::TIGHT);
    for (i, (agent, folder)) in d.folders().into_iter().enumerate() {
        if !w.ticks.get(i).copied().unwrap_or(false) {
            continue;
        }
        let name = agent_name(&agent.tool);
        let shown = if folder.profile.is_empty() || folder.profile == "default" {
            name
        } else {
            format!("{name}, {}", folder.profile)
        };
        let left = w.left_out.contains(&folder.path);
        let caption = stays_line(folder.files, left);
        let running =
            matches!(&w.undoing, Some((_, crate::welcome::Undo::LeaveOut(f))) if *f == folder.path);
        let path = folder.path.clone();
        let action = if left {
            None
        } else {
            Some(
                undo_button(
                    t,
                    format!("welcome/read/{i}/leave-out"),
                    "Leave out from now on",
                    running,
                    idle,
                )
                .build()
                .on_press(move |s: &mut State| {
                    s.welcome_leave_out(&path);
                }),
            )
        };
        rows = rows.child(
            row()
                .key(format!("welcome/read/{i}"))
                .role("group")
                .label(format!("{shown}. {caption}"))
                .w_full()
                .min_h(space::WELCOME_ROW)
                .px(space::S)
                .gap(space::M)
                .center_y()
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(space::TIGHT)
                        .child(text(shown).font(ty::ROW).color(t.text).a11y_hidden())
                        .child(
                            text(caption)
                                .font(ty::CAPTION)
                                .color(t.muted)
                                .wrap()
                                .a11y_hidden(),
                        ),
                )
                .children(action),
        );
    }
    col().w_full().gap(space::L).child(rows)
}

fn keep_done_evidence(t: &Tokens, w: &Welcome) -> El {
    let k = &w.keep;
    let idle = w.undoing.is_none();
    let mut rows = console::inset(t)
        .key("welcome/decided")
        .w_full()
        .gap(space::S);
    for d in &k.decided {
        let (word, label, tone) = match d.verdict {
            Verdict::Kept => ("Kept", "Undo", Tone::Ok),
            Verdict::Dismissed => ("Dismissed", "Restore", Tone::Warn),
        };
        let running = matches!(&w.undoing, Some((_, u)) if match u {
            crate::welcome::Undo::TakeBack(id) | crate::welcome::Undo::Restore { id, .. } => *id == d.id,
            _ => false,
        });
        let id = d.id.clone();
        rows = rows.child(
            row()
                .key(format!("welcome/decided/{}", d.id))
                .role("group")
                .label(format!("{}. {}. {word}", d.title, d.rule))
                .w_full()
                .min_h(space::WELCOME_ROW)
                .px(space::S)
                .py(space::S)
                .gap(space::M)
                .center_y()
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(space::TIGHT)
                        .child(
                            text(d.title.clone())
                                .font(ty::ROW)
                                .color(t.text)
                                .wrap()
                                .a11y_hidden(),
                        )
                        .child(
                            text(d.rule.clone())
                                .font(ty::BODY)
                                .color(t.muted)
                                .wrap()
                                .a11y_hidden(),
                        )
                        .child(
                            row()
                                .gap(space::SNUG)
                                .center_y()
                                .child(state::dot(t, tone))
                                .child(
                                    text(word.to_owned())
                                        .font(ty::CAPTION)
                                        .color(t.muted)
                                        .a11y_hidden(),
                                ),
                        ),
                )
                .child(
                    undo_button(
                        t,
                        format!("welcome/decided/{}/undo", d.id),
                        label,
                        running,
                        idle,
                    )
                    .build()
                    .on_press(move |s: &mut State| {
                        s.welcome_undo_rule(&id);
                    }),
                ),
        );
    }
    col()
        .w_full()
        .gap(space::L)
        .child(rows)
        .child(block_card(t, w.start_block.as_deref(), None))
}

fn schedule_set(t: &Tokens, w: &Welcome, at: &str) -> El {
    let running = matches!(&w.undoing, Some((_, crate::welcome::Undo::Schedule)));
    let caption = format!("Every night at {at}, while this Mac is awake.");
    look::panel(t)
        .key("welcome/scheduled")
        .role("group")
        .label(format!("Schedule set. {caption}"))
        .w_full()
        .padding(space::L)
        .gap(space::S)
        .child(
            row()
                .w_full()
                .gap(space::M)
                .center_y()
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(space::TIGHT)
                        .child(
                            text("Schedule set".to_owned())
                                .font(ty::HEADING)
                                .color(t.text)
                                .a11y_hidden(),
                        )
                        .child(
                            text(caption)
                                .font(ty::CAPTION)
                                .color(t.muted)
                                .wrap()
                                .a11y_hidden(),
                        ),
                )
                .child(
                    undo_button(
                        t,
                        "welcome/scheduled/remove".to_owned(),
                        "Remove schedule",
                        running,
                        w.undoing.is_none(),
                    )
                    .build()
                    .on_press(|s: &mut State| {
                        s.welcome_remove_schedule();
                    }),
                ),
        )
}

fn field(t: &Tokens, input: El) -> El {
    input_box(t, 0.0, input).w_full()
}

pub fn sheet(t: &Tokens, s: &State, layer: &mut Vec<El>) {
    let Some(e) = s.welcome_shown().and_then(|w| w.keep.edit.as_ref()) else {
        return;
    };
    let title = field(
        t,
        text_input(&e.title, ty::BODY)
            .key("welcome/edit/title")
            .label("Rule title")
            .color(t.text)
            .placeholder("A short name", t.faint)
            .single_line()
            .on_edit_opt(edit_access(|s: &mut State| s.welcome_edit_title())),
    );
    let rule = col()
        .w_full()
        .min_h(RULE_FIELD_H)
        .padding(space::M)
        .radius(space::CORNER)
        .continuous_corners()
        .fill(t.well)
        .border(space::HAIRLINE, t.edge_strong)
        .focus_within_ring(space::FOCUS_WEIGHT, space::FOCUS_OFFSET, t.text)
        .child(
            text_input(&e.rule, ty::BODY)
                .key("welcome/edit/rule")
                .label("Rule text")
                .color(t.text)
                .placeholder("What the agent should do", t.faint)
                .return_inserts_newline(true)
                .wrap_anywhere()
                .w_full()
                .on_edit_opt(edit_access(|s: &mut State| s.welcome_edit_rule())),
        );
    let body = col()
        .w_full()
        .gap(space::M)
        .child(text("Title".to_owned()).font(ty::BODY).color(t.muted))
        .child(title)
        .child(text("Rule".to_owned()).font(ty::BODY).color(t.muted))
        .child(rule);
    let cancel = btn(t, "welcome/edit/cancel", "Cancel", Tier::Quiet)
        .build()
        .on_press(|s: &mut State| {
            s.welcome_close_edit();
        });
    let mut keep = screen_primary(t, "welcome/edit/keep", "Keep rule").writes();
    if !e.ready() {
        keep = keep.because("Give the rule a title and some text.");
    }
    let keep = keep.build().on_press(|s: &mut State| {
        s.welcome_decide(How::Edit);
    });
    console::Modal::new("welcome-edit", "Edit rule", body)
        .title("Edit rule")
        .width(SHEET_W)
        .height(console::ModalHeight::Fit)
        .footer(cancel)
        .primary(keep)
        .focus_return("welcome/keep/edit")
        .build(t, layer, |s: &mut State| {
            s.welcome_close_edit();
        });
}
