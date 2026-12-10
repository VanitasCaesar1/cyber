//! The map spike for the console look (`docs/designs/app-console.md`, "The map"): the smallest
//! window that does what Home's map needs, to learn what Rune does before the map is built.
//! It is not part of the app and nothing reads it at run time.
//!
//! Two scenes. `map`: filled polygons on a canvas, a pointer that picks the polygon under it,
//! drag to pan, two-finger scroll to pan, pinch to zoom, text laid over the canvas at projected
//! points, a listbox of the same places for the accessibility tree, and a leader line from a
//! place to its card that draws itself, frame by frame. `kit`: each kit control in use under the
//! console's tokens (the seeded accent, zero radii).
//!
//!     cargo run --example map_spike -- --scene map --theme dark --snap map.png
//!     cargo run --example map_spike -- --scene map --frames 12 --out frames   # the leader line
//!
//! `tests/map_spike.rs` includes this file and checks each behaviour headless.

use hippo_app::tokens::{Tokens, space};
use hippo_app::ui::{console, ty};
use rune::{
    AppSpec, Color, Cx, Drag, El, GesturePhase, MagnifyEvent, Phase, PointerEvent, Shape, Tx,
    WheelEvent, col, el, row, text,
};
use rune_kit::{
    Combobox, ComboboxOption, ComboboxState, Dialog, SegmentedControl, Skeleton, Switch, Toast,
};

/// The leader line takes this long to draw.
pub const DRAW_SECS: f64 = 0.4;
/// The zoom range: a map zoomed past it is a bug, not a feature.
pub const ZOOM: (f32, f32) = (0.5, 4.0);

/// Six made-up places, as polygons in map units (0..1000 by 0..600). Nothing from anyone's files.
pub const PLACES: [(&str, [[f32; 2]; 4]); 6] = [
    (
        "Harbour",
        [[60.0, 80.0], [300.0, 60.0], [320.0, 240.0], [90.0, 260.0]],
    ),
    (
        "Market",
        [[340.0, 70.0], [560.0, 90.0], [540.0, 250.0], [330.0, 240.0]],
    ),
    (
        "Library",
        [
            [600.0, 60.0],
            [900.0, 100.0],
            [860.0, 260.0],
            [580.0, 250.0],
        ],
    ),
    (
        "Orchard",
        [[80.0, 300.0], [320.0, 290.0], [300.0, 520.0], [60.0, 500.0]],
    ),
    (
        "Station",
        [
            [360.0, 290.0],
            [640.0, 300.0],
            [620.0, 540.0],
            [350.0, 520.0],
        ],
    ),
    (
        "Archive",
        [
            [680.0, 310.0],
            [920.0, 290.0],
            [940.0, 520.0],
            [700.0, 540.0],
        ],
    ),
];

#[derive(Default)]
pub struct Spike {
    /// The camera: where map unit (0, 0) sits in the canvas, in points, and the zoom.
    pub pan: [f32; 2],
    pub zoom: f32,
    /// Where the map was when the drag began.
    pub grab: [f32; 2],
    pub hover: Option<usize>,
    pub picked: Option<usize>,
    /// When the leader line started drawing (virtual seconds), and the clock `poll` last saw.
    pub started: Option<f64>,
    pub now: f64,
    /// Counters the tests read: how many drag moves, wheel events and pinches arrived.
    pub drags: u32,
    pub wheels: u32,
    pub pinches: u32,
    // The kit scene.
    pub seg: usize,
    pub switch_on: bool,
    pub dialog: bool,
    pub combo: ComboboxState,
    pub chosen: Option<String>,
}

pub fn init() -> Spike {
    Spike {
        zoom: 1.0,
        ..Spike::default()
    }
}

/// Where map unit `p` lands in the canvas: the projection the polygons and the text share.
pub fn project(s: &Spike, p: [f32; 2]) -> [f32; 2] {
    [s.pan[0] + p[0] * s.zoom, s.pan[1] + p[1] * s.zoom]
}

