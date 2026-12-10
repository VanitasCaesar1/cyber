//! The repository map (`docs/designs/app-console.md`, "The repository map"): one block per
//! repository on an isometric grid, its height the repository's sessions.
//!
//! Everything that decides something is a plain function here, so the tests check it without
//! drawing: the cell order and the streets, the heights, the placement kept across reloads, the
//! clear area, Fit, hit-testing and the arrow keys' order. The drawing at the foot of the file
//! turns those into a [`Shape`]; `home.rs` puts it in a canvas and the text, buttons and
//! accessibility tree around it.
//!
//! Map units are points at 1×. A [`Camera`] says where map unit (0, 0), the centre of cell
//! (0, 0), sits in the canvas and how far the map is zoomed.

use std::cmp::Ordering;
use std::collections::HashSet;

use rune::{LineCap, Shape};

use crate::data::Repository;
use crate::tokens::{Tokens, space};

// ------------------------------------------------------------------- sizes

/// A cell is 56 × 28 points at 1×: x runs down-right, y runs down-left.
pub const CELL: [f32; 2] = [56.0, 28.0];
/// A block's footprint, centred in its cell.
pub const FOOT: [f32; 2] = [40.0, 20.0];
/// Height at 1× is `MIN_HEIGHT + HEIGHT_RANGE × √(sessions ÷ busiest)`.
pub const MIN_HEIGHT: f32 = 12.0;
pub const HEIGHT_RANGE: f32 = 84.0;
/// The zoom's limits, and what a zoom button or key multiplies it by.
pub const ZOOM_MIN: f32 = 0.6;
pub const ZOOM_MAX: f32 = 2.0;
pub const ZOOM_STEP: f32 = 1.25;
/// The first this many repositories, in placement order, are labelled; the rest show their
/// label on hover and when selected.
pub const LABELLED: usize = 12;
/// The marker on a block's top, and how far a miss's ring stands off it.
pub const MARKER: f32 = 6.0;
pub const RING_GAP: f32 = 3.0;

/// The left column's width in the full layout and in the collapsed one.
pub const LEFT_FULL: f32 = 280.0;
pub const LEFT_COLLAPSED: f32 = 260.0;
/// The coverage panel's width.
pub const COVERAGE_W: f32 = 320.0;
/// The tab strip's height.
pub const STRIP: f32 = 156.0;
/// The gutter on the right that holds the zoom buttons, and the zoom button's side.
pub const GUTTER: f32 = 64.0;
pub const ZOOM_BUTTON: f32 = 28.0;
/// The space between the left column and the clear area, and between the clear area and the
/// tab strip.
const GAP_LEFT: f32 = 20.0;
const GAP_STRIP: f32 = space::GAP;
/// Home is laid out in full from this window size; smaller, it collapses.
pub const FULL_FROM: [f32; 2] = [1040.0, 700.0];
/// Fit keeps the map this far from the clear area's edges, and leaves room to the right of the
/// blocks for the label plates.
pub const FIT_PAD: f32 = 24.0;
pub const LABEL_REACH: f32 = 120.0;
/// A press that travels less than this is a click, not a drag.
pub const CLICK_SLOP: f32 = 4.0;
/// A zoom or a pan that brings a block into view takes this long, in seconds.
pub const GLIDE_SECS: f64 = 0.18;
/// A newly selected repository's leader line draws in this long, in seconds.
pub const LEADER_SECS: f32 = 0.12;

// ---------------------------------------------------------------- identity

/// A repository's identity: its folder's name and key.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Id {
    pub name: String,
    pub key: Option<String>,
}

impl Id {
    pub fn of(r: &Repository) -> Id {
        Id {
            name: r.name.clone(),
            key: r.key.clone(),
        }
    }
}

// ------------------------------------------------------------------- cells

/// Streets: every cell with y ≡ 2 (mod 4). They hold no block.
pub fn is_street(y: i32) -> bool {
    y.rem_euclid(4) == 2
}

/// The order cells are given out in: by ring (the larger of |x| and |y|), then |x| + |y|, then
/// y, then x.
pub fn cell_order(a: (i32, i32), b: (i32, i32)) -> Ordering {
    let key = |(x, y): (i32, i32)| (x.abs().max(y.abs()), x.abs() + y.abs(), y, x);
    key(a).cmp(&key(b))
}

/// The first `n` cells that are not streets, in placement order.
pub fn cells(n: usize) -> Vec<(i32, i32)> {
    let mut ring = 0;
    loop {
        let mut all: Vec<(i32, i32)> = (-ring..=ring)
            .flat_map(|x| (-ring..=ring).map(move |y| (x, y)))
            .filter(|&(_, y)| !is_street(y))
            .collect();
        // Every cell of a smaller ring sorts before any of a larger one, so the first `n` of the
        // rings so far are the first `n` there are.
        if all.len() >= n {
            all.sort_by(|a, b| cell_order(*a, *b));
            all.truncate(n);
            return all;
        }
        ring += 1;
    }
}

/// Height in points at 1×: `12 + 84 × √(sessions ÷ busiest)`. It scales with zoom.
pub fn height(sessions: usize, busiest: usize) -> f32 {
    let share = if busiest == 0 {
        0.0
    } else {
        (sessions as f32 / busiest as f32).clamp(0.0, 1.0)
    };
    MIN_HEIGHT + HEIGHT_RANGE * share.sqrt()
}

// --------------------------------------------------------------- placement

/// Where each repository stands, kept for the window's life: slot `n` is the `n`th cell of
/// [`cells`]. A repository that leaves the 14 days leaves its slot empty; a new one takes the
/// next slot after the last. The same data in a new window always gives the same map, because
/// the first order is the repositories sorted by sessions, most first, then name, then key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Placement {
    slots: Vec<Option<Id>>,
}

