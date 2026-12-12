use rune::{Key, KeyEvent, Tx};

use crate::State;
use crate::tokens::space;

pub const STEPS: [u16; 8] = [75, 85, 100, 115, 125, 150, 175, 200];

const ACTUAL: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Zoom(usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    In,
    Out,
    Actual,
}

impl Default for Zoom {
    fn default() -> Zoom {
        Zoom(ACTUAL)
    }
}

impl Zoom {
    pub fn percent(self) -> u16 {
        STEPS[self.0]
    }

    pub fn factor(self) -> f32 {
        f32::from(self.percent()) / 100.0
    }

    pub fn from_percent(percent: i64) -> Zoom {
        STEPS
            .iter()
            .position(|step| i64::from(*step) == percent)
            .map_or_else(Zoom::default, Zoom)
    }

    pub fn is_actual(self) -> bool {
        self.0 == ACTUAL
    }

    pub fn can_zoom_in(self) -> bool {
        self.0 + 1 < STEPS.len()
    }

    pub fn can_zoom_out(self) -> bool {
        self.0 > 0
    }

    pub fn apply(self, change: Change) -> Zoom {
        match change {
            Change::In => Zoom((self.0 + 1).min(STEPS.len() - 1)),
            Change::Out => Zoom(self.0.saturating_sub(1)),
            Change::Actual => Zoom::default(),
        }
    }

    pub fn fit(self, window: (f32, f32), least: (f32, f32)) -> f32 {
        let wanted = self.factor();
        if window.0 > 0.0 && window.1 > 0.0 {
            wanted.min(window.0 / least.0).min(window.1 / least.1)
        } else {
            wanted
        }
    }
}

pub fn change_of(ev: &KeyEvent) -> Option<Change> {
    if !ev.mods.cmd || ev.mods.ctrl || ev.mods.alt {
        return None;
    }
    let Key::Command(c) = ev.key else {
        return None;
    };
    match c {
        '+' | '=' => Some(Change::In),
        '-' | '\u{2212}' | '_' => Some(Change::Out),
        '0' => Some(Change::Actual),
        _ => None,
    }
}

impl State {
    pub fn change_zoom(&mut self, change: Change, tx: &mut Tx) {
        let to = self.zoom.apply(change);
        if to == self.zoom {
            return;
        }
        self.zoom = to;
        self.prefs.set_zoom(to);
        tx.instant();
        self.make_room_for_zoom(tx);
        crate::refresh_menu(to);
    }