/// The place whose polygon holds canvas point `at` (points are convex here, so a cross-product
/// test per edge is enough).
pub fn place_at(s: &Spike, at: [f32; 2]) -> Option<usize> {
    PLACES.iter().position(|(_, poly)| {
        let pts: Vec<[f32; 2]> = poly.iter().map(|p| project(s, *p)).collect();
        let sign = |a: [f32; 2], b: [f32; 2]| {
            (b[0] - a[0]) * (at[1] - a[1]) - (b[1] - a[1]) * (at[0] - a[0])
        };
        let signs: Vec<f32> = (0..pts.len())
            .map(|i| sign(pts[i], pts[(i + 1) % pts.len()]))
            .collect();
        signs.iter().all(|v| *v >= 0.0) || signs.iter().all(|v| *v <= 0.0)
    })
}

/// A pinch of `delta` at canvas point `at`: the zoom changes and the point under the fingers
/// stays under them.
pub fn zoom_at(s: &mut Spike, delta: f32, at: [f32; 2]) {
    let next = (s.zoom * (1.0 + delta)).clamp(ZOOM.0, ZOOM.1);
    let k = next / s.zoom;
    s.pan = [
        at[0] - (at[0] - s.pan[0]) * k,
        at[1] - (at[1] - s.pan[1]) * k,
    ];
    s.zoom = next;
}

/// How much of the leader line shows at virtual time `now`: 0 before it starts, 1 after
/// [`DRAW_SECS`].
pub fn drawn_at(s: &Spike) -> f32 {
    match s.started {
        None => 0.0,
        Some(t0) => (((s.now - t0) / DRAW_SECS) as f32).clamp(0.0, 1.0),
    }
}

/// The map's shape at the spike's camera: places filled, edges stroked, the picked one lifted.
pub fn map_shape(t: &Tokens, s: &Spike) -> Shape {
    let mut shape = Shape::new();
    for (i, (_, poly)) in PLACES.iter().enumerate() {
        let pts: Vec<[f32; 2]> = poly.iter().map(|p| project(s, *p)).collect();
        let fill = if s.picked == Some(i) {
            t.raised
        } else if s.hover == Some(i) {
            t.frame
        } else {
            t.well
        };
        let edge = if s.picked == Some(i) {
            t.text
        } else {
            t.edge_strong
        };
        shape =
            shape
                .fill(pts.clone(), fill)
                .stroke_with(pts, true, 1.0, rune::LineCap::Butt, edge);
    }
    shape
}

/// The leader line from the picked place's middle to the card, as it is `drawn` at `p`.
pub fn leader_shape(t: &Tokens, s: &Spike, to: [f32; 2], p: f32) -> Shape {
    let Some(i) = s.picked else {
        return Shape::new();
    };
    let (_, poly) = PLACES[i];
    let mid = project(
        s,
        [
            poly.iter().map(|p| p[0]).sum::<f32>() / 4.0,
            poly.iter().map(|p| p[1]).sum::<f32>() / 4.0,
        ],
    );
    Shape::new()
        .line(mid, to, 1.5, rune::LineCap::Butt, t.text)
        .drawn(p)
}

