use rune::{Color, El, LineCap, Shape, canvas_with};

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

pub const VIEW: f32 = 24.0;

pub fn for_name(name: &str) -> Glyph {
    let hex = cyber_core::hash(name.as_bytes());
    let first = u8::from_str_radix(&hex[..2], 16).unwrap_or(0);
    ALL[usize::from(first % 8)]
}

impl Glyph {
    pub fn path(self) -> &'static str {
        match self {
            Glyph::Circle => "M20 12A8 8 0 1 1 4 12A8 8 0 1 1 20 12Z",
            Glyph::Triangle => "M12 3.5L21 19.5L3 19.5Z",
            Glyph::Square => "M5 5L19 5L19 19L5 19Z",
            Glyph::Diamond => "M12 2.5L21.5 12L12 21.5L2.5 12Z",
            Glyph::Pentagon => "M12 3L20.6 9.25L17.3 19.4L6.7 19.4L3.4 9.25Z",
            Glyph::Hexagon => "M12 2.5L20.25 7.25L20.25 16.75L12 21.5L3.75 16.75L3.75 7.25Z",
            Glyph::Plus => {
                "M9.25 3.5L14.75 3.5L14.75 9.25L20.5 9.25L20.5 14.75L14.75 14.75L14.75 20.5L9.25 20.5L9.25 14.75L3.5 14.75L3.5 9.25L9.25 9.25Z"
            }
            Glyph::Chevron => "M5 4L11.5 4L19 12L11.5 20L5 20L12.5 12Z",
        }
    }

    pub fn name(self) -> &'static str {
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

pub fn shape(g: Glyph, weight: f32, ink: Color) -> Shape {
    Shape::new()
        .stroke_svg(g.path(), weight, LineCap::Round, ink)
        .view_box(VIEW, VIEW)
}

pub fn glyph(g: Glyph, ink: Color, size: f32) -> El {
    let weight = (size / 10.0).clamp(1.25, 2.0);
    canvas_with(move |_, _| shape(g, weight, ink))
        .size(size, size)
        .a11y_hidden()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_always_gets_the_same_glyph_from_its_hash() {
        assert_eq!(for_name("craft"), for_name("craft"));
        let hex = cyber_core::hash(b"craft");
        let first = u8::from_str_radix(&hex[..2], 16).unwrap();
        assert_eq!(for_name("craft"), ALL[usize::from(first % 8)]);
    }

    #[test]
    fn every_glyph_is_drawn_and_named() {
        let mut names: Vec<&str> = ALL.iter().map(|g| g.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 8);
        for g in ALL {
            assert!(!shape(g, 1.5, Color::WHITE).is_empty(), "{}", g.name());
        }
    }

    #[test]
    fn names_spread_across_the_glyphs() {
        let names = [
            "craft",
            "ops",
            "release",
            "reviews",
            "rust-style",
            "ui-craft",
            "on-call",
            "scratch",
            "migrations",
            "architect",
            "notes",
            "docs",
        ];
        let mut seen: Vec<Glyph> = names.iter().map(|n| for_name(n)).collect();
        seen.sort_by_key(|g| g.name());
        seen.dedup();
        assert!(seen.len() >= 4, "{seen:?}");
    }
}
