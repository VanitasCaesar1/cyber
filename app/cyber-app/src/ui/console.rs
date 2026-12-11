use rune::{Color, Curve, Easing, El, LineCap, ScrollSpec, Shape, canvas_with, col, el, row, text};
use rune_kit::Kit;

use super::button::{Button, Tier, icon_button};
pub use super::icons::{bell_glyph, search_glyph};
use super::ty;
use crate::tokens::{Tokens, motion, space};

pub fn quick(e: El) -> El {
    let c = || Curve::tween(motion::PRESS, Easing::EASE_OUT);
    e.hover_motion(c(), c()).press_motion(c(), c())
}

pub fn appear(e: El, from: rune::Edge, reduced: bool) -> El {
    let shift = 8.0;
    let way = match from {
        rune::Edge::Top => (0.0, -shift),
        rune::Edge::Bottom => (0.0, shift),
        rune::Edge::Leading => (-shift, 0.0),
        rune::Edge::Trailing => (shift, 0.0),
    };
    let t = if reduced {
        rune::Transition::opacity()
    } else {
        rune::Transition::offset(way.0, way.1).combined(rune::Transition::opacity())
    };
    e.transition(t).transition_motion(
        Curve::tween(motion::SHEET_IN, Easing::EASE_OUT),
        Curve::tween(motion::SHEET_OUT, Easing::EASE_OUT),
    )
}

