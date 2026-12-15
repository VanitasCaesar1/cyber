use std::cell::{Cell, RefCell};
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::time::Duration;

use rune::{
    Curve, Drag, Easing, El, Key, KeyEvent, MagnifyEvent, Phase, PointerEvent, ScrollSpec, Shape,
    Tween, Tx, WheelEvent, canvas_with, canvas_with_live, col, el, row, text,
};
use rune_kit::Skeleton;

use crate::State;
use crate::activity::{Counts, Filter, Who};
use crate::data::{Headline, MissRow, Need, NeedAction, Overview, Repository, RuleRow, Tone};
use crate::settings::AgentRow;
use crate::tokens::{Tokens, motion, space};
use crate::ui::button::{Button, Dismiss, Tier};
use crate::ui::console::{self, Item, Meter, TabStyle};
use crate::ui::coverage;
use crate::ui::error::{Action, ActionKind};
use crate::ui::map::{self, Block, Camera, Look, Rect};
use crate::ui::{icons, ty};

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
    Workspaces,
}

impl Tab {
    pub const ALL: [Tab; 5] = [
        Tab::NeedsYou,
        Tab::ThisWeek,
        Tab::StartBlock,
        Tab::Hooks,
        Tab::Workspaces,
    ];

    pub fn shown(d: &Overview) -> Vec<Tab> {
        Tab::ALL
            .into_iter()
            .filter(|t| *t != Tab::Workspaces || (d.set_up && d.workspaces.len() != 1))
            .collect()
    }

    fn key(self) -> &'static str {
        match self {
            Tab::NeedsYou => "home/tab/needs-you",
            Tab::ThisWeek => "home/tab/this-week",
            Tab::StartBlock => "home/tab/start-block",
            Tab::Hooks => "home/tab/hooks",
            Tab::Workspaces => "home/tab/workspaces",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Glide {
    pub from: Camera,
    pub to: Camera,
    pub start: Option<f64>,
    pub fitted_after: bool,
}

#[derive(Clone)]
pub struct MapLive {
    pub cam: std::sync::Arc<std::sync::Mutex<Camera>>,
    pub rev: rune::LiveRev,
    pub shift: rune::Live<[f32; 2]>,
    pub labels: rune::Live<f32>,
    pub steady: rune::Live<f32>,
}

impl Default for MapLive {
    fn default() -> MapLive {
        MapLive {
            cam: std::sync::Arc::new(std::sync::Mutex::new(Camera::default())),
            rev: rune::LiveRev::new(),
            shift: rune::Live::new([0.0, 0.0]),
            labels: rune::Live::new(1.0),
            steady: rune::Live::new(1.0),
        }
    }
}

impl MapLive {
    pub fn get(&self) -> Camera {
        *self.cam.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn put(&self, cam: Camera) -> bool {
        let mut held = self.cam.lock().unwrap_or_else(|e| e.into_inner());
        if *held == cam {
            return false;
        }
        *held = cam;
        drop(held);
        self.rev.bump();
        true
    }
}

pub struct Moving {
    pub last: f64,
    pub glide: Option<Glide>,
}

pub const SETTLE_SECS: f64 = 0.12;

pub struct HomeView {
    pub tab: Option<Tab>,
    pub placement: map::Placement,
    pub selected: Option<map::Id>,
    pub fitted: bool,
    pub camera: Camera,
    pub grab: Camera,
    pub live: MapLive,
    pub moving: Option<Moving>,
    pub hover: Option<usize>,
    pub focused: bool,
    pub section: [f32; 2],
    pub origin_y: f32,
    pub detail_y: Option<f32>,
    pub coverage_bottom: Option<f32>,
    pub coverage_open: bool,
    pub details_open: bool,
    pub leader: Option<Tween<[f32; 2]>>,
    pub reduce_motion: Cell<bool>,
    pub blocks: RefCell<Option<(u64, Rc<[Block]>)>>,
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
            live: MapLive::default(),
            moving: None,
            hover: None,
            focused: false,
            section: [
                space::WINDOW.0 - crate::sidebar::WIDTH,
                space::WINDOW.1 - crate::shell::TOP_BAR,
            ],
            origin_y: 0.0,
            detail_y: None,
            coverage_bottom: None,
            coverage_open: false,
            details_open: false,
            leader: None,
            reduce_motion: Cell::new(false),
            blocks: RefCell::new(None),
        }
    }
}

fn blocks_print(placement: &map::Placement, repos: &[Repository]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for slot in placement.slots() {
        slot.hash(&mut h);
    }
    for r in repos {
        r.name.hash(&mut h);
        r.key.hash(&mut h);
        r.label.hash(&mut h);
        r.sessions.hash(&mut h);
        r.covered.hash(&mut h);
    }
    h.finish()
}

impl HomeView {
    pub fn gliding(&self) -> bool {
        self.moving.as_ref().is_some_and(|m| m.glide.is_some())
    }
}

impl State {
    pub fn map_blocks(&self) -> Rc<[Block]> {
        self.map_blocks_versioned().1
    }

    pub fn map_blocks_versioned(&self) -> (u64, Rc<[Block]>) {
        let Some(d) = self.overview() else {
            return (0, Rc::from(Vec::new()));
        };
        let print = blocks_print(&self.home_view.placement, &d.repositories);
        if let Some((p, b)) = self.home_view.blocks.borrow().as_ref()
            && *p == print
        {
            return (print, b.clone());
        }
        let placement = self.home_view.placement.reconciled(&d.repositories);
        let blocks: Rc<[Block]> = Rc::from(map::blocks(&placement, &d.repositories));
        *self.home_view.blocks.borrow_mut() = Some((print, blocks.clone()));
        (print, blocks)
    }

    pub fn selected_index(&self, blocks: &[Block]) -> Option<usize> {
        self.home_view
            .selected
            .as_ref()
            .and_then(|id| blocks.iter().position(|b| b.id == *id))
    }

    pub fn map_is_empty(&self) -> bool {
        self.overview().is_some_and(|d| d.repositories.is_empty())
    }

    pub fn deselect_block(&mut self) {
        self.home_view.selected = None;
        self.home_view.leader = None;
    }

    pub fn next_step_in_top_bar(&self) -> Option<Action> {
        let o = self.overview()?;
        if o.status.action.is_some() || self.map_is_empty() {
            return None;
        }
        o.next_step.clone().map(|a| self.live(a))
    }

    pub fn next_step_in_empty_state(&self) -> Option<Action> {
        let o = self.overview()?;
        if o.status.action.is_some() {
            return None;
        }
        o.next_step.clone().map(|a| self.live(a))
    }

    pub fn live(&self, a: Action) -> Action {
        let runs = matches!(a.kind, ActionKind::RunNow | ActionKind::RunAgain);
        let busy = runs && self.runner.is_running(crate::run::Job::Dream);
        a.running(busy)
    }

    pub fn clear_area(&self) -> Rect {
        map::clear_area(self.home_view.section)
    }

    pub fn camera(&self, blocks: &[Block]) -> Camera {
        let v = &self.home_view;
        if v.fitted {
            return self.fit_camera(blocks);
        }
        v.camera
    }

    pub fn live_camera(&self, blocks: &[Block]) -> Camera {
        match self.home_view.moving {
            Some(_) => self.home_view.live.get(),
            None => self.camera(blocks),
        }
    }

    fn fit_camera(&self, blocks: &[Block]) -> Camera {
        map::fit_section(blocks, self.home_view.section)
    }

    fn show_live(&mut self, cam: Camera) {
        let blocks = self.map_blocks();
        let base = self.camera(&blocks);
        let live = &self.home_view.live;
        live.put(cam);
        live.steady.snap(0.0);
        if (cam.zoom - base.zoom).abs() <= f32::EPSILON * base.zoom.max(1.0) {
            live.shift
                .snap([cam.pan[0] - base.pan[0], cam.pan[1] - base.pan[1]]);
            live.labels.set(1.0);
        } else {
            live.labels.set(0.0);
        }
    }