pub fn map_view(t: &Tokens, s: &Spike) -> El {
    let picked = s.picked;
    let shape_t = *t;
    let snap = snap_copy(s);
    let canvas = rune::canvas_with(move |_size, _scale| map_shape(&shape_t, &snap))
        .key("map/canvas")
        .w_full()
        .h_full()
        .on_drag(|s: &mut Spike, d: &mut Drag, _tx: &mut Tx| {
            // `dx` and `dy` are the travel since the press, not since the last event: the map
            // sits where it was at the press, moved by the whole travel.
            match d.phase {
                Phase::Down => s.grab = s.pan,
                Phase::Move => {
                    s.pan = [s.grab[0] + d.dx, s.grab[1] + d.dy];
                    s.drags += 1;
                }
                _ => {}
            }
        })
        .on_pointer_move_local(|s: &mut Spike, e: PointerEvent, _tx: &mut Tx| {
            s.hover = place_at(s, [e.x, e.y]);
        })
        .on_wheel(|s: &mut Spike, e: WheelEvent, _tx: &mut Tx| {
            // A two-finger scroll moves the map the way the fingers moved.
            s.pan[0] += e.dx;
            s.pan[1] += e.dy;
            s.wheels += 1;
            true
        })
        .on_magnify(|s: &mut Spike, e: MagnifyEvent, _tx: &mut Tx| {
            zoom_at(s, e.delta, [e.x, e.y]);
            s.pinches += 1;
            true
        })
        .a11y_hidden();

    // The places again as text at their projected middles, and as options in a listbox: the
    // canvas has no accessibility tree of its own, so the list is what a screen reader walks.
    let mut stage = el()
        .key("map/stage")
        .w_full()
        .h_full()
        .fill(t.canvas)
        .child(canvas);
    let mut list = col()
        .key("map/places")
        .role("listbox")
        .label("Places")
        .gap(0.0);
    for (i, (name, poly)) in PLACES.iter().enumerate() {
        let mid = project(
            s,
            [
                poly.iter().map(|p| p[0]).sum::<f32>() / 4.0,
                poly.iter().map(|p| p[1]).sum::<f32>() / 4.0,
            ],
        );
        stage = stage.child(
            text(name.to_uppercase())
                .font(ty::TITLE)
                .color(if picked == Some(i) { t.text } else { t.muted })
                .absolute(mid[0] - 24.0, mid[1] - 6.0)
                .a11y_hidden(),
        );
        list = list.child(
            row()
                .key(format!("map/place/{i}"))
                .role("option")
                .label(*name)
                .a11y_selected(picked == Some(i))
                .h(24.0)
                .px(8.0)
                .center_y()
                .child(text(*name).font(ty::BODY).color(t.text))
                .on_press(move |s: &mut Spike| {
                    s.picked = Some(i);
                    s.started = Some(s.now);
                }),
        );
    }
    if picked.is_some() {
        let card_at = [640.0, 420.0];
        let p = drawn_at(s);
        let st = snap_copy(s);
        let lt = *t;
        stage = stage
            .child(
                rune::canvas_with(move |_, _| leader_shape(&lt, &st, card_at, p))
                    .key("map/leader")
                    .absolute(0.0, 0.0)
                    .w_full()
                    .h_full()
                    .a11y_hidden(),
            )
            .child(
                console::floating_card(t)
                    .key("map/card")
                    .absolute(card_at[0], card_at[1])
                    .w(200.0)
                    .child(
                        text(PLACES[picked.unwrap_or(0)].0)
                            .font(ty::LEAD)
                            .color(t.text),
                    ),
            );
    }
    row()
        .w_full()
        .h_full()
        .gap(space::GAP)
        .child(stage.grow(1.0))
        .child(console::panel(t).w(200.0).child(list))
}

fn snap_copy(s: &Spike) -> Spike {
    Spike {
        pan: s.pan,
        zoom: s.zoom,
        hover: s.hover,
        picked: s.picked,
        started: s.started,
        now: s.now,
        ..Spike::default()
    }
}