impl Placement {
    /// Brings the slots up to date with `repos`: vacates what left and appends what is new.
    pub fn reconcile(&mut self, repos: &[Repository]) {
        let present: HashSet<Id> = repos.iter().map(Id::of).collect();
        for slot in &mut self.slots {
            if slot.as_ref().is_some_and(|id| !present.contains(id)) {
                *slot = None;
            }
        }
        let placed: HashSet<Id> = self.slots.iter().flatten().cloned().collect();
        let mut fresh: Vec<&Repository> = repos
            .iter()
            .filter(|r| !placed.contains(&Id::of(r)))
            .collect();
        fresh.sort_by(|a, b| {
            b.sessions
                .cmp(&a.sessions)
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.key.cmp(&b.key))
        });
        let mut seen = HashSet::new();
        for r in fresh {
            if seen.insert(Id::of(r)) {
                self.slots.push(Some(Id::of(r)));
            }
        }
    }

    /// A copy brought up to date with `repos`, for a view that was handed data no read of this
    /// window has placed.
    pub fn reconciled(&self, repos: &[Repository]) -> Placement {
        let mut p = self.clone();
        p.reconcile(repos);
        p
    }

    pub fn slots(&self) -> &[Option<Id>] {
        &self.slots
    }

    /// The repositories in placement order.
    pub fn order(&self) -> Vec<&Id> {
        self.slots.iter().flatten().collect()
    }
}

/// One repository as the map has it.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub id: Id,
    /// Its place in placement order.
    pub index: usize,
    pub cell: (i32, i32),
    pub sessions: usize,
    pub covered: usize,
    /// In points at 1×.
    pub height: f32,
    /// What the label plate says: the name, with the key when another block has the same name.
    pub label: String,
}

impl Block {
    pub fn missed(&self) -> usize {
        self.sessions.saturating_sub(self.covered)
    }

    /// As a screen reader reads it: "acme/web, 23 sessions in 14 days, 22 got their memory".
    pub fn name(&self) -> String {
        format!(
            "{}, {} session{} in {} days, {} got their memory",
            self.label,
            self.sessions,
            if self.sessions == 1 { "" } else { "s" },
            crate::data::WINDOW_DAYS,
            self.covered
        )
    }
}

/// The blocks of `repos` as `placement` has them, in placement order. `placement` is
/// reconciled with `repos` already.
pub fn blocks(placement: &Placement, repos: &[Repository]) -> Vec<Block> {
    let busiest = repos.iter().map(|r| r.sessions).max().unwrap_or(0);
    let cell_of = cells(placement.slots().len());
    let mut shown: HashSet<&str> = HashSet::new();
    let mut twice: HashSet<&str> = HashSet::new();
    for r in repos {
        if !shown.insert(r.name.as_str()) {
            twice.insert(r.name.as_str());
        }
    }
    let mut out = Vec::new();
    for (slot, id) in placement.slots().iter().enumerate() {
        let Some(id) = id else { continue };
        let Some(r) = repos.iter().find(|r| Id::of(r) == *id) else {
            continue;
        };
        let label = match (&r.key, twice.contains(r.name.as_str())) {
            (Some(key), true) => format!("{} · {}", r.name, short_key(key)),
            _ => r.name.clone(),
        };
        out.push(Block {
            id: id.clone(),
            index: out.len(),
            cell: cell_of[slot],
            sessions: r.sessions,
            covered: r.covered,
            height: height(r.sessions, busiest),
            label,
        });
    }
    out
}

/// A key as a label shows it: the last two parts of a path or a remote.
fn short_key(key: &str) -> String {
    let parts: Vec<&str> = key.split('/').filter(|p| !p.is_empty()).collect();
    match parts.len() {
        0 | 1 => key.to_owned(),
        n => parts[n - 2..].join("/"),
    }
}

// ---------------------------------------------------------------- geometry

/// Where a cell's centre is in map units.
pub fn ground(cell: (i32, i32)) -> [f32; 2] {
    ground_f(cell.0 as f32, cell.1 as f32)
}

/// [`ground`] for a point between cells.
pub fn ground_f(x: f32, y: f32) -> [f32; 2] {
    [(x - y) * CELL[0] / 2.0, (x + y) * CELL[1] / 2.0]
}

/// The cell coordinates under a map-unit point; the inverse of [`ground_f`].
pub fn cell_at(p: [f32; 2]) -> [f32; 2] {
    let a = p[0] / (CELL[0] / 2.0);
    let b = p[1] / (CELL[1] / 2.0);
    [(a + b) / 2.0, (b - a) / 2.0]
}

/// Where the map is: the canvas point map unit (0, 0) lands on, and the zoom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub pan: [f32; 2],
    pub zoom: f32,
}

impl Camera {
    pub fn point(&self, p: [f32; 2]) -> [f32; 2] {
        [
            self.pan[0] + p[0] * self.zoom,
            self.pan[1] + p[1] * self.zoom,
        ]
    }

    pub fn unpoint(&self, s: [f32; 2]) -> [f32; 2] {
        [
            (s[0] - self.pan[0]) / self.zoom,
            (s[1] - self.pan[1]) / self.zoom,
        ]
    }

    /// Moved by `d` canvas points.
    pub fn panned(self, d: [f32; 2]) -> Camera {
        Camera {
            pan: [self.pan[0] + d[0], self.pan[1] + d[1]],
            zoom: self.zoom,
        }
    }
}

impl Default for Camera {
    fn default() -> Camera {
        Camera {
            pan: [0.0, 0.0],
            zoom: 1.0,
        }
    }
}

/// A block's three visible faces, its silhouette and its marker, in canvas points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Faces {
    pub top: [[f32; 2]; 4],
    pub left: [[f32; 2]; 4],
    pub right: [[f32; 2]; 4],
    /// Its outline: the six corners you see.
    pub silhouette: [[f32; 2]; 6],
    /// The centre of the top face, where the marker sits.
    pub marker: [f32; 2],
}