    fn settle(&mut self, cam: Camera, fitted: bool) {
        let v = &mut self.home_view;
        v.camera = cam;
        v.fitted = fitted;
        v.moving = None;
        v.live.shift.snap([0.0, 0.0]);
        v.live.labels.set(1.0);
        v.live.steady.set(1.0);
        let blocks = self.map_blocks();
        let now = self.camera(&blocks);
        self.home_view.live.put(now);
    }

    pub fn nudge_camera(&mut self, cam: Camera, tx: &mut Tx) {
        let clock = self.clock;
        match self.home_view.moving.as_mut() {
            Some(m) => {
                m.last = clock;
                m.glide = None;
            }
            None => {
                self.home_view.moving = Some(Moving {
                    last: clock,
                    glide: None,
                });
            }
        }
        self.show_live(cam);
        tx.live_only();
        tx.wake_after_key(crate::WAKE_MAP, Duration::from_secs_f64(SETTLE_SECS));
    }

    fn move_camera(&mut self, to: Camera, fitted_after: bool) {
        let blocks = self.map_blocks();
        let from = self.live_camera(&blocks);
        if self.home_view.reduce_motion.get() || from == to {
            self.settle(to, fitted_after);
            return;
        }
        self.home_view.moving = Some(Moving {
            last: self.clock,
            glide: Some(Glide {
                from,
                to,
                start: None,
                fitted_after,
            }),
        });
        self.show_live(from);
    }

    pub fn fit_map(&mut self) {
        let blocks = self.map_blocks();
        let to = self.fit_camera(&blocks);
        self.move_camera(to, true);
    }

    pub fn zoom_map(&mut self, dir: i32) {
        let blocks = self.map_blocks();
        let cam = self.live_camera(&blocks);
        let to = map::zoom_step(cam, dir, self.clear_area());
        self.move_camera(to, false);
    }

    pub fn select_block(&mut self, index: usize) {
        let blocks = self.map_blocks();
        let Some(b) = blocks.get(index) else {
            return;
        };
        self.set_selected(&b.id);
        let cam = self.live_camera(&blocks);
        let to = map::into_view(cam, map::marker_point(b), self.clear_area(), 16.0);
        if to != cam {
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
            self.deselect_block();
        }
        if let Some(h) = self.home_view.hover
            && h >= blocks.len()
        {
            self.home_view.hover = None;
        }
    }

