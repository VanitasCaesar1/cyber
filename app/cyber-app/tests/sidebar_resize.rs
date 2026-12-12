use cyber_app::loadout_edit::Person;
use cyber_app::sidebar::{COLLAPSE_BELOW, GRIP, WIDTH, WIDTH_MAX, WIDTH_MIN};
use cyber_app::{State, view};
use cyber_core::hooks::AgentDirs;
use rune::{Cursor, Env, Runtime};

fn runtime() -> Runtime<State> {
    let state = State {
        home: "/nonexistent-cyber-home".into(),
        dirs: AgentDirs::default(),
        person: Person::present(),
        ..State::default()
    };
    let mut rt = Runtime::new(
        state,
        view,
        (1280.0, 760.0),
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    rt
}

fn grip(rt: &Runtime<State>) -> (f32, f32) {
    rt.find("sidebar/grip").expect("the grip")
}

fn drag(rt: &mut Runtime<State>, by: f32) {
    let (x, y) = grip(rt);
    rt.pointer_move(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_down(x, y);
    rt.frame(1.0 / 60.0);
    for step in 1..=8 {
        rt.pointer_move(x + by * step as f32 / 8.0, y);
        rt.frame(1.0 / 60.0);
    }
    rt.pointer_up(x + by, y);
    rt.frame(1.0 / 60.0);
}

fn sidebar_w(rt: &Runtime<State>) -> f32 {
    rt.presented("sidebar").expect("the sidebar").0[2]
}

#[test]
fn the_grip_straddles_the_trailing_edge_and_shows_the_resize_cursor() {
    let mut rt = runtime();
    let (rect, _) = rt.presented("sidebar/grip").expect("the grip");
    assert_eq!(rect[0], WIDTH - GRIP / 2.0);
    assert_eq!(rect[2], GRIP);
    assert_eq!(rect[3], 760.0);
    let (x, y) = grip(&rt);
    rt.pointer_move(x, y);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.cursor(), Cursor::ResizeEw);
}

#[test]
fn dragging_the_edge_changes_the_width_and_the_toolbar_follows() {
    let mut rt = runtime();
    assert_eq!(sidebar_w(&rt), WIDTH);
    drag(&mut rt, 60.0);
    assert_eq!(sidebar_w(&rt), WIDTH + 60.0);
    assert_eq!(rt.state.sidebar_width(), WIDTH + 60.0);
    assert_eq!(rt.state.prefs.sidebar_width(), WIDTH + 60.0);
    let (bar, _) = rt.presented("top-bar").expect("the toolbar");
    assert_eq!(bar[0], WIDTH + 60.0);
    let (rect, _) = rt.presented("sidebar/grip").expect("the grip");
    assert_eq!(rect[0], WIDTH + 60.0 - GRIP / 2.0);
}

#[test]
fn the_width_is_clamped_at_both_ends() {
    let mut rt = runtime();
    drag(&mut rt, 600.0);
    assert_eq!(sidebar_w(&rt), WIDTH_MAX);
    drag(&mut rt, -(WIDTH_MAX - WIDTH_MIN) - 20.0);
    assert_eq!(sidebar_w(&rt), WIDTH_MIN);
    assert_eq!(rt.state.prefs.sidebar_width(), WIDTH_MIN);
}

#[test]
fn dragging_well_below_the_least_collapses_it_and_the_toggle_brings_it_back_at_the_last_width() {
    let mut rt = runtime();
    drag(&mut rt, 60.0);
    let kept = rt.state.sidebar_width();
    drag(&mut rt, -(kept - COLLAPSE_BELOW) - 30.0);
    assert!(!rt.state.sidebar_shown());
    assert!(rt.state.prefs.sidebar_hidden());
    assert!(rt.presented("sidebar").is_none());
    assert!(rt.presented("sidebar/grip").is_none());
    let (x, y) = rt.find("toolbar/sidebar").expect("the toggle");
    rt.pointer_move(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_down(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
    assert!(rt.state.sidebar_shown());
    assert_eq!(rt.state.sidebar_width(), kept);
    assert_eq!(sidebar_w(&rt), kept);
}

#[test]
fn a_drag_that_stops_between_the_collapse_point_and_the_least_snaps_to_the_least() {
    let mut rt = runtime();
    drag(&mut rt, -(WIDTH - COLLAPSE_BELOW) + 10.0);
    assert!(rt.state.sidebar_shown());
    assert_eq!(sidebar_w(&rt), WIDTH_MIN);
}

#[test]
fn a_double_press_on_the_edge_returns_to_the_default() {
    let mut rt = runtime();
    drag(&mut rt, 100.0);
    assert_eq!(sidebar_w(&rt), WIDTH + 100.0);
    let (x, y) = grip(&rt);
    for _ in 0..2 {
        rt.pointer_down(x, y);
        rt.frame(1.0 / 60.0);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(sidebar_w(&rt), WIDTH);
    assert_eq!(rt.state.prefs.sidebar_width(), WIDTH);
}

#[test]
fn the_live_width_is_the_width_while_shown_and_nothing_once_hidden() {
    let mut rt = runtime();
    drag(&mut rt, 100.0);
    assert_eq!(rt.state.sidebar_width(), WIDTH + 100.0);
    let (x, y) = rt.find("toolbar/sidebar").expect("the toggle");
    rt.pointer_move(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_down(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.sidebar_width(), 0.0);
}
