use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use cyber_app::data::{DraftNeed, HomeData};
use cyber_app::home::Tab;
use cyber_app::login::{self, Status};
use cyber_app::memory::Phase;
use cyber_app::menubar::{Glance, Pick, Surface};
use cyber_app::prefs::{self, Preferences};
use cyber_app::scenes;
use cyber_app::settings_edit::Mac;
use cyber_app::settings_view::Pane;
use cyber_app::shell::Section;
use cyber_app::ui::state::Loadable;
use cyber_app::{State, view};
use rune::{Env, Runtime, Shell};
use serde_json::Value;

const SWITCH: &str = "Menu-bar item";

struct Seen(Rc<RefCell<Vec<Glance>>>);

impl Surface for Seen {
    fn show(&self, glance: &Glance) {
        self.0.borrow_mut().push(glance.clone());
    }
}

fn runtime(memory: &Arc<prefs::Memory>) -> Runtime<State> {
    let mut s = State {
        section: Section::Settings,
        pane: Pane::General,
        paused: true,
        ..State::default()
    };
    s.use_mac(Mac {
        prefs: memory.clone(),
        login: Arc::new(login::Memory::new(Status::Off)),
    });
    let mut rt = Runtime::new(
        s,
        view,
        (1100.0, 720.0),
        Env {
            system_dark: false,
            scale: 2.0,
        },
    );
    rt.frame(0.0);
    rt
}