/// The faces of a block on `cell`, `height` points tall at 1×, under `cam`.
pub fn faces_at(cell: (i32, i32), height: f32, cam: &Camera) -> Faces {
    let c = cam.point(ground(cell));
    let z = cam.zoom;
    let (hx, hy, h) = (FOOT[0] / 2.0 * z, FOOT[1] / 2.0 * z, height * z);
    let n = [c[0], c[1] - hy];
    let e = [c[0] + hx, c[1]];
    let s = [c[0], c[1] + hy];
    let w = [c[0] - hx, c[1]];
    let up = |p: [f32; 2]| [p[0], p[1] - h];
    Faces {
        top: [up(n), up(e), up(s), up(w)],
        left: [w, s, up(s), up(w)],
        right: [s, e, up(e), up(s)],
        silhouette: [up(w), up(n), up(e), e, s, w],
        marker: [c[0], c[1] - h],
    }
}

pub fn faces(block: &Block, cam: &Camera) -> Faces {
    faces_at(block.cell, block.height, cam)
}

/// The order blocks are drawn in, back to front: the nearer a cell is to the viewer (the larger
/// x + y), the later it is drawn, and so the more it covers.
pub fn draw_order(blocks: &[Block]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..blocks.len()).collect();
    order.sort_by_key(|&i| (blocks[i].cell.0 + blocks[i].cell.1, blocks[i].cell.0, i));
    order
}

/// Whether `p` is inside the convex polygon `poly`, edges included.
pub fn in_polygon(poly: &[[f32; 2]], p: [f32; 2]) -> bool {
    let mut sign = 0.0_f32;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        let cross = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        if cross == 0.0 {
            continue;
        }
        if sign == 0.0 {
            sign = cross.signum();
        } else if sign != cross.signum() {
            return false;
        }
    }
    true
}

/// The block under canvas point `at`: where blocks overlap, the one drawn last, the frontmost.
pub fn hit(blocks: &[Block], cam: &Camera, at: [f32; 2]) -> Option<usize> {
    draw_order(blocks).into_iter().rev().find(|&i| {
        let f = faces(&blocks[i], cam);
        in_polygon(&f.top, at) || in_polygon(&f.left, at) || in_polygon(&f.right, at)
    })
}

/// The map's extent at 1× as `[min x, min y, max x, max y]`, silhouettes only.
pub fn bounds(blocks: &[Block]) -> Option<[f32; 4]> {
    let one = Camera::default();
    let mut out: Option<[f32; 4]> = None;
    for b in blocks {
        for p in faces(b, &one).silhouette {
            out = Some(match out {
                None => [p[0], p[1], p[0], p[1]],
                Some(o) => [
                    o[0].min(p[0]),
                    o[1].min(p[1]),
                    o[2].max(p[0]),
                    o[3].max(p[1]),
                ],
            });
        }
    }
    out
}

/// A block's marker in map units.
pub fn marker_point(block: &Block) -> [f32; 2] {
    faces(block, &Camera::default()).marker
}

// -------------------------------------------------------------- the layout

/// A rectangle in canvas points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn centre(&self) -> [f32; 2] {
        [self.x + self.w / 2.0, self.y + self.h / 2.0]
    }

    pub fn contains(&self, p: [f32; 2]) -> bool {
        p[0] >= self.x && p[0] <= self.x + self.w && p[1] >= self.y && p[1] <= self.y + self.h
    }
}

/// Whether the section (the window less the rail and the top bar) is under the full layout's
/// size.
pub fn collapsed(section: [f32; 2]) -> bool {
    section[0] + space::RAIL < FULL_FROM[0] || section[1] + crate::shell::TOP_BAR < FULL_FROM[1]
}

/// The left column's width.
pub fn left_width(section: [f32; 2]) -> f32 {
    if collapsed(section) {
        LEFT_COLLAPSED
    } else {
        LEFT_FULL
    }
}

/// The clear area: where the map should keep its selected block. The section, less the margin
/// and the left column on the left, the tab strip (and the gap above it) at the bottom and the
/// gutter on the right. The coverage panel floats over its top-right corner.
///
/// At the default window (1 100 × 720) this is 668 × 482; at the least (880 × 600) it is
/// 468 × 362. The design says "about 668 × 484" and "about 468 × 364".
pub fn clear_area(section: [f32; 2]) -> Rect {
    let x = space::MARGIN + left_width(section) + GAP_LEFT;
    Rect {
        x,
        y: 0.0,
        w: (section[0] - x - GUTTER).max(0.0),
        h: (section[1] - space::MARGIN - STRIP - GAP_STRIP).max(0.0),
    }
}

/// Fit: the whole map in the clear area, centred, within the zoom's limits. When the map is
/// larger than the clear area even at the least zoom, the busiest block is centred and panning
/// reaches the rest. `blocks` empty fits nothing: the camera at 1×, centred.
pub fn fit(blocks: &[Block], clear: Rect) -> Camera {
    let Some(b) = bounds(blocks) else {
        let c = clear.centre();
        return Camera {
            pan: [c[0], c[1]],
            zoom: 1.0,
        };
    };
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    let avail_w = clear.w - 2.0 * FIT_PAD - LABEL_REACH;
    let avail_h = clear.h - 2.0 * FIT_PAD;
    let wanted = (avail_w / w).min(avail_h / h);
    if wanted < ZOOM_MIN {
        // Too big to fit: the busiest block in the middle of the clear area.
        let busiest = blocks
            .iter()
            .max_by(|a, c| a.sessions.cmp(&c.sessions).then(c.index.cmp(&a.index)))
            .unwrap_or(&blocks[0]);
        let m = marker_point(busiest);
        let c = clear.centre();
        return Camera {
            pan: [c[0] - m[0] * ZOOM_MIN, c[1] - m[1] * ZOOM_MIN],
            zoom: ZOOM_MIN,
        };
    }
    let zoom = wanted.clamp(ZOOM_MIN, ZOOM_MAX);
    // The label plates sit to the right of the blocks, so the whole, plates included, is what
    // is centred.
    let total_w = w * zoom + LABEL_REACH;
    let left = clear.x + (clear.w - total_w) / 2.0;
    let top = clear.y + (clear.h - h * zoom) / 2.0;
    Camera {
        pan: [left - b[0] * zoom, top - b[1] * zoom],
        zoom,
    }
}

