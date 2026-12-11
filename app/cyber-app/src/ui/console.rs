use rune::{Color, Curve, Easing, El, LineCap, ScrollSpec, Shape, canvas_with, col, el, row, text};
use rune_kit::Kit;

use super::ty;
use crate::tokens::{Tokens, motion, space};

fn quick(e: El) -> El {
    let c = || Curve::tween(motion::PRESS, Easing::EASE_OUT);
    e.hover_motion(c(), c()).press_motion(c(), c())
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
        .padding(16.0)
        .gap(10.0)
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
                .h(36.0)
                .px(16.0)
                .center_y()
                .child(panel_title(t, title, None, false)),
        )
        .child(el().w_full().h(1.0).fill(t.edge).a11y_hidden())
        .child(body.padding(16.0))
}

pub fn inset(t: &Tokens) -> El {
    col()
        .padding(12.0)
        .gap(6.0)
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
    let mut lines = col().gap(2.0).child(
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
    Inside,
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
    let (reach, edge) = match placement {
        Bracket::Outside => (space::BRACKET_OFFSET + space::BRACKET_WEIGHT, 0.0),
        Bracket::Inside => (0.0, space::BRACKET_OFFSET),
    };
    canvas_with(move |[w, h], _| {
        bracket_rects(w, h, edge)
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
    let label = label.into();
    let mut r = row()
        .h(20.0)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .border(1.0, t.edge_strong);
    if let Some(c) = dot {
        r = r.child(el().size(6.0, 6.0).radius(3.0).fill(c).a11y_hidden());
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
        .min_w(16.0)
        .h(16.0)
        .px(4.0)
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

pub fn button(t: &Tokens, key: &str, label: impl Into<Label>, primary: bool) -> El {
    button_in(t, key, label.into(), primary, true, false)
}

pub fn button_enabled(
    t: &Tokens,
    key: &str,
    label: impl Into<Label>,
    primary: bool,
    enabled: bool,
) -> El {
    button_in(t, key, label.into(), primary, enabled, false)
}

pub fn button_out(t: &Tokens, key: &str, label: impl Into<Label>, primary: bool) -> El {
    button_in(t, key, label.into(), primary, true, true)
}

fn button_in(t: &Tokens, key: &str, label: Label, primary: bool, enabled: bool, out: bool) -> El {
    let ink = match (enabled, primary) {
        (false, _) => t.faint,
        (true, true) => t.bright_ink,
        (true, false) => t.text,
    };
    let mut shown = label.shown();
    if out {
        shown.push_str(" ↗");
    }
    let b = row()
        .key(key.to_owned())
        .role("button")
        .label(label.name())
        .hit()
        .h(32.0)
        .px(14.0)
        .center()
        .child(text(shown).font(ty::TITLE).color(ink).a11y_hidden());
    if !enabled {
        return focusable(b.disabled(true).border(1.0, t.edge), t);
    }
    let b = focusable(b, t);
    let b = if primary {
        b.fill(t.bright)
            .border(1.0, t.bright)
            .hover_fill(t.muted)
            .press_fill(t.muted)
            .hover_border(t.muted)
            .press_border(t.bright)
    } else {
        b.border(1.0, t.edge_strong)
            .hover_fill(t.raised)
            .press_fill(t.raised)
            .press_border(t.text)
    };
    quick(b)
}

pub fn rail_button(
    t: &Tokens,
    key: &str,
    name: &str,
    tip: &str,
    glyph: El,
    count: usize,
    busy: bool,
) -> El {
    let mut b = row()
        .key(key.to_owned())
        .role("button")
        .label(name.to_owned())
        .help(tip.to_owned())
        .hit()
        .size(36.0, 36.0)
        .center()
        .border(1.0, t.edge_strong)
        .hover_fill(t.raised)
        .press_fill(t.raised)
        .press_border(t.text)
        .child(glyph.a11y_hidden());
    if busy {
        b = b.fill(t.raised).border(1.0, t.text);
    }
    if count > 0 {
        b = b.child(count_pill(t, count).absolute(22.0, -6.0));
    }
    quick(focusable(b, t))
}

pub fn search_glyph(t: &Tokens) -> El {
    let ink = t.text;
    canvas_with(move |[w, h], _| {
        let s = w.min(h) / 24.0;
        let (cx, cy, r) = (10.5 * s, 10.5 * s, 6.5 * s);
        let ring: Vec<[f32; 2]> = (0..48)
            .map(|i| {
                let a = i as f32 / 48.0 * std::f32::consts::TAU;
                [cx + r * a.cos(), cy + r * a.sin()]
            })
            .collect();
        Shape::new()
            .stroke_with(ring, true, 1.5, LineCap::Butt, ink)
            .line(
                [15.5 * s, 15.5 * s],
                [20.0 * s, 20.0 * s],
                1.5,
                LineCap::Butt,
                ink,
            )
    })
    .size(18.0, 18.0)
}

pub fn bell_glyph(t: &Tokens) -> El {
    let ink = t.text;
    canvas_with(move |_, _| {
        Shape::new()
            .stroke_svg("M6 17V11a6 6 0 0 1 12 0v6", 1.5, LineCap::Butt, ink)
            .stroke_svg("M4 17h16", 1.5, LineCap::Butt, ink)
            .stroke_svg("M10 20.5a2 2 0 0 0 4 0", 1.5, LineCap::Butt, ink)
            .view_box(24.0, 24.0)
    })
    .size(18.0, 18.0)
}

pub fn refresh_glyph(t: &Tokens) -> El {
    let ink = t.text;
    canvas_with(move |_, _| {
        Shape::new()
            .stroke_svg("M20 12a8 8 0 1 1-2.5-5.8", 1.5, LineCap::Butt, ink)
            .stroke_svg("M20 4v5h-5", 1.5, LineCap::Butt, ink)
            .view_box(24.0, 24.0)
    })
    .size(18.0, 18.0)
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
        .gap(10.0)
        .center_y()
        .child(tick_meter(t, ticks))
        .child(
            text(number.to_owned())
                .font(ty::READING)
                .color(t.text)
                .a11y_hidden(),
        );
    if ticks.over {
        r = r.child(el().size(6.0, 6.0).radius(3.0).fill(t.warn).a11y_hidden());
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
            .px(14.0)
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
                    .fill(if sel { t.frame } else { Color::TRANSPARENT })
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
        (false, _) => (Color::TRANSPARENT, t.faint, t.edge),
        (true, true) => (t.bright, t.bright_ink, t.bright),
        (true, false) => (t.well, t.muted, t.edge_strong),
    };
    let mut inner = row().w_full().h_full().center_y().px(3.0);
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
        .h(28.0)
        .gap(8.0)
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
    footer: Option<El>,
    focus_return: Option<String>,
}

pub const SCRIM_ALPHA: f32 = 0.60;

impl<'a> Modal<'a> {
    pub fn new(key: &'a str, name: impl Into<String>, body: El) -> Modal<'a> {
        Modal {
            key,
            name: name.into(),
            title: None,
            width: 640.0,
            height: ModalHeight::Fit,
            body,
            footer: None,
            focus_return: None,
        }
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
                        .h(40.0)
                        .px(16.0)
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
                .child(el().w_full().h(1.0).fill(t.edge).a11y_hidden());
        }
        let body = col()
            .key(format!("{}-body", self.key))
            .w_full()
            .shrink()
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .child(col().w_full().padding(16.0).child(self.body));
        card = match self.height {
            ModalHeight::Fit => card.child(body),
            ModalHeight::Fixed(h) => card.h(h).child(body.grow(1.0)),
        };
        if let Some(footer) = self.footer {
            card = card
                .child(el().w_full().h(1.0).fill(t.edge).a11y_hidden())
                .child(
                    row()
                        .key(format!("{}-footer", self.key))
                        .w_full()
                        .padding(14.0)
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
            .scrim(el().fill(t.canvas.alpha(SCRIM_ALPHA)))
            .layer_box(col().padding(24.0).center())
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

    #[test]
    fn inside_brackets_sit_four_points_in_from_every_edge() {
        let rects = bracket_rects(200.0, 100.0, space::BRACKET_OFFSET);
        assert_eq!(rects[0][..2], [4.0, 4.0]);
        assert_eq!(rects[7][0] + rects[7][2], 196.0);
        assert_eq!(rects[7][1] + rects[7][3], 96.0);
    }
}
