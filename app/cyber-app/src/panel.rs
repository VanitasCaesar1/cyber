use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rune::{
    Align, Cx, Display, El, Key, KeyEvent, KeyPolicy, OverlayInput, OverlayOptions,
    OverlayPlacement, OverlaySpec, ScreenEdge, SystemMaterial, Tx, canvas_with, col, el, row, text,
};

use crate::menubar::{Counts, DOT_AT, DOT_RADIUS, Glance, Pick, RING_RADIUS, mark_rects};
use crate::prefs::Appearance;
use crate::tokens::{Tokens, space};
use crate::ui::button::screen_primary;
use crate::ui::console::{self, elevate, focusable, quick, rounded, rounded_panel};
use crate::ui::{coverage, state, ty};

pub const CARD_W: f32 = 320.0;
pub const ROOM: f32 = 28.0;
pub const GAP: f32 = 4.0;
pub const EDGE: f32 = 8.0;
pub const NAME: &str = "cyber-menu-panel";

const HEAD_H: f32 = 28.0;
const COVERAGE_H: f32 = 126.0;
const TITLE_H: f32 = 18.0;
const FIELD_H: f32 = 76.0;
const TILE_H: f32 = 64.0;
const ROW_H: f32 = space::SWITCH_ROW;
const FOOT_H: f32 = space::HAIRLINE + space::XS + 2.0 * ROW_H;
const BADGE_DOT: f32 = 6.0;
const TILE_GAP: f32 = space::S;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Head,
    Coverage,
    Tiles,
    Open,
    Foot,
}

impl Part {
    pub fn height(self) -> f32 {
        match self {
            Part::Head => HEAD_H,
            Part::Coverage => COVERAGE_H,
            Part::Tiles => TILE_H,
            Part::Open => space::CONTROL,
            Part::Foot => FOOT_H,
        }
    }
}

pub fn parts(g: &Glance) -> Vec<Part> {
    if g.counts.is_some() && g.field.is_some() {
        vec![
            Part::Head,
            Part::Coverage,
            Part::Tiles,
            Part::Open,
            Part::Foot,
        ]
    } else {
        vec![Part::Head, Part::Open, Part::Foot]
    }
}

pub fn card_height(g: &Glance) -> f32 {
    let parts = parts(g);
    let gaps = parts.len().saturating_sub(1) as f32 * space::M;
    2.0 * space::L + gaps + parts.iter().map(|p| p.height()).sum::<f32>()
}

pub fn size(g: &Glance) -> (f32, f32) {
    (CARD_W + 2.0 * ROOM, card_height(g) + ROOM)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Slot {
    pub fn placement(self) -> OverlayPlacement {
        OverlayPlacement::Rect {
            x: self.x,
            y: self.y,
            width: self.width,
            height: self.height,
        }
    }
}

pub fn slot(item: [i32; 4], displays: &[Display], size: (f32, f32)) -> Option<Slot> {
    let [ix, iy, iw, ih] = item;
    let (cx, cy) = (ix + iw / 2, iy + ih / 2);
    let display = displays.iter().find(|d| {
        cx >= d.position.0
            && cx < d.position.0 + d.size.0 as i32
            && cy >= d.position.1
            && cy < d.position.1 + d.size.1 as i32
    })?;
    let scale = if display.scale > 0.0 {
        display.scale
    } else {
        1.0
    };
    let [bx, by, _, _] = display.native_bounds();
    let bw = f64::from(display.size.0) / scale;
    let at = |v: i32, origin: i32, base: f64| base + f64::from(v - origin) / scale;
    let left = at(ix, display.position.0, bx);
    let centre = left + f64::from(iw) / scale / 2.0;
    let bottom = at(iy + ih, display.position.1, by);
    let card = f64::from(size.0 - 2.0 * ROOM);
    let (lo, hi) = (bx + f64::from(EDGE), bx + bw - card - f64::from(EDGE));
    let card_x = (centre - card / 2.0).min(hi).max(lo);
    Some(Slot {
        x: (card_x - f64::from(ROOM)) as f32,
        y: (bottom + f64::from(GAP)) as f32,
        width: size.0,
        height: size.1,
    })
}

pub const GRACE: Duration = Duration::from_millis(350);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Open,
    Close,
    Ignore,
}

#[derive(Default)]
pub struct Gate {
    open: AtomicBool,
    reduced: AtomicBool,
    away: Mutex<Option<Instant>>,
}

impl Gate {
    pub fn is_open(&self) -> bool {
        self.open.load(Ordering::SeqCst)
    }

