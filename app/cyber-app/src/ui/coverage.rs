//! The coverage field: `cyber doctor --coverage`'s report for 14 days, one column per
//! day and one dot per eligible session, at most 15 a column.
//!
//! A red ring is a miss; a ringed bright node above a column is a day cyber kept a rule; the
//! cross marks today. A busier day shows its count above the column.
//!
//! Fallback if Rune could not draw it (desktop.md): one bar per day, misses in red.

use rune::{LineCap, Shape, canvas_with};

use crate::tokens::Tokens;

/// The most dots a column shows; a busier day shows its count above instead.
pub const MAX_DOTS: usize = 15;

/// One day of the field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Day {
    /// Eligible sessions that day: `true` for one that got its memory, `false` for a miss.
    pub sessions: Vec<bool>,
    /// A rule was kept that day.
    pub kept_rule: bool,
}

impl Day {
    pub fn misses(&self) -> usize {
        self.sessions.iter().filter(|s| !**s).count()
    }
}

/// Where each element of a column sits, so the drawing and the tests agree.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub width: f32,
    pub height: f32,
    pub columns: usize,
}

impl Metrics {
    /// Space between column centres.
    pub fn pitch_x(&self) -> f32 {
        self.width / self.columns as f32
    }
    /// Space between dot centres in a column. Two slots above the stack are kept for the kept-rule
    /// node and the count, and one below for the cross.
    pub fn pitch_y(&self) -> f32 {
        self.height / (MAX_DOTS as f32 + 3.0)
    }
    /// The dot diameter.
    pub fn dot(&self) -> f32 {
        (self.pitch_x().min(self.pitch_y()) * 0.62).clamp(3.0, 9.0)
    }
    /// The centre of the `row`th dot (from the bottom, 0-based) in column `col`.
    pub fn dot_centre(&self, col: usize, row: usize) -> [f32; 2] {
        let x = self.pitch_x() * (col as f32 + 0.5);
        let y = self.height - self.pitch_y() * (row as f32 + 1.5);
        [x, y]
    }
    /// The centre of column `col`'s kept-rule node, above its tallest possible stack.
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

/// The field, as wide as its parent gives it and `height` points tall. `today` is the column the
/// cross marks. The accessible name is `name`, the report's one sentence, since the drawing has
/// no values of its own.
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
        // A busier day shows its count in the slot below its kept-rule node. The drawing has no
        // text, so the counts are a row of equal cells over it, one per column.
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
                    // Pill size, so two busy neighbours' counts fit their columns.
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
            // The grid behind: every slot a faint dot, so an empty day reads as empty.
            for row in 0..MAX_DOTS {
                let c = m.dot_centre(col, row);
                shape = shape.rounded_rect(
                    [c[0] - d / 2.0, c[1] - d / 2.0, d, d],
                    d / 2.0,
                    t.tick_unlit,
                );
            }
            let shown = day.sessions.len().min(MAX_DOTS);
            for (row, &got) in day.sessions.iter().take(shown).enumerate() {
                let c = m.dot_centre(col, row);
                if got {
                    shape = shape.rounded_rect(
                        [c[0] - d / 2.0, c[1] - d / 2.0, d, d],
                        d / 2.0,
                        t.tick_lit,
                    );
                } else {
                    // A miss: a red ring.
                    shape =
                        shape.stroke_with(ring(c, d / 2.0 + 0.5), true, 1.6, LineCap::Round, t.bad);
                }
            }
            if day.kept_rule {
                // A ringed bright node above the column.
                let c = m.node_centre(col);
                shape = shape
                    .stroke_with(
                        ring(c, d * 0.9),
                        true,
                        1.2,
                        LineCap::Round,
                        t.bright.alpha(0.55),
                    )
                    .rounded_rect(
                        [c[0] - d * 0.45, c[1] - d * 0.45, d * 0.9, d * 0.9],
                        d * 0.45,
                        t.bright,
                    );
            }
            if today == Some(col) {
                // The cross marks today, under the stack.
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
        // Columns are evenly spaced.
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
