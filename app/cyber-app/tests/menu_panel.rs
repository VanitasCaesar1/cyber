use std::sync::{Arc, Mutex};

use cyber_app::activity::Counts;
use cyber_app::menubar::{Glance, Pick};
use cyber_app::panel::{self, Gate, Out, Panel};
use cyber_app::prefs::Appearance;
use cyber_app::scenes;
use rune::{Env, Key, KeyEvent, Mods, Runtime};
use serde_json::Value;

type Heard = Arc<Mutex<Vec<Out>>>;

fn needing() -> Glance {
    let mut o = scenes::overview(|_| {});
    o.draft_need = Some(cyber_app::data::DraftNeed::Draft);
    Glance::of(Some(&o), Counts::default())
}

fn runtime(glance: Glance, open: bool) -> (Runtime<Panel>, Heard) {
    let heard: Heard = Arc::default();
    let sink = heard.clone();
    let out: panel::Sink = Arc::new(move |o| sink.lock().unwrap().push(o));
    let size = panel::size(&glance);
    let mut p = Panel::new(glance, Appearance::Dark, out, Arc::new(Gate::default()));
    p.open = open;
    let mut rt = Runtime::new(
        p,
        panel::view,
        size,
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    rt.frame(0.0);
    rt.frame(1.0);
    (rt, heard)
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

fn named(rt: &Runtime<Panel>, role: &str, name: &str) -> bool {
    let tree = rt.accessibility_json();
    nodes(&tree)
        .into_iter()
        .any(|n| n["role"] == role && n["name"] == name)
}

fn rect(rt: &Runtime<Panel>, key: &str) -> Option<[f32; 4]> {
    rt.presented(key).map(|(r, _)| r)
}

fn key(code: Key, mods: Mods) -> KeyEvent {
    KeyEvent { key: code, mods }
}

fn press(rt: &mut Runtime<Panel>, k: KeyEvent) -> bool {
    let mut used = false;
    rt.update(|p, tx| used = panel::on_key(p, &k, tx));
    used
}

#[test]
fn a_closed_panel_draws_nothing_and_an_open_one_draws_the_card() {
    let (rt, _) = runtime(needing(), false);
    assert!(rect(&rt, "panel/card").is_none());
    let (rt, _) = runtime(needing(), true);
    assert!(rect(&rt, "panel/card").is_some());
}

#[test]
fn the_card_is_as_tall_as_the_overlay_was_sized_for() {
    for g in [
        needing(),
        Glance::of(None, Counts::default()),
        Glance::unreadable(),
    ] {
        let expected = [panel::CARD_W, panel::card_height(&g)];
        let (rt, _) = runtime(g, true);
        let [_, _, w, h] = rect(&rt, "panel/card").expect("the card is drawn");
        assert!((w - expected[0]).abs() < 0.5, "{w} wide");
        assert!(
            (h - expected[1]).abs() < 0.5,
            "{h} tall, wanted {}",
            expected[1]
        );
    }
}

#[test]
fn the_panel_names_the_status_the_badge_the_counts_and_the_actions() {
    let (rt, _) = runtime(needing(), true);
    let g = needing();
    assert!(named(
        &rt,
        "button",
        &format!("{}. Show them", g.needs_words().unwrap())
    ));
    assert!(named(&rt, "button", &g.coverage_words()));
    assert!(named(&rt, "button", "Open Cyber"));
    assert!(named(&rt, "button", "Settings…"));
    assert!(named(&rt, "button", "Quit Cyber"));
    let counts = g.counts.unwrap();
    assert!(named(
        &rt,
        "button",
        &format!("Kept this week: {}", counts.kept)
    ));
    assert!(named(
        &rt,
        "button",
        &format!("Waiting for you: {}", counts.waiting)
    ));
    assert!(
        !named(&rt, "button", "Repeats avoided: not measured yet"),
        "a count nothing measures opens nothing"
    );
}

#[test]
fn each_part_that_acts_sends_the_pick_the_native_menu_would() {
    let cases = [
        ("panel/needs", Pick::Needs),
        ("panel/coverage", Pick::Coverage),
        ("panel/kept", Pick::Kept),
        ("panel/waiting", Pick::Waiting),
        ("panel/open", Pick::Open),
        ("panel/settings", Pick::Settings),
        ("panel/quit", Pick::Quit),
    ];
    for (key, pick) in cases {
        let (mut rt, heard) = runtime(needing(), true);
        rt.click(key);
        assert_eq!(*heard.lock().unwrap(), [Out::Pick(pick)], "{key}");
    }
}

#[test]
fn the_unmeasured_count_is_a_dash_and_does_nothing_when_clicked() {
    let (mut rt, heard) = runtime(needing(), true);
    rt.click("panel/avoided");
    assert!(heard.lock().unwrap().is_empty());
}

#[test]
fn before_the_first_read_the_panel_has_the_status_open_and_the_foot_only() {
    let (rt, _) = runtime(Glance::of(None, Counts::default()), true);
    assert!(named(&rt, "button", "Open Cyber"));
    assert!(named(&rt, "button", "Quit Cyber"));
    assert!(rect(&rt, "panel/coverage").is_none());
    assert!(rect(&rt, "panel/tiles").is_none());
}

#[test]
fn escape_dismisses_and_command_comma_and_q_do_what_their_keycaps_say() {
    let (mut rt, heard) = runtime(needing(), true);
    assert!(press(&mut rt, key(Key::Escape, Mods::default())));
    assert_eq!(*heard.lock().unwrap(), [Out::Dismiss]);
    heard.lock().unwrap().clear();

    let cmd = Mods {
        cmd: true,
        ..Mods::default()
    };
    assert!(press(&mut rt, key(Key::Command(','), cmd)));
    assert!(press(&mut rt, key(Key::Command('q'), cmd)));
    assert_eq!(
        *heard.lock().unwrap(),
        [Out::Pick(Pick::Settings), Out::Pick(Pick::Quit)]
    );
    assert!(!press(&mut rt, key(Key::Text("x".into()), Mods::default())));
}

#[test]
fn a_closed_panel_ignores_keys() {
    let (mut rt, heard) = runtime(needing(), false);
    assert!(!press(&mut rt, key(Key::Escape, Mods::default())));
    assert!(heard.lock().unwrap().is_empty());
}

#[test]
fn losing_the_keys_dismisses_only_after_the_panel_had_them() {
    let (mut rt, heard) = runtime(needing(), true);
    rt.update(|p, tx| panel::on_focus(p, false, tx));
    assert!(
        heard.lock().unwrap().is_empty(),
        "a blur before the panel took the keys is not a click away"
    );
    rt.update(|p, tx| panel::on_focus(p, true, tx));
    rt.update(|p, tx| panel::on_focus(p, false, tx));
    assert_eq!(*heard.lock().unwrap(), [Out::Away]);
    rt.update(|p, tx| panel::on_focus(p, false, tx));
    assert_eq!(heard.lock().unwrap().len(), 1, "once");
}

#[test]
fn a_blur_while_closing_is_not_a_second_dismissal() {
    let (mut rt, heard) = runtime(needing(), true);
    rt.update(|p, tx| panel::on_focus(p, true, tx));
    rt.update(|p, _| p.open = false);
    rt.update(|p, tx| panel::on_focus(p, false, tx));
    assert!(heard.lock().unwrap().is_empty());
}

#[test]
fn the_overlay_is_a_regions_overlay_that_takes_keys_on_demand() {
    let spec = panel::spec(&needing());
    let text = format!("{:?}", spec.options);
    assert!(text.contains("OnDemand"), "{text}");
    assert!(text.contains("Regions"), "{text}");
    assert!(spec.interactive);
}
