use rune::{Color, El, LineCap, Shape, canvas_with};

use crate::tokens::Tokens;

pub const STROKE: f32 = 1.5;
pub const GRID: f32 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Search,
    Bell,
    Plus,
    Minus,
    Fit,
    Open,
    Copy,
    Close,
    Chevron,
    Home,
    Loadout,
    Settings,
    Sidebar,
}

impl Icon {
    pub const ALL: [Icon; 13] = [
        Icon::Search,
        Icon::Bell,
        Icon::Plus,
        Icon::Minus,
        Icon::Fit,
        Icon::Open,
        Icon::Copy,
        Icon::Close,
        Icon::Chevron,
        Icon::Home,
        Icon::Loadout,
        Icon::Settings,
        Icon::Sidebar,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Icon::Search => "Search",
            Icon::Bell => "Bell",
            Icon::Plus => "Plus",
            Icon::Minus => "Minus",
            Icon::Fit => "Fit",
            Icon::Open => "Open",
            Icon::Copy => "Copy",
            Icon::Close => "Close",
            Icon::Chevron => "Chevron",
            Icon::Home => "Home",
            Icon::Loadout => "Loadout",
            Icon::Settings => "Settings",
            Icon::Sidebar => "Sidebar",
        }
    }

    pub fn paths(self) -> &'static [&'static str] {
        match self {
            Icon::Search => &[],
            Icon::Bell => &[
                "M6 17V11a6 6 0 0 1 12 0v6",
                "M4 17h16",
                "M10 20.5a2 2 0 0 0 4 0",
            ],
            Icon::Plus => &["M12 5v14", "M5 12h14"],
            Icon::Minus => &["M5 12h14"],
            Icon::Fit => &["M4 9V4h5", "M15 4h5v5", "M20 15v5h-5", "M9 20H4v-5"],
            Icon::Open => &["M8 16L17 7", "M9 7h8v8"],
            Icon::Copy => &["M9 9h11v11H9z", "M15 9V4H4v11h5"],
            Icon::Close => &["M6 6l12 12", "M18 6L6 18"],
            Icon::Chevron => &["M9 6l6 6-6 6"],
            Icon::Home => &["M4 11l8-7 8 7", "M6 9.5V20h12V9.5", "M10 20v-6h4v6"],
            Icon::Loadout => &["M12 4l8 4-8 4-8-4z", "M4 12l8 4 8-4", "M4 16l8 4 8-4"],
            Icon::Settings => &[
                "M4 7h9", "M17 7h3", "M15 5v4", "M4 17h3", "M11 17h9", "M9 15v4",
            ],
            Icon::Sidebar => &["M4 5h16v14H4z", "M9 5v14"],
        }
    }
}

pub fn icon(icon: Icon, ink: Color, size: f32) -> El {
    canvas_with(move |[w, h], _| {
        let s = w.min(h) / GRID;
        match icon {
            Icon::Search => {
                let (cx, cy, r) = (10.5 * s, 10.5 * s, 6.5 * s);
                let ring: Vec<[f32; 2]> = (0..48)
                    .map(|i| {
                        let a = i as f32 / 48.0 * std::f32::consts::TAU;
                        [cx + r * a.cos(), cy + r * a.sin()]
                    })
                    .collect();
                Shape::new()
                    .stroke_with(ring, true, STROKE, LineCap::Butt, ink)
                    .line(
                        [15.5 * s, 15.5 * s],
                        [20.0 * s, 20.0 * s],
                        STROKE,
                        LineCap::Butt,
                        ink,
                    )
            }
            _ => icon
                .paths()
                .iter()
                .fold(Shape::new(), |shape, d| {
                    shape.stroke_svg(d, STROKE, LineCap::Butt, ink)
                })
                .view_box(GRID, GRID),
        }
    })
    .size(size, size)
    .a11y_hidden()
}

pub fn search_glyph(t: &Tokens) -> El {
    icon(Icon::Search, t.text, 18.0)
}

pub fn bell_glyph(t: &Tokens) -> El {
    icon(Icon::Bell, t.text, 18.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_set_is_the_designs_twelve_with_distinct_names() {
        assert_eq!(Icon::ALL.len(), 13);
        let mut names: Vec<&str> = Icon::ALL.iter().map(|i| i.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 13);
    }

    #[test]
    fn every_drawn_icon_has_strokes_and_search_has_none() {
        for i in Icon::ALL {
            let geometric = i == Icon::Search;
            assert_eq!(i.paths().is_empty(), geometric, "{}", i.name());
        }
    }

    #[test]
    fn a_path_stays_on_the_24_point_grid() {
        for i in Icon::ALL {
            for d in i.paths() {
                for n in d.split(|c: char| !(c.is_ascii_digit() || c == '.')) {
                    if let Ok(v) = n.parse::<f32>() {
                        assert!(v <= GRID, "{} has {v} in {d}", i.name());
                    }
                }
            }
        }
    }
}
