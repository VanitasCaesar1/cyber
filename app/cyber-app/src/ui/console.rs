//! The console's parts (`docs/designs/app-console.md`, Components): panel, floating card,
//! brackets, pill, square button, rail button, tick meter and the tab list.
//!
//! The look is square corners, one-point hairlines, uppercase Geist Mono labels and greys with
//! colour only on state. Every part takes the appearance's [`Tokens`] and returns an element;
//! none keeps state. Each has a plain fallback in the design; none was needed.
//!
//! Rules every part follows:
//!
//! * A press or hover changes the fill within [`motion::PRESS`] (80 ms), instant with Reduce
//!   Motion; a press turns the edge to the text colour.
//! * Every focusable part draws the focus ring: 1.5 points in the text colour, 2 points outside.
//! * A label is uppercase by the part, never a command, path, id or repository name. The
//!   accessible name is the words as the caller gave them, in sentence case.

use rune::{Color, Curve, Easing, El, LineCap, ScrollSpec, Shape, canvas_with, col, el, row, text};
use rune_kit::Kit;

use super::ty;
use crate::tokens::{Tokens, motion, space};

// ------------------------------------------------------------------ shared

/// A control's hover and press timing: [`motion::PRESS`] each way.
fn quick(e: El) -> El {
    let c = || Curve::tween(motion::PRESS, Easing::EASE_OUT);
    e.hover_motion(c(), c()).press_motion(c(), c())
}

/// The focus ring every focusable part draws: 1.5 points, 2 points outside, in the text colour.
pub fn focusable(e: El, t: &Tokens) -> El {
    e.focusable(true)
        .focus_ring(space::FOCUS_WEIGHT, space::FOCUS_OFFSET, t.text)
}

// ------------------------------------------------------------------- label

/// The words on a pill or a button: uppercase for what Cyber says, verbatim for what comes from
/// the person's files and names (a repository, a profile, a chip, a skill, a path, a command, an
/// id), which keeps its case even inside an uppercase label ("INSTALL HOOK IN work2"). The
/// accessible name is all of it as written. A plain `&str` or `String` is all words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label(Vec<(String, bool)>);

impl Label {
    /// Words Cyber says, shown in capitals.
    pub fn words(s: impl Into<String>) -> Label {
        Label(vec![(s.into(), true)])
    }

    /// More words, shown in capitals.
    pub fn then(mut self, s: impl Into<String>) -> Label {
        self.0.push((s.into(), true));
        self
    }

    /// Something from the person's files or names, shown as it is.
    pub fn then_verbatim(mut self, s: impl Into<String>) -> Label {
        self.0.push((s.into(), false));
        self
    }

    /// As drawn: the words uppercased, the verbatim parts untouched.
    pub fn shown(&self) -> String {
        self.0
            .iter()
            .map(|(s, up)| if *up { s.to_uppercase() } else { s.clone() })
            .collect()
    }

