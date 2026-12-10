//! The chip mark (desktop.md, "Telling chips apart"): a glyph and the name's letter, both in
//! the text colour and both from the chip's name alone, so they never change when another chip
//! is added or removed. Colour never tells chips apart: the bright accent stays the one accent.
//!
//! The glyph is one of eight outline shapes, chosen by the first byte of the SHA-256 of the
//! name modulo 8. Two chips can share a glyph, or a letter, or both; the name tells them apart.

use rune::{El, LineCap, Shape, canvas_with, row, text};

use super::ty;
use crate::tokens::Tokens;

/// The eight outline shapes, in the order the hash picks them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Glyph {
    Circle,
    Triangle,
    Square,
    Diamond,
    Pentagon,
    Hexagon,
    Plus,
    Chevron,
}

impl Glyph {
    pub const ALL: [Glyph; 8] = [
        Glyph::Circle,
        Glyph::Triangle,
        Glyph::Square,
        Glyph::Diamond,
        Glyph::Pentagon,
        Glyph::Hexagon,
        Glyph::Plus,
        Glyph::Chevron,
    ];

    /// The glyph of `name`: the first byte of its SHA-256, modulo 8. Nothing but the name goes
    /// in, so adding or removing another chip never changes it.
    pub fn of(name: &str) -> Glyph {
        // `chips::digest` is the SHA-256 as lowercase hex; its first two digits are the first byte.
        let hex = hippo_core::chips::digest(name.as_bytes());
        let first = hex
            .get(..2)
            .and_then(|h| u8::from_str_radix(h, 16).ok())
            .unwrap_or(0);
        Glyph::ALL[usize::from(first % 8)]
    }

    /// The shape's name, for a screen reader and a test.
    pub fn word(self) -> &'static str {
        match self {
            Glyph::Circle => "circle",
            Glyph::Triangle => "triangle",
            Glyph::Square => "square",
            Glyph::Diamond => "diamond",
            Glyph::Pentagon => "pentagon",
            Glyph::Hexagon => "hexagon",
            Glyph::Plus => "plus",
            Glyph::Chevron => "chevron",
        }
    }
}

/// A regular polygon with `n` corners in a 24-point box, one corner up.
fn polygon(n: usize, r: f32) -> Vec<[f32; 2]> {
    (0..n)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 / n as f32 * std::f32::consts::TAU;
            [12.0 + r * a.cos(), 12.0 + r * a.sin()]
        })
        .collect()
}

/// The outline's points in a 24-point box, and whether it closes.
fn outline(glyph: Glyph) -> (Vec<[f32; 2]>, bool) {
    match glyph {
        Glyph::Circle => (polygon(48, 8.5), true),
        Glyph::Triangle => (vec![[12.0, 3.5], [21.0, 19.5], [3.0, 19.5]], true),
        Glyph::Square => (
            vec![[4.5, 4.5], [19.5, 4.5], [19.5, 19.5], [4.5, 19.5]],
            true,
        ),
        Glyph::Diamond => (
            vec![[12.0, 2.5], [21.5, 12.0], [12.0, 21.5], [2.5, 12.0]],
            true,
        ),
        Glyph::Pentagon => (polygon(5, 9.5), true),
        Glyph::Hexagon => (polygon(6, 9.5), true),
        Glyph::Plus => (
            vec![
                [9.0, 3.5],
                [15.0, 3.5],
                [15.0, 9.0],
                [20.5, 9.0],
                [20.5, 15.0],
                [15.0, 15.0],
                [15.0, 20.5],
                [9.0, 20.5],
                [9.0, 15.0],
                [3.5, 15.0],
                [3.5, 9.0],
                [9.0, 9.0],
            ],
            true,
        ),
        Glyph::Chevron => (vec![[5.0, 6.0], [13.5, 12.0], [5.0, 18.0]], false),
    }
}

/// The glyph alone, `size` points square, drawn in `ink`.
pub fn glyph(glyph: Glyph, ink: rune::Color, size: f32) -> El {
    let (points, closed) = outline(glyph);
    canvas_with(move |[w, h], _| {
        let s = w.min(h) / 24.0;
        let scaled: Vec<[f32; 2]> = points.iter().map(|[x, y]| [x * s, y * s]).collect();
        Shape::new().stroke_with(scaled, closed, 1.5, LineCap::Round, ink)
    })
    .size(size, size)
}

/// The mark: glyph and letter side by side, in the text colour. It hides from the accessibility
/// tree, because the chip's name always comes with it (a socket's label, the editor's heading).
pub fn mark(t: &Tokens, name: &str, letter: char) -> El {
    row()
        .key(format!("mark/{name}"))
        .gap(5.0)
        .center_y()
        .a11y_hidden()
        .child(glyph(Glyph::of(name), t.text, 18.0))
        .child(text(letter.to_string()).font(ty::LEAD).color(t.text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_glyph_is_the_first_byte_of_the_names_sha256_modulo_eight() {
        // sha256("craft")[0] % 8 = 5, "architect" 2, "ops" 1, "notes" 3 (from `sha256sum`).
        assert_eq!(Glyph::of("craft"), Glyph::Hexagon);
        assert_eq!(Glyph::of("architect"), Glyph::Square);
        assert_eq!(Glyph::of("ops"), Glyph::Triangle);
        assert_eq!(Glyph::of("notes"), Glyph::Diamond);
    }

    #[test]
    fn all_eight_shapes_are_reachable_and_have_an_outline() {
        let mut seen = std::collections::HashSet::new();
        for i in 0..200 {
            seen.insert(Glyph::of(&format!("chip-{i}")));
        }
        assert_eq!(seen.len(), 8);
        for g in Glyph::ALL {
            assert!(outline(g).0.len() >= 3);
        }
    }

    #[test]
    fn a_name_alone_decides_its_glyph() {
        // Two chips can share a glyph; neither depends on what else exists.
        assert_eq!(Glyph::of("craft"), Glyph::of("craft"));
        assert_eq!(Glyph::of("migrations"), Glyph::of("craft"));
    }
}
