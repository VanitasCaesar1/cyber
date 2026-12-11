use rune::{LineCap, Shape, canvas_with};

use crate::tokens::{Tokens, space};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Day {
    pub sessions: Vec<bool>,
    pub kept_rule: bool,
}

impl Day {
    pub fn misses(&self) -> usize {
        self.sessions.iter().filter(|s| !**s).count()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub width: f32,
    pub height: f32,
    pub columns: usize,
    pub busiest: usize,
}

impl Metrics {
    pub fn pitch_x(&self) -> f32 {
        self.width / self.columns.max(1) as f32
    }
    pub fn bar_w(&self) -> f32 {
        (self.pitch_x() * BAR).clamp(BAR_MIN, BAR_MAX)
    }
    pub fn node(&self) -> f32 {
        self.bar_w().min(NODE)
    }
    pub fn track(&self, col: usize) -> [f32; 4] {
        let w = self.bar_w();
        let top = self.node() + NODE_GAP;
        let x = self.pitch_x() * (col as f32 + 0.5) - w / 2.0;
        [x, top, w, (self.height - top).max(w)]
    }
    pub fn fill_h(&self, sessions: usize) -> f32 {
        let [_, _, w, h] = self.track(0);
        if sessions == 0 {
            return 0.0;
        }
        (h * sessions as f32 / self.busiest.max(1) as f32).max(w)
    }
    pub fn node_centre(&self, col: usize) -> [f32; 2] {
        [self.pitch_x() * (col as f32 + 0.5), self.node() / 2.0]
    }
}

const BAR: f32 = 0.46;
const BAR_MIN: f32 = 3.0;
const BAR_MAX: f32 = 10.0;
const NODE: f32 = 5.0;
const NODE_GAP: f32 = 6.0;
const MISS_STROKE: f32 = 1.5;
const SEAM: f32 = 1.5;
const STUB: f32 = 3.0;

pub fn field(t: &Tokens, days: &[Day], today: Option<usize>, height: f32, name: &str) -> rune::El {
    rune::el()
        .w_full()
        .h(height)
        .role("img")
        .label(name.to_string())
        .child(drawing(t, days, today).h(height))
}

pub fn strip(t: &Tokens, days: &[Day], today: Option<usize>, height: f32) -> rune::El {
    let days = days.to_vec();
    let t = *t;
    let columns = days.len().max(1);
    let busiest = days
        .iter()
        .map(|d| d.sessions.len())
        .max()
        .unwrap_or(0)
        .max(1);
    canvas_with(move |[width, height], _| {
        let pitch = width / columns as f32;
        let w = (pitch * STRIP_BAR).max(2.0);
        let unit = height / busiest as f32;
        let bad = crate::ui::state::tone_color(&t, crate::data::Tone::Bad);
        let mut shape = Shape::with_capacity(columns * 2);
        for (col, day) in days.iter().enumerate() {
            let x = pitch * col as f32 + (pitch - w) / 2.0;
            let got = day.sessions.len() - day.misses();
            if day.sessions.is_empty() {
                shape = shape.rect([x, height - STRIP_EMPTY, w, STRIP_EMPTY], t.meter_track);
                continue;
            }
            let lit = if today == Some(col) {
                t.bright
            } else {
                t.meter_fill
            };
            let got_h = got as f32 * unit;
            let miss_h = day.misses() as f32 * unit;
            if got > 0 {
                shape = shape.rect([x, height - got_h, w, got_h], lit);
            }
            if day.misses() > 0 {
                shape = shape.rect(
                    [x, height - got_h - miss_h, w, miss_h.max(STRIP_EMPTY)],
                    bad,
                );
            }
        }
        shape
    })
    .w_full()
    .h(height)
    .a11y_hidden()
}

const STRIP_BAR: f32 = 0.5;
const STRIP_EMPTY: f32 = 2.0;

fn drawing(t: &Tokens, days: &[Day], today: Option<usize>) -> rune::El {
    let days = days.to_vec();
    let t = *t;
    let columns = days.len().max(1);
    let busiest = days.iter().map(|d| d.sessions.len()).max().unwrap_or(0);
    canvas_with(move |[width, height], _| {
        let m = Metrics {
            width,
            height,
            columns,
            busiest,
        };
        let bad = crate::ui::state::tone_color(&t, crate::data::Tone::Bad);
        let mut shape = Shape::with_capacity(columns * 4 + 1).rect(
            [
                0.0,
                height - space::HAIRLINE / 2.0,
                width,
                space::HAIRLINE / 2.0,
            ],
            t.edge,
        );
        for (col, day) in days.iter().enumerate() {
            let [x, top, w, h] = m.track(col);
            let r = w / 2.0;
            let bottom = top + h;
            let total = m.fill_h(day.sessions.len());
            if total == 0.0 {
                shape = shape.rounded_rect([x, bottom - STUB, w, STUB], STUB / 2.0, t.meter_track);
            }
            if total > 0.0 {
                let misses = day.misses();
                let miss_h = if misses == 0 {
                    0.0
                } else {
                    (total * misses as f32 / day.sessions.len() as f32).max(w)
                };
                let got_h = total - miss_h;
                let lit = if today == Some(col) {
                    t.bright
                } else {
                    t.meter_fill
                };
                if got_h > 0.0 {
                    shape =
                        shape.rounded_rect([x, bottom - got_h, w, got_h], r.min(got_h / 2.0), lit);
                }
                if miss_h > 0.0 {
                    let seam = if got_h > 0.0 { SEAM } else { 0.0 };
                    let inset = MISS_STROKE / 2.0;
                    let y0 = bottom - total + inset;
                    let y1 = bottom - got_h - seam - inset;
                    shape = shape.stroke_with(
                        capsule([x + inset, y0, w - MISS_STROKE, (y1 - y0).max(0.0)]),
                        true,
                        MISS_STROKE,
                        LineCap::Round,
                        bad,
                    );
                }
            }
            if day.kept_rule {
                let c = m.node_centre(col);
                let n = m.node();
                shape =
                    shape.rounded_rect([c[0] - n / 2.0, c[1] - n / 2.0, n, n], n / 2.0, t.bright);
            }
        }
        shape
    })
    .w_full()
}

fn capsule([x, y, w, h]: [f32; 4]) -> Vec<[f32; 2]> {
    let r = (w / 2.0).min(h / 2.0).max(0.0);
    let arc = |cx: f32, cy: f32, from: f32| {
        (0..=8).map(move |i| {
            let a = from + i as f32 / 8.0 * std::f32::consts::PI;
            [cx + r * a.cos(), cy + r * a.sin()]
        })
    };
    arc(x + w / 2.0, y + r, std::f32::consts::PI)
        .chain(arc(x + w / 2.0, y + h - r, 0.0))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_grows_with_its_day_and_never_leaves_the_field() {
        let m = Metrics {
            width: 560.0,
            height: 150.0,
            columns: 14,
            busiest: 42,
        };
        let [_, top, w, h] = m.track(3);
        assert!(
            top > m.node_centre(3)[1] + m.node() / 2.0,
            "the node sits above the track"
        );
        assert!(
            (top + h - m.height).abs() < 1e-4,
            "the track stands on the floor"
        );
        assert_eq!(m.fill_h(0), 0.0);
        assert!(
            (m.fill_h(42) - h).abs() < 1e-4,
            "the busiest day fills its track"
        );
        assert!(m.fill_h(1) >= w, "one session still shows as a round end");
        assert!(m.fill_h(21) < m.fill_h(31));
        let gap = m.track(4)[0] - m.track(3)[0];
        assert!(
            (gap - m.pitch_x()).abs() < 1e-4,
            "columns are evenly spaced"
        );
    }

    #[test]
    fn a_day_counts_its_misses() {
        let day = Day {
            sessions: vec![true, false, true, false],
            kept_rule: false,
        };
        assert_eq!(day.misses(), 2);
    }
}