    /// As a screen reader reads it: as written.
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

// ------------------------------------------------------------------ panels

/// A panel: the frame fill, a one-point hairline edge and square corners. Inline panels have
/// hairlines only; brackets are for what is a separate piece ([`floating_card`], [`brackets`]).
pub fn panel(t: &Tokens) -> El {
    col()
        .padding(16.0)
        .gap(10.0)
        .fill(t.frame)
        .border(1.0, t.edge)
}

/// A panel that opens with an uppercase title row over a hairline, then `body`.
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

/// An inset area inside a panel: the well, with a hairline edge. A card of a row, a drawing, an
/// input's ground.
pub fn inset(t: &Tokens) -> El {
    col()
        .padding(12.0)
        .gap(6.0)
        .fill(t.well)
        .border(1.0, t.edge)
}

/// A floating card: a panel with brackets outside it and a shadow under it. Detail cards over
/// the map, sheets and the search dialog are this.
pub fn floating_card(t: &Tokens) -> El {
    let (y, blur, color) = t.shadow;
    brackets_around(t, panel(t), Bracket::Outside).shadow(y, blur, color)
}

/// A panel's title: at most two uppercase lines, the lead panel's first line in the text colour
/// and the rest muted. Its accessible name is the words in sentence case, so a screen reader
/// reads words, not letters.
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

/// "CYBER IS WORKING" is read as "Cyber is working": the first letter up, the rest as written.
fn sentence_case(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

// ---------------------------------------------------------------- brackets

/// Where a box's brackets sit: [`Outside`](Bracket::Outside) a floating card, a sheet or the
/// dialog, [`Inside`](Bracket::Inside) the top bar and the rail, which are flush with the
/// window's edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bracket {
    Outside,
    Inside,
}

/// The eight rectangles `[x, y, w, h]` of four corner brackets on a canvas `w` by `h`: two
/// strokes a corner, [`space::BRACKET_LEN`] long and [`space::BRACKET_WEIGHT`] thick, each
/// corner's outer edges `edge` points in from the canvas's. Pure, so the shape is tested
/// without drawing.
pub fn bracket_rects(w: f32, h: f32, edge: f32) -> [[f32; 4]; 8] {
    let (len, k) = (space::BRACKET_LEN, space::BRACKET_WEIGHT);
    let (l, t, r, b) = (edge, edge, w - edge, h - edge);
    [
        // top left
        [l, t, len, k],
        [l, t, k, len],
        // top right
        [r - len, t, len, k],
        [r - k, t, k, len],
        // bottom left
        [l, b - k, len, k],
        [l, b - len, k, len],
        // bottom right
        [r - len, b - k, len, k],
        [r - k, b - len, k, len],
    ]
}

/// The bracket overlay for a box: it takes no input and is out of the accessibility tree. An
/// outside overlay reaches past the box by the offset plus a stroke, so each stroke's inner
/// edge is [`space::BRACKET_OFFSET`] outside the box; an inside one fills the box, each stroke's
/// outer edge that far in.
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

/// `e` with its brackets: the overlay is added as its last child.
pub fn brackets_around(t: &Tokens, e: El, placement: Bracket) -> El {
    e.child(brackets(t, placement))
}

// ------------------------------------------------------------------- pill

/// A pill: an edge-strong box, an uppercase mono label and an optional state dot. Its
/// accessible name is the label as written.
pub fn pill(t: &Tokens, label: impl Into<Label>, dot: Option<Color>) -> El {
    let label = label.into();
    let mut r = row()
        .h(20.0)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .border(1.0, t.edge_strong);
    if let Some(c) = dot {
        // Drawn from real state only: the caller passes the state's colour.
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

/// A count in a bright pill: the bell's count. Bright ink on a bright fill.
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

// ----------------------------------------------------------------- buttons

/// A square button: edge strong, uppercase mono label. The one primary button of a screen is
/// bright with bright ink. Hover turns the fill to raised (on the primary one, to muted); a press
/// turns the edge to the text colour. The accessible name is the label as written.
pub fn button(t: &Tokens, key: &str, label: impl Into<Label>, primary: bool) -> El {
    button_in(t, key, label.into(), primary, true, false)
}

/// [`button`] that can be unavailable: faint words, an edge-coloured edge and no hover, and the
/// press does nothing.
pub fn button_enabled(
    t: &Tokens,
    key: &str,
    label: impl Into<Label>,
    primary: bool,
    enabled: bool,
) -> El {
    button_in(t, key, label.into(), primary, enabled, false)
}

/// [`button`] for one that opens something else: "↗" after the words, not in the name.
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
        // Faint words, an edge-coloured edge and no hover. It still takes focus, so a keyboard
        // user can find it and read why.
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

/// A square icon button for the rail: 36 points, a tooltip with its name and key, an accessible
/// name, and a count in a bright pill when `count` is above zero. `busy` shows its pressed state
/// (the raised fill and a text-colour edge) while what it does is running.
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

/// The search glyph: a lens and its handle.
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

/// The bell glyph.
pub fn bell_glyph(t: &Tokens) -> El {
    let ink = t.text;
    // Stroke widths stay in points when a view box stretches the path.
    canvas_with(move |_, _| {
        Shape::new()
            .stroke_svg("M6 17V11a6 6 0 0 1 12 0v6", 1.5, LineCap::Butt, ink)
            .stroke_svg("M4 17h16", 1.5, LineCap::Butt, ink)
            .stroke_svg("M10 20.5a2 2 0 0 0 4 0", 1.5, LineCap::Butt, ink)
            .view_box(24.0, 24.0)
    })
    .size(18.0, 18.0)
}

/// The read-again glyph: an open ring and an arrowhead.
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

// -------------------------------------------------------------------- mark

/// The Cyber mark at its 16-pixel cut, `size` points square: a chip seen from above, its body a
/// C with its two left corners cut, a die inside and two pins on each closed side. The pixel
/// rectangles are the mark's own drawing for 20 points and under (`docs/designs/cyber-mark.md`,
/// "The 16-pixel cut"), in the text colour.
pub fn cyber_mark(t: &Tokens, size: f32) -> El {
    const PIXELS: [[f32; 4]; 12] = [
        // The body: arms, the bar, and the two cut corners left out.
        [5.0, 3.0, 9.0, 1.0],
        [4.0, 4.0, 10.0, 1.0],
        [4.0, 5.0, 2.0, 6.0],
        [4.0, 11.0, 10.0, 1.0],
        [5.0, 12.0, 9.0, 1.0],
        // The die.
        [8.0, 6.0, 4.0, 4.0],
        // Pins above, below and on the left.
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

// -------------------------------------------------------------- tick meter

/// A tick meter's ticks.
pub const TICKS: usize = 32;
/// One tick's width and the gap after it, in points.
pub const TICK_W: f32 = 2.0;
pub const TICK_GAP: f32 = 1.5;
/// A tick's height, and the cursor tick's, a quarter taller.
pub const TICK_H: f32 = 14.0;
pub const CURSOR_H: f32 = TICK_H * 1.25;

/// What a tick meter draws, from its arithmetic alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticks {
    /// How many of the 32 are lit.
    pub lit: usize,
    /// Past the whole: all 32 are lit and a warn dot follows the number.
    pub over: bool,
    /// The cursor tick, a quarter taller, by its number from 1 to 32 along the track: where the
    /// whole falls when the scale has become the value. Set only when over.
    pub cursor: Option<usize>,
}

impl Ticks {
    /// The meter for `value` against `whole` (a budget, a cap or a total).
    ///
    /// Up to the whole, the lit count is `round(32 × value ÷ whole)`, at least 1 for any value
    /// above zero and at most 31 for any value below the whole (a full track says the whole is
    /// reached). Past the whole the scale becomes the value: all 32 are lit and the cursor sits
    /// at tick `round(32 × whole ÷ value)`. A `whole` of zero or less has no share, so any
    /// value above zero is past it, with the cursor on tick 1.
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
            // At the whole the track is full; below it never quite.
            lit: if value == whole {
                TICKS
            } else {
                lit.clamp(1, TICKS - 1)
            },
            over: false,
            cursor: None,
        }
    }

    /// The track's width in points.
    pub fn width() -> f32 {
        TICKS as f32 * TICK_W + (TICKS - 1) as f32 * TICK_GAP
    }
}

/// The meter's drawing alone, for [`meter_row`] and the layouts that place a number elsewhere.
/// It carries no value: its number must be beside it, so it is out of the accessibility tree.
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

/// A meter with its number beside it, and a warn dot after the number when it is past the whole,
/// named as one group: "Sessions, 23 of 24". `number` is the text shown ("23"), `name` the
/// sentence the screen reader reads.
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

// ---------------------------------------------------------- tabs and cells

/// One entry of a [`tab_list`]: its key, the words shown (uppercased by the
/// part) and its accessible name.
#[derive(Clone, Debug)]
pub struct Item {
    pub key: String,
    pub label: String,
    pub name: String,
}

impl Item {
    /// An item whose accessible name is its label.
    pub fn new(key: impl Into<String>, label: impl Into<String>) -> Item {
        let label = label.into();
        Item {
            key: key.into(),
            name: label.clone(),
            label,
        }
    }

    /// The same item with another accessible name (a count read as words).
    pub fn named(mut self, name: impl Into<String>) -> Item {
        self.name = name.into();
        self
    }
}

/// The underline of a chosen tab or cell: 1.5 points in the text colour along its foot.
fn underline(t: &Tokens) -> El {
    el().key("underline")
        .pin(Some(0.0), None, Some(0.0), Some(0.0))
        .h(space::FOCUS_WEIGHT)
        .fill(t.text)
        .a11y_hidden()
}

/// How a tab is drawn.
#[derive(Clone, Copy, Debug)]
pub enum TabStyle {
    /// The top bar's section tabs: uppercase text the height of the bar, no box.
    Bar { height: f32 },
    /// The tab strip's cut-corner tabs, over `behind`, the colour they sit on.
    Cut { height: f32, behind: Color },
}

/// A tab list: one tab stop, Left and Right move between the tabs and Return or Space opens
/// the one focused. The chosen tab's state is `selected` and it carries the underline; selection
/// is never a fill alone. `on_pick` gets the index.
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
                    // The cut corner: a triangle in the colour behind, and its diagonal edge.
                    let c = space::TAB_CUT;
                    Shape::new().fill([[w - c, 0.0], [w, 0.0], [w, c]], behind)
                })
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .a11y_hidden();
                // The outline follows the cut: a square border would run its top and right
                // edges on past the diagonal, into the corner the cut leaves open.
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