/// Every kit control the app uses, in use, on one page: a segmented control, a switch, a
/// combobox, a skeleton, a toast and (opened by the scene) a dialog.
pub fn kit_view(t: &Tokens, s: &Spike, layer: &mut Vec<El>) -> El {
    let kit = t.kit();
    let options = [
        ComboboxOption::new("claude", "Claude Code"),
        ComboboxOption::new("codex", "Codex"),
        ComboboxOption::new("hermes", "Hermes"),
    ];
    let combo = Combobox::new("kit/combo", &s.combo, &options, |s: &mut Spike| {
        &mut s.combo
    })
    .label("Agent")
    .current(s.chosen.as_deref())
    .placeholder("Pick an agent")
    .width(220.0)
    .on_choose(|s: &mut Spike, id: &str, _tx: &mut Tx| s.chosen = Some(id.to_owned()))
    .build(&kit, layer);
    Dialog::new("kit/dialog", "Confirm")
        .open(s.dialog)
        .width(420.0)
        .fit()
        .body_padded(true)
        .on_close(|s: &mut Spike| s.dialog = false)
        .child(text("Write this chip?").font(ty::BODY).color(t.text))
        .build(&kit, layer);
    let toast = Toast::new("kit/toast", "Saved craft")
        .description("Same as the command.")
        .width(320.0)
        .build(&kit);
    console::panel(t)
        .key("kit/page")
        .w_full()
        .h_full()
        .gap(16.0)
        .child(
            SegmentedControl::new(&["Home", "Loadout", "Settings"], Some(s.seg))
                .label("Sections")
                .on_pick(|s: &mut Spike, i: usize, _tx: &mut Tx| s.seg = i)
                .build(&kit)
                .key("kit/segmented"),
        )
        .child(
            Switch::new(s.switch_on)
                .label("Hold out a fifth of runs")
                .web()
                .flat()
                .on_toggle(|s: &mut Spike| s.switch_on = !s.switch_on)
                .build(&kit)
                .key("kit/switch"),
        )
        .child(combo)
        .child(
            el().key("kit/skeleton")
                .child(Skeleton::new().height(14.0).width(260.0).build(&kit)),
        )
        .child(toast)
        .child(
            console::button(t, "kit/open", "Open dialog", true)
                .on_press(|s: &mut Spike| s.dialog = true),
        )
}

pub fn view(s: &Spike, cx: &mut Cx<Spike>) -> El {
    let t = Tokens::for_appearance(cx.system_dark());
    let mut layer = Vec::new();
    let body = if SCENE.with(|c| c.get()) == 1 {
        kit_view(&t, s, &mut layer)
    } else {
        map_view(&t, s)
    };
    rune_kit::root(
        col()
            .key("window")
            .w_full()
            .h_full()
            .fill(t.canvas)
            .padding(space::MARGIN)
            .child(body),
        layer,
    )
}

thread_local! {
    /// Which scene the view draws: a spike's shortcut for the scene table, which only changes
    /// state, never the view function.
    pub static SCENE: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

/// The clock: advances the leader line. Runs every frame headless (virtual time) and, in a
/// window, whenever something asked for one.
pub fn poll(s: &mut Spike, now: f64, tx: &mut Tx) -> bool {
    s.now = now;
    if s.started.is_some() && drawn_at(s) < 1.0 {
        tx.request_poll();
        return true;
    }
    false
}

pub fn spec() -> AppSpec<Spike> {
    AppSpec {
        fonts: hippo_app::FONTS,
        families: hippo_app::FAMILIES,
        scenes: &[
            ("map", |s| {
                SCENE.with(|c| c.set(0));
                s.picked = Some(1);
                s.started = Some(0.0);
            }),
            ("kit", |s| {
                SCENE.with(|c| c.set(1));
                s.switch_on = true;
                s.chosen = Some("codex".to_owned());
            }),
            ("kit-combo", |s| {
                SCENE.with(|c| c.set(1));
                let _ = s
                    .combo
                    .step(rune_kit::ComboboxEvent::Toggle { current: None });
            }),
            ("kit-dialog", |s| {
                SCENE.with(|c| c.set(1));
                s.dialog = true;
            }),
        ],
        poll: Some(poll),
        ..AppSpec::new("Map spike", (1100.0, 720.0), init, view)
    }
}

#[allow(dead_code)]
fn main() {
    rune::App::new(spec()).run();
}

// Unused here; keeps the imports honest when the file is included by a test.
#[allow(dead_code)]
const _: (GesturePhase, Color) = (GesturePhase::Began, Color::WHITE);
