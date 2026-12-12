use cyber_app::loadout_edit::Person;
use cyber_app::shell::Section;
use cyber_app::zoom::{STEPS, Zoom};
use cyber_app::{State, scenes, view};
use cyber_core::hooks::AgentDirs;
use rune::{Env, Key, KeyEvent, Mods, Runtime};

fn state() -> State {
    State {
        home: "/nonexistent-cyber-home".into(),
        dirs: AgentDirs::default(),
        person: Person::present(),
        ..State::default()
    }
}

fn runtime_of(state: State, size: (f32, f32)) -> Runtime<State> {
    let mut rt = Runtime::new(
        state,
        view,
        size,
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    rt.on_key = cyber_app::spec().on_key;
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    rt
}

fn at(percent: i64, size: (f32, f32)) -> Runtime<State> {
    let mut s = state();
    s.zoom = Zoom::from_percent(percent);
    runtime_of(s, size)
}

fn chord(c: char, shift: bool) -> KeyEvent {
    KeyEvent {
        key: Key::Command(c),
        mods: Mods {
            cmd: true,
            shift,
            ..Mods::default()
        },
    }
}

fn press(rt: &mut Runtime<State>, ev: KeyEvent) {
    rt.key(ev);
    rt.frame(1.0 / 60.0);
}

#[test]
fn at_one_hundred_percent_the_layout_is_what_it_was() {
    let rt = at(100, (1100.0, 720.0));
    assert_eq!(rt.zoom(), 1.0);
    let (side, _) = rt.presented("sidebar").expect("the sidebar");
    assert_eq!(side, [0.0, 0.0, 232.0, 720.0]);
    let (bar, _) = rt.presented("top-bar").expect("the toolbar");
    assert_eq!(bar, [232.0, 0.0, 868.0, 48.0]);
}

#[test]
fn every_level_lays_out_the_same_points_in_a_window_that_many_times_larger() {
    for percent in STEPS {
        let k = f32::from(percent) / 100.0;
        let rt = at(i64::from(percent), (1500.0 * k, 900.0 * k));
        assert!((rt.zoom() - k).abs() < 1e-6, "{percent}: {}", rt.zoom());
        let (side, _) = rt.presented("sidebar").expect("the sidebar");
        assert!(
            (side[2] - 232.0).abs() < 0.01,
            "{percent}: width {}",
            side[2]
        );
        assert!(
            (side[3] - 900.0).abs() < 0.5,
            "{percent}: height {}",
            side[3]
        );
        let (bar, _) = rt.presented("top-bar").expect("the toolbar");
        assert!((bar[3] - 48.0).abs() < 0.01, "{percent}: bar {}", bar[3]);
    }
}

#[test]
fn a_window_too_small_for_the_level_shows_the_largest_level_that_fits() {
    let least = at(200, (880.0, 600.0));
    assert!((least.zoom() - 1.0).abs() < 1e-6, "{}", least.zoom());
    let wide_short = at(200, (3000.0, 900.0));
    assert!((wide_short.zoom() - 1.5).abs() < 1e-6);
    let roomy = at(200, (1760.0, 1200.0));
    assert!((roomy.zoom() - 2.0).abs() < 1e-6);
    let out = at(75, (880.0, 600.0));
    assert!((out.zoom() - 0.75).abs() < 1e-6);
}

#[test]
fn the_keys_step_the_zoom_and_remember_it() {
    let mut rt = runtime_of(state(), (1700.0, 1100.0));
    assert_eq!(rt.state.zoom.percent(), 100);
    press(&mut rt, chord('=', false));
    assert_eq!(rt.state.zoom.percent(), 115);
    press(&mut rt, chord('+', true));
    assert_eq!(rt.state.zoom.percent(), 125);
    assert_eq!(rt.state.prefs.zoom().percent(), 125);
    assert!((rt.zoom() - 1.25).abs() < 1e-6);
    press(&mut rt, chord('-', false));
    assert_eq!(rt.state.zoom.percent(), 115);
    press(&mut rt, chord('0', false));
    assert_eq!(rt.state.zoom.percent(), 100);
    assert_eq!(rt.state.prefs.zoom().percent(), 100);
    assert_eq!(rt.zoom(), 1.0);
    for _ in 0..12 {
        press(&mut rt, chord('-', false));
    }
    assert_eq!(rt.state.zoom.percent(), 75);
    for _ in 0..12 {
        press(&mut rt, chord('=', false));
    }
    assert_eq!(rt.state.zoom.percent(), 200);
}

#[test]
fn the_keys_work_over_search_and_a_sheet() {
    let mut s = state();
    scenes::rules(&mut s);
    let mut rt = runtime_of(s, (1700.0, 1100.0));
    assert!(rt.state.modal_open());
    press(&mut rt, chord('=', false));
    assert_eq!(rt.state.zoom.percent(), 115);
    assert!(rt.state.modal_open());

    let mut rt = runtime_of(state(), (1700.0, 1100.0));
    press(&mut rt, chord('k', false));
    assert!(rt.state.search.open);
    press(&mut rt, chord('-', false));
    assert_eq!(rt.state.zoom.percent(), 85);
    assert!(rt.state.search.open);
}

#[test]
fn zooming_keeps_the_section_and_the_selection() {
    let mut s = state();
    scenes::repository_panel(&mut s);
    let mut rt = runtime_of(s, (1700.0, 1100.0));
    let selected = rt.state.home_view.selected.clone();
    assert!(selected.is_some());
    press(&mut rt, chord('=', false));
    press(&mut rt, chord('=', false));
    assert_eq!(rt.state.section, Section::Home);
    assert_eq!(rt.state.home_view.selected, selected);
}

#[test]
fn the_keys_no_longer_move_the_map() {
    let mut s = state();
    scenes::repository_panel(&mut s);
    let mut rt = runtime_of(s, (1700.0, 1100.0));
    let blocks = rt.state.map_blocks();
    let before = rt.state.camera(&blocks).zoom;
    for ev in [chord('=', false), chord('=', false), chord('0', false)] {
        press(&mut rt, ev);
    }
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
    let blocks = rt.state.map_blocks();
    assert_eq!(rt.state.camera(&blocks).zoom, before);
    assert_eq!(rt.state.zoom.percent(), 100);
}

#[test]
fn the_map_buttons_still_zoom_the_map() {
    let mut s = state();
    scenes::repository_panel(&mut s);
    let mut rt = runtime_of(s, (1700.0, 1100.0));
    let blocks = rt.state.map_blocks();
    let before = rt.state.camera(&blocks).zoom;
    rt.state.home_view.reduce_motion.set(true);
    rt.state.zoom_map(-1);
    rt.frame(1.0 / 60.0);
    let blocks = rt.state.map_blocks();
    assert!(rt.state.camera(&blocks).zoom < before);
    assert_eq!(rt.state.zoom.percent(), 100);
}
