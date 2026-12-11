use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use rune::{Color, Curve, Easing, El, canvas_with, el, row, text};

use super::console::{self, Label, focusable, quick};
use super::error::{self, AppError};
use super::icons;
use super::ty;
use crate::tokens::{Tokens, space};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Secondary,
    Quiet,
    Destructive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Regular,
    Compact,
}

impl Size {
    pub fn height(self) -> f32 {
        match self {
            Size::Regular => space::CONTROL,
            Size::Compact => space::CONTROL_COMPACT,
        }
    }

    pub fn padding(self) -> f32 {
        match self {
            Size::Regular => space::CONTROL_PX,
            Size::Compact => space::CONTROL_COMPACT_PX,
        }
    }
}

pub struct Button<'a> {
    t: &'a Tokens,
    key: String,
    label: Label,
    tier: Tier,
    primary: bool,
    size: Size,
    running: bool,
    still: bool,
    enabled: bool,
    reason: Option<String>,
    out: bool,
    disclosed: Option<bool>,
    flush: bool,
}

impl<'a> Button<'a> {
    pub fn new(t: &'a Tokens, key: impl Into<String>, label: impl Into<Label>, tier: Tier) -> Self {
        Button {
            t,
            key: key.into(),
            label: label.into(),
            tier,
            primary: false,
            size: Size::Regular,
            running: false,
            still: false,
            enabled: true,
            reason: None,
            out: false,
            disclosed: None,
            flush: false,
        }
    }

    pub(in crate::ui) fn primary(
        t: &'a Tokens,
        key: impl Into<String>,
        label: impl Into<Label>,
    ) -> Self {
        let mut b = Button::new(t, key, label, Tier::Secondary);
        b.primary = true;
        b
    }

    pub fn disclosure(mut self, open: bool) -> Self {
        self.disclosed = Some(open);
        self
    }

    pub fn flush(mut self) -> Self {
        self.flush = true;
        self
    }

