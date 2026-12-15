use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use rune::{
    AppHandle, OverlayHandle, Shortcut, Tray, TrayError, TrayEvent, TrayIcon, TrayItem, TraySpec,
};

use crate::State;
use crate::activity::Counts as Week;
use crate::data::{Headline, Overview, Tone, WINDOW_DAYS};
use crate::home::Tab;
use crate::memory::Phase;
use crate::panel::{self, Gate, Out, Panel, Press};
use crate::prefs::Appearance;
use crate::shell::Section;
use crate::tokens::motion;
use crate::ui::coverage::Day;
use crate::ui::state::Loadable;

const MARK: &str = include_str!("../../../brand/cyber-mark-16.svg");
const GRID: u32 = 16;
pub(crate) const DOT_AT: (f32, f32) = (13.0, 3.0);
pub(crate) const DOT_RADIUS: f32 = 2.4;
pub(crate) const RING_RADIUS: f32 = 3.6;
const SAMPLES: u32 = 4;
const ID: &str = "dev.cyber.app.status";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Open,
    Needs,
    Coverage,
    Kept,
    Waiting,
    Settings,
    Quit,
}

impl Pick {
    pub fn id(self) -> &'static str {
        match self {
            Pick::Open => "open",
            Pick::Needs => "needs",
            Pick::Coverage => "coverage",
            Pick::Kept => "kept",
            Pick::Waiting => "waiting",
            Pick::Settings => "settings",
            Pick::Quit => "quit",
        }
    }

    pub fn parse(id: &str) -> Option<Pick> {
        [
            Pick::Open,
            Pick::Needs,
            Pick::Coverage,
            Pick::Kept,
            Pick::Waiting,
            Pick::Settings,
            Pick::Quit,
        ]
        .into_iter()
        .find(|p| p.id() == id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Glance {
    pub status: String,
    pub needs: usize,
    pub attention: bool,
    pub coverage: Option<usize>,
    pub counts: Option<Counts>,
    pub tone: Option<Tone>,
    pub field: Option<Field>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub days: Vec<Day>,
    pub today: usize,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counts {
    pub kept: usize,
    pub waiting: usize,
}

impl Glance {
    pub fn of(overview: Option<&Overview>, week: Week) -> Glance {
        let Some(o) = overview else {
            return Glance {
                status: "Cyber is reading".to_owned(),
                needs: 0,
                attention: false,
                coverage: None,
                counts: None,
                tone: None,
                field: None,
            };
        };
        let needs = o.needs_count();
        Glance {
            status: o.status.first.clone(),
            needs,
            attention: needs > 0
                || matches!(o.status.headline, Headline::Problem | Headline::NotWorking),
            coverage: o.percent,
            counts: Some(Counts {
                kept: week.kept_by_you + week.kept_by_agent + week.kept_automatically,
                waiting: week.waiting,
            }),
            tone: o.status.tone,
            field: Some(Field {
                days: o.days.clone(),
                today: o.today,
                name: o.field_name.clone(),
            }),
        }
    }

    pub fn unreadable() -> Glance {
        Glance {
            status: "Cyber can't read its files".to_owned(),
            needs: 0,
            attention: true,
            coverage: None,
            counts: None,
            tone: Some(Tone::Bad),
            field: None,
        }
    }

    pub fn needs_words(&self) -> Option<String> {
        match self.needs {
            0 => None,
            1 => Some("1 needs you".to_owned()),
            n => Some(format!("{n} need you")),
        }
    }

    pub fn coverage_words(&self) -> String {
        match self.coverage {
            Some(p) => format!("Coverage, {WINDOW_DAYS} days: {p}%"),
            None => format!("Coverage, {WINDOW_DAYS} days: no session yet"),
        }
    }

    pub fn title(&self) -> String {
        if self.needs == 0 {
            String::new()
        } else {
            self.needs.to_string()
        }
    }

    pub fn label(&self) -> String {
        match self.needs_words() {
            Some(needs) => format!("{}. {needs}.", self.status),
            None => format!("{}.", self.status),
        }
    }

    pub fn items(&self) -> Vec<TrayItem> {
        let mut out = vec![TrayItem::action("status", self.status.clone()).enabled(false)];
        if let Some(needs) = self.needs_words() {
            out.push(TrayItem::action(Pick::Needs.id(), needs));
        }
        let Some(counts) = self.counts else {
            out.push(TrayItem::Separator);
            out.push(TrayItem::action(Pick::Open.id(), "Open Cyber"));
            out.extend(tail());
            return out;
        };
        out.push(TrayItem::Separator);
        out.push(TrayItem::action(Pick::Coverage.id(), self.coverage_words()));
        out.push(TrayItem::action(
            Pick::Kept.id(),
            format!("Kept this week: {}", counts.kept),
        ));
        out.push(TrayItem::action(
            Pick::Waiting.id(),
            format!("Waiting for you: {}", counts.waiting),
        ));
        out.push(TrayItem::action("avoided", "Repeats avoided: not measured yet").enabled(false));
        out.push(TrayItem::Separator);
        out.push(TrayItem::action(Pick::Open.id(), "Open Cyber"));
        out.extend(tail());
        out
    }

    pub fn icon(&self) -> TrayIcon {
        icon(self.attention)
    }
}

fn tail() -> Vec<TrayItem> {
    let key = |s: &str| -> Shortcut { s.parse().expect("a valid shortcut") };
    vec![
        TrayItem::Separator,
        TrayItem::action(Pick::Settings.id(), "Settings…").key_equivalent(key("cmd+comma")),
        TrayItem::action(Pick::Quit.id(), "Quit Cyber").key_equivalent(key("cmd+q")),
    ]
}

pub(crate) fn mark_rects() -> Vec<(u32, u32, u32, u32)> {
    let mut rects = Vec::new();
    let Some(start) = MARK.find(" d=\"") else {
        return rects;
    };
    let path = &MARK[start + 4..];
    let path = path.split('"').next().unwrap_or("");
    for shape in path.split(['Z', 'z']) {
        let shape = shape.trim().trim_start_matches('M');
        let Some((x, rest)) = number(shape) else {
            continue;
        };
        let Some((y, rest)) = number(rest.trim_start()) else {
            continue;
        };
        let Some(rest) = rest.strip_prefix('h') else {
            continue;
        };
        let Some((w, rest)) = number(rest) else {
            continue;
        };
        let Some(rest) = rest.strip_prefix('v') else {
            continue;
        };
        let Some((h, _)) = number(rest) else {
            continue;
        };
        rects.push((x, y, w, h));
    }
    rects
}

fn number(s: &str) -> Option<(u32, &str)> {
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    let n = s[..end].parse().ok()?;
    Some((n, &s[end..]))
}

fn share_of(cx: f32, cy: f32, radius: f32, px: u32, py: u32, scale: u32) -> f32 {
    let mut inside = 0;
    for sy in 0..SAMPLES {
        for sx in 0..SAMPLES {
            let x = (px as f32 + (sx as f32 + 0.5) / SAMPLES as f32) / scale as f32;
            let y = (py as f32 + (sy as f32 + 0.5) / SAMPLES as f32) / scale as f32;
            if (x - cx).hypot(y - cy) <= radius {
                inside += 1;
            }
        }
    }
    inside as f32 / (SAMPLES * SAMPLES) as f32
}

pub fn pixels(scale: u32, dot: bool) -> Vec<u8> {
    let side = GRID * scale;
    let mut alpha = vec![0f32; (side * side) as usize];
    for (x, y, w, h) in mark_rects() {
        for py in y * scale..(y + h) * scale {
            for px in x * scale..(x + w) * scale {
                if px < side && py < side {
                    alpha[(py * side + px) as usize] = 1.0;
                }
            }
        }
    }
    if dot {
        for py in 0..side {
            for px in 0..side {
                let i = (py * side + px) as usize;
                let ring = share_of(DOT_AT.0, DOT_AT.1, RING_RADIUS, px, py, scale);
                let disc = share_of(DOT_AT.0, DOT_AT.1, DOT_RADIUS, px, py, scale);
                alpha[i] = (alpha[i] * (1.0 - ring)).max(disc);
            }
        }
    }
    alpha
        .into_iter()
        .flat_map(|a| [0, 0, 0, (a * 255.0).round() as u8])
        .collect()
}

pub fn icon(dot: bool) -> TrayIcon {
    let points = GRID as f32;
    TrayIcon::rgba(GRID, GRID, pixels(1, dot))
        .with_rgba(GRID * 2, GRID * 2, pixels(2, dot))
        .point_size(points, points)
        .template(true)
}

pub trait Surface {
    fn show(&self, glance: &Glance);

    fn look(&self, _appearance: Appearance) {}
}

struct Control {
    gate: Arc<Gate>,
    tray: Mutex<Option<Tray>>,
    panel: OverlayHandle<Panel>,
    size: Mutex<(f32, f32)>,
}

impl Control {
    fn press(&self) {
        match self.gate.press(Instant::now()) {
            Press::Open => self.open(),
            Press::Close => self.close(false),
            Press::Ignore => {}
        }
    }

    fn open(&self) {
        let size = *self.size.lock().unwrap_or_else(|e| e.into_inner());
        let rect = {
            let guard = self.tray.lock().unwrap_or_else(|e| e.into_inner());
            let Some(tray) = guard.as_ref() else {
                return;
            };
            tray.rect()
        };
        let at = rect.and_then(|rect| panel::slot(rect, &rune::displays(), size));
        self.panel.resize(size);
        self.panel.set_placement(at.map(panel::Slot::placement));
        self.panel.update(|p, tx| {
            p.open = true;
            p.heard = false;
            tx.animated();
        });
        if self.gate.reduced() {
            self.panel.show();
        } else {
            self.panel
                .fade_in(Duration::from_secs_f32(motion::SHEET_IN));
        }
        self.panel.request_keys();
        if let Some(tray) = self.tray.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            tray.set_highlighted(true);
        }
        self.gate.opened();
    }

    fn close(&self, away: bool) {
        if !self.gate.closed(away, Instant::now()) {
            return;
        }
        self.panel.update(|p, tx| {
            p.open = false;
            tx.animated();
        });
        if self.gate.reduced() {
            self.panel.hide();
        } else {
            self.panel
                .fade_out(Duration::from_secs_f32(motion::SHEET_OUT));
        }
        if let Some(tray) = self.tray.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            tray.set_highlighted(false);
        }
    }

    fn resize(&self, glance: &Glance) {
        let size = panel::size(glance);
        *self.size.lock().unwrap_or_else(|e| e.into_inner()) = size;
        if self.gate.is_open() {
            self.panel.resize(size);
        }
    }
}

pub struct Native {
    control: Arc<Control>,
}

impl Native {
    pub fn open(
        handle: AppHandle<State>,
        glance: &Glance,
        appearance: Appearance,
    ) -> Result<Native, TrayError> {
        let gate = Arc::new(Gate::default());
        let size = panel::size(glance);
        let control = Arc::new_cyclic(|weak: &Weak<Control>| {
            let out: panel::Sink = {
                let (weak, handle) = (weak.clone(), handle.clone());
                Arc::new(move |out| match out {
                    Out::Pick(pick) => {
                        if let Some(control) = weak.upgrade() {
                            control.close(false);
                        }
                        picked(&handle, pick);
                    }
                    Out::Away => {
                        if let Some(control) = weak.upgrade() {
                            control.close(true);
                        }
                    }
                    Out::Dismiss => {
                        if let Some(control) = weak.upgrade() {
                            control.close(false);
                        }
                    }
                })
            };
            let (shown, gate_for_panel) = (glance.clone(), gate.clone());
            let panel = handle.overlay(move || {
                (
                    panel::spec(&shown),
                    Panel::new(shown, appearance, out, gate_for_panel),
                )
            });
            Control {
                gate: gate.clone(),
                tray: Mutex::new(None),
                panel,
                size: Mutex::new(size),
            }
        });
        let spec = TraySpec::new(ID, glance.title(), glance.icon())
            .tooltip(glance.label())
            .menu(glance.items());
        let (weak, menu_handle) = (Arc::downgrade(&control), handle);
        let tray = Tray::new(spec, move |event| match event {
            TrayEvent::Activate { .. } => {
                if let Some(control) = weak.upgrade() {
                    control.press();
                }
            }
            TrayEvent::MenuOpened => {
                if let Some(control) = weak.upgrade() {
                    control.close(false);
                }
            }
            TrayEvent::Menu(id) => {
                if let Some(pick) = Pick::parse(&id) {
                    picked(&menu_handle, pick);
                }
            }
            _ => {}
        })?;
        *control.tray.lock().unwrap_or_else(|e| e.into_inner()) = Some(tray);
        let native = Native { control };
        native.show(glance);
        Ok(native)
    }
}

impl Drop for Native {
    fn drop(&mut self) {
        self.control.panel.close();
        self.control
            .tray
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
    }
}

impl Surface for Native {
    fn show(&self, glance: &Glance) {
        let tray = self.control.tray.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(tray) = tray.as_ref() {
            let _ = tray.set_icon(glance.icon());
            tray.set_title(glance.title());
            tray.set_tooltip(glance.label());
            tray.set_accessibility_label(glance.label());
            tray.set_menu(glance.items());
        }
        drop(tray);
        self.control.resize(glance);
        let glance = glance.clone();
        self.control.panel.update(move |p, _| p.glance = glance);
    }

    fn look(&self, appearance: Appearance) {
        self.control
            .panel
            .update(move |p, _| p.appearance = appearance);
    }
}

fn picked(handle: &AppHandle<State>, pick: Pick) {
    if pick == Pick::Quit {
        handle.quit();
        return;
    }
    handle.set_dock_icon(true);
    handle.open();
    if pick != Pick::Open {
        handle.update(move |s, tx| s.pick(pick, tx));
    }
}

#[derive(Default)]
pub struct Bar {
    surface: Option<Box<dyn Surface>>,
    shown: Option<Glance>,
    looked: Option<Appearance>,
}

impl Bar {
    pub fn lit(&self) -> bool {
        self.surface.is_some()
    }

    pub fn put(&mut self, surface: Box<dyn Surface>) {
        self.surface = Some(surface);
        self.shown = None;
        self.looked = None;
    }

    pub fn take_down(&mut self) {
        self.surface = None;
        self.shown = None;
        self.looked = None;
    }

    pub fn look(&mut self, appearance: Appearance) {
        let Some(surface) = &self.surface else {
            return;
        };
        if self.looked == Some(appearance) {
            return;
        }
        surface.look(appearance);
        self.looked = Some(appearance);
    }

    pub fn sync(&mut self, glance: &Glance) {
        let Some(surface) = &self.surface else {
            return;
        };
        if self.shown.as_ref() == Some(glance) {
            return;
        }
        surface.show(glance);
        self.shown = Some(glance.clone());
    }
}

pub fn stays(on: bool, lit: bool) -> bool {
    on && lit
}

impl State {
    pub fn glance(&self) -> Glance {
        let failed = match &self.data {
            Loadable::Failed(_) => true,
            other => other.data().is_some_and(|d| d.overview.is_err()),
        };
        if failed {
            Glance::unreadable()
        } else {
            Glance::of(
                self.overview(),
                self.activity()
                    .map(crate::activity::week)
                    .unwrap_or_default(),
            )
        }
    }

    pub fn stays_in_menu_bar(&self) -> bool {
        stays(self.menu_bar, self.bar.lit())
    }

    pub fn sync_bar(&mut self) {
        if !self.menu_bar {
            return;
        }
        let glance = self.glance();
        self.bar.sync(&glance);
        self.bar.look(self.appearance);
    }

    pub fn put_menu_bar(&mut self, handle: AppHandle<State>) {
        if !self.menu_bar || self.bar.lit() || rune::is_headless() {
            return;
        }
        if let Ok(native) = Native::open(handle, &self.glance(), self.appearance) {
            self.bar.put(Box::new(native));
        }
    }

    pub fn set_menu_bar(&mut self, on: bool) {
        if self.menu_bar == on {
            return;
        }
        self.menu_bar = on;
        self.prefs.set_menu_bar(on);
        if on {
            if let Some(handle) = crate::handle() {
                self.put_menu_bar(handle.clone());
            }
        } else {
            self.bar.take_down();
        }
    }

    pub fn pick(&mut self, pick: Pick, tx: &mut rune::Tx) {
        if self.welcome_open() || self.welcome_asking() {
            return;
        }
        match pick {
            Pick::Open | Pick::Quit => {}
            Pick::Needs => self.open_home(Tab::NeedsYou, tx),
            Pick::Coverage => {
                self.go(Section::Home);
                self.search.open = false;
            }
            Pick::Kept => self.open_memory(Some(Phase::InUse)),
            Pick::Waiting => self.open_memory(Some(Phase::Waiting)),
            Pick::Settings => {
                self.go(Section::Settings);
                self.search.open = false;
            }
        }
    }

    pub fn closed(&mut self, tx: &mut rune::Tx) {
        if rune::quitting() {
            return;
        }
        if self.stays_in_menu_bar() {
            if let Some(handle) = crate::handle() {
                handle.set_dock_icon(false);
            }
        } else {
            tx.quit();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{Status, Tone};
    use std::cell::RefCell;
    use std::rc::Rc;

    fn overview(f: impl FnOnce(&mut Overview)) -> Overview {
        let mut o = crate::scenes::overview(|_| {});
        f(&mut o);
        o
    }

    fn needing() -> Overview {
        overview(|o| o.draft_need = Some(crate::data::DraftNeed::Draft))
    }

    fn labels(items: &[TrayItem]) -> Vec<String> {
        items
            .iter()
            .filter_map(|i| match i {
                TrayItem::Action { label, .. } => Some(label.clone()),
                TrayItem::KeyEquivalent { item, .. } => match &**item {
                    TrayItem::Action { label, .. } => Some(label.clone()),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_mark_parses_into_its_pixel_rectangles() {
        let rects = mark_rects();
        assert_eq!(rects.len(), MARK.matches('Z').count());
        assert!(rects.contains(&(6, 1, 1, 1)));
        assert!(rects.contains(&(5, 3, 9, 1)));
        assert!(
            rects
                .iter()
                .all(|(x, y, w, h)| x + w <= GRID && y + h <= GRID)
        );
    }

    #[test]
    fn the_icon_is_the_marks_pixels_in_one_colour_that_macos_tints() {
        let icon = icon(false);
        let rects = mark_rects();
        let one = pixels(1, false);
        let alpha = |x: u32, y: u32| one[((y * GRID + x) * 4 + 3) as usize];
        for (x, y, w, h) in &rects {
            for py in *y..y + h {
                for px in *x..x + w {
                    assert_eq!(alpha(px, py), 255, "({px}, {py}) is inside the mark");
                }
            }
        }
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(15, 15), 0);
        assert!(one.chunks(4).all(|p| p[..3] == [0, 0, 0]));
        assert!(format!("{icon:?}").contains("template: true"));
    }

    #[test]
    fn two_pixel_rows_of_the_mark_double_exactly_at_two_times() {
        let one = pixels(1, false);
        let two = pixels(2, false);
        for y in 0..GRID {
            for x in 0..GRID {
                let a = one[((y * GRID + x) * 4 + 3) as usize];
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let side = GRID * 2;
                    assert_eq!(
                        two[(((y * 2 + dy) * side + x * 2 + dx) * 4 + 3) as usize],
                        a
                    );
                }
            }
        }
    }

    #[test]
    fn a_dot_is_drawn_over_the_marks_top_right_and_nowhere_else_changes_much() {
        let plain = pixels(2, false);
        let dotted = pixels(2, true);
        assert_ne!(plain, dotted);
        let side = GRID * 2;
        let alpha = |p: &[u8], x: u32, y: u32| p[((y * side + x) * 4 + 3) as usize];
        assert_eq!(alpha(&dotted, 26, 6), 255, "the dot's centre is solid");
        assert_eq!(alpha(&dotted, 2, 30), alpha(&plain, 2, 30));
        assert_eq!(alpha(&dotted, 8, 14), alpha(&plain, 8, 14));
        let changed = plain
            .chunks(4)
            .zip(dotted.chunks(4))
            .filter(|(a, b)| a != b)
            .count();
        assert!(changed < (side * side / 6) as usize, "{changed}");
    }

    #[test]
    fn a_working_cyber_with_nothing_waiting_shows_its_words_and_no_count() {
        let o = overview(|o| {
            o.status = Status {
                headline: Headline::Working,
                tone: Some(Tone::Ok),
                first: "Cyber is working".to_owned(),
                second: String::new(),
                action: None,
                error: None,
            };
            o.rules.waiting.clear();
            o.health.clear();
            o.draft_need = None;
            o.percent = Some(99);
        });
        let week = Week {
            kept_by_you: 1,
            kept_by_agent: 1,
            kept_automatically: 1,
            dismissed: 4,
            ..Week::default()
        };
        let g = Glance::of(Some(&o), week);
        assert_eq!(g.status, "Cyber is working");
        assert_eq!(g.needs, 0);
        assert!(!g.attention);
        assert_eq!(g.title(), "");
        assert_eq!(g.needs_words(), None);
        assert_eq!(g.label(), "Cyber is working.");
        assert_eq!(
            labels(&g.items()),
            [
                "Cyber is working",
                "Coverage, 14 days: 99%",
                "Kept this week: 3",
                "Waiting for you: 0",
                "Repeats avoided: not measured yet",
                "Open Cyber",
                "Settings…",
                "Quit Cyber",
            ]
        );
    }

    #[test]
    fn the_count_beside_the_icon_is_the_needs_you_lists_length() {
        let o = needing();
        let g = Glance::of(Some(&o), Week::default());
        assert_eq!(g.needs, o.needs_count());
        assert!(g.needs > 0, "the sample has something waiting");
        assert!(g.attention);
        assert_eq!(g.title(), g.needs.to_string());
        let words = g.needs_words().unwrap();
        assert!(words.ends_with("need you") || words == "1 needs you");
        assert_eq!(labels(&g.items())[1], words);
        assert!(g.label().ends_with(&format!("{words}.")));
    }

    #[test]
    fn one_thing_needing_you_reads_as_a_sentence() {
        let g = Glance {
            status: "Cyber is working".to_owned(),
            needs: 1,
            attention: true,
            coverage: None,
            counts: None,
            tone: None,
            field: None,
        };
        assert_eq!(g.needs_words().as_deref(), Some("1 needs you"));
        let g = Glance { needs: 2, ..g };
        assert_eq!(g.needs_words().as_deref(), Some("2 need you"));
    }

    #[test]
    fn a_not_working_cyber_draws_the_dot_even_when_nothing_is_waiting() {
        let o = overview(|o| {
            o.status.headline = Headline::NotWorking;
            o.rules.waiting.clear();
            o.health.clear();
            o.draft_need = None;
        });
        let g = Glance::of(Some(&o), Week::default());
        assert_eq!(g.needs, o.needs_count());
        assert!(g.attention);
    }

    #[test]
    fn no_session_yet_says_so_instead_of_a_percent() {
        let o = overview(|o| o.percent = None);
        let g = Glance::of(Some(&o), Week::default());
        assert_eq!(g.coverage_words(), "Coverage, 14 days: no session yet");
    }

    #[test]
    fn before_the_first_read_it_shows_only_the_status_open_and_the_foot() {
        let g = Glance::of(None, Week::default());
        assert_eq!(g.status, "Cyber is reading");
        assert!(!g.attention);
        assert_eq!(
            labels(&g.items()),
            ["Cyber is reading", "Open Cyber", "Settings…", "Quit Cyber"]
        );
    }

    #[test]
    fn a_home_that_cannot_be_read_says_so_and_draws_the_dot() {
        let g = Glance::unreadable();
        assert!(g.attention);
        assert_eq!(g.needs, 0);
        assert_eq!(g.title(), "");
        assert_eq!(
            labels(&g.items()),
            [
                "Cyber can't read its files",
                "Open Cyber",
                "Settings…",
                "Quit Cyber"
            ]
        );
    }

    #[test]
    fn every_row_that_acts_has_an_id_that_comes_back_as_its_pick() {
        let o = needing();
        let g = Glance::of(Some(&o), Week::default());
        let mut picks = Vec::new();
        for item in g.items() {
            let inner = match &item {
                TrayItem::KeyEquivalent { item, .. } => &**item,
                other => other,
            };
            if let TrayItem::Action {
                id, enabled: true, ..
            } = inner
            {
                picks.push(Pick::parse(id).unwrap_or_else(|| panic!("{id} is not a pick")));
            }
        }
        for p in [
            Pick::Open,
            Pick::Needs,
            Pick::Coverage,
            Pick::Kept,
            Pick::Waiting,
            Pick::Settings,
            Pick::Quit,
        ] {
            assert!(picks.contains(&p), "{p:?} has a row");
            assert_eq!(Pick::parse(p.id()), Some(p));
        }
        assert_eq!(Pick::parse("status"), None);
    }

    #[test]
    fn settings_and_quit_carry_the_shortcuts_the_app_menu_gives_them() {
        let g = Glance::of(None, Week::default());
        let items = g.items();
        let shown: Vec<_> = items
            .iter()
            .filter_map(|i| i.key_equivalent_shortcut().map(ToString::to_string))
            .collect();
        assert_eq!(shown.len(), 2);
    }

    struct Seen(Rc<RefCell<Vec<Glance>>>);

    impl Surface for Seen {
        fn show(&self, glance: &Glance) {
            self.0.borrow_mut().push(glance.clone());
        }
    }

    #[test]
    fn the_bar_redraws_only_when_what_it_shows_changed() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let mut bar = Bar::default();
        let g = Glance::of(None, Week::default());
        bar.sync(&g);
        assert!(seen.borrow().is_empty(), "nothing is shown without an item");
        bar.put(Box::new(Seen(seen.clone())));
        assert!(bar.lit());
        bar.sync(&g);
        bar.sync(&g);
        assert_eq!(seen.borrow().len(), 1);
        let o = needing();
        let next = Glance::of(Some(&o), Week::default());
        bar.sync(&next);
        bar.sync(&next);
        assert_eq!(seen.borrow().len(), 2);
        bar.take_down();
        assert!(!bar.lit());
        bar.sync(&g);
        assert_eq!(seen.borrow().len(), 2);
    }

    #[test]
    fn the_window_closes_into_the_menu_bar_only_when_the_item_is_on_and_there() {
        assert!(stays(true, true));
        assert!(!stays(false, true));
        assert!(!stays(true, false));
        assert!(!stays(false, false));
    }
}
