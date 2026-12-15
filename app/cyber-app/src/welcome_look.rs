use rune::{Color, El, Shape, TextStyle, canvas_with, col, el, row, text};

use crate::data::Tone;
use crate::tokens::{Tokens, faded, space};
use crate::ui::{console, icons, state};

pub const STAGE_W: f32 = 928.0;
pub const WORDS_W: f32 = 372.0;
pub const HERO_WORDS_W: f32 = 500.0;
pub const GUTTER: f32 = 24.0;
pub const MARGIN: f32 = 48.0;
pub const MARGIN_NARROW: f32 = 32.0;
pub const TOP_PAD: f32 = 58.0;
pub const HERO_TOP_PAD: f32 = 85.0;
pub const STEP_PAD: f32 = 10.0;
pub const STEP_GAP: f32 = 6.0;
pub const RULE: f32 = 1.5;
pub const MARK: f32 = 18.0;
pub const MARK_VIEW: f32 = 64.0;
pub const VERSION_PX: f32 = 6.0;
pub const VERSION_PY: f32 = 3.0;
pub const VERSION_GAP: f32 = 5.0;
pub const VERSION_VALUE_W: f32 = 33.0;
pub const BRACKET: f32 = 10.0;
pub const BRACKET_OUT: f32 = -4.0;
pub const HEAD_H: f32 = 34.0;
pub const TAB_PX: f32 = 13.0;
pub const OUT_PX: f32 = 16.0;
pub const OUT_PY: f32 = 14.0;
pub const CAP_PX: f32 = 14.0;
pub const CAP_PY: f32 = 9.0;
pub const FACT_PY: f32 = 9.0;
pub const TICK_H: f32 = 10.0;
pub const TICK_GAP: f32 = 3.0;
pub const TICKS: usize = 48;
pub const MINI_W: f32 = 5.0;
pub const MINI_H: f32 = 9.0;
pub const MINI_GAP: f32 = 2.0;
pub const MINI_TICKS: usize = 10;
pub const BUTTON_H: f32 = 40.0;
pub const BUTTON_SM_H: f32 = 32.0;
pub const BUTTON_PX: f32 = 16.0;
pub const BUTTON_SM_PX: f32 = 12.0;
pub const BUTTON_GAP: f32 = 9.0;
pub const KBD_PX: f32 = 5.0;
pub const KBD_PY: f32 = 3.0;
pub const BOX: f32 = 14.0;
pub const TILE_PX: f32 = 18.0;
pub const TILE_TOP: f32 = 16.0;
pub const TILE_BOTTOM: f32 = 14.0;
pub const CELL_PX: f32 = 18.0;
pub const CELL_PY: f32 = 20.0;
pub const CELL_GAP: f32 = 14.0;
pub const TABLE_PX: f32 = 14.0;
pub const TABLE_PY: f32 = 12.0;
pub const CARD_PX: f32 = 18.0;
pub const CARD_PY: f32 = 14.0;
pub const CARD_FOOT_PY: f32 = 11.0;
pub const CHIP_PX: f32 = 11.0;
pub const CHIP_PY: f32 = 9.0;
pub const ROW_H: f32 = 30.0;
pub const DOT: f32 = 7.0;
pub const LEDE_TOP: f32 = 16.0;
pub const FACTS_TOP: f32 = 22.0;
pub const HEADLINE_GAP: f32 = 12.0;
pub const HERO_HEADLINE_GAP: f32 = 14.0;
pub const FACTS_EXTRA: f32 = 6.0;
pub const LEAVE_W: f32 = 144.0;
pub const PRIMARY_W: f32 = 176.0;
pub const RESUME_PL: f32 = 14.0;