    fn make_room_for_zoom(&self, tx: &mut Tx) {
        let (w, h) = self.window_points.get();
        let k = self.zoom.factor();
        let (need_w, need_h) = (space::WINDOW_MIN.0 * k, space::WINDOW_MIN.1 * k);
        if w > 0.0 && (w < need_w || h < need_h) {
            tx.resize_window_instant((w.max(need_w), h.max(need_h)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::Mods;

    fn walk(from: Zoom, change: Change, times: usize) -> Zoom {
        (0..times).fold(from, |z, _| z.apply(change))
    }

    fn chord(c: char, mods: Mods) -> KeyEvent {
        KeyEvent {
            key: Key::Command(c),
            mods,
        }
    }

    fn cmd() -> Mods {
        Mods {
            cmd: true,
            ..Mods::default()
        }
    }

    #[test]
    fn the_steps_are_safaris_and_the_default_is_actual_size() {
        assert_eq!(STEPS, [75, 85, 100, 115, 125, 150, 175, 200]);
        assert_eq!(Zoom::default().percent(), 100);
        assert!(Zoom::default().is_actual());
    }

    #[test]
    fn zooming_in_and_out_walks_the_steps() {
        let mut z = Zoom::default();
        let mut seen = vec![z.percent()];
        for _ in 0..4 {
            z = z.apply(Change::In);
            seen.push(z.percent());
        }
        assert_eq!(seen, [100, 115, 125, 150, 175]);
        let mut z = Zoom::default();
        let mut seen = vec![z.percent()];
        for _ in 0..3 {
            z = z.apply(Change::Out);
            seen.push(z.percent());
        }
        assert_eq!(seen, [100, 85, 75, 75]);
    }

    #[test]
    fn both_ends_clamp_and_say_so() {
        let top = walk(Zoom::default(), Change::In, 20);
        assert_eq!(top.percent(), 200);
        assert!(!top.can_zoom_in());
        assert!(top.can_zoom_out());
        assert_eq!(top.apply(Change::In), top);
        let bottom = walk(Zoom::default(), Change::Out, 20);
        assert_eq!(bottom.percent(), 75);
        assert!(!bottom.can_zoom_out());
        assert!(bottom.can_zoom_in());
        assert_eq!(bottom.apply(Change::Out), bottom);
    }

    #[test]
    fn actual_size_returns_to_one_hundred_from_anywhere() {
        for start in STEPS {
            let z = Zoom::from_percent(i64::from(start)).apply(Change::Actual);
            assert_eq!(z, Zoom::default());
            assert!(z.is_actual());
            assert_eq!(z.factor(), 1.0);
        }
        assert!(!Zoom::default().apply(Change::In).is_actual());
        assert!(!Zoom::default().apply(Change::Out).is_actual());
    }

    #[test]
    fn at_one_hundred_percent_the_factor_is_exactly_one_and_the_fit_changes_nothing() {
        assert_eq!(Zoom::default().factor(), 1.0);
        for window in [(880.0, 600.0), (1280.0, 760.0), (2560.0, 1440.0)] {
            assert_eq!(Zoom::default().fit(window, (880.0, 600.0)), 1.0);
        }
    }

    #[test]
    fn the_view_never_gets_smaller_than_the_least_layout() {
        let least = (880.0, 600.0);
        let top = walk(Zoom::default(), Change::In, 20);
        assert_eq!(top.fit((1760.0, 1200.0), least), 2.0);
        assert_eq!(top.fit((880.0, 600.0), least), 1.0);
        let wide_short = top.fit((3000.0, 900.0), least);
        assert!((wide_short - 1.5).abs() < 1e-6);
        let narrow = top.fit((1320.0, 2000.0), least);
        assert!((narrow - 1.5).abs() < 1e-6);
        let bottom = walk(Zoom::default(), Change::Out, 20);
        assert_eq!(bottom.fit((880.0, 600.0), least), 0.75);
        assert_eq!(top.fit((0.0, 0.0), least), 2.0);
    }

    #[test]
    fn a_stored_value_that_is_not_a_step_means_one_hundred() {
        for step in STEPS {
            assert_eq!(Zoom::from_percent(i64::from(step)).percent(), step);
        }
        for bad in [-100, 0, 1, 99, 101, 110, 300, 10_000, i64::MIN, i64::MAX] {
            assert_eq!(Zoom::from_percent(bad), Zoom::default(), "{bad}");
        }
    }

    #[test]
    fn the_keys_are_command_plus_or_equals_minus_and_zero() {
        for c in ['+', '='] {
            assert_eq!(change_of(&chord(c, cmd())), Some(Change::In), "{c}");
            let shifted = Mods {
                shift: true,
                ..cmd()
            };
            assert_eq!(change_of(&chord(c, shifted)), Some(Change::In), "{c}");
        }
        for c in ['-', '\u{2212}', '_'] {
            assert_eq!(change_of(&chord(c, cmd())), Some(Change::Out), "{c}");
        }
        assert_eq!(change_of(&chord('0', cmd())), Some(Change::Actual));
    }

    #[test]
    fn other_chords_and_bare_keys_do_not_zoom() {
        assert_eq!(change_of(&chord('+', Mods::default())), None);
        assert_eq!(change_of(&chord('k', cmd())), None);
        let ctrl = Mods {
            ctrl: true,
            ..cmd()
        };
        assert_eq!(change_of(&chord('0', ctrl)), None);
        let alt = Mods { alt: true, ..cmd() };
        assert_eq!(change_of(&chord('-', alt)), None);
        let plain = KeyEvent {
            key: Key::Text("+".to_owned()),
            mods: cmd(),
        };
        assert_eq!(change_of(&plain), None);
    }
}
