pub mod button;
pub mod chip;
pub mod console;
pub mod coverage;
pub mod error;
pub mod glyph;
pub mod icons;
pub mod map;
pub mod power;
pub mod rows;
pub mod skill_switch;
pub mod state;
pub mod toast;

use rune::TextStyle;

pub mod ty {
    use super::TextStyle;

    pub const ITEM: TextStyle = TextStyle::new(22.0, 600.0);
    pub const BODY: TextStyle = TextStyle::new(14.0, 400.0);
    pub const ROW: TextStyle = TextStyle::new(14.0, 500.0);
    pub const FIELD: TextStyle = TextStyle::new(18.0, 400.0);
    pub const HERO: TextStyle = TextStyle {
        features: "'tnum' 1",
        ..TextStyle::new(28.0, 600.0)
    };
    pub const STAT: TextStyle = TextStyle {
        features: "'tnum' 1",
        ..TextStyle::new(22.0, 600.0)
    };
    pub const TITLE: TextStyle = TextStyle::new(14.0, 500.0);
    pub const HEADING: TextStyle = TextStyle::new(14.0, 600.0);
    pub const SECTION: TextStyle = TextStyle::new(12.0, 600.0);
    pub const CAPTION: TextStyle = TextStyle::new(12.0, 500.0);
    pub const PILL: TextStyle = TextStyle::new(12.0, 500.0);
    pub const BODY_NUMBER: TextStyle = TextStyle {
        features: "'tnum' 1",
        ..TextStyle::new(14.0, 400.0)
    };
    pub const NUMBER: TextStyle = TextStyle {
        features: "'tnum' 1",
        ..TextStyle::new(14.0, 500.0)
    };
    pub const READING: TextStyle = TextStyle {
        features: "'tnum' 1",
        ..TextStyle::new(12.0, 500.0)
    };
    pub const MONO: TextStyle = TextStyle::new(13.0, 400.0).mono();
    pub const DISPLAY: TextStyle = TextStyle {
        features: "'tnum' 1",
        ..TextStyle::new(28.0, 600.0).tracking(-0.6).lh(32.0)
    };
    pub const DISPLAY_NARROW: TextStyle = TextStyle {
        features: "'tnum' 1",
        ..TextStyle::new(22.0, 600.0).tracking(-0.4).lh(26.0)
    };
    pub const TILE: TextStyle = TextStyle {
        features: "'tnum' 1",
        ..TextStyle::new(40.0, 600.0).tracking(-0.8).lh(44.0)
    };
    pub const CARET_HEIGHT: f32 = 0.78;
    pub const LEDE: TextStyle = TextStyle::new(14.0, 400.0).lh(22.0);
    pub const HEADER: TextStyle = TextStyle::new(12.0, 500.0).tracking(0.8);
}
