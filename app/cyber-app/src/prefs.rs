use std::sync::Mutex;

use objc2_foundation::{NSString, NSUserDefaults};
use rune::ColorScheme;

const KEY: &str = "appearance";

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
}

pub struct Defaults;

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
}

#[derive(Default)]
pub struct Memory(Mutex<Appearance>);

impl Memory {
    pub fn with(appearance: Appearance) -> Memory {
        Memory(Mutex::new(appearance))
    }
}

impl Preferences for Memory {
    fn appearance(&self) -> Appearance {
        self.0.lock().map(|a| *a).unwrap_or_default()
    }

    fn set_appearance(&self, appearance: Appearance) {
        if let Ok(mut a) = self.0.lock() {
            *a = appearance;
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
}
