//! The app's tokens: the "graphite glass" palette from `docs/designs/desktop.md`
//! (Look and feel), built once per appearance and read by every component.
//!
//! Every colour is written as the design writes it (an sRGB hex or white or
//! black at an opacity) and converted here, so the table in the design and the
//! code can be compared line by line. `brand/tokens.json` takes these values in
//! a later pull request, with the check that compares them.

use rune::Color;
use rune::color::hex;
use rune_kit::{Kit, PaletteSeed};

/// One appearance's colours. Fields are named as the design's token table names them.
#[derive(Clone, Copy, Debug)]
pub struct Tokens {
    pub dark: bool,
    /// The window background, and the two soft pools that lift it.
    pub canvas: Color,
    pub canvas_pool: Color,
    /// A tile's fill, top and bottom.
    pub glass: [Color; 2],
    /// Sub-cards, selected rows and capsules, top and bottom.
    pub glass_raised: [Color; 2],
    pub edge: Color,
    pub edge_strong: Color,
    /// The 1-point line along a tile's top edge.
    pub highlight: Color,
    pub text: Color,
    pub muted: Color,
    pub faint: Color,
    /// The dot grid and the coverage field: an unlit dot and a lit one.
    pub dot: Color,
    pub dot_lit: Color,
    /// The primary button and the switch.
    pub you_fill: Color,
    /// Lime dots, nodes and text.
    pub you_mark: Color,
    /// The text on a lime fill.
    pub you_ink: Color,
    pub ok: Color,
    pub warn: Color,
    pub bad: Color,
    /// A tile's drop shadow: offset, blur, colour.
    pub shadow: (f32, f32, Color),
}

fn c(s: &str) -> Color {
    // The design's hex values are literals in this file; a typo fails the
    // `every_token_parses` test, not a user.
    hex(s).unwrap_or(Color::WHITE)
}

fn white(a: f32) -> Color {
    Color::WHITE.alpha(a)
}

fn black(a: f32) -> Color {
    Color::BLACK.alpha(a)
}

impl Tokens {
    pub fn dark() -> Tokens {
        Tokens {
            dark: true,
            canvas: c("#121211"),
            canvas_pool: c("#1A1A18"),
            glass: [white(0.075), white(0.03)],
            glass_raised: [white(0.11), white(0.05)],
            edge: white(0.09),
            edge_strong: white(0.16),
            highlight: white(0.07),
            text: c("#EDEDED"),
            muted: c("#A1A1A1"),
            faint: c("#929290"),
            dot: white(0.07),
            dot_lit: white(0.62),
            you_fill: c("#C8F031"),
            you_mark: c("#C8F031"),
            you_ink: c("#0F1400"),
            ok: c("#4ADE80"),
            warn: c("#FBBF24"),
            bad: c("#F87171"),
            shadow: (18.0, 40.0, black(0.38)),
        }
    }

    pub fn light() -> Tokens {
        Tokens {
            dark: false,
            canvas: c("#E9E8E4"),
            canvas_pool: c("#F2F1EE"),
            glass: [white(0.86), white(0.62)],
            glass_raised: [white(0.98), white(0.80)],
            edge: black(0.07),
            edge_strong: black(0.14),
            highlight: white(0.90),
            text: c("#141413"),
            muted: c("#55554F"),
            faint: c("#6E6E68"),
            dot: black(0.07),
            dot_lit: black(0.55),
            you_fill: c("#C8F031"),
            you_mark: c("#3F5A00"),
            you_ink: c("#0F1400"),
            ok: c("#15803D"),
            warn: c("#B45309"),
            bad: c("#DC2626"),
            shadow: (14.0, 32.0, black(0.10)),
        }
    }

    pub fn for_appearance(dark: bool) -> Tokens {
        if dark {
            Tokens::dark()
        } else {
            Tokens::light()
        }
    }

    /// The Rune kit every kit component reads, seeded from this palette.
    pub fn kit(&self) -> Kit {
        Kit::from_palette(PaletteSeed {
            bg: self.canvas,
            fg: self.text,
            accent: self.you_fill,
        })
    }
}

/// Space and shape, in points (the design's "Space and shape").
pub mod space {
    /// The window's margin and the gap between tiles.
    pub const MARGIN: f32 = 20.0;
    pub const GAP: f32 = 14.0;
    pub const TILE_RADIUS: f32 = 22.0;
    pub const SUBCARD_RADIUS: f32 = 16.0;
    /// The window's default and least size.
    pub const WINDOW: (f32, f32) = (1100.0, 720.0);
    pub const WINDOW_MIN: (f32, f32) = (880.0, 600.0);
}

/// Motion: one tone for the whole app, crisp. The design gives sheets about
/// 220 ms in and 150 ms out; these are the tokens, so a change is one edit.
pub mod motion {
    /// Seconds a sheet takes to come in and to leave.
    pub const SHEET_IN: f32 = 0.220;
    pub const SHEET_OUT: f32 = 0.150;
    /// How long a skeleton waits before it shows, so a fast read doesn't flash.
    pub const SKELETON_AFTER: f32 = 0.200;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_token_parses() {
        // `c` falls back to white on a typo, which would show as a white token.
        for t in [Tokens::dark(), Tokens::light()] {
            for col in [
                t.canvas,
                t.canvas_pool,
                t.text,
                t.muted,
                t.faint,
                t.you_fill,
                t.you_mark,
                t.ok,
                t.warn,
                t.bad,
            ] {
                assert_ne!(col, Color::WHITE, "a token is white: {:?}", t.dark);
            }
        }
    }

    #[test]
    fn lime_marks_use_the_darker_value_on_light() {
        // desktop.md: on light backgrounds every lime mark uses #3F5A00; the primary
        // button's fill stays #C8F031.
        assert_eq!(Tokens::light().you_mark.hex(), "#3f5a00ff");
        assert_eq!(Tokens::light().you_fill.hex(), "#c8f031ff");
        assert_eq!(Tokens::dark().you_mark.hex(), "#c8f031ff");
    }
}