fn frame(rt: &mut Runtime<State>) {
    rt.invalidate();
    rt.frame(1.0 / 60.0);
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

fn switch_on(rt: &mut Runtime<State>) -> bool {
    let tree = rt.accessibility_json();
    let found = nodes(&tree)
        .into_iter()
        .find(|n| n["role"] == "switch" && n["name"] == SWITCH)
        .expect("the menu-bar switch is in General");
    found["states"]
        .as_array()
        .is_some_and(|s| s.iter().any(|v| v == "checked"))
}

fn light_it(rt: &mut Runtime<State>) -> Rc<RefCell<Vec<Glance>>> {
    let seen = Rc::new(RefCell::new(Vec::new()));
    rt.state.bar.put(Box::new(Seen(seen.clone())));
    seen
}

fn closing(rt: &mut Runtime<State>) -> Option<Shell> {
    rt.update(|s, tx| s.closed(tx));
    rt.take_shell_request()
}

#[test]
fn the_item_is_on_by_default_and_the_switch_in_general_says_so() {
    let memory = Arc::new(prefs::Memory::default());
    let mut rt = runtime(&memory);
    assert!(rt.state.menu_bar);
    assert!(switch_on(&mut rt));
}

#[test]
fn the_switch_turns_the_item_off_and_on_and_the_choice_is_kept() {
    let memory = Arc::new(prefs::Memory::default());
    let mut rt = runtime(&memory);
    rt.click("settings/menubar/switch");
    frame(&mut rt);
    assert!(!rt.state.menu_bar);
    assert!(!memory.menu_bar(), "kept in the preferences");
    assert!(!switch_on(&mut rt));

    let again = runtime(&memory);
    assert!(!again.state.menu_bar, "the next launch reads it back");

    rt.click("settings/menubar/switch");
    frame(&mut rt);
    assert!(rt.state.menu_bar);
    assert!(memory.menu_bar());
    assert!(switch_on(&mut rt));
}

#[test]
fn closing_the_window_leaves_the_app_in_the_menu_bar_while_the_item_is_on() {
    let memory = Arc::new(prefs::Memory::default());
    let mut rt = runtime(&memory);
    light_it(&mut rt);
    assert!(rt.state.stays_in_menu_bar());
    assert_eq!(closing(&mut rt), None, "nothing asks the app to quit");
}

#[test]
fn closing_the_window_quits_the_app_once_the_item_is_off() {
    let memory = Arc::new(prefs::Memory::default());
    let mut rt = runtime(&memory);
    light_it(&mut rt);
    rt.click("settings/menubar/switch");
    frame(&mut rt);
    assert!(!rt.state.bar.lit(), "switching it off takes the item down");
    assert!(!rt.state.stays_in_menu_bar());
    assert_eq!(closing(&mut rt), Some(Shell::Quit));
}

#[test]
fn closing_the_window_quits_when_the_item_could_not_be_put_in_the_menu_bar() {
    let memory = Arc::new(prefs::Memory::default());
    let mut rt = runtime(&memory);
    assert!(rt.state.menu_bar);
    assert!(!rt.state.bar.lit(), "no item was made");
    assert_eq!(
        closing(&mut rt),
        Some(Shell::Quit),
        "an app nobody can see must not stay running"
    );
}

#[test]
fn the_item_shows_what_home_read_and_follows_it() {
    let memory = Arc::new(prefs::Memory::default());
    let mut rt = runtime(&memory);
    let seen = light_it(&mut rt);
    rt.state.sync_bar();
    assert_eq!(seen.borrow().len(), 1);
    assert_eq!(seen.borrow()[0].status, "Cyber is reading");

    rt.state.data = Loadable::Ready(HomeData::of(scenes::overview(|_| {})));
    rt.state.sync_bar();
    rt.state.sync_bar();
    assert_eq!(seen.borrow().len(), 2, "an unchanged read draws nothing");
    let healthy = seen.borrow()[1].clone();
    assert_eq!(healthy.status, "Cyber is working");
    assert!(healthy.coverage.is_some());

    let mut needing = scenes::overview(|_| {});
    needing.draft_need = Some(DraftNeed::Draft);
    let count = needing.needs_count();
    rt.state.data = Loadable::Ready(HomeData::of(needing));
    rt.state.sync_bar();
    let last = seen.borrow().last().cloned().unwrap();
    assert_eq!(seen.borrow().len(), 3);
    assert_eq!(last.needs, count);
    assert!(last.attention);
}

#[test]
fn nothing_is_drawn_while_the_item_is_off() {
    let memory = Arc::new(prefs::Memory::default());
    memory.set_menu_bar(false);
    let mut rt = runtime(&memory);
    assert!(!rt.state.menu_bar);
    let seen = light_it(&mut rt);
    rt.state.sync_bar();
    assert!(seen.borrow().is_empty());
}

#[test]
fn each_tile_and_the_badge_open_the_window_on_what_they_count() {
    let memory = Arc::new(prefs::Memory::default());
    let mut rt = runtime(&memory);
    rt.state.section = Section::Settings;
    rt.state.data = Loadable::Ready(HomeData::of(scenes::overview(|_| {})));

    rt.update(|s, tx| s.pick(Pick::Needs, tx));
    assert_eq!(rt.state.section, Section::Home);
    assert_eq!(rt.state.home_view.tab, Some(Tab::NeedsYou));

    rt.update(|s, tx| s.pick(Pick::Kept, tx));
    assert_eq!(rt.state.section, Section::Memory);
    assert_eq!(rt.state.memory.phase, Some(Phase::InUse));

    rt.update(|s, tx| s.pick(Pick::Waiting, tx));
    assert_eq!(rt.state.section, Section::Memory);
    assert_eq!(rt.state.memory.phase, Some(Phase::Waiting));

    rt.update(|s, tx| s.pick(Pick::Settings, tx));
    assert_eq!(rt.state.section, Section::Settings);

    rt.update(|s, tx| s.pick(Pick::Coverage, tx));
    assert_eq!(rt.state.section, Section::Home);

    rt.update(|s, tx| s.pick(Pick::Open, tx));
    assert_eq!(
        rt.state.section,
        Section::Home,
        "Open cyber changes nothing"
    );
}

#[test]
fn a_failed_read_shows_that_instead_of_reading() {
    use cyber_app::ui::error::{AppError, ErrorCode};
    let memory = Arc::new(prefs::Memory::default());
    let mut rt = runtime(&memory);
    rt.state.data = Loadable::Failed(AppError::new(ErrorCode::SearchFailed, "locked"));
    assert_eq!(rt.state.glance().status, "Cyber can't read its files");
    assert!(rt.state.glance().attention);
}
