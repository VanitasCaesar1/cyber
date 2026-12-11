use cyber_app::tokens::Tokens;
use cyber_app::ui::console;
use cyber_app::{State, view};
use cyber_core::hooks::AgentDirs;
use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, col};
use serde_json::Value;

struct Toggle {
    on: bool,
    enabled: bool,
    pressed: u32,
}

fn toggle_view(s: &Toggle, cx: &mut Cx<Toggle>) -> El {
    let t = Tokens::for_appearance(cx.system_dark());
    let mut sw = console::square_switch(&t, "sw", "Design for Claude Code", s.on, s.enabled);
    if s.enabled {
        sw = sw.on_press(|s: &mut Toggle| {
            s.pressed += 1;
            s.on = !s.on;
        });
    }
    col().padding(20.0).child(sw)
}

fn toggle(on: bool, enabled: bool, dark: bool) -> Runtime<Toggle> {
    let mut rt = Runtime::new(
        Toggle {
            on,
            enabled,
            pressed: 0,
        },
        toggle_view,
        (300.0, 120.0),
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

fn switch(tree: &Value) -> &Value {
    nodes(tree)
        .into_iter()
        .find(|n| n["role"] == "switch")
        .expect("a switch")
}

fn has_state(n: &Value, state: &str) -> bool {
    n["states"]
        .as_array()
        .is_some_and(|s| s.iter().any(|v| v == state))
}

#[test]
fn the_square_switch_toggles_when_pressed_and_says_so_in_its_state() {
    for dark in [true, false] {
        let mut rt = toggle(false, true, dark);
        let tree = rt.accessibility_json();
        let sw = switch(&tree);
        assert_eq!(sw["name"], "Design for Claude Code");
        assert!(!has_state(sw, "checked"), "off: {sw}");
        rt.click("sw");
        rt.frame(1.0 / 60.0);
        let tree = rt.accessibility_json();
        assert!(has_state(switch(&tree), "checked"), "on after a press");
        assert_eq!(switch(&tree)["name"], "Design for Claude Code");
        rt.click("sw");
        rt.frame(1.0 / 60.0);
        let tree = rt.accessibility_json();
        assert!(!has_state(switch(&tree), "checked"), "off again");
        assert_eq!(rt.state.pressed, 2);
    }
}

#[test]
fn the_square_switch_presses_with_the_keyboard_and_takes_focus() {
    let mut rt = toggle(false, true, true);
    rt.key(KeyEvent {
        key: Key::Tab,
        mods: Mods::default(),
    });
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.presented_focus_key(), Some("sw"));
    rt.key(KeyEvent {
        key: Key::Text(" ".into()),
        mods: Mods::default(),
    });
    rt.frame(1.0 / 60.0);
    assert!(rt.state.on, "Space presses the focused switch");
}

#[test]
fn a_switch_that_cannot_be_pressed_reads_disabled_and_does_nothing() {
    let mut rt = toggle(true, false, true);
    let tree = rt.accessibility_json();
    let sw = switch(&tree);
    assert!(has_state(sw, "checked"), "it still shows the state: {sw}");
    assert!(has_state(sw, "disabled"), "and that it can't change: {sw}");
    rt.click("sw");
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.pressed, 0);
    assert!(rt.state.on);
}

#[test]
fn the_square_switch_has_square_corners_and_no_round_knob() {
    assert_eq!(console::SWITCH_TRACK, (36.0, 20.0));
    assert!(console::SWITCH_KNOB < console::SWITCH_TRACK.1);
    let rt = toggle(true, true, true);
    assert!(rt.find("sw/track").is_some());
    assert!(rt.find("sw/knob").is_some());
}

fn app(dark: bool) -> Runtime<State> {
    let state = State {
        home: "/nonexistent-cyber-home".into(),
        dirs: AgentDirs::default(),
        ..State::default()
    };
    let mut rt = Runtime::new(
        state,
        view,
        (1100.0, 720.0),
        Env {
            system_dark: dark,
            scale: 2.0,
        },
    );
    rt.on_key = cyber_app::spec().on_key;
    rt.frame(0.0);
    rt
}

#[test]
fn a_sheet_is_a_card_over_a_scrim_that_closes_on_escape_and_gives_focus_back() {
    for dark in [true, false] {
        let mut rt = app(dark);
        assert!(rt.find("search-dialog").is_none());
        rt.click("search");
        rt.frame(1.0 / 60.0);
        rt.settle_all();
        rt.frame(0.0);
        assert!(rt.state.search.open);
        assert!(rt.find("search-dialog").is_some(), "the card");
        assert!(rt.find("search-scrim").is_some(), "the scrim");
        assert!(rt.find("search-dialog/brackets").is_some(), "its brackets");
        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        rt.frame(1.0 / 60.0);
        rt.settle_all();
        rt.frame(0.0);
        assert!(!rt.state.search.open, "Escape closes it");
        assert!(rt.find("search-dialog").is_none());
        assert_eq!(
            rt.presented_focus_key(),
            Some("search"),
            "focus goes back to the button that opened it"
        );
    }
}

#[test]
fn the_scrim_is_the_canvas_at_78_percent_with_no_blur() {
    for t in [Tokens::dark(), Tokens::light()] {
        assert_eq!(console::SCRIM_ALPHA, 0.78);
        let scrim = t.canvas.alpha(console::SCRIM_ALPHA).hex();
        assert!(scrim.to_lowercase().ends_with("c7"), "{scrim}");
    }
}

#[test]
fn a_title_row_keeps_the_persons_names_in_their_case() {
    let l = console::Label::words("Save chip ").then_verbatim("craft");
    assert_eq!(l.shown(), "SAVE CHIP craft");
    assert_eq!(l.name(), "Save chip craft");
}

#[test]
fn a_person_only_sheet_is_flagged_and_its_footer_holds_cancel_then_the_action() {
    let t = Tokens::dark();
    let cancel = console::button(&t, "sheet/cancel", "Cancel").autofocus();
    let confirm = cyber_app::ui::button::screen_primary(&t, "sheet/confirm", "Write chip").build();
    let modal = console::Modal::new("sheet", "Save chip", rune::el()).person_only(
        cancel,
        Some(confirm),
        cyber_app::ui::button::Tier::Secondary,
    );
    assert!(modal.is_person_only());
    assert!(!console::Modal::new("plain", "Plain", rune::el()).is_person_only());
}

#[test]
fn the_knob_slides_to_its_end_instead_of_jumping() {
    let mut rt = toggle(false, true, true);
    rt.frame(1.0 / 60.0);
    let (off, _) = rt.presented("sw/knob").expect("the knob");
    rt.click("sw");
    rt.frame(1.0 / 60.0);
    let (mid, _) = rt.presented("sw/knob").expect("the knob");
    for _ in 0..60 {
        rt.frame(1.0 / 60.0);
    }
    let (on, _) = rt.presented("sw/knob").expect("the knob");
    assert!(on[0] > off[0], "it ends at the far end: {off:?} {on:?}");
    assert!(
        mid[0] > off[0] && mid[0] < on[0],
        "one frame in, it is on its way: {off:?} {mid:?} {on:?}"
    );
}
