use rune::{Color, Curve, Easing, El, ScrollSpec, Shape, canvas_with, col, el, row, text};
use rune_kit::Kit;

use super::button::{Button, Tier, icon_button};
pub use super::icons::{bell_glyph, search_glyph};
use super::ty;
use crate::tokens::{Tokens, motion, space};

pub fn quick(e: El) -> El {
    let out = || Curve::tween(motion::PRESS, Easing::EASE_OUT);
    e.hover_motion(rune::Anim::INSTANT, out())
        .press_motion(rune::Anim::INSTANT, out())
}

pub fn lift(t: &Tokens, e: El) -> El {
    e.shadow(0.5, 1.5, t.contact).box_shadow(rune::Shadow {
        y: 0.5,
        color: t.glint,
        inset: true,
        ..rune::Shadow::default()
    })
}

pub fn elevate(t: &Tokens, e: El, far: f32) -> El {
    e.shadow(far, far * 2.0, t.drop_far)
        .shadow(far / 2.0, far, t.drop_near)
        .box_shadow(rune::Shadow {
            y: 0.5,
            color: t.glint,
            inset: true,
            ..rune::Shadow::default()
        })
}

pub fn help_look(t: &Tokens, reduced: bool) -> rune::HelpLook {
    let drop = |y: f32, blur: f32, color: Color| rune::Shadow {
        y,
        blur,
        color,
        ..rune::Shadow::default()
    };
    let look = rune::HelpLook::system(t.dark)
        .fill(t.button)
        .ink(t.text)
        .ring(space::HAIRLINE, t.ring)
        .radius(space::CORNER)
        .padding(space::S, space::XS + space::HAIRLINE)
        .font(ty::CAPTION)
        .max_width(Some(space::TIP_W))
        .gap(space::XS)
        .margin(space::S)
        .delay(motion::TIP_DELAY)
        .skip_delay(motion::TIP_SKIP)
        .on_focus(true)
        .shadows([
            drop(space::XS, space::S, t.drop_far),
            drop(space::HAIRLINE, space::XS, t.drop_near),
        ])
        .keycaps(t.edge, t.muted, ty::PILL, true)
        .keycap_shape(
            space::KEYCAP,
            space::XS,
            space::XS,
            space::HAIRLINE * 2.0,
            space::S,
        )
        .keycap_icon(rune::HelpKey::modifier_icon);
    if reduced {
        look
    } else {
        look.fade(motion::TIP_IN, motion::TIP_OUT, motion::TIP_SCALE)
    }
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
        Curve::tween(motion::SHEET_OUT, Easing::EASE_IN),
    )
}

pub fn focusable(e: El, t: &Tokens) -> El {
    e.focusable(true)
        .focus_ring(space::FOCUS_WEIGHT, space::FOCUS_OFFSET, t.text)
}

pub fn keycap(ink: Color, edge: Color, key: &str) -> El {
    row()
        .h(space::KEYCAP)
        .min_w(space::KEYCAP)
        .px(space::XS)
        .center()
        .radius(space::XS)
        .continuous_corners()
        .border(space::HAIRLINE, edge)
        .child(
            text(key.to_owned())
                .font(ty::CAPTION)
                .color(ink)
                .a11y_hidden(),
        )
        .a11y_hidden()
}

const RETURN_GLYPH: f32 = 10.0;

pub fn return_keycap(ink: Color, edge: Color) -> El {
    return_keycap_with(ink, edge, space::XS)
}

pub fn square_return_keycap(ink: Color, edge: Color) -> El {
    return_keycap_with(ink, edge, 0.0)
}

pub fn square_keycap(ink: Color, edge: Color, key: &str) -> El {
    crate::welcome_look::kbd(ink, edge, key)
}

fn return_keycap_with(ink: Color, edge: Color, radius: f32) -> El {
    let glyph = canvas_with(move |_, _| {
        Shape::new()
            .stroke(vec![[10.0, 1.5], [10.0, 7.0], [2.5, 7.0]], 1.2, ink)
            .stroke(vec![[5.0, 4.5], [2.5, 7.0], [5.0, 9.5]], 1.2, ink)
            .view_box(12.0, 12.0)
    })
    .size(RETURN_GLYPH, RETURN_GLYPH)
    .a11y_hidden();
    row()
        .h(space::KEYCAP)
        .min_w(space::KEYCAP)
        .px(space::XS)
        .center()
        .radius(radius)
        .continuous_corners()
        .border(space::HAIRLINE, edge)
        .child(glyph)
        .a11y_hidden()
}

pub fn rounded(e: El) -> El {
    e.radius(space::CORNER).continuous_corners()
}

