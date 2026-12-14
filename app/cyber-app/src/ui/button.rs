use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};

use rune::{Color, Curve, Easing, El, el, row, text};

use super::console::{self, Label, focusable, quick};
use super::error::{self, AppError};
use super::icons;
use super::state::tone_color;
use super::ty;
use crate::data::Tone;
use crate::tokens::{Tokens, faded, space};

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
    returns: bool,
    outlined: bool,
    console: bool,
    filled: bool,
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
            returns: false,
            outlined: false,
            console: false,
            filled: false,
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

    pub fn return_key(mut self, shown: bool) -> Self {
        self.returns = shown;
        self
    }

    pub fn outlined(mut self) -> Self {
        self.outlined = true;
        self
    }

    pub fn console(mut self) -> Self {
        self.console = true;
        self
    }

    pub fn filled(mut self) -> Self {
        self.filled = true;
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

    pub fn writes(self) -> Self {
        match writes_off() {
            Some(why) => self.because(why),
            None => self,
        }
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

    fn build_console(self) -> El {
        use crate::welcome_look as look;
        let t = self.t;
        let face = self.face();
        let (tier, primary) = (self.tier, self.primary || self.filled);
        if self.primary {
            note_primary(&self.key);
        }
        let small = self.size == Size::Compact;
        let ink = if self.running {
            t.muted
        } else if primary {
            t.bright_ink
        } else if tier == Tier::Quiet {
            t.muted
        } else {
            t.text
        };
        let mut words = row().center_y().gap(look::BUTTON_GAP);
        if self.running {
            words = words.child(spinner(t, ink, size_of_look(small), self.still));
        }
        let style = if small { look::BTN_SM } else { look::BTN };
        let word = text(look::caps(&face.shown))
            .font(style)
            .color(ink)
            .nowrap()
            .a11y_hidden();
        words = words.child(if tier == Tier::Quiet && face.pressable {
            word.group_color(t.text)
        } else {
            word
        });
        if self.returns {
            let (cap_ink, cap_edge) = if primary {
                (faded(t.bright_ink, 0.7), faded(t.bright_ink, 0.3))
            } else {
                (t.faint, t.edge)
            };
            words = words.child(
                console::square_return_keycap(cap_ink, cap_edge)
                    .key(format!("{}/return", self.key)),
            );
        }
        let height = if small {
            look::BUTTON_SM_H
        } else {
            look::BUTTON_H
        };
        let pad = if small {
            look::BUTTON_SM_PX
        } else {
            look::BUTTON_PX
        };
        let mut b = row()
            .key(self.key)
            .role("button")
            .label(face.name)
            .hit()
            .h(height)
            .px(if tier == Tier::Quiet && self.flush {
                0.0
            } else {
                pad
            })
            .center();
        if let Some(reason) = &self.reason {
            b = b.help(reason.clone());
        }
        b = b.child(words);
        if !face.pressable {
            b = match tier {
                Tier::Quiet => b,
                _ if primary => b.fill(t.bright).border(space::HAIRLINE, t.bright),
                _ => b.border(space::HAIRLINE, t.edge_strong),
            };
            return focusable(b.opacity(DISABLED_OPACITY).disabled(true), t);
        }
        let b = focusable(b, t);
        quick(match tier {
            _ if primary => b
                .fill(t.bright)
                .border(space::HAIRLINE, t.bright)
                .hover_fill(t.bright_hover)
                .press_fill(t.bright_press),
            Tier::Quiet => b.hover_fill(t.raised).press_fill(t.edge),
            Tier::Secondary | Tier::Destructive => b
                .border(space::HAIRLINE, t.edge_strong)
                .hover_fill(t.raised)
                .press_fill(t.button_press),
        })
    }

    pub fn build(self) -> El {
        if self.console {
            return self.build_console();
        }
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
            words = words.child(spinner(t, ink, size, self.still));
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
        if self.returns {
            let (cap_ink, cap_edge) = if primary && face.pressable {
                (faded(t.bright_ink, 0.7), faded(t.bright_ink, 0.3))
            } else {
                (t.faint, t.edge)
            };
            words = words.gap(space::S).child(
                console::return_keycap(cap_ink, cap_edge).key(format!("{}/return", self.key)),
            );
        }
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
            let b = match tier {
                Tier::Quiet => b,
                _ => b.fill(t.button_off).border(space::HAIRLINE, t.ring),
            };
            return focusable(b.disabled(true), t);
        }
        let b = focusable(b, t);
        let b = match tier {
            _ if primary => super::console::lift(
                t,
                b.fill(t.bright)
                    .hover_fill(t.bright_hover)
                    .press_fill(t.bright_press),
            ),
            Tier::Secondary if self.outlined => b
                .border(space::HAIRLINE, t.edge_strong)
                .hover_fill(t.button_hover)
                .press_fill(t.button_press),
            Tier::Secondary | Tier::Destructive => super::console::lift(
                t,
                b.fill(t.button)
                    .border(space::HAIRLINE, t.ring)
                    .hover_fill(t.button_hover)
                    .press_fill(t.button_press),
            ),
            Tier::Quiet => b.hover_fill(t.raised).press_fill(t.edge),
        };
        quick(b)
    }
}