    pub fn advance_map(&mut self, now: f64, tx: &mut Tx) -> bool {
        let Some(m) = self.home_view.moving.as_mut() else {
            return false;
        };
        if let Some(g) = m.glide.as_mut() {
            let start = *g.start.get_or_insert(now);
            let t = (now - start) / map::GLIDE_SECS;
            let (from, to, fitted) = (g.from, g.to, g.fitted_after);
            if t < 1.0 {
                self.show_live(map::glide(from, to, t));
                tx.wake_after(Duration::ZERO);
                return false;
            }
            self.settle(to, fitted);
            return true;
        }
        let idle = now - m.last;
        if idle < SETTLE_SECS {
            tx.wake_after_key(crate::WAKE_MAP, Duration::from_secs_f64(SETTLE_SECS - idle));
            return false;
        }
        let cam = self.home_view.live.get();
        self.settle(cam, false);
        true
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
            Tab::NeedsYou => d.needs().first().map(|n| format!("need/{}/act", n.key)),
            Tab::Hooks => self
                .home_data()
                .and_then(|h| h.settings())
                .and_then(|st| st.agents.iter().position(|a| a.fix.is_some()))
                .map(|i| format!("hook/{i}/act")),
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
        if matches!(ev.key, Key::Escape) {
            if self.home_view.coverage_open {
                self.home_view.coverage_open = false;
                return true;
            }
            if self.home_view.selected.is_some() {
                self.deselect_block();
                return true;
            }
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

fn keep_section(s: &mut State, r: [f32; 4], tx: &mut Tx) {
    let was = s.home_view.section;
    let moved = (s.home_view.origin_y - r[1]).abs() > 0.01;
    s.home_view.origin_y = r[1];
    if moved || (was[0] - r[2]).abs() > 0.01 || (was[1] - r[3]).abs() > 0.01 {
        s.home_view.section = [r[2], r[3]];
    } else {
        tx.live_only();
    }
}

fn keep_detail(s: &mut State, r: [f32; 4], tx: &mut Tx) {
    let top = r[1] - s.home_view.origin_y;
    if s.home_view.detail_y.is_some_and(|y| (y - top).abs() <= 0.5) {
        tx.live_only();
    } else {
        s.home_view.detail_y = Some(top);
    }
}

fn keep_coverage(s: &mut State, r: [f32; 4], tx: &mut Tx) {
    let bottom = r[1] + r[3] - s.home_view.origin_y;
    if s.home_view
        .coverage_bottom
        .is_some_and(|b| (b - bottom).abs() <= 0.5)
    {
        tx.live_only();
    } else {
        s.home_view.coverage_bottom = Some(bottom);
    }
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

const RING_SIZE: f32 = 10.0;
const SHOWN_HERE: usize = 3;
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const CHIP_TIP: &str =
    "Set with cyber config add chip_defaults. CYBER_CHIP in a session overrides it.";

fn shadowed(t: &Tokens) -> El {
    console::floating_card(t)
}

fn when(at: time::OffsetDateTime) -> String {
    let local = at.to_offset(cyber_core::usage::local_offset_at(at));
    format!(
        "{} {}, {:02}:{:02}",
        MONTHS[usize::from(u8::from(local.month())) - 1],
        local.day(),
        local.hour(),
        local.minute()
    )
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
        .on_layout_tx(keep_section)
        .child(stage(t, s, &blocks, cam, selected, empty));

    let left_w = map::left_width(section);
    let room = section[1] - space::PAGE - map::STRIP - space::PAGE - space::L;
    let status = (d.status.headline != Headline::Empty).then(|| status_card(t, s, d));
    let panel = selected.map(|i| repository_panel(t, s, &blocks[i], d));
    let panel_body = |(fixed, rest): (El, El)| {
        col()
            .w_full()
            .gap(space::M)
            .shrink()
            .min_h(0.0)
            .child(fixed)
            .child(
                col()
                    .key("home/detail/scroll")
                    .mx(-space::RING_ROOM)
                    .px(space::RING_ROOM)
                    .shrink()
                    .min_h(0.0)
                    .scroll(ScrollSpec::default())
                    .scroll_edge_fade(space::SCROLL_FADE)
                    .child(rest),
            )
    };
    let left = if collapsed && status.is_none() && panel.is_none() {
        el().key("home/left")
    } else if collapsed {
        let mut rows = col().w_full().gap(space::M).shrink().min_h(0.0);
        if let Some(status) = status {
            rows = rows.child(status);
        }
        let selected_panel = panel.is_some();
        if let Some(panel) = panel {
            rows = rows
                .child(el().w_full().h(space::HAIRLINE).fill(t.edge).a11y_hidden())
                .child(panel_body(panel));
        }
        let card = if selected_panel {
            console::floating_card(t)
        } else {
            shadowed(t)
        };
        col()
            .key("home/left")
            .absolute(space::PAGE, space::PAGE)
            .w(left_w)
            .max_h(room)
            .child(
                card.key("home/left/card")
                    .w_full()
                    .shrink()
                    .min_h(0.0)
                    .child(rows),
            )
    } else {
        let mut c = col()
            .key("home/left")
            .absolute(space::PAGE, space::PAGE)
            .w(left_w)
            .max_h(room)
            .gap(space::L);
        if let Some(status) = status {
            c = c.child(shadowed(t).key("home/status").w_full().child(status));
        }
        if let Some(panel) = panel {
            c = c.child(
                console::floating_card(t)
                    .key("home/detail")
                    .w_full()
                    .shrink()
                    .min_h(0.0)
                    .on_layout_tx(keep_detail)
                    .child(panel_body(panel)),
            );
        }
        c
    };
    root = root.child(left);

    if let (Some(i), Some(tween)) = (selected, v.leader.as_ref()) {
        root = root.child(leader(t, &blocks[i], cam, tween, i, v));
    }

    root.child(coverage_stack(t, s, d, collapsed, !s.map_is_empty()))
        .children((!empty).then(|| zoom_buttons(t)))
        .child(tab_strip(t, s, d))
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
    let tt = *t;
    let bs = s.map_blocks();
    let live = v.live.clone();
    if v.moving.is_none() {
        live.put(cam);
    }
    live.rev.bump();
    let drawn = live.clone();
    let canvas = canvas_with_live(&live.rev, move |size, _, _| {
        let cam = drawn.get();
        let ground = map::ground_shape(&tt, &cam, size);
        map::blocks_shape(ground, &tt, &bs, &cam, look)
    })
    .key("map/canvas")
    .w_full()
    .h_full()
    .on_drag(|s: &mut State, d: &mut Drag, tx: &mut Tx| match d.phase {
        Phase::Down => {
            let blocks = s.map_blocks();
            s.home_view.grab = s.live_camera(&blocks);
            tx.live_only();
        }
        Phase::Move => {
            let cam = s.home_view.grab.panned([d.dx, d.dy]);
            s.nudge_camera(cam, tx);
        }
        Phase::Up => {
            if !d.cancelled() && d.dx.hypot(d.dy) < map::CLICK_SLOP {
                let blocks = s.map_blocks();
                let cam = s.live_camera(&blocks);
                match map::hit(&blocks, &cam, [d.start_x, d.start_y]) {
                    Some(i) => s.select_block(i),
                    None => s.deselect_block(),
                }
            } else {
                tx.live_only();
            }
        }
    })
    .on_pointer_move_local(|s: &mut State, e: PointerEvent, tx: &mut Tx| {
        if s.home_view.moving.is_some() {
            tx.live_only();
            return;
        }
        let blocks = s.map_blocks();
        let cam = s.camera(&blocks);
        let h = map::hit(&blocks, &cam, [e.x, e.y]);
        if s.home_view.hover == h {
            tx.live_only();
        } else {
            s.home_view.hover = h;
        }
    })
    .on_hover_change(|s: &mut State, inside: bool, tx: &mut Tx| {
        if inside || s.home_view.hover.is_none() {
            tx.live_only();
        } else {
            s.home_view.hover = None;
        }
    })
    .on_wheel(|s: &mut State, e: WheelEvent, tx: &mut Tx| {
        let blocks = s.map_blocks();
        let cam = s.live_camera(&blocks);
        let to = match map::wheel_zoom(e.dy, e.mods.cmd, e.precise) {
            Some(factor) => map::zoom_about(cam, factor, [e.x, e.y]),
            None => cam.panned([e.dx, e.dy]),
        };
        s.nudge_camera(to, tx);
        true
    })
    .on_magnify(|s: &mut State, e: MagnifyEvent, tx: &mut Tx| {
        let blocks = s.map_blocks();
        let cam = s.live_camera(&blocks);
        s.nudge_camera(map::zoom_about(cam, 1.0 + e.delta, [e.x, e.y]), tx);
        true
    })
    .a11y_hidden();

    let mut stage = map::without_focus_ring(
        el().key("map")
            .role("listbox")
            .label("Repositories")
            .w_full()
            .h_full()
            .fill(t.canvas)
            .focusable(true),
    )
    .on_focus_change(|s: &mut State, on: bool, _tx: &mut Tx| s.home_view.focused = on)
    .on_key(map_key)
    .child(canvas)
    .child(map::vignette(t, v.section));

    let (print, _) = s.map_blocks_versioned();
    let version = (
        print,
        cam.pan.map(f32::to_bits),
        cam.zoom.to_bits(),
        selected,
        v.hover,
        v.focused,
        v.section.map(f32::to_bits),
        v.coverage_bottom.map(f32::to_bits),
        t.dark,
    );
    let layer = rune::memo("map/label-layer", version, || {
        label_layer(t, v, blocks, cam, selected)
    });
    stage = stage.child(layer);
    if empty {
        stage = stage.child(empty_state(t, s));
    }
    stage
}

fn label_layer(
    t: &Tokens,
    v: &HomeView,
    blocks: &[Block],
    cam: Camera,
    selected: Option<usize>,
) -> El {
    let mut placed: Vec<[f32; 4]> = map::taken(v.section, map::collapsed(v.section));
    if let (Some(bottom), Some(corner)) = (v.coverage_bottom, placed.get_mut(1)) {
        corner[3] = bottom;
    }
    let markers: Vec<(usize, [f32; 2])> = blocks
        .iter()
        .map(|b| (b.index, map::faces(b, &cam).marker))
        .collect();
    let mut order: Vec<&Block> = blocks.iter().collect();
    order.sort_by_key(|b| (selected != Some(b.index), v.hover != Some(b.index), b.index));
    let mut plates = std::collections::HashMap::new();
    for b in order {
        let wanted =
            b.index < map::LABELLED || selected == Some(b.index) || v.hover == Some(b.index);
        if !wanted {
            continue;
        }
        let m = map::faces(b, &cam).marker;
        let must = selected == Some(b.index) || v.hover == Some(b.index);
        if !must && map::hit(blocks, &cam, m) != Some(b.index) {
            continue;
        }
        let hovered = v.hover == Some(b.index);
        let chars = b.label.chars().count().max(if hovered {
            hover_line(b).chars().count()
        } else {
            0
        });
        let w = (chars as f32 * PLATE_CHAR + PLATE_PAD).min(PLATE_MAX);
        let ph = if hovered { PLATE_HOVER_H } else { PLATE_H };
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
        let top = m[1] - PLATE_H / 2.0;
        let right = [m[0] + PLATE_OFFSET, top, m[0] + PLATE_OFFSET + w, top + ph];
        let left = [m[0] - PLATE_OFFSET - w, top, m[0] - PLATE_OFFSET, top + ph];
        let above = [
            m[0] - w / 2.0,
            m[1] - PLATE_OFFSET - ph,
            m[0] + w / 2.0,
            m[1] - PLATE_OFFSET,
        ];
        let below = [
            m[0] - w / 2.0,
            m[1] + PLATE_OFFSET,
            m[0] + w / 2.0,
            m[1] + PLATE_OFFSET + ph,
        ];
        let below_right = [right[0], below[1], right[2], below[3]];
        let below_left = [left[0], below[1], left[2], below[3]];
        let above_right = [right[0], above[1], right[2], above[3]];
        let above_left = [left[0], above[1], left[2], above[3]];
        let chosen = [
            right,
            left,
            above,
            below,
            below_right,
            below_left,
            above_right,
            above_left,
        ]
        .into_iter()
        .find(|r| !clashes(*r))
        .or(must.then_some(right));
        if let Some(r) = chosen {
            placed.push(r);
            plates.insert(b.index, [r[0], r[1]]);
        }
    }
    let mut layer = el()
        .key("map/labels")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .live_offset(&v.live.shift)
        .live_opacity(v.live.labels.smooth(LABEL_FADE));
    for b in blocks {
        let f = map::faces(b, &cam);
        let on = selected == Some(b.index);
        let index = b.index;
        layer = layer.child(
            el().key(format!("map/option/{index}"))
                .role("option")
                .label(b.name())
                .a11y_selected(on)
                .size(1.0, 1.0)
                .absolute(f.marker[0], f.marker[1])
                .on_press(move |s: &mut State| s.select_block(index)),
        );
        if let Some(&at) = plates.get(&b.index) {
            layer = layer.child(plate(
                t,
                b,
                at,
                on,
                v.focused && on,
                v.hover == Some(b.index),
            ));
        }
    }
    layer
}

const LABEL_FADE: rune::Spring = rune::Spring::smooth(0.14, 0.0);

const PLATE_GAP: f32 = 4.0;
const MARKER_CLEAR: f32 = 10.0;
const PLATE_H: f32 = 20.0;
const PLATE_HOVER_H: f32 = 38.0;
const PLATE_CHAR: f32 = 7.0;
const PLATE_PAD: f32 = 14.0;
const PLATE_MAX: f32 = 240.0;
const PLATE_OFFSET: f32 = 12.0;
const PLATE_PX: f32 = 6.0;
const PLATE_RADIUS: f32 = space::CORNER;

fn hover_line(b: &Block) -> String {
    format!("{} sessions · {} got their memory", b.sessions, b.covered)
}

fn map_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    use map::Step;
    if matches!(ev.key, Key::Enter) {
        let blocks = s.map_blocks();
        if let Some(i) = s
            .home_view
            .selected
            .as_ref()
            .and_then(|id| blocks.iter().position(|b| b.id == *id))
        {
            let _ = i;
            tx.focus_when_shown("home/detail".to_owned(), true);
            return true;
        }
        return false;
    }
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

fn plate(t: &Tokens, b: &Block, at: [f32; 2], selected: bool, ring: bool, hovered: bool) -> El {
    let index = b.index;
    let mut words = col().gap(space::XS).child(
        text(b.label.clone())
            .font(ty::ROW)
            .color(t.text)
            .truncate()
            .max_w(PLATE_MAX)
            .a11y_hidden(),
    );
    if hovered {
        words = words.child(
            text(hover_line(b))
                .font(ty::ROW)
                .color(t.muted)
                .truncate()
                .max_w(PLATE_MAX)
                .a11y_hidden(),
        );
    }
    console::lift(t, row())
        .key(format!("map/label/{index}"))
        .absolute(at[0], at[1])
        .min_h(PLATE_H)
        .px(PLATE_PX)
        .center_y()
        .radius(PLATE_RADIUS)
        .continuous_corners()
        .fill(t.button)
        .border(
            if ring {
                space::FOCUS_WEIGHT
            } else {
                space::HAIRLINE
            },
            if ring {
                t.text
            } else if selected {
                t.edge_strong
            } else {
                t.ring
            },
        )
        .hit()
        .on_press(move |s: &mut State| s.select_block(index))
        .child(words)
        .a11y_hidden()
}

fn empty_state(t: &Tokens, s: &State) -> El {
    let clear = s.clear_area();
    let c = clear.centre();
    let action = s
        .next_step_in_empty_state()
        .map(|a| crate::ui::error::primary_action_button(t, "home/empty/primary", &a));
    el().key("home/empty")
        .absolute(c[0] - EMPTY_W / 2.0 - EMPTY_SHIFT, c[1] - EMPTY_UP)
        .w(EMPTY_W)
        .child(match s.overview().map_or(0, |d| d.other_folders) {
            0 => crate::ui::state::block(
                t,
                "home/map",
                crate::ui::state::EmptyKind::FirstUse,
                Some(crate::ui::state::Preview::Blocks),
                "Your repositories appear here",
                Some("Each block is a repository your agents work in."),
                action,
                crate::ui::state::BlockSize::Full,
            ),
            n => crate::ui::state::block(
                t,
                "home/map",
                crate::ui::state::EmptyKind::NotHereYet,
                Some(crate::ui::state::Preview::Blocks),
                "Sessions ran outside repositories",
                Some(&format!(
                    "{n} session{} ran in folders without git; a repository your agent works in shows up here as a block.",
                    plural(n)
                )),
                action,
                crate::ui::state::BlockSize::Full,
            ),
        })
}

const EMPTY_W: f32 = 340.0;
const EMPTY_UP: f32 = 120.0;
const EMPTY_SHIFT: f32 = 90.0;

fn leader(
    t: &Tokens,
    b: &Block,
    cam: Camera,
    tween: &Tween<[f32; 2]>,
    index: usize,
    v: &HomeView,
) -> El {
    let (section, detail_y, steady) = (v.section, v.detail_y, &v.live.steady);
    let collapsed = map::collapsed(section);
    let from = map::faces(b, &cam).marker;
    let to_x = space::PAGE + map::left_width(section) + LEADER_OUT;
    let to_y = if collapsed {
        space::PAGE + LEADER_COLLAPSED_Y
    } else {
        detail_y.unwrap_or(space::PAGE) + LEADER_FULL_Y
    };
    let elbow = [to_x + LEADER_ELBOW, to_y];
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
    .live_opacity(steady)
    .a11y_hidden()
}

const LEADER_OUT: f32 = 0.0;
const LEADER_ELBOW: f32 = 32.0;
const LEADER_COLLAPSED_Y: f32 = 40.0;
const LEADER_FULL_Y: f32 = 28.0;

fn zoom_buttons(t: &Tokens) -> El {
    let button = |key: &str, glyph: icons::Icon, name: &str, tip: &str, on: fn(&mut State)| {
        console::quick(console::focusable(
            console::lift(t, row())
                .key(key.to_owned())
                .role("button")
                .label(name.to_owned())
                .help(tip.to_owned())
                .hit()
                .size(map::ZOOM_BUTTON, map::ZOOM_BUTTON)
                .radius(space::CORNER)
                .continuous_corners()
                .center()
                .fill(t.button)
                .border(space::HAIRLINE, t.ring)
                .hover_fill(t.button_hover)
                .press_fill(t.button_press)
                .child(icons::icon(glyph, t.text, space::ZOOM_GLYPH))
                .on_press(on),
            t,
        ))
    };
    col()
        .key("map/zoom")
        .pin(
            None,
            None,
            Some(space::PAGE),
            Some(space::PAGE + map::STRIP + space::L),
        )
        .gap(space::S)
        .child(button(
            "map/zoom-in",
            icons::Icon::Plus,
            "Zoom map in",
            "Zoom the map in, or ⌘ and scroll",
            |s| s.zoom_map(1),
        ))
        .child(button(
            "map/zoom-out",
            icons::Icon::Minus,
            "Zoom map out",
            "Zoom the map out, or ⌘ and scroll",
            |s| s.zoom_map(-1),
        ))
        .child(button(
            "map/fit",
            icons::Icon::Fit,
            "Fit the map",
            "Fit the map",
            |s| s.fit_map(),
        ))
}

fn label(t: &Tokens, words: &str) -> El {
    text(words.to_owned()).font(ty::CAPTION).color(t.muted)
}

fn rule_line(t: &Tokens, words: &str) -> El {
    text(words.to_owned())
        .font(ty::BODY)
        .color(t.muted)
        .w_full()
        .wrap()
}

fn repository_panel(t: &Tokens, s: &State, b: &Block, d: &Overview) -> (El, El) {
    let repo = d.repositories.iter().find(|r| map::Id::of(r) == b.id);
    let key = b.id.key.clone().unwrap_or_default();
    let waiting = d.rules.waiting_in(&key);
    let kept = d.rules.kept_in(&key);

    let mut head = col().w_full().gap(space::XS).child(
        text(b.label.clone())
            .font(ty::HEADING)
            .color(t.text)
            .truncate()
            .role("heading")
            .level(2)
            .help(repo.map_or_else(|| b.label.clone(), |r| r.detail.clone())),
    );
    if let Some(r) = repo {
        head = head.child(
            text(r.detail.clone())
                .font(ty::MONO)
                .color(t.muted)
                .truncate()
                .w_full(),
        );
        if let Some(folder) = r.folder.clone() {
            head = head.child(
                row().w_full().child(
                    Button::new(t, "detail/finder", "Open in Finder", Tier::Quiet)
                        .compact()
                        .flush()
                        .build()
                        .on_press(move |_: &mut State, tx: &mut Tx| {
                            let _ = tx.open_path(folder.clone());
                        }),
                ),
            );
        }
    }

    let kit = t.kit();
    let reduced = s.home_view.reduce_motion.get();
    let stat = |key: &str, n: usize, unit: &str, name: &str| {
        col()
            .key(key.to_owned())
            .role("group")
            .label(format!("{name}: {n}"))
            .gap(space::XS)
            .child(console::rolling(
                &kit,
                format!("{key}/n"),
                n.to_string(),
                ty::STAT,
                t.text,
                reduced,
            ))
            .child(
                text(unit.to_owned())
                    .font(ty::CAPTION)
                    .color(t.muted)
                    .a11y_hidden(),
            )
    };
    let mut numbers = col().w_full().gap(space::S).child(
        row()
            .w_full()
            .gap(space::L)
            .child(stat("detail/sessions", b.sessions, "Sessions", "Sessions"))
            .child(stat(
                "detail/got",
                b.covered,
                "Got memory",
                "Got their memory",
            ))
            .child(stat("detail/kept", kept.len(), "Kept", "Rules kept")),
    );
    if b.missed() > 0 {
        numbers = numbers.child(
            row()
                .key("detail/missed")
                .role("group")
                .label(format!("Missed: {}", b.missed()))
                .gap(space::S)
                .center_y()
                .child(crate::ui::state::ring(
                    t,
                    Tone::Bad,
                    el().size(RING_SIZE, RING_SIZE)
                        .radius(RING_SIZE / 2.0)
                        .a11y_hidden(),
                ))
                .child(
                    text(format!("{} missed their memory", b.missed()))
                        .font(ty::BODY)
                        .color(t.muted)
                        .a11y_hidden(),
                ),
        );
    }

    let mut here = col()
        .key("detail/needs")
        .w_full()
        .gap(space::S)
        .child(label(t, "Needs you here"));
    let misses = repo.map_or(&[][..], |r| r.misses.as_slice());
    for m in misses.iter().take(SHOWN_HERE) {
        here = here.child(miss_row(t, m));
    }
    if misses.len() > SHOWN_HERE {
        here = here.child(rule_line(
            t,
            &format!("and {} more missed", misses.len() - SHOWN_HERE),
        ));
    }
    for r in waiting.iter().take(SHOWN_HERE) {
        here = here.child(here_rule(t, r));
    }
    if waiting.len() > SHOWN_HERE {
        here = here.child(rule_line(
            t,
            &format!("and {} more waiting", waiting.len() - SHOWN_HERE),
        ));
    }
    if misses.is_empty() && waiting.is_empty() {
        here = here.child(crate::ui::state::block(
            t,
            "home/here",
            crate::ui::state::EmptyKind::Cleared,
            None,
            "No rules wait here",
            None,
            None,
            crate::ui::state::BlockSize::Compact,
        ));
    }

    let mut learned = col()
        .key("detail/learned")
        .w_full()
        .gap(space::S)
        .child(label(t, "Learned here"));
    for r in kept.iter().take(SHOWN_HERE) {
        learned = learned.child(learned_row(t, r));
    }
    if kept.len() > SHOWN_HERE {
        learned = learned.child(rule_line(
            t,
            &format!("and {} more kept", kept.len() - SHOWN_HERE),
        ));
    }
    if kept.is_empty() {
        learned = learned.child(crate::ui::state::block(
            t,
            "home/learned",
            crate::ui::state::EmptyKind::Waiting,
            None,
            "No rules learned here yet",
            None,
            None,
            crate::ui::state::BlockSize::Compact,
        ));
    }

    let chip = repo
        .and_then(|r| r.default_chip.clone())
        .unwrap_or_else(|| "None".to_owned());
    let default_chip = row()
        .key("detail/chip")
        .role("group")
        .label(format!("Default chip: {chip}"))
        .help(CHIP_TIP)
        .w_full()
        .center_y()
        .child(label(t, "Default chip").a11y_hidden())
        .child(el().grow(1.0))
        .child(
            text(chip)
                .font(ty::READING)
                .color(t.text)
                .truncate()
                .a11y_hidden(),
        );
    let _ = s;
    (
        col()
            .w_full()
            .gap(space::M)
            .role("group")
            .label(format!("Repository: {}", b.name()))
            .child(head)
            .child(numbers),
        col()
            .w_full()
            .gap(space::M)
            .child(here)
            .child(learned)
            .child(default_chip),
    )
}

fn miss_row(t: &Tokens, m: &MissRow) -> El {
    let (words, kind) = crate::data::reason_words(m.reason);
    let stamp = when(m.started);
    let lead = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(space::XS)
        .child(text(words).font(ty::ROW).color(t.text).w_full().truncate())
        .child(
            text(format!("{stamp} · {}", m.agent))
                .font(ty::BODY)
                .color(t.muted)
                .w_full()
                .truncate(),
        );
    let mut r = row()
        .key(format!("miss/{}", m.session))
        .role("group")
        .label(format!("{stamp}, {}: {words}", m.agent))
        .w_full()
        .gap(space::S)
        .child(lead);
    if let Some(why) = &m.why {
        r = r.help(why.clone());
    }
    if let Some(kind) = kind {
        let action = crate::data::reason_action(kind);
        r = r.child(
            Button::new(
                t,
                format!("miss/{}/act", m.session),
                action.label,
                Tier::Quiet,
            )
            .compact()
            .writes()
            .build()
            .on_press(move |s: &mut State, tx: &mut Tx| s.run_action(kind, tx)),
        );
    }
    r
}

fn here_rule(t: &Tokens, r: &RuleRow) -> El {
    let key = format!("here/rule/{}", r.id);
    let (keep_id, dismiss_id, open_id) = (r.id.clone(), r.id.clone(), r.id.clone());
    let trigger = format!("{key}/open");
    let opener = trigger.clone();
    let lead = col()
        .key(trigger)
        .role("button")
        .label(format!("Review {}", r.title))
        .hit()
        .grow(1.0)
        .min_w(0.0)
        .gap(space::XS)
        .child(
            text(crate::actions::short(&r.title, TITLE_CHARS))
                .font(ty::ROW)
                .color(t.text)
                .w_full()
                .truncate()
                .a11y_hidden(),
        )
        .child(
            text(crate::actions::short(&r.rule, RULE_CHARS))
                .font(ty::BODY)
                .color(t.muted)
                .w_full()
                .truncate()
                .help(r.rule.clone())
                .a11y_hidden(),
        );
    let lead = crate::ui::console::quick(crate::ui::console::focusable(lead, t))
        .on_press(move |s: &mut State| s.open_rules_at(&opener, &open_id));
    row()
        .key(key.clone())
        .w_full()
        .gap(space::S)
        .center_y()
        .child(lead)
        .child(
            Dismiss::new(t, format!("{key}/dismiss"), "Dismiss")
                .compact()
                .writes()
                .build()
                .on_press(move |s: &mut State| s.dismiss_rule(&dismiss_id)),
        )
        .child(
            Button::new(t, format!("{key}/keep"), "Keep", Tier::Secondary)
                .compact()
                .writes()
                .build()
                .on_press(move |s: &mut State| s.keep_rule(&keep_id)),
        )
}

const TITLE_CHARS: usize = 80;
const RULE_CHARS: usize = 90;

fn learned_row(t: &Tokens, r: &RuleRow) -> El {
    let note = r.note_name();
    let path = r.note.as_ref().map(|n| {
        let p = std::path::PathBuf::from(n);
        match (&r.note_root, p.is_absolute()) {
            (Some(root), false) => root.join(p),
            _ => p,
        }
    });
    let mut body = col().grow(1.0).min_w(0.0).gap(space::XS).child(
        text(crate::actions::short(&r.title, TITLE_CHARS))
            .font(ty::BODY)
            .color(t.text)
            .w_full()
            .wrap(),
    );
    if let Some(n) = &note {
        body = body.child(rule_line(t, &format!("in {n}")));
    }
    let row = row()
        .key(format!("learned/{}", r.id))
        .label(match &note {
            Some(n) => format!("{}, in {n}", r.title),
            None => r.title.clone(),
        })
        .w_full()
        .child(body);
    match path {
        Some(path) => console::quick(console::focusable(
            row.role("button")
                .help("Open the note")
                .hit()
                .radius(space::CORNER)
                .continuous_corners()
                .hover_fill(t.raised)
                .press_fill(t.edge)
                .on_press(move |_: &mut State, tx: &mut Tx| {
                    let _ = tx.open_path(path.clone());
                }),
            t,
        )),
        None => row,
    }
}

fn status_card(t: &Tokens, s: &State, d: &Overview) -> El {
    let st = &d.status;
    let tone = match st.headline {
        Headline::Empty => None,
        _ => st.tone,
    };
    let first = row()
        .gap(space::S)
        .center_y()
        .role("heading")
        .level(2)
        .label(st.first.clone())
        .child(crate::ui::state::dot_of(t, tone))
        .child(
            text(st.first.clone())
                .font(ty::HEADING)
                .color(t.text)
                .grow(1.0)
                .min_w(0.0)
                .wrap()
                .a11y_hidden(),
        );
    let mut rows = col().w_full().gap(space::S).child(first).child(
        text(st.second.clone())
            .font(ty::BODY)
            .color(t.muted)
            .w_full()
            .wrap()
            .role("status")
            .label(st.second.clone()),
    );
    let mut buttons = row().w_full().gap(space::S).center_y();
    let mut any = false;
    if let Some(a) = &st.action {
        buttons = buttons.child(crate::ui::error::primary_action_button(
            t,
            "home/status/primary",
            &s.live(a.clone()),
        ));
        any = true;
    }
    let shows_checks = st
        .action
        .as_ref()
        .is_some_and(|a| a.kind == ActionKind::ShowChecks);
    if (st.error.is_some() || st.headline == Headline::NotWorking) && !shows_checks {
        buttons = buttons.child(
            Button::new(t, "home/status/checks", "Show checks", Tier::Quiet)
                .writes()
                .build()
                .on_press(|s: &mut State, tx: &mut Tx| s.run_action(ActionKind::ShowChecks, tx)),
        );
        any = true;
    }
    if any {
        rows = rows.child(buttons);
    }
    if let Some(e) = &st.error {
        let raw = e.detail.clone();
        rows = rows.child(crate::ui::error::details(
            t,
            "home/status/details",
            e,
            s.home_view.details_open,
            |s: &mut State| s.home_view.details_open = !s.home_view.details_open,
            move |_: &mut State, tx: &mut Tx| tx.copy(raw.clone()),
        ));
    }
    rows
}

fn coverage_stack(t: &Tokens, s: &State, d: &Overview, collapsed: bool, has_map: bool) -> El {
    let kit = t.kit();
    if !has_map && d.percent.is_none() {
        return el().key("home/coverage-stack");
    }
    let lead = |compact: bool, words: &str| match d.percent {
        Some(p) => row()
            .key("home/lead")
            .role("group")
            .label(format!("{p}% of sessions got their memory"))
            .gap(if compact { space::S } else { space::M })
            .center_y()
            .child(console::rolling(
                &kit,
                format!("home/lead/{}", if compact { "compact" } else { "full" }),
                format!("{p}%"),
                if compact { ty::STAT } else { ty::HERO },
                t.bright,
                s.home_view.reduce_motion.get(),
            ))
            .child(
                text(words.to_owned())
                    .font(ty::BODY)
                    .color(t.muted)
                    .a11y_hidden()
                    .grow(1.0)
                    .min_w(0.0)
                    .wrap(),
            ),
        None => row().key("home/lead").gap(space::M).center_y().child(
            text("Sessions show here as they start")
                .font(ty::HEADING)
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
            .gap(space::S)
            .child(coverage::field(
                t,
                &d.days,
                Some(d.today),
                height,
                &d.field_name,
            ))
            .child(field_caption(t, d))
    };
    let mut details = col().w_full().gap(space::S);
    if !d.not_measured.is_empty() {
        details = details.child(
            text(format!("Not measured: {}", d.not_measured.join(", ")))
                .font(ty::ROW)
                .color(t.muted),
        );
    }
    if d.other_folders > 0 {
        details = details.child(
            text(format!(
                "{} session{} in other folders",
                d.other_folders,
                plural(d.other_folders)
            ))
            .key("home/other-folders")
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
    if d.agents_seen + d.repositories_seen > 0 {
        details = details.child(console::panel_title(
            t,
            "Learning from",
            Some(&format!("{agents} · {repos}")),
        ));
    }

    let stack = col()
        .key("home/coverage-stack")
        .on_layout_tx(keep_coverage)
        .pin(None, Some(space::PAGE), Some(space::PAGE), None)
        .items_end()
        .gap(space::S);
    if !collapsed {
        return stack.child(
            shadowed(t)
                .key("home/coverage")
                .w(map::COVERAGE_W)
                .gap(space::M)
                .child(lead(false, "of sessions got their memory"))
                .child(field(FIELD_H))
                .child(details),
        );
    }
    let open = s.home_view.coverage_open;
    let bar = coverage_meter(t, d, open);
    let mut stack = stack.child(bar);
    if open {
        stack = stack.child(
            shadowed(t)
                .key("home/coverage/field")
                .w(map::COVERAGE_W)
                .gap(space::M)
                .child(field(FIELD_H))
                .child(details),
        );
    }
    stack
}

fn field_caption(t: &Tokens, d: &Overview) -> El {
    let caption = |words: String| text(words).font(ty::CAPTION).color(t.muted);
    let mut r = row()
        .key("home/field/caption")
        .w_full()
        .gap(space::M)
        .center_y()
        .a11y_hidden()
        .child(caption(format!("Last {WINDOW} days")));
    if d.days.iter().any(|day| day.misses() > 0) {
        r = r.child(
            row()
                .key("key")
                .gap(space::XS)
                .center_y()
                .child(crate::ui::state::ring(
                    t,
                    Tone::Bad,
                    el().size(KEY_RING, KEY_RING).radius(KEY_RING / 2.0),
                ))
                .child(caption("Missed their memory".to_owned())),
        );
    }
    r.child(el().grow(1.0)).child(caption("Today".to_owned()))
}

const KEY_RING: f32 = 8.0;

fn coverage_meter(t: &Tokens, d: &Overview, open: bool) -> El {
    let (number, words, name) = match d.percent {
        Some(p) => (
            Some(format!("{p}%")),
            format!("got their memory · {WINDOW} days"),
            format!("{p}% of sessions got their memory in {WINDOW} days"),
        ),
        None => (
            None,
            "Sessions show here as they start".to_owned(),
            "Sessions show here as they start".to_owned(),
        ),
    };
    let turn = if open {
        -std::f32::consts::FRAC_PI_2
    } else {
        std::f32::consts::FRAC_PI_2
    };
    let head = row()
        .w_full()
        .gap(space::S)
        .center_y()
        .children(number.map(|n| text(n).font(ty::STAT).color(t.bright).a11y_hidden()))
        .child(
            text(words)
                .font(ty::BODY)
                .color(t.text)
                .grow(1.0)
                .min_w(0.0)
                .a11y_hidden(),
        )
        .child(
            icons::icon(icons::Icon::Chevron, t.muted, space::CHEVRON)
                .w(space::CHEVRON)
                .h(space::CHEVRON)
                .rotate(turn)
                .rotate_motion(Curve::tween(
                    if open {
                        motion::SHEET_IN
                    } else {
                        motion::SHEET_OUT
                    },
                    Easing::EASE_OUT,
                ))
                .a11y_hidden(),
        );
    let card = shadowed(t)
        .key("home/coverage")
        .w(map::COVERAGE_W)
        .px(space::M)
        .py(space::S)
        .gap(space::S)
        .role("button")
        .label(format!(
            "{name}. {} the days",
            if open { "Hide" } else { "Show" }
        ))
        .expanded(open)
        .child(head)
        .child(crate::ui::coverage::strip(
            t,
            &d.days,
            Some(d.today),
            METER_H,
        ))
        .hit()
        .hover_border(t.edge_strong)
        .press_border(t.text)
        .on_press(|s: &mut State| s.home_view.coverage_open = !s.home_view.coverage_open);
    console::quick(console::focusable(card, t))
}

const WINDOW: i64 = crate::data::WINDOW_DAYS;
const METER_H: f32 = 18.0;
const METER_CARD_H: f32 = 64.0;

const FIELD_H: f32 = 96.0;

const CARD_H: f32 = 104.0;
const CARD_GAP: f32 = 10.0;
const CARD_TIGHT: f32 = 6.0;
const NEED_W: f32 = 280.0;
const COUNT_W: f32 = 120.0;
const REPEATS_W: f32 = 190.0;
const TAB_H: f32 = space::CONTROL;
const TAB_INSET: f32 = space::CORNER_PANEL - space::CORNER;
const BAR_W: f32 = 150.0;

fn tab_strip(t: &Tokens, s: &State, d: &Overview) -> El {
    let shown = Tab::shown(d);
    let chosen = s.home_tab();
    let at = shown.iter().position(|t| *t == chosen).unwrap_or(0);
    let chosen = shown[at];
    let n = d.needs_count();
    let items: Vec<Item> = shown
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
            Tab::Workspaces => Item::new(tab.key(), "Workspaces"),
        })
        .collect();
    let tabs = console::tab_list(
        t,
        "home/tabs",
        "Home",
        &items,
        at,
        TabStyle::Header { height: TAB_H },
        move |s: &mut State, i: usize| s.home_view.tab = Some(shown[i]),
    );
    let cards = match chosen {
        Tab::NeedsYou => needs_cards(t, d),
        Tab::ThisWeek => week_cards(
            t,
            d,
            s.activity().map(crate::activity::week).unwrap_or_default(),
        ),
        Tab::StartBlock => start_block_cards(t, d),
        Tab::Hooks => match s.home_data().and_then(|h| h.settings()) {
            Some(st) => hooks_cards(t, &st.agents),
            None => Vec::new(),
        },
        Tab::Workspaces => workspace_cards(t, d),
    };
    let strip = row()
        .key("home/cards")
        .role("list")
        .label(match chosen {
            Tab::NeedsYou => "Needs you",
            Tab::ThisWeek => "This week",
            Tab::StartBlock => "Start block",
            Tab::Hooks => "Hooks",
            Tab::Workspaces => "Workspaces",
        })
        .w_full()
        .h(CARD_H)
        .gap(CARD_GAP)
        .scroll_x()
        .children(cards);
    col()
        .key("home/strip")
        .pin(
            Some(space::PAGE),
            None,
            Some(space::PAGE),
            Some(space::PAGE),
        )
        .h(map::STRIP)
        .child(
            shadowed(t)
                .w_full()
                .h_full()
                .padding(TAB_INSET)
                .gap(space::M)
                .child(tabs)
                .child(
                    col()
                        .w_full()
                        .grow(1.0)
                        .min_h(0.0)
                        .px(space::L - TAB_INSET)
                        .pb(space::L - TAB_INSET)
                        .child(strip),
                ),
        )
}

fn card(t: &Tokens, key: impl Into<String>, width: f32) -> El {
    console::inset(t)
        .key(key.into())
        .role("listitem")
        .w(width)
        .h(CARD_H)
        .gap(CARD_TIGHT)
}

fn needs_cards(t: &Tokens, d: &Overview) -> Vec<El> {
    let needs = d.needs();
    if needs.is_empty() {
        return vec![strip_block(
            t,
            "needs-you/empty",
            crate::ui::state::EmptyKind::Cleared,
            "You're all caught up",
            None,
        )];
    }
    needs.iter().map(|n| need_card(t, n)).collect()
}

fn need_card(t: &Tokens, need: &Need) -> El {
    let key = format!("need/{}", need.key);
    let label = match need.action {
        NeedAction::ReviewRules => "Review rules",
        NeedAction::CheckHooks => "Check hooks",
        NeedAction::DraftRules => "Draft rules",
        NeedAction::AddModel => "Set model command",
        NeedAction::UpdateEngine => "Update engine",
    };
    let action = need.action;
    let trigger = format!("{key}/act");
    let mut button = Button::new(t, trigger.clone(), label, Tier::Secondary).compact();
    if matches!(action, NeedAction::CheckHooks) {
        button = button.writes();
    }
    let button = button
        .build()
        .on_press(move |s: &mut State, tx: &mut Tx| match action {
            NeedAction::ReviewRules => s.open_rules(&trigger),
            NeedAction::CheckHooks => s.run_action(ActionKind::CheckHooks, tx),
            NeedAction::DraftRules => s.draft_rules_again(),
            NeedAction::AddModel => s.go_to(crate::search::Place::Pane(
                crate::settings_view::Pane::Learning,
            )),
            NeedAction::UpdateEngine => s.show_engine_update(),
        });
    card(t, key, NEED_W)
        .child(
            text(need.title.clone())
                .font(ty::HEADING)
                .color(t.text)
                .w_full()
                .wrap(),
        )
        .child(
            text(need.detail.clone())
                .font(ty::BODY)
                .color(t.muted)
                .w_full()
                .wrap(),
        )
        .child(el().grow(1.0))
        .child(row().child(button))
}

fn strip_block(
    t: &Tokens,
    key: &str,
    kind: crate::ui::state::EmptyKind,
    headline: &str,
    sentence: Option<&str>,
) -> El {
    crate::ui::state::block(
        t,
        key,
        kind,
        Some(crate::ui::state::Preview::Cards),
        headline,
        sentence,
        None,
        crate::ui::state::BlockSize::Compact,
    )
}

fn waiting_block(t: &Tokens, key: &str, headline: &str) -> El {
    strip_block(t, key, crate::ui::state::EmptyKind::Waiting, headline, None)
}

fn week_cards(t: &Tokens, d: &Overview, counts: Counts) -> Vec<El> {
    if counts.total() == 0 {
        let headline = if d.status.headline == crate::data::Headline::Empty {
            "Numbers appear after the first nightly run"
        } else {
            "No rules kept or dismissed this week"
        };
        return vec![waiting_block(t, "home/week", headline)];
    }
    let count = |key: &str, name: &str, n: usize, filter: Filter, who: Who| {
        console::quick(card(t, key.to_owned(), COUNT_W))
            .label(format!("{name}: {n}. Opens Activity"))
            .focusable(true)
            .hit()
            .hover_fill(t.raised)
            .press_fill(t.edge)
            .focus_ring(space::FOCUS_WEIGHT, space::FOCUS_OFFSET, t.text)
            .on_press(move |s: &mut State| s.open_activity(filter, who))
            .child(label(t, name).a11y_hidden())
            .child(el().grow(1.0))
            .child(
                text(n.to_string())
                    .font(ty::STAT)
                    .color(t.text)
                    .a11y_hidden(),
            )
    };
    vec![
        count(
            "week/kept-by-you",
            "Kept by you",
            counts.kept_by_you,
            Filter::Kept,
            Who::You,
        ),
        count(
            "week/kept-by-agent",
            "Kept by an agent",
            counts.kept_by_agent,
            Filter::Kept,
            Who::Agent,
        ),
        count(
            "week/kept-automatically",
            "Kept automatically",
            counts.kept_automatically,
            Filter::Kept,
            Who::Auto,
        ),
        count(
            "week/undone",
            "Undone",
            counts.undone,
            Filter::Undone,
            Who::Anyone,
        ),
        count(
            "week/dismissed",
            "Dismissed",
            counts.dismissed,
            Filter::Dismissed,
            Who::Anyone,
        ),
        count(
            "week/retired",
            "Retired",
            counts.retired,
            Filter::Retired,
            Who::Anyone,
        ),
        count(
            "week/waiting",
            "Waiting",
            counts.waiting,
            Filter::Waiting,
            Who::Anyone,
        ),
        card(t, "week/repeats", REPEATS_W)
            .role("group")
            .label("Repeats avoided: not measured yet")
            .child(label(t, "Repeats avoided").a11y_hidden())
            .child(el().grow(1.0))
            .child(console::meter(t, Meter::of(0.0, 1.0)))
            .child(
                text("Not measured yet")
                    .font(ty::BODY)
                    .color(t.muted)
                    .a11y_hidden(),
            ),
    ]
}

const START_W: f32 = 320.0;

fn start_block_cards(t: &Tokens, d: &Overview) -> Vec<El> {
    let Some(b) = d.start_block else {
        if d.status.headline == crate::data::Headline::Empty {
            return vec![waiting_block(
                t,
                "home/start-block",
                "Sizes appear after the first session",
            )];
        }
        return vec![strip_block(
            t,
            "start-block/none",
            crate::ui::state::EmptyKind::Waiting,
            &format!("No start block in {} days", crate::data::WINDOW_DAYS),
            None,
        )];
    };
    vec![
        card(t, "start-block/size", START_W)
            .role("group")
            .label(kb(b.bytes))
            .child(label(t, "Largest start block").a11y_hidden())
            .child(text(kb(b.bytes)).font(ty::STAT).color(t.text).a11y_hidden())
            .child(el().grow(1.0))
            .child(
                row()
                    .gap(CARD_GAP)
                    .center_y()
                    .child(console::meter(
                        t,
                        Meter::of(b.bytes as f64, b.budget as f64),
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

const HOOK_W: f32 = 300.0;

fn hooks_cards(t: &Tokens, agents: &[AgentRow]) -> Vec<El> {
    if agents.is_empty() {
        return vec![strip_block(
            t,
            "hook/none",
            crate::ui::state::EmptyKind::Waiting,
            "No agent found",
            Some(
                "Cyber looks for Claude Code, Codex, Gemini CLI, Cursor, OpenCode and dsh in their \
                 usual folders.",
            ),
        )];
    }
    agents
        .iter()
        .enumerate()
        .map(|(i, a)| hook_card(t, i, a))
        .collect()
}

fn hook_card(t: &Tokens, i: usize, a: &AgentRow) -> El {
    let last = a
        .last_words()
        .map(|day| format!("Last delivered {day}"))
        .unwrap_or_else(|| "Nothing delivered yet".to_owned());
    let key = format!("hook/{i}");
    let mut r = row()
        .w_full()
        .gap(space::S)
        .center_y()
        .child(console::pill_with(
            t,
            a.state.as_str(),
            Some(crate::ui::state::dot(t, a.tone)),
        ));
    if a.fix.is_some()
        && let Some(button) = crate::ui::error::action_button(
            t,
            &format!("{key}/act"),
            &crate::data::reason_action(ActionKind::SetUpHooks),
            Tier::Quiet,
        )
    {
        r = r.child(el().grow(1.0)).child(button);
    }
    card(t, key, HOOK_W)
        .role("group")
        .label(format!("{}: {} · {last}", a.name, a.state))
        .child(
            text(a.name.clone())
                .font(ty::HEADING)
                .color(t.text)
                .truncate(),
        )
        .child(r)
        .child(text(last).font(ty::BODY).color(t.muted).truncate())
}

fn workspace_cards(t: &Tokens, d: &Overview) -> Vec<El> {
    if d.workspaces.is_empty() {
        return vec![strip_block(
            t,
            "workspace/none",
            crate::ui::state::EmptyKind::NotHereYet,
            "No workspace is set up yet",
            Some("Your rules and each repository's rules work without one."),
        )];
    }
    d.workspaces
        .iter()
        .enumerate()
        .map(|(i, w)| workspace_card(t, d, i, w))
        .collect()
}

fn workspace_card(t: &Tokens, d: &Overview, i: usize, w: &crate::data::WorkspaceRow) -> El {
    let rules = d
        .rules
        .kept
        .iter()
        .filter(|r| matches!(&r.reach, crate::data::Reach::Workspace(n) if *n == w.name))
        .count();
    let line = match w.state_words() {
        Some(words) => words.to_owned(),
        None => match rules {
            0 => "No note rules yet".to_owned(),
            1 => "1 note rule in use".to_owned(),
            n => format!("{n} note rules in use"),
        },
    };
    let path = w.path.display().to_string();
    card(t, format!("workspace/{i}"), WORKSPACE_W)
        .role("group")
        .label(format!("{}: {path}, {line}", w.name))
        .child(
            text(w.name.clone())
                .font(ty::HEADING)
                .color(t.text)
                .truncate(),
        )
        .child(crate::ui::rows::path_text(t, &path))
        .child(
            row()
                .gap(space::S)
                .center_y()
                .children(
                    w.state_words()
                        .map(|_| crate::ui::state::dot(t, crate::data::Tone::Warn)),
                )
                .child(text(line).font(ty::BODY).color(t.muted).truncate()),
        )
}

const WORKSPACE_W: f32 = 300.0;

const SKELETON_DETAIL_H: f32 = 232.0;
const SKELETON_DETAIL_COLLAPSED_H: f32 = 260.0;
const SKELETON_COVERAGE_H: f32 = 220.0;
const SKELETON_BAR: f32 = 14.0;
const SKELETON_BAR_WIDE: f32 = 28.0;
const SKELETON_NAME_W: f32 = 120.0;
const SKELETON_HEAD_W: f32 = 140.0;
const SKELETON_CARD_H: f32 = 80.0;
const SKELETON_WIRE: f32 = 112.0;
const SKELETON_LINE: f32 = 12.0;
const SKELETON_PICTURE: f32 = 36.0;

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
        .absolute(space::PAGE, space::PAGE)
        .w(left_w)
        .gap(space::L);
    left = left.child(fill(
        console::panel(t)
            .key("skeleton/detail")
            .w_full()
            .h(if collapsed {
                SKELETON_DETAIL_COLLAPSED_H
            } else {
                SKELETON_DETAIL_H
            }),
        vec![
            bar(None, SKELETON_WIRE),
            bar(Some(SKELETON_NAME_W), SKELETON_BAR),
            bar(None, SKELETON_PICTURE),
        ],
    ));
    if !collapsed {
        left = left.child(fill(
            console::panel(t).key("skeleton/status").w_full(),
            vec![
                bar(Some(SKELETON_HEAD_W), SKELETON_LINE),
                bar(None, SKELETON_BAR_WIDE),
            ],
        ));
    }
    let coverage = fill(
        console::panel(t)
            .key("skeleton/coverage")
            .pin(None, Some(space::PAGE), Some(space::PAGE), None)
            .w(map::COVERAGE_W)
            .h(if collapsed {
                METER_CARD_H
            } else {
                SKELETON_COVERAGE_H
            }),
        if collapsed {
            Vec::new()
        } else {
            vec![bar(Some(BAR_W), SKELETON_BAR_WIDE), bar(None, FIELD_H)]
        },
    );
    let strip = fill(
        console::panel(t)
            .key("skeleton/strip")
            .pin(
                Some(space::PAGE),
                None,
                Some(space::PAGE),
                Some(space::PAGE),
            )
            .h(map::STRIP),
        vec![bar(None, TAB_H), bar(None, SKELETON_CARD_H)],
    );
    el().key("home/loading")
        .w_full()
        .h_full()
        .fill(t.canvas)
        .on_layout_tx(keep_section)
        .child(ground)
        .child(left)
        .child(coverage)
        .child(strip)
}
