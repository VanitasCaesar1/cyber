//! The app's tokens: the console palette from `docs/designs/app-console.md` (Colour),
//! built once per appearance and read by every component.
//!
//! Every colour is written as the design writes it (an sRGB hex) and converted here, so the
//! table in the design and the code can be compared line by line. Every neutral is a grey with
//! no tint; colour appears only on state, as a mark, never as a fill or on text.
//! `brand/tokens.json` holds the website demo's colours and does not change with these.

use rune::Color;
use rune::color::hex;
use rune_kit::{Kit, PaletteFocus, PaletteSeed, Radius};

/// One appearance's colours. Fields are named as the design's token table names them.
#[derive(Clone, Copy, Debug)]
pub struct Tokens {
    pub dark: bool,
    /// The window behind panels; the map's ground.
    pub canvas: Color,
    /// The top bar, the rail, panels and cards.
    pub frame: Color,
    /// Inset areas: the card's drawing, inputs, the tab strip's cards. Darker than its panel in
    /// dark, lighter in light.
    pub well: Color,
    /// A hovered or pressed control's fill.
    pub raised: Color,
    /// Hairlines and dividers (decoration).
    pub edge: Color,
    /// The edge of a control: buttons, fields, pills, the segmented control.
    pub edge_strong: Color,
    pub text: Color,
    pub muted: Color,
    pub faint: Color,
    /// A tick meter's lit tick and unlit tick (and the coverage field's dots).
    pub tick_lit: Color,
    pub tick_unlit: Color,
    /// A loading placeholder's bar: at least 1.3:1 against the frame, the well and the canvas it
    /// sits on, so it reads in both appearances.
    pub skeleton: Color,
    /// A repository block's three visible faces: top, left and right.
    pub block: [Color; 3],
    /// The person's marks, the kept-rule nodes, the bell's count, the primary button's fill, hero
    /// numerals, markers, the leader line, the kit's accent.
    pub bright: Color,
    /// Text on a bright fill.
    pub bright_ink: Color,
    /// State dots and rings only.
    pub ok: Color,
    pub warn: Color,
    pub bad: Color,
    /// A floating card's or sheet's drop shadow: offset, blur, colour.
    pub shadow: (f32, f32, Color),
}

fn c(s: &str) -> Color {
    // The design's hex values are literals in this file; a typo fails the
    // `every_token_parses` test, not a user.
    hex(s).unwrap_or(Color::WHITE)
}

impl Tokens {
    pub fn dark() -> Tokens {
        Tokens {
            dark: true,
            canvas: c("#080808"),
            frame: c("#111111"),
            well: c("#030303"),
            raised: c("#1A1A1A"),
            edge: c("#2F2F2F"),
            edge_strong: c("#6A6A6A"),
            text: c("#F4F4F4"),
            muted: c("#A0A0A0"),
            faint: c("#8A8A8A"),
            tick_lit: c("#CFCFCF"),
            tick_unlit: c("#333333"),
            skeleton: c("#383838"),
            block: [c("#333333"), c("#222222"), c("#151515")],
            bright: c("#F4F4F4"),
            bright_ink: c("#080808"),
            ok: c("#5FB346"),
            warn: c("#D9A845"),
            bad: c("#E0524F"),
            shadow: (18.0, 40.0, Color::BLACK.alpha(0.70)),
        }
    }

    pub fn light() -> Tokens {
        Tokens {
            dark: false,
            canvas: c("#F4F4F4"),
            frame: c("#E4E4E4"),
            well: c("#FFFFFF"),
            raised: c("#D8D8D8"),
            edge: c("#CFCFCF"),
            edge_strong: c("#757575"),
            text: c("#0B0B0B"),
            muted: c("#4A4A4A"),
            faint: c("#5A5A5A"),
            tick_lit: c("#2A2A2A"),
            tick_unlit: c("#C9C9C9"),
            skeleton: c("#BEBEBE"),
            block: [c("#FFFFFF"), c("#D4D4D4"), c("#C4C4C4")],
            bright: c("#0B0B0B"),
            bright_ink: c("#F4F4F4"),
            ok: c("#2E7D1F"),
            warn: c("#8A6100"),
            bad: c("#C42B2A"),
            shadow: (12.0, 28.0, Color::BLACK.alpha(0.12)),
        }
    }