pub const H1: TextStyle = TextStyle::new(50.0, 600.0).tracking(-2.25).lh(48.0);
pub const H1_SMALL: TextStyle = TextStyle::new(42.0, 600.0).tracking(-1.9).lh(41.0);
pub const H2: TextStyle = TextStyle::new(30.0, 600.0).tracking(-0.9).lh(32.0);
pub const H2_SMALL: TextStyle = TextStyle::new(26.0, 600.0).tracking(-0.8).lh(28.0);
pub const LEDE: TextStyle = TextStyle::new(14.5, 400.0).lh(22.5);
pub const FACT: TextStyle = TextStyle::new(13.0, 400.0).lh(20.0);
pub const FACT_CODE: TextStyle = TextStyle::new(11.5, 400.0).mono().lh(19.5);
pub const FACT_LABEL: TextStyle = TextStyle::new(10.0, 500.0).mono().tracking(0.6).lh(19.0);
pub const LABEL: TextStyle = TextStyle::new(10.5, 500.0).mono().tracking(0.63).lh(15.0);
pub const TINY: TextStyle = TextStyle::new(9.5, 500.0).mono().tracking(0.57).lh(12.0);
pub const KBD: TextStyle = TextStyle::new(9.5, 500.0).mono().tracking(0.19).lh(12.0);
pub const BTN: TextStyle = TextStyle::new(11.0, 500.0).mono().tracking(0.66).lh(14.0);
pub const BTN_SM: TextStyle = TextStyle::new(10.5, 500.0).mono().tracking(0.63).lh(14.0);
pub const TAB: TextStyle = TextStyle::new(11.0, 500.0).mono().lh(14.0);
pub const OUT: TextStyle = TextStyle::new(12.0, 400.0).mono().lh(20.0);
pub const OUT_SMALL: TextStyle = TextStyle::new(11.5, 400.0).mono().lh(16.0);
pub const STEP: TextStyle = TextStyle::new(10.5, 500.0).mono().tracking(0.63).lh(13.0);
pub const BRAND: TextStyle = TextStyle::new(12.0, 600.0).mono().tracking(1.44).lh(14.0);
pub const VERSION: TextStyle = TextStyle::new(10.0, 500.0).mono().tracking(0.4).lh(12.0);
pub const TILE: TextStyle = TextStyle {
    features: "'tnum' 1",
    ..TextStyle::new(42.0, 600.0).tracking(-1.68).lh(42.0)
};
pub const TILE_SMALL: TextStyle = TextStyle {
    features: "'tnum' 1",
    ..TextStyle::new(34.0, 600.0).tracking(-1.36).lh(36.0)
};
pub const CARD_TITLE: TextStyle = TextStyle::new(19.0, 600.0).tracking(-0.23).lh(25.0);
pub const NAME: TextStyle = TextStyle::new(15.0, 500.0).lh(20.0);
pub const CLOCK: TextStyle = TextStyle {
    features: "'tnum' 1",
    ..TextStyle::new(64.0, 600.0).tracking(-2.88).lh(64.0)
};
pub const NEXT_NUMBER: TextStyle = TextStyle::new(11.0, 500.0).mono().lh(18.0);
pub const NEXT_TITLE: TextStyle = TextStyle::new(14.5, 500.0).lh(20.0);
pub const NEXT_BODY: TextStyle = TextStyle::new(13.0, 400.0).lh(19.0);
pub const CHIP: TextStyle = TextStyle::new(10.0, 500.0).mono().tracking(0.4).lh(12.0);
pub const POSITION: TextStyle = TextStyle::new(10.5, 500.0).mono().tracking(0.63).lh(14.0);
pub const STEPPER: TextStyle = TextStyle::new(11.0, 400.0).lh(14.0);
pub const ZONE: TextStyle = TextStyle::new(12.5, 400.0).lh(16.0);
pub const LIVE_TIME: TextStyle = TextStyle::new(10.0, 500.0).mono().tracking(0.6).lh(12.0);
pub const LIVE_PX: f32 = 16.0;
pub const LIVE_PY: f32 = 14.0;
pub const LIVE_TOP: f32 = 12.0;
pub const NOTE: TextStyle = TextStyle::new(12.0, 400.0).lh(18.0);

pub fn caps(words: &str) -> String {
    words.to_uppercase()
}