    pub fn reduced(&self) -> bool {
        self.reduced.load(Ordering::Relaxed)
    }

    pub fn set_reduced(&self, on: bool) {
        self.reduced.store(on, Ordering::Relaxed);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Instant>> {
        self.away.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn press(&self, now: Instant) -> Press {
        if self.is_open() {
            return Press::Close;
        }
        let left = self.lock().take();
        match left {
            Some(at) if now.saturating_duration_since(at) < GRACE => Press::Ignore,
            _ => Press::Open,
        }
    }

    pub fn opened(&self) {
        self.lock().take();
        self.open.store(true, Ordering::SeqCst);
    }

    pub fn closed(&self, away: bool, now: Instant) -> bool {
        let was = self.open.swap(false, Ordering::SeqCst);
        if was && away {
            *self.lock() = Some(now);
        }
        was
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    Pick(Pick),
    Away,
    Dismiss,
}

pub type Sink = Arc<dyn Fn(Out) + Send + Sync>;

pub struct Panel {
    pub glance: Glance,
    pub appearance: Appearance,
    pub open: bool,
    pub heard: bool,
    pub out: Sink,
    pub gate: Arc<Gate>,
}

impl Panel {
    pub fn new(glance: Glance, appearance: Appearance, out: Sink, gate: Arc<Gate>) -> Panel {
        Panel {
            glance,
            appearance,
            open: false,
            heard: false,
            out,
            gate,
        }
    }

    fn choose(&mut self, pick: Pick) {
        (self.out)(Out::Pick(pick));
    }
}

pub fn spec(g: &Glance) -> OverlaySpec<Panel> {
    OverlaySpec::new(NAME, size(g), view)
        .edge(ScreenEdge::Top)
        .align(Align::End)
        .margin(MENU_BAR)
        .interactive(true)
        .options(OverlayOptions {
            keys: KeyPolicy::OnDemand,
            input: OverlayInput::Regions,
            ..OverlayOptions::default()
        })
        .on_key(on_key)
        .on_focus(on_focus)
        .animate_reveal()
}

const MENU_BAR: f32 = 28.0;

pub fn on_key(p: &mut Panel, ev: &KeyEvent, _tx: &mut Tx) -> bool {
    if !p.open {
        return false;
    }
    if matches!(ev.key, Key::Escape) && !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.alt {
        (p.out)(Out::Dismiss);
        return true;
    }
    if ev.is_command(',') {
        p.choose(Pick::Settings);
        return true;
    }
    if ev.is_command('q') {
        p.choose(Pick::Quit);
        return true;
    }
    false
}

pub fn on_focus(p: &mut Panel, focused: bool, _tx: &mut Tx) {
    if focused {
        p.heard = true;
    } else if p.heard && p.open {
        p.heard = false;
        (p.out)(Out::Away);
    }
}

pub fn view(p: &Panel, cx: &mut Cx<Panel>) -> El {
    let t = Tokens::for_appearance(p.appearance.dark(cx.system_dark()));
    let reduced = cx.is_reduced_motion();
    p.gate.set_reduced(reduced);
    let mut root = col()
        .key("panel")
        .w_full()
        .h_full()
        .px(ROOM)
        .pb(ROOM)
        .items_start();
    if p.open {
        root = root.child(console::appear(
            card(&t, &p.glance, true),
            rune::Edge::Top,
            reduced,
        ));
    }
    root
}

pub fn card(t: &Tokens, g: &Glance, live: bool) -> El {
    let mut c = rounded_panel(col())
        .key("panel/card")
        .role("group")
        .label("Cyber".to_owned())
        .w(CARD_W)
        .padding(space::L)
        .gap(space::M)
        .fill(t.glass)
        .border(space::HAIRLINE, t.edge)
        .hit();
    if live {
        c = c.system_material(SystemMaterial::Popover);
    }
    let mut c = elevate(t, c, console::FLOATING);
    for part in parts(g) {
        c = c.child(match part {
            Part::Head => head(t, g),
            Part::Coverage => coverage_card(t, g),
            Part::Tiles => tiles(t, g),
            Part::Open => open(t),
            Part::Foot => foot(t),
        });
    }
    c
}

fn head(t: &Tokens, g: &Glance) -> El {
    let mut r = row()
        .key("panel/head")
        .w_full()
        .h(HEAD_H)
        .gap(space::SNUG)
        .center_y()
        .child(state::dot_of(t, g.tone))
        .child(
            text(g.status.clone())
                .font(ty::HEADING)
                .color(t.text)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        );
    if let Some(words) = g.needs_words() {
        r = r.child(badge(t, &words));
    }
    r
}

fn badge(t: &Tokens, words: &str) -> El {
    let b = rounded(row())
        .key("panel/needs")
        .role("button")
        .label(format!("{words}. Show them"))
        .hit()
        .h(space::PILL_H)
        .px(space::S)
        .gap(space::SNUG)
        .center_y()
        .radius(space::PILL_H / 2.0)
        .continuous_corners()
        .border(space::HAIRLINE, t.edge_strong)
        .hover_fill(t.raised)
        .press_fill(t.edge)
        .child(
            el().size(BADGE_DOT, BADGE_DOT)
                .radius(BADGE_DOT / 2.0)
                .fill(t.bright)
                .a11y_hidden(),
        )
        .child(
            text(words.to_owned())
                .font(ty::READING)
                .color(t.text)
                .a11y_hidden(),
        )
        .on_press(|p: &mut Panel| p.choose(Pick::Needs));
    quick(focusable(b, t))
}

fn well(t: &Tokens) -> El {
    rounded_panel(col())
        .fill(if t.dark { t.raised } else { t.well })
        .border(space::HAIRLINE, t.edge)
}

fn coverage_card(t: &Tokens, g: &Glance) -> El {
    let Some(field) = &g.field else {
        return el().h(COVERAGE_H);
    };
    let figure = g.coverage.map(|p| {
        text(format!("{p}%"))
            .font(ty::NUMBER)
            .color(t.bright)
            .a11y_hidden()
    });
    let title = row()
        .w_full()
        .h(TITLE_H)
        .gap(space::S)
        .center_y()
        .child(
            text(format!("Coverage, {} days", crate::data::WINDOW_DAYS))
                .font(ty::CAPTION)
                .color(t.muted)
                .grow(1.0)
                .min_w(0.0)
                .truncate()
                .a11y_hidden(),
        )
        .children(figure);
    let mut drawing = el().w_full().h(FIELD_H).child(coverage::field(
        t,
        &field.days,
        Some(field.today),
        FIELD_H,
        &field.name,
    ));
    if g.coverage.is_none() {
        drawing = drawing.child(
            row()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .center()
                .child(
                    text("Sessions show here as they start".to_owned())
                        .font(ty::CAPTION)
                        .color(t.muted)
                        .a11y_hidden(),
                ),
        );
    }
    let card = well(t)
        .key("panel/coverage")
        .role("button")
        .label(g.coverage_words())
        .hit()
        .w_full()
        .h(COVERAGE_H)
        .padding(space::M)
        .gap(space::S)
        .hover_border(t.edge_strong)
        .press_border(t.text)
        .child(title)
        .child(drawing)
        .on_press(|p: &mut Panel| p.choose(Pick::Coverage));
    quick(focusable(card, t))
}

fn tiles(t: &Tokens, g: &Glance) -> El {
    let counts = g.counts.unwrap_or(Counts {
        kept: 0,
        waiting: 0,
    });
    row()
        .key("panel/tiles")
        .w_full()
        .h(TILE_H)
        .gap(TILE_GAP)
        .child(tile(
            t,
            "panel/kept",
            "Kept",
            counts.kept.to_string(),
            format!("Kept this week: {}", counts.kept),
            Some(Pick::Kept),
        ))
        .child(tile(
            t,
            "panel/avoided",
            "Avoided",
            "–".to_owned(),
            "Repeats avoided: not measured yet".to_owned(),
            None,
        ))
        .child(tile(
            t,
            "panel/waiting",
            "Waiting",
            counts.waiting.to_string(),
            format!("Waiting for you: {}", counts.waiting),
            Some(Pick::Waiting),
        ))
}

fn tile(
    t: &Tokens,
    key: &str,
    name: &str,
    value: String,
    spoken: String,
    pick: Option<Pick>,
) -> El {
    let body = well(t)
        .key(key.to_owned())
        .grow(1.0)
        .min_w(0.0)
        .h(TILE_H)
        .padding(space::M)
        .gap(space::XS)
        .label(spoken)
        .child(
            text(name.to_owned())
                .font(ty::CAPTION)
                .color(t.muted)
                .a11y_hidden(),
        )
        .child(
            text(value)
                .font(ty::STAT)
                .color(if pick.is_some() { t.bright } else { t.faint })
                .a11y_hidden(),
        );
    let Some(pick) = pick else {
        return body.role("group");
    };
    let body = body
        .role("button")
        .hit()
        .hover_border(t.edge_strong)
        .press_border(t.text)
        .on_press(move |p: &mut Panel| p.choose(pick));
    quick(focusable(body, t))
}

fn open(t: &Tokens) -> El {
    screen_primary(t, "panel/open", "Open Cyber")
        .build()
        .w_full()
        .on_press(|p: &mut Panel| p.choose(Pick::Open))
}

fn foot(t: &Tokens) -> El {
    col()
        .key("panel/foot")
        .w_full()
        .h(FOOT_H)
        .gap(space::XS)
        .child(el().w_full().h(space::HAIRLINE).fill(t.edge).a11y_hidden())
        .child(
            col()
                .w_full()
                .child(foot_row(
                    t,
                    "panel/settings",
                    "Settings…",
                    "⌘,",
                    Pick::Settings,
                ))
                .child(foot_row(t, "panel/quit", "Quit Cyber", "⌘Q", Pick::Quit)),
        )
}

fn foot_row(t: &Tokens, key: &str, words: &str, keys: &str, pick: Pick) -> El {
    let r = rounded(row())
        .key(key.to_owned())
        .role("button")
        .label(words.to_owned())
        .hit()
        .w_full()
        .h(ROW_H)
        .px(space::S)
        .center_y()
        .hover_fill(t.raised)
        .press_fill(t.edge)
        .child(
            text(words.to_owned())
                .font(ty::BODY)
                .color(t.text)
                .grow(1.0)
                .min_w(0.0)
                .a11y_hidden(),
        )
        .child(
            text(keys.to_owned())
                .font(ty::PILL)
                .color(t.faint)
                .a11y_hidden(),
        )
        .on_press(move |p: &mut Panel| p.choose(pick));
    quick(focusable(r, t))
}

pub const SCENE_BAR: f32 = 28.0;
const SCENE_ITEM_W: f32 = 52.0;
const SCENE_ITEM_H: f32 = 22.0;
const SCENE_MARK: f32 = 16.0;
const SCENE_EDGE: f32 = 10.0;
const SCENE_GLOW: [f32; 2] = [0.78, 0.3];
const SCENE_GLOW_RADIUS: f32 = 420.0;

pub fn scene(t: &Tokens, g: &Glance) -> El {
    let wall = crate::tokens::wallpaper(t.dark);
    let bar = row()
        .key("panel/scene/bar")
        .w_full()
        .h(SCENE_BAR)
        .px(space::S)
        .center_y()
        .justify_end()
        .fill(wall.bar)
        .child(scene_item(t, g));
    col()
        .key("panel/scene")
        .w_full()
        .h_full()
        .fill(wall.ground)
        .radial_gradient(
            SCENE_GLOW,
            SCENE_GLOW_RADIUS,
            [(0.0, wall.glow), (1.0, wall.ground)],
        )
        .child(bar)
        .child(
            row()
                .w_full()
                .grow(1.0)
                .justify_end()
                .items_start()
                .pr(SCENE_EDGE)
                .pt(GAP)
                .child(card(t, g, false)),
        )
}

fn scene_item(t: &Tokens, g: &Glance) -> El {
    let (ink, ground, dot) = (t.text, t.button, g.attention);
    let rects = mark_rects();
    let mark = canvas_with(move |_, _| {
        let mut shape = rune::Shape::new();
        for (x, y, w, h) in &rects {
            shape = shape.rect([*x as f32, *y as f32, *w as f32, *h as f32], ink);
        }
        if dot {
            let circle = |r: f32| [DOT_AT.0 - r, DOT_AT.1 - r, 2.0 * r, 2.0 * r];
            shape = shape
                .rounded_rect(circle(RING_RADIUS), RING_RADIUS, ground)
                .rounded_rect(circle(DOT_RADIUS), DOT_RADIUS, ink);
        }
        shape.view_box(16.0, 16.0)
    })
    .size(SCENE_MARK, SCENE_MARK)
    .a11y_hidden();
    let mut item = row()
        .key("panel/scene/item")
        .w(SCENE_ITEM_W)
        .h(SCENE_ITEM_H)
        .gap(space::XS)
        .center()
        .radius(space::CORNER)
        .continuous_corners()
        .fill(t.button)
        .child(mark);
    if g.needs > 0 {
        item = item.child(
            text(g.title())
                .font(ty::READING)
                .color(t.text)
                .a11y_hidden(),
        );
    }
    item.role("img").label(g.label())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display(position: (i32, i32), size: (u32, u32), scale: f64) -> Display {
        Display {
            id: None,
            name: None,
            position,
            size,
            scale,
            primary: position == (0, 0),
        }
    }

    fn full() -> Glance {
        crate::menubar::Glance::of(
            Some(&crate::scenes::overview(|_| {})),
            crate::activity::Counts::default(),
        )
    }

    #[test]
    fn the_full_panel_has_the_status_coverage_counts_open_and_the_foot() {
        let g = full();
        assert_eq!(
            parts(&g),
            [
                Part::Head,
                Part::Coverage,
                Part::Tiles,
                Part::Open,
                Part::Foot
            ]
        );
        let sum: f32 = parts(&g).iter().map(|p| p.height()).sum();
        assert_eq!(card_height(&g), sum + 4.0 * space::M + 2.0 * space::L);
    }

    #[test]
    fn before_the_first_read_or_when_it_failed_the_panel_is_the_short_one() {
        for g in [
            Glance::of(None, crate::activity::Counts::default()),
            Glance::unreadable(),
        ] {
            assert_eq!(parts(&g), [Part::Head, Part::Open, Part::Foot]);
            assert!(card_height(&g) < card_height(&full()));
        }
    }

    #[test]
    fn the_overlay_leaves_room_for_the_shadow_at_the_sides_and_the_foot_only() {
        let g = full();
        let (w, h) = size(&g);
        assert_eq!(w, CARD_W + 2.0 * ROOM);
        assert_eq!(h, card_height(&g) + ROOM);
    }

    #[test]
    fn the_panel_opens_under_the_item_in_points_whatever_the_displays_scale() {
        let g = full();
        let item = [2400, 0, 64, 48];
        let shown = [display((0, 0), (2880, 1800), 2.0)];
        let at = slot(item, &shown, size(&g)).expect("the item is on the display");
        let centre = (2400.0 + 32.0) / 2.0;
        assert_eq!(at.x + ROOM, centre - CARD_W / 2.0);
        assert_eq!(at.y, 24.0 + GAP);
        assert_eq!((at.width, at.height), size(&g));
    }

    #[test]
    fn the_panel_stays_on_the_display_beside_the_edge() {
        let g = full();
        let shown = [display((0, 0), (2880, 1800), 2.0)];
        let right = slot([2800, 0, 64, 48], &shown, size(&g)).expect("on the display");
        assert_eq!(right.x + ROOM + CARD_W, 1440.0 - EDGE);
        let left = slot([0, 0, 64, 48], &shown, size(&g)).expect("on the display");
        assert_eq!(left.x + ROOM, EDGE);
    }

    #[test]
    fn an_item_on_no_display_has_no_slot_and_the_panel_falls_back_to_the_corner() {
        let g = full();
        assert_eq!(slot([9000, 0, 64, 48], &[], size(&g)), None);
        assert_eq!(
            slot(
                [9000, 0, 64, 48],
                &[display((0, 0), (100, 100), 1.0)],
                size(&g)
            ),
            None
        );
    }

    #[test]
    fn a_second_display_is_measured_from_its_own_origin() {
        let g = full();
        let shown = [
            display((0, 0), (2880, 1800), 2.0),
            display((2880, 0), (1920, 1080), 1.0),
        ];
        let at = slot([4000, 0, 32, 24], &shown, size(&g)).expect("on the second display");
        assert!(at.x + ROOM >= 2880.0 + EDGE && at.x + ROOM + CARD_W <= 2880.0 + 1920.0);
    }

    #[test]
    fn a_second_press_closes_and_the_press_that_follows_a_click_away_is_that_click() {
        let gate = Gate::default();
        let start = Instant::now();
        assert_eq!(gate.press(start), Press::Open);
        gate.opened();
        assert_eq!(gate.press(start), Press::Close);
        assert!(gate.closed(false, start));
        assert_eq!(
            gate.press(start),
            Press::Open,
            "a plain close leaves no trace"
        );

        gate.opened();
        assert!(gate.closed(true, start));
        assert_eq!(
            gate.press(start + Duration::from_millis(60)),
            Press::Ignore,
            "the click that took the focus away also clicked the item"
        );
        assert_eq!(
            gate.press(start + Duration::from_millis(60)),
            Press::Open,
            "it swallows one press only"
        );
        gate.opened();
        gate.closed(true, start);
        assert_eq!(gate.press(start + GRACE * 2), Press::Open);
    }

    #[test]
    fn closing_a_panel_that_is_not_open_changes_nothing() {
        let gate = Gate::default();
        assert!(!gate.closed(true, Instant::now()));
        assert_eq!(gate.press(Instant::now()), Press::Open);
    }
}
