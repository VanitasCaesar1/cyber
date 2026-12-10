//! The map spike's checks (`examples/map_spike.rs`; docs/designs/app-console.md, "The map"):
//! what Rune does with a canvas under the console look, headless. The spike's file is included
//! as a module so the checks run the code the example draws.

#[allow(dead_code)]
#[path = "../examples/map_spike.rs"]
mod spike;

use rune::{Env, GesturePhase, MagnifyEvent, Runtime, WheelEvent};
use serde_json::Value;
use spike::{PLACES, SCENE, Spike};

fn runtime(dark: bool, scene: u8, edit: impl FnOnce(&mut Spike)) -> Runtime<Spike> {
    SCENE.with(|c| c.set(scene));
    let mut state = spike::init();
    edit(&mut state);
    let mut rt = Runtime::new(
        state,
        spike::view,
        (1100.0, 720.0),
        Env {
            system_dark: dark,
            scale: 2.0,
        },
    );
    rt.frame(0.0);
    rt
}

fn nodes(tree: &Value) -> Vec<&Value> {
    let mut out = vec![tree];
    if let Some(children) = tree["children"].as_array() {
        for child in children {
            out.extend(nodes(child));
        }
    }
    out
}

/// A point of the canvas, in window points, at map unit `p` under the current camera.
fn on_canvas(rt: &Runtime<Spike>, p: [f32; 2]) -> (f32, f32) {
    let (cx, cy) = rt.find("map/canvas").expect("the canvas is laid out");
    let [w, h] = canvas_size(rt);
    let q = spike::project(&rt.state, p);
    (cx - w / 2.0 + q[0], cy - h / 2.0 + q[1])
}

fn canvas_size(rt: &Runtime<Spike>) -> [f32; 2] {
    let (r, _) = rt.presented("map/canvas").expect("the canvas is laid out");
    [r[2], r[3]]
}

#[test]
fn a_pointer_over_a_polygon_picks_that_place_and_only_that_one() {
    let mut rt = runtime(true, 0, |_| {});
    for (i, (_, poly)) in PLACES.iter().enumerate() {
        let mid = [
            poly.iter().map(|p| p[0]).sum::<f32>() / 4.0,
            poly.iter().map(|p| p[1]).sum::<f32>() / 4.0,
        ];
        let (x, y) = on_canvas(&rt, mid);
        rt.pointer_move(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.hover, Some(i), "the pointer over {}", PLACES[i].0);
    }
    // The gap between two places, and past the last one, hit nothing.
    let (x, y) = on_canvas(&rt, [330.0, 150.0]);
    rt.pointer_move(x, y);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.hover, None);
}

#[test]
fn a_drag_pans_the_map_by_the_pointers_travel() {
    let mut rt = runtime(true, 0, |_| {});
    let (x, y) = rt.find("map/canvas").unwrap();
    let before = rt.state.pan;
    rt.pointer_down(x, y);
    rt.frame(1.0 / 60.0);
    for step in 1..=6 {
        rt.pointer_move(x + 10.0 * step as f32, y + 5.0 * step as f32);
        rt.frame(1.0 / 60.0);
    }
    rt.pointer_up(x + 60.0, y + 30.0);
    rt.frame(1.0 / 60.0);
    assert!(rt.state.drags >= 1, "the drag handler ran");
    assert!(
        (rt.state.pan[0] - before[0] - 60.0).abs() < 1.0,
        "{:?}",
        rt.state.pan
    );
    assert!(
        (rt.state.pan[1] - before[1] - 30.0).abs() < 1.0,
        "{:?}",
        rt.state.pan
    );
}

#[test]
fn a_two_finger_scroll_pans_the_map_and_is_not_left_to_a_scroll_view() {
    let mut rt = runtime(true, 0, |_| {});
    let (x, y) = rt.find("map/canvas").unwrap();
    let before = rt.state.pan;
    for phase in [
        GesturePhase::Began,
        GesturePhase::Moved,
        GesturePhase::Moved,
        GesturePhase::Ended,
    ] {
        let mut ev = WheelEvent::default();
        ev.dx = 12.0;
        ev.dy = -8.0;
        ev.x = x;
        ev.y = y;
        ev.precise = true;
        ev.phase = phase;
        rt.wheel_event(ev);
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.state.wheels >= 1, "the wheel handler ran");
    assert!(
        rt.state.pan[0] > before[0] && rt.state.pan[1] < before[1],
        "{:?}",
        rt.state.pan
    );
}