/// `cam` zoomed by `factor` about the canvas point `at`, which stays where it is; the zoom stays
/// within its limits.
pub fn zoom_about(cam: Camera, factor: f32, at: [f32; 2]) -> Camera {
    let next = (cam.zoom * factor).clamp(ZOOM_MIN, ZOOM_MAX);
    let k = next / cam.zoom;
    Camera {
        pan: [
            at[0] - (at[0] - cam.pan[0]) * k,
            at[1] - (at[1] - cam.pan[1]) * k,
        ],
        zoom: next,
    }
}

/// One zoom button or key: in (`+1`) or out (`-1`), about the clear area's centre.
pub fn zoom_step(cam: Camera, dir: i32, clear: Rect) -> Camera {
    let factor = if dir >= 0 { ZOOM_STEP } else { 1.0 / ZOOM_STEP };
    zoom_about(cam, factor, clear.centre())
}

/// `cam` panned the least that brings the map-unit point `p` inside `clear`, with `inset` to
/// spare; unchanged when it is inside already.
pub fn into_view(cam: Camera, p: [f32; 2], clear: Rect, inset: f32) -> Camera {
    let s = cam.point(p);
    let shift = |v: f32, lo: f32, hi: f32| {
        if v < lo {
            lo - v
        } else if v > hi {
            hi - v
        } else {
            0.0
        }
    };
    let dx = shift(
        s[0],
        clear.x + inset,
        (clear.x + clear.w - inset).max(clear.x + inset),
    );
    let dy = shift(
        s[1],
        clear.y + inset,
        (clear.y + clear.h - inset).max(clear.y + inset),
    );
    cam.panned([dx, dy])
}

// -------------------------------------------------------------------- keys

/// A move in placement order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Prev,
    Next,
    First,
    Last,
}

/// Where a move lands among `len` blocks from `current`: Left and Up go to the previous, Right
/// and Down to the next, Home and End to the first and last, stopping at either end. Placement
/// order, not screen direction.
pub fn step(len: usize, current: Option<usize>, step: Step) -> Option<usize> {
    if len == 0 {
        return None;
    }
    Some(match (step, current) {
        (Step::First, _) => 0,
        (Step::Last, _) => len - 1,
        (Step::Next, Some(i)) => (i + 1).min(len - 1),
        (Step::Prev, Some(i)) => i.saturating_sub(1).min(len - 1),
        (Step::Next, None) => 0,
        (Step::Prev, None) => len - 1,
    })
}

// ------------------------------------------------------------------ motion

/// A glide's easing: fast first, settling.
pub fn ease_out(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// The camera `t` of the way (0 to 1, eased) from `from` to `to`.
pub fn glide(from: Camera, to: Camera, t: f64) -> Camera {
    let k = ease_out(t) as f32;
    Camera {
        pan: [
            from.pan[0] + (to.pan[0] - from.pan[0]) * k,
            from.pan[1] + (to.pan[1] - from.pan[1]) * k,
        ],
        zoom: from.zoom + (to.zoom - from.zoom) * k,
    }
}

// ----------------------------------------------------------------- drawing

/// How the blocks are drawn: which is selected, which is under the pointer, and whether the map
/// has keyboard focus (a ring around the selected marker).
#[derive(Clone, Copy, Debug, Default)]
pub struct Look {
    pub selected: Option<usize>,
    pub hover: Option<usize>,
    pub focused: bool,
}

fn square(c: [f32; 2], half: f32) -> Vec<[f32; 2]> {
    vec![
        [c[0] - half, c[1] - half],
        [c[0] + half, c[1] - half],
        [c[0] + half, c[1] + half],
        [c[0] - half, c[1] + half],
    ]
}

/// The part of the segment `a`–`b` inside `[0, 0, size]` (Liang–Barsky), or `None` when none
/// of it is.
pub fn clip_segment(a: [f32; 2], b: [f32; 2], size: [f32; 2]) -> Option<([f32; 2], [f32; 2])> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for (p, q) in [
        (-d[0], a[0]),
        (d[0], size[0] - a[0]),
        (-d[1], a[1]),
        (d[1], size[1] - a[1]),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                t0 = t0.max(r);
            } else {
                t1 = t1.min(r);
            }
        }
    }
    (t0 <= t1).then(|| {
        (
            [a[0] + t0 * d[0], a[1] + t0 * d[1]],
            [a[0] + t1 * d[0], a[1] + t1 * d[1]],
        )
    })
}