pub fn lower(words: &str) -> String {
    let mut out = String::with_capacity(words.len());
    for (i, word) in words.split(' ').enumerate() {
        if i > 0 {
            out.push(' ');
        }
        if word == "Mac" || word.chars().nth(1).is_some_and(char::is_uppercase) {
            out.push_str(word);
        } else {
            out.push_str(&word.to_lowercase());
        }
    }
    out
}

pub fn label(t: &Tokens, words: &str) -> El {
    text(caps(words))
        .font(LABEL)
        .color(t.muted)
        .nowrap()
        .a11y_hidden()
}

pub fn tiny(t: &Tokens, words: &str, tone: Option<Tone>) -> El {
    row()
        .gap(space::S)
        .center_y()
        .children(tone.map(|tone| dot(t, tone)))
        .child(
            text(caps(words))
                .font(TINY)
                .color(t.muted)
                .nowrap()
                .a11y_hidden(),
        )
        .a11y_hidden()
}

pub fn dot(t: &Tokens, tone: Tone) -> El {
    el().size(DOT, DOT)
        .radius(DOT / 2.0)
        .fill(state::tone_color(t, tone))
        .a11y_hidden()
}

pub fn dot_off(t: &Tokens) -> El {
    el().size(DOT, DOT)
        .radius(DOT / 2.0)
        .fill(t.faint)
        .a11y_hidden()
}

pub fn underline(ink: rune::Color, inset: f32) -> El {
    el().pin(Some(inset), None, Some(inset), Some(-space::HAIRLINE))
        .h(RULE)
        .fill(ink)
        .a11y_hidden()
}

pub fn mark(ink: rune::Color) -> El {
    canvas_with(move |_, _| {
        Shape::new()
            .fill_svg(console::APP_MARK, ink)
            .fill_svg(console::APP_DIE, ink)
            .view_box(MARK_VIEW, MARK_VIEW)
    })
    .size(MARK, MARK)
    .a11y_hidden()
}

pub fn tab(t: &Tokens, title: &str, on: bool) -> El {
    let mut r = row()
        .h_full()
        .px(TAB_PX)
        .center_y()
        .border_sides([0.0, space::HAIRLINE, 0.0, 0.0], t.edge);
    if on {
        r = r.fill(t.well).child(underline(t.text, 0.0));
    }
    r.child(
        text(lower(title))
            .font(TAB)
            .color(if on { t.text } else { t.muted })
            .nowrap()
            .a11y_hidden(),
    )
}

pub fn tab_button(t: &Tokens, key: &str, title: &str, on: bool) -> El {
    console::focusable(
        tab(t, title, on)
            .key(key.to_owned())
            .role("tab")
            .label(title.to_owned())
            .a11y_selected(on)
            .hit(),
        t,
    )
}

pub fn head(t: &Tokens, key: &str, title: &str, aside: Option<El>) -> El {
    head_tabs(t, key, vec![tab(t, title, true)], aside)
}

pub fn head_tabs(t: &Tokens, key: &str, tabs: Vec<El>, aside: Option<El>) -> El {
    row()
        .key(key.to_owned())
        .w_full()
        .h(HEAD_H)
        .center_y()
        .border_sides([0.0, 0.0, space::HAIRLINE, 0.0], t.edge)
        .children(tabs)
        .child(el().grow(1.0))
        .children(aside.map(|a| row().pr(TAB_PX).center_y().child(a)))
}

pub fn panel(t: &Tokens) -> El {
    col()
        .fill(t.frame)
        .border(space::HAIRLINE, t.edge)
        .padding(space::HAIRLINE)
}

pub fn well(t: &Tokens) -> El {
    col().w_full().fill(t.well)
}

pub fn out(t: &Tokens) -> El {
    well(t).px(OUT_PX).py(OUT_PY)
}

pub fn caption(t: &Tokens, words: &str) -> El {
    row()
        .w_full()
        .px(CAP_PX)
        .py(CAP_PY)
        .fill(t.frame)
        .border_sides([space::HAIRLINE, 0.0, 0.0, 0.0], t.edge)
        .child(
            text(words.to_owned())
                .font(NOTE)
                .color(t.faint)
                .wrap()
                .grow(1.0)
                .min_w(0.0)
                .a11y_hidden(),
        )
}

