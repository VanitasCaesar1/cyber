//! The app's own components, drawn with Rune's elements and paths
//! (`docs/designs/desktop.md`, Components). Each takes the appearance's
//! [`Tokens`](crate::tokens::Tokens) and returns an element; none keeps state.

pub mod chip_mark;
pub mod coverage;
pub mod dotmatrix;
pub mod gauge;
pub mod glass;
pub mod power;
pub mod skill_switch;

use rune::TextStyle;

/// The type scale (the design's "Type"): 20 for item titles, 15 for lead lines,
/// 13 to 14 for body, 11 to 12 for labels.
pub mod ty {
    use super::TextStyle;

    pub const ITEM: TextStyle = TextStyle::new(20.0, 600.0);
    pub const LEAD: TextStyle = TextStyle::new(15.0, 500.0);
    pub const BODY: TextStyle = TextStyle::new(13.5, 400.0);
    pub const LABEL: TextStyle = TextStyle::new(11.5, 600.0);
    /// Tile titles and capsule buttons: small, uppercase and spaced.
    pub const TITLE: TextStyle = TextStyle {
        tracking: 0.9,
        ..TextStyle::new(11.5, 600.0)
    };
    /// Every number that isn't a hero numeral: Geist with tabular figures.
    pub const NUMBER: TextStyle = TextStyle {
        features: "'tnum' 1",
        ..TextStyle::new(13.5, 500.0)
    };
    /// Session ids, commands, paths and quoted terminal text.
    pub const MONO: TextStyle = TextStyle::new(12.0, 400.0).mono();
}
