use rune::{LineCap, Shape, canvas_with};

use crate::tokens::Tokens;

pub const MAX_DOTS: usize = 15;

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
}

impl Metrics {
    pub fn pitch_x(&self) -> f32 {
        self.width / self.columns as f32
    }
    pub fn pitch_y(&self) -> f32 {
        self.height / (MAX_DOTS as f32 + 3.0)
    }
    pub fn dot(&self) -> f32 {
        (self.pitch_x().min(self.pitch_y()) * 0.62).clamp(3.0, 9.0)
    }
    pub fn dot_centre(&self, col: usize, row: usize) -> [f32; 2] {
        let x = self.pitch_x() * (col as f32 + 0.5);
        let y = self.height - self.pitch_y() * (row as f32 + 1.5);
        [x, y]
    }
    pub fn node_centre(&self, col: usize) -> [f32; 2] {
        [self.pitch_x() * (col as f32 + 0.5), self.pitch_y() * 0.5]
    }
}

fn ring(centre: [f32; 2], r: f32) -> Vec<[f32; 2]> {
    (0..24)
        .map(|i| {
            let a = i as f32 / 24.0 * std::f32::consts::TAU;
            [centre[0] + r * a.cos(), centre[1] + r * a.sin()]
        })
        .collect()
}

pub fn field(t: &Tokens, days: &[Day], today: Option<usize>, height: f32, name: &str) -> rune::El {
    let counts: Vec<Option<usize>> = days
        .iter()
        .map(|d| (d.sessions.len() > MAX_DOTS).then_some(d.sessions.len()))
        .collect();
    let drawing = drawing(t, days, today);
    let mut root = rune::el()
        .w_full()
        .h(height)
        .role("img")
        .label(name.to_string())
        .child(drawing.h(height));
    if counts.iter().any(Option::is_some) {
        let pitch_y = height / (MAX_DOTS as f32 + 3.0);
        let mut cells = rune::row()
            .key("field/counts")
            .absolute(0.0, 0.0)
            .w_full()
            .h(height);
        for (i, n) in counts.iter().enumerate() {
            let mut cell = rune::col()
                .grow(1.0)
                .min_w(0.0)
                .items_center()
                .pt((pitch_y * 1.5 - 7.0).max(0.0));
            if let Some(n) = n {
                cell = cell.child(
                    rune::text(n.to_string())
                        .font(crate::ui::ty::PILL)
                        .color(t.muted)
                        .key(format!("field/count/{i}")),
                );
            }
            cells = cells.child(cell);
        }
        root = root.child(cells);
    }
    root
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
    canvas_with(move |[width, height], _| {
        let m = Metrics {
            width,
            height,
            columns,
        };
        let d = m.dot();
        let mut shape = Shape::with_capacity(columns * (MAX_DOTS + 2));
        for (col, day) in days.iter().enumerate() {
            for row in 0..MAX_DOTS {
                let c = m.dot_centre(col, row);
                shape = shape.rounded_rect(
                    [c[0] - d / 2.0, c[1] - d / 2.0, d, d],
                    d / 2.0,
                    t.meter_track,
                );
            }
            let shown = day.sessions.len().min(MAX_DOTS);
            for (row, &got) in day.sessions.iter().take(shown).enumerate() {
                let c = m.dot_centre(col, row);
                if got {
                    shape = shape.rounded_rect(
                        [c[0] - d / 2.0, c[1] - d / 2.0, d, d],
                        d / 2.0,
                        t.meter_fill,
                    );
                } else {
                    shape = shape.stroke_with(
                        ring(c, d / 2.0 + 0.5),
                        true,
                        1.6,
                        LineCap::Round,
                        crate::ui::state::tone_color(&t, crate::data::Tone::Bad),
                    );
                }
            }
            if day.kept_rule {
                let c = m.node_centre(col);
                shape = shape
                    .stroke_with(
                        ring(c, d * 0.9),
                        true,
                        1.2,
                        LineCap::Round,
                        crate::tokens::faded(t.bright, 0.55),
                    )
                    .rounded_rect(
                        [c[0] - d * 0.45, c[1] - d * 0.45, d * 0.9, d * 0.9],
                        d * 0.45,
                        t.bright,
                    );
            }
            if today == Some(col) {
                let c = [m.pitch_x() * (col as f32 + 0.5), height - m.pitch_y() * 0.4];
                let k = d * 0.45;
                shape = shape
                    .line(
                        [c[0] - k, c[1] - k],
                        [c[0] + k, c[1] + k],
                        1.4,
                        LineCap::Round,
                        t.muted,
                    )
                    .line(
                        [c[0] - k, c[1] + k],
                        [c[0] + k, c[1] - k],
                        1.4,
                        LineCap::Round,
                        t.muted,
                    );
            }
        }
        shape
    })
    .w_full()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_column_stacks_up_from_the_bottom_and_never_leaves_the_field() {
        let m = Metrics {
            width: 560.0,
            height: 150.0,
            columns: 14,
        };
        let bottom = m.dot_centre(3, 0);
        let top = m.dot_centre(3, MAX_DOTS - 1);
        assert!(bottom[1] > top[1], "rows go up");
        assert!(
            top[1] > m.node_centre(3)[1],
            "the node sits above the tallest stack"
        );
        assert!(
            bottom[1] + m.dot() / 2.0 <= m.height,
            "the bottom dot is inside"
        );
        let gap = m.dot_centre(4, 0)[0] - m.dot_centre(3, 0)[0];
        assert!((gap - m.pitch_x()).abs() < 1e-4);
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