pub fn ticks(t: &Tokens, on: usize, total: usize) -> El {
    let mut r = row().w_full().gap(TICK_GAP).a11y_hidden();
    for i in 0..total {
        r = r.child(el().grow(1.0).h(TICK_H).fill(if i < on {
            t.meter_fill
        } else {
            t.meter_track
        }));
    }
    r
}

pub fn ticks_of(t: &Tokens, share: f32) -> El {
    let on = (share.clamp(0.0, 1.0) * TICKS as f32).round() as usize;
    ticks(t, on, TICKS)
}

pub fn mini_ticks(t: &Tokens, on: usize, total: usize) -> El {
    let mut r = row().gap(MINI_GAP).a11y_hidden();
    for i in 0..total {
        r = r.child(el().size(MINI_W, MINI_H).fill(if i < on {
            t.meter_fill
        } else {
            t.meter_track
        }));
    }
    r
}

pub fn brackets(t: &Tokens, e: El) -> El {
    bracketed(t, e, row(), BRACKET_OUT)
}

pub fn brackets_wide(t: &Tokens, e: El) -> El {
    bracketed(t, e, row().w_full(), 0.0)
}

fn bracketed(t: &Tokens, e: El, frame: El, out: f32) -> El {
    let corner = |left: Option<f32>, top: Option<f32>, right: Option<f32>, bottom: Option<f32>| {
        let sides = [
            if top.is_some() { RULE } else { 0.0 },
            if right.is_some() { RULE } else { 0.0 },
            if bottom.is_some() { RULE } else { 0.0 },
            if left.is_some() { RULE } else { 0.0 },
        ];
        el().pin(left, top, right, bottom)
            .size(BRACKET, BRACKET)
            .border_sides(sides, t.text)
            .a11y_hidden()
    };
    let o = Some(out);
    frame
        .child(e)
        .child(corner(o, o, None, None))
        .child(corner(None, o, o, None))
        .child(corner(o, None, None, o))
        .child(corner(None, None, o, o))
}

pub fn kbd(ink: rune::Color, edge: rune::Color, key: &str) -> El {
    row()
        .px(KBD_PX)
        .py(KBD_PY)
        .center()
        .border(space::HAIRLINE, edge)
        .child(
            text(key.to_owned())
                .font(KBD)
                .color(ink)
                .nowrap()
                .a11y_hidden(),
        )
        .a11y_hidden()
}

pub fn fact_label(t: &Tokens, words: &str) -> El {
    text(caps(words))
        .font(FACT_LABEL)
        .color(t.faint)
        .nowrap()
        .a11y_hidden()
}

pub const LOG_LABEL_W: f32 = 120.0;
pub const STEPPER_W: f32 = 38.0;
pub const NEXT_PX: f32 = 20.0;
pub const NEXT_PY: f32 = 18.0;
pub const NEXT_GAP: f32 = 4.0;
pub const NEXT_NUM_W: f32 = 40.0;
pub const ZONE_PX: f32 = 20.0;
pub const HELLO_H: f32 = 236.0;
pub const HELLO_LABEL_W: f32 = 56.0;
pub const WORKS_TOP: f32 = 6.0;
pub const WORKS_PX: f32 = 9.0;
pub const WORKS_PY: f32 = 5.0;
pub const WORKS_GAP: f32 = 7.0;
pub const MARK_SMALL: f32 = 14.0;
pub const MARK_SOCK: f32 = 24.0;
pub const DONE_TILES_TOP: f32 = 4.0;
pub const LOG_LEAD: f32 = 124.0;
pub const STATE_MAX: f32 = 120.0;
pub const DAY_GAP: f32 = 10.0;
pub const OUTLINE: f32 = -3.0;
pub const CLOCK_PX: f32 = 22.0;
pub const CLOCK_PT: f32 = 14.0;
pub const CLOCK_PB: f32 = 12.0;
pub const CLOCK_W: f32 = 200.0;