    pub fn for_appearance(dark: bool) -> Tokens {
        if dark {
            Tokens::dark()
        } else {
            Tokens::light()
        }
    }

    /// The Rune kit every kit component reads, seeded from this palette: bright is the accent,
    /// the focus ring is the text colour, and every corner radius is zero (the design's
    /// "Shape": kit controls take the kit's corner radius set to zero).
    pub fn kit(&self) -> Kit {
        let mut kit = Kit::from_palette_focus(
            PaletteSeed {
                bg: self.canvas,
                fg: self.text,
                accent: self.bright,
            },
            PaletteFocus::Ink,
        );
        // The kit's own bar is nearly invisible in light; every kit skeleton reads at 1.3:1 or
        // better with the app's token.
        kit.c.surface_base = self.skeleton;
        kit.radius = Radius {
            xs: space::CORNER,
            sm: space::CORNER,
            md: space::CORNER,
            lg: space::CORNER,
            xl: space::CORNER,
        };
        kit
    }
}

/// Space and shape, in points (the design's "Shape" and "The frame").
pub mod space {
    /// The gap between panels, and the section's inner margin around its panels.
    pub const MARGIN: f32 = 20.0;
    pub const GAP: f32 = 14.0;
    /// Every corner is square (the design's "Shape"); kept as a token so a kit control that
    /// takes a radius reads it from here.
    pub const CORNER: f32 = 0.0;
    /// A corner bracket: two strokes of this length and thickness, in the text colour.
    pub const BRACKET_LEN: f32 = 10.0;
    pub const BRACKET_WEIGHT: f32 = 1.5;
    /// How far a bracket sits outside a floating card, a sheet or the dialog, and inside the
    /// top bar and the rail, which sit flush with the window's edge.
    pub const BRACKET_OFFSET: f32 = 4.0;
    /// The keyboard focus ring: 1.5 points wide, 2 points outside the control.
    pub const FOCUS_WEIGHT: f32 = 1.5;
    pub const FOCUS_OFFSET: f32 = 2.0;
    /// The cut on a tab's top-right corner, at 45°.
    pub const TAB_CUT: f32 = 10.0;
    /// The rail's width, and the top bar's height (the rail's buttons are 48 points square).
    pub const RAIL: f32 = 48.0;
    /// The window's default and least size.
    pub const WINDOW: (f32, f32) = (1100.0, 720.0);
    pub const WINDOW_MIN: (f32, f32) = (880.0, 600.0);
}

/// Motion: one tone for the whole app, crisp. The sheet's timings are the tokens the design
/// gave; a press changes the fill within [`PRESS`].
pub mod motion {
    /// Seconds a sheet takes to come in and to leave.
    pub const SHEET_IN: f32 = 0.220;
    pub const SHEET_OUT: f32 = 0.150;
    /// A press or a hover changes a control's fill within this many seconds; with Reduce Motion
    /// it is instant.
    pub const PRESS: f32 = 0.080;
    /// How long a skeleton waits before it shows, so a fast read doesn't flash.
    pub const SKELETON_AFTER: f32 = 0.200;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn both() -> [Tokens; 2] {
        [Tokens::dark(), Tokens::light()]
    }

    /// The WCAG 2.x relative luminance of an opaque sRGB colour.
    fn luminance(col: Color) -> f64 {
        let (r, g, b) = channels(col);
        let lin = |v: f64| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
    }

