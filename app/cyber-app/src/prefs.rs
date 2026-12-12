use std::sync::Mutex;

use objc2_foundation::{NSString, NSUserDefaults};
use rune::ColorScheme;

use crate::zoom::Zoom;

const KEY: &str = "appearance";
const SIDEBAR_HIDDEN: &str = "sidebarHidden";
const INTERFACE_ZOOM: &str = "interfaceZoom";
const SIDEBAR_WIDTH: &str = "sidebarWidth";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    pub const ALL: [Appearance; 3] = [Appearance::System, Appearance::Light, Appearance::Dark];

    pub fn label(self) -> &'static str {
        match self {
            Appearance::System => "System",
            Appearance::Light => "Light",
            Appearance::Dark => "Dark",
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Appearance::System => "system",
            Appearance::Light => "light",
            Appearance::Dark => "dark",
        }
    }

    pub fn parse(word: &str) -> Appearance {
        Appearance::ALL
            .into_iter()
            .find(|a| a.word() == word.trim())
            .unwrap_or_default()
    }

    pub fn scheme(self) -> ColorScheme {
        match self {
            Appearance::System => ColorScheme::System,
            Appearance::Light => ColorScheme::Light,
            Appearance::Dark => ColorScheme::Dark,
        }
    }

    pub fn dark(self, system_dark: bool) -> bool {
        match self {
            Appearance::System => system_dark,
            Appearance::Light => false,
            Appearance::Dark => true,
        }
    }
}

pub trait Preferences: Send + Sync {
    fn appearance(&self) -> Appearance;
    fn set_appearance(&self, appearance: Appearance);
    fn sidebar_hidden(&self) -> bool;
    fn set_sidebar_hidden(&self, hidden: bool);
    fn zoom(&self) -> Zoom;
    fn set_zoom(&self, zoom: Zoom);
    fn sidebar_width(&self) -> f32;
    fn set_sidebar_width(&self, width: f32);
}

pub struct Defaults;

fn read_zoom(defaults: &NSUserDefaults) -> Zoom {
    let stored = defaults.integerForKey(&NSString::from_str(INTERFACE_ZOOM));
    Zoom::from_percent(stored as i64)
}

fn write_zoom(defaults: &NSUserDefaults, zoom: Zoom) {
    let key = NSString::from_str(INTERFACE_ZOOM);
    if zoom.is_actual() {
        defaults.removeObjectForKey(&key);
    } else {
        defaults.setInteger_forKey(zoom.percent() as isize, &key);
    }
}

fn read_sidebar_width(defaults: &NSUserDefaults) -> f32 {
    crate::sidebar::valid_width(defaults.doubleForKey(&NSString::from_str(SIDEBAR_WIDTH)))
}

fn write_sidebar_width(defaults: &NSUserDefaults, width: f32) {
    let key = NSString::from_str(SIDEBAR_WIDTH);
    if width == crate::sidebar::WIDTH {
        defaults.removeObjectForKey(&key);
    } else {
        defaults.setDouble_forKey(f64::from(width), &key);
    }
}

impl Preferences for Defaults {
    fn appearance(&self) -> Appearance {
        let defaults = NSUserDefaults::standardUserDefaults();
        defaults
            .stringForKey(&NSString::from_str(KEY))
            .map(|word| Appearance::parse(&word.to_string()))
            .unwrap_or_default()
    }

    fn set_appearance(&self, appearance: Appearance) {
        let defaults = NSUserDefaults::standardUserDefaults();
        let key = NSString::from_str(KEY);
        match appearance {
            Appearance::System => defaults.removeObjectForKey(&key),
            other => {
                let word = NSString::from_str(other.word());
                unsafe { defaults.setObject_forKey(Some(&word), &key) };
            }
        }
    }

    fn sidebar_hidden(&self) -> bool {
        NSUserDefaults::standardUserDefaults().boolForKey(&NSString::from_str(SIDEBAR_HIDDEN))
    }

    fn set_sidebar_hidden(&self, hidden: bool) {
        let defaults = NSUserDefaults::standardUserDefaults();
        let key = NSString::from_str(SIDEBAR_HIDDEN);
        if hidden {
            defaults.setBool_forKey(true, &key);
        } else {
            defaults.removeObjectForKey(&key);
        }
    }

    fn zoom(&self) -> Zoom {
        read_zoom(&NSUserDefaults::standardUserDefaults())
    }

    fn set_zoom(&self, zoom: Zoom) {
        write_zoom(&NSUserDefaults::standardUserDefaults(), zoom);
    }

    fn sidebar_width(&self) -> f32 {
        read_sidebar_width(&NSUserDefaults::standardUserDefaults())
    }

    fn set_sidebar_width(&self, width: f32) {
        write_sidebar_width(&NSUserDefaults::standardUserDefaults(), width);
    }
}

struct Kept {
    appearance: Appearance,
    sidebar_hidden: bool,
    zoom: Zoom,
    sidebar_width: f32,
}

impl Default for Kept {
    fn default() -> Kept {
        Kept {
            appearance: Appearance::default(),
            sidebar_hidden: false,
            zoom: Zoom::default(),
            sidebar_width: crate::sidebar::WIDTH,
        }
    }
}