pub fn focusable(e: El, t: &Tokens) -> El {
    e.focusable(true)
        .focus_ring(space::FOCUS_WEIGHT, space::FOCUS_OFFSET, t.text)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label(Vec<(String, bool)>);

impl Label {
    pub fn words(s: impl Into<String>) -> Label {
        Label(vec![(s.into(), true)])
    }

    pub fn then(mut self, s: impl Into<String>) -> Label {
        self.0.push((s.into(), true));
        self
    }

    pub fn then_verbatim(mut self, s: impl Into<String>) -> Label {
        self.0.push((s.into(), false));
        self
    }

    pub fn shown(&self) -> String {
        self.0
            .iter()
            .map(|(s, up)| if *up { s.to_uppercase() } else { s.clone() })
            .collect()
    }

    pub fn name(&self) -> String {
        self.0.iter().map(|(s, _)| s.as_str()).collect()
    }
}

impl From<&str> for Label {
    fn from(s: &str) -> Label {
        Label::words(s)
    }
}

impl From<String> for Label {
    fn from(s: String) -> Label {
        Label::words(s)
    }
}

impl From<&String> for Label {
    fn from(s: &String) -> Label {
        Label::words(s.clone())
    }
}

pub fn panel(t: &Tokens) -> El {
    col()
        .padding(space::L)
        .gap(space::COZY)
        .fill(t.frame)
        .border(1.0, t.edge)
}

pub fn titled_panel(t: &Tokens, key: &str, title: &str, body: El) -> El {
    col()
        .key(key.to_owned())
        .fill(t.frame)
        .border(1.0, t.edge)
        .child(
            row()
                .w_full()
                .h(space::TITLE_ROW)
                .px(space::L)
                .center_y()
                .child(panel_title(t, title, None, false)),
        )
        .child(el().w_full().h(space::HAIRLINE).fill(t.edge).a11y_hidden())
        .child(body.padding(space::L))
}

pub fn inset(t: &Tokens) -> El {
    col()
        .padding(space::M)
        .gap(space::SNUG)
        .fill(t.well)
        .border(1.0, t.edge)
}

pub fn floating_card(t: &Tokens) -> El {
    let (y, blur, color) = t.shadow;
    brackets_around(t, panel(t), Bracket::Outside).shadow(y, blur, color)
}

pub fn panel_title(t: &Tokens, first: &str, second: Option<&str>, lead: bool) -> El {
    let first_colour = if lead { t.text } else { t.muted };
    let mut name = first.to_string();
    let mut lines = col().gap(space::TIGHT).child(
        text(first.to_uppercase())
            .font(ty::TITLE)
            .color(first_colour),
    );
    if let Some(second) = second {
        name.push_str(": ");
        name.push_str(second);
        lines = lines.child(text(second.to_uppercase()).font(ty::TITLE).color(t.muted));
    }
    lines.role("heading").level(2).label(sentence_case(&name))
}

fn sentence_case(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bracket {
    Outside,
}

pub fn bracket_rects(w: f32, h: f32, edge: f32) -> [[f32; 4]; 8] {
    let (len, k) = (space::BRACKET_LEN, space::BRACKET_WEIGHT);
    let (l, t, r, b) = (edge, edge, w - edge, h - edge);
    [
        [l, t, len, k],
        [l, t, k, len],
        [r - len, t, len, k],
        [r - k, t, k, len],
        [l, b - k, len, k],
        [l, b - len, k, len],
        [r - len, b - k, len, k],
        [r - k, b - len, k, len],
    ]
}

pub fn brackets(t: &Tokens, placement: Bracket) -> El {
    let ink = t.text;
    let Bracket::Outside = placement;
    let reach = space::BRACKET_OFFSET + space::BRACKET_WEIGHT;
    canvas_with(move |[w, h], _| {
        bracket_rects(w, h, 0.0)
            .into_iter()
            .fold(Shape::new(), |s, r| s.rect(r, ink))
    })
    .key("brackets")
    .pin(Some(-reach), Some(-reach), Some(-reach), Some(-reach))
    .a11y_hidden()
}

pub fn brackets_around(t: &Tokens, e: El, placement: Bracket) -> El {
    e.child(brackets(t, placement))
}

pub fn pill(t: &Tokens, label: impl Into<Label>, dot: Option<Color>) -> El {
    pill_with(
        t,
        label,
        dot.map(|c| el().size(6.0, 6.0).radius(3.0).fill(c).a11y_hidden()),
    )
}

pub fn pill_with(t: &Tokens, label: impl Into<Label>, dot: Option<El>) -> El {
    let label = label.into();
    let mut r = row()
        .h(space::PILL_H)
        .px(space::S)
        .gap(space::SNUG)
        .center_y()
        .border(1.0, t.edge_strong);
    if let Some(d) = dot {
        r = r.child(d);
    }
    r.child(
        text(label.shown())
            .font(ty::PILL)
            .color(t.text)
            .a11y_hidden(),
    )
    .label(label.name())
}

pub fn count_pill(t: &Tokens, n: usize) -> El {
    row()
        .key("count")
        .min_w(space::COUNT_H)
        .h(space::COUNT_H)
        .px(space::XS)
        .center()
        .fill(t.bright)
        .child(
            text(n.to_string())
                .font(ty::PILL)
                .color(t.bright_ink)
                .a11y_hidden(),
        )
        .label(format!("{n} waiting"))
}

pub fn button(t: &Tokens, key: &str, label: impl Into<Label>) -> El {
    Button::new(t, key, label, Tier::Secondary).build()
}

pub fn button_enabled(t: &Tokens, key: &str, label: impl Into<Label>, enabled: bool) -> El {
    Button::new(t, key, label, Tier::Secondary)
        .enabled(enabled)
        .build()
}

pub fn button_out(t: &Tokens, key: &str, label: impl Into<Label>) -> El {
    Button::new(t, key, label, Tier::Secondary).out().build()
}

pub fn rail_button(t: &Tokens, key: &str, name: &str, tip: &str, glyph: El, count: usize) -> El {
    let mut b = icon_button(t, key, name, tip, glyph);
    if count > 0 {
        let n = if count > 99 {
            "99+".to_owned()
        } else {
            count.to_string()
        };
        b = b.child(
            row()
                .key("count")
                .min_w(space::COUNT_SMALL_H)
                .h(space::COUNT_SMALL_H)
                .px(space::KNOB_PX)
                .center()
                .fill(t.bright)
                .child(text(n).font(ty::PILL).color(t.bright_ink).a11y_hidden())
                .label(format!("{count} waiting"))
                .pin(None, Some(3.0), Some(3.0), None),
        );
    }
    b
}

pub fn cyber_mark(t: &Tokens, size: f32) -> El {
    const PIXELS: [[f32; 4]; 12] = [
        [5.0, 3.0, 9.0, 1.0],
        [4.0, 4.0, 10.0, 1.0],
        [4.0, 5.0, 2.0, 6.0],
        [4.0, 11.0, 10.0, 1.0],
        [5.0, 12.0, 9.0, 1.0],
        [8.0, 6.0, 4.0, 4.0],
        [6.0, 1.0, 1.0, 2.0],
        [11.0, 1.0, 1.0, 2.0],
        [6.0, 13.0, 1.0, 2.0],
        [11.0, 13.0, 1.0, 2.0],
        [2.0, 5.0, 2.0, 1.0],
        [2.0, 10.0, 2.0, 1.0],
    ];
    let ink = t.text;
    canvas_with(move |[w, h], _| {
        let k = w.min(h) / 16.0;
        PIXELS.iter().fold(Shape::new(), |s, [x, y, rw, rh]| {
            s.rect([x * k, y * k, rw * k, rh * k], ink)
        })
    })
    .size(size, size)
    .a11y_hidden()
}

pub const TICKS: usize = 32;
pub const TICK_W: f32 = 2.0;
pub const TICK_GAP: f32 = 1.5;
pub const TICK_H: f32 = 14.0;
pub const CURSOR_H: f32 = TICK_H * 1.25;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticks {
    pub lit: usize,
    pub over: bool,
    pub cursor: Option<usize>,
}

impl Ticks {
    pub fn of(value: f64, whole: f64) -> Ticks {
        let none = Ticks {
            lit: 0,
            over: false,
            cursor: None,
        };
        if value.is_nan() || value <= 0.0 {
            return none;
        }
        let n = TICKS as f64;
        if whole.is_nan() || whole <= 0.0 || value > whole {
            let at = if whole.is_nan() || whole <= 0.0 {
                1
            } else {
                (n * whole / value).round() as usize
            };
            return Ticks {
                lit: TICKS,
                over: true,
                cursor: Some(at.clamp(1, TICKS)),
            };
        }
        let lit = (n * value / whole).round() as usize;
        Ticks {
            lit: if value == whole {
                TICKS
            } else {
                lit.clamp(1, TICKS - 1)
            },
            over: false,
            cursor: None,
        }
    }

    pub fn width() -> f32 {
        TICKS as f32 * TICK_W + (TICKS - 1) as f32 * TICK_GAP
    }
}

pub fn tick_meter(t: &Tokens, ticks: Ticks) -> El {
    let (lit, unlit, ink) = (t.tick_lit, t.tick_unlit, t.text);
    canvas_with(move |[_, h], _| {
        let mut s = Shape::new();
        for i in 0..TICKS {
            let x = i as f32 * (TICK_W + TICK_GAP);
            s = s.rect(
                [x, (h - TICK_H) / 2.0, TICK_W, TICK_H],
                if i < ticks.lit { lit } else { unlit },
            );
        }
        if let Some(c) = ticks.cursor {
            let x = (c - 1) as f32 * (TICK_W + TICK_GAP);
            s = s.rect([x, (h - CURSOR_H) / 2.0, TICK_W, CURSOR_H], ink);
        }
        s
    })
    .size(Ticks::width(), CURSOR_H)
    .a11y_hidden()
}

pub fn meter_row(t: &Tokens, key: &str, name: &str, number: &str, ticks: Ticks) -> El {
    let mut r = row()
        .key(key.to_owned())
        .role("group")
        .label(name.to_owned())
        .gap(space::COZY)
        .center_y()
        .child(tick_meter(t, ticks))
        .child(
            text(number.to_owned())
                .font(ty::READING)
                .color(t.text)
                .a11y_hidden(),
        );
    if ticks.over {
        r = r.child(super::state::dot(t, crate::data::Tone::Warn));
    }
    r
}

#[derive(Clone, Debug)]
pub struct Item {
    pub key: String,
    pub label: String,
    pub name: String,
}

impl Item {
    pub fn new(key: impl Into<String>, label: impl Into<String>) -> Item {
        let label = label.into();
        Item {
            key: key.into(),
            name: label.clone(),
            label,
        }
    }

    pub fn named(mut self, name: impl Into<String>) -> Item {
        self.name = name.into();
        self
    }
}

fn underline(t: &Tokens) -> El {
    el().key("underline")
        .pin(Some(0.0), None, Some(0.0), Some(0.0))
        .h(space::FOCUS_WEIGHT)
        .fill(t.text)
        .a11y_hidden()
}

#[derive(Clone, Copy, Debug)]
pub enum TabStyle {
    Bar { height: f32 },
    Cut { height: f32, behind: Color },
}

pub fn tab_list<S: 'static>(
    t: &Tokens,
    key: &str,
    name: &str,
    items: &[Item],
    chosen: usize,
    style: TabStyle,
    on_pick: impl Fn(&mut S, usize) + Clone + 'static,
) -> El {
    let mut list = row()
        .key(key.to_owned())
        .role("tablist")
        .label(name.to_owned())
        .focus_group()
        .gap(if matches!(style, TabStyle::Cut { .. }) {
            4.0
        } else {
            0.0
        });
    for (i, it) in items.iter().enumerate() {
        let sel = i == chosen;
        let pick = on_pick.clone();
        let ink = if sel { t.text } else { t.muted };
        let label = text(it.label.to_uppercase())
            .font(ty::TITLE)
            .color(ink)
            .a11y_hidden();
        let mut tab = row()
            .key(it.key.clone())
            .role("tab")
            .label(it.name.clone())
            .a11y_selected(sel)
            .hit()
            .px(space::TAB_PX)
            .center()
            .child(label)
            .on_press(move |s: &mut S| pick(s, i));
        tab = match style {
            TabStyle::Bar { height } => tab.h(height).hover_fill(t.raised).press_border(t.text),
            TabStyle::Cut { height, behind } => {
                let cut = canvas_with(move |[w, _], _| {
                    let c = space::TAB_CUT;
                    Shape::new().fill([[w - c, 0.0], [w, 0.0], [w, c]], behind)
                })
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .a11y_hidden();
                let edge = t.edge_strong;
                let outline = canvas_with(move |[w, h], _| {
                    let c = space::TAB_CUT;
                    let (l, r, top, bot) = (0.5, w - 0.5, 0.5, h - 0.5);
                    let butt = LineCap::Butt;
                    Shape::new()
                        .line([0.0, top], [w - c, top], 1.0, butt, edge)
                        .line([w - c, top], [r, c], 1.0, butt, edge)
                        .line([r, c], [r, h], 1.0, butt, edge)
                        .line([w, bot], [0.0, bot], 1.0, butt, edge)
                        .line([l, h], [l, 0.0], 1.0, butt, edge)
                })
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .a11y_hidden();
                tab.h(height)
                    .fill(if sel { t.frame } else { crate::tokens::CLEAR })
                    .hover_fill(t.raised)
                    .press_fill(t.edge)
                    .child(cut)
                    .child(outline)
            }
        };
        if sel {
            tab = tab.child(underline(t));
        }
        list = list.child(quick(focusable(tab, t)));
    }
    list
}

pub fn leading_bar(t: &Tokens) -> El {
    el().key("selected-bar")
        .pin(Some(0.0), Some(0.0), None, Some(0.0))
        .w(space::FOCUS_WEIGHT)
        .fill(t.text)
        .a11y_hidden()
}

pub const SWITCH_TRACK: (f32, f32) = (36.0, 20.0);
pub const SWITCH_KNOB: f32 = 12.0;

pub fn square_switch(t: &Tokens, key: &str, label: &str, on: bool, enabled: bool) -> El {
    let (w, h) = SWITCH_TRACK;
    let (fill, knob, edge) = match (enabled, on) {
        (false, _) => (crate::tokens::CLEAR, t.faint, t.edge),
        (true, true) => (t.bright, t.bright_ink, t.bright),
        (true, false) => (t.well, t.muted, t.edge_strong),
    };
    let mut inner = row().w_full().h_full().center_y().px(space::KNOB_PX);
    if on {
        inner = inner.child(el().grow(1.0));
    }
    inner = inner.child(
        el().key(format!("{key}/knob"))
            .size(SWITCH_KNOB, SWITCH_KNOB)
            .fill(knob),
    );
    if !on {
        inner = inner.child(el().grow(1.0));
    }
    let word_ink = match (enabled, on) {
        (false, _) => t.faint,
        (true, true) => t.text,
        (true, false) => t.muted,
    };
    let r = row()
        .key(key.to_owned())
        .role("switch")
        .label(label.to_owned())
        .checked(on)
        .hit()
        .h(space::SWITCH_ROW)
        .gap(space::S)
        .center_y()
        .child(
            el().key(format!("{key}/track"))
                .size(w, h)
                .fill(fill)
                .border(1.0, edge)
                .child(inner)
                .a11y_hidden(),
        )
        .child(
            text(if on { "ON" } else { "OFF" })
                .font(ty::TITLE)
                .color(word_ink)
                .a11y_hidden(),
        );
    if !enabled {
        return focusable(r.disabled(true), t);
    }
    quick(focusable(r, t).hover_fill(t.raised).press_border(t.text))
}

pub fn skeleton_bar(t: &Tokens, kit: &Kit, w: f32, h: f32) -> El {
    rune_kit::Skeleton::new()
        .width(w)
        .height(h)
        .radius(space::CORNER)
        .color(t.skeleton)
        .build(kit)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ModalHeight {
    Fit,
    Fixed(f32),
}

pub struct Modal<'a> {
    key: &'a str,
    name: String,
    title: Option<Label>,
    width: f32,
    height: ModalHeight,
    body: El,
    header: Option<El>,
    footer: Option<El>,
    focus_return: Option<String>,
    at_top: bool,
    no_body: bool,
    person_only: bool,
    primary: Option<El>,
}

pub const SCRIM_ALPHA: f32 = 0.78;

pub const TOP_SHEET_Y: f32 = 96.0;

impl<'a> Modal<'a> {
    pub fn new(key: &'a str, name: impl Into<String>, body: El) -> Modal<'a> {
        Modal {
            key,
            name: name.into(),
            title: None,
            width: 640.0,
            height: ModalHeight::Fit,
            body,
            header: None,
            footer: None,
            focus_return: None,
            at_top: false,
            no_body: false,
            person_only: false,
            primary: None,
        }
    }

    pub fn header(mut self, header: El) -> Modal<'a> {
        self.header = Some(header);
        self
    }

    pub fn without_body(mut self) -> Modal<'a> {
        self.no_body = true;
        self
    }

    pub fn at_top(mut self) -> Modal<'a> {
        self.at_top = true;
        self
    }

    pub fn title(mut self, title: impl Into<Label>) -> Modal<'a> {
        self.title = Some(title.into());
        self
    }

    pub fn width(mut self, width: f32) -> Modal<'a> {
        self.width = width;
        self
    }

    pub fn height(mut self, height: ModalHeight) -> Modal<'a> {
        self.height = height;
        self
    }

    pub fn primary(mut self, primary: El) -> Modal<'a> {
        self.primary = Some(primary.press_on_return());
        self
    }

    pub fn person_only(mut self, cancel: El, confirm: Option<El>, tier: Tier) -> Modal<'a> {
        let cancel = cancel.autofocus().press_on_return();
        let footer = match confirm {
            Some(confirm) if tier == Tier::Destructive => row()
                .w_full()
                .gap(space::S)
                .child(confirm)
                .child(el().grow(1.0))
                .child(cancel),
            Some(confirm) => row().gap(space::S).child(cancel).child(confirm),
            None => row().gap(space::S).child(cancel),
        };
        self.person_only = true;
        self.footer = Some(footer);
        self
    }

    pub fn is_person_only(&self) -> bool {
        self.person_only
    }

    pub fn footer(mut self, footer: El) -> Modal<'a> {
        self.footer = Some(footer);
        self
    }

    pub fn focus_return(mut self, trigger: impl Into<String>) -> Modal<'a> {
        self.focus_return = Some(trigger.into());
        self
    }

    pub fn card(self, t: &Tokens) -> El {
        let mut card = floating_card(t)
            .key(format!("{}-card", self.key))
            .w_full()
            .max_w(self.width)
            .padding(0.0)
            .gap(0.0)
            .shrink()
            .min_h(0.0);
        if let Some(title) = &self.title {
            card = card
                .child(
                    row()
                        .key(format!("{}-title", self.key))
                        .w_full()
                        .h(space::SHEET_TITLE_ROW)
                        .px(space::L)
                        .center_y()
                        .child(
                            text(title.shown())
                                .font(ty::TITLE)
                                .color(t.text)
                                .truncate()
                                .role("heading")
                                .level(2)
                                .label(title.name()),
                        ),
                )
                .child(el().w_full().h(space::HAIRLINE).fill(t.edge).a11y_hidden());
        }
        if let Some(header) = self.header {
            card = card.child(header);
            if !self.no_body {
                card = card.child(el().w_full().h(space::HAIRLINE).fill(t.edge).a11y_hidden());
            }
        }
        let body = col()
            .key(format!("{}-body", self.key))
            .w_full()
            .shrink()
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .child(col().w_full().padding(space::L).child(self.body));
        if !self.no_body {
            card = match self.height {
                ModalHeight::Fit => card.child(body),
                ModalHeight::Fixed(h) => card.h(h).child(body.grow(1.0)),
            };
        }
        let footer = match (self.footer, self.primary) {
            (Some(rest), Some(primary)) => Some(row().gap(space::S).child(rest).child(primary)),
            (None, Some(primary)) => Some(primary),
            (rest, None) => rest,
        };
        if let Some(footer) = footer {
            card = card
                .child(el().w_full().h(space::HAIRLINE).fill(t.edge).a11y_hidden())
                .child(
                    row()
                        .key(format!("{}-footer", self.key))
                        .w_full()
                        .padding(space::FOOTER_PAD)
                        .center_y()
                        .child(el().grow(1.0))
                        .child(footer),
                );
        }
        card
    }

    pub fn build<S: 'static>(
        self,
        t: &Tokens,
        layer: &mut Vec<El>,
        on_close: impl Fn(&mut S) + 'static,
    ) {
        let mut dialog = rune_kit::headless::Dialog::new(self.key)
            .open(true)
            .label(self.name.clone())
            .scrim(el().fill(crate::tokens::faded(t.canvas, SCRIM_ALPHA)))
            .layer_box(if self.at_top {
                col().padding(space::XL).pt(TOP_SHEET_Y).items_center()
            } else {
                col().padding(space::XL).center()
            })
            .on_close(on_close);
        if let Some(trigger) = self.focus_return.clone() {
            dialog = dialog.focus_return(trigger);
        }
        dialog.content(self.card(t)).build(layer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_meters_lit_count_is_the_share_rounded() {
        assert_eq!(Ticks::of(0.0, 10.0).lit, 0);
        assert_eq!(Ticks::of(5.0, 10.0).lit, 16);
        assert_eq!(Ticks::of(23.0, 24.0).lit, 31);
        assert_eq!(Ticks::of(1.0, 64.0).lit, 1);
        assert_eq!(Ticks::of(3.0, 64.0).lit, 2);
        assert_eq!(Ticks::of(5.0, 64.0).lit, 3);
    }

    #[test]
    fn any_value_above_zero_lights_at_least_one_tick() {
        for v in [0.000_1, 0.1, 1.0] {
            assert_eq!(Ticks::of(v, 10_000.0).lit, 1, "{v}");
        }
        assert_eq!(Ticks::of(0.0, 10.0).lit, 0);
        assert_eq!(Ticks::of(-3.0, 10.0).lit, 0);
        assert_eq!(Ticks::of(f64::NAN, 10.0).lit, 0);
    }

    #[test]
    fn a_value_below_its_whole_lights_at_most_31_and_at_the_whole_all_32() {
        let t = Ticks::of(8999.0, 9000.0);
        assert_eq!((t.lit, t.over, t.cursor), (31, false, None));
        let t = Ticks::of(9000.0, 9000.0);
        assert_eq!((t.lit, t.over, t.cursor), (32, false, None));
        assert_eq!(Ticks::of(1.0, 1.000_000_1).lit, 31);
    }

    #[test]
    fn past_the_whole_the_scale_becomes_the_value_and_the_cursor_is_where_the_whole_falls() {
        let t = Ticks::of(9120.0, 9000.0);
        assert_eq!((t.lit, t.over, t.cursor), (32, true, Some(32)));
        let t = Ticks::of(12_000.0, 9000.0);
        assert_eq!((t.lit, t.over, t.cursor), (32, true, Some(24)));
        let t = Ticks::of(18_000.0, 9000.0);
        assert_eq!(t.cursor, Some(16));
        let t = Ticks::of(1.0e9, 9000.0);
        assert_eq!((t.lit, t.over, t.cursor), (32, true, Some(1)));
    }

    #[test]
    fn a_meter_against_nothing_is_past_it_when_it_has_a_value() {
        let t = Ticks::of(1.0, 0.0);
        assert_eq!((t.lit, t.over, t.cursor), (32, true, Some(1)));
        assert_eq!(Ticks::of(0.0, 0.0).lit, 0);
    }

    #[test]
    fn a_label_uppercases_its_words_and_keeps_the_persons_names() {
        let l = Label::words("Install hook in ").then_verbatim("work2");
        assert_eq!(l.shown(), "INSTALL HOOK IN work2");
        assert_eq!(l.name(), "Install hook in work2");
        let l = Label::words("Missed 1 · ").then_verbatim("acme/web");
        assert_eq!(l.shown(), "MISSED 1 · acme/web");
        assert_eq!(Label::from("Copy command").shown(), "COPY COMMAND");
    }

    #[test]
    fn the_track_is_32_ticks_two_wide_with_one_and_a_half_gaps() {
        assert_eq!(Ticks::width(), 110.5);
        assert_eq!(CURSOR_H, 17.5);
    }

    #[test]
    fn brackets_are_two_ten_point_strokes_a_corner_one_and_a_half_thick() {
        let rects = bracket_rects(200.0, 100.0, 0.0);
        assert_eq!(rects.len(), 8);
        for [x, y, w, h] in rects {
            assert!(x >= 0.0 && y >= 0.0 && x + w <= 200.0 && y + h <= 100.0);
            let mut side = [w, h];
            side.sort_by(f32::total_cmp);
            assert_eq!(side, [1.5, 10.0], "a stroke is 10 long and 1.5 thick");
        }
        assert_eq!(rects[0][..2], [0.0, 0.0]);
        assert_eq!(rects[2][0] + rects[2][2], 200.0);
        assert_eq!(rects[4][1] + rects[4][3], 100.0);
        assert_eq!(rects[6][0] + rects[6][2], 200.0);
        assert_eq!(rects[6][1] + rects[6][3], 100.0);
    }
}
