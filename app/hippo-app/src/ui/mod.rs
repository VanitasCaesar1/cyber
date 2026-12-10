//! The app's own components, drawn with Rune's elements and paths
//! (`docs/designs/app-console.md`, Components; `docs/designs/desktop.md` for the rest). Each takes the appearance's
//! [`Tokens`](crate::tokens::Tokens) and returns an element; none keeps state.

pub mod chip_mark;
pub mod console;
pub mod coverage;
pub mod dotmatrix;
pub mod gauge;
pub mod map;
pub mod power;
pub mod skill_switch;

use rune::TextStyle;

/// The type scale (`docs/designs/app-console.md`, Type): 20 for item titles, 15 for lead lines,
/// 12 to 13 for body, 11 for labels, 10 for pills.
pub mod ty {
    use super::TextStyle;

    pub const ITEM: TextStyle = TextStyle::new(20.0, 600.0);
    pub const LEAD: TextStyle = TextStyle::new(15.0, 500.0);
    pub const BODY: TextStyle = TextStyle::new(13.0, 400.0);
    pub const LABEL: TextStyle = TextStyle::new(11.5, 600.0);
    /// Labels: panel titles, tabs and buttons. Geist Mono, uppercase by the caller, tracked 6%
    /// (0.66 points at 11). Never for commands, paths, ids or repository names.
    pub const TITLE: TextStyle = TextStyle {
        tracking: 0.66,
        ..TextStyle::new(11.0, 500.0).mono()
    };
    /// Pills: Geist Mono 10, uppercase, tracked 6%.
    pub const PILL: TextStyle = TextStyle {
        tracking: 0.6,
        ..TextStyle::new(10.0, 500.0).mono()
    };
    /// Every number that isn't a hero numeral: Geist with tabular figures.
    pub const NUMBER: TextStyle = TextStyle {
        features: "'tnum' 1",
        ..TextStyle::new(13.0, 500.0)
    };
    /// A number beside a label, as on a tick meter's row: Geist Mono with tabular figures.
    pub const READING: TextStyle = TextStyle {
        features: "'tnum' 1",
        ..TextStyle::new(11.0, 500.0).mono()
    };
    /// Session ids, commands, paths and quoted terminal text.
    pub const MONO: TextStyle = TextStyle::new(12.0, 400.0).mono();
}
