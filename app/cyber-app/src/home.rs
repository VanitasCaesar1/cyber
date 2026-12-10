use std::cell::Cell;
use std::time::Duration;

use rune::{
    Color, Drag, El, Key, KeyEvent, MagnifyEvent, Phase, PointerEvent, Shape, TextStyle, Tween, Tx,
    WheelEvent, canvas_with, col, el, row, text,
};
use rune_kit::Skeleton;

use crate::State;
use crate::data::{Fix, Headline, Need, Overview, Repository, Tone};
use crate::settings::AgentRow;
use crate::tokens::{Tokens, space};
use crate::ui::console::{self, Item, TabStyle, Ticks};
use crate::ui::coverage;
use crate::ui::map::{self, Block, Camera, Look, Rect};
use crate::ui::{dotmatrix, power, ty};

pub const COPIED_FOR: f64 = 2.0;

pub fn auto_keep_command(on: bool) -> String {
    format!(
        "cyber config set auto_keep {} --yes",
        if on { "off" } else { "on" }
    )
}

pub fn copier(key: &str, command: String) -> impl Fn(&mut State, &mut Tx) + 'static {
    let key = key.to_owned();
    move |s: &mut State, tx: &mut Tx| {
        tx.copy(command.clone());
        s.copied = Some((key.clone(), std::time::Instant::now()));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    NeedsYou,
    ThisWeek,
    StartBlock,
    Hooks,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::NeedsYou, Tab::ThisWeek, Tab::StartBlock, Tab::Hooks];

    fn key(self) -> &'static str {
        match self {
            Tab::NeedsYou => "home/tab/needs-you",
            Tab::ThisWeek => "home/tab/this-week",
            Tab::StartBlock => "home/tab/start-block",
            Tab::Hooks => "home/tab/hooks",
        }
    }

    fn index(self) -> usize {
        Tab::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Glide {
    pub from: Camera,
    pub to: Camera,
    pub start: Option<f64>,
    pub fitted_after: bool,
}

pub struct HomeView {
    pub tab: Option<Tab>,
    pub placement: map::Placement,
    pub selected: Option<map::Id>,
    pub fitted: bool,
    pub camera: Camera,
    pub grab: Camera,
    pub glide: Option<Glide>,
    pub now: f64,
    pub hover: Option<usize>,
    pub focused: bool,
    pub section: [f32; 2],
    pub coverage_open: bool,
    pub leader: Option<Tween<[f32; 2]>>,
    pub reduce_motion: Cell<bool>,
}

impl Default for HomeView {
    fn default() -> HomeView {
        HomeView {
            tab: None,
            placement: map::Placement::default(),
            selected: None,
            fitted: true,
            camera: Camera::default(),
            grab: Camera::default(),
            glide: None,
            now: 0.0,
            hover: None,
            focused: false,
            section: [1100.0 - space::RAIL, 720.0 - crate::shell::TOP_BAR],
            coverage_open: false,
            leader: None,
            reduce_motion: Cell::new(false),
        }
    }
}

impl HomeView {
    pub fn gliding(&self) -> bool {
        self.glide.is_some()
    }
}

impl State {
    pub fn map_blocks(&self) -> Vec<Block> {
        let Some(d) = self.overview() else {
            return Vec::new();
        };
        let placement = self.home_view.placement.reconciled(&d.repositories);
        map::blocks(&placement, &d.repositories)
    }

    pub fn selected_index(&self, blocks: &[Block]) -> Option<usize> {
        self.home_view
            .selected
            .as_ref()
            .and_then(|id| blocks.iter().position(|b| b.id == *id))
            .or((!blocks.is_empty()).then_some(0))
    }

    pub fn map_is_empty(&self) -> bool {
        self.overview().is_some_and(|d| {
            d.repositories.is_empty()
                && matches!(d.status.headline, Headline::Working | Headline::Empty)
        })
    }

    pub fn clear_area(&self) -> Rect {
        map::clear_area(self.home_view.section)
    }

    pub fn camera(&self, blocks: &[Block]) -> Camera {
        let v = &self.home_view;
        if let Some(g) = &v.glide {
            let t = g.start.map_or(0.0, |s| (v.now - s) / map::GLIDE_SECS);
            return map::glide(g.from, g.to, t);
        }
        if v.fitted {
            return self.fit_camera(blocks);
        }
        v.camera
    }

    fn fit_camera(&self, blocks: &[Block]) -> Camera {
        let clear = self.clear_area();
        if blocks.is_empty() && self.map_is_empty() {
            map::fit(&map::ghost_blocks(), clear)
        } else {
            map::fit(blocks, clear)
        }
    }

    fn move_camera(&mut self, to: Camera, fitted_after: bool) {
        let blocks = self.map_blocks();
        let from = self.camera(&blocks);
        let v = &mut self.home_view;
        if v.reduce_motion.get() || from == to {
            v.camera = to;
            v.fitted = fitted_after;
            v.glide = None;
        } else {
            v.camera = from;
            v.fitted = false;
            v.glide = Some(Glide {
                from,
                to,
                start: None,
                fitted_after,
            });
        }
    }

    fn take_camera(&mut self) -> Camera {
        let blocks = self.map_blocks();
        let now = self.camera(&blocks);
        let v = &mut self.home_view;
        v.camera = now;
        v.fitted = false;
        v.glide = None;
        now
    }

    pub fn fit_map(&mut self) {
        let blocks = self.map_blocks();
        let to = self.fit_camera(&blocks);
        self.move_camera(to, true);
    }

    pub fn zoom_map(&mut self, dir: i32) {
        let cam = self.take_camera();
        let to = map::zoom_step(cam, dir, self.clear_area());
        self.move_camera(to, false);
    }

    pub fn select_block(&mut self, index: usize) {
        let blocks = self.map_blocks();
        let Some(b) = blocks.get(index) else {
            return;
        };
        self.set_selected(&b.id);
        let cam = self.camera(&blocks);
        let to = map::into_view(cam, map::marker_point(b), self.clear_area(), 16.0);
        if to != cam {
            let cam = self.take_camera();
            let to = map::into_view(cam, map::marker_point(b), self.clear_area(), 16.0);
            self.move_camera(to, false);
        }
    }

    fn set_selected(&mut self, id: &map::Id) {
        if self.home_view.selected.as_ref() == Some(id) {
            return;
        }
        let secs = if self.home_view.reduce_motion.get() {
            0.0
        } else {
            map::LEADER_SECS
        };
        self.home_view.selected = Some(id.clone());
        self.home_view.leader = Some(Tween::linear(
            [0.0, 0.0],
            [0.0, 1.0],
            Duration::from_secs_f32(secs),
        ));
    }

    pub fn sync_map(&mut self) {
        let Some(d) = self.overview() else { return };
        let repos: Vec<Repository> = d.repositories.clone();
        self.home_view.placement.reconcile(&repos);
        let blocks = self.map_blocks();
        let keep = self
            .home_view
            .selected
            .as_ref()
            .is_some_and(|id| blocks.iter().any(|b| b.id == *id));
        if !keep {
            self.home_view.selected = None;
            if let Some(first) = blocks.first() {
                let id = first.id.clone();
                self.set_selected(&id);
            }
        }
        if let Some(h) = self.home_view.hover
            && h >= blocks.len()
        {
            self.home_view.hover = None;
        }
    }

    pub fn advance_map(&mut self, now: f64) -> (bool, bool) {
        let v = &mut self.home_view;
        v.now = now;
        let Some(g) = v.glide.as_mut() else {
            return (false, false);
        };
        let start = *g.start.get_or_insert(now);
        if now - start >= map::GLIDE_SECS {
            v.camera = g.to;
            v.fitted = g.fitted_after;
            v.glide = None;
            return (true, false);
        }
        (true, true)
    }

    pub fn open_home(&mut self, tab: Tab, tx: &mut Tx) {
        self.go(crate::shell::Section::Home);
        self.search.open = false;
        self.home_view.tab = Some(tab);
        if let Some(key) = self.first_button(tab) {
            tx.focus_when_shown(key, true);
        }
    }

    fn first_button(&self, tab: Tab) -> Option<String> {
        let d = self.overview()?;
        match tab {
            Tab::NeedsYou => d
                .needs
                .iter()
                .find(|n| n.fix.is_some())
                .map(|n| format!("need/{}/copy", n.key)),
            Tab::Hooks => self
                .home_data()
                .and_then(|h| h.settings())
                .and_then(|st| st.agents.iter().position(|a| a.fix.is_some()))
                .map(|i| format!("hook/{i}/copy")),
            _ => None,
        }
    }

    pub fn home_tab(&self) -> Tab {
        self.home_view.tab.unwrap_or_else(|| {
            if self.overview().is_some_and(|d| d.needs_you()) {
                Tab::NeedsYou
            } else {
                Tab::ThisWeek
            }
        })
    }

    pub fn home_key(&mut self, ev: &KeyEvent) -> bool {
        if ev.is_command('+') || ev.is_command('=') {
            self.zoom_map(1);
            return true;
        }
        if ev.is_command('-') || ev.is_command('\u{2212}') || ev.is_command('_') {
            self.zoom_map(-1);
            return true;
        }
        if ev.is_command('0') {
            self.fit_map();
            return true;
        }
        if matches!(ev.key, Key::Escape) && self.home_view.coverage_open {
            self.home_view.coverage_open = false;
            return true;
        }
        false
    }
}

pub fn screen(t: &Tokens, s: &State) -> El {
    crate::ui::state::view(
        t,
        "home",
        &s.data,
        std::time::Instant::now(),
        || skeleton(t, s),
        |_| el(),
        crate::ui::error::failure_action(t, "home/failure"),
        |d| {
            crate::ui::state::part(
                t,
                "home/overview",
                &d.overview,
                crate::ui::error::failure_action(t, "home/overview/failure"),
                |o| loaded(t, s, o),
            )
        },
    )
}

fn copied(s: &State, key: &str) -> bool {
    s.copied
        .as_ref()
        .is_some_and(|(k, at)| k == key && at.elapsed().as_secs_f64() < COPIED_FOR)
}

pub(crate) fn copy_button(t: &Tokens, s: &State, key: &str, fix: &Fix, primary: bool) -> El {
    let label = if copied(s, key) {
        "Copied"
    } else {
        "Copy command"
    };
    let button = if primary {
        crate::ui::button::screen_primary(t, key, label).build()
    } else {
        console::button(t, key, label)
    };
    button
        .label(format!("{label}: {}", fix.label))
        .on_press(copier(key, fix.command.clone()))
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

fn loaded(t: &Tokens, s: &State, d: &Overview) -> El {
    let v = &s.home_view;
    let blocks = s.map_blocks();
    let empty = s.map_is_empty();
    let cam = s.camera(&blocks);
    let selected = s.selected_index(&blocks);
    let section = v.section;
    let collapsed = map::collapsed(section);

    let mut root = el()
        .key("home")
        .w_full()
        .h_full()
        .fill(t.canvas)
        .on_layout(|s: &mut State, r: [f32; 4]| {
            if (s.home_view.section[0] - r[2]).abs() > 0.01
                || (s.home_view.section[1] - r[3]).abs() > 0.01
            {
                s.home_view.section = [r[2], r[3]];
            }
        })
        .child(stage(t, s, &blocks, cam, selected, empty));

    let left_w = map::left_width(section);
    let detail = selected.map(|i| detail_card(t, &blocks[i], d));
    let status = status_card(t, s, d);
    let left = if collapsed {
        let mut card = console::floating_card(t)
            .key("home/left")
            .w(left_w)
            .child(status.rows)
            .gap(10.0);
        if let Some(detail) = detail {
            card = card
                .child(el().w_full().h(1.0).fill(t.edge).a11y_hidden())
                .child(detail.body);
        }
        col().absolute(space::MARGIN, space::MARGIN).child(card)
    } else {
        let mut c = col()
            .key("home/left")
            .absolute(space::MARGIN, space::MARGIN)
            .w(left_w)
            .gap(space::GAP);
        if let Some(detail) = detail {
            c = c.child(detail.card(t));
        }
        c.child(
            console::floating_card(t)
                .key("home/status")
                .w_full()
                .child(status.rows),
        )
    };
    root = root.child(left);

    if let (Some(i), Some(tween)) = (selected, v.leader.as_ref()) {
        root = root.child(leader(t, &blocks[i], cam, tween, i, section, collapsed));
    }

    root = root
        .child(coverage_panel(t, s, d, collapsed))
        .child(zoom_buttons(t))
        .child(tab_strip(t, s, d));
    root
}

fn stage(
    t: &Tokens,
    s: &State,
    blocks: &[Block],
    cam: Camera,
    selected: Option<usize>,
    empty: bool,
) -> El {
    let v = &s.home_view;
    let look = Look {
        selected,
        hover: v.hover,
        focused: v.focused,
    };
    let (tt, bs, ghosts) = (
        *t,
        blocks.to_vec(),
        if empty {
            map::ghost_blocks()
        } else {
            Vec::new()
        },
    );
    let canvas = canvas_with(move |size, _| {
        let ground = map::ground_shape(&tt, &cam, size);
        if ghosts.is_empty() {
            map::blocks_shape(ground, &tt, &bs, &cam, look)
        } else {
            map::ghosts_shape(ground, &tt, &ghosts, &cam)
        }
    })
    .key("map/canvas")
    .w_full()
    .h_full()
    .on_drag(|s: &mut State, d: &mut Drag, _tx: &mut Tx| match d.phase {
        Phase::Down => {
            s.home_view.grab = s.take_camera();
        }
        Phase::Move => {
            let g = s.home_view.grab;
            s.home_view.camera = g.panned([d.dx, d.dy]);
            s.home_view.fitted = false;
            s.home_view.glide = None;
        }
        Phase::Up => {
            if !d.cancelled() && d.dx.hypot(d.dy) < map::CLICK_SLOP {
                let blocks = s.map_blocks();
                let cam = s.camera(&blocks);
                if let Some(i) = map::hit(&blocks, &cam, [d.start_x, d.start_y]) {
                    s.select_block(i);
                }
            }
        }
    })
    .on_pointer_move_local(|s: &mut State, e: PointerEvent, _tx: &mut Tx| {
        let blocks = s.map_blocks();
        let cam = s.camera(&blocks);
        let h = map::hit(&blocks, &cam, [e.x, e.y]);
        if s.home_view.hover != h {
            s.home_view.hover = h;
        }
    })
    .on_hover_change(|s: &mut State, inside: bool, _tx: &mut Tx| {
        if !inside {
            s.home_view.hover = None;
        }
    })
    .on_wheel(|s: &mut State, e: WheelEvent, _tx: &mut Tx| {
        let cam = s.take_camera();
        s.home_view.camera = cam.panned([e.dx, e.dy]);
        true
    })
    .on_magnify(|s: &mut State, e: MagnifyEvent, _tx: &mut Tx| {
        let cam = s.take_camera();
        s.home_view.camera = map::zoom_about(cam, 1.0 + e.delta, [e.x, e.y]);
        true
    })
    .a11y_hidden();

    let mut stage = el()
        .key("map")
        .role("listbox")
        .label("Repositories")
        .w_full()
        .h_full()
        .fill(t.canvas)
        .focusable(true)
        .focus_ring(0.0, 0.0, Color::TRANSPARENT)
        .on_focus_change(|s: &mut State, on: bool, _tx: &mut Tx| s.home_view.focused = on)
        .on_key(map_key)
        .child(canvas)
        .child(vignette(t, v.section));

    let mut placed: Vec<[f32; 4]> = Vec::new();
    let markers: Vec<(usize, [f32; 2])> = blocks
        .iter()
        .map(|b| (b.index, map::faces(b, &cam).marker))
        .collect();
    let mut order: Vec<&Block> = blocks.iter().collect();
    order.sort_by_key(|b| {
        (
            selected != Some(b.index),
            v.hover != Some(b.index),
            b.missed() == 0,
            b.index,
        )
    });
    let mut plates = std::collections::HashMap::new();
    for b in order {
        let wanted =
            b.index < map::LABELLED || selected == Some(b.index) || v.hover == Some(b.index);
        if !wanted {
            continue;
        }
        let m = map::faces(b, &cam).marker;
        let w = (b.label.chars().count() as f32 * 7.0 + 14.0).min(220.0);
        let must = selected == Some(b.index) || v.hover == Some(b.index);
        let g = PLATE_GAP;
        let clashes = |r: [f32; 4]| {
            placed
                .iter()
                .any(|p| r[0] < p[2] + g && p[0] - g < r[2] && r[1] < p[3] + g && p[1] - g < r[3])
                || markers.iter().any(|&(i, m)| {
                    i != b.index
                        && r[0] < m[0] + MARKER_CLEAR
                        && m[0] - MARKER_CLEAR < r[2]
                        && r[1] < m[1] + MARKER_CLEAR
                        && m[1] - MARKER_CLEAR < r[3]
                })
        };
        let right = [m[0] + 12.0, m[1] - 10.0, m[0] + 12.0 + w, m[1] + 10.0];
        let left = [m[0] - 12.0 - w, m[1] - 10.0, m[0] - 12.0, m[1] + 10.0];
        let chosen = if !clashes(right) {
            Some(right)
        } else if !clashes(left) {
            Some(left)
        } else if must {
            Some(right)
        } else {
            None
        };
        if let Some(r) = chosen {
            placed.push(r);
            plates.insert(b.index, [r[0], r[1]]);
        }
    }
    for b in blocks {
        let f = map::faces(b, &cam);
        let on = selected == Some(b.index);
        let index = b.index;
        stage = stage.child(
            el().key(format!("map/option/{index}"))
                .role("option")
                .label(b.name())
                .a11y_selected(on)
                .size(1.0, 1.0)
                .absolute(f.marker[0], f.marker[1])
                .on_press(move |s: &mut State| s.select_block(index)),
        );
        if let Some(&at) = plates.get(&b.index) {
            stage = stage.child(plate(t, b, at, on, v.focused && on));
        }
    }
    if empty {
        stage = stage.child(empty_state(t, s));
    }
    stage
}

const PLATE_GAP: f32 = 4.0;
const MARKER_CLEAR: f32 = 10.0;

fn map_key(s: &mut State, ev: &KeyEvent, _tx: &mut Tx) -> bool {
    use map::Step;
    let to = match ev.key {
        Key::Left | Key::Up => Step::Prev,
        Key::Right | Key::Down => Step::Next,
        Key::Home => Step::First,
        Key::End => Step::Last,
        _ => return false,
    };
    if ev.mods.cmd || ev.mods.alt || ev.mods.ctrl {
        return false;
    }
    let blocks = s.map_blocks();
    let at = s.selected_index(&blocks);
    match map::step(blocks.len(), at, to) {
        Some(i) => {
            s.select_block(i);
            true
        }
        None => false,
    }
}

fn plate(t: &Tokens, b: &Block, at: [f32; 2], selected: bool, ring: bool) -> El {
    let index = b.index;
    row()
        .key(format!("map/label/{index}"))
        .absolute(at[0], at[1])
        .h(20.0)
        .px(6.0)
        .center_y()
        .fill(t.frame)
        .border(
            if ring { space::FOCUS_WEIGHT } else { 1.0 },
            if ring {
                t.text
            } else if selected {
                t.edge_strong
            } else {
                t.edge
            },
        )
        .hit()
        .on_press(move |s: &mut State| s.select_block(index))
        .child(
            text(b.label.clone())
                .font(ty::ROW)
                .color(t.text)
                .truncate()
                .max_w(220.0)
                .a11y_hidden(),
        )
        .a11y_hidden()
}

fn vignette(t: &Tokens, section: [f32; 2]) -> El {
    let edge = if t.dark {
        Color::BLACK.alpha(0.4)
    } else {
        t.frame
    };
    el().key("map/vignette")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .radial_gradient(
            [0.5, 0.5],
            [section[0] * 0.75, section[1] * 0.75],
            [
                (0.0, Color::TRANSPARENT),
                (0.55, Color::TRANSPARENT),
                (1.0, edge),
            ],
        )
        .a11y_hidden()
}

fn empty_state(t: &Tokens, s: &State) -> El {
    let clear = s.clear_area();
    let c = clear.centre();
    col()
        .key("home/empty")
        .absolute(c[0] - 150.0, c[1] + 92.0)
        .w(300.0)
        .gap(6.0)
        .items_center()
        .child(
            text("No repositories yet")
                .font(ty::LEAD)
                .color(t.text)
                .role("heading")
                .level(2),
        )
        .child(
            text("Blocks appear here as your agents work in a repository.")
                .font(ty::BODY)
                .color(t.muted),
        )
}

fn leader(
    t: &Tokens,
    b: &Block,
    cam: Camera,
    tween: &Tween<[f32; 2]>,
    index: usize,
    section: [f32; 2],
    collapsed: bool,
) -> El {
    let from = map::faces(b, &cam).marker;
    let to_x = space::MARGIN + map::left_width(section) + 6.0;
    let to_y = space::MARGIN + if collapsed { 40.0 } else { 16.0 + WIRE_H / 2.0 };
    let elbow = [to_x + 32.0, to_y];
    let ink = t.bright;
    canvas_with(move |_, _| {
        Shape::new().stroke_with(
            vec![from, elbow, [to_x, to_y]],
            false,
            1.0,
            rune::LineCap::Butt,
            ink,
        )
    })
    .key(format!("map/leader/{index}"))
    .absolute(0.0, 0.0)
    .w_full()
    .h_full()
    .live_trim(tween)
    .a11y_hidden()
}

fn zoom_buttons(t: &Tokens) -> El {
    let button = |key: &str, glyph: &str, name: &str, tip: &str, on: fn(&mut State)| {
        let face = if glyph.len() > 1 { ty::PILL } else { ty::LEAD };
        console::focusable(
            row()
                .key(key.to_owned())
                .role("button")
                .label(name.to_owned())
                .help(tip.to_owned())
                .hit()
                .size(map::ZOOM_BUTTON, map::ZOOM_BUTTON)
                .center()
                .fill(t.frame)
                .border(1.0, t.edge_strong)
                .hover_fill(t.raised)
                .press_fill(t.raised)
                .press_border(t.text)
                .child(
                    text(glyph.to_owned())
                        .font(face)
                        .color(t.text)
                        .a11y_hidden(),
                )
                .on_press(on),
            t,
        )
    };
    col()
        .key("map/zoom")
        .pin(
            None,
            None,
            Some(space::MARGIN),
            Some(space::MARGIN + map::STRIP + space::GAP),
        )
        .gap(8.0)
        .child(button("map/zoom-in", "+", "Zoom in", "Zoom in ⌘+", |s| {
            s.zoom_map(1)
        }))
        .child(button(
            "map/zoom-out",
            "\u{2212}",
            "Zoom out",
            "Zoom out ⌘−",
            |s| s.zoom_map(-1),
        ))
        .child(button("map/fit", "FIT", "Fit the map", "Fit ⌘0", |s| {
            s.fit_map()
        }))
}

const WIRE_H: f32 = 112.0;

struct Detail {
    wire: El,
    body: El,
}

impl Detail {
    fn card(self, t: &Tokens) -> El {
        console::floating_card(t)
            .key("home/detail")
            .w_full()
            .gap(10.0)
            .child(self.wire)
            .child(self.body)
    }
}

fn detail_card(t: &Tokens, b: &Block, d: &Overview) -> Detail {
    let _ = d;
    let (tt, h) = (*t, b.height);
    let wire = console::inset(t)
        .key("detail/wire")
        .w_full()
        .h(WIRE_H)
        .padding(0.0)
        .child(
            canvas_with(move |size, _| map::wireframe_shape(&tt, h, size))
                .w_full()
                .h_full()
                .a11y_hidden(),
        );
    let pill = if b.missed() == 0 {
        console::pill(t, "Covered", Some(t.ok))
    } else {
        console::pill(t, format!("Missed {}", b.missed()), Some(t.bad))
    };
    let title = row().w_full().gap(8.0).center_y().child(pill).child(
        text(b.label.clone())
            .font(ty::LEAD)
            .color(t.text)
            .truncate()
            .grow(1.0),
    );
    let (dot, gap) = dot_scale(b.sessions.to_string().len());
    let sessions = col()
        .key("detail/sessions")
        .role("group")
        .label(format!(
            "Sessions in {} days: {}, {} got their memory",
            crate::data::WINDOW_DAYS,
            b.sessions,
            b.covered
        ))
        .gap(6.0)
        .child(label(t, "Sessions"))
        .child(
            row()
                .gap(10.0)
                .center_y()
                .child(dotmatrix::dotmatrix(
                    t,
                    &b.sessions.to_string(),
                    dot,
                    gap,
                    t.bright,
                ))
                .child(console::tick_meter(
                    t,
                    Ticks::of(b.covered as f64, b.sessions as f64),
                )),
        );
    let line = |key: &str, name: &str, value: String, with_ring: bool| {
        let mut r = row()
            .w_full()
            .center_y()
            .child(label(t, name))
            .child(el().grow(1.0));
        if with_ring {
            r = r.child(ring(t.bad));
        }
        r.child(
            text(value.clone())
                .font(ty::READING)
                .color(t.text)
                .a11y_hidden(),
        )
        .key(key.to_owned())
        .role("group")
        .label(format!("{name}: {value}"))
    };
    let body = col()
        .w_full()
        .gap(10.0)
        .child(title)
        .child(sessions)
        .child(line(
            "detail/got",
            "Got their memory",
            format!("{} of {}", b.covered, b.sessions),
            false,
        ))
        .child(line(
            "detail/missed",
            "Missed",
            b.missed().to_string(),
            b.missed() > 0,
        ))
        .role("group")
        .label(format!("Repository: {}", b.name()));
    Detail { wire, body }
}

fn ring(colour: Color) -> El {
    canvas_with(move |[w, h], _| {
        let (c, half) = ([w / 2.0, h / 2.0], w.min(h) / 2.0 - 1.0);
        Shape::new().stroke_with(
            vec![
                [c[0] - half, c[1] - half],
                [c[0] + half, c[1] - half],
                [c[0] + half, c[1] + half],
                [c[0] - half, c[1] + half],
            ],
            true,
            1.5,
            rune::LineCap::Butt,
            colour,
        )
    })
    .size(10.0, 10.0)
    .a11y_hidden()
}

fn dot_scale(digits: usize) -> (f32, f32) {
    match digits {
        0..=3 => (4.0, 2.0),
        4 => (2.5, 1.5),
        _ => (2.0, 1.0),
    }
}

fn label(t: &Tokens, words: &str) -> El {
    text(words.to_uppercase()).font(ty::TITLE).color(t.muted)
}

struct Status {
    rows: El,
}

fn status_card(t: &Tokens, s: &State, d: &Overview) -> Status {
    let status = &d.status;
    let tone = match (status.headline, status.tone) {
        (Headline::Empty, _) | (_, None) => t.muted,
        (_, Some(tone)) => crate::ui::state::tone_color(t, tone),
    };
    let first = row()
        .gap(8.0)
        .center_y()
        .child(el().size(6.0, 6.0).radius(3.0).fill(tone).a11y_hidden())
        .child(
            text(status.first.to_uppercase())
                .font(ty::TITLE)
                .color(t.text)
                .a11y_hidden(),
        )
        .role("heading")
        .level(2)
        .label(status.first.clone());
    let mut rows = col().w_full().gap(8.0).child(first).child(
        text(status.second.clone())
            .font(ty::BODY)
            .color(t.text)
            .w_full()
            .wrap()
            .role("status")
            .label(status.second.clone()),
    );
    if let Some(fix) = &status.fix {
        rows = rows
            .child(
                text(fix.command.clone())
                    .font(ty::MONO)
                    .color(t.muted)
                    .w_full()
                    .wrap(),
            )
            .child(row().child(copy_button(t, s, "fix", fix, true)));
    }
    Status { rows }
}

fn coverage_panel(t: &Tokens, s: &State, d: &Overview, collapsed: bool) -> El {
    let lead = |dot: f32, gap: f32, words: &str| match d.percent {
        Some(p) => row()
            .key("home/lead")
            .role("group")
            .label(format!("{p}% of sessions got their memory"))
            .gap(12.0)
            .center_y()
            .child(dotmatrix::dotmatrix(
                t,
                &format!("{p}%"),
                dot,
                gap,
                t.bright,
            ))
            .child(
                text(words.to_owned())
                    .font(ty::TITLE)
                    .color(t.muted)
                    .a11y_hidden()
                    .grow(1.0)
                    .min_w(0.0)
                    .wrap(),
            ),
        None => row().key("home/lead").gap(12.0).center_y().child(
            text("Sessions show here as they start")
                .font(ty::LEAD)
                .color(t.text)
                .grow(1.0)
                .min_w(0.0)
                .wrap(),
        ),
    };
    let field = |height: f32| {
        col()
            .key("home/field")
            .w_full()
            .gap(8.0)
            .child(coverage::field(
                t,
                &d.days,
                Some(d.today),
                height,
                &d.field_name,
            ))
    };
    let mut details = col().w_full().gap(8.0);
    if !d.not_measured.is_empty() {
        details = details.child(
            text(format!("Not measured: {}", d.not_measured.join(", ")))
                .font(ty::ROW)
                .color(t.muted),
        );
    }
    let agents = format!("{} agent{}", d.agents_seen, plural(d.agents_seen));
    let repos = format!(
        "{} repositor{}",
        d.repositories_seen,
        if d.repositories_seen == 1 { "y" } else { "ies" }
    );
    details = details.child(console::panel_title(
        t,
        "Learning from",
        Some(&format!("{agents} · {repos}")),
        false,
    ));

    let at = |card: El| {
        card.pin(None, Some(space::MARGIN), Some(space::MARGIN), None)
            .w(map::COVERAGE_W)
    };
    if !collapsed {
        return at(console::floating_card(t)
            .key("home/coverage")
            .gap(12.0)
            .child(lead(4.0, 2.0, "OF SESSIONS GOT THEIR MEMORY"))
            .child(field(96.0))
            .child(details));
    }
    let open = s.home_view.coverage_open;
    let show = console::button(t, "home/coverage/show", if open { "Hide" } else { "Show" })
        .label(if open {
            "Hide the coverage field"
        } else {
            "Show the coverage field"
        })
        .h(24.0)
        .on_press(|s: &mut State| s.home_view.coverage_open = !s.home_view.coverage_open);
    let bar = console::floating_card(t)
        .key("home/coverage")
        .h(36.0)
        .py(0.0)
        .px(10.0)
        .center_y()
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(
                    lead(2.75, 0.75, "SESSIONS WITH MEMORY")
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(show),
        );
    let mut stack = col().gap(12.0).child(at_width(bar));
    if open {
        stack = stack.child(
            console::floating_card(t)
                .key("home/coverage/field")
                .w(map::COVERAGE_W)
                .gap(12.0)
                .child(field(96.0))
                .child(details),
        );
    }
    stack.pin(None, Some(space::MARGIN), Some(space::MARGIN), None)
}

fn at_width(card: El) -> El {
    card.w(map::COVERAGE_W)
}

const STAT: TextStyle = TextStyle {
    features: "'tnum' 1",
    ..TextStyle::new(22.0, 500.0).mono()
};

const CARD_H: f32 = 112.0;

fn tab_strip(t: &Tokens, s: &State, d: &Overview) -> El {
    let chosen = s.home_tab();
    let n = d.needs.len();
    let items: Vec<Item> = Tab::ALL
        .iter()
        .map(|tab| match tab {
            Tab::NeedsYou => {
                let words = if n > 0 {
                    format!("Needs you · {n}")
                } else {
                    "Needs you".to_owned()
                };
                Item::new(tab.key(), words).named(if n > 0 {
                    format!("Needs you, {n} waiting")
                } else {
                    "Needs you".to_owned()
                })
            }
            Tab::ThisWeek => Item::new(tab.key(), "This week"),
            Tab::StartBlock => Item::new(tab.key(), "Start block"),
            Tab::Hooks => Item::new(tab.key(), "Hooks"),
        })
        .collect();
    let tabs = console::tab_list(
        t,
        "home/tabs",
        "Home",
        &items,
        chosen.index(),
        TabStyle::Cut {
            height: 30.0,
            behind: t.canvas,
        },
        |s: &mut State, i: usize| s.home_view.tab = Some(Tab::ALL[i]),
    );
    let cards = match chosen {
        Tab::NeedsYou => needs_cards(t, s, d),
        Tab::ThisWeek => week_cards(t, s, d),
        Tab::StartBlock => start_block_cards(t, d),
        Tab::Hooks => match s.home_data().and_then(|h| h.settings()) {
            Some(st) => hooks_cards(t, s, &st.agents),
            None => Vec::new(),
        },
    };
    let strip = row()
        .key("home/cards")
        .role("list")
        .label(match chosen {
            Tab::NeedsYou => "Needs you",
            Tab::ThisWeek => "This week",
            Tab::StartBlock => "Start block",
            Tab::Hooks => "Hooks",
        })
        .w_full()
        .h(CARD_H)
        .gap(10.0)
        .scroll_x()
        .children(cards);
    col()
        .key("home/strip")
        .pin(
            Some(space::MARGIN),
            None,
            Some(space::MARGIN),
            Some(space::MARGIN),
        )
        .h(map::STRIP)
        .child(row().pl(14.0).child(tabs))
        .child(
            col()
                .w_full()
                .grow(1.0)
                .py(7.0)
                .px(14.0)
                .fill(t.frame)
                .border(1.0, t.edge)
                .child(strip),
        )
}

fn card(t: &Tokens, key: impl Into<String>, width: f32) -> El {
    console::inset(t)
        .key(key.into())
        .role("listitem")
        .w(width)
        .h(CARD_H)
        .gap(6.0)
}

fn needs_cards(t: &Tokens, s: &State, d: &Overview) -> Vec<El> {
    if d.needs.is_empty() {
        let bar = |w: f32| el().w(w).h(6.0).fill(t.tick_unlit);
        return vec![
            card(t, "needs-you/empty", 280.0)
                .child(bar(150.0))
                .child(bar(96.0))
                .child(el().grow(1.0))
                .child(text("Nothing needs you").font(ty::LEAD).color(t.text)),
        ];
    }
    d.needs.iter().map(|n| need_card(t, s, n)).collect()
}

fn need_card(t: &Tokens, s: &State, need: &Need) -> El {
    let key = format!("need/{}", need.key);
    let mut c = card(t, key.clone(), 280.0)
        .child(
            text(need.title.clone())
                .font(ty::BODY)
                .color(t.text)
                .w_full()
                .wrap(),
        )
        .child(el().grow(1.0));
    if let Some(fix) = &need.fix {
        c = c.child(row().child(copy_button(t, s, &format!("{key}/copy"), fix, false)));
    }
    c
}

fn week_cards(t: &Tokens, s: &State, d: &Overview) -> Vec<El> {
    let w = d.week;
    let count = |key: &str, name: &str, n: usize| {
        card(t, key.to_owned(), 120.0)
            .role("group")
            .label(format!("{name}: {n}"))
            .child(label(t, name).a11y_hidden())
            .child(el().grow(1.0))
            .child(text(n.to_string()).font(STAT).color(t.text).a11y_hidden())
    };
    let command = auto_keep_command(d.auto_keep);
    let switch = power::auto_keep(t, d.auto_keep).on_press(copier("auto-keep", command.clone()));
    let hint = if copied(s, "auto-keep") {
        text(format!("Copied: {command}"))
            .font(ty::MONO)
            .color(t.muted)
            .key("auto-keep/copied")
    } else {
        text("").font(ty::MONO)
    };
    vec![
        count("week/kept-by-cyber", "Kept by Cyber", w.kept_by_cyber),
        count("week/kept-by-you", "Kept by you", w.kept_by_you),
        count("week/dismissed", "Dismissed", w.dismissed),
        count("week/waiting", "Waiting", w.waiting),
        card(t, "week/repeats", 190.0)
            .role("group")
            .label("Repeats avoided: not measured yet")
            .child(label(t, "Repeats avoided").a11y_hidden())
            .child(el().grow(1.0))
            .child(console::tick_meter(t, Ticks::of(0.0, 1.0)))
            .child(
                text("Not measured yet")
                    .font(ty::BODY)
                    .color(t.muted)
                    .a11y_hidden(),
            ),
        card(t, "week/auto-keep", 230.0)
            .child(label(t, "Auto-keep"))
            .child(el().grow(1.0))
            .child(row().w_full().child(switch))
            .child(hint),
    ]
}

fn start_block_cards(t: &Tokens, d: &Overview) -> Vec<El> {
    let Some(b) = d.start_block else {
        return vec![
            card(t, "start-block/none", 300.0)
                .child(label(t, "Start block"))
                .child(el().grow(1.0))
                .child(
                    text(format!(
                        "No start block in {} days",
                        crate::data::WINDOW_DAYS
                    ))
                    .font(ty::BODY)
                    .color(t.muted),
                ),
        ];
    };
    vec![
        card(t, "start-block/size", 320.0)
            .role("group")
            .label(kb(b.bytes))
            .child(label(t, "Largest start block").a11y_hidden())
            .child(text(kb(b.bytes)).font(STAT).color(t.text).a11y_hidden())
            .child(el().grow(1.0))
            .child(
                row()
                    .gap(10.0)
                    .center_y()
                    .child(console::tick_meter(
                        t,
                        Ticks::of(b.bytes as f64, b.budget as f64),
                    ))
                    .child(
                        text(format!("of {}", kb(b.budget)))
                            .font(ty::READING)
                            .color(t.muted)
                            .a11y_hidden(),
                    ),
            ),
    ]
}

pub fn kb(bytes: usize) -> String {
    format!("{:.1} KB", bytes as f64 / 1024.0)
}

fn hooks_cards(t: &Tokens, s: &State, agents: &[AgentRow]) -> Vec<El> {
    if agents.is_empty() {
        return vec![
            card(t, "hook/none", 360.0)
                .child(text("No agent found").font(ty::LEAD).color(t.text))
                .child(
                    text(
                        "Cyber looks for Claude Code, Codex, Gemini CLI, Cursor, OpenCode and dsh \
                         in their usual folders.",
                    )
                    .font(ty::BODY)
                    .color(t.muted)
                    .w_full()
                    .wrap(),
                ),
        ];
    }
    agents
        .iter()
        .enumerate()
        .map(|(i, a)| hook_card(t, s, i, a))
        .collect()
}

fn hook_card(t: &Tokens, s: &State, i: usize, a: &AgentRow) -> El {
    let dot = match a.tone {
        Tone::Ok => t.ok,
        Tone::Warn => t.warn,
        Tone::Bad => t.bad,
    };
    let last = a
        .last
        .clone()
        .unwrap_or_else(|| "Nothing delivered yet".to_owned());
    let key = format!("hook/{i}");
    let mut r = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(console::pill(t, &a.state, Some(dot)));
    if let Some(fix) = &a.fix {
        r = r
            .child(el().grow(1.0))
            .child(copy_button(t, s, &format!("{key}/copy"), fix, false));
    }
    card(t, key, 300.0)
        .role("group")
        .label(format!("{}: {} · {last}", a.name, a.state))
        .child(text(a.name.clone()).font(ty::LEAD).color(t.text).truncate())
        .child(r)
        .child(text(last).font(ty::BODY).color(t.muted).truncate())
}

fn skeleton(t: &Tokens, s: &State) -> El {
    let show = s.skeleton;
    let section = s.home_view.section;
    let collapsed = map::collapsed(section);
    let kit = t.kit();
    let bar = |w: Option<f32>, h: f32| {
        let mut b = Skeleton::new().height(h).radius(space::CORNER);
        if let Some(w) = w {
            b = b.width(w);
        }
        b.build(&kit)
    };
    let fill = |frame: El, bars: Vec<El>| {
        if show { frame.children(bars) } else { frame }
    };
    let (tt, cam) = (*t, Camera::default());
    let ground = canvas_with(move |size, _| map::ground_shape(&tt, &cam, size))
        .w_full()
        .h_full()
        .a11y_hidden();
    let left_w = map::left_width(section);
    let mut left = col()
        .absolute(space::MARGIN, space::MARGIN)
        .w(left_w)
        .gap(space::GAP);
    left = left.child(fill(
        console::panel(t)
            .key("skeleton/detail")
            .w_full()
            .h(if collapsed { 260.0 } else { 232.0 }),
        vec![bar(None, WIRE_H), bar(Some(120.0), 14.0), bar(None, 36.0)],
    ));
    if !collapsed {
        left = left.child(fill(
            console::panel(t).key("skeleton/status").w_full(),
            vec![bar(Some(140.0), 12.0), bar(None, 28.0)],
        ));
    }
    let coverage = fill(
        console::panel(t)
            .key("skeleton/coverage")
            .pin(None, Some(space::MARGIN), Some(space::MARGIN), None)
            .w(map::COVERAGE_W)
            .h(if collapsed { 36.0 } else { 220.0 }),
        if collapsed {
            Vec::new()
        } else {
            vec![bar(Some(150.0), 28.0), bar(None, 96.0)]
        },
    );
    let strip = fill(
        console::panel(t)
            .key("skeleton/strip")
            .pin(
                Some(space::MARGIN),
                None,
                Some(space::MARGIN),
                Some(space::MARGIN),
            )
            .h(map::STRIP),
        vec![bar(Some(300.0), 24.0), bar(None, 80.0)],
    );
    el().key("home/loading")
        .w_full()
        .h_full()
        .fill(t.canvas)
        .on_layout(|s: &mut State, r: [f32; 4]| {
            if (s.home_view.section[0] - r[2]).abs() > 0.01
                || (s.home_view.section[1] - r[3]).abs() > 0.01
            {
                s.home_view.section = [r[2], r[3]];
            }
        })
        .child(ground)
        .child(left)
        .child(coverage)
        .child(strip)
}