/// The bar on the leading edge of a chosen item in a column (the Settings section list, search
/// results, Memory rows, Loadout sockets): 1.5 points in the text colour. Selection is never a
/// fill alone. The caller adds it as a child of the chosen row.
pub fn leading_bar(t: &Tokens) -> El {
    el().key("selected-bar")
        .pin(Some(0.0), Some(0.0), None, Some(0.0))
        .w(space::FOCUS_WEIGHT)
        .fill(t.text)
        .a11y_hidden()
}

// ----------------------------------------------------------- square switch

/// The square switch's track and knob, in points.
pub const SWITCH_TRACK: (f32, f32) = (36.0, 20.0);
pub const SWITCH_KNOB: f32 = 12.0;

/// The square switch (the kit's `Switch` is a round pill): a square track, a square knob that
/// sits at the end the state names, and the word ON or OFF beside it, so the state is never the
/// knob's place or a colour alone. It is a switch with a checked state, named `label`; pressing
/// is the caller's `on_press`. A switch that can't be pressed (`enabled` false) has faint words,
/// an edge-coloured track and no hover. The caller moves the knob when what it writes has
/// landed, never before.
pub fn square_switch(t: &Tokens, key: &str, label: &str, on: bool, enabled: bool) -> El {
    let (w, h) = SWITCH_TRACK;
    let (fill, knob, edge) = match (enabled, on) {
        (false, _) => (Color::TRANSPARENT, t.faint, t.edge),
        (true, true) => (t.bright, t.bright_ink, t.bright),
        (true, false) => (t.well, t.muted, t.edge_strong),
    };
    // The knob sits at the end the state names: a spacer takes the rest of the track.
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

// ---------------------------------------------------------------- skeleton

/// One loading placeholder bar: square, in the skeleton token, which reads at 1.3:1 or better on
/// the frame, the well and the canvas in both appearances (the kit's own bar is nearly invisible
/// in light). It pulses like the kit's, holds still with Reduce Motion and is out of the
/// accessibility tree.
pub fn skeleton_bar(t: &Tokens, kit: &Kit, w: f32, h: f32) -> El {
    rune_kit::Skeleton::new()
        .width(w)
        .height(h)
        .radius(space::CORNER)
        .color(t.skeleton)
        .build(kit)
}

// ------------------------------------------------------------------- modal

/// How tall a [`Modal`] is: as tall as its content, or fixed with the body scrolling.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ModalHeight {
    Fit,
    Fixed(f32),
}