#[test]
fn a_pinch_zooms_about_the_fingers_and_stays_in_range() {
    let mut rt = runtime(true, 0, |_| {});
    let (x, y) = rt.find("map/canvas").unwrap();
    // The map unit under the fingers before the pinch.
    let size = canvas_size(&rt);
    let local = [
        x - (rt.find("map/canvas").unwrap().0 - size[0] / 2.0),
        y - (rt.find("map/canvas").unwrap().1 - size[1] / 2.0),
    ];
    let under = |s: &Spike| {
        [
            (local[0] - s.pan[0]) / s.zoom,
            (local[1] - s.pan[1]) / s.zoom,
        ]
    };
    let before = under(&rt.state);
    for (phase, delta) in [
        (GesturePhase::Began, 0.0),
        (GesturePhase::Moved, 0.25),
        (GesturePhase::Moved, 0.25),
        (GesturePhase::Ended, 0.0),
    ] {
        rt.magnify_event(MagnifyEvent::new(delta).at(x, y).phase(phase));
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.state.pinches >= 1, "the magnify handler ran");
    assert!(rt.state.zoom > 1.4, "zoom {}", rt.state.zoom);
    let after = under(&rt.state);
    assert!(
        (after[0] - before[0]).abs() < 1.0 && (after[1] - before[1]).abs() < 1.0,
        "{before:?} -> {after:?}"
    );
    // Past the ends it stops.
    for _ in 0..30 {
        rt.magnify_event(MagnifyEvent::new(0.5).at(x, y).phase(GesturePhase::Moved));
        rt.frame(1.0 / 60.0);
    }
    assert!((rt.state.zoom - spike::ZOOM.1).abs() < 1e-3);
    for _ in 0..60 {
        rt.magnify_event(MagnifyEvent::new(-0.5).at(x, y).phase(GesturePhase::Moved));
        rt.frame(1.0 / 60.0);
    }
    assert!((rt.state.zoom - spike::ZOOM.0).abs() < 1e-3);
}

#[test]
fn the_places_are_options_of_a_listbox_the_canvas_does_not_carry() {
    let rt = runtime(true, 0, |s| s.picked = Some(2));
    let tree = rt.accessibility_json();
    let all = nodes(&tree);
    let list = all
        .iter()
        .find(|n| n["role"] == "list-box" || n["role"] == "listbox")
        .expect("a listbox of the places");
    let options: Vec<&str> = nodes(list)
        .into_iter()
        .filter(|n| n["role"] == "option" || n["role"] == "list-box-option")
        .filter_map(|n| n["name"].as_str())
        .collect();
    assert_eq!(options, PLACES.map(|(n, _)| n));
    // The picked one says so; the uppercase drawn labels over the canvas are out of the tree.
    let picked = nodes(list)
        .into_iter()
        .find(|n| n["name"] == "Library")
        .expect("Library");
    assert!(
        picked["states"]
            .as_array()
            .is_some_and(|s| s.iter().any(|v| v == "selected")),
        "{picked}"
    );
    assert!(
        !all.iter()
            .any(|n| n["name"].as_str().is_some_and(|s| s == "LIBRARY")),
        "the drawn labels are hidden from a screen reader"
    );
}

#[test]
fn the_leader_line_draws_in_steps_frame_by_frame() {
    let mut rt = runtime(true, 0, |s| {
        s.picked = Some(1);
        s.started = Some(0.0);
    });
    let t = hippo_app::tokens::Tokens::for_appearance(true);
    // Each frame's progress, and the line that progress draws.
    let mut lengths = Vec::new();
    for frame in 0..=8 {
        rt.state.now = frame as f64 * spike::DRAW_SECS / 8.0;
        rt.frame(1.0 / 60.0);
        let p = spike::drawn_at(&rt.state);
        let shape = spike::leader_shape(&t, &rt.state, [640.0, 420.0], p);
        lengths.push((p, format!("{shape:?}").len()));
    }
    assert_eq!(lengths[0].0, 0.0);
    assert_eq!(lengths[8].0, 1.0);
    assert!(
        lengths.windows(2).all(|w| w[0].0 < w[1].0),
        "progress rises every frame"
    );
    // The first and the last frames differ, and the end is the whole line: a line drawn at 1.0
    // is the line itself.
    let whole = spike::leader_shape(&t, &rt.state, [640.0, 420.0], 1.0);
    assert_eq!(
        format!("{whole:?}"),
        format!(
            "{:?}",
            {
                let s = &rt.state;
                rune::Shape::new().line(
                    spike::project(s, [442.5, 162.5]),
                    [640.0, 420.0],
                    1.5,
                    rune::LineCap::Butt,
                    t.text,
                )
            }
            .drawn(1.0)
        )
    );
    assert_ne!(
        format!(
            "{:?}",
            spike::leader_shape(&t, &rt.state, [640.0, 420.0], 0.5)
        ),
        format!("{whole:?}")
    );
}

#[test]
fn each_kit_control_builds_in_both_appearances_under_the_console_kit() {
    for dark in [true, false] {
        let has = |all: &[&Value], role: &[&str], name: &str| {
            all.iter().any(|n| {
                role.iter().any(|r| n["role"] == *r)
                    && n["name"].as_str().is_some_and(|s| s.contains(name))
            })
        };
        let rt = runtime(dark, 1, |_| {});
        let tree = rt.accessibility_json();
        let all = nodes(&tree);
        assert!(has(&all, &["radio-group"], "Sections"), "segmented control");
        assert!(has(&all, &["switch"], "Hold out"), "switch");
        assert!(has(&all, &["combo-box"], "Agent"), "combobox");
        assert!(rt.find("kit/skeleton").is_some(), "skeleton");
        // The dialog is modal: while it is open the page behind it is out of the tree.
        let rt = runtime(dark, 1, |s| s.dialog = true);
        let tree = rt.accessibility_json();
        assert!(has(&nodes(&tree), &["dialog"], "Confirm"), "dialog");
        // The kit's radii are zero in both appearances.
        let kit = hippo_app::tokens::Tokens::for_appearance(dark).kit();
        let r = kit.radius;
        assert_eq!([r.xs, r.sm, r.md, r.lg, r.xl], [0.0; 5]);
    }
}