    /// The channels in 0 to 1, read from the colour's own hex so the test needs no more of
    /// Rune's API than the app does.
    fn channels(col: Color) -> (f64, f64, f64) {
        let h = col.hex();
        let h = h.trim_start_matches('#');
        let v = |i: usize| f64::from(u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0)) / 255.0;
        assert_eq!(&h[6..8], "ff", "a token in a contrast pair is opaque: {h}");
        (v(0), v(2), v(4))
    }

    /// WCAG's contrast ratio of two opaque colours.
    fn contrast(a: Color, b: Color) -> f64 {
        let (la, lb) = (luminance(a), luminance(b));
        let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    fn surfaces(t: &Tokens) -> [(&'static str, Color); 4] {
        [
            ("canvas", t.canvas),
            ("frame", t.frame),
            ("well", t.well),
            ("raised", t.raised),
        ]
    }

    fn name(t: &Tokens) -> &'static str {
        if t.dark { "dark" } else { "light" }
    }

    #[test]
    fn every_token_parses() {
        // `c` falls back to white on a typo, which would show as a white token.
        for t in both() {
            for (what, col) in [
                ("canvas", t.canvas),
                ("frame", t.frame),
                // The light well is white on purpose, so it is checked by value below.
                ("raised", t.raised),
                ("edge", t.edge),
                ("edge strong", t.edge_strong),
                ("muted", t.muted),
                ("faint", t.faint),
                ("tick unlit", t.tick_unlit),
                ("skeleton", t.skeleton),
                ("block left", t.block[1]),
                ("block right", t.block[2]),
                ("ok", t.ok),
                ("warn", t.warn),
                ("bad", t.bad),
            ] {
                assert_ne!(col, Color::WHITE, "{what} is white in {}", name(&t));
            }
        }
        // The light well and the light block top are white on purpose.
        assert_eq!(Tokens::light().well, Color::WHITE);
        assert_eq!(Tokens::light().block[0], Color::WHITE);
        assert_ne!(Tokens::dark().block[0], Color::WHITE);
        assert_ne!(Tokens::dark().well, Color::WHITE);
    }

    #[test]
    fn text_levels_meet_their_ratios_on_every_surface() {
        // Text is checked on canvas, frame, well and raised: text and muted at 4.5:1 or better
        // everywhere, and the design's lowest pairs (muted and faint on raised) at the ratios it
        // states.
        for t in both() {
            for (surface, bg) in surfaces(&t) {
                for (level, fg) in [("text", t.text), ("muted", t.muted), ("faint", t.faint)] {
                    let r = contrast(fg, bg);
                    assert!(
                        r >= 4.5,
                        "{level} on {surface} in {} is {r:.2}:1, under 4.5:1",
                        name(&t)
                    );
                }
            }
        }
        let on_raised = |t: &Tokens, fg: Color| contrast(fg, t.raised);
        let (d, l) = (Tokens::dark(), Tokens::light());
        // The design: "muted on raised (dark 6.7, light 6.2) and faint on raised (dark 5.0,
        // light 4.8)", each to one decimal place (computed: 6.66, 6.22, 5.04, 4.84).
        assert!(on_raised(&d, d.muted) >= 6.65, "{}", on_raised(&d, d.muted));
        assert!(on_raised(&l, l.muted) >= 6.15, "{}", on_raised(&l, l.muted));
        assert!(on_raised(&d, d.faint) >= 4.95, "{}", on_raised(&d, d.faint));
        assert!(on_raised(&l, l.faint) >= 4.75, "{}", on_raised(&l, l.faint));
    }

    #[test]
    fn the_selection_underline_is_at_least_13_to_1() {
        // The underline is the text colour, drawn on every surface a tab sits on.
        for t in both() {
            for (surface, bg) in surfaces(&t) {
                let r = contrast(t.text, bg);
                assert!(r >= 13.0, "text on {surface} in {} is {r:.2}:1", name(&t));
            }
        }
    }

    #[test]
    fn a_controls_edge_is_at_least_3_to_1_on_every_surface() {
        // The design: "Edge strong is at least 3.2:1 against every surface" (the threshold is 3).
        for t in both() {
            for (surface, bg) in surfaces(&t) {
                let r = contrast(t.edge_strong, bg);
                assert!(
                    r >= 3.2,
                    "edge strong on {surface} in {} is {r:.2}:1, under 3.2:1",
                    name(&t)
                );
            }
        }
    }

    #[test]
    fn a_blocks_outline_reads_on_the_canvas_and_a_miss_ring_on_every_face() {
        for t in both() {
            let r = contrast(t.edge_strong, t.canvas);
            assert!(
                r >= 3.0,
                "the outline on the canvas in {} is {r:.2}:1",
                name(&t)
            );
            // "State rings are at least 3.2:1 against every block face." Only a miss is a ring.
            for (i, face) in t.block.into_iter().enumerate() {
                let r = contrast(t.bad, face);
                assert!(
                    r >= 3.2,
                    "bad on face {i} in {} is {r:.2}:1, under 3.2:1",
                    name(&t)
                );
                // The selected block's outline and the marker are bright.
                let r = contrast(t.bright, face);
                assert!(r >= 3.0, "bright on face {i} in {} is {r:.2}:1", name(&t));
            }
        }
    }

    #[test]
    fn state_dots_and_rings_are_at_least_3_to_1_on_every_surface() {
        for t in both() {
            for (surface, bg) in surfaces(&t) {
                for (state, fg) in [("ok", t.ok), ("warn", t.warn), ("bad", t.bad)] {
                    let r = contrast(fg, bg);
                    assert!(
                        r >= 3.0,
                        "{state} on {surface} in {} is {r:.2}:1, under 3:1",
                        name(&t)
                    );
                }
            }
        }
        // "The lowest, light ok on raised, is 3.6:1."
        let l = Tokens::light();
        assert!(
            contrast(l.ok, l.raised) >= 3.55,
            "{}",
            contrast(l.ok, l.raised)
        );
    }

    #[test]
    fn bright_carries_its_ink_and_the_tick_meter_reads_on_its_panel() {
        for t in both() {
            // The primary button: bright ink on a bright fill, text-sized.
            let r = contrast(t.bright_ink, t.bright);
            assert!(r >= 4.5, "bright ink on bright in {} is {r:.2}:1", name(&t));
            // A lit tick is a mark, so 3:1 on the panels it sits on; an unlit one is decoration
            // beside a number (the design's "A tick meter never carries a value alone").
            for (surface, bg) in [("frame", t.frame), ("well", t.well)] {
                let r = contrast(t.tick_lit, bg);
                assert!(
                    r >= 3.0,
                    "tick lit on {surface} in {} is {r:.2}:1",
                    name(&t)
                );
            }
        }
    }

    #[test]
    fn a_skeleton_bar_reads_at_1_3_to_1_on_every_panel_it_sits_on() {
        // The kit's own bar is nearly invisible in light; the app's reads on the frame (a panel),
        // the well (an inset) and the canvas.
        for t in both() {
            for (surface, bg) in [("frame", t.frame), ("well", t.well), ("canvas", t.canvas)] {
                let r = contrast(t.skeleton, bg);
                assert!(
                    r >= 1.3,
                    "skeleton on {surface} in {} is {r:.2}:1, under 1.3:1",
                    name(&t)
                );
            }
        }
    }

    #[test]
    fn the_kit_seeds_its_skeleton_from_the_token() {
        for t in both() {
            assert_eq!(t.kit().c.surface_base, t.skeleton);
        }
    }

    #[test]
    fn bright_is_the_text_colour_so_the_kit_accent_seeds_from_it() {
        // The design: bright is #F4F4F4 in dark and #0B0B0B in light, the text colours.
        for t in both() {
            assert_eq!(t.bright, t.text);
        }
    }

    #[test]
    fn the_light_well_is_lighter_and_the_dark_well_darker_than_the_panel() {
        let (d, l) = (Tokens::dark(), Tokens::light());
        assert!(luminance(d.well) < luminance(d.frame));
        assert!(luminance(l.well) > luminance(l.frame));
    }
}