#[derive(Default)]
pub struct Memory(Mutex<Kept>);

impl Memory {
    pub fn with(appearance: Appearance) -> Memory {
        Memory(Mutex::new(Kept {
            appearance,
            ..Kept::default()
        }))
    }
}

impl Preferences for Memory {
    fn appearance(&self) -> Appearance {
        self.0.lock().map(|k| k.appearance).unwrap_or_default()
    }

    fn set_appearance(&self, appearance: Appearance) {
        if let Ok(mut k) = self.0.lock() {
            k.appearance = appearance;
        }
    }

    fn sidebar_hidden(&self) -> bool {
        self.0.lock().map(|k| k.sidebar_hidden).unwrap_or_default()
    }

    fn set_sidebar_hidden(&self, hidden: bool) {
        if let Ok(mut k) = self.0.lock() {
            k.sidebar_hidden = hidden;
        }
    }

    fn zoom(&self) -> Zoom {
        self.0.lock().map(|k| k.zoom).unwrap_or_default()
    }

    fn set_zoom(&self, zoom: Zoom) {
        if let Ok(mut k) = self.0.lock() {
            k.zoom = zoom;
        }
    }

    fn sidebar_width(&self) -> f32 {
        self.0
            .lock()
            .map_or(crate::sidebar::WIDTH, |k| k.sidebar_width)
    }

    fn set_sidebar_width(&self, width: f32) {
        if let Ok(mut k) = self.0.lock() {
            k.sidebar_width = width;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_that_is_not_one_of_the_three_reads_as_system() {
        assert_eq!(Appearance::parse("dark"), Appearance::Dark);
        assert_eq!(Appearance::parse(" light "), Appearance::Light);
        assert_eq!(Appearance::parse("sepia"), Appearance::System);
        for a in Appearance::ALL {
            assert_eq!(Appearance::parse(a.word()), a);
        }
    }

    #[test]
    fn only_system_follows_the_system() {
        assert!(Appearance::System.dark(true));
        assert!(!Appearance::System.dark(false));
        assert!(!Appearance::Light.dark(true));
        assert!(Appearance::Dark.dark(false));
    }

    #[test]
    fn the_zoom_is_kept_and_read_back() {
        let kept = Memory::default();
        assert_eq!(kept.zoom(), Zoom::default());
        for percent in crate::zoom::STEPS {
            let zoom = Zoom::from_percent(i64::from(percent));
            kept.set_zoom(zoom);
            assert_eq!(kept.zoom(), zoom);
        }
    }

    #[test]
    fn the_zoom_round_trips_through_the_defaults_and_a_bad_value_reads_as_actual_size() {
        let defaults = NSUserDefaults::standardUserDefaults();
        let key = NSString::from_str(INTERFACE_ZOOM);
        defaults.removeObjectForKey(&key);
        assert_eq!(read_zoom(&defaults), Zoom::default());
        for percent in crate::zoom::STEPS {
            let zoom = Zoom::from_percent(i64::from(percent));
            write_zoom(&defaults, zoom);
            assert_eq!(read_zoom(&defaults), zoom, "{percent}");
        }
        for bad in [0, 1, 110, 300, -125] {
            defaults.setInteger_forKey(bad, &key);
            assert_eq!(read_zoom(&defaults), Zoom::default(), "{bad}");
        }
        let word = NSString::from_str("large");
        unsafe { defaults.setObject_forKey(Some(&word), &key) };
        assert_eq!(read_zoom(&defaults), Zoom::default());
        write_zoom(&defaults, Zoom::default());
        assert_eq!(read_zoom(&defaults), Zoom::default());
    }

    #[test]
    fn the_sidebar_width_is_kept_and_read_back() {
        let kept = Memory::default();
        assert_eq!(kept.sidebar_width(), crate::sidebar::WIDTH);
        kept.set_sidebar_width(300.0);
        assert_eq!(kept.sidebar_width(), 300.0);
    }

    #[test]
    fn the_sidebar_width_round_trips_through_the_defaults_and_a_bad_value_reads_as_the_default() {
        let defaults = NSUserDefaults::standardUserDefaults();
        let key = NSString::from_str(SIDEBAR_WIDTH);
        defaults.removeObjectForKey(&key);
        assert_eq!(read_sidebar_width(&defaults), crate::sidebar::WIDTH);
        for width in [200.0, 264.0, 400.0] {
            write_sidebar_width(&defaults, width);
            assert_eq!(read_sidebar_width(&defaults), width);
        }
        for bad in [0.0, -300.0, 199.0, 401.0, 5000.0, f64::NAN, f64::INFINITY] {
            defaults.setDouble_forKey(bad, &key);
            assert_eq!(
                read_sidebar_width(&defaults),
                crate::sidebar::WIDTH,
                "{bad}"
            );
        }
        let word = NSString::from_str("wide");
        unsafe { defaults.setObject_forKey(Some(&word), &key) };
        assert_eq!(read_sidebar_width(&defaults), crate::sidebar::WIDTH);
        write_sidebar_width(&defaults, crate::sidebar::WIDTH);
        assert_eq!(read_sidebar_width(&defaults), crate::sidebar::WIDTH);
        defaults.removeObjectForKey(&key);
    }
}