pub const GRID_CELL: f32 = 48.0;
pub const GRID_OFFSET: f32 = -1.0;
pub const GRID_HELLO: f32 = 0.5;
pub const GRID_QUIET: f32 = 0.16;
pub const GRID_CENTRE: (f32, f32) = (0.75, 0.30);
pub const GRID_REACH: f32 = 0.70;
pub const GRID_CORE: f32 = 0.10;
pub const GRID_EDGE: f32 = 0.70;
pub const GRID_STEP: f32 = 4.0;
pub const GRID_LEVELS: f32 = 24.0;

fn grid_alpha(x: f32, y: f32, size: [f32; 2]) -> f32 {
    let (cx, cy) = (size[0] * GRID_CENTRE.0, size[1] * GRID_CENTRE.1);
    let (rx, ry) = (size[0] * GRID_REACH, size[1] * GRID_REACH);
    let d = (((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2)).sqrt();
    ((GRID_EDGE - d) / (GRID_EDGE - GRID_CORE)).clamp(0.0, 1.0)
}

fn grid_runs(mut shape: Shape, t: &Tokens, strength: f32, size: [f32; 2], vertical: bool) -> Shape {
    let (across, along) = if vertical {
        (size[0], size[1])
    } else {
        (size[1], size[0])
    };
    let mut line = GRID_OFFSET;
    while line < across {
        let mut start = 0.0_f32;
        let mut level = 0.0_f32;
        let mut at = 0.0_f32;
        while at <= along {
            let (x, y) = if vertical { (line, at) } else { (at, line) };
            let now = (grid_alpha(x, y, size) * GRID_LEVELS).round();
            if now != level || at + GRID_STEP > along {
                if level > 0.0 {
                    let rect = if vertical {
                        [line, start, 1.0, at - start]
                    } else {
                        [start, line, at - start, 1.0]
                    };
                    shape = shape.rect(rect, faded(t.edge, strength * level / GRID_LEVELS));
                }
                start = at;
                level = now;
            }
            at += GRID_STEP;
        }
        line += GRID_CELL;
    }
    shape
}

pub fn grid(t: &Tokens, hello: bool) -> El {
    let strength = if hello { GRID_HELLO } else { GRID_QUIET };
    let t = *t;
    canvas_with(move |size, _| {
        let shape = grid_runs(Shape::new(), &t, strength, size, true);
        grid_runs(shape, &t, strength, size, false)
    })
    .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
    .a11y_hidden()
}

pub fn outline(ink: rune::Color) -> El {
    el().pin(Some(OUTLINE), Some(OUTLINE), Some(OUTLINE), Some(OUTLINE))
        .border(space::HAIRLINE, ink)
        .a11y_hidden()
}

pub fn clock(t: &Tokens, input: El, stepper: El, zone: El) -> El {
    row()
        .fill(t.frame)
        .border(space::HAIRLINE, t.edge)
        .child(
            row()
                .px(CLOCK_PX)
                .pt(CLOCK_PT)
                .pb(CLOCK_PB)
                .center_y()
                .focus_within_ring(space::FOCUS_WEIGHT, space::FOCUS_OFFSET, t.text)
                .child(input.w(CLOCK_W)),
        )
        .child(stepper)
        .child(zone)
}

pub fn agent_mark(t: &Tokens, tool: &str, ink: Color, size: f32) -> El {
    if let Some(svg) = icons::agent_svg(tool) {
        return rune::icon(svg, size).color(ink).a11y_hidden();
    }
    let mut letters = tool.chars().filter(|c| c.is_alphanumeric());
    let mark: String = letters
        .next()
        .map(|c| c.to_uppercase().collect::<String>())
        .into_iter()
        .chain(letters.next().map(|c| c.to_lowercase().collect::<String>()))
        .collect();
    el().size(size, size)
        .center()
        .border(space::HAIRLINE, t.edge_strong)
        .child(text(mark).font(TINY).color(ink).nowrap().a11y_hidden())
        .a11y_hidden()
}