    pub fn compact(mut self) -> Self {
        self.size = Size::Compact;
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    pub fn running(mut self, running: bool) -> Self {
        self.running = running;
        self
    }

    pub fn still(mut self) -> Self {
        self.still = true;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn tip(mut self, text: impl Into<String>) -> Self {
        self.reason = Some(text.into());
        self
    }

    pub fn because(mut self, reason: impl Into<String>) -> Self {
        self.enabled = false;
        self.reason = Some(reason.into());
        self
    }

    pub fn out(mut self) -> Self {
        self.out = true;
        self
    }

    pub fn face(&self) -> Face {
        let shown = if self.running {
            "Running".to_owned()
        } else {
            let mut s = self.label.shown();
            if self.out {
                s.push_str(" ↗");
            }
            s
        };
        Face {
            shown,
            name: if self.running {
                format!("{}, running", self.label.name())
            } else {
                self.label.name()
            },
            pressable: self.enabled && !self.running,
        }
    }

    pub fn build(self) -> El {
        let t = self.t;
        let face = self.face();
        let (tier, size, primary) = (self.tier, self.size, self.primary);
        if primary {
            note_primary(&self.key);
        }
        let ink = if self.running {
            t.muted
        } else if !face.pressable {
            t.faint
        } else if primary {
            t.bright_ink
        } else {
            match tier {
                Tier::Quiet => t.muted,
                Tier::Secondary | Tier::Destructive => t.text,
            }
        };

        let mut words = row().center_y().gap(space::XS);
        if self.running {
            words = words.child(spinner(ink, size, self.still));
        }
        let word = text(face.shown.clone())
            .font(ty::TITLE)
            .color(ink)
            .nowrap()
            .a11y_hidden();
        let quiet_live = tier == Tier::Quiet && face.pressable;
        let word = if quiet_live {
            word.group_color(t.text)
        } else {
            word
        };
        words = words.child(word);
        if let Some(open) = self.disclosed {
            let turn = if open {
                std::f32::consts::FRAC_PI_2
            } else {
                0.0
            };
            let reduced = REDUCED.load(Ordering::Relaxed);
            let speed = if reduced {
                0.0
            } else if open {
                crate::tokens::motion::SHEET_IN
            } else {
                crate::tokens::motion::SHEET_OUT
            };
            words = words.child(
                icons::icon(icons::Icon::Chevron, ink, space::DISCLOSURE)
                    .w(space::DISCLOSURE)
                    .h(space::DISCLOSURE)
                    .rotate(turn)
                    .rotate_motion(Curve::tween(speed, Easing::EASE_OUT))
                    .a11y_hidden(),
            );
        }

        let mut b = row()
            .key(self.key)
            .role("button")
            .label(face.name)
            .hit()
            .h(size.height())
            .px(size.padding())
            .radius(space::CORNER)
            .continuous_corners()
            .center();
        if self.flush && tier == Tier::Quiet {
            b = b.ml(-size.padding());
        }
        if let Some(reason) = &self.reason {
            b = b.help(reason.clone());
        }
        if quiet_live {
            b = b.hover_group().child(
                row().center_y().child(words).child(
                    el().pin(Some(0.0), None, Some(0.0), Some(-1.0))
                        .h(space::HAIRLINE)
                        .fill(t.text)
                        .group_opacity(0.0, 1.0)
                        .a11y_hidden(),
                ),
            );
        } else {
            b = b.child(words);
        }

        if !face.pressable {
            let edge = match tier {
                Tier::Quiet => crate::tokens::CLEAR,
                _ => t.edge,
            };
            let b = b.disabled(true).border(1.0, edge);
            return focusable(b, t);
        }
        let b = focusable(b, t);
        let b = match tier {
            _ if primary => b
                .fill(t.bright)
                .border(1.0, t.bright)
                .hover_fill(t.muted)
                .press_fill(t.muted)
                .hover_border(t.muted)
                .press_border(t.bright),
            Tier::Secondary | Tier::Destructive => b
                .border(1.0, t.edge_strong)
                .hover_fill(t.raised)
                .press_fill(t.edge)
                .press_border(t.text),
            Tier::Quiet => b
                .border(1.0, crate::tokens::CLEAR)
                .hover_fill(t.raised)
                .press_fill(t.edge)
                .press_border(t.text),
        };
        quick(b)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Face {
    pub shown: String,
    pub name: String,
    pub pressable: bool,
}

pub fn button(t: &Tokens, key: &str, label: impl Into<Label>, tier: Tier) -> El {
    Button::new(t, key, label, tier).build()
}

pub fn screen_primary<'a>(t: &'a Tokens, key: &str, label: impl Into<Label>) -> Button<'a> {
    Button::primary(t, key, label)
}

pub const SPIN_MS: u128 = 250;

thread_local! {
    static PRIMARIES: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
}

pub fn watch_primaries() {
    PRIMARIES.with(|p| *p.borrow_mut() = Some(Vec::new()));
}

pub fn take_primaries() -> Vec<String> {
    PRIMARIES.with(|p| {
        p.borrow_mut()
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default()
    })
}

fn note_primary(key: &str) {
    PRIMARIES.with(|p| {
        if let Some(keys) = p.borrow_mut().as_mut() {
            keys.push(key.to_owned());
        }
    });
}

static REDUCED: AtomicBool = AtomicBool::new(false);

pub fn reduced_motion() -> bool {
    REDUCED.load(Ordering::Relaxed)
}

pub fn set_reduced_motion(on: bool) {
    REDUCED.store(on, Ordering::Relaxed);
}

pub fn spinner_alphas(millis: u128, reduced: bool) -> [f32; 3] {
    let lit = 1.0;
    let dim = 0.33;
    if !reduced {
        let phase = spinner_phase(millis);
        return std::array::from_fn(|i| if i == phase { lit } else { dim });
    }
    let cycle = (SPIN_MS * 3) as f32;
    let at = (millis as f32 % cycle) / SPIN_MS as f32;
    std::array::from_fn(|i| {
        let d = (at - i as f32).abs();
        let d = d.min(3.0 - d);
        dim + (lit - dim) * (1.0 - d).max(0.0)
    })
}

pub fn spinner_phase(millis: u128) -> usize {
    ((millis / SPIN_MS) % 3) as usize
}

pub fn spinner(ink: Color, size: Size, still: bool) -> El {
    let now = if still {
        0
    } else {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis())
    };
    let alphas = spinner_alphas(now, REDUCED.load(Ordering::Relaxed));
    let h = match size {
        Size::Regular => 10.0,
        Size::Compact => 8.0,
    };
    canvas_with(move |[w, h], _| {
        let tick = (w - 4.0) / 3.0;
        (0..3).fold(rune::Shape::new(), |s, i| {
            let x = i as f32 * (tick + 2.0);
            s.rect([x, 0.0, tick, h], crate::tokens::faded(ink, alphas[i]))
        })
    })
    .size(10.0, h)
    .a11y_hidden()
}

pub fn icon_button(t: &Tokens, key: &str, name: &str, tip: &str, glyph: El) -> El {
    let b = row()
        .key(key.to_owned())
        .role("button")
        .label(name.to_owned())
        .help(tip.to_owned())
        .hit()
        .size(space::ICON_BUTTON, space::ICON_BUTTON)
        .radius(space::CORNER)
        .continuous_corners()
        .center()
        .hover_fill(t.raised)
        .press_fill(t.edge)
        .press_border(t.text)
        .child(glyph.a11y_hidden());
    quick(focusable(b, t))
}

pub fn icon_button_of(t: &Tokens, key: &str, name: &str, tip: &str, icon: icons::Icon) -> El {
    icon_button(t, key, name, tip, icons::icon(icon, t.text, 18.0))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Switch {
    settled: bool,
    writing: Option<bool>,
    queued: Option<bool>,
    error: Option<AppError>,
}

impl Default for Switch {
    fn default() -> Switch {
        Switch::new(false)
    }
}

impl Switch {
    pub fn new(on: bool) -> Switch {
        Switch {
            settled: on,
            writing: None,
            queued: None,
            error: None,
        }
    }

    pub fn shown(&self) -> bool {
        self.queued.or(self.writing).unwrap_or(self.settled)
    }

    pub fn running(&self) -> bool {
        self.writing.is_some()
    }

    pub fn error(&self) -> Option<&AppError> {
        self.error.as_ref()
    }

    pub fn sentence(&self) -> Option<String> {
        self.error.as_ref().map(|e| error::presentation(e).sentence)
    }

    pub fn press(&mut self) -> Option<bool> {
        self.error = None;
        let next = !self.shown();
        if self.writing.is_some() {
            self.queued = Some(next);
            None
        } else {
            self.writing = Some(next);
            Some(next)
        }
    }

    pub fn done(&mut self) -> Option<bool> {
        if let Some(v) = self.writing.take() {
            self.settled = v;
        }
        let next = self.queued.take().filter(|q| *q != self.settled);
        self.writing = next;
        next
    }

    pub fn fail(&mut self, error: AppError, rollback: impl FnOnce(bool)) {
        if self.writing.take().is_some() {
            self.queued = None;
            rollback(self.settled);
        }
        self.error = Some(error);
    }

    pub fn read(&mut self, on: bool) {
        self.settled = on;
    }
}

pub fn switch(t: &Tokens, key: &str, label: &str, sw: &Switch, enabled: bool, still: bool) -> El {
    let mut s = console::toggle(t, key, label, sw.shown(), enabled);
    if sw.running() {
        s = s.child(
            row()
                .key(format!("{key}/running"))
                .gap(space::XS)
                .center_y()
                .child(spinner(t.muted, Size::Regular, still))
                .child(text("Running").font(ty::TITLE).color(t.muted))
                .a11y_hidden(),
        );
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::error::ErrorCode;

    fn tokens() -> Tokens {
        Tokens::dark()
    }

    #[test]
    fn a_ready_button_says_its_label_as_written_and_is_pressable() {
        let t = tokens();
        let f = Button::new(&t, "k", "Run checks", Tier::Secondary).face();
        assert_eq!(f.shown, "Run checks");
        assert_eq!(f.name, "Run checks");
        assert!(f.pressable);
    }

    #[test]
    fn a_running_button_says_running_and_cannot_be_pressed() {
        let t = tokens();
        let f = Button::new(&t, "k", "Run now", Tier::Secondary)
            .running(true)
            .face();
        assert_eq!(f.shown, "Running");
        assert_eq!(f.name, "Run now, running");
        assert!(!f.pressable);
    }

    #[test]
    fn a_disabled_button_keeps_its_words_and_is_not_pressable() {
        let t = tokens();
        let f = Button::new(&t, "k", "Run now", Tier::Secondary)
            .because("The limit resets at 05:00.")
            .face();
        assert_eq!((f.shown.as_str(), f.pressable), ("Run now", false));
        assert!(
            !Button::new(&t, "k", "Keep", Tier::Quiet)
                .enabled(false)
                .face()
                .pressable
        );
    }

    #[test]
    fn an_out_button_adds_the_arrow_to_what_is_shown_and_not_to_the_name() {
        let t = tokens();
        let f = Button::new(&t, "k", "Open install steps", Tier::Secondary)
            .out()
            .face();
        assert_eq!(f.shown, "Open install steps ↗");
        assert_eq!(f.name, "Open install steps");
    }

    #[test]
    fn a_names_from_the_persons_files_keep_their_case() {
        let t = tokens();
        let l = Label::words("Install hook in ").then_verbatim("work2");
        assert_eq!(
            Button::new(&t, "k", l, Tier::Secondary).face().shown,
            "Install hook in work2"
        );
    }

    #[test]
    fn sizes_are_32_and_24_tall_with_12_and_8_of_padding() {
        assert_eq!(
            (Size::Regular.height(), Size::Regular.padding()),
            (32.0, 12.0)
        );
        assert_eq!(
            (Size::Compact.height(), Size::Compact.padding()),
            (24.0, 8.0)
        );
    }

    #[test]
    fn the_spinner_lights_one_of_three_ticks_and_walks_round() {
        assert_eq!(spinner_phase(0), 0);
        assert_eq!(spinner_phase(249), 0);
        assert_eq!(spinner_phase(250), 1);
        assert_eq!(spinner_phase(500), 2);
        assert_eq!(spinner_phase(750), 0);
    }

    #[test]
    fn under_reduce_motion_the_ticks_cross_fade_instead_of_stepping() {
        assert_eq!(spinner_alphas(0, true), [1.0, 0.33, 0.33]);
        let mid = spinner_alphas(125, true);
        assert!(mid[0] < 1.0 && mid[0] > 0.33, "{mid:?}");
        assert!(mid[1] > 0.33 && mid[1] < 1.0, "{mid:?}");
        assert_eq!(mid[2], 0.33);
        assert_eq!(spinner_alphas(250, true), [0.33, 1.0, 0.33]);
        assert_eq!(spinner_alphas(250, false), [0.33, 1.0, 0.33]);
        assert_eq!(spinner_alphas(125, false), [1.0, 0.33, 0.33]);
    }

    fn failure() -> AppError {
        AppError::new(ErrorCode::WriteFailed, "exit 1")
    }

    #[test]
    fn a_switch_shows_the_new_value_at_once_and_writes() {
        let mut sw = Switch::new(false);
        assert_eq!(sw.press(), Some(true));
        assert!(sw.shown() && sw.running());
        assert_eq!(sw.done(), None);
        assert!(sw.shown() && !sw.running());
        assert_eq!(sw.press(), Some(false));
    }

    #[test]
    fn a_second_press_while_writing_replaces_the_queued_value() {
        let mut sw = Switch::new(false);
        assert_eq!(sw.press(), Some(true));
        assert_eq!(sw.press(), None);
        assert!(!sw.shown());
        assert_eq!(sw.press(), None);
        assert!(sw.shown(), "three presses show on");
        assert_eq!(sw.done(), None);
        assert!(sw.shown() && !sw.running());
        assert_eq!(sw.press(), Some(false));
        assert_eq!(sw.press(), None);
        assert_eq!(sw.done(), Some(true));
        assert!(sw.running(), "the queued write started");
        assert_eq!(sw.done(), None);
        assert!(sw.shown());
    }

    #[test]
    fn reads_show_the_pending_value_until_the_write_lands() {
        let mut sw = Switch::new(false);
        sw.press();
        sw.read(false);
        assert!(sw.shown(), "the read does not undo the pending value");
        sw.done();
        assert!(sw.shown());
    }

    #[test]
    fn a_failed_switch_goes_back_calls_the_rollback_and_says_one_sentence() {
        let mut sw = Switch::new(false);
        sw.press();
        sw.press();
        let mut rolled = None;
        sw.fail(failure(), |v| rolled = Some(v));
        assert!(
            !sw.shown(),
            "the knob went back, and the queued value was dropped"
        );
        assert_eq!(rolled, Some(false), "the caller's state was told");
        assert!(!sw.running());
        assert_eq!(
            sw.sentence().as_deref(),
            Some("The change was not made. Try again.")
        );
        sw.press();
        assert!(sw.error().is_none());
    }

    #[test]
    fn a_failure_with_nothing_running_changes_nothing_but_the_sentence() {
        let mut sw = Switch::new(true);
        let mut called = false;
        sw.fail(failure(), |_| called = true);
        assert!(sw.shown() && !called);
    }
}