pub fn rounded_panel(e: El) -> El {
    e.radius(space::CORNER_PANEL).continuous_corners()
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
        self.0.iter().map(|(s, _)| s.as_str()).collect()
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
    rounded_panel(
        col()
            .padding(space::L)
            .gap(space::COZY)
            .fill(t.frame)
            .border(1.0, t.edge),
    )
}

pub fn titled_panel(t: &Tokens, key: &str, title: &str, body: El) -> El {
    rounded_panel(col())
        .key(key.to_owned())
        .fill(t.frame)
        .border(1.0, t.edge)
        .child(
            row()
                .w_full()
                .h(space::TITLE_ROW)
                .px(space::L)
                .center_y()
                .child(panel_title(t, title, None)),
        )
        .child(el().w_full().h(space::HAIRLINE).fill(t.edge).a11y_hidden())
        .child(body.padding(space::L))
}

pub fn inset(t: &Tokens) -> El {
    rounded(col())
        .padding(space::M)
        .gap(space::SNUG)
        .fill(if t.dark { t.well } else { t.canvas })
}

pub fn floating_card(t: &Tokens) -> El {
    elevate(t, panel(t), FLOATING)
}

pub const FLOATING: f32 = 8.0;
pub const OVERLAY: f32 = 16.0;

pub fn panel_title(t: &Tokens, first: &str, second: Option<&str>) -> El {
    let first_colour = t.text;
    let mut name = first.to_string();
    let mut lines = col()
        .gap(space::TIGHT)
        .child(text(first.to_owned()).font(ty::HEADING).color(first_colour));
    if let Some(second) = second {
        name.push_str(": ");
        name.push_str(second);
        lines = lines.child(text(second.to_owned()).font(ty::BODY).color(t.muted));
    }
    lines.role("heading").level(2).label(sentence_case(&name))
}

