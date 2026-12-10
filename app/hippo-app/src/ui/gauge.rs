//! The gauge: a 220° arc with ticks and a bright end dot. Home's "repeats avoided".
//!
//! Fallback if Rune could not draw it (desktop.md): a plain line and "11 of 13".

use std::f32::consts::PI;

use rune::{LineCap, Shape, canvas_with};

use crate::tokens::Tokens;

/// The arc's sweep, in degrees, with the gap at the bottom.
pub const SWEEP_DEG: f32 = 220.0;
/// Ticks along the arc, ends included.
pub const TICKS: usize = 11;

/// A point on a circle of `radius` around `centre`, `deg` degrees clockwise from twelve o'clock.
pub fn on_circle(centre: [f32; 2], radius: f32, deg: f32) -> [f32; 2] {
    let a = deg * PI / 180.0;
    [centre[0] + radius * a.sin(), centre[1] - radius * a.cos()]
}

/// The arc from `from` to `to` (fractions of the sweep) as a polyline.
pub fn arc_points(centre: [f32; 2], radius: f32, from: f32, to: f32) -> Vec<[f32; 2]> {
    let steps = (((to - from).abs() * 96.0).ceil() as usize).max(2);
    (0..=steps)
        .map(|i| {
            let f = from + (to - from) * i as f32 / steps as f32;
            on_circle(centre, radius, -SWEEP_DEG / 2.0 + f * SWEEP_DEG)
        })
        .collect()
}

/// A gauge `size` points square showing `fraction` (0 to 1) of the sweep. The accessible name
/// carries the words ("Repeats avoided, 11 of 13"), since the drawing has no value.
pub fn gauge(t: &Tokens, fraction: f32, size: f32, name: &str) -> rune::El {
    let fraction = fraction.clamp(0.0, 1.0);
    let (track, tick, mark) = (t.tick_unlit, t.faint, t.bright);
    canvas_with(move |[w, h], _| {
        let centre = [w / 2.0, h / 2.0];
        let radius = w.min(h) / 2.0 - 12.0;
        let mut shape = Shape::new();
        // Ticks outside the track, the ends and the middle longer.
        for i in 0..TICKS {
            let deg = -SWEEP_DEG / 2.0 + SWEEP_DEG * i as f32 / (TICKS - 1) as f32;
            let long = i == 0 || i == TICKS - 1 || i == TICKS / 2;
            let (a, b) = (
                on_circle(centre, radius + 8.0, deg),
                on_circle(centre, radius + if long { 14.0 } else { 11.0 }, deg),
            );
            shape = shape.line(a, b, 1.2, LineCap::Round, tick);
        }
        shape = shape.stroke(arc_points(centre, radius, 0.0, 1.0), 6.0, track);
        if fraction > 0.0 {
            shape = shape.stroke(arc_points(centre, radius, 0.0, fraction), 6.0, mark);
            let end = on_circle(centre, radius, -SWEEP_DEG / 2.0 + fraction * SWEEP_DEG);
            // The end dot, with a soft halo.
            shape = shape
                .rounded_rect(
                    [end[0] - 8.0, end[1] - 8.0, 16.0, 16.0],
                    8.0,
                    mark.alpha(0.25),
                )
                .rounded_rect([end[0] - 4.5, end[1] - 4.5, 9.0, 9.0], 4.5, mark);
        }
        shape
    })
    .size(size, size)
    .role("img")
    .label(name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arc_starts_lower_left_and_ends_lower_right() {
        let c = [100.0, 100.0];
        let pts = arc_points(c, 50.0, 0.0, 1.0);
        let (first, last) = (pts[0], *pts.last().unwrap());
        // -110° is left of centre and below it (a 220° sweep leaves a 140° gap at the bottom).
        assert!(first[0] < c[0] && first[1] > c[1], "{first:?}");
        assert!(last[0] > c[0] && last[1] > c[1], "{last:?}");
        // The middle is straight up.
        let mid = on_circle(c, 50.0, 0.0);
        assert!((mid[0] - 100.0).abs() < 1e-4 && (mid[1] - 50.0).abs() < 1e-4);
    }

    #[test]
    fn every_point_is_on_the_circle() {
        let c = [10.0, 20.0];
        for p in arc_points(c, 33.0, 0.2, 0.9) {
            let d = ((p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2)).sqrt();
            assert!((d - 33.0).abs() < 1e-3, "{d}");
        }
    }
}