/// The ground: the grid in the edge colour and the streets in edge strong, over `size` canvas
/// points.
pub fn ground_shape(t: &Tokens, cam: &Camera, size: [f32; 2]) -> Shape {
    let corners = [
        [0.0, 0.0],
        [size[0], 0.0],
        [0.0, size[1]],
        [size[0], size[1]],
    ]
    .map(|c| cell_at(cam.unpoint(c)));
    let lo = |i: usize| corners.iter().map(|c| c[i]).fold(f32::INFINITY, f32::min);
    let hi = |i: usize| {
        corners
            .iter()
            .map(|c| c[i])
            .fold(f32::NEG_INFINITY, f32::max)
    };
    let (x0, x1) = (lo(0).floor() as i32 - 1, hi(0).ceil() as i32 + 1);
    let (y0, y1) = (lo(1).floor() as i32 - 1, hi(1).ceil() as i32 + 1);
    // A canvas doesn't clip what it draws, so each line is cut to the canvas first; otherwise
    // the grid runs over the top bar and the rail.
    let line = |s: Shape, a: [f32; 2], b: [f32; 2], colour| {
        let a = cam.point(ground_f(a[0], a[1]));
        let b = cam.point(ground_f(b[0], b[1]));
        match clip_segment(a, b, size) {
            Some((a, b)) => s.line(a, b, 1.0, LineCap::Butt, colour),
            None => s,
        }
    };
    let mut shape = Shape::new();
    // The grid: the boundaries between cells, so each cell sits in a diamond.
    for x in x0..=x1 {
        let f = x as f32 - 0.5;
        shape = line(shape, [f, y0 as f32 - 0.5], [f, y1 as f32 + 0.5], t.edge);
    }
    for y in y0..=y1 {
        let f = y as f32 - 0.5;
        shape = line(shape, [x0 as f32 - 0.5, f], [x1 as f32 + 0.5, f], t.edge);
    }
    // The streets: a line along the row, through the cell centres.
    for y in y0..=y1 {
        if is_street(y) {
            shape = line(
                shape,
                [x0 as f32 - 0.5, y as f32],
                [x1 as f32 + 0.5, y as f32],
                t.edge_strong,
            );
        }
    }
    shape
}

/// The blocks: three faces in the block tokens, outlined in edge strong, a marker on top, a
/// ring in bad around the marker of a block with a miss, and the selected block outlined in
/// bright.
pub fn blocks_shape(
    mut shape: Shape,
    t: &Tokens,
    blocks: &[Block],
    cam: &Camera,
    look: Look,
) -> Shape {
    for i in draw_order(blocks) {
        let b = &blocks[i];
        let f = faces(b, cam);
        shape = shape
            .fill(f.left.to_vec(), t.block[1])
            .fill(f.right.to_vec(), t.block[2])
            .fill(f.top.to_vec(), t.block[0]);
        for face in [f.left, f.right, f.top] {
            shape = shape.stroke_with(face.to_vec(), true, 1.0, LineCap::Butt, t.edge_strong);
        }
        if look.hover == Some(i) && look.selected != Some(i) {
            shape = shape.stroke_with(f.silhouette.to_vec(), true, 1.5, LineCap::Butt, t.muted);
        }
        if look.selected == Some(i) {
            shape = shape.stroke_with(f.silhouette.to_vec(), true, 1.5, LineCap::Butt, t.bright);
        }
        // The marker is a point of the block, so it keeps its size when the map zooms.
        shape = shape.rect(
            [
                f.marker[0] - MARKER / 2.0,
                f.marker[1] - MARKER / 2.0,
                MARKER,
                MARKER,
            ],
            t.bright,
        );
        if b.missed() > 0 {
            shape = shape.stroke_with(
                square(f.marker, MARKER / 2.0 + RING_GAP),
                true,
                1.5,
                LineCap::Butt,
                t.bad,
            );
        }
        if look.selected == Some(i) && look.focused {
            // The map's focus ring: outside the miss ring, around the selected marker.
            shape = shape.stroke_with(
                square(f.marker, MARKER / 2.0 + RING_GAP + 4.0),
                true,
                space::FOCUS_WEIGHT,
                LineCap::Butt,
                t.text,
            );
        }
    }
    shape
}

/// The empty state's three ghost blocks: faint outlines in the edge colour at fixed heights.
pub fn ghost_blocks() -> Vec<Block> {
    cells(3)
        .into_iter()
        .zip([34.0, 62.0, 46.0])
        .enumerate()
        .map(|(index, (cell, height))| Block {
            id: Id {
                name: String::new(),
                key: None,
            },
            index,
            cell,
            sessions: 0,
            covered: 0,
            height,
            label: String::new(),
        })
        .collect()
}

pub fn ghosts_shape(mut shape: Shape, t: &Tokens, ghosts: &[Block], cam: &Camera) -> Shape {
    for i in draw_order(ghosts) {
        let f = faces(&ghosts[i], cam);
        for face in [f.left, f.right, f.top] {
            shape = shape.stroke_with(face.to_vec(), true, 1.0, LineCap::Butt, t.edge_strong);
        }
    }
    shape
}