pub fn sentence_case(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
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
    let mut r = row().h(space::PILL_H).gap(space::SNUG).center_y();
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

pub fn count_pill(t: &Tokens, n: usize, on_selection: bool) -> El {
    row()
        .key("count")
        .min_w(space::COUNT_H)
        .h(space::COUNT_H)
        .radius(space::COUNT_H / 2.0)
        .px(space::SNUG)
        .center()
        .fill(if on_selection { t.button } else { t.edge })
        .child(
            text(n.to_string())
                .font(ty::READING)
                .color(t.text)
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
                .radius(space::COUNT_SMALL_H / 2.0)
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

pub const APP_MARK: &str = "M24 14H54V22H26V42H54V50H24L18 44V20Z M26 6h4v8h-4Z M26 50h4v8h-4Z M34 6h4v8h-4Z M34 50h4v8h-4Z M42 6h4v8h-4Z M42 50h4v8h-4Z M10 22h8v4h-8Z M10 30h8v4h-8Z M10 38h8v4h-8Z";
pub const APP_DIE: &str = "M34 26H44V38H32V28Z";

pub fn app_icon(t: &Tokens, size: f32) -> El {
    let c = crate::tokens::app_icon();
    let (mark, die) = (c.mark, c.die);
    let art = canvas_with(move |_, _| {
        Shape::new()
            .fill_svg(APP_MARK, mark)
            .fill_svg(APP_DIE, die)
            .view_box(64.0, 64.0)
    })
    .size(size, size)
    .a11y_hidden();
    let tile = el()
        .size(size, size)
        .radius(size * 14.0 / 64.0)
        .continuous_corners()
        .fill(c.bottom)
        .linear_gradient(std::f32::consts::PI, [(0.0, c.top), (1.0, c.bottom)])
        .a11y_hidden()
        .child(art);
    if t.dark {
        tile.border(space::HAIRLINE, t.edge)
    } else {
        tile
    }
}

pub const METER_W: f32 = 110.0;
pub const METER_H: f32 = 4.0;
pub const MARK_H: f32 = 10.0;
const MARK_W: f32 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meter {
    pub share: f32,
    pub over: bool,
    pub mark: Option<f32>,
}

impl Meter {
    pub fn of(value: f64, whole: f64) -> Meter {
        if value.is_nan() || value <= 0.0 {
            return Meter {
                share: 0.0,
                over: false,
                mark: None,
            };
        }
        if whole.is_nan() || whole <= 0.0 || value > whole {
            let at = if whole.is_nan() || whole <= 0.0 {
                0.0
            } else {
                (whole / value) as f32
            };
            return Meter {
                share: 1.0,
                over: true,
                mark: Some(at),
            };
        }
        let share = if value == whole {
            1.0
        } else {
            ((value / whole) as f32).clamp(Meter::least(), Meter::most())
        };
        Meter {
            share,
            over: false,
            mark: None,
        }
    }

    pub fn least() -> f32 {
        METER_H / METER_W
    }

    pub fn most() -> f32 {
        1.0 - METER_H / 2.0 / METER_W
    }
}

pub fn meter(t: &Tokens, m: Meter) -> El {
    let round = METER_H / 2.0;
    let mut track = row()
        .w(METER_W)
        .h(METER_H)
        .radius(round)
        .fill(t.meter_track);
    if m.share > 0.0 {
        track = track.child(
            el().w(m.share * METER_W)
                .h_full()
                .radius(round)
                .fill(t.meter_fill),
        );
    }
    let mut out = row().size(METER_W, MARK_H).center_y().child(track);
    if let Some(at) = m.mark {
        let x = (at * METER_W - MARK_W / 2.0).clamp(0.0, METER_W - MARK_W);
        out = out.child(
            el().key("meter/mark")
                .pin(Some(x), Some(0.0), None, Some(0.0))
                .w(MARK_W)
                .radius(MARK_W / 2.0)
                .fill(t.text),
        );
    }
    out.a11y_hidden()
}

pub fn meter_wide(t: &Tokens, m: Meter) -> El {
    let round = METER_H / 2.0;
    row()
        .grow(1.0)
        .min_w(0.0)
        .h(METER_H)
        .radius(round)
        .fill(t.meter_track)
        .child(el().grow(m.share).h_full().radius(round).fill(t.meter_fill))
        .child(el().grow(1.0 - m.share))
        .a11y_hidden()
}

pub fn meter_row(t: &Tokens, key: &str, name: &str, number: &str, m: Meter) -> El {
    let mut r = row()
        .key(key.to_owned())
        .role("group")
        .label(name.to_owned())
        .gap(space::COZY)
        .center_y()
        .child(meter(t, m))
        .child(
            text(number.to_owned())
                .font(ty::READING)
                .color(t.text)
                .a11y_hidden(),
        );
    if m.over {
        r = r.child(super::state::mark(t, crate::data::Tone::Warn));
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

pub const SEGMENT_PAD: f32 = 2.0;

pub fn segment_pill(t: &Tokens, group: &str, index: usize) -> El {
    lift(
        t,
        el().key(format!("{group}/pill/{index}"))
            .matched(format!("{group}/pill"))
            .matched_in_place()
            .matched_motion(rune::Spring::new(0.28, 0.0))
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .radius(SEGMENT_CORNER)
            .continuous_corners()
            .fill(t.thumb)
            .a11y_hidden(),
    )
}
fn sliding(group: &str, corner: f32, secs: f32) -> El {
    el().key("selected")
        .matched(format!("{group}/selection"))
        .matched_in_place()
        .matched_motion(rune::Spring::new(secs, 0.0))
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .radius(corner)
        .continuous_corners()
        .a11y_hidden()
}

pub fn selection_plate(t: &Tokens, group: &str, corner: f32) -> El {
    lift(
        t,
        sliding(group, corner, motion::SLIDE)
            .fill(t.button)
            .border(space::HAIRLINE, t.ring),
    )
}

pub fn selection_fill(t: &Tokens, group: &str) -> El {
    sliding(group, space::CORNER, motion::SLIDE).fill(t.edge)
}

pub fn selection_fill_quick(t: &Tokens, group: &str) -> El {
    sliding(group, space::CORNER, motion::SLIDE_QUICK).fill(t.edge)
}

pub const SEGMENT_CORNER: f32 = space::CORNER - SEGMENT_PAD;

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
    Segmented { height: f32 },
    Header { height: f32 },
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
        .focus_group();
    let segmented = matches!(style, TabStyle::Segmented { .. } | TabStyle::Header { .. });
    if segmented {
        list = rounded(list)
            .fill(t.track)
            .padding(SEGMENT_PAD)
            .gap(SEGMENT_PAD);
    }
    if matches!(style, TabStyle::Header { .. }) {
        list = list.w_full();
    }
    for (i, it) in items.iter().enumerate() {
        let sel = i == chosen;
        let pick = on_pick.clone();
        let ink = if sel { t.text } else { t.muted };
        let label = text(it.label.clone())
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
            .children((segmented && sel).then(|| segment_pill(t, key, i)))
            .child(label)
            .on_press(move |s: &mut S| pick(s, i));
        tab = match style {
            TabStyle::Bar { height } => tab.h(height).hover_fill(t.raised).press_border(t.text),
            TabStyle::Segmented { height } | TabStyle::Header { height } => {
                let mut tab = tab
                    .h(height - 2.0 * SEGMENT_PAD)
                    .px(space::M)
                    .radius(SEGMENT_CORNER)
                    .continuous_corners()
                    .press_fill(t.edge);
                if matches!(style, TabStyle::Header { .. }) {
                    tab = tab.grow(1.0).min_w(0.0);
                }
                if sel { tab } else { tab.hover_fill(t.raised) }
            }
        };
        if sel && matches!(style, TabStyle::Bar { .. }) {
            tab = tab.child(underline(t));
        }
        list = list.child(quick(focusable(tab, t)));
    }
    list
}

pub fn leading_bar(t: &Tokens) -> El {
    el().key("selected-bar")
        .pin(Some(0.0), Some(space::CORNER), None, Some(space::CORNER))
        .w(space::FOCUS_WEIGHT)
        .radius(space::FOCUS_WEIGHT / 2.0)
        .fill(t.text)
        .a11y_hidden()
}

pub const SWITCH_TRACK: (f32, f32) = (34.0, 20.0);
pub const SWITCH_KNOB: f32 = 16.0;
const SWITCH_PAD: f32 = 2.0;

pub fn toggle(t: &Tokens, key: &str, label: &str, on: bool, enabled: bool) -> El {
    let (w, h) = SWITCH_TRACK;
    let (fill, knob, edge) = match (enabled, on) {
        (false, _) => (crate::tokens::CLEAR, t.faint, t.edge),
        (true, true) => (t.bright, t.bright_ink, t.bright),
        (true, false) => (t.edge, if t.dark { t.text } else { t.well }, t.edge_strong),
    };
    let x = if on {
        w - SWITCH_KNOB - SWITCH_PAD
    } else {
        SWITCH_PAD
    };
    let mut dot = el()
        .key(format!("{key}/knob"))
        .size(SWITCH_KNOB, SWITCH_KNOB)
        .absolute(x, SWITCH_PAD)
        .radius(SWITCH_KNOB / 2.0)
        .fill(knob)
        .lead(rune::Spring::new(0.2, 0.0), rune::Spring::new(0.3, 0.0));
    if enabled {
        dot = dot
            .shadow(1.0, 2.5, t.knob_drop)
            .shadow(0.0, 0.5, t.knob_ring);
    }
    let r = row()
        .key(key.to_owned())
        .role("switch")
        .label(label.to_owned())
        .checked(on)
        .hit()
        .h(h)
        .radius(h / 2.0)
        .gap(space::S)
        .center_y()
        .child(
            el().key(format!("{key}/track"))
                .size(w, h)
                .radius(h / 2.0)
                .fill(fill)
                .border(1.0, edge)
                .motion(rune::tok::motion::SNAP)
                .child(dot)
                .a11y_hidden(),
        );
    if !enabled {
        return focusable(r.disabled(true), t);
    }
    quick(focusable(r, t).press_brightness(0.92))
}

pub fn skeleton_bar(t: &Tokens, kit: &Kit, w: f32, h: f32) -> El {
    rune_kit::Skeleton::new()
        .width(w)
        .height(h)
        .radius(space::CORNER)
        .color(t.skeleton)
        .build(kit)
}

pub fn rolling(
    kit: &Kit,
    key: String,
    value: String,
    font: rune::TextStyle,
    color: Color,
    reduced: bool,
) -> El {
    rune_kit::RollingText::new(key, value)
        .font(font)
        .color(color)
        .reduced_motion(reduced)
        .build(kit)
        .a11y_hidden()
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
    title_end: Option<El>,
    leading: Option<El>,
    over: Option<El>,
}

pub const SCRIM_ALPHA: f32 = 0.6;

pub const TOP_SHEET_Y: f32 = 96.0;

const SHEET_SCALE: f32 = 0.96;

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
            title_end: None,
            leading: None,
            over: None,
        }
    }

    pub fn title_end(mut self, end: El) -> Modal<'a> {
        self.title_end = Some(end);
        self
    }

    pub fn over(mut self, over: Option<El>) -> Modal<'a> {
        self.over = over;
        self
    }

    pub fn leading(mut self, leading: El) -> Modal<'a> {
        self.leading = Some(leading);
        self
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
        self.primary = Some(primary.press_on_return().default_button());
        self
    }

    pub fn person_only(mut self, cancel: El, confirm: Option<El>) -> Modal<'a> {
        let cancel = cancel.autofocus().press_on_return();
        let footer = match confirm {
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

    pub fn card(mut self, t: &Tokens) -> El {
        let mut card = elevate(t, panel(t), OVERLAY)
            .key(format!("{}-card", self.key))
            .w_full()
            .max_w(self.width)
            .padding(0.0)
            .gap(0.0)
            .shrink()
            .min_h(0.0);
        if let Some(title) = &self.title {
            let mut line = row()
                .key(format!("{}-title", self.key))
                .w_full()
                .h(space::SHEET_TITLE_ROW)
                .px(space::L)
                .gap(space::S)
                .center_y()
                .child(
                    text(title.shown())
                        .font(ty::HEADING)
                        .color(t.text)
                        .truncate()
                        .role("heading")
                        .level(2)
                        .label(title.name()),
                );
            if let Some(end) = self.title_end.take() {
                line = line.child(el().grow(1.0)).child(end);
            }
            card = card.child(line);
        }
        let titled = self.title.is_some();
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
            .scroll_edge_fade(space::SCROLL_FADE)
            .child(
                col()
                    .w_full()
                    .px(space::L)
                    .pt(if titled { 0.0 } else { space::L })
                    .pb(space::L)
                    .child(self.body),
            );
        if !self.no_body {
            card = match self.height {
                ModalHeight::Fit => card.child(body),
                ModalHeight::Fixed(h) => card.h(h).child(body.grow(1.0)),
            };
        }
        let scrolls = matches!(self.height, ModalHeight::Fixed(_));
        let footer = match (self.footer, self.primary) {
            (Some(rest), Some(primary)) => Some(row().gap(space::S).child(rest).child(primary)),
            (None, Some(primary)) => Some(primary),
            (rest, None) => rest,
        };
        if footer.is_some() || self.leading.is_some() {
            if scrolls {
                card = card.child(el().w_full().h(space::HAIRLINE).fill(t.edge).a11y_hidden());
            }
            let mut line = row()
                .key(format!("{}-footer", self.key))
                .w_full()
                .padding(space::FOOTER_PAD)
                .center_y();
            if let Some(leading) = self.leading {
                line = line.child(leading);
            }
            line = line.child(el().grow(1.0));
            if let Some(footer) = footer {
                line = line.child(footer);
            }
            card = card.child(line);
        }
        if let Some(over) = self.over {
            card = card.child(over);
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
        let reduced = super::button::reduced_motion();
        let enter = if reduced {
            rune::Transition::opacity()
        } else {
            rune::Transition::scale(SHEET_SCALE).combined(rune::Transition::opacity())
        };
        let card = self.card(t).transition(enter).transition_motion(
            Curve::tween(motion::SHEET_IN, Easing::EASE_OUT),
            Curve::tween(motion::SHEET_OUT, Easing::EASE_IN),
        );
        dialog.content(card).build(layer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_meters_fill_is_its_share() {
        assert_eq!(Meter::of(0.0, 10.0).share, 0.0);
        assert_eq!(Meter::of(5.0, 10.0).share, 0.5);
        assert_eq!(Meter::of(10.0, 10.0).share, 1.0);
    }

    #[test]
    fn any_value_above_zero_shows_at_least_a_round_dot() {
        for v in [0.000_1, 0.1, 1.0] {
            assert_eq!(Meter::of(v, 10_000.0).share, Meter::least(), "{v}");
        }
        assert_eq!(Meter::of(-3.0, 10.0).share, 0.0);
        assert_eq!(Meter::of(f64::NAN, 10.0).share, 0.0);
    }

    #[test]
    fn a_value_below_its_whole_stops_short_of_the_end() {
        let m = Meter::of(8999.0, 9000.0);
        assert_eq!((m.share, m.over, m.mark), (Meter::most(), false, None));
        assert!(Meter::most() < 1.0);
    }

    #[test]
    fn past_the_whole_the_bar_is_full_and_the_mark_is_where_the_whole_falls() {
        let m = Meter::of(12_000.0, 9000.0);
        assert_eq!((m.share, m.over, m.mark), (1.0, true, Some(0.75)));
        assert_eq!(Meter::of(18_000.0, 9000.0).mark, Some(0.5));
        let m = Meter::of(1.0, 0.0);
        assert_eq!((m.share, m.over, m.mark), (1.0, true, Some(0.0)));
        assert_eq!(Meter::of(0.0, 0.0).share, 0.0);
    }

    #[test]
    fn a_label_shows_its_words_as_written_with_the_persons_names() {
        let l = Label::words("Install hook in ").then_verbatim("work2");
        assert_eq!(l.shown(), "Install hook in work2");
        assert_eq!(l.name(), "Install hook in work2");
        let l = Label::words("Missed 1 · ").then_verbatim("acme/web");
        assert_eq!(l.shown(), "Missed 1 · acme/web");
        assert_eq!(Label::from("Copy command").shown(), "Copy command");
    }
}