const DISABLED_OPACITY: f32 = 0.3;

fn size_of_look(small: bool) -> Size {
    if small { Size::Compact } else { Size::Regular }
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

thread_local! {
    static WRITES_OFF: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub fn set_writes_off(why: Option<String>) {
    WRITES_OFF.with(|w| *w.borrow_mut() = why);
}

pub fn writes_off() -> Option<String> {
    WRITES_OFF.with(|w| w.borrow().clone())
}

static REDUCED: AtomicBool = AtomicBool::new(false);

pub fn reduced_motion() -> bool {
    REDUCED.load(Ordering::Relaxed)
}

pub fn set_reduced_motion(on: bool) {
    REDUCED.store(on, Ordering::Relaxed);
}

pub fn spinner(t: &Tokens, ink: Color, size: Size, still: bool) -> El {
    let side = match size {
        Size::Regular => space::SPINNER,
        Size::Compact => space::SPINNER_COMPACT,
    };
    rune_kit::Loader::new()
        .size(side)
        .color(ink)
        .paused(still || REDUCED.load(Ordering::Relaxed))
        .build(&t.kit())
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

const BAD_RING: f32 = 0.4;
const BAD_HOVER: f32 = 0.14;
const BAD_PRESS: f32 = 0.26;

pub struct Dismiss<'a> {
    t: &'a Tokens,
    key: String,
    tip: String,
    size: Size,
    reason: Option<String>,
    square: bool,
}

impl<'a> Dismiss<'a> {
    pub fn new(t: &'a Tokens, key: impl Into<String>, tip: impl Into<String>) -> Dismiss<'a> {
        Dismiss {
            t,
            key: key.into(),
            tip: tip.into(),
            size: Size::Regular,
            reason: None,
            square: false,
        }
    }

    pub fn console(mut self) -> Dismiss<'a> {
        self.square = true;
        self
    }

    pub fn compact(mut self) -> Dismiss<'a> {
        self.size = Size::Compact;
        self
    }

    pub fn writes(mut self) -> Dismiss<'a> {
        self.reason = writes_off();
        self
    }

    pub fn build(self) -> El {
        let t = self.t;
        let ink = tone_color(t, Tone::Bad);
        let side = self.size.height();
        let glyph_side = match self.size {
            Size::Regular => 16.0,
            Size::Compact => 12.0,
        };
        let off = self.reason.is_some();
        let b = row()
            .key(self.key)
            .role("button")
            .label("Dismiss")
            .help(self.reason.unwrap_or(self.tip))
            .hit()
            .size(side, side)
            .radius(if self.square { 0.0 } else { space::CORNER })
            .continuous_corners()
            .center();
        if off {
            let glyph = icons::icon(icons::Icon::Close, t.faint, glyph_side);
            return focusable(
                b.fill(t.button_off)
                    .border(space::HAIRLINE, t.ring)
                    .child(glyph)
                    .disabled(true),
                t,
            );
        }
        let glyph = icons::icon(icons::Icon::Close, ink, glyph_side);
        quick(
            focusable(b, t)
                .border(space::HAIRLINE, faded(ink, BAD_RING))
                .hover_fill(faded(ink, BAD_HOVER))
                .press_fill(faded(ink, BAD_PRESS))
                .press_border(ink)
                .child(glyph),
        )
    }
}

pub fn step_button(t: &Tokens, key: &str, name: &str, forward: bool, enabled: bool) -> El {
    let turn = if forward { 0.0 } else { std::f32::consts::PI };
    let ink = if enabled { t.muted } else { t.faint };
    let glyph = icons::icon(icons::Icon::Chevron, ink, 14.0)
        .rotate(turn)
        .a11y_hidden();
    let b = row()
        .key(key.to_owned())
        .role("button")
        .label(name.to_owned())
        .help(name.to_owned())
        .hit()
        .size(space::CONTROL_COMPACT, space::CONTROL_COMPACT)
        .radius(space::CORNER)
        .continuous_corners()
        .center()
        .child(glyph);
    if !enabled {
        return focusable(b.disabled(true), t);
    }
    quick(focusable(b, t).hover_fill(t.raised).press_fill(t.edge))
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
                .child(spinner(t, t.muted, Size::Regular, still))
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