/// One block as lines, centred in a `size` box: the detail card's wireframe. It is the block's
/// own height at the scale where the tallest block fits the box, with the cell it stands on
/// under it, so it reads as the one on the map.
pub fn wireframe_shape(t: &Tokens, height: f32, size: [f32; 2]) -> Shape {
    let tallest = MIN_HEIGHT + HEIGHT_RANGE;
    let zoom = ((size[1] - 24.0) / (tallest + FOOT[1])).clamp(0.3, 1.6);
    // The silhouette's box at this height, to centre it with the cell under it.
    let probe = faces_at(
        (0, 0),
        height,
        &Camera {
            pan: [0.0, 0.0],
            zoom,
        },
    );
    let top = probe.silhouette[1][1];
    let bottom = CELL[1] / 2.0 * zoom;
    let cam = Camera {
        pan: [size[0] / 2.0, size[1] / 2.0 - (top + bottom) / 2.0],
        zoom,
    };
    let c = cam.point([0.0, 0.0]);
    let (hx, hy) = (CELL[0] / 2.0 * zoom, CELL[1] / 2.0 * zoom);
    let mut shape = Shape::new().stroke_with(
        vec![
            [c[0], c[1] - hy],
            [c[0] + hx, c[1]],
            [c[0], c[1] + hy],
            [c[0] - hx, c[1]],
        ],
        true,
        1.0,
        LineCap::Butt,
        t.edge,
    );
    let f = faces_at((0, 0), height, &cam);
    for face in [f.left, f.right, f.top] {
        shape = shape.stroke_with(face.to_vec(), true, 1.0, LineCap::Butt, t.edge_strong);
    }
    shape.stroke_with(f.silhouette.to_vec(), true, 1.5, LineCap::Butt, t.text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ground_line_is_cut_to_the_canvas() {
        let size = [100.0, 50.0];
        // Inside: unchanged.
        assert_eq!(
            clip_segment([10.0, 10.0], [90.0, 40.0], size),
            Some(([10.0, 10.0], [90.0, 40.0]))
        );
        // Across: cut at both edges.
        assert_eq!(
            clip_segment([-50.0, 25.0], [150.0, 25.0], size),
            Some(([0.0, 25.0], [100.0, 25.0]))
        );
        // Outside: nothing drawn.
        assert_eq!(clip_segment([-10.0, -10.0], [-1.0, 60.0], size), None);
        assert_eq!(clip_segment([0.0, -5.0], [100.0, -1.0], size), None);
    }

    fn repo(name: &str, key: Option<&str>, sessions: usize, covered: usize) -> Repository {
        Repository {
            name: name.to_owned(),
            key: key.map(str::to_owned),
            sessions,
            covered,
        }
    }

    fn block_at(cell: (i32, i32), height: f32) -> Block {
        Block {
            id: Id {
                name: format!("{cell:?}"),
                key: None,
            },
            index: 0,
            cell,
            sessions: 1,
            covered: 1,
            height,
            label: String::new(),
        }
    }

    #[test]
    fn streets_are_the_rows_with_y_two_more_than_a_multiple_of_four() {
        for y in [-6, -2, 2, 6, 10] {
            assert!(is_street(y), "{y}");
        }
        for y in [-5, -4, -3, -1, 0, 1, 3, 4, 5] {
            assert!(!is_street(y), "{y}");
        }
    }

    #[test]
    fn cells_go_by_ring_then_distance_then_y_then_x_and_skip_streets() {
        let c = cells(9);
        assert_eq!(c[0], (0, 0));
        // Ring 1 without its street row (y = 2 is ring 2): the nine cells around the centre
        // are (0, 0) and the eight with |x|, |y| ≤ 1, none of which is a street.
        assert_eq!(
            c,
            [
                (0, 0),
                (0, -1),
                (-1, 0),
                (1, 0),
                (0, 1),
                (-1, -1),
                (1, -1),
                (-1, 1),
                (1, 1)
            ]
        );
        // No cell is a street, and none repeats.
        let many = cells(60);
        assert!(many.iter().all(|&(_, y)| !is_street(y)));
        assert_eq!(many.iter().collect::<HashSet<_>>().len(), 60);
        // Ring 2 holds a street row (y = 2) and one at y = -2: neither gives a cell.
        assert!(!many.contains(&(0, 2)) && !many.contains(&(0, -2)));
        // Every ring is exhausted before the next begins.
        let rings: Vec<i32> = many.iter().map(|&(x, y)| x.abs().max(y.abs())).collect();
        assert!(rings.windows(2).all(|w| w[0] <= w[1]), "{rings:?}");
    }

    #[test]
    fn a_blocks_height_is_twelve_plus_eighty_four_times_the_root_of_its_share() {
        assert_eq!(height(100, 100), 96.0);
        assert_eq!(height(0, 100), 12.0);
        assert_eq!(height(25, 100), 12.0 + 84.0 * 0.5);
        assert_eq!(height(4, 0), 12.0, "no busiest is not a division by zero");
        // More than the busiest is the busiest: never taller than 96.
        assert_eq!(height(500, 100), 96.0);
    }

    #[test]
    fn the_first_order_is_sessions_then_name_then_key() {
        let repos = [
            repo("b", None, 5, 5),
            repo("a", Some("/x/a"), 5, 5),
            repo("a", Some("/w/a"), 5, 5),
            repo("c", None, 9, 9),
        ];
        let mut p = Placement::default();
        p.reconcile(&repos);
        let names: Vec<(String, Option<String>)> = p
            .order()
            .iter()
            .map(|i| (i.name.clone(), i.key.clone()))
            .collect();
        assert_eq!(
            names,
            [
                ("c".to_owned(), None),
                ("a".to_owned(), Some("/w/a".to_owned())),
                ("a".to_owned(), Some("/x/a".to_owned())),
                ("b".to_owned(), None),
            ]
        );
        // The same data in a new window gives the same map, whatever order it arrives in.
        let mut reversed = repos.clone();
        reversed.reverse();
        let mut q = Placement::default();
        q.reconcile(&reversed);
        assert_eq!(p, q);
    }

    #[test]
    fn a_reload_keeps_every_place_a_new_one_goes_last_and_a_leaver_leaves_a_hole() {
        let mut p = Placement::default();
        p.reconcile(&[
            repo("a", None, 9, 9),
            repo("b", None, 5, 5),
            repo("c", None, 2, 2),
        ]);
        // b leaves, d arrives with more sessions than anyone, a and c change their counts.
        p.reconcile(&[
            repo("a", None, 1, 1),
            repo("c", None, 50, 50),
            repo("d", None, 99, 99),
        ]);
        let slots: Vec<Option<&str>> = p
            .slots()
            .iter()
            .map(|s| s.as_ref().map(|i| i.name.as_str()))
            .collect();
        assert_eq!(slots, [Some("a"), None, Some("c"), Some("d")]);
        // b's cell stays empty: the blocks keep their cells, and the hole is nobody's.
        let repos = [
            repo("a", None, 1, 1),
            repo("c", None, 50, 50),
            repo("d", None, 99, 99),
        ];
        let bs = blocks(&p, &repos);
        let cells4 = cells(4);
        assert_eq!(
            bs.iter().map(|b| b.cell).collect::<Vec<_>>(),
            [cells4[0], cells4[2], cells4[3]]
        );
        assert_eq!(
            bs.iter().map(|b| b.index).collect::<Vec<_>>(),
            [0, 1, 2],
            "placement order skips the hole"
        );
        // The heights follow the new counts.
        assert_eq!(bs[2].height, 96.0);
    }

    #[test]
    fn identity_is_name_and_key_and_a_shared_name_shows_its_key() {
        let repos = [
            repo("web", Some("/code/a/web"), 3, 3),
            repo("web", Some("/code/b/web"), 2, 1),
            repo("api", None, 1, 1),
        ];
        let mut p = Placement::default();
        p.reconcile(&repos);
        let bs = blocks(&p, &repos);
        assert_eq!(bs.len(), 3, "two folders of one name are two blocks");
        assert_eq!(bs[0].label, "web · a/web");
        assert_eq!(bs[1].label, "web · b/web");
        assert_eq!(bs[2].label, "api");
        assert_eq!(
            bs[1].name(),
            "web · b/web, 2 sessions in 14 days, 1 got their memory"
        );
        assert_eq!(
            bs[2].name(),
            "api, 1 session in 14 days, 1 got their memory"
        );
        // A reload with the counts changed keeps both in place.
        let again = [
            repo("web", Some("/code/b/web"), 40, 40),
            repo("web", Some("/code/a/web"), 3, 3),
            repo("api", None, 1, 1),
        ];
        let mut q = p.clone();
        q.reconcile(&again);
        assert_eq!(q.order(), p.order());
    }

    #[test]
    fn the_clear_area_at_the_default_and_the_least_window() {
        // The default window, 1 100 × 720: the section is 1 052 × 672.
        let full = clear_area([1052.0, 672.0]);
        assert!(!collapsed([1052.0, 672.0]));
        assert_eq!((full.x, full.y, full.w, full.h), (320.0, 0.0, 668.0, 482.0));
        // The least, 880 × 600: the section is 832 × 552, in the collapsed layout.
        assert!(collapsed([832.0, 552.0]));
        let small = clear_area([832.0, 552.0]);
        assert_eq!((small.x, small.w, small.h), (300.0, 468.0, 362.0));
        // The full layout starts at 1 040 × 700 and not a point before.
        assert!(!collapsed([1040.0 - 48.0, 700.0 - 48.0]));
        assert!(collapsed([1039.0 - 48.0, 700.0 - 48.0]));
        assert!(collapsed([1040.0 - 48.0, 699.0 - 48.0]));
        // Never negative, however small the window.
        let tiny = clear_area([100.0, 100.0]);
        assert!(tiny.w >= 0.0 && tiny.h >= 0.0);
    }

    fn row_of(n: usize) -> Vec<Block> {
        let repos: Vec<Repository> = (0..n)
            .map(|i| repo(&format!("r{i:03}"), None, 1000 - i, 1000 - i))
            .collect();
        let mut p = Placement::default();
        p.reconcile(&repos);
        blocks(&p, &repos)
    }

    #[test]
    fn fit_puts_the_whole_map_in_the_clear_area_within_the_zoom_limits() {
        let clear = clear_area([1052.0, 672.0]);
        for n in [1, 3, 9, 14] {
            let bs = row_of(n);
            let cam = fit(&bs, clear);
            assert!(
                (ZOOM_MIN..=ZOOM_MAX).contains(&cam.zoom),
                "{n}: zoom {}",
                cam.zoom
            );
            for b in &bs {
                for p in faces(b, &cam).silhouette {
                    assert!(
                        clear.contains(p),
                        "{n} blocks: a corner {p:?} is outside {clear:?}"
                    );
                }
            }
        }
        // One block is as large as the zoom allows, and in the middle (the plates' room aside).
        let one = row_of(1);
        let cam = fit(&one, clear);
        assert_eq!(cam.zoom, ZOOM_MAX);
        let m = faces(&one[0], &cam).marker;
        let c = clear.centre();
        assert!((m[0] + LABEL_REACH / 2.0 - c[0]).abs() < 1.0, "{m:?} {c:?}");
    }

    #[test]
    fn a_map_too_big_for_the_least_zoom_centres_the_busiest_block() {
        let bs = row_of(200);
        let clear = clear_area([832.0, 552.0]);
        let cam = fit(&bs, clear);
        assert_eq!(cam.zoom, ZOOM_MIN);
        let busiest = faces(&bs[0], &cam).marker;
        let c = clear.centre();
        assert!(
            (busiest[0] - c[0]).abs() < 0.01 && (busiest[1] - c[1]).abs() < 0.01,
            "{busiest:?} vs {c:?}"
        );
    }

    #[test]
    fn zoom_keeps_the_point_under_it_and_stops_at_its_limits() {
        let cam = Camera::default();
        let at = [300.0, 200.0];
        let z = zoom_about(cam, 1.5, at);
        let before = cam.unpoint(at);
        let after = z.unpoint(at);
        assert!((before[0] - after[0]).abs() < 1e-3 && (before[1] - after[1]).abs() < 1e-3);
        let mut c = cam;
        for _ in 0..30 {
            c = zoom_about(c, 1.5, at);
        }
        assert_eq!(c.zoom, ZOOM_MAX);
        for _ in 0..60 {
            c = zoom_about(c, 0.5, at);
        }
        assert_eq!(c.zoom, ZOOM_MIN);
        // The buttons step by a quarter about the clear area's middle.
        let clear = Rect {
            x: 0.0,
            y: 0.0,
            w: 400.0,
            h: 300.0,
        };
        let c = zoom_step(Camera::default(), 1, clear);
        assert!((c.zoom - 1.25).abs() < 1e-6);
        let mid = clear.centre();
        let (a, b) = (Camera::default().unpoint(mid), c.unpoint(mid));
        assert!((a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3);
        assert!((zoom_step(Camera::default(), -1, clear).zoom - 0.8).abs() < 1e-6);
    }

    #[test]
    fn a_block_outside_the_clear_area_is_panned_in_and_one_inside_is_left() {
        let clear = Rect {
            x: 100.0,
            y: 0.0,
            w: 400.0,
            h: 300.0,
        };
        let cam = Camera::default();
        // Inside: unchanged.
        assert_eq!(into_view(cam, [200.0, 100.0], clear, 10.0), cam);
        // Left of it, below it: panned the least that gets it inside, with the inset to spare.
        let moved = into_view(cam, [20.0, 400.0], clear, 10.0);
        let s = moved.point([20.0, 400.0]);
        assert_eq!(s, [110.0, 290.0]);
        assert_eq!(moved.zoom, cam.zoom);
    }

    #[test]
    fn overlapping_blocks_resolve_to_the_frontmost() {
        // A tall block behind (smaller x + y) and a short one in front of it: the front one
        // covers the part of the tall block's right face it stands on.
        let back = block_at((0, 0), 96.0);
        let front = block_at((1, 0), 20.0);
        let bs = [back, front];
        let cam = Camera {
            pan: [300.0, 300.0],
            zoom: 1.0,
        };
        // A point where both are: the back block's right face, over the front block's top.
        let f = faces(&bs[1], &cam);
        let centre = [
            f.top.iter().map(|p| p[0]).sum::<f32>() / 4.0,
            f.top.iter().map(|p| p[1]).sum::<f32>() / 4.0,
        ];
        let left = f
            .top
            .iter()
            .fold(f.top[0], |a, p| if p[0] < a[0] { *p } else { a });
        let probe = [(left[0] + centre[0]) / 2.0, (left[1] + centre[1]) / 2.0];
        assert!(
            in_polygon(&faces(&bs[0], &cam).right, probe),
            "the point is on both blocks"
        );
        assert_eq!(
            hit(&bs, &cam, probe),
            Some(1),
            "the nearer block is drawn last"
        );
        // Where only the tall one is, it is the tall one; where neither is, nothing.
        let top = faces(&bs[0], &cam).marker;
        assert_eq!(hit(&bs, &cam, top), Some(0));
        assert_eq!(hit(&bs, &cam, [5.0, 5.0]), None);
        // The draw order is back to front, so a later block covers an earlier one.
        assert_eq!(draw_order(&bs), [0, 1]);
        // The corner of a block's bounding box is not the block.
        let b = faces(&bs[0], &cam);
        let corner = [b.silhouette[0][0] - 0.5, b.silhouette[1][1] - 0.5];
        assert_eq!(hit(&bs[..1], &cam, corner), None);
    }

    #[test]
    fn the_arrow_keys_follow_placement_order_and_stop_at_the_ends() {
        assert_eq!(step(0, None, Step::Next), None);
        assert_eq!(step(5, Some(2), Step::Next), Some(3));
        assert_eq!(step(5, Some(2), Step::Prev), Some(1));
        assert_eq!(step(5, Some(4), Step::Next), Some(4));
        assert_eq!(step(5, Some(0), Step::Prev), Some(0));
        assert_eq!(step(5, Some(2), Step::First), Some(0));
        assert_eq!(step(5, Some(2), Step::Last), Some(4));
        assert_eq!(step(5, None, Step::Next), Some(0));
        assert_eq!(step(5, None, Step::Prev), Some(4));
        // A selection past the end (a repository left) is held inside.
        assert_eq!(step(3, Some(9), Step::Prev), Some(2));
    }

    #[test]
    fn a_glide_starts_where_it_was_and_lands_on_its_target() {
        let (a, b) = (
            Camera::default(),
            Camera {
                pan: [100.0, -50.0],
                zoom: 2.0,
            },
        );
        assert_eq!(glide(a, b, 0.0), a);
        assert_eq!(glide(a, b, 1.0), b);
        let mid = glide(a, b, 0.5);
        assert!(
            mid.pan[0] > 50.0 && mid.zoom > 1.5,
            "ease-out is past halfway at half time"
        );
    }

    #[test]
    fn the_ground_cell_round_trips() {
        for cell in [(0, 0), (3, -2), (-4, 5)] {
            let back = cell_at(ground(cell));
            assert!(
                (back[0] - cell.0 as f32).abs() < 1e-4 && (back[1] - cell.1 as f32).abs() < 1e-4
            );
        }
        // x runs down-right and y runs down-left.
        assert!(ground((1, 0))[0] > 0.0 && ground((1, 0))[1] > 0.0);
        assert!(ground((0, 1))[0] < 0.0 && ground((0, 1))[1] > 0.0);
    }

    #[test]
    fn a_blocks_faces_stand_on_its_footprint_and_rise_by_its_height() {
        let f = faces_at((0, 0), 50.0, &Camera::default());
        // The footprint is 40 × 20 and the top is 50 above it.
        assert_eq!(f.top[1][0] - f.top[3][0], 40.0);
        assert_eq!(f.top[2][1] - f.top[0][1], 20.0);
        assert_eq!(f.marker, [0.0, -50.0]);
        assert_eq!(f.silhouette[3], [20.0, 0.0]);
        // Zoom scales it all.
        let g = faces_at(
            (0, 0),
            50.0,
            &Camera {
                pan: [0.0, 0.0],
                zoom: 2.0,
            },
        );
        assert_eq!(g.marker, [0.0, -100.0]);
    }
}