/// A sheet or the search dialog: a floating card (brackets 4 points outside it and the shadow)
/// over a scrim of the canvas at 60% with no blur. It is Rune's headless dialog, so the modal
/// focus trap, Escape and a press on the scrim closing it, and the focus returning to the
/// control that opened it all stay. A title row (uppercase, over a hairline) is optional; the
/// footer, when there is one, sits under a hairline at the right.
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

/// The scrim's opacity: the canvas at 60%.
pub const SCRIM_ALPHA: f32 = 0.60;

impl<'a> Modal<'a> {
    /// A modal keyed `key` (its panel is `{key}-dialog`), named `name` for a screen reader, with
    /// `body`.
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

    /// An uppercase title row over a hairline. The person's names in it keep their case and the
    /// accessible name is the title as written ([`Label`]).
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

    /// The keyed control focus goes back to when the modal closes.
    pub fn focus_return(mut self, trigger: impl Into<String>) -> Modal<'a> {
        self.focus_return = Some(trigger.into());
        self
    }

    /// The card alone: title row, scrolling body and footer inside a floating card. Pure, so
    /// tests look at it without a runtime.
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

    /// Adds the scrim and the card to `layer`, with `on_close` for Escape and a press on the
    /// scrim.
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

// ------------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_meters_lit_count_is_the_share_rounded() {
        assert_eq!(Ticks::of(0.0, 10.0).lit, 0);
        assert_eq!(Ticks::of(5.0, 10.0).lit, 16);
        // 23 of 24: 30.67 rounds to 31.
        assert_eq!(Ticks::of(23.0, 24.0).lit, 31);
        // Halves round up: 1 of 64 is exactly half a tick.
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
        // 8999 of 9000 is 31.99 ticks: it rounds to 32 but a full track says the whole is reached.
        let t = Ticks::of(8999.0, 9000.0);
        assert_eq!((t.lit, t.over, t.cursor), (31, false, None));
        let t = Ticks::of(9000.0, 9000.0);
        assert_eq!((t.lit, t.over, t.cursor), (32, false, None));
        // The bound holds at the lowest end too.
        assert_eq!(Ticks::of(1.0, 1.000_000_1).lit, 31);
    }

    #[test]
    fn past_the_whole_the_scale_becomes_the_value_and_the_cursor_is_where_the_whole_falls() {
        // The design's two examples: 9 120 of 9 000 puts the cursor at tick 32 (31.6 rounded),
        // and 12 000 of 9 000 at tick 24.
        let t = Ticks::of(9120.0, 9000.0);
        assert_eq!((t.lit, t.over, t.cursor), (32, true, Some(32)));
        let t = Ticks::of(12_000.0, 9000.0);
        assert_eq!((t.lit, t.over, t.cursor), (32, true, Some(24)));
        // Twice the whole: halfway.
        let t = Ticks::of(18_000.0, 9000.0);
        assert_eq!(t.cursor, Some(16));
        // Far over: the cursor stays on the track, on tick 1.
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
        // The four corner points are the box's corners.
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
